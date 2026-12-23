use std::collections::HashSet;
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use reqwest::StatusCode;

use crate::manifest::EndpointNode;

pub const PROBE_204_URL: &str = "https://connectivitycheck.gstatic.com/generate_204";
pub const PROBE_CHUNK_URL: &str = "https://speed.cloudflare.com/__down?bytes=24576";
pub const PROBE_MIN_BYTES: usize = 24 * 1024;
pub const PROBE_BUDGET: Duration = Duration::from_millis(2_500);
pub const STALL_WINDOW: Duration = Duration::from_secs(3);
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(25);
pub const QUARANTINE_SECS: u64 = 30 * 60;
pub const STALL_UPLOAD_FLOOR: u64 = 4 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatchdogProbe {
    pub latency_ms: u32,
    pub bytes: usize,
}

pub async fn probe_through_proxy(proxy_url: &str, budget: Duration) -> Result<WatchdogProbe> {
    let started = Instant::now();
    let client = reqwest::Client::builder()
        .proxy(reqwest::Proxy::all(proxy_url)?)
        .timeout(budget)
        .connect_timeout(budget)
        .pool_max_idle_per_host(0)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("VspWatchdog/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let response = client.get(PROBE_204_URL).send().await?;
    if response.status() != StatusCode::NO_CONTENT {
        bail!("liveness 204 probe returned HTTP {}", response.status());
    }
    let response = client.get(PROBE_CHUNK_URL).send().await?;
    if !response.status().is_success() {
        bail!("liveness chunk probe returned HTTP {}", response.status());
    }
    let bytes = response.bytes().await?;
    if bytes.len() < PROBE_MIN_BYTES {
        bail!(
            "liveness chunk probe returned only {} bytes (24 KiB required)",
            bytes.len()
        );
    }
    Ok(WatchdogProbe {
        latency_ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
        bytes: bytes.len(),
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
    let current = nodes.get(current_index)?;
    let order = |offset: usize| (current_index + offset) % nodes.len();
    let mut preferred: Option<(usize, EndpointNode)> = None;
    let mut fallback: Option<(usize, EndpointNode)> = None;
    for offset in 1..nodes.len() {
        let index = order(offset);
        let node = &nodes[index];
        if quarantined.contains(&node.id) {
            continue;
        }
        if fallback.is_none() {
            fallback = Some((index, node.clone()));
        }
        if prefer_different
            && (node.host != current.host || node.protocol != current.protocol)
            && node.host != current.host
        {
            preferred = Some((index, node.clone()));
            break;
        }
        if !prefer_different && preferred.is_none() {
            preferred = Some((index, node.clone()));
        }
    }
    preferred.or(fallback)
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
        }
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
        assert!(pick_next_outbound(&nodes, 0, &HashSet::new(), false).is_some());
        let all: HashSet<String> = ["b", "c", "d"].iter().map(|id| id.to_string()).collect();
        assert!(pick_next_outbound(&nodes, 0, &all, true).is_none());
        assert!(pick_next_outbound(&nodes[..1], 0, &HashSet::new(), true).is_none());
    }
}
