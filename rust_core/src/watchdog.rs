use std::collections::HashSet;
use std::time::{Duration, Instant};

use anyhow::Result;
use reqwest::StatusCode;

use crate::diversity;
use crate::manifest::EndpointNode;

pub const PROBE_204_URLS: [&str; 2] = [
    "https://www.google.com/generate_204",
    "https://connectivitycheck.gstatic.com/generate_204",
];
pub const PROBE_204_URL: &str = PROBE_204_URLS[0];
pub const PROBE_CHUNK_URLS: [&str; 3] = [
    "https://raw.githubusercontent.com/HM-dev3/Vesper/main/Cargo.lock",
    "https://cdn.jsdelivr.net/npm/jquery@3.7.1/dist/jquery.min.js",
    "https://speed.cloudflare.com/__down?bytes=65536",
];
pub const PROBE_CHUNK_URL: &str = PROBE_CHUNK_URLS[0];
pub const PROBE_MIN_BYTES: usize = 65_536;
pub const PROBE_BUDGET: Duration = Duration::from_millis(3_500);
pub const CHUNK_STALL_TIMEOUT: Duration = Duration::from_millis(1_200);
pub const FREEZE_16KB_THRESHOLD: usize = 14 * 1024;
pub const STALL_WINDOW: Duration = Duration::from_secs(3);
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(25);
pub const QUARANTINE_SECS: u64 = 30 * 60;
pub const STALL_UPLOAD_FLOOR: u64 = 4 * 1024;
pub const SINGLE_SHOT_CONNECT_BUDGET: Duration = Duration::from_millis(1_800);
pub const SINGLE_SHOT_TOTAL_BUDGET: Duration = Duration::from_millis(2_500);
pub const SINGLE_SHOT_NON_CF_URL: &str =
    "https://raw.githubusercontent.com/HM-dev3/Vesper/main/Cargo.lock";
pub const SINGLE_SHOT_CF_URL: &str = "https://speed.cloudflare.com/__down?bytes=65536";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SingleShotResult {
    pub latency_ms: u32,
    pub bytes: usize,
    pub source: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchdogProbe {
    pub latency_ms: u32,
    pub bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamFailure {
    pub kind: String,
    pub received: usize,
    pub detail: String,
}

impl StreamFailure {
    pub fn label(&self) -> String {
        match self.kind.as_str() {
            "stalled_after_16kb" => format!("stalled_after_16kb ({} bytes)", self.received),
            "timeout" => format!("timeout ({} bytes)", self.received),
            other => format!("{other}: {}", self.detail),
        }
    }
}

pub fn classify_stream_failure(received: usize, required: usize, timed_out: bool) -> String {
    if received >= FREEZE_16KB_THRESHOLD && received < required {
        return "stalled_after_16kb".into();
    }
    if timed_out {
        return "timeout".into();
    }
    "payload_truncated".into()
}

pub async fn fetch_64kib_stream(
    client: &reqwest::Client,
) -> std::result::Result<usize, StreamFailure> {
    let overall = async {
        let mut last_error: Option<StreamFailure> = None;
        for url in PROBE_CHUNK_URLS {
            match fetch_one_stream(client, url).await {
                Ok(bytes) => return Ok(bytes),
                Err(error) => {
                    let fatal_for_node = error.kind == "stalled_after_16kb";
                    last_error = Some(error);
                    if fatal_for_node {
                        break;
                    }
                }
            }
        }
        Err(last_error.unwrap_or_else(|| StreamFailure {
            kind: "network".into(),
            received: 0,
            detail: "no probe URL attempted".into(),
        }))
    };
    match tokio::time::timeout(PROBE_BUDGET, overall).await {
        Ok(result) => result,
        Err(_) => Err(StreamFailure {
            kind: "timeout".into(),
            received: 0,
            detail: format!(
                "64 KiB transfer exceeded {} ms budget",
                PROBE_BUDGET.as_millis()
            ),
        }),
    }
}

async fn fetch_one_stream(
    client: &reqwest::Client,
    url: &str,
) -> std::result::Result<usize, StreamFailure> {
    let response = client.get(url).send().await.map_err(|error| {
        let text = error.to_string();
        let lower = text.to_ascii_lowercase();
        StreamFailure {
            kind: if error.is_timeout() {
                "timeout".into()
            } else if lower.contains("tls")
                || lower.contains("certificate")
                || lower.contains("reset")
            {
                "tls_error".into()
            } else {
                "network".into()
            },
            received: 0,
            detail: text,
        }
    })?;
    if !response.status().is_success() {
        return Err(StreamFailure {
            kind: "http_status".into(),
            received: 0,
            detail: format!("HTTP {}", response.status().as_u16()),
        });
    }
    let mut stream = response;
    let mut received = 0usize;
    while received < PROBE_MIN_BYTES {
        let next = tokio::time::timeout(CHUNK_STALL_TIMEOUT, stream.chunk()).await;
        match next {
            Ok(Ok(Some(chunk))) => {
                received += chunk.len();
            }
            Ok(Ok(None)) => {
                return Err(StreamFailure {
                    kind: classify_stream_failure(received, PROBE_MIN_BYTES, false),
                    received,
                    detail: format!("stream ended at {received} of {PROBE_MIN_BYTES} bytes"),
                });
            }
            Ok(Err(error)) => {
                return Err(StreamFailure {
                    kind: classify_stream_failure(received, PROBE_MIN_BYTES, false),
                    received,
                    detail: error.to_string(),
                });
            }
            Err(_) => {
                return Err(StreamFailure {
                    kind: classify_stream_failure(received, PROBE_MIN_BYTES, true),
                    received,
                    detail: format!("chunk stalled after {received} bytes"),
                });
            }
        }
    }
    Ok(received)
}

pub async fn probe_204(client: &reqwest::Client) -> std::result::Result<(), String> {
    let mut last = String::new();
    for url in PROBE_204_URLS {
        match client.get(url).send().await {
            Ok(response) if response.status() == StatusCode::NO_CONTENT => return Ok(()),
            Ok(response) => last = format!("{url} returned HTTP {}", response.status().as_u16()),
            Err(error) => last = format!("{url} {}", error),
        }
    }
    Err(last)
}

async fn single_shot_one(
    client: reqwest::Client,
    url: &'static str,
    source: &'static str,
) -> std::result::Result<SingleShotResult, StreamFailure> {
    let started = Instant::now();
    let response = client
        .get(url)
        .header(reqwest::header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(|error| {
            let text = error.to_string();
            let lower = text.to_ascii_lowercase();
            StreamFailure {
                kind: if error.is_timeout() {
                    "timeout".into()
                } else if lower.contains("tls")
                    || lower.contains("certificate")
                    || lower.contains("reset")
                {
                    "tls_error".into()
                } else {
                    "network".into()
                },
                received: 0,
                detail: text,
            }
        })?;
    if response.status().as_u16() != 200 {
        return Err(StreamFailure {
            kind: "http_status".into(),
            received: 0,
            detail: format!("HTTP {}", response.status().as_u16()),
        });
    }
    let mut stream = response;
    let mut received = 0usize;
    while received < PROBE_MIN_BYTES {
        match tokio::time::timeout(CHUNK_STALL_TIMEOUT, stream.chunk()).await {
            Ok(Ok(Some(chunk))) => received += chunk.len(),
            Ok(Ok(None)) => {
                return Err(StreamFailure {
                    kind: classify_stream_failure(received, PROBE_MIN_BYTES, false),
                    received,
                    detail: format!("stream ended at {received} of {PROBE_MIN_BYTES} bytes"),
                });
            }
            Ok(Err(error)) => {
                return Err(StreamFailure {
                    kind: classify_stream_failure(received, PROBE_MIN_BYTES, false),
                    received,
                    detail: error.to_string(),
                });
            }
            Err(_) => {
                return Err(StreamFailure {
                    kind: classify_stream_failure(received, PROBE_MIN_BYTES, true),
                    received,
                    detail: format!("chunk stalled after {received} bytes"),
                });
            }
        }
    }
    Ok(SingleShotResult {
        latency_ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
        bytes: received,
        source,
    })
}

pub async fn probe_single_shot(
    proxy_url: &str,
    connect_budget: Duration,
    total_budget: Duration,
) -> Result<SingleShotResult> {
    crate::crypto::ensure_provider();
    let client = reqwest::Client::builder()
        .proxy(reqwest::Proxy::all(proxy_url)?)
        .timeout(total_budget)
        .connect_timeout(connect_budget)
        .pool_max_idle_per_host(0)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("VspWatchdog/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let overall = async {
        let non_cf = single_shot_one(client.clone(), SINGLE_SHOT_NON_CF_URL, "non-cloudflare");
        let cloudflare = single_shot_one(client.clone(), SINGLE_SHOT_CF_URL, "cloudflare");
        tokio::pin!(non_cf);
        tokio::pin!(cloudflare);
        let mut non_cf_done = false;
        let mut cf_done = false;
        let mut last_error: Option<StreamFailure> = None;
        while !(non_cf_done && cf_done) {
            tokio::select! {
                result = &mut non_cf, if !non_cf_done => {
                    non_cf_done = true;
                    match result {
                        Ok(hit) => return Ok(hit),
                        Err(error) => last_error = Some(error),
                    }
                }
                result = &mut cloudflare, if !cf_done => {
                    cf_done = true;
                    match result {
                        Ok(hit) => return Ok(hit),
                        Err(error) => last_error = Some(error),
                    }
                }
            }
        }
        Err(anyhow::anyhow!(
            "single-shot probes failed: {}",
            last_error
                .map(|error| error.label())
                .unwrap_or_else(|| "network error".into())
        ))
    };
    let result = tokio::time::timeout(total_budget, overall)
        .await
        .map_err(|_| {
            anyhow::anyhow!(
                "single-shot 64 KiB readiness exceeded {} ms",
                total_budget.as_millis()
            )
        })??;
    if result.bytes < PROBE_MIN_BYTES {
        anyhow::bail!(
            "stalled_after_16kb: single-shot received {} of {} bytes",
            result.bytes,
            PROBE_MIN_BYTES
        );
    }
    Ok(result)
}

pub async fn verify_proxy_single_shot(
    port: u16,
    connect_budget: Duration,
    total_budget: Duration,
) -> Result<SingleShotResult> {
    probe_single_shot(
        &format!("socks5h://127.0.0.1:{port}"),
        connect_budget,
        total_budget,
    )
    .await
}

pub async fn probe_through_proxy(proxy_url: &str, budget: Duration) -> Result<WatchdogProbe> {
    let connect_budget = budget.min(SINGLE_SHOT_CONNECT_BUDGET);
    let shot = probe_single_shot(proxy_url, connect_budget, budget).await?;
    Ok(WatchdogProbe {
        latency_ms: shot.latency_ms,
        bytes: shot.bytes,
    })
}

pub async fn verify_proxy_liveness(port: u16, budget: Duration) -> Result<WatchdogProbe> {
    probe_through_proxy(&format!("socks5h://127.0.0.1:{port}"), budget).await
}

#[derive(Debug, Default)]
pub struct StallTracker {
    anchor_up: u64,
    anchor_down: u64,
    anchor_at: Option<Instant>,
    last_up: u64,
    last_down: u64,
}

impl StallTracker {
    pub fn observe(&mut self, now: Instant, upload_total: u64, download_total: u64) -> bool {
        if let (Some(anchor_at), _) = (self.anchor_at, self.anchor_down) {
            let up_grew = upload_total.saturating_sub(self.anchor_up) >= STALL_UPLOAD_FLOOR;
            let down_flat = download_total.saturating_sub(self.anchor_down) == 0;
            if up_grew && down_flat && now.duration_since(anchor_at) >= STALL_WINDOW {
                self.anchor_up = upload_total;
                self.anchor_down = download_total;
                self.anchor_at = Some(now);
                return true;
            }
            if download_total != self.anchor_down {
                self.anchor_up = upload_total;
                self.anchor_down = download_total;
                self.anchor_at = Some(now);
            }
            self.last_up = upload_total;
            self.last_down = download_total;
            return false;
        }
        self.anchor_up = upload_total;
        self.anchor_down = download_total;
        self.anchor_at = Some(now);
        self.last_up = upload_total;
        self.last_down = download_total;
        false
    }

    pub fn reset(&mut self) {
        self.anchor_at = None;
        self.anchor_up = 0;
        self.anchor_down = 0;
        self.last_up = 0;
        self.last_down = 0;
    }
}

pub fn pick_next_outbound(
    nodes: &[EndpointNode],
    current_index: usize,
    quarantined: &HashSet<String>,
    prefer_different: bool,
) -> Option<(usize, EndpointNode)> {
    if nodes.len() < 2 {
        return None;
    }
    if prefer_different {
        if let Some(index) = diversity::next_diverse_index(nodes, current_index, quarantined) {
            return Some((index, nodes[index].clone()));
        }
        return None;
    }
    let index = (current_index + 1) % nodes.len();
    if !quarantined.contains(&nodes[index].id) {
        return Some((index, nodes[index].clone()));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{NodeConfig, ProtocolKind};

    fn node(id: &str, host: &str, protocol: ProtocolKind) -> EndpointNode {
        EndpointNode {
            id: id.into(),
            host: host.into(),
            port: 443,
            protocol,
            display_name: format!("Test · City · {id}"),
            credential_hash: "a".repeat(64),
            latency_ms: 50,
            ci_latency_ms: 50,
            median_rtt_ms: 50,
            jitter_ms: 4,
            uptime_ratio: 1.0,
            packet_stability: 1.0,
            quality_score: 0.9,
            throughput_kbps: 1_200,
            stealth_capable: true,
            exit_ip: "203.0.113.1".into(),
            verified_at: 0,
            config: NodeConfig::default(),
            transport: String::new(),
            asn_group: String::new(),
            tspu_throttled_asn: false,
        }
    }

    #[test]
    fn readiness_requires_full_64kib_not_16_or_24_kib() {
        assert_eq!(PROBE_MIN_BYTES, 65_536);
        assert_eq!(PROBE_BUDGET, Duration::from_millis(3_500));
        assert_eq!(
            classify_stream_failure(16_384, 65_536, true),
            "stalled_after_16kb"
        );
        assert_eq!(
            classify_stream_failure(24_576, 65_536, false),
            "stalled_after_16kb"
        );
        assert_eq!(classify_stream_failure(8_192, 65_536, true), "timeout");
        assert_eq!(classify_stream_failure(65_536, 65_536, true), "timeout");
    }

    #[test]
    fn stall_tracker_fires_after_three_seconds_of_upload_without_download() {
        let mut tracker = StallTracker::default();
        let start = Instant::now();
        assert!(!tracker.observe(start, 0, 0));
        assert!(!tracker.observe(start + Duration::from_millis(1000), 6_000, 0));
        assert!(!tracker.observe(start + Duration::from_millis(2500), 12_000, 0));
        assert!(tracker.observe(start + Duration::from_millis(3050), 18_000, 0));
        assert!(!tracker.observe(start + Duration::from_millis(3600), 19_000, 0));
    }

    #[test]
    fn stall_tracker_stays_quiet_while_download_moves() {
        let mut tracker = StallTracker::default();
        let start = Instant::now();
        assert!(!tracker.observe(start, 0, 0));
        assert!(!tracker.observe(start + Duration::from_millis(1500), 10_000, 512));
        assert!(!tracker.observe(start + Duration::from_millis(3200), 24_000, 4096));
        assert!(!tracker.observe(start + Duration::from_millis(4000), 30_000, 8192));
    }

    #[test]
    fn next_outbound_prefers_a_different_host_and_protocol() {
        let nodes = vec![
            node("a", "10.0.0.1", ProtocolKind::VlessReality),
            node("b", "10.0.0.2", ProtocolKind::VlessReality),
            node("c", "10.0.0.3", ProtocolKind::Hysteria2),
            node("d", "10.0.0.4", ProtocolKind::VlessReality),
        ];
        let quarantined: HashSet<String> = ["b".to_string()].into_iter().collect();
        let (index, picked) = pick_next_outbound(&nodes, 0, &quarantined, true).unwrap();
        assert_ne!(index, 0);
        assert_ne!(picked.id, "a");
        assert_ne!(picked.host, "10.0.0.1");
        assert_eq!(picked.id, "c");
        let all: HashSet<String> = ["b", "c", "d"].iter().map(|id| id.to_string()).collect();
        assert!(pick_next_outbound(&nodes, 0, &all, true).is_none());
        assert!(pick_next_outbound(&nodes[..1], 0, &HashSet::new(), true).is_none());
    }
}
