use std::collections::HashSet;
use std::net::Ipv4Addr;

use crate::manifest::{node_stealth_capable, EndpointNode, ProtocolKind};

pub const THROTTLED_PROVIDERS: [&str; 4] = ["cloudflare", "hetzner", "ovh", "digitalocean"];

const THROTTLED_ASNS: [u32; 5] = [13335, 209242, 24940, 16276, 14061];

const CLOUDFLARE_CIDRS: &[(&str, u8)] = &[
    ("173.245.48.0", 20),
    ("103.21.244.0", 22),
    ("103.22.200.0", 22),
    ("103.31.4.0", 22),
    ("141.101.64.0", 18),
    ("108.162.192.0", 18),
    ("190.93.240.0", 20),
    ("188.114.96.0", 20),
    ("197.234.240.0", 22),
    ("198.41.128.0", 17),
    ("162.158.0.0", 15),
    ("162.159.0.0", 16),
    ("104.16.0.0", 13),
    ("104.24.0.0", 14),
    ("172.64.0.0", 13),
    ("131.0.72.0", 21),
];

const HETZNER_CIDRS: &[(&str, u8)] = &[
    ("5.9.0.0", 16),
    ("5.75.128.0", 17),
    ("37.27.0.0", 16),
    ("46.4.0.0", 16),
    ("49.12.0.0", 16),
    ("65.108.0.0", 16),
    ("65.109.0.0", 16),
    ("78.46.0.0", 15),
    ("88.198.0.0", 16),
    ("91.107.128.0", 17),
    ("116.202.0.0", 16),
    ("128.140.0.0", 17),
    ("135.181.0.0", 16),
    ("136.243.0.0", 16),
    ("142.132.128.0", 17),
    ("144.76.0.0", 16),
    ("148.251.0.0", 16),
    ("159.69.0.0", 16),
    ("167.235.0.0", 16),
    ("176.9.0.0", 16),
    ("178.63.0.0", 16),
    ("188.40.0.0", 16),
    ("195.201.0.0", 16),
    ("213.133.96.0", 19),
    ("213.239.192.0", 18),
];

const OVH_CIDRS: &[(&str, u8)] = &[
    ("5.39.0.0", 17),
    ("37.187.0.0", 16),
    ("46.105.0.0", 16),
    ("51.38.0.0", 16),
    ("51.68.0.0", 14),
    ("51.75.0.0", 16),
    ("51.77.0.0", 16),
    ("51.79.0.0", 16),
    ("51.81.0.0", 16),
    ("51.83.0.0", 16),
    ("51.89.0.0", 16),
    ("51.91.0.0", 16),
    ("51.161.0.0", 16),
    ("51.178.0.0", 15),
    ("51.210.0.0", 16),
    ("54.36.0.0", 14),
    ("54.38.0.0", 16),
    ("92.222.0.0", 16),
    ("94.23.0.0", 16),
    ("137.74.0.0", 16),
    ("139.99.0.0", 16),
    ("141.94.0.0", 16),
    ("141.95.0.0", 16),
    ("144.217.0.0", 16),
    ("145.239.0.0", 16),
    ("149.56.0.0", 16),
    ("151.80.0.0", 16),
    ("152.228.128.0", 17),
    ("158.69.0.0", 16),
    ("164.132.0.0", 16),
    ("167.114.0.0", 16),
    ("176.31.0.0", 16),
    ("178.32.0.0", 15),
    ("188.165.0.0", 16),
    ("192.95.0.0", 16),
    ("192.99.0.0", 16),
    ("193.70.0.0", 16),
    ("198.27.64.0", 18),
    ("213.186.32.0", 19),
    ("213.251.128.0", 18),
    ("217.182.0.0", 16),
    ("91.121.0.0", 16),
];

const DIGITALOCEAN_CIDRS: &[(&str, u8)] = &[
    ("45.55.0.0", 16),
    ("46.101.0.0", 16),
    ("68.183.0.0", 16),
    ("104.131.0.0", 16),
    ("104.236.0.0", 16),
    ("107.170.0.0", 16),
    ("134.122.0.0", 16),
    ("138.68.0.0", 16),
    ("139.59.0.0", 16),
    ("143.110.0.0", 16),
    ("143.198.0.0", 16),
    ("146.190.0.0", 16),
    ("157.230.0.0", 16),
    ("157.245.0.0", 16),
    ("159.65.0.0", 16),
    ("159.89.0.0", 16),
    ("159.223.0.0", 16),
    ("161.35.0.0", 16),
    ("162.243.0.0", 16),
    ("164.90.0.0", 16),
    ("165.22.0.0", 16),
    ("165.227.0.0", 16),
    ("167.71.0.0", 16),
    ("167.99.0.0", 16),
    ("167.172.0.0", 16),
    ("174.138.0.0", 16),
    ("178.62.0.0", 16),
    ("178.128.0.0", 16),
    ("188.166.0.0", 16),
    ("192.34.56.0", 21),
    ("192.241.128.0", 17),
    ("198.199.64.0", 18),
    ("198.211.96.0", 19),
    ("206.189.0.0", 16),
    ("207.154.192.0", 18),
    ("209.97.128.0", 18),
];

fn ipv4_u32(ip: &str) -> Option<u32> {
    ip.trim().parse::<Ipv4Addr>().ok().map(u32::from)
}

fn in_cidrs(ip: &str, cidrs: &[(&str, u8)]) -> bool {
    let Some(value) = ipv4_u32(ip) else {
        return false;
    };
    cidrs.iter().any(|(base, prefix)| {
        let mask = if *prefix == 0 {
            0
        } else {
            u32::MAX << (32 - *prefix)
        };
        ipv4_u32(base).is_some_and(|b| (value & mask) == (b & mask))
    })
}

pub fn static_throttled_provider(ip: &str) -> Option<&'static str> {
    if in_cidrs(ip, CLOUDFLARE_CIDRS) {
        return Some("cloudflare");
    }
    if in_cidrs(ip, HETZNER_CIDRS) {
        return Some("hetzner");
    }
    if in_cidrs(ip, OVH_CIDRS) {
        return Some("ovh");
    }
    if in_cidrs(ip, DIGITALOCEAN_CIDRS) {
        return Some("digitalocean");
    }
    None
}

pub fn provider_slug_for_org(org: &str) -> Option<&'static str> {
    let lower = org.to_ascii_lowercase();
    if lower.contains("cloudflare") {
        return Some("cloudflare");
    }
    if lower.contains("hetzner") {
        return Some("hetzner");
    }
    if lower.contains("ovh") {
        return Some("ovh");
    }
    if lower.contains("digitalocean") || lower.contains("digital ocean") {
        return Some("digitalocean");
    }
    if lower.contains("amazon") || lower.contains("aws") {
        return Some("aws");
    }
    if lower.contains("google") {
        return Some("google");
    }
    if lower.contains("microsoft") || lower.contains("azure") {
        return Some("azure");
    }
    if lower.contains("oracle") {
        return Some("oracle");
    }
    if lower.contains("linode") || lower.contains("akamai") {
        return Some("linode");
    }
    if lower.contains("vultr") || lower.contains("choopa") {
        return Some("vultr");
    }
    if lower.contains("m247") {
        return Some("m247");
    }
    if lower.contains("contabo") {
        return Some("contabo");
    }
    if lower.contains("leaseweb") {
        return Some("leaseweb");
    }
    if lower.contains("scaleway") || lower.contains("online s.a.s") {
        return Some("scaleway");
    }
    if lower.contains("netcup") {
        return Some("netcup");
    }
    None
}

pub fn is_tspu_throttled_asn_number(asn: u32) -> bool {
    THROTTLED_ASNS.contains(&asn)
}

pub fn is_throttled_slug(slug: &str) -> bool {
    THROTTLED_PROVIDERS.contains(&slug)
}

pub fn static_asn_group(ip: &str) -> Option<(String, bool)> {
    static_throttled_provider(ip).map(|slug| (slug.to_string(), true))
}

pub fn format_asn_group(asn: u32, org: &str) -> (String, bool) {
    let slug = provider_slug_for_org(org)
        .map(str::to_string)
        .unwrap_or_else(|| format!("as{asn}"));
    let throttled = is_tspu_throttled_asn_number(asn) || is_throttled_slug(&slug);
    if slug.starts_with("as") {
        (slug, throttled)
    } else {
        (format!("as{asn}:{slug}"), throttled)
    }
}

pub fn transport_tag_for(protocol: ProtocolKind, config: &crate::manifest::NodeConfig) -> String {
    match config.network.as_deref() {
        Some("grpc") => return "grpc".into(),
        Some("ws") => return "ws".into(),
        Some("httpupgrade") => return "httpupgrade".into(),
        Some("http") => return "http".into(),
        _ => {}
    }
    match protocol {
        ProtocolKind::Hysteria2 => "quic_hysteria2".into(),
        ProtocolKind::Tuic => "tuic".into(),
        ProtocolKind::Shadowsocks => {
            if config
                .method
                .as_deref()
                .is_some_and(|method| method.starts_with("2022-"))
            {
                "ss2022".into()
            } else {
                "ss_legacy".into()
            }
        }
        ProtocolKind::Trojan => "trojan_tls".into(),
        ProtocolKind::VlessReality => {
            if config
                .flow
                .as_deref()
                .is_some_and(|flow| flow.contains("vision"))
            {
                "tcp_vision".into()
            } else {
                "tcp".into()
            }
        }
        ProtocolKind::Wireguard => "wireguard".into(),
        ProtocolKind::OpenvpnVpngate => "openvpn".into(),
        ProtocolKind::Masque => "masque".into(),
    }
}

pub fn has_non_raw_transport(config: &crate::manifest::NodeConfig) -> bool {
    matches!(
        config.network.as_deref(),
        Some("grpc" | "ws" | "httpupgrade")
    )
}

pub fn is_stealth_ladder_candidate(node: &EndpointNode) -> bool {
    if node.config.insecure == Some(true) {
        return false;
    }
    match node.protocol {
        ProtocolKind::VlessReality
        | ProtocolKind::Hysteria2
        | ProtocolKind::Tuic
        | ProtocolKind::Trojan => true,
        ProtocolKind::Shadowsocks => node
            .config
            .method
            .as_deref()
            .is_some_and(|method| method.starts_with("2022-")),
        ProtocolKind::Wireguard | ProtocolKind::OpenvpnVpngate | ProtocolKind::Masque => false,
    }
}

pub fn ladder_tier(node: &EndpointNode) -> u8 {
    match node.protocol {
        ProtocolKind::VlessReality
            if node.config.reality_public_key.is_some() && has_non_raw_transport(&node.config) =>
        {
            1
        }
        ProtocolKind::Hysteria2 => 2,
        ProtocolKind::VlessReality
            if node.config.reality_public_key.is_some()
                && node
                    .config
                    .flow
                    .as_deref()
                    .is_some_and(|flow| flow.contains("vision")) =>
        {
            3
        }
        ProtocolKind::VlessReality
            if (node.config.tls == Some(true) || node.config.sni.is_some()) =>
        {
            if node.config.reality_public_key.is_some() && !has_non_raw_transport(&node.config) {
                3
            } else {
                4
            }
        }
        ProtocolKind::Trojan => 4,
        ProtocolKind::Shadowsocks | ProtocolKind::Tuic => 5,
        _ => 5,
    }
}

pub fn node_asn_key(node: &EndpointNode) -> String {
    if !node.asn_group.trim().is_empty() {
        return node.asn_group.trim().to_string();
    }
    let ip = if node.exit_ip.trim().parse::<Ipv4Addr>().is_ok() {
        node.exit_ip.trim()
    } else {
        node.host.trim()
    };
    if let Some((group, _)) = static_asn_group(ip) {
        return group;
    }
    format!("host:{}", node.host.to_ascii_lowercase())
}

pub fn node_is_throttled(node: &EndpointNode) -> bool {
    if node.tspu_throttled_asn {
        return true;
    }
    let ip = if node.exit_ip.trim().parse::<Ipv4Addr>().is_ok() {
        node.exit_ip.trim()
    } else {
        node.host.trim()
    };
    static_throttled_provider(ip).is_some()
        || static_throttled_provider(&node.host).is_some()
        || THROTTLED_PROVIDERS
            .iter()
            .any(|slug| node.asn_group.contains(&format!(":{slug}")) || node.asn_group == *slug)
}

pub fn node_transport_key(node: &EndpointNode) -> String {
    if !node.transport.trim().is_empty() {
        node.transport.trim().to_string()
    } else {
        transport_tag_for(node.protocol, &node.config)
    }
}

pub fn build_stealth_ladder(nodes: &[EndpointNode]) -> Vec<EndpointNode> {
    let mut pool: Vec<EndpointNode> = nodes
        .iter()
        .filter(|node| is_stealth_ladder_candidate(node))
        .cloned()
        .collect();
    pool.sort_by(|a, b| {
        ladder_tier(a)
            .cmp(&ladder_tier(b))
            .then_with(|| node_is_throttled(a).cmp(&node_is_throttled(b)))
            .then_with(|| {
                b.quality_score
                    .partial_cmp(&a.quality_score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| b.throughput_kbps.cmp(&a.throughput_kbps))
    });

    let mut ordered: Vec<EndpointNode> = Vec::new();
    let mut used_ids: HashSet<String> = HashSet::new();
    let mut used_asns: HashSet<String> = HashSet::new();
    let mut used_hosts: HashSet<String> = HashSet::new();

    for target_tier in 1u8..=5u8 {
        let mut candidates: Vec<EndpointNode> = pool
            .iter()
            .filter(|node| ladder_tier(node) == target_tier && !used_ids.contains(&node.id))
            .cloned()
            .collect();
        if candidates.is_empty() {
            continue;
        }
        candidates.sort_by(|a, b| {
            let score = |node: &EndpointNode| -> u8 {
                let ip_key = if node.exit_ip.trim().is_empty() {
                    &node.host
                } else {
                    node.exit_ip.trim()
                };
                let mut s = 0u8;
                if used_hosts.contains(ip_key) {
                    s += 4;
                }
                if used_asns.contains(&node_asn_key(node)) {
                    s += 2;
                }
                if node_is_throttled(node) {
                    s += 1;
                }
                s
            };
            score(a).cmp(&score(b)).then_with(|| {
                b.quality_score
                    .partial_cmp(&a.quality_score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        });
        if let Some(pick) = candidates.into_iter().next() {
            used_asns.insert(node_asn_key(&pick));
            let ip_key = if pick.exit_ip.trim().is_empty() {
                pick.host.clone()
            } else {
                pick.exit_ip.trim().to_string()
            };
            used_hosts.insert(ip_key);
            used_ids.insert(pick.id.clone());
            ordered.push(pick);
        }
    }

    let mut tail: Vec<EndpointNode> = pool
        .into_iter()
        .filter(|node| !used_ids.contains(&node.id))
        .collect();
    tail.sort_by(|a, b| {
        node_is_throttled(a)
            .cmp(&node_is_throttled(b))
            .then_with(|| ladder_tier(a).cmp(&ladder_tier(b)))
            .then_with(|| {
                b.quality_score
                    .partial_cmp(&a.quality_score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    for node in tail {
        let ip_key = if node.exit_ip.trim().is_empty() {
            node.host.clone()
        } else {
            node.exit_ip.trim().to_string()
        };
        if used_hosts.contains(&ip_key) && !ordered.is_empty() {
            continue;
        }
        used_hosts.insert(ip_key);
        ordered.push(node);
    }
    ordered
}

pub fn next_diverse_index(
    nodes: &[EndpointNode],
    current_index: usize,
    quarantined_ids: &HashSet<String>,
) -> Option<usize> {
    let current = nodes.get(current_index)?;
    let current_asn = node_asn_key(current);
    let current_transport = node_transport_key(current);
    let mut best: Option<(u8, usize)> = None;
    for offset in 1..nodes.len() {
        let index = (current_index + offset) % nodes.len();
        let candidate = &nodes[index];
        if quarantined_ids.contains(&candidate.id) || candidate.host == current.host {
            continue;
        }
        let mut rank = 0u8;
        if node_asn_key(candidate) == current_asn {
            rank += 1;
        }
        if node_transport_key(candidate) == current_transport
            && candidate.protocol == current.protocol
        {
            rank += 2;
        }
        if node_is_throttled(candidate) {
            rank += 4;
        }
        let better = match best {
            None => true,
            Some((best_rank, best_index)) => {
                rank < best_rank || (rank == best_rank && index < best_index)
            }
        };
        if better {
            best = Some((rank, index));
        }
        if rank == 0 && best.is_some_and(|(r, _)| r == 0) {
            break;
        }
    }
    best.map(|(_, index)| index)
}

pub fn manifest_stealth_count(nodes: impl Iterator<Item = EndpointNode>) -> usize {
    nodes
        .filter(|node| node.stealth_capable || node_stealth_capable(node.protocol, &node.config))
        .count()
}

pub fn race_class(node: &EndpointNode) -> u8 {
    match node.protocol {
        ProtocolKind::Hysteria2 | ProtocolKind::Tuic => 2,
        ProtocolKind::VlessReality if has_non_raw_transport(&node.config) => 3,
        ProtocolKind::VlessReality | ProtocolKind::Trojan => 4,
        _ => 5,
    }
}

pub fn class_name(class: u8) -> &'static str {
    match class {
        1 => "warp",
        2 => "quic",
        3 => "nonraw-reality",
        4 => "record-fragment",
        _ => "fallback",
    }
}

pub fn is_race_candidate(node: &EndpointNode) -> bool {
    race_class(node) <= 4 && node.config.insecure != Some(true) && !node_is_throttled(node)
}

pub fn select_race_nodes(nodes: &[EndpointNode], limit_per_class: usize) -> Vec<EndpointNode> {
    let per_class = limit_per_class.max(1);
    let mut buckets: std::collections::BTreeMap<u8, Vec<&EndpointNode>> =
        std::collections::BTreeMap::new();
    for node in nodes {
        let class = race_class(node);
        if class > 4 || node.config.insecure == Some(true) {
            continue;
        }
        buckets.entry(class).or_default().push(node);
    }
    let mut picked: Vec<EndpointNode> = Vec::new();
    let mut seen_ips: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut seen_asns: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (_class, mut list) in buckets {
        list.sort_by(|a, b| {
            node_is_throttled(a)
                .cmp(&node_is_throttled(b))
                .then_with(|| {
                    b.quality_score
                        .partial_cmp(&a.quality_score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| a.latency_ms.cmp(&b.latency_ms))
                .then_with(|| a.id.cmp(&b.id))
        });
        let mut count = 0usize;
        for node in list {
            if count >= per_class {
                break;
            }
            let ip_key = if !node.exit_ip.is_empty() {
                node.exit_ip.clone()
            } else {
                node.host.clone()
            };
            if seen_ips.contains(&ip_key) {
                continue;
            }
            let asn = node_asn_key(node);
            if !asn.is_empty() && seen_asns.contains(&asn) && count > 0 {
                continue;
            }
            seen_ips.insert(ip_key);
            if !asn.is_empty() {
                seen_asns.insert(asn);
            }
            picked.push(node.clone());
            count += 1;
        }
    }
    picked
}

pub fn select_country_race_nodes(nodes: &[EndpointNode]) -> Vec<EndpointNode> {
    let eligible_pool: Vec<&EndpointNode> = nodes
        .iter()
        .filter(|node| node.config.insecure != Some(true) && !node_is_throttled(node))
        .collect();
    let Some(anchor) = eligible_pool.first().copied() else {
        return Vec::new();
    };
    let country = anchor
        .display_name
        .split(" · ")
        .next()
        .unwrap_or("")
        .to_string();
    let mut ordered: Vec<&EndpointNode> = vec![anchor];
    let mut seen_ids: std::collections::HashSet<&str> = std::collections::HashSet::new();
    seen_ids.insert(anchor.id.as_str());
    let mut classes: std::collections::HashSet<u8> = std::collections::HashSet::new();
    classes.insert(race_class(anchor));
    for node in eligible_pool.iter().skip(1) {
        if ordered.len() >= 4 {
            break;
        }
        if !country.is_empty() && node.display_name.split(" · ").next() != Some(country.as_str()) {
            continue;
        }
        if seen_ids.contains(node.id.as_str()) {
            continue;
        }
        let class = race_class(node);
        if classes.contains(&class) && ordered.len() >= 2 {
            continue;
        }
        seen_ids.insert(node.id.as_str());
        classes.insert(class);
        ordered.push(node);
    }
    for node in eligible_pool.iter().skip(1) {
        if ordered.len() >= 4 {
            break;
        }
        if seen_ids.contains(node.id.as_str()) {
            continue;
        }
        if !country.is_empty() && node.display_name.split(" · ").next() != Some(country.as_str()) {
            continue;
        }
        seen_ids.insert(node.id.as_str());
        ordered.push(node);
    }
    ordered.into_iter().cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::NodeConfig;

    fn sample(
        id: &str,
        host: &str,
        exit_ip: &str,
        protocol: ProtocolKind,
        config: NodeConfig,
    ) -> EndpointNode {
        EndpointNode {
            id: id.into(),
            host: host.into(),
            port: 443,
            protocol,
            display_name: format!("Test · City · {id}"),
            credential_hash: "a".repeat(64),
            latency_ms: 60,
            ci_latency_ms: 60,
            median_rtt_ms: 60,
            jitter_ms: 5,
            uptime_ratio: 0.99,
            packet_stability: 0.99,
            quality_score: 0.8,
            throughput_kbps: 5000,
            stealth_capable: node_stealth_capable(protocol, &config),
            exit_ip: exit_ip.into(),
            verified_at: 0,
            transport: String::new(),
            asn_group: String::new(),
            tspu_throttled_asn: false,
            config,
        }
    }

    fn vless(network: Option<&str>, flow: Option<&str>, reality: bool) -> NodeConfig {
        NodeConfig {
            uuid: Some("00000000-0000-0000-0000-000000000001".into()),
            network: network.map(str::to_string),
            flow: flow.map(str::to_string),
            reality_public_key: if reality { Some("pubkey".into()) } else { None },
            tls: Some(true),
            ..NodeConfig::default()
        }
    }

    #[test]
    fn throttled_cidrs_flag_cloudflare_hetzner_ovh_do_only() {
        assert_eq!(static_throttled_provider("104.21.5.9"), Some("cloudflare"));
        assert_eq!(
            static_throttled_provider("162.159.140.5"),
            Some("cloudflare")
        );
        assert_eq!(static_throttled_provider("5.75.140.2"), Some("hetzner"));
        assert_eq!(static_throttled_provider("51.75.10.20"), Some("ovh"));
        assert_eq!(
            static_throttled_provider("167.71.10.20"),
            Some("digitalocean")
        );
        assert_eq!(static_throttled_provider("203.0.113.7"), None);
        assert_eq!(static_throttled_provider("185.220.101.4"), None);
    }

    #[test]
    fn transport_tags_cover_all_prompt_categories() {
        assert_eq!(
            transport_tag_for(ProtocolKind::VlessReality, &vless(Some("grpc"), None, true)),
            "grpc"
        );
        assert_eq!(
            transport_tag_for(ProtocolKind::VlessReality, &vless(Some("ws"), None, true)),
            "ws"
        );
        assert_eq!(
            transport_tag_for(
                ProtocolKind::VlessReality,
                &vless(Some("httpupgrade"), None, true)
            ),
            "httpupgrade"
        );
        assert_eq!(
            transport_tag_for(
                ProtocolKind::VlessReality,
                &vless(None, Some("xtls-rprx-vision"), true),
            ),
            "tcp_vision"
        );
        assert_eq!(
            transport_tag_for(ProtocolKind::Hysteria2, &NodeConfig::default()),
            "quic_hysteria2"
        );
        assert_eq!(
            transport_tag_for(ProtocolKind::Tuic, &NodeConfig::default()),
            "tuic"
        );
        assert_eq!(
            transport_tag_for(
                ProtocolKind::Shadowsocks,
                &NodeConfig {
                    method: Some("2022-blake3-aes-128-gcm".into()),
                    ..NodeConfig::default()
                }
            ),
            "ss2022"
        );
    }

    #[test]
    fn stealth_ladder_orders_slots_demotes_throttled_and_excludes_dead_protocols() {
        let hy2_cfg = NodeConfig {
            password: Some("pw".into()),
            tls: Some(true),
            ..NodeConfig::default()
        };
        let ss22_cfg = NodeConfig {
            method: Some("2022-blake3-aes-128-gcm".into()),
            password: Some("pw".into()),
            ..NodeConfig::default()
        };
        let legacy_ss_cfg = NodeConfig {
            method: Some("aes-256-gcm".into()),
            password: Some("pw".into()),
            ..NodeConfig::default()
        };
        let trojan_cfg = NodeConfig {
            password: Some("pw".into()),
            tls: Some(true),
            network: Some("ws".into()),
            ..NodeConfig::default()
        };
        let mut nodes = vec![
            sample(
                "legacy-ss",
                "185.100.1.1",
                "185.100.1.1",
                ProtocolKind::Shadowsocks,
                legacy_ss_cfg,
            ),
            sample(
                "ss22",
                "185.100.2.1",
                "185.100.2.1",
                ProtocolKind::Shadowsocks,
                ss22_cfg,
            ),
            sample(
                "vision-cf",
                "104.21.9.9",
                "104.21.9.9",
                ProtocolKind::VlessReality,
                vless(None, Some("xtls-rprx-vision"), true),
            ),
            sample(
                "trojan-ws",
                "185.100.4.1",
                "185.100.4.1",
                ProtocolKind::Trojan,
                trojan_cfg,
            ),
            sample(
                "vision-clean",
                "185.100.3.1",
                "185.100.3.1",
                ProtocolKind::VlessReality,
                vless(None, Some("xtls-rprx-vision"), true),
            ),
            sample(
                "hy2",
                "185.100.5.1",
                "185.100.5.1",
                ProtocolKind::Hysteria2,
                hy2_cfg,
            ),
            sample(
                "grpc-reality-hetzner",
                "5.75.140.50",
                "5.75.140.50",
                ProtocolKind::VlessReality,
                vless(Some("grpc"), None, true),
            ),
            sample(
                "grpc-reality-clean",
                "185.100.6.1",
                "185.100.6.1",
                ProtocolKind::VlessReality,
                vless(Some("grpc"), None, true),
            ),
            sample(
                "wg",
                "185.100.7.1",
                "185.100.7.1",
                ProtocolKind::Wireguard,
                NodeConfig::default(),
            ),
        ];
        nodes[0].config.insecure = None;
        let ladder = build_stealth_ladder(&nodes);
        let ids: Vec<&str> = ladder.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids[0], "grpc-reality-clean");
        assert_eq!(ids[1], "hy2");
        assert_eq!(ids[2], "vision-clean");
        assert!(ids.contains(&"trojan-ws"));
        assert!(ids.contains(&"ss22"));
        assert!(!ids.contains(&"legacy-ss"));
        assert!(!ids.contains(&"wg"));
        assert!(
            ids.iter()
                .position(|x| *x == "grpc-reality-hetzner")
                .unwrap()
                > ids.iter().position(|x| *x == "trojan-ws").unwrap()
        );
    }

    #[test]
    fn race_class_maps_protocols_and_selection_is_diverse() {
        let hy2 = sample(
            "hy2",
            "203.0.113.20",
            "203.0.113.20",
            ProtocolKind::Hysteria2,
            NodeConfig {
                password: Some("x".into()),
                ..NodeConfig::default()
            },
        );
        let tuic = sample(
            "tuic",
            "203.0.113.21",
            "203.0.113.21",
            ProtocolKind::Tuic,
            NodeConfig {
                uuid: Some("u".into()),
                password: Some("x".into()),
                tls: Some(true),
                ..NodeConfig::default()
            },
        );
        let grpc = sample(
            "grpc",
            "203.0.113.22",
            "203.0.113.22",
            ProtocolKind::VlessReality,
            vless(Some("grpc"), None, true),
        );
        let vision = sample(
            "vision",
            "203.0.113.23",
            "203.0.113.23",
            ProtocolKind::VlessReality,
            vless(None, Some("xtls-rprx-vision"), true),
        );
        let trojan = sample(
            "trojan-ws",
            "203.0.113.24",
            "203.0.113.24",
            ProtocolKind::Trojan,
            NodeConfig {
                password: Some("x".into()),
                tls: Some(true),
                network: Some("ws".into()),
                ..NodeConfig::default()
            },
        );
        let legacy = sample(
            "legacy",
            "203.0.113.25",
            "203.0.113.25",
            ProtocolKind::Shadowsocks,
            NodeConfig {
                method: Some("aes-256-gcm".into()),
                password: Some("x".into()),
                ..NodeConfig::default()
            },
        );
        assert_eq!(race_class(&hy2), 2);
        assert_eq!(race_class(&tuic), 2);
        assert_eq!(race_class(&grpc), 3);
        assert_eq!(race_class(&vision), 4);
        assert_eq!(race_class(&trojan), 4);
        assert_eq!(race_class(&legacy), 5);
        let mut hybrid = sample(
            "hybrid",
            "203.0.113.26",
            "203.0.113.26",
            ProtocolKind::VlessReality,
            vless(Some("ws"), None, true),
        );
        hybrid.quality_score = 0.1;
        let picked = select_race_nodes(
            &[
                legacy.clone(),
                vision.clone(),
                grpc.clone(),
                hy2.clone(),
                hybrid,
            ],
            1,
        );
        let classes: Vec<u8> = picked.iter().map(race_class).collect();
        assert!(classes.contains(&2) && classes.contains(&3) && classes.contains(&4));
        assert!(!picked.iter().any(|node| node.id == "legacy"));
        assert_eq!(picked.len(), 3);

        let same_a = sample(
            "country-a",
            "203.0.113.30",
            "203.0.113.30",
            ProtocolKind::VlessReality,
            vless(Some("grpc"), None, true),
        );
        let same_b = sample(
            "country-b",
            "203.0.113.31",
            "203.0.113.31",
            ProtocolKind::VlessReality,
            vless(Some("ws"), None, true),
        );
        let mut other = sample(
            "other-c",
            "203.0.113.32",
            "203.0.113.32",
            ProtocolKind::Hysteria2,
            NodeConfig {
                password: Some("x".into()),
                ..NodeConfig::default()
            },
        );
        other.display_name = "Otherland · X · other-c".into();
        let country_pick = select_country_race_nodes(&[same_a, same_b, other.clone()]);
        assert_eq!(country_pick.len(), 2);
        assert!(country_pick
            .iter()
            .all(|node| node.display_name.contains(" · City · ")));

        let mut legacy_a = sample(
            "legacy-mx-a",
            "198.51.100.10",
            "198.51.100.10",
            ProtocolKind::Shadowsocks,
            NodeConfig {
                method: Some("aes-256-gcm".into()),
                password: Some("x".into()),
                ..NodeConfig::default()
            },
        );
        legacy_a.display_name = "Mexico · Mexico City · legacy-mx-a".into();
        let mut legacy_b = legacy_a.clone();
        legacy_b.id = "legacy-mx-b".into();
        legacy_b.host = "198.51.100.11".into();
        legacy_b.exit_ip = "198.51.100.11".into();
        legacy_b.display_name = "Mexico · Mexico City · legacy-mx-b".into();
        let legacy_pick = select_country_race_nodes(&[legacy_a, legacy_b, other.clone()]);
        assert_eq!(legacy_pick.len(), 2);
        assert!(legacy_pick
            .iter()
            .all(|node| node.display_name.starts_with("Mexico")));
        assert!(legacy_pick.iter().any(|node| node.id == "legacy-mx-a"));
        assert!(legacy_pick.iter().any(|node| node.id == "legacy-mx-b"));
    }

    #[test]
    fn next_diverse_index_prefers_new_ip_asn_and_transport() {
        let a = sample(
            "a",
            "10.0.0.1",
            "10.0.0.1",
            ProtocolKind::VlessReality,
            vless(None, None, true),
        );
        let b_same_host = sample(
            "b",
            "10.0.0.1",
            "10.0.0.1",
            ProtocolKind::Hysteria2,
            NodeConfig {
                password: Some("x".into()),
                ..NodeConfig::default()
            },
        );
        let mut c_same_asn_same_proto = sample(
            "c",
            "10.0.0.2",
            "10.0.0.2",
            ProtocolKind::VlessReality,
            vless(None, None, true),
        );
        c_same_asn_same_proto.asn_group = node_asn_key(&a);
        let mut d_new_asn_proto = sample(
            "d",
            "10.0.1.2",
            "10.0.1.2",
            ProtocolKind::Hysteria2,
            NodeConfig {
                password: Some("x".into()),
                ..NodeConfig::default()
            },
        );
        d_new_asn_proto.asn_group = "as9999:other".into();
        let nodes = vec![a, b_same_host, c_same_asn_same_proto, d_new_asn_proto];
        assert_eq!(next_diverse_index(&nodes, 0, &HashSet::new()), Some(3));
    }
}
