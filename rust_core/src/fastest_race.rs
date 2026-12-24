use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use tokio::sync::{watch, Semaphore};
use tokio::task::JoinSet;

use crate::config_builder::protocol_label;
use crate::manifest::{EndpointNode, LocationBucket, ProtocolKind};
use crate::models::{FastestRaceCandidate, FastestRaceOptions, FastestRaceStatus};
use crate::prober::{self, ProbeMethod};

const STAGE_ONE_WORKERS: usize = 16;
const STAGE_ONE_TIMEOUT_MS: u64 = 1800;
const CONFIRM_TIMEOUT_MS: u64 = 500;
const FINALISTS: usize = 5;
const MAX_NODES_PER_CITY: usize = 2;
const MAX_ACCEPTED_JITTER_MS: u32 = 250;
const FAST_TRACK_ELAPSED_MS: u64 = 600;
const FAST_TRACK_MIN_REPLIES: usize = 3;
const FAST_QUORUM_CITIES: usize = 5;
const FAST_QUORUM_LATENCY_MS: u32 = 200;
pub const PREWARM_TTL: Duration = Duration::from_secs(90);

static RACE_GENERATION: AtomicU64 = AtomicU64::new(0);
static RACE_STATE: OnceLock<Mutex<FastestRaceStatus>> = OnceLock::new();
static RACE_CANCEL: OnceLock<Mutex<Option<watch::Sender<bool>>>> = OnceLock::new();
static RACE_FINGERPRINT: OnceLock<Mutex<String>> = OnceLock::new();
static RACE_CACHE: OnceLock<Mutex<Option<CachedRace>>> = OnceLock::new();

struct CachedRace {
    fingerprint: String,
    completed_at: Instant,
    status: FastestRaceStatus,
}

fn race_state() -> &'static Mutex<FastestRaceStatus> {
    RACE_STATE.get_or_init(|| Mutex::new(FastestRaceStatus::default()))
}

fn race_cancel() -> &'static Mutex<Option<watch::Sender<bool>>> {
    RACE_CANCEL.get_or_init(|| Mutex::new(None))
}

fn race_fingerprint() -> &'static Mutex<String> {
    RACE_FINGERPRINT.get_or_init(|| Mutex::new(String::new()))
}

fn race_cache() -> &'static Mutex<Option<CachedRace>> {
    RACE_CACHE.get_or_init(|| Mutex::new(None))
}

fn lock_status() -> std::sync::MutexGuard<'static, FastestRaceStatus> {
    race_state()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

fn update_status(generation: u64, update: impl FnOnce(&mut FastestRaceStatus)) {
    if RACE_GENERATION.load(Ordering::SeqCst) != generation {
        return;
    }
    update(&mut lock_status());
}

fn signal_cancel() {
    if let Some(sender) = race_cancel()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .take()
    {
        let _ = sender.send(true);
    }
}

fn current_fingerprint() -> String {
    race_fingerprint()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

fn cached_status(fingerprint: &str) -> Option<FastestRaceStatus> {
    if fingerprint.is_empty() {
        return None;
    }
    let cache = race_cache()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let cached = cache.as_ref()?;
    if cached.fingerprint != fingerprint || cached.completed_at.elapsed() >= PREWARM_TTL {
        return None;
    }
    let mut status = cached.status.clone();
    status.cached = true;
    Some(status)
}

fn store_cache(fingerprint: &str, status: &FastestRaceStatus) {
    if fingerprint.is_empty() {
        return;
    }
    let mut cache = race_cache()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    *cache = Some(CachedRace {
        fingerprint: fingerprint.to_string(),
        completed_at: Instant::now(),
        status: status.clone(),
    });
}

fn should_join(running: bool, in_flight_fingerprint: &str, requested_fingerprint: &str) -> bool {
    running && !requested_fingerprint.is_empty() && in_flight_fingerprint == requested_fingerprint
}

pub fn race_status() -> FastestRaceStatus {
    lock_status().clone()
}

pub fn cancel_race() -> FastestRaceStatus {
    RACE_GENERATION.fetch_add(1, Ordering::SeqCst);
    signal_cancel();
    let mut status = lock_status();
    if status.running {
        status.running = false;
        status.phase = "cancelled".into();
        status.cancelled = true;
    }
    status.clone()
}

pub async fn start_race(options: FastestRaceOptions) -> Result<FastestRaceStatus> {
    crate::integrity::engine_guard("tunnel")?;
    if options.locations.is_empty() {
        bail!("the verified directory has no locations to race");
    }
    let fingerprint = options.network_fingerprint.trim().to_string();
    if let Some(cached) = cached_status(&fingerprint) {
        return Ok(cached);
    }
    if should_join(race_status().running, &current_fingerprint(), &fingerprint) {
        return Ok(race_status());
    }
    signal_cancel();
    let generation = RACE_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let (sender, receiver) = watch::channel(false);
    *race_cancel()
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = Some(sender);
    *race_fingerprint()
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = fingerprint.clone();
    {
        let mut status = lock_status();
        *status = FastestRaceStatus {
            running: true,
            phase: "scanning".into(),
            scanned: 0,
            total: options.locations.len() as u32,
            best_label: None,
            best_median_ms: None,
            cancelled: false,
            cached: false,
            error: None,
            elapsed_ms: 0,
            candidates: Vec::new(),
        };
    }
    let initial = lock_status().clone();
    tokio::spawn(run_race(generation, receiver, fingerprint, options));
    Ok(initial)
}

struct StageOneHit {
    node: EndpointNode,
    country_code: String,
    country_name: String,
    city: String,
    latency_ms: u32,
}

struct StageTwoHit {
    stage_one: StageOneHit,
    confirmation_ms: Option<u32>,
}

fn bucket_rank(left: &LocationBucket, right: &LocationBucket) -> std::cmp::Ordering {
    left.tier
        .as_u8()
        .cmp(&right.tier.as_u8())
        .then_with(|| bucket_best_latency(left).cmp(&bucket_best_latency(right)))
        .then_with(|| left.country_code.cmp(&right.country_code))
        .then_with(|| left.city.cmp(&right.city))
}

fn bucket_best_latency(bucket: &LocationBucket) -> u32 {
    bucket
        .nodes
        .iter()
        .map(|node| {
            if node.ci_latency_ms > 0 {
                node.ci_latency_ms
            } else {
                node.latency_ms
            }
        })
        .min()
        .unwrap_or(u32::MAX)
}

fn quorum_ready(hits: &[StageOneHit], elapsed: Duration) -> bool {
    let fast_cities = hits
        .iter()
        .filter(|hit| hit.latency_ms < FAST_QUORUM_LATENCY_MS)
        .count();
    if fast_cities >= FAST_QUORUM_CITIES {
        return true;
    }
    elapsed >= Duration::from_millis(FAST_TRACK_ELAPSED_MS) && hits.len() >= FAST_TRACK_MIN_REPLIES
}

fn stealth_filter(buckets: Vec<LocationBucket>, stealth_active: bool) -> Vec<LocationBucket> {
    if !stealth_active {
        return buckets;
    }
    let original = buckets.clone();
    let filtered: Vec<LocationBucket> = buckets
        .into_iter()
        .map(|mut bucket| {
            bucket.nodes.retain(|node| node.stealth_capable);
            bucket
        })
        .filter(|bucket| !bucket.nodes.is_empty())
        .collect();
    if filtered.is_empty() {
        original
    } else {
        filtered
    }
}

async fn run_race(
    generation: u64,
    mut cancel: watch::Receiver<bool>,
    fingerprint: String,
    options: FastestRaceOptions,
) {
    let started = Instant::now();
    let stealth_active = crate::runtime::store()
        .ok()
        .and_then(|store| store.preferences().ok())
        .map(|preferences| preferences.stealth_mode == "stealth")
        .unwrap_or(false);
    let mut buckets = stealth_filter(options.locations, stealth_active);
    buckets.sort_by(bucket_rank);
    let total = buckets.len() as u32;
    let semaphore = Arc::new(Semaphore::new(STAGE_ONE_WORKERS));
    let mut tasks = JoinSet::new();
    for bucket in buckets {
        let semaphore = semaphore.clone();
        tasks.spawn(async move {
            let _permit = semaphore.acquire_owned().await.ok()?;
            probe_bucket(bucket).await
        });
    }
    let mut hits = Vec::<StageOneHit>::new();
    let mut scanned = 0u32;
    let fast_track = tokio::time::sleep(Duration::from_millis(FAST_TRACK_ELAPSED_MS));
    tokio::pin!(fast_track);
    let mut fast_track_fired = false;
    let mut early = false;
    loop {
        if *cancel.borrow() {
            tasks.abort_all();
            update_status(generation, |status| {
                status.running = false;
                status.phase = "cancelled".into();
                status.cancelled = true;
                status.elapsed_ms = elapsed_ms(started);
            });
            return;
        }
        if !tasks.is_empty() && quorum_ready(&hits, started.elapsed()) {
            early = true;
            break;
        }
        if tasks.is_empty() {
            break;
        }
        tokio::select! {
            biased;
            _ = cancel.changed() => {
                tasks.abort_all();
                update_status(generation, |status| {
                    status.running = false;
                    status.phase = "cancelled".into();
                    status.cancelled = true;
                    status.elapsed_ms = elapsed_ms(started);
                });
                return;
            }
            _ = &mut fast_track, if !fast_track_fired => {
                fast_track_fired = true;
            }
            joined = tasks.join_next() => {
                let Some(joined) = joined else { break; };
                scanned += 1;
                if let Ok(Some(hit)) = joined {
                    let label = format!("{} · {} · {} ms", hit.country_name, hit.city, hit.latency_ms);
                    let median = hit.latency_ms;
                    hits.push(hit);
                    update_status(generation, |status| {
                        status.scanned = scanned;
                        status.total = total;
                        status.elapsed_ms = elapsed_ms(started);
                        if status.best_median_ms.map_or(true, |value| median < value) {
                            status.best_median_ms = Some(median);
                            status.best_label = Some(label);
                        }
                    });
                } else {
                    update_status(generation, |status| {
                        status.scanned = scanned;
                        status.total = total;
                        status.elapsed_ms = elapsed_ms(started);
                    });
                }
            }
        }
    }
    if early {
        tasks.abort_all();
    }
    if RACE_GENERATION.load(Ordering::SeqCst) != generation {
        return;
    }
    hits.sort_by(stage_one_rank);
    let finalists: Vec<StageOneHit> = hits.into_iter().take(FINALISTS).collect();
    if finalists.is_empty() {
        update_status(generation, |status| {
            status.running = false;
            status.phase = "error".into();
            status.error = Some("No verified location answered the live race.".into());
            status.elapsed_ms = elapsed_ms(started);
        });
        return;
    }
    update_status(generation, |status| {
        status.phase = "confirming".into();
        status.scanned = total;
        status.elapsed_ms = elapsed_ms(started);
    });
    let mut confirmations = JoinSet::new();
    for hit in finalists {
        confirmations.spawn(async move {
            let confirmation_ms = probe_once(&hit.node, CONFIRM_TIMEOUT_MS).await;
            Some(StageTwoHit {
                stage_one: hit,
                confirmation_ms,
            })
        });
    }
    let mut confirmed = Vec::<StageTwoHit>::new();
    loop {
        if *cancel.borrow() {
            confirmations.abort_all();
            update_status(generation, |status| {
                status.running = false;
                status.phase = "cancelled".into();
                status.cancelled = true;
                status.elapsed_ms = elapsed_ms(started);
            });
            return;
        }
        tokio::select! {
            biased;
            _ = cancel.changed() => {
                confirmations.abort_all();
                update_status(generation, |status| {
                    status.running = false;
                    status.phase = "cancelled".into();
                    status.cancelled = true;
                    status.elapsed_ms = elapsed_ms(started);
                });
                return;
            }
            joined = confirmations.join_next() => {
                let Some(joined) = joined else { break; };
                if let Ok(Some(hit)) = joined {
                    confirmed.push(hit);
                }
            }
        }
    }
    if RACE_GENERATION.load(Ordering::SeqCst) != generation {
        return;
    }
    let mut candidates: Vec<FastestRaceCandidate> = confirmed
        .into_iter()
        .filter_map(|confirmed| {
            let mut samples = vec![confirmed.stage_one.latency_ms];
            if let Some(confirmation) = confirmed.confirmation_ms {
                samples.push(confirmation);
            }
            let (median_ms, jitter_ms) = median_and_jitter(&samples);
            if samples.len() > 1 && jitter_ms > MAX_ACCEPTED_JITTER_MS {
                return None;
            }
            Some(FastestRaceCandidate {
                protocol: protocol_label(&confirmed.stage_one.node.protocol).into(),
                node: confirmed.stage_one.node,
                country_code: confirmed.stage_one.country_code,
                country_name: confirmed.stage_one.country_name,
                city: confirmed.stage_one.city,
                median_ms,
                jitter_ms,
                samples: samples.len() as u32,
            })
        })
        .collect();
    candidates.sort_by(candidate_rank);
    if candidates.is_empty() {
        update_status(generation, |status| {
            status.running = false;
            status.phase = "error".into();
            status.error = Some("Fastest locations could not be confirmed.".into());
            status.elapsed_ms = elapsed_ms(started);
        });
        return;
    }
    let winner = candidates[0].clone();
    let winner_label = format!(
        "{} · {} · {} ms",
        winner.country_name, winner.city, winner.median_ms
    );
    let mut completed = FastestRaceStatus::default();
    completed.running = false;
    completed.phase = "complete".into();
    completed.scanned = total;
    completed.total = total;
    completed.elapsed_ms = elapsed_ms(started);
    completed.best_median_ms = Some(winner.median_ms);
    completed.best_label = Some(winner_label);
    completed.candidates = candidates;
    completed.cached = false;
    store_cache(&fingerprint, &completed);
    update_status(generation, |status| {
        *status = completed.clone();
    });
}

async fn probe_bucket(bucket: LocationBucket) -> Option<StageOneHit> {
    let mut nodes: Vec<EndpointNode> = bucket
        .nodes
        .iter()
        .filter(|node| race_supported(node))
        .filter(|node| !matches!(prober::method_for(node), ProbeMethod::Unsupported(_)))
        .cloned()
        .collect();
    nodes.sort_by(|left, right| {
        right
            .quality_score
            .partial_cmp(&left.quality_score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left.ci_latency_ms.cmp(&right.ci_latency_ms))
            .then_with(|| left.id.cmp(&right.id))
    });
    for node in nodes.into_iter().take(MAX_NODES_PER_CITY) {
        if let Some(latency_ms) = probe_once(&node, STAGE_ONE_TIMEOUT_MS).await {
            return Some(StageOneHit {
                node,
                country_code: bucket.country_code,
                country_name: bucket.country_name,
                city: bucket.city,
                latency_ms,
            });
        }
    }
    None
}

async fn probe_once(node: &EndpointNode, timeout_ms: u64) -> Option<u32> {
    if let Some(value) = probe_attempt(node, timeout_ms).await {
        return Some(value);
    }
    probe_attempt(node, timeout_ms).await
}

async fn probe_attempt(node: &EndpointNode, timeout_ms: u64) -> Option<u32> {
    let method = prober::method_for(node);
    if matches!(method, ProbeMethod::Unsupported(_)) {
        return None;
    }
    let sni = node
        .config
        .sni
        .clone()
        .or_else(|| node.config.host_header.clone())
        .unwrap_or_else(|| node.host.clone());
    let timeout = Duration::from_millis(timeout_ms);
    let probe = async {
        match method {
            ProbeMethod::Tcp => prober::measure_tcp(&node.host, node.port, timeout).await,
            ProbeMethod::Tls => prober::measure_tls(&node.host, node.port, &sni, timeout).await,
            ProbeMethod::Quic => prober::measure_quic(&node.host, node.port, &sni, timeout).await,
            ProbeMethod::Unsupported(_) => unreachable!(),
        }
    };
    tokio::time::timeout(timeout, probe).await.ok()?.ok()
}

fn median_and_jitter(samples: &[u32]) -> (u32, u32) {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let median = if sorted.len() % 2 == 1 {
        sorted[sorted.len() / 2]
    } else {
        let upper = sorted[sorted.len() / 2];
        let lower = sorted[sorted.len() / 2 - 1];
        ((u64::from(lower) + u64::from(upper)) / 2) as u32
    };
    let jitter = sorted
        .last()
        .copied()
        .unwrap_or(0)
        .saturating_sub(sorted.first().copied().unwrap_or(0));
    (median.max(1), jitter)
}

#[cfg(target_os = "android")]
fn race_supported(node: &EndpointNode) -> bool {
    !matches!(
        node.protocol,
        ProtocolKind::OpenvpnVpngate | ProtocolKind::Masque
    ) && node.exit_ip.parse::<std::net::Ipv4Addr>().is_ok()
}

#[cfg(not(target_os = "android"))]
fn race_supported(_node: &EndpointNode) -> bool {
    true
}

fn protocol_rank(protocol: &ProtocolKind) -> u8 {
    match protocol {
        ProtocolKind::VlessReality => 0,
        ProtocolKind::Hysteria2 => 1,
        ProtocolKind::Wireguard => 2,
        ProtocolKind::Tuic => 3,
        ProtocolKind::Trojan => 4,
        ProtocolKind::Shadowsocks => 5,
        ProtocolKind::OpenvpnVpngate => 6,
        ProtocolKind::Masque => 7,
    }
}

fn stage_one_rank(left: &StageOneHit, right: &StageOneHit) -> std::cmp::Ordering {
    left.latency_ms
        .cmp(&right.latency_ms)
        .then_with(|| protocol_rank(&left.node.protocol).cmp(&protocol_rank(&right.node.protocol)))
        .then_with(|| left.node.id.cmp(&right.node.id))
}

fn candidate_rank(left: &FastestRaceCandidate, right: &FastestRaceCandidate) -> std::cmp::Ordering {
    left.median_ms
        .cmp(&right.median_ms)
        .then_with(|| left.jitter_ms.cmp(&right.jitter_ms))
        .then_with(|| protocol_rank(&left.node.protocol).cmp(&protocol_rank(&right.node.protocol)))
        .then_with(|| left.node.id.cmp(&right.node.id))
}

fn elapsed_ms(started: Instant) -> u32 {
    u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{LocationTier, NodeConfig};

    fn node(id: &str, protocol: ProtocolKind, exit: &str) -> EndpointNode {
        EndpointNode {
            id: id.into(),
            host: "198.51.100.1".into(),
            port: 443,
            protocol,
            display_name: "Test".into(),
            credential_hash: "a".repeat(64),
            latency_ms: 50,
            ci_latency_ms: 50,
            median_rtt_ms: 50,
            jitter_ms: 2,
            uptime_ratio: 1.0,
            packet_stability: 1.0,
            quality_score: 1.0,
            throughput_kbps: 0,
            stealth_capable: true,
            exit_ip: exit.into(),
            verified_at: 0,
            config: NodeConfig::default(),
            transport: String::new(),
            asn_group: String::new(),
            tspu_throttled_asn: false,
        }
    }

    #[test]
    fn stealth_filter_drops_wireguard_and_legacy_shadowsocks_when_stealth_is_on() {
        let mut wireguard = node("wg", ProtocolKind::Wireguard, "203.0.113.1");
        wireguard.stealth_capable = false;
        let hysteria2 = node("hy2", ProtocolKind::Hysteria2, "203.0.113.2");
        let bucket = LocationBucket {
            country_code: "DE".into(),
            country_name: "Germany".into(),
            city: "Frankfurt".into(),
            tier: LocationTier::Tier1,
            nodes: vec![wireguard, hysteria2],
        };
        let kept = stealth_filter(vec![bucket.clone()], true);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].nodes.len(), 1);
        assert_eq!(kept[0].nodes[0].protocol, ProtocolKind::Hysteria2);
        let untouched = stealth_filter(vec![bucket], false);
        assert_eq!(untouched[0].nodes.len(), 2);
    }

    fn candidate(
        id: &str,
        protocol: ProtocolKind,
        median: u32,
        jitter: u32,
    ) -> FastestRaceCandidate {
        FastestRaceCandidate {
            node: node(id, protocol, "203.0.113.1"),
            country_code: "FR".into(),
            country_name: "France".into(),
            city: "Paris".into(),
            median_ms: median,
            jitter_ms: jitter,
            samples: 2,
            protocol: protocol_label(&protocol).into(),
        }
    }

    fn hit(id: &str, latency: u32) -> StageOneHit {
        StageOneHit {
            node: node(id, ProtocolKind::Shadowsocks, "203.0.113.1"),
            country_code: "FR".into(),
            country_name: "France".into(),
            city: id.into(),
            latency_ms: latency,
        }
    }

    fn bucket(city: &str, tier: LocationTier, ci_latency: u32) -> LocationBucket {
        let mut entry = node(city, ProtocolKind::Shadowsocks, "203.0.113.1");
        entry.ci_latency_ms = ci_latency;
        LocationBucket {
            country_code: "FR".into(),
            country_name: "France".into(),
            city: city.into(),
            tier,
            nodes: vec![entry],
        }
    }

    fn completed(tag: &str) -> FastestRaceStatus {
        FastestRaceStatus {
            running: false,
            phase: "complete".into(),
            scanned: 1,
            total: 1,
            best_label: Some(tag.into()),
            best_median_ms: Some(40),
            cancelled: false,
            cached: false,
            error: None,
            elapsed_ms: 500,
            candidates: vec![candidate(tag, ProtocolKind::Shadowsocks, 40, 2)],
        }
    }

    #[test]
    fn deterministic_ranking_prefers_low_median_then_jitter() {
        let mut values = vec![
            candidate("slow", ProtocolKind::VlessReality, 90, 4),
            candidate("fast-jittery", ProtocolKind::Shadowsocks, 40, 22),
            candidate("fast-stable", ProtocolKind::Shadowsocks, 40, 3),
        ];
        values.sort_by(candidate_rank);
        assert_eq!(values[0].node.id, "fast-stable");
        assert_eq!(values[1].node.id, "fast-jittery");
        assert_eq!(values[2].node.id, "slow");
    }

    #[test]
    fn protocol_reliability_only_breaks_exact_ties() {
        let mut values = vec![
            candidate("ss-tie", ProtocolKind::Shadowsocks, 40, 3),
            candidate("reality-tie", ProtocolKind::VlessReality, 40, 3),
            candidate("ss-faster", ProtocolKind::Shadowsocks, 36, 1),
        ];
        values.sort_by(candidate_rank);
        assert_eq!(values[0].node.id, "ss-faster");
        assert_eq!(values[1].node.id, "reality-tie");
        assert_eq!(values[2].node.id, "ss-tie");
    }

    #[test]
    fn unstable_jitter_is_not_accepted() {
        assert!(median_and_jitter(&[91, 93, 1_095]).1 > MAX_ACCEPTED_JITTER_MS);
        assert!(median_and_jitter(&[102, 104, 106]).1 <= MAX_ACCEPTED_JITTER_MS);
    }

    #[test]
    fn median_and_jitter_are_deterministic() {
        assert_eq!(median_and_jitter(&[40, 30, 50]), (40, 20));
        assert_eq!(median_and_jitter(&[10, 20, 30, 40]), (25, 30));
        assert_eq!(median_and_jitter(&[0]), (1, 0));
    }

    #[test]
    fn quorum_needs_five_cities_under_two_hundred_ms() {
        let quick = |count: usize| -> Vec<StageOneHit> {
            (0..count)
                .map(|index| hit(&format!("c{index}"), 80))
                .collect()
        };
        assert!(quorum_ready(&quick(5), Duration::from_millis(90)));
        assert!(!quorum_ready(&quick(4), Duration::from_millis(90)));
        let mut mixed = quick(4);
        mixed.push(hit("slow", 640));
        assert!(!quorum_ready(&mixed, Duration::from_millis(90)));
    }

    #[test]
    fn fast_track_requires_three_replies_after_ceiling() {
        let replies = vec![hit("a", 240), hit("b", 300), hit("c", 420)];
        assert!(!quorum_ready(&replies, Duration::from_millis(599)));
        assert!(quorum_ready(&replies, Duration::from_millis(600)));
        assert!(!quorum_ready(&replies[..2], Duration::from_millis(900)));
    }

    #[test]
    fn bucket_ordering_prefers_tier_then_historical_latency() {
        let mut values = vec![
            bucket("tier4-fast", LocationTier::Tier4, 12),
            bucket("tier1-slow", LocationTier::Tier1, 180),
            bucket("tier1-fast", LocationTier::Tier1, 40),
            bucket("tier2-mid", LocationTier::Tier2, 90),
        ];
        values.sort_by(bucket_rank);
        assert_eq!(values[0].city, "tier1-fast");
        assert_eq!(values[1].city, "tier1-slow");
        assert_eq!(values[2].city, "tier2-mid");
        assert_eq!(values[3].city, "tier4-fast");
    }

    #[test]
    fn fresh_cache_hits_only_for_the_same_network() {
        store_cache("wlan-a", &completed("a"));
        assert!(cached_status("wlan-a").is_some());
        assert!(cached_status("wlan-a").unwrap().cached);
        assert!(cached_status("cell-b").is_none());
        assert!(cached_status("").is_none());
    }

    #[test]
    fn stale_cache_expires_after_the_ttl() {
        {
            let mut cache = race_cache()
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            *cache = Some(CachedRace {
                fingerprint: "wlan-a".into(),
                completed_at: Instant::now() - PREWARM_TTL - Duration::from_secs(1),
                status: completed("stale"),
            });
        }
        assert!(cached_status("wlan-a").is_none());
    }

    #[test]
    fn in_flight_races_coalesce_only_on_the_same_network() {
        assert!(should_join(true, "wlan-a", "wlan-a"));
        assert!(!should_join(true, "wlan-a", "cell-b"));
        assert!(!should_join(false, "wlan-a", "wlan-a"));
        assert!(!should_join(true, "wlan-a", ""));
    }

    #[tokio::test]
    async fn cancellation_is_terminal_and_aborts_the_race() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut target = bucket("Nowhere", LocationTier::Tier4, 50);
        let mut stall = node("stall", ProtocolKind::Trojan, "127.0.0.1");
        stall.host = "127.0.0.1".into();
        stall.port = port;
        stall.ci_latency_ms = 50;
        target.nodes = vec![stall];
        let started = start_race(FastestRaceOptions {
            locations: vec![target],
            network_fingerprint: String::new(),
        })
        .await
        .unwrap();
        assert!(started.running);
        tokio::time::sleep(Duration::from_millis(30)).await;
        let cancelled = cancel_race();
        assert!(cancelled.cancelled);
        assert!(!cancelled.running);
        tokio::time::sleep(Duration::from_millis(120)).await;
        let status = race_status();
        assert!(!status.running);
        assert!(status.cancelled || status.phase == "cancelled");
        drop(listener);
    }
}
