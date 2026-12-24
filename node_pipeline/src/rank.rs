use std::collections::{BTreeMap, HashSet};

use serde::Serialize;
use vpn_core::{
    EndpointNode, LocationBucket, LocationTier, Manifest, ProtocolKind, MANIFEST_SCHEMA_VERSION,
};

use crate::config::Tiers;
use crate::geo::GeoResolver;
use crate::uptime::UptimeState;
use crate::verify::VerifiedNode;

/// Cities kept per country. Cities beyond this are dropped by quality rank.
pub const CITIES_PER_COUNTRY: usize = 6;
/// Redundant servers kept per city. Failover inside a city needs spares, so a
/// single flaky public server can no longer take a whole location down.
pub const NODES_PER_LOCATION: usize = 4;
/// Global cap on emitted servers; keeps the signed manifest well under the
/// 4 MiB loader limit while shipping every verified city.
pub const MAX_EMITTED_NODES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum QualityTier {
    Strict,
    Relaxed,
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub verified: VerifiedNode,
    pub geo: crate::geo::GeoLocation,
    pub tier: LocationTier,
    pub quality: QualityTier,
    pub uptime_ratio: f32,
    pub asn_group: String,
    pub tspu_throttled_asn: bool,
}

#[derive(Debug, Clone)]
pub struct ScoreReject {
    pub node_id: String,
    pub code: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveCity {
    pub country_code: String,
    pub country_name: String,
    pub city: String,
    pub tier: LocationTier,
    pub nodes: u32,
    pub best_latency_ms: u32,
}

#[derive(Debug, Default, Clone)]
pub struct RankStats {
    pub candidates: usize,
    pub candidate_locations: usize,
    pub emitted_nodes: usize,
    pub emitted_locations: usize,
    pub dropped_by_bucket_cap: usize,
    pub pruned_single_node_locations: usize,
    pub tier_bucket_counts: BTreeMap<String, u32>,
    pub tier_node_counts: BTreeMap<String, u32>,
    pub protocol_counts: BTreeMap<String, u64>,
    pub transport_counts: BTreeMap<String, u64>,
    pub non_throttled_asn_nodes: usize,
    pub throttled_asn_nodes: usize,
    pub live_country_codes: Vec<String>,
    pub live_cities: Vec<LiveCity>,
    pub strict_candidates: usize,
    pub relaxed_candidates: usize,
    pub emitted_strict: usize,
    pub emitted_relaxed: usize,
}

pub fn select_candidates(
    verified: Vec<VerifiedNode>,
    geo: &GeoResolver,
    tiers: &Tiers,
    uptime: &UptimeState,
) -> (Vec<Candidate>, Vec<ScoreReject>) {
    let mut candidates = Vec::new();
    let mut rejects = Vec::new();
    for node in verified {
        let node_id = node.draft.node_id();
        if matches!(
            node.draft.protocol,
            ProtocolKind::OpenvpnVpngate | ProtocolKind::Masque
        ) {
            rejects.push(ScoreReject {
                node_id,
                code: "protocol_unsupported",
                detail: "protocol is not supported reliably on Android libbox".into(),
            });
            continue;
        }
        let (rolling_uptime, uptime_samples) = uptime.rolling(&node_id);
        if uptime_samples >= 3 && rolling_uptime < 0.80 {
            rejects.push(ScoreReject {
                node_id,
                code: "rolling_uptime",
                detail: format!(
                    "{}% rolling uptime across {} runs is below the 80% floor",
                    (rolling_uptime * 100.0).round() as u32,
                    uptime_samples
                ),
            });
            continue;
        }
        let quality = if node.throughput_kbps >= 2_500
            && node.jitter_ms <= 60
            && node.latency_ms <= 250
            && node.readiness_ms <= 1_800
        {
            Some(QualityTier::Strict)
        } else if node.throughput_kbps >= 800 && node.jitter_ms <= 100 && node.readiness_ms <= 3_500
        {
            Some(QualityTier::Relaxed)
        } else {
            None
        };
        let Some(quality) = quality else {
            rejects.push(ScoreReject {
                node_id,
                code: "quality_floor",
                detail: format!(
                    "{} KB/s, {} ms jitter, {} ms readiness below the relaxed floor",
                    node.throughput_kbps, node.jitter_ms, node.readiness_ms
                ),
            });
            continue;
        };
        if node.exit_ip.parse::<std::net::Ipv4Addr>().is_err() {
            rejects.push(ScoreReject {
                node_id,
                code: "exit_ip_unverified",
                detail: "exit IP is not IPv4".into(),
            });
            continue;
        }
        let location = match geo.lookup(&node.exit_ip) {
            Ok(location) => location,
            Err(error) => {
                rejects.push(ScoreReject {
                    node_id,
                    code: "geo_unknown",
                    detail: error.to_string(),
                });
                continue;
            }
        };
        let tier = tiers.classify(&location.country_code, &location.city);
        let cap = tiers.latency_cap_ms(tier);
        if node.latency_ms > cap {
            rejects.push(ScoreReject {
                node_id,
                code: "latency_over_cap",
                detail: format!(
                    "{} ms median exceeds the {} ms cap for {}",
                    node.latency_ms, cap, tier
                ),
            });
            continue;
        }
        let uptime_ratio = uptime.ratio(&node_id);
        let exit_ip = node.exit_ip.clone();
        let (asn_group, tspu_throttled_asn) = vpn_core::diversity::static_asn_group(&exit_ip)
            .unwrap_or_else(|| (format!("ip:{exit_ip}"), false));
        candidates.push(Candidate {
            verified: node,
            geo: location,
            tier,
            quality,
            uptime_ratio,
            asn_group,
            tspu_throttled_asn,
        });
    }
    (candidates, rejects)
}

pub fn protocol_label(protocol: ProtocolKind) -> &'static str {
    match protocol {
        ProtocolKind::Masque => "MASQUE",
        ProtocolKind::Wireguard => "WireGuard",
        ProtocolKind::VlessReality => "VLESS Reality",
        ProtocolKind::Hysteria2 => "Hysteria 2",
        ProtocolKind::Tuic => "TUIC",
        ProtocolKind::Shadowsocks => "Shadowsocks",
        ProtocolKind::Trojan => "Trojan",
        ProtocolKind::OpenvpnVpngate => "OpenVPN",
    }
}

pub fn quality_score(
    latency_ms: u32,
    jitter_ms: u32,
    protocol: ProtocolKind,
    uptime_ratio: f32,
    cap_ms: u32,
    throughput_kbps: u32,
) -> (f32, f32) {
    let latency_score = (1.0 - (latency_ms.min(cap_ms) as f32 / cap_ms as f32)).clamp(0.0, 1.0);
    let stability = (1.0 - (jitter_ms.min(250) as f32 / 250.0)).clamp(0.0, 1.0);
    let speed_score = (throughput_kbps.min(12_500) as f32 / 12_500.0).clamp(0.0, 1.0);
    let score = 0.25 * latency_score
        + 0.10 * protocol.stealth_weight()
        + 0.10 * uptime_ratio.clamp(0.0, 1.0)
        + 0.20 * stability
        + 0.35 * speed_score;
    (round4(score.clamp(0.0, 1.0)), round4(stability))
}

fn round4(value: f32) -> f32 {
    (value * 10_000.0).round() / 10_000.0
}

fn quantize_score(value: f32) -> u32 {
    (value.clamp(0.0, 1.0) * 1_000_000.0).round() as u32
}

fn transport_priority(node: &EndpointNode) -> u8 {
    match node.protocol {
        ProtocolKind::VlessReality
            if vpn_core::diversity::has_non_raw_transport(&node.config)
                && (node.config.reality_public_key.is_some() || node.config.tls == Some(true)) =>
        {
            0
        }
        ProtocolKind::Hysteria2 => 1,
        ProtocolKind::VlessReality if node.config.reality_public_key.is_some() => 2,
        ProtocolKind::Trojan if node.stealth_capable => 3,
        ProtocolKind::Tuic => 3,
        ProtocolKind::Shadowsocks if node.stealth_capable => 3,
        ProtocolKind::VlessReality if node.config.tls == Some(true) => 4,
        ProtocolKind::Wireguard => 5,
        _ => 6,
    }
}

fn select_diverse_bucket(sorted: &[EndpointNode], cap: usize) -> Vec<EndpointNode> {
    let mut picked: Vec<EndpointNode> = Vec::new();
    let mut used_ids: HashSet<String> = HashSet::new();
    let mut used_hosts: HashSet<String> = HashSet::new();
    let mut used_transports: HashSet<String> = HashSet::new();

    for node in sorted {
        if picked.len() >= cap {
            break;
        }
        let host_key = if node.exit_ip.is_empty() {
            node.host.clone()
        } else {
            node.exit_ip.clone()
        };
        if !used_hosts.contains(&host_key) && !used_transports.contains(&node.transport) {
            used_ids.insert(node.id.clone());
            used_hosts.insert(host_key);
            used_transports.insert(node.transport.clone());
            picked.push(node.clone());
        }
    }
    for node in sorted {
        if picked.len() >= cap {
            break;
        }
        let host_key = if node.exit_ip.is_empty() {
            node.host.clone()
        } else {
            node.exit_ip.clone()
        };
        if !used_ids.contains(&node.id) && !used_hosts.contains(&host_key) {
            used_ids.insert(node.id.clone());
            used_hosts.insert(host_key);
            picked.push(node.clone());
        }
    }
    for node in sorted {
        if picked.len() >= cap {
            break;
        }
        if !used_ids.contains(&node.id) {
            used_ids.insert(node.id.clone());
            picked.push(node.clone());
        }
    }
    picked
}

pub fn assemble(
    candidates: Vec<Candidate>,
    tiers: &Tiers,
    now: u64,
    key_id: String,
) -> (Manifest, RankStats) {
    assemble_with_limits(candidates, tiers, now, key_id, 0, 0)
}

pub fn assemble_with_limits(
    candidates: Vec<Candidate>,
    tiers: &Tiers,
    now: u64,
    key_id: String,
    nodes_per_location: usize,
    max_emit_nodes: usize,
) -> (Manifest, RankStats) {
    let nodes_per_loc_cap = if nodes_per_location == 0 {
        NODES_PER_LOCATION
    } else {
        nodes_per_location.clamp(1, vpn_core::MAX_NODES_PER_LOCATION)
    };
    let max_nodes_cap = if max_emit_nodes == 0 {
        MAX_EMITTED_NODES
    } else {
        max_emit_nodes.max(1)
    };
    let candidate_locations = candidates
        .iter()
        .map(|candidate| {
            (
                candidate.geo.country_code.clone(),
                candidate.geo.city.clone(),
            )
        })
        .collect::<HashSet<_>>()
        .len();
    let strict_candidates = candidates
        .iter()
        .filter(|candidate| candidate.quality == QualityTier::Strict)
        .count();
    let relaxed_candidates = candidates
        .iter()
        .filter(|candidate| candidate.quality == QualityTier::Relaxed)
        .count();
    let mut stats = RankStats {
        candidates: candidates.len(),
        candidate_locations,
        strict_candidates,
        relaxed_candidates,
        ..RankStats::default()
    };
    let mut candidates = candidates;
    candidates.sort_by(|left, right| {
        left.quality
            .cmp(&right.quality)
            .then_with(|| {
                right
                    .verified
                    .throughput_kbps
                    .cmp(&left.verified.throughput_kbps)
            })
            .then_with(|| left.verified.latency_ms.cmp(&right.verified.latency_ms))
            .then_with(|| {
                left.verified
                    .draft
                    .node_id()
                    .cmp(&right.verified.draft.node_id())
            })
    });
    let mut buckets: BTreeMap<(String, String), (LocationBucket, LocationTier)> = BTreeMap::new();
    let mut qualities: std::collections::HashMap<String, QualityTier> =
        std::collections::HashMap::new();

    for candidate in candidates {
        let node = &candidate.verified;
        let id = node.draft.node_id();
        qualities.insert(id.clone(), candidate.quality);
        let cap = tiers.latency_cap_ms(candidate.tier);
        let (score, stability) = quality_score(
            node.latency_ms,
            node.jitter_ms,
            node.draft.protocol,
            candidate.uptime_ratio,
            cap,
            node.throughput_kbps,
        );
        let endpoint = EndpointNode {
            id,
            host: node.draft.host.clone(),
            port: node.draft.port,
            protocol: node.draft.protocol,
            display_name: format!(
                "{} · {} · {}",
                candidate.geo.country_name,
                candidate.geo.city,
                protocol_label(node.draft.protocol)
            ),
            credential_hash: node.draft.credential_hash(),
            latency_ms: node.latency_ms,
            ci_latency_ms: node.latency_ms,
            median_rtt_ms: node.latency_ms,
            jitter_ms: node.jitter_ms,
            uptime_ratio: round4(candidate.uptime_ratio),
            packet_stability: stability,
            quality_score: score,
            throughput_kbps: node.throughput_kbps,
            stealth_capable: vpn_core::node_stealth_capable(
                node.draft.protocol,
                &node.draft.config,
            ),
            exit_ip: node.exit_ip.clone(),
            verified_at: now,
            config: node.draft.config.clone(),
            transport: vpn_core::diversity::transport_tag_for(
                node.draft.protocol,
                &node.draft.config,
            ),
            asn_group: candidate.asn_group.clone(),
            tspu_throttled_asn: candidate.tspu_throttled_asn,
        };

        let key = (
            candidate.geo.country_code.clone(),
            candidate.geo.city.clone(),
        );
        buckets
            .entry(key)
            .or_insert_with(|| {
                (
                    LocationBucket {
                        country_code: candidate.geo.country_code.clone(),
                        country_name: candidate.geo.country_name.clone(),
                        city: candidate.geo.city.clone(),
                        tier: candidate.tier,
                        nodes: Vec::new(),
                    },
                    candidate.tier,
                )
            })
            .0
            .nodes
            .push(endpoint);
    }

    let mut country_rank: BTreeMap<String, Vec<(String, u32, u32, u32)>> = BTreeMap::new();
    for ((country, city), (bucket, _)) in buckets.iter() {
        let best_latency = bucket
            .nodes
            .iter()
            .map(|node| node.latency_ms)
            .min()
            .unwrap_or(u32::MAX);
        let best_score = bucket
            .nodes
            .iter()
            .map(|node| node.quality_score)
            .fold(0.0f32, f32::max);
        let diverse_count = bucket
            .nodes
            .iter()
            .filter(|node| transport_priority(node) <= 3)
            .count()
            .min(3) as u32;
        country_rank.entry(country.clone()).or_default().push((
            city.clone(),
            diverse_count,
            quantize_score(best_score),
            best_latency,
        ));
    }
    let mut allowed: HashSet<(String, String)> = HashSet::new();
    for (country, mut cities) in country_rank {
        cities.sort_by(|left, right| {
            right
                .1
                .cmp(&left.1)
                .then_with(|| right.2.cmp(&left.2))
                .then_with(|| left.3.cmp(&right.3))
                .then_with(|| left.0.cmp(&right.0))
        });
        for (city, _, _, _) in cities.into_iter().take(CITIES_PER_COUNTRY) {
            allowed.insert((country.clone(), city));
        }
    }
    buckets.retain(|(country, city), _| allowed.contains(&(country.clone(), city.clone())));

    let mut locations: Vec<LocationBucket> = Vec::new();
    let mut live_cities = Vec::new();
    let mut countries = HashSet::new();

    for (_, (mut bucket, tier)) in buckets {
        bucket.nodes.sort_by(|left, right| {
            transport_priority(left)
                .cmp(&transport_priority(right))
                .then_with(|| left.tspu_throttled_asn.cmp(&right.tspu_throttled_asn))
                .then_with(|| {
                    qualities
                        .get(&left.id)
                        .copied()
                        .unwrap_or(QualityTier::Relaxed)
                        .cmp(
                            &qualities
                                .get(&right.id)
                                .copied()
                                .unwrap_or(QualityTier::Relaxed),
                        )
                })
                .then_with(|| {
                    right
                        .quality_score
                        .partial_cmp(&left.quality_score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| left.latency_ms.cmp(&right.latency_ms))
                .then_with(|| left.id.cmp(&right.id))
        });
        let before = bucket.nodes.len();
        bucket.nodes = select_diverse_bucket(&bucket.nodes, nodes_per_loc_cap);
        stats.dropped_by_bucket_cap += before - bucket.nodes.len();

        let tier_key = format!("tier{}", tier.as_u8());
        *stats
            .tier_bucket_counts
            .entry(tier_key.clone())
            .or_default() += 1;
        *stats.tier_node_counts.entry(tier_key).or_default() += bucket.nodes.len() as u32;
        for node in &bucket.nodes {
            *stats
                .protocol_counts
                .entry(node.protocol.as_str().to_string())
                .or_default() += 1;
            match qualities
                .get(&node.id)
                .copied()
                .unwrap_or(QualityTier::Relaxed)
            {
                QualityTier::Strict => stats.emitted_strict += 1,
                QualityTier::Relaxed => stats.emitted_relaxed += 1,
            }
        }
        countries.insert(bucket.country_code.clone());
        live_cities.push(LiveCity {
            country_code: bucket.country_code.clone(),
            country_name: bucket.country_name.clone(),
            city: bucket.city.clone(),
            tier,
            nodes: bucket.nodes.len() as u32,
            best_latency_ms: bucket
                .nodes
                .iter()
                .map(|node| node.latency_ms)
                .min()
                .unwrap_or(0),
        });
        locations.push(bucket);
    }

    locations.sort_by(|left, right| {
        left.tier
            .cmp(&right.tier)
            .then_with(|| left.country_code.cmp(&right.country_code))
            .then_with(|| left.city.cmp(&right.city))
    });
    live_cities.sort_by(|left, right| {
        left.tier
            .cmp(&right.tier)
            .then_with(|| left.country_code.cmp(&right.country_code))
            .then_with(|| left.city.cmp(&right.city))
    });

    let mut total_nodes = locations
        .iter()
        .map(|location| location.nodes.len() as u32)
        .sum::<u32>();
    if total_nodes as usize > max_nodes_cap {
        let mut ranked: Vec<(usize, usize, QualityTier, f32, u32)> = Vec::new();
        for (location_index, location) in locations.iter().enumerate() {
            for (node_index, node) in location.nodes.iter().enumerate() {
                ranked.push((
                    location_index,
                    node_index,
                    qualities
                        .get(&node.id)
                        .copied()
                        .unwrap_or(QualityTier::Relaxed),
                    node.quality_score,
                    node.latency_ms,
                ));
            }
        }
        ranked.sort_by(|left, right| {
            transport_priority(&locations[left.0].nodes[left.1])
                .cmp(&transport_priority(&locations[right.0].nodes[right.1]))
                .then_with(|| left.2.cmp(&right.2))
                .then_with(|| {
                    right
                        .3
                        .partial_cmp(&left.3)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| left.4.cmp(&right.4))
                .then_with(|| left.0.cmp(&right.0))
                .then_with(|| left.1.cmp(&right.1))
        });
        let mut keep: HashSet<(usize, usize)> = HashSet::new();
        for (location_index, node_index, _, _, _) in ranked.into_iter().take(max_nodes_cap) {
            keep.insert((location_index, node_index));
        }
        for (location_index, location) in locations.iter_mut().enumerate() {
            let mut node_index = 0usize;
            location.nodes.retain(|_| {
                let keep_this = keep.contains(&(location_index, node_index));
                node_index += 1;
                keep_this
            });
        }
        locations.retain(|location| !location.nodes.is_empty());
        total_nodes = locations
            .iter()
            .map(|location| location.nodes.len() as u32)
            .sum::<u32>();
        stats.tier_bucket_counts.clear();
        stats.tier_node_counts.clear();
        stats.protocol_counts.clear();
        stats.emitted_strict = 0;
        stats.emitted_relaxed = 0;
        countries.clear();
        live_cities.clear();
        for location in &locations {
            let tier_key = format!("tier{}", location.tier.as_u8());
            *stats
                .tier_bucket_counts
                .entry(tier_key.clone())
                .or_default() += 1;
            *stats.tier_node_counts.entry(tier_key).or_default() += location.nodes.len() as u32;
            for node in &location.nodes {
                *stats
                    .protocol_counts
                    .entry(node.protocol.as_str().to_string())
                    .or_default() += 1;
                match qualities
                    .get(&node.id)
                    .copied()
                    .unwrap_or(QualityTier::Relaxed)
                {
                    QualityTier::Strict => stats.emitted_strict += 1,
                    QualityTier::Relaxed => stats.emitted_relaxed += 1,
                }
            }
            countries.insert(location.country_code.clone());
            live_cities.push(LiveCity {
                country_code: location.country_code.clone(),
                country_name: location.country_name.clone(),
                city: location.city.clone(),
                tier: location.tier,
                nodes: location.nodes.len() as u32,
                best_latency_ms: location
                    .nodes
                    .iter()
                    .map(|node| node.latency_ms)
                    .min()
                    .unwrap_or(0),
            });
        }
    }
    let mut pruned_single_node = 0usize;
    locations.retain(|location| {
        let distinct_ips: HashSet<String> = location
            .nodes
            .iter()
            .map(|node| {
                if !node.exit_ip.trim().is_empty() {
                    node.exit_ip.trim().to_string()
                } else {
                    node.host.trim().to_string()
                }
            })
            .collect();
        let keep = location.nodes.len() >= 2 && distinct_ips.len() >= 2;
        if !keep {
            pruned_single_node += 1;
        }
        keep
    });
    if pruned_single_node > 0 {
        total_nodes = locations
            .iter()
            .map(|location| location.nodes.len() as u32)
            .sum::<u32>();
        stats.tier_bucket_counts.clear();
        stats.tier_node_counts.clear();
        stats.protocol_counts.clear();
        stats.emitted_strict = 0;
        stats.emitted_relaxed = 0;
        countries.clear();
        live_cities.clear();
        for location in &locations {
            let tier_key = format!("tier{}", location.tier.as_u8());
            *stats
                .tier_bucket_counts
                .entry(tier_key.clone())
                .or_default() += 1;
            *stats.tier_node_counts.entry(tier_key).or_default() += location.nodes.len() as u32;
            for node in &location.nodes {
                *stats
                    .protocol_counts
                    .entry(node.protocol.as_str().to_string())
                    .or_default() += 1;
                match qualities
                    .get(&node.id)
                    .copied()
                    .unwrap_or(QualityTier::Relaxed)
                {
                    QualityTier::Strict => stats.emitted_strict += 1,
                    QualityTier::Relaxed => stats.emitted_relaxed += 1,
                }
            }
            countries.insert(location.country_code.clone());
            live_cities.push(LiveCity {
                country_code: location.country_code.clone(),
                country_name: location.country_name.clone(),
                city: location.city.clone(),
                tier: location.tier,
                nodes: location.nodes.len() as u32,
                best_latency_ms: location
                    .nodes
                    .iter()
                    .map(|node| node.latency_ms)
                    .min()
                    .unwrap_or(0),
            });
        }
    }
    stats.pruned_single_node_locations = pruned_single_node;
    let mut transport_counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut non_throttled = 0usize;
    let mut throttled = 0usize;
    for location in &locations {
        for node in &location.nodes {
            let tag = if node.transport.is_empty() {
                vpn_core::diversity::transport_tag_for(node.protocol, &node.config)
            } else {
                node.transport.clone()
            };
            *transport_counts.entry(tag).or_insert(0) += 1;
            if node.tspu_throttled_asn {
                throttled += 1;
            } else {
                non_throttled += 1;
            }
        }
    }
    stats.transport_counts = transport_counts;
    stats.non_throttled_asn_nodes = non_throttled;
    stats.throttled_asn_nodes = throttled;
    stats.emitted_nodes = total_nodes as usize;
    stats.emitted_locations = locations.len();
    stats.live_country_codes = countries.into_iter().collect();
    stats.live_country_codes.sort();
    stats.live_cities = live_cities;

    let manifest = Manifest {
        schema_version: MANIFEST_SCHEMA_VERSION,
        generated_at: now,
        expires_at: now + 6 * 3600,
        key_id,
        total_locations: locations.len() as u32,
        total_nodes,
        locations,
    };
    (manifest, stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::GeoLocation;
    use crate::parse::NodeDraft;
    use vpn_core::NodeConfig;

    fn tiers() -> Tiers {
        Tiers::load(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tiers.toml"
        )))
        .unwrap()
    }

    fn verified(host: &str, latency: u32, jitter: u32, protocol: ProtocolKind) -> VerifiedNode {
        let config = match protocol {
            ProtocolKind::Trojan | ProtocolKind::Hysteria2 => NodeConfig {
                password: Some("pw".into()),
                tls: Some(true),
                ..NodeConfig::default()
            },
            ProtocolKind::Tuic => NodeConfig {
                uuid: Some("7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90".into()),
                password: Some("pw".into()),
                tls: Some(true),
                ..NodeConfig::default()
            },
            ProtocolKind::Shadowsocks => NodeConfig {
                method: Some("aes-256-gcm".into()),
                password: Some("pw".into()),
                ..NodeConfig::default()
            },
            ProtocolKind::Wireguard => NodeConfig {
                wireguard_private_key: Some("priv".into()),
                wireguard_peer_public_key: Some("peer".into()),
                ..NodeConfig::default()
            },
            ProtocolKind::Masque => NodeConfig {
                username: Some("user".into()),
                password: Some("pw".into()),
                ..NodeConfig::default()
            },
            _ => NodeConfig {
                uuid: Some("7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90".into()),
                tls: Some(true),
                ..NodeConfig::default()
            },
        };
        let draft = NodeDraft::new("test", 0, host, 443, protocol, None, config).unwrap();
        let octet = (host.bytes().map(|byte| byte as u32).sum::<u32>() % 240) + 5;
        VerifiedNode {
            draft,
            latency_ms: latency,
            jitter_ms: jitter,
            readiness_ms: 900,
            throughput_kbps: 1_200,
            exit_ip: format!("203.0.113.{octet}"),
        }
    }

    fn candidate(location: GeoLocation, tier: LocationTier, node: VerifiedNode) -> Candidate {
        Candidate {
            verified: node,
            geo: location,
            tier,
            quality: QualityTier::Strict,
            uptime_ratio: 0.75,
            asn_group: "as-test".into(),
            tspu_throttled_asn: false,
        }
    }

    fn location(city: &str) -> GeoLocation {
        GeoLocation {
            country_code: "DE".into(),
            country_name: "Germany".into(),
            city: city.into(),
        }
    }

    #[test]
    fn score_rewards_lower_latency_and_stronger_protocols() {
        let (fast, _) = quality_score(80, 5, ProtocolKind::VlessReality, 0.9, 450, 1_200);
        let (slow, _) = quality_score(300, 5, ProtocolKind::VlessReality, 0.9, 450, 1_200);
        assert!(fast > slow);
        let (reality, _) = quality_score(120, 5, ProtocolKind::VlessReality, 0.9, 450, 1_200);
        let (openvpn, _) = quality_score(120, 5, ProtocolKind::OpenvpnVpngate, 0.9, 450, 1_200);
        assert!(reality > openvpn);
        let (stable, _) = quality_score(120, 1, ProtocolKind::Trojan, 0.9, 450, 1_200);
        let (jittery, _) = quality_score(120, 120, ProtocolKind::Trojan, 0.9, 450, 1_200);
        assert!(stable > jittery);
    }

    #[test]
    fn distance_tolerant_tier_caps() {
        let tiers = tiers();
        assert_eq!(tiers.latency_cap_ms(LocationTier::Tier1), 350);
        assert_eq!(tiers.latency_cap_ms(LocationTier::Tier2), 500);
        assert_eq!(tiers.latency_cap_ms(LocationTier::Tier3), 650);
        assert_eq!(tiers.latency_cap_ms(LocationTier::Tier4), 650);
    }

    #[test]
    fn assemble_caps_each_bucket_and_is_deterministic() {
        let mut candidates = Vec::new();
        for index in 0..7 {
            candidates.push(candidate(
                location("Frankfurt am Main"),
                LocationTier::Tier1,
                verified(
                    &format!("node{index}.example.com"),
                    40 + index,
                    2,
                    ProtocolKind::VlessReality,
                ),
            ));
        }
        let (manifest, stats) = assemble(
            candidates.clone(),
            &tiers(),
            1_900_000_000,
            "abcdabcdabcdabcd".into(),
        );
        assert_eq!(manifest.total_locations, 1);
        assert_eq!(manifest.total_nodes as usize, NODES_PER_LOCATION);
        assert_eq!(stats.dropped_by_bucket_cap, 7 - NODES_PER_LOCATION);
        let ids_first: Vec<String> = manifest.locations[0]
            .nodes
            .iter()
            .map(|n| n.id.clone())
            .collect();

        let (manifest_again, _) = assemble(
            candidates,
            &tiers(),
            1_900_000_000,
            "abcdabcdabcdabcd".into(),
        );
        let ids_second: Vec<String> = manifest_again.locations[0]
            .nodes
            .iter()
            .map(|n| n.id.clone())
            .collect();
        assert_eq!(ids_first, ids_second);
        manifest.validate(Some("abcdabcdabcdabcd")).unwrap();
    }

    #[test]
    fn emitted_scores_and_uptime_stay_in_range() {
        let candidates = vec![
            candidate(
                location("Tokyo"),
                LocationTier::Tier1,
                verified("tokyo.example.com", 75, 9, ProtocolKind::Hysteria2),
            ),
            candidate(
                location("Tokyo"),
                LocationTier::Tier1,
                verified("tokyo-b.example.com", 80, 9, ProtocolKind::Hysteria2),
            ),
        ];
        let (manifest, _) = assemble(
            candidates,
            &tiers(),
            1_900_000_000,
            "abcdabcdabcdabcd".into(),
        );
        let node = &manifest.locations[0].nodes[0];
        assert!(node.quality_score > 0.0 && node.quality_score <= 1.0);
        assert!(node.uptime_ratio > 0.0 && node.uptime_ratio < 1.0);
        assert_eq!(node.display_name, "Germany · Tokyo · Hysteria 2");
        assert!(node.stealth_capable);
        assert_eq!(node.median_rtt_ms, node.latency_ms);
        assert_eq!(node.throughput_kbps, 1_200);
        assert_eq!(node.protocol, ProtocolKind::Hysteria2);
        assert!(node.jitter_ms <= 100);
    }

    #[test]
    fn latency_over_cap_is_filtered_per_tier() {
        let tiers = tiers();
        assert!(360 > tiers.latency_cap_ms(LocationTier::Tier1));
        assert!(360 <= tiers.latency_cap_ms(LocationTier::Tier2));
    }

    #[test]
    fn bucket_selection_prefers_diverse_transports_over_repeated_legacy_ss() {
        let mut candidates = Vec::new();
        for i in 0..6 {
            let mut c = candidate(
                location("Frankfurt am Main"),
                LocationTier::Tier1,
                verified(
                    &format!("ss{i}.example.com"),
                    40,
                    2,
                    ProtocolKind::Shadowsocks,
                ),
            );
            c.verified.throughput_kbps = 12_000;
            c.quality = QualityTier::Strict;
            candidates.push(c);
        }
        let hy = candidate(
            location("Frankfurt am Main"),
            LocationTier::Tier1,
            verified("hy.example.com", 90, 5, ProtocolKind::Hysteria2),
        );
        let grpc = {
            let mut c = candidate(
                location("Frankfurt am Main"),
                LocationTier::Tier1,
                verified("grpc.example.com", 70, 4, ProtocolKind::VlessReality),
            );
            c.verified.draft.config.network = Some("grpc".into());
            c.verified.draft.config.service_name = Some("svc".into());
            c.verified.draft.config.reality_public_key = Some("pk".into());
            c.verified.draft.config.tls = Some(true);
            c
        };
        candidates.push(hy);
        candidates.push(grpc);
        let (manifest, _) = assemble(
            candidates,
            &tiers(),
            1_900_000_000,
            "abcdabcdabcdabcd".into(),
        );
        let nodes = &manifest.locations[0].nodes;
        assert_eq!(nodes.len(), NODES_PER_LOCATION);
        assert!(nodes.iter().any(|n| n.protocol == ProtocolKind::Hysteria2));
        assert!(nodes.iter().any(|n| n.transport == "grpc"));
        assert_eq!(nodes[0].transport, "grpc");
        assert_eq!(nodes[1].protocol, ProtocolKind::Hysteria2);
    }

    #[test]
    fn single_node_locations_are_pruned_for_two_node_diversity() {
        let solo = vec![candidate(
            location("Tokyo"),
            LocationTier::Tier1,
            verified("solo.example.com", 75, 9, ProtocolKind::Hysteria2),
        )];
        let (manifest, stats) = assemble(solo, &tiers(), 1_900_000_000, "abcdabcdabcdabcd".into());
        assert_eq!(manifest.total_locations, 0);
        assert_eq!(manifest.total_nodes, 0);
        assert_eq!(stats.pruned_single_node_locations, 1);

        let mut same_ip = vec![
            candidate(
                location("Tokyo"),
                LocationTier::Tier1,
                verified("a.example.com", 75, 9, ProtocolKind::Hysteria2),
            ),
            candidate(
                location("Tokyo"),
                LocationTier::Tier1,
                verified("b.example.com", 80, 9, ProtocolKind::Hysteria2),
            ),
        ];
        same_ip[0].verified.exit_ip = "203.0.113.50".into();
        same_ip[1].verified.exit_ip = "203.0.113.50".into();
        let (manifest_same, stats_same) =
            assemble(same_ip, &tiers(), 1_900_000_000, "abcdabcdabcdabcd".into());
        assert_eq!(manifest_same.total_locations, 0);
        assert_eq!(stats_same.pruned_single_node_locations, 1);
    }
}

#[cfg(test)]
mod speed_weight_tests {
    use super::*;

    #[test]
    fn throughput_outweighs_equal_latency_nodes() {
        let fast = quality_score(100, 10, ProtocolKind::Hysteria2, 0.9, 400, 12_000);
        let slow = quality_score(100, 10, ProtocolKind::Hysteria2, 0.9, 400, 1_000);
        assert!(fast.0 > slow.0 + 0.1);
    }
}
