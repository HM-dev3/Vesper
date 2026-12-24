use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use tracing::{debug, info};
use vpn_core::MANIFEST_SCHEMA_VERSION;

use crate::config::{self, Tiers};
use crate::emit::{self, EmitResult};
use crate::geo::GeoResolver;
use crate::ingest;
use crate::parse::NodeDraft;
use crate::rank;
use crate::report::{self, HealthReport, ManifestHealth, SourceHealth, TierHealth, Totals};
use crate::schedule;
use crate::sign::Signer;
use crate::uptime::UptimeState;
use crate::verify::{self, Verifier};

pub struct RunOptions {
    pub sources_path: PathBuf,
    pub tiers_path: PathBuf,
    pub limit_per_source: usize,
    pub out_dir: PathBuf,
    pub sing_box: Option<PathBuf>,
    pub mmdb: PathBuf,
    pub state_dir: PathBuf,
    pub signing_key: Option<PathBuf>,
    pub workers: usize,
    pub verify_budget: Duration,
    pub max_verify: usize,
    pub reach_timeout: Duration,
    pub nodes_per_location: usize,
    pub max_emit_nodes: usize,
}

pub struct RunOutcome {
    pub report: HealthReport,
    pub health_path: PathBuf,
    pub emitted: EmitResult,
    pub verified_nodes: usize,
    pub emitted_locations: usize,
    pub emitted_nodes: usize,
    pub verified_locations: usize,
}

pub async fn execute(options: RunOptions) -> Result<RunOutcome> {
    let started = Instant::now();
    let generated_at = crate::unix_now();

    let sources = config::load_sources(&options.sources_path)?;
    let tiers = Tiers::load(&options.tiers_path)?;
    let signer = Signer::load(options.signing_key.as_deref())?;
    let verifier = Arc::new(Verifier::detect(options.sing_box.clone()).await?);
    let geo = GeoResolver::open(&options.mmdb)?;
    let local_ip = verify::local_exit_ip()
        .await
        .context("could not determine the local public IP; refusing to trust exit IPs")?;

    let mut warnings: Vec<String> = Vec::new();
    let state_path = options.state_dir.join("uptime.json");
    let mut uptime = match UptimeState::load(&state_path) {
        Ok(state) => state,
        Err(error) => {
            warnings.push(format!(
                "uptime state was unreadable and has been reset: {error:#}"
            ));
            UptimeState::empty(&state_path)
        }
    };

    info!(
        sources = sources.len(),
        limit_per_source = options.limit_per_source,
        "fetching public sources"
    );
    let ingest = ingest::ingest(&sources, options.limit_per_source).await;
    let fetched_sources = ingest
        .stats
        .iter()
        .filter(|stat| stat.error.is_none())
        .count();
    for stat in &ingest.stats {
        if let Some(error) = &stat.error {
            warnings.push(format!("source {} unavailable: {error}", stat.id));
        }
    }
    if fetched_sources == 0 {
        bail!(
            "all {} sources failed; refusing to publish a directory",
            sources.len()
        );
    }
    if ingest.drafts.is_empty() {
        bail!("no usable nodes were parsed from the live sources; refusing to publish");
    }

    info!(
        nodes = ingest.drafts.len(),
        "starting stage 1 reachability filter"
    );
    let stage1 = verify::stage1_filter(&ingest.drafts, 128, options.reach_timeout).await;
    let mut rejections: BTreeMap<String, u64> = BTreeMap::new();
    let mut reachable: Vec<(NodeDraft, Option<crate::geo::GeoLocation>)> = Vec::new();
    let mut scheduling_buckets: HashSet<(String, String)> = HashSet::new();
    for (index, result) in stage1 {
        match result {
            Ok(resolved_ip) => {
                if let Some(node) = ingest.drafts.get(index) {
                    let hint = geo.lookup_lenient(&resolved_ip.to_string());
                    if let Some(location) = hint.as_ref() {
                        scheduling_buckets
                            .insert((location.country_code.clone(), location.city.clone()));
                    }
                    reachable.push((node.clone(), hint));
                }
            }
            Err(rejection) => {
                debug!(
                    node = %ingest.drafts[index].host,
                    code = rejection.code,
                    detail = %rejection.detail,
                    "stage 1 rejected"
                );
                bump(&mut rejections, rejection.code);
            }
        }
    }
    let stage1_passed = reachable.len();
    let pre_geo_buckets = scheduling_buckets.len();
    info!(passed = stage1_passed, pre_geo_buckets, "stage 1 complete");

    reachable.retain(|(node, _)| {
        !matches!(
            node.protocol,
            vpn_core::ProtocolKind::OpenvpnVpngate | vpn_core::ProtocolKind::Masque
        )
    });
    let to_verify = schedule::schedule(reachable, &tiers, options.max_verify);
    let verification_skipped = stage1_passed.saturating_sub(to_verify.len());

    info!(
        candidates = to_verify.len(),
        skipped = verification_skipped,
        workers = options.workers,
        "starting end-to-end sing-box verification"
    );
    let outcomes = verify::verify_all(
        verifier.clone(),
        to_verify,
        options.workers,
        options.verify_budget,
        local_ip.clone(),
    )
    .await;

    // Confirmation pass: a public server that answers once can still be flaky
    // or overloaded. Every first-pass survivor is re-verified through a fresh
    // tunnel at lower concurrency (less self-inflicted contention), and only
    // servers that pass BOTH runs are ever shipped to users.
    let first_pass_ok: Vec<NodeDraft> = outcomes
        .iter()
        .filter_map(|outcome| match &outcome.result {
            Ok(node) => Some(node.draft.clone()),
            Err(_) => None,
        })
        .collect();
    let first_pass_count = first_pass_ok.len();
    let confirm_workers = (options.workers / 4)
        .clamp(3, 8)
        .min(options.workers.max(1));
    let confirm_budget = (options.verify_budget * 2 / 3).max(Duration::from_secs(300));
    info!(
        candidates = first_pass_count,
        workers = confirm_workers,
        "starting confirmation pass"
    );
    let confirm_outcomes = verify::verify_all(
        verifier.clone(),
        first_pass_ok,
        confirm_workers,
        confirm_budget,
        local_ip,
    )
    .await;
    let mut confirm_results: std::collections::HashMap<String, _> = confirm_outcomes
        .into_iter()
        .map(|outcome| (outcome.node_id, outcome.result))
        .collect();
    info!(
        first_pass = first_pass_count,
        confirmed = confirm_results
            .values()
            .filter(|result| result.is_ok())
            .count(),
        "confirmation pass complete"
    );

    let mut verified = Vec::new();
    let mut uptime_attempts: Vec<(String, bool)> = Vec::new();
    for outcome in outcomes {
        let node_id = outcome.node_id.clone();
        match outcome.result {
            Ok(first) => match confirm_results.remove(&node_id) {
                Some(Ok(second)) => {
                    debug!(
                        node = %second.draft.host,
                        latency_ms = second.latency_ms,
                        exit_ip = %second.exit_ip,
                        "tunnel verified twice"
                    );
                    uptime_attempts.push((node_id, true));
                    // Keep the more conservative of the two measurements.
                    verified.push(if second.throughput_kbps <= first.throughput_kbps {
                        second
                    } else {
                        first
                    });
                }
                Some(Err(rejection)) => {
                    debug!(
                        node_id = %node_id,
                        code = rejection.code,
                        detail = %rejection.detail,
                        "tunnel failed confirmation pass"
                    );
                    bump(&mut rejections, "unstable_on_confirm");
                    uptime_attempts.push((node_id, false));
                }
                None => {
                    bump(&mut rejections, "unstable_on_confirm");
                    uptime_attempts.push((node_id, false));
                }
            },
            Err(rejection) => {
                debug!(
                    node_id = %node_id,
                    code = rejection.code,
                    detail = %rejection.detail,
                    "tunnel rejected"
                );
                bump(&mut rejections, rejection.code);
                uptime_attempts.push((node_id, false));
            }
        }
    }
    let tunnel_verified = verified.len();
    info!(
        verified = tunnel_verified,
        "end-to-end verification complete"
    );
    std::fs::create_dir_all(&options.out_dir)?;
    std::fs::write(
        options.out_dir.join("verified_candidates.json"),
        serde_json::to_vec(&verified)?,
    )?;

    let (mut candidates, score_rejects) = rank::select_candidates(verified, &geo, &tiers, &uptime);
    for rejection in score_rejects {
        debug!(
            node_id = %rejection.node_id,
            code = rejection.code,
            detail = %rejection.detail,
            "ranking rejected"
        );
        bump(&mut rejections, rejection.code);
    }

    let unique_exit_ips: Vec<String> = candidates
        .iter()
        .map(|candidate| candidate.verified.exit_ip.clone())
        .collect();
    if !unique_exit_ips.is_empty() {
        let unique_count = unique_exit_ips.len();
        let looked_up = crate::asn::classify_exit_ips_cached(
            unique_exit_ips,
            &options.out_dir.join("asn_cache.json"),
        )
        .await;
        let mut matched = 0usize;
        for candidate in candidates.iter_mut() {
            if let Some((group, throttled)) = looked_up.get(&candidate.verified.exit_ip) {
                candidate.asn_group = group.clone();
                candidate.tspu_throttled_asn = candidate.tspu_throttled_asn || *throttled;
                matched += 1;
            }
        }
        info!(
            candidates = unique_count,
            matched, "ASN classification applied"
        );
    }

    let (manifest, rank_stats) = rank::assemble_with_limits(
        candidates,
        &tiers,
        generated_at,
        signer.key_id().to_string(),
        options.nodes_per_location,
        options.max_emit_nodes,
    );
    let emitted_nodes_all: Vec<&vpn_core::EndpointNode> = manifest
        .locations
        .iter()
        .flat_map(|location| location.nodes.iter())
        .collect();
    let insecure_nodes_count = emitted_nodes_all
        .iter()
        .filter(|node| node.config.insecure == Some(true))
        .count();
    if insecure_nodes_count != 0 {
        anyhow::bail!(
            "zero-MITM gate failed: {insecure_nodes_count} emitted nodes request insecure TLS"
        );
    }
    let stealth_nodes = emitted_nodes_all
        .iter()
        .filter(|node| node.stealth_capable)
        .count();
    let mut throughputs: Vec<u32> = emitted_nodes_all
        .iter()
        .map(|node| node.throughput_kbps)
        .collect();
    throughputs.sort_unstable();
    let min_throughput_kbps = throughputs.first().copied().unwrap_or(0);
    let median_throughput_kbps = if throughputs.is_empty() {
        0
    } else {
        throughputs[throughputs.len() / 2]
    };

    uptime.record(&uptime_attempts);
    uptime.prune();
    if let Err(error) = uptime.save() {
        warnings.push(format!("uptime state could not be saved: {error:#}"));
    }

    let emitted = emit::emit(&options.out_dir, &manifest, &signer)?;

    let target_counts = tiers.target_counts();
    let mut tier_health = BTreeMap::new();
    for (index, name) in ["tier1", "tier2", "tier3", "tier4"].iter().enumerate() {
        tier_health.insert(
            (*name).to_string(),
            TierHealth {
                target_buckets: target_counts[index],
                live_buckets: *rank_stats.tier_bucket_counts.get(*name).unwrap_or(&0),
                emitted_nodes: *rank_stats.tier_node_counts.get(*name).unwrap_or(&0),
            },
        );
    }

    if tunnel_verified == 0 {
        warnings.push(
            "no node passed end-to-end tunnel verification this run; the manifest is signed but empty"
                .into(),
        );
    }

    let report = HealthReport {
        schema_version: MANIFEST_SCHEMA_VERSION,
        generated_at,
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        pipeline_version: env!("CARGO_PKG_VERSION").to_string(),
        sing_box_version: verifier.version().to_string(),
        geoip_database: options
            .mmdb
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| options.mmdb.display().to_string()),
        sources: ingest.stats.iter().map(SourceHealth::from).collect(),
        totals: Totals {
            configured_sources: sources.len(),
            fetched_sources,
            parsed_nodes: ingest.parsed_total,
            deduped_nodes: ingest.drafts.len(),
            duplicates_removed: ingest.duplicates,
            stage1_passed,
            scheduling_buckets: pre_geo_buckets,
            tunnel_verified,
            verified_locations: rank_stats.candidate_locations,
            verification_skipped,
            emitted_nodes: rank_stats.emitted_nodes,
            emitted_locations: rank_stats.emitted_locations,
            target_locations: tiers.target_count(),
            insecure_nodes_count,
            stealth_nodes,
            min_throughput_kbps,
            median_throughput_kbps,
        },
        tiers: tier_health,
        parsed_protocol_breakdown: ingest.protocol_counts.clone(),
        protocol_breakdown: rank_stats.protocol_counts.clone(),
        transport_breakdown: rank_stats.transport_counts.clone(),
        non_throttled_asn_nodes: rank_stats.non_throttled_asn_nodes,
        throttled_asn_nodes: rank_stats.throttled_asn_nodes,
        live_country_codes: rank_stats.live_country_codes.clone(),
        live_city_locations: rank_stats.live_cities.clone(),
        rejections: rejections.clone(),
        manifest: ManifestHealth {
            file: emitted.manifest_path.display().to_string(),
            schema_version: manifest.schema_version,
            generated_at: manifest.generated_at,
            expires_at: manifest.expires_at,
            bytes: emitted.manifest_bytes,
            gzip_bytes: emitted.gzip_bytes,
            sha256: emitted.sha256.clone(),
            key_id: manifest.key_id.clone(),
            locations: manifest.total_locations,
            nodes: manifest.total_nodes,
        },
        warnings: warnings.clone(),
    };

    let health_path = report::write(&options.out_dir, &report)?;

    println!("verified_nodes={tunnel_verified}");
    println!("verified_locations={}", rank_stats.candidate_locations);
    println!("emitted_locations={}", rank_stats.emitted_locations);
    println!("emitted_nodes={}", rank_stats.emitted_nodes);
    println!("insecure_nodes_count={insecure_nodes_count}");
    println!("stealth_nodes={stealth_nodes}");
    println!(
        "min_throughput_kbps={min_throughput_kbps} median_throughput_kbps={median_throughput_kbps}"
    );
    println!(
        "strict_candidates={} relaxed_candidates={} emitted_strict={} emitted_relaxed={}",
        rank_stats.strict_candidates,
        rank_stats.relaxed_candidates,
        rank_stats.emitted_strict,
        rank_stats.emitted_relaxed
    );
    println!(
        "sources_fetched={fetched_sources}/{} parsed_nodes={} deduped_nodes={} stage1_passed={stage1_passed} pre_geo_buckets={pre_geo_buckets}",
        sources.len(),
        ingest.parsed_total,
        ingest.drafts.len()
    );
    println!(
        "manifest={} bytes={} gzip_bytes={} sha256={}",
        emitted.manifest_path.display(),
        emitted.manifest_bytes,
        emitted.gzip_bytes,
        emitted.sha256
    );
    println!(
        "signature={} key_id={}",
        emitted.signature_path.display(),
        signer.key_id()
    );
    println!("health_report={}", health_path.display());
    if tunnel_verified == 0 {
        println!("warning: no verified nodes this run; manifest is signed but empty");
    }

    Ok(RunOutcome {
        report,
        health_path,
        emitted,
        verified_nodes: tunnel_verified,
        emitted_locations: rank_stats.emitted_locations,
        emitted_nodes: rank_stats.emitted_nodes,
        verified_locations: rank_stats.candidate_locations,
    })
}

pub async fn execute_rerank(options: &RunOptions, verified_path: &Path) -> Result<RunOutcome> {
    let started = Instant::now();
    let generated_at = crate::unix_now();
    let tiers = Tiers::load(&options.tiers_path)?;
    let signer = Signer::load(options.signing_key.as_deref())?;
    let geo = GeoResolver::open(&options.mmdb)?;
    let sing_box_version = match Verifier::detect(options.sing_box.clone()).await {
        Ok(v) => v.version().to_string(),
        Err(_) => "sing-box (rerank offline)".to_string(),
    };
    let verified: Vec<crate::verify::VerifiedNode> =
        serde_json::from_slice(&std::fs::read(verified_path)?)?;
    let tunnel_verified = verified.len();
    let state_path = options.state_dir.join("uptime.json");
    let uptime = UptimeState::load(&state_path).unwrap_or_else(|_| UptimeState::empty(&state_path));
    let mut warnings =
        vec!["Offline rerank from cached verified candidates (no network re-verification)".into()];
    let mut rejections: BTreeMap<String, u64> = BTreeMap::new();

    let (mut candidates, score_rejects) = rank::select_candidates(verified, &geo, &tiers, &uptime);
    for rejection in score_rejects {
        bump(&mut rejections, rejection.code);
    }

    let unique_exit_ips: Vec<String> = candidates
        .iter()
        .map(|candidate| candidate.verified.exit_ip.clone())
        .collect();
    let looked_up = crate::asn::classify_exit_ips_cached(
        unique_exit_ips,
        &options.out_dir.join("asn_cache.json"),
    )
    .await;
    for candidate in candidates.iter_mut() {
        if let Some((group, throttled)) = looked_up.get(&candidate.verified.exit_ip) {
            candidate.asn_group = group.clone();
            candidate.tspu_throttled_asn = candidate.tspu_throttled_asn || *throttled;
        }
    }

    let candidate_protocol_count = candidates.len();
    let (manifest, rank_stats) = rank::assemble_with_limits(
        candidates,
        &tiers,
        generated_at,
        signer.key_id().to_string(),
        options.nodes_per_location,
        options.max_emit_nodes,
    );
    let emitted_nodes_all: Vec<&vpn_core::EndpointNode> = manifest
        .locations
        .iter()
        .flat_map(|location| location.nodes.iter())
        .collect();
    let insecure_nodes_count = emitted_nodes_all
        .iter()
        .filter(|node| node.config.insecure == Some(true))
        .count();
    if insecure_nodes_count != 0 {
        bail!("zero-MITM gate failed: {insecure_nodes_count} insecure nodes in rerank");
    }
    let stealth_nodes = emitted_nodes_all
        .iter()
        .filter(|node| node.stealth_capable)
        .count();
    let mut throughputs: Vec<u32> = emitted_nodes_all
        .iter()
        .map(|node| node.throughput_kbps)
        .collect();
    throughputs.sort_unstable();
    let min_throughput_kbps = throughputs.first().copied().unwrap_or(0);
    let median_throughput_kbps = if throughputs.is_empty() {
        0
    } else {
        throughputs[throughputs.len() / 2]
    };

    let emitted = emit::emit(&options.out_dir, &manifest, &signer)?;
    let target_counts = tiers.target_counts();
    let mut tier_health = BTreeMap::new();
    for (index, name) in ["tier1", "tier2", "tier3", "tier4"].iter().enumerate() {
        tier_health.insert(
            (*name).to_string(),
            TierHealth {
                target_buckets: target_counts[index],
                live_buckets: *rank_stats.tier_bucket_counts.get(*name).unwrap_or(&0),
                emitted_nodes: *rank_stats.tier_node_counts.get(*name).unwrap_or(&0),
            },
        );
    }
    warnings.push(format!(
        "score candidates after floors: {candidate_protocol_count}"
    ));

    let report = HealthReport {
        schema_version: MANIFEST_SCHEMA_VERSION,
        generated_at,
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        pipeline_version: env!("CARGO_PKG_VERSION").to_string(),
        sing_box_version,
        geoip_database: options
            .mmdb
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default(),
        sources: Vec::new(),
        totals: Totals {
            configured_sources: 0,
            fetched_sources: 0,
            parsed_nodes: tunnel_verified,
            deduped_nodes: tunnel_verified,
            duplicates_removed: 0,
            stage1_passed: tunnel_verified,
            scheduling_buckets: 0,
            tunnel_verified,
            verified_locations: rank_stats.candidate_locations,
            verification_skipped: 0,
            emitted_nodes: rank_stats.emitted_nodes,
            emitted_locations: rank_stats.emitted_locations,
            target_locations: tiers.target_count(),
            insecure_nodes_count,
            stealth_nodes,
            min_throughput_kbps,
            median_throughput_kbps,
        },
        tiers: tier_health,
        parsed_protocol_breakdown: BTreeMap::new(),
        protocol_breakdown: rank_stats.protocol_counts.clone(),
        transport_breakdown: rank_stats.transport_counts.clone(),
        non_throttled_asn_nodes: rank_stats.non_throttled_asn_nodes,
        throttled_asn_nodes: rank_stats.throttled_asn_nodes,
        live_country_codes: rank_stats.live_country_codes.clone(),
        live_city_locations: rank_stats.live_cities.clone(),
        rejections: rejections.clone(),
        manifest: ManifestHealth {
            file: emitted.manifest_path.display().to_string(),
            schema_version: manifest.schema_version,
            generated_at: manifest.generated_at,
            expires_at: manifest.expires_at,
            bytes: emitted.manifest_bytes,
            gzip_bytes: emitted.gzip_bytes,
            sha256: emitted.sha256.clone(),
            key_id: manifest.key_id.clone(),
            locations: manifest.total_locations,
            nodes: manifest.total_nodes,
        },
        warnings: warnings.clone(),
    };
    let health_path = report::write(&options.out_dir, &report)?;
    println!("rerank_from={}", verified_path.display());
    println!(
        "emitted_nodes={} emitted_locations={} stealth_nodes={stealth_nodes} non_throttled={}",
        manifest.total_nodes, manifest.total_locations, rank_stats.non_throttled_asn_nodes
    );
    println!(
        "transport_breakdown={}",
        serde_json::to_string(&rank_stats.transport_counts)?
    );
    println!(
        "protocol_breakdown={}",
        serde_json::to_string(&rank_stats.protocol_counts)?
    );

    Ok(RunOutcome {
        report,
        health_path,
        emitted,
        verified_nodes: tunnel_verified,
        emitted_locations: rank_stats.emitted_locations,
        emitted_nodes: rank_stats.emitted_nodes,
        verified_locations: rank_stats.candidate_locations,
    })
}

fn bump(map: &mut BTreeMap<String, u64>, code: &str) {
    *map.entry(code.to_string()).or_default() += 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ingest::SourceStat;

    #[test]
    fn source_stats_convert_to_report_rows() {
        let stat = SourceStat {
            id: "x".into(),
            kind: crate::config::SourceKind::Auto,
            url: "https://example.com/feed".into(),
            http_status: Some(200),
            bytes: 10,
            parsed: 3,
            invalid: 1,
            unsupported: 2,
            ignored: 0,
            limit_hit: false,
            error: None,
        };
        let health = SourceHealth::from(&stat);
        assert_eq!(health.kind, "auto");
        assert_eq!(health.parsed, 3);
    }
}
