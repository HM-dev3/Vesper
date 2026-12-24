use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use tokio::process::{Child, Command};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};
use tracing::{debug, info, warn};

use crate::parse::NodeDraft;
use crate::verify::is_public_ip;
use crate::verify::singbox::{build_config, version_at_least, ConfigError};
use vpn_core::ProtocolKind;

const PROBE_204: &str = "https://connectivitycheck.gstatic.com/generate_204";
const PROBE_TRACE: &str = "https://www.cloudflare.com/cdn-cgi/trace";
const PROBE_LARGE: &str = "https://speed.cloudflare.com/__down?bytes=2097152";
const PROBE_CONFIRM_URLS: [&str; 3] = [
    "https://raw.githubusercontent.com/HM-dev3/Vesper/main/Cargo.lock",
    "https://cdn.jsdelivr.net/npm/jquery@3.7.1/dist/jquery.min.js",
    "https://speed.cloudflare.com/__down?bytes=65536",
];
const MIN_LARGE_BYTES: usize = 2 * 1024 * 1024;
const MIN_CONFIRM_BYTES: usize = 65_536;
const STALL_16KB_BYTES: usize = 14 * 1024;
const CONFIRM_TOTAL_BUDGET_MS: u64 = 8_000;
const CONFIRM_CHUNK_STALL_MS: u64 = 2_000;
const READINESS_BUDGET_MS: u64 = 3_500;
const PAYLOAD_BUDGET_MS: u64 = 4_000;
const PROBE_204_BUDGET_MS: u64 = 2_500;
const CONFIRM_GAP_MS: u64 = 600;
const POST_PAYLOAD_GAP_MS: u64 = 1_500;
const CHUNK_STALL_MS: u64 = 1_500;
const MAX_JITTER_MS: u32 = 100;
const MIN_THROUGHPUT_KBPS: u32 = 800;
const MAX_PAYLOAD_SECONDS: f64 = 3.5;
const SAMPLE_COUNT: u32 = 3;

#[derive(Debug, Clone)]
pub struct VerifyReject {
    pub code: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifiedNode {
    pub draft: NodeDraft,
    pub latency_ms: u32,
    pub jitter_ms: u32,
    pub readiness_ms: u32,
    pub throughput_kbps: u32,
    pub exit_ip: String,
}

#[derive(Debug)]
pub struct VerifyOutcome {
    pub node_id: String,
    pub protocol: ProtocolKind,
    pub result: Result<VerifiedNode, VerifyReject>,
}

pub struct Verifier {
    path: PathBuf,
    version: String,
    payload_gate: Arc<tokio::sync::Semaphore>,
}

fn payload_concurrency() -> usize {
    std::env::var("VESPER_PAYLOAD_CONCURRENCY")
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(3)
        .clamp(1, 16)
}

impl Verifier {
    pub async fn detect(explicit: Option<PathBuf>) -> Result<Self> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(path) = explicit {
            candidates.push(path);
        }
        if let Ok(env_path) = std::env::var("SING_BOX_BIN") {
            if !env_path.trim().is_empty() {
                candidates.push(PathBuf::from(env_path));
            }
        }
        candidates.push(PathBuf::from("sing-box"));
        candidates.dedup();

        let mut failures = Vec::new();
        for candidate in candidates {
            let output = timeout(
                Duration::from_secs(10),
                Command::new(&candidate).arg("version").output(),
            )
            .await;
            let output = match output {
                Ok(Ok(output)) => output,
                Ok(Err(error)) => {
                    failures.push(format!("{}: {error}", candidate.display()));
                    continue;
                }
                Err(_) => {
                    failures.push(format!("{}: timed out", candidate.display()));
                    continue;
                }
            };
            let version = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            if !output.status.success() || !version.contains("sing-box") {
                failures.push(format!("{}: not a sing-box binary", candidate.display()));
                continue;
            }
            if !version_at_least(&version, 1, 14) {
                bail!(
                    "sing-box at {} is too old; 1.14+ is required for OpenVPN endpoint verification\n{}",
                    candidate.display(),
                    version.trim()
                );
            }
            let summary = version
                .lines()
                .find(|line| line.contains("sing-box version"))
                .unwrap_or("sing-box")
                .trim()
                .to_string();
            info!(binary = %candidate.display(), version = %summary, "sing-box verifier ready");
            return Ok(Self {
                path: candidate,
                version: summary,
                payload_gate: Arc::new(tokio::sync::Semaphore::new(payload_concurrency())),
            });
        }
        bail!(
            "sing-box 1.14+ was not found. Install it or pass --sing-box <path>.\nTried: {}",
            failures.join("; ")
        )
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    async fn check_config(&self, config_path: &Path) -> Result<(), String> {
        let output = timeout(
            Duration::from_secs(12),
            Command::new(&self.path)
                .arg("check")
                .arg("-c")
                .arg(config_path)
                .output(),
        )
        .await
        .map_err(|_| "sing-box check timed out".to_string())?
        .map_err(|error| format!("sing-box check failed to start: {error}"))?;
        if output.status.success() {
            Ok(())
        } else {
            Err(format!(
                "sing-box rejected the generated config: {}",
                stderr_tail_from_bytes(&output.stderr)
            ))
        }
    }
}

pub async fn local_exit_ip() -> Result<String> {
    vpn_core::crypto::ensure_provider();
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("VesperVerifier/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let response = client
        .get(PROBE_TRACE)
        .send()
        .await
        .context("fetching local Cloudflare trace")?;
    if !response.status().is_success() {
        bail!("local trace returned HTTP {}", response.status());
    }
    let text = response.text().await.context("reading local trace")?;
    let ip = parse_trace_ip(&text).context("local trace did not contain an IP")?;
    let parsed: IpAddr = ip.parse().context("local trace IP is invalid")?;
    if !is_public_ip(&parsed) {
        bail!("local trace IP {ip} is not a public address");
    }
    Ok(ip)
}

fn parse_trace_ip(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix("ip="))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub async fn verify_all(
    verifier: Arc<Verifier>,
    nodes: Vec<NodeDraft>,
    workers: usize,
    budget: Duration,
    local_ip: String,
) -> Vec<VerifyOutcome> {
    let deadline = Instant::now() + budget;
    let semaphore = Arc::new(Semaphore::new(workers.max(1)));
    let completed = Arc::new(AtomicUsize::new(0));
    let total = nodes.len();
    let mut tasks = JoinSet::new();

    for node in nodes {
        let verifier = verifier.clone();
        let semaphore = semaphore.clone();
        let completed = completed.clone();
        let local_ip = local_ip.clone();
        tasks.spawn(async move {
            let _permit = semaphore
                .acquire_owned()
                .await
                .expect("verification semaphore is never closed");
            let node_id = node.node_id();
            let protocol = node.protocol;
            let result = verify_one(&verifier, &node, deadline, &local_ip).await;
            let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
            if done % 10 == 0 || done == total {
                info!(done, total, "tunnel verification progress");
            }
            VerifyOutcome {
                node_id,
                protocol,
                result,
            }
        });
    }

    let mut outcomes = Vec::with_capacity(total);
    while let Some(joined) = tasks.join_next().await {
        match joined {
            Ok(outcome) => outcomes.push(outcome),
            Err(error) => warn!(%error, "verification worker crashed"),
        }
    }
    outcomes.sort_by(|left, right| left.node_id.cmp(&right.node_id));
    outcomes
}

async fn verify_one(
    verifier: &Verifier,
    node: &NodeDraft,
    deadline: Instant,
    local_ip: &str,
) -> Result<VerifiedNode, VerifyReject> {
    if Instant::now() >= deadline {
        return Err(reject("budget_exhausted", "verification budget exhausted"));
    }

    let temp = tempfile::TempDir::new()
        .map_err(|error| reject("internal_error", format!("temp dir: {error}")))?;
    let config_path = temp.path().join("config.json");
    let stderr_path = temp.path().join("stderr.log");

    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|error| reject("internal_error", format!("port allocation: {error}")))?;
    let port = listener
        .local_addr()
        .map_err(|error| reject("internal_error", format!("port lookup: {error}")))?
        .port();
    drop(listener);

    let generated = build_config(node, port, verifier.version()).map_err(|error| match error {
        ConfigError::Invalid(message) => reject("config_invalid", message),
        ConfigError::Unsupported(message) => reject("verifier_unsupported", message),
    })?;
    let encoded = serde_json::to_vec_pretty(&generated.json)
        .map_err(|error| reject("internal_error", format!("config encode: {error}")))?;
    std::fs::write(&config_path, encoded)
        .map_err(|error| reject("internal_error", format!("config write: {error}")))?;

    if let Err(message) = verifier.check_config(&config_path).await {
        return Err(reject("config_invalid", message));
    }

    let stderr_file = std::fs::File::create(&stderr_path)
        .map_err(|error| reject("internal_error", format!("stderr file: {error}")))?;

    let mut child = Command::new(&verifier.path)
        .arg("run")
        .arg("-c")
        .arg(&config_path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::from(stderr_file))
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| reject("tunnel_start_failed", format!("spawn sing-box: {error}")))?;

    vpn_core::crypto::ensure_provider();
    let proxy = format!("socks5h://127.0.0.1:{port}");
    let client = match Client::builder()
        .proxy(
            reqwest::Proxy::all(&proxy)
                .map_err(|error| reject("internal_error", format!("proxy config: {error}")))?,
        )
        .connect_timeout(Duration::from_millis(3_500))
        .pool_max_idle_per_host(2)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("VesperVerifier/", env!("CARGO_PKG_VERSION")))
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            stop_child(&mut child).await;
            return Err(reject("internal_error", format!("probe client: {error}")));
        }
    };

    let listen_deadline = Instant::now() + Duration::from_millis(4_000);
    while Instant::now() < listen_deadline {
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        if tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .is_ok()
        {
            break;
        }
        sleep(Duration::from_millis(60)).await;
    }

    let outcome = drive_verification(
        verifier,
        node,
        &client,
        &mut child,
        &stderr_path,
        deadline,
        local_ip,
    )
    .await;

    stop_child(&mut child).await;
    outcome
}

async fn drive_verification(
    verifier: &Verifier,
    node: &NodeDraft,
    client: &Client,
    child: &mut Child,
    stderr_path: &Path,
    deadline: Instant,
    local_ip: &str,
) -> Result<VerifiedNode, VerifyReject> {
    let started = Instant::now();
    let mut ready = false;
    let mut readiness_ms = 0u32;
    while started.elapsed() < Duration::from_millis(READINESS_BUDGET_MS) {
        if Instant::now() >= deadline {
            return Err(reject("budget_exhausted", "verification budget exhausted"));
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(reject(
                "tunnel_start_failed",
                format!(
                    "sing-box exited early ({status}): {}",
                    stderr_tail(stderr_path)
                ),
            ));
        }
        let probe_start = Instant::now();
        match timeout(Duration::from_millis(PROBE_204_BUDGET_MS), send_204(client)).await {
            Ok(Ok(true)) => {
                let elapsed = probe_start.elapsed().as_millis();
                readiness_ms = u32::try_from(started.elapsed().as_millis())
                    .unwrap_or(u32::MAX)
                    .max(u32::try_from(elapsed).unwrap_or(1));
                ready = true;
                break;
            }
            _ => sleep(Duration::from_millis(150)).await,
        }
    }
    if !ready {
        return Err(reject(
            "readiness_timeout",
            format!(
                "204 was not returned within {} ms: {}",
                READINESS_BUDGET_MS,
                stderr_tail(stderr_path)
            ),
        ));
    }

    let mut latencies = Vec::new();
    let mut last_probe_error = None;
    for index in 0..SAMPLE_COUNT {
        if index > 0 {
            sleep(Duration::from_millis(CONFIRM_GAP_MS)).await;
        }
        if Instant::now() >= deadline {
            return Err(reject("budget_exhausted", "verification budget exhausted"));
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(reject(
                "tunnel_start_failed",
                format!(
                    "sing-box exited during probing ({status}): {}",
                    stderr_tail(stderr_path)
                ),
            ));
        }
        let start = Instant::now();
        match timeout(Duration::from_millis(2_000), send_204(client)).await {
            Ok(Ok(true)) => {
                let elapsed = start.elapsed().as_millis();
                latencies.push(u32::try_from(elapsed).unwrap_or(u32::MAX).max(1));
            }
            Ok(Ok(false)) => last_probe_error = Some("unexpected HTTP status".to_string()),
            Ok(Err(error)) => last_probe_error = Some(error),
            Err(_) => last_probe_error = Some("probe timed out".to_string()),
        }
    }

    if latencies.len() < SAMPLE_COUNT as usize {
        return Err(reject(
            "probe_failed",
            last_probe_error.unwrap_or_else(|| "a confirmation probe failed".into()),
        ));
    }
    let (latency_ms, jitter_ms) = summarize(&latencies);
    if jitter_ms > MAX_JITTER_MS {
        return Err(reject(
            "high_jitter",
            format!("{jitter_ms} ms jitter exceeds the {MAX_JITTER_MS} ms floor"),
        ));
    }

    let trace = timeout(Duration::from_secs(10), async {
        let response = client.get(PROBE_TRACE).send().await?;
        if !response.status().is_success() {
            anyhow::bail!("trace returned HTTP {}", response.status());
        }
        let text = response.text().await?;
        anyhow::Ok(text)
    })
    .await
    .map_err(|_| reject("trace_failed", "exit IP trace timed out"))?
    .map_err(|error: anyhow::Error| reject("trace_failed", format!("{error:#}")))?;

    let exit_ip = parse_trace_ip(&trace)
        .ok_or_else(|| reject("trace_failed", "trace did not contain an IP"))?;
    let parsed_exit: IpAddr = exit_ip
        .parse()
        .map_err(|_| reject("exit_ip_unverified", "exit IP is malformed"))?;
    if !parsed_exit.is_ipv4() {
        return Err(reject(
            "exit_ip_unverified",
            "exit IP must be IPv4 for Android libbox",
        ));
    }
    if !is_public_ip(&parsed_exit) {
        return Err(reject(
            "exit_ip_unverified",
            format!("exit IP {exit_ip} is not public"),
        ));
    }
    if let Ok(local) = local_ip.parse::<IpAddr>() {
        if local == parsed_exit {
            return Err(reject(
                "exit_ip_unverified",
                "tunnel exit IP equals the local IP; traffic was not tunnelled",
            ));
        }
    }

    let payload_permit = match timeout(
        Duration::from_millis(20_000),
        verifier.payload_gate.clone().acquire_owned(),
    )
    .await
    {
        Ok(Ok(permit)) => permit,
        Ok(Err(_)) => return Err(reject("internal_error", "payload gate closed")),
        Err(_) => {
            return Err(reject(
                "payload_gate_timeout",
                "payload bandwidth gate timed out",
            ))
        }
    };
    let payload_start = Instant::now();
    let payload_len = match timeout(Duration::from_millis(PAYLOAD_BUDGET_MS), async {
        let response = client.get(PROBE_LARGE).send().await?;
        if !response.status().is_success() {
            anyhow::bail!("payload probe returned HTTP {}", response.status());
        }
        let mut stream = response;
        let mut received = 0usize;
        loop {
            match timeout(Duration::from_millis(CHUNK_STALL_MS), stream.chunk()).await {
                Ok(Ok(Some(chunk))) => received += chunk.len(),
                Ok(Ok(None)) => break,
                Ok(Err(error)) => {
                    if received >= STALL_16KB_BYTES && received < MIN_LARGE_BYTES {
                        anyhow::bail!("stalled_after_16kb at {received} bytes: {error}");
                    }
                    anyhow::bail!("payload stream error at {received} bytes: {error}");
                }
                Err(_) => {
                    if received >= STALL_16KB_BYTES && received < MIN_LARGE_BYTES {
                        anyhow::bail!("stalled_after_16kb at {received} bytes");
                    }
                    anyhow::bail!("payload stalled past {CHUNK_STALL_MS} ms at {received} bytes");
                }
            }
        }
        anyhow::Ok(received)
    })
    .await
    {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(error)) => {
            let message = format!("{error:#}");
            let code = if message.contains("stalled_after_16kb") {
                "stalled_after_16kb"
            } else {
                "payload_failed"
            };
            return Err(reject(code, message));
        }
        Err(_) => {
            return Err(reject(
                "throughput_timeout",
                format!("2 MiB payload did not finish within {PAYLOAD_BUDGET_MS} ms"),
            ))
        }
    };
    if payload_len < MIN_LARGE_BYTES {
        return Err(reject(
            "payload_failed",
            format!("2 MiB payload was truncated at {payload_len} bytes"),
        ));
    }
    let payload_seconds = payload_start.elapsed().as_secs_f64().max(0.001);
    let throughput_kbps = ((payload_len as f64 / 1024.0) / payload_seconds) as u32;
    if payload_seconds > MAX_PAYLOAD_SECONDS {
        return Err(reject(
            "payload_too_slow",
            format!(
                "2 MiB payload took {:.2} s (limit {:.1} s, {throughput_kbps} KB/s)",
                payload_seconds, MAX_PAYLOAD_SECONDS
            ),
        ));
    }
    if throughput_kbps < MIN_THROUGHPUT_KBPS {
        return Err(reject(
            "slow_relay",
            format!("{throughput_kbps} KB/s is below the {MIN_THROUGHPUT_KBPS} KB/s floor"),
        ));
    }

    drop(payload_permit);
    sleep(Duration::from_millis(POST_PAYLOAD_GAP_MS)).await;
    match timeout(Duration::from_millis(PROBE_204_BUDGET_MS), send_204(client)).await {
        Ok(Ok(true)) => {}
        Ok(Ok(false)) => {
            return Err(reject(
                "post_payload_failed",
                "confirmation 204 returned an unexpected status",
            ))
        }
        Ok(Err(error)) => {
            return Err(reject(
                "post_payload_failed",
                format!("confirmation 204 failed: {error}"),
            ))
        }
        Err(_) => {
            return Err(reject(
                "post_payload_failed",
                "confirmation 204 timed out after the payload",
            ))
        }
    }
    let confirm = match timeout(
        Duration::from_millis(CONFIRM_TOTAL_BUDGET_MS),
        fetch_confirm_64kib(client),
    )
    .await
    {
        Ok(Ok(bytes)) => bytes,
        Ok(Err((received, kind))) => {
            let code = if kind == "stalled_after_16kb" {
                "stalled_after_16kb"
            } else {
                "freeze_detected"
            };
            return Err(reject(
                code,
                format!("64 KiB non-CF anti-freeze check failed ({kind}) after {received} bytes"),
            ));
        }
        Err(_) => {
            return Err(reject(
                "freeze_detected",
                format!(
                    "64 KiB confirm exceeded {} ms total budget",
                    CONFIRM_TOTAL_BUDGET_MS
                ),
            ))
        }
    };
    if confirm < MIN_CONFIRM_BYTES {
        return Err(reject(
            "freeze_detected",
            format!("64 KiB confirm returned only {confirm} bytes"),
        ));
    }

    debug!(
        node = %node.host,
        protocol = %node.protocol,
        latency_ms,
        jitter_ms,
        readiness_ms,
        throughput_kbps,
        %exit_ip,
        payload_bytes = payload_len,
        "node verified"
    );

    Ok(VerifiedNode {
        draft: node.clone(),
        latency_ms,
        jitter_ms,
        readiness_ms,
        throughput_kbps,
        exit_ip,
    })
}

async fn fetch_confirm_64kib(client: &Client) -> Result<usize, (usize, String)> {
    let started = Instant::now();
    let mut last_err: (usize, String) = (0, "network".to_string());
    for url in PROBE_CONFIRM_URLS {
        if started.elapsed() >= Duration::from_millis(CONFIRM_TOTAL_BUDGET_MS) {
            break;
        }
        let response = match client
            .get(url)
            .header(reqwest::header::ACCEPT_ENCODING, "identity")
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => resp,
            Ok(resp) => {
                last_err = (0, format!("http_{}", resp.status().as_u16()));
                continue;
            }
            Err(error) => {
                last_err = (
                    0,
                    if error.is_timeout() {
                        "timeout".into()
                    } else {
                        "network".into()
                    },
                );
                continue;
            }
        };
        let mut stream = response;
        let mut received = 0usize;
        let mut fatal_stall = false;
        while received < MIN_CONFIRM_BYTES {
            let next = timeout(
                Duration::from_millis(CONFIRM_CHUNK_STALL_MS),
                stream.chunk(),
            )
            .await;
            match next {
                Ok(Ok(Some(chunk))) => received += chunk.len(),
                Ok(Ok(None)) => {
                    let kind = if received >= STALL_16KB_BYTES {
                        "stalled_after_16kb"
                    } else {
                        "eof_truncated"
                    };
                    last_err = (received, kind.to_string());
                    fatal_stall = kind == "stalled_after_16kb";
                    break;
                }
                Ok(Err(_)) => {
                    let kind = if received >= STALL_16KB_BYTES {
                        "stalled_after_16kb"
                    } else {
                        "body_error"
                    };
                    last_err = (received, kind.to_string());
                    fatal_stall = kind == "stalled_after_16kb";
                    break;
                }
                Err(_) => {
                    let kind = if received >= STALL_16KB_BYTES {
                        "stalled_after_16kb"
                    } else {
                        "timeout"
                    };
                    last_err = (received, kind.to_string());
                    fatal_stall = kind == "stalled_after_16kb";
                    break;
                }
            }
        }
        if received >= MIN_CONFIRM_BYTES {
            return Ok(received);
        }
        if fatal_stall {
            return Err(last_err);
        }
    }
    Err(last_err)
}

async fn send_204(client: &Client) -> Result<bool, String> {
    let response = client
        .get(PROBE_204)
        .send()
        .await
        .map_err(|error| format!("{error:#}"))?;
    let status = response.status();
    Ok(status == StatusCode::NO_CONTENT)
}

fn summarize(samples: &[u32]) -> (u32, u32) {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let median = if sorted.len() % 2 == 1 {
        sorted[sorted.len() / 2]
    } else {
        let upper = sorted[sorted.len() / 2];
        let lower = sorted[sorted.len() / 2 - 1];
        ((u64::from(lower) + u64::from(upper)) / 2) as u32
    };
    let jitter = sorted[sorted.len() - 1].saturating_sub(sorted[0]);
    (median.max(1), jitter)
}

fn stderr_tail(path: &Path) -> String {
    std::fs::read(path)
        .ok()
        .map(|bytes| stderr_tail_from_bytes(&bytes))
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "no stderr output".into())
}

fn stderr_tail_from_bytes(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return "no stderr output".into();
    }
    let tail: String = trimmed
        .chars()
        .rev()
        .take(500)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    tail.replace('\n', " ")
}

async fn stop_child(child: &mut Child) {
    let _ = child.start_kill();
    let _ = timeout(Duration::from_secs(3), child.wait()).await;
}

fn reject(code: &'static str, detail: impl Into<String>) -> VerifyReject {
    VerifyReject {
        code,
        detail: detail.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_floor_and_two_mib_payload_constants_are_enforced() {
        assert_eq!(MIN_LARGE_BYTES, 2 * 1024 * 1024);
        assert_eq!(MIN_THROUGHPUT_KBPS, 800);
        assert_eq!(MAX_PAYLOAD_SECONDS, 3.5);
        assert_eq!(POST_PAYLOAD_GAP_MS, 1_500);
        assert_eq!(MIN_CONFIRM_BYTES, 65_536);
    }

    #[test]
    fn trace_ip_is_parsed_from_cloudflare_output() {
        let trace = "fl=123\nh=www.cloudflare.com\nip=203.0.113.9\nts=1\n";
        assert_eq!(parse_trace_ip(trace).as_deref(), Some("203.0.113.9"));
        assert_eq!(parse_trace_ip("nothing"), None);
    }

    #[test]
    fn summarize_is_stable_for_three_and_even_samples() {
        assert_eq!(summarize(&[90, 30, 60]), (60, 60));
        assert_eq!(summarize(&[10, 40, 20, 30]), (25, 30));
    }

    #[test]
    fn stderr_tails_are_bounded_and_single_line() {
        let text = "a\n".repeat(500) + "fatal: bind failed";
        let tail = stderr_tail_from_bytes(text.as_bytes());
        assert!(tail.len() <= 500);
        assert!(tail.contains("fatal: bind failed"));
        assert!(!tail.contains('\n'));
    }
}
