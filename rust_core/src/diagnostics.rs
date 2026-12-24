use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::manifest::{EndpointNode, ProtocolKind};
use crate::{config_builder, crypto, diversity, manifest, version_feed, watchdog};

const MIRROR_BASES: [(&str, &str); 4] = [
    ("hasibm.com", "https://hasibm.com/vesper"),
    ("hm-dev3.github.io", "https://hm-dev3.github.io/Vesper"),
    (
        "raw.githubusercontent.com",
        "https://raw.githubusercontent.com/HM-dev3/Vesper/gh-pages",
    ),
    (
        "cdn.jsdelivr.net",
        "https://cdn.jsdelivr.net/gh/HM-dev3/Vesper@gh-pages",
    ),
];

pub const LABEL_REALITY_NONRAW: &str = "VLESS Reality (gRPC/WS)";
pub const LABEL_REALITY_VISION: &str = "VLESS Reality (Vision + Fragment)";
pub const LABEL_HYSTERIA2: &str = "Hysteria2 (UDP/QUIC)";
pub const LABEL_TLS_WS_FRAGMENT: &str = "Trojan / VLESS TLS+WS (Fragment)";
pub const LABEL_WARP: &str = "Cloudflare WARP (UDP)";

const SEED_MANIFEST_BYTES: &[u8] = include_bytes!("../../app/assets/directory/manifest.json");
const SEED_SIG_BYTES: &[u8] = include_bytes!("../../app/assets/directory/manifest.sig");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticTargetSpec {
    pub key: String,
    pub label: String,
    pub kind: String,
    pub host: String,
    pub port: u16,
    pub local_port: u16,
    pub outbound_tag: String,
    pub transport: String,
    pub asn_group: String,
    pub tspu_throttled_asn: bool,
    pub flow: String,
    pub available: bool,
    pub unavailable_reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProtocolProbeRaw {
    pub key: String,
    pub tcp_ms: Option<u32>,
    pub tcp_error: Option<String>,
    pub tls204_ok: bool,
    pub tls204_ms: Option<u32>,
    pub http204_error: Option<String>,
    pub stream_ok: bool,
    pub stream_bytes: u32,
    pub stream_ms: Option<u32>,
    pub stream_error: Option<String>,
    pub handshake_ok: bool,
    pub handshake_ms: Option<u32>,
    pub warp_on: Option<bool>,
    pub exit_ip_masked: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirrorRow {
    pub host: String,
    pub manifest_cell: String,
    pub manifest_detail: String,
    pub version_cell: String,
    pub sig_ok: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticPrep {
    pub app_version: String,
    pub os_label: String,
    pub transport_label: String,
    pub tls_backend: String,
    pub engine_label: String,
    pub direct_ip_masked: String,
    pub mirrors: Vec<MirrorRow>,
    pub version_verified: bool,
    pub version_source: String,
    pub version_summary: String,
    pub version_mirror_errors: Vec<String>,
    pub directory_source: String,
    pub loaded_nodes: u32,
    pub loaded_stealth: u32,
    pub bundled_nodes: u32,
    pub bundled_stealth: u32,
    pub bundled_non_throttled: u32,
    pub bundled_throttled: u32,
    pub bundled_transport_summary: String,
    pub seed_ladder_nodes: u32,
    pub stealth_mode: String,
    pub regional_bypass: String,
    pub dns_system: String,
    pub dns_cf: String,
    pub dns_google: String,
    pub plan_config_json: String,
    pub targets: Vec<DiagnosticTargetSpec>,
    pub sensitive: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ResultsEnvelope {
    elapsed_ms: u32,
    results: Vec<ProtocolProbeRaw>,
}

impl Default for ResultsEnvelope {
    fn default() -> Self {
        Self {
            elapsed_ms: 0,
            results: Vec::new(),
        }
    }
}

struct BuiltPlan {
    config: Value,
    targets: Vec<DiagnosticTargetSpec>,
    sensitive: Vec<String>,
}

struct MirrorFetch {
    label: String,
    ms: u32,
    body: Vec<u8>,
    received: usize,
}

pub fn mask_ip(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Ok(v4) = trimmed.parse::<Ipv4Addr>() {
        let o = v4.octets();
        return format!("{}.{}.{}.x/24", o[0], o[1], o[2]);
    }
    if trimmed.parse::<std::net::Ipv6Addr>().is_ok() {
        let parts: Vec<&str> = trimmed.split(':').filter(|p| !p.is_empty()).collect();
        if parts.len() >= 3 {
            return format!("{}:{}:{}::/48", parts[0], parts[1], parts[2]);
        }
    }
    "masked".to_string()
}

pub fn mask_ipv4_in_text(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let token: String = chars[start..i].iter().collect();
            let octets: Vec<&str> = token.split('.').collect();
            let valid = octets.len() == 4
                && octets
                    .iter()
                    .all(|part| !part.is_empty() && part.len() <= 3 && part.parse::<u8>().is_ok());
            if valid && token != "127.0.0.1" {
                let parts: Vec<&str> = token.split('.').collect();
                out.push_str(&format!("{}.{}.{}.x/24", parts[0], parts[1], parts[2]));
            } else {
                out.push_str(&token);
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn short_err(text: &str, limit: usize) -> String {
    let cleaned = mask_ipv4_in_text(text).replace(['\r', '\n'], " ");
    let single = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if single.chars().count() > limit {
        single.chars().take(limit).collect::<String>() + "…"
    } else {
        single
    }
}

fn is_tls_like(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("tls")
        || lower.contains("certificate")
        || lower.contains("handshake")
        || lower.contains("alert")
        || lower.contains("unknown issuer")
}

fn classify_reqwest_label(error: &reqwest::Error) -> &'static str {
    if error.is_timeout() {
        return "timeout";
    }
    let text = error.to_string().to_ascii_lowercase();
    if text.contains("reset") || is_tls_like(&text) {
        return "TLS reset";
    }
    if text.contains("dns") || text.contains("resolve") {
        return "DNS error";
    }
    "network error"
}

async fn fetch_mirror_body(client: &reqwest::Client, url: &str, max_ms: u64) -> MirrorFetch {
    let started = Instant::now();
    let response = client
        .get(url)
        .header(reqwest::header::ACCEPT_ENCODING, "identity")
        .header(reqwest::header::CACHE_CONTROL, "no-cache")
        .send()
        .await;
    let response = match response {
        Ok(resp) => resp,
        Err(error) => {
            return MirrorFetch {
                label: classify_reqwest_label(&error).to_string(),
                ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
                body: Vec::new(),
                received: 0,
            };
        }
    };
    let status = response.status();
    if status != reqwest::StatusCode::OK {
        return MirrorFetch {
            label: format!("HTTP {}", status.as_u16()),
            ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
            body: Vec::new(),
            received: 0,
        };
    }
    let mut response = response;
    let mut body: Vec<u8> = Vec::with_capacity(65_536);
    loop {
        let remaining = (max_ms as i64) - (started.elapsed().as_millis() as i64);
        if remaining <= 0 {
            let label = if body.len() >= 4_096 {
                "stalled_at_16kb"
            } else {
                "timeout"
            };
            return MirrorFetch {
                label: label.to_string(),
                ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
                received: body.len(),
                body,
            };
        }
        let slice = Duration::from_millis((remaining as u64).min(1_400));
        match tokio::time::timeout(slice, response.chunk()).await {
            Ok(Ok(Some(chunk))) => {
                body.extend_from_slice(&chunk);
                if body.len() > 4 * 1024 * 1024 {
                    break;
                }
            }
            Ok(Ok(None)) => break,
            Ok(Err(error)) => {
                let label = if body.len() >= 4_096 {
                    "stalled_at_16kb"
                } else {
                    classify_reqwest_label(&error)
                };
                return MirrorFetch {
                    label: label.to_string(),
                    ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
                    received: body.len(),
                    body,
                };
            }
            Err(_) => {
                let label = if body.len() >= 4_096 {
                    "stalled_at_16kb"
                } else {
                    "timeout"
                };
                return MirrorFetch {
                    label: label.to_string(),
                    ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
                    received: body.len(),
                    body,
                };
            }
        }
    }
    let ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
    MirrorFetch {
        label: "200 OK".to_string(),
        ms,
        received: body.len(),
        body,
    }
}

fn cell_display(label: &str, ms: u32) -> String {
    if label == "200 OK" {
        format!("200 OK · {ms} ms")
    } else if label.starts_with("HTTP ") {
        format!("{label} · {ms} ms")
    } else {
        label.to_string()
    }
}

async fn probe_one_mirror(client: reqwest::Client, host: &str, base: &str) -> MirrorRow {
    let manifest_url = format!("{base}/manifest.json");
    let version_url = format!("{base}/version.json");
    let sig_url = format!("{base}/manifest.sig");

    let m = fetch_mirror_body(&client, &manifest_url, 2_800).await;
    let mut sig_ok: Option<bool> = None;
    let manifest_cell;
    let manifest_detail;
    if m.label.starts_with("200 OK") {
        let sig_fetch = fetch_mirror_body(&client, &sig_url, 1_600).await;
        let mut detail = format!("manifest {} B", m.received);
        if sig_fetch.label.starts_with("200 OK") {
            if let Ok(sig_text) = std::str::from_utf8(&sig_fetch.body) {
                match manifest::verify_signed_manifest(&m.body, sig_text.trim()) {
                    Ok(_) => {
                        sig_ok = Some(true);
                        detail.push_str(" · .sig Ed25519 OK");
                    }
                    Err(_) => {
                        sig_ok = Some(false);
                        detail.push_str(" · .sig Ed25519 INVALID");
                    }
                }
            } else {
                detail.push_str(" · .sig not UTF-8");
            }
        } else {
            detail.push_str(&format!(" · .sig {}", sig_fetch.label));
        }
        manifest_cell = format!("{} · {} ms", m.label, m.ms);
        manifest_detail = detail;
    } else {
        manifest_cell = cell_display(&m.label, m.ms);
        manifest_detail = format!(
            "{} of manifest received before failure in {} ms",
            m.received, m.ms
        );
    }

    let v = fetch_mirror_body(&client, &version_url, 2_000).await;
    let version_cell = if v.label.starts_with("200 OK") {
        format!("200 OK · {} ms", v.ms)
    } else {
        cell_display(&v.label, v.ms)
    };

    MirrorRow {
        host: host.to_string(),
        manifest_cell,
        manifest_detail,
        version_cell,
        sig_ok,
    }
}

async fn probe_mirrors() -> Vec<MirrorRow> {
    let client = match version_feed::direct_client(Duration::from_millis(2_800)) {
        Ok(client) => client,
        Err(_) => {
            return MIRROR_BASES
                .iter()
                .map(|(host, _)| MirrorRow {
                    host: host.to_string(),
                    manifest_cell: "client init error".into(),
                    manifest_detail: String::new(),
                    version_cell: "client init error".into(),
                    sig_ok: None,
                })
                .collect();
        }
    };
    let mut set = tokio::task::JoinSet::new();
    for (idx, (host, base)) in MIRROR_BASES.iter().enumerate() {
        let client = client.clone();
        let host = host.to_string();
        let base = base.to_string();
        set.spawn(async move { (idx, probe_one_mirror(client, &host, &base).await) });
    }
    let mut indexed = Vec::new();
    while let Some(Ok(item)) = set.join_next().await {
        indexed.push(item);
    }
    indexed.sort_by_key(|(idx, _)| *idx);
    indexed.into_iter().map(|(_, row)| row).collect()
}

pub fn dns_a_query(name: &str, id: u16) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&0x0100u16.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    for label in name.trim_matches('.').split('.') {
        out.push(label.len() as u8);
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out
}

async fn udp_dns_check(server_ip: &str) -> String {
    let id = (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(7)) as u16;
    let query = dns_a_query("example.com", id);
    let socket = match tokio::net::UdpSocket::bind("0.0.0.0:0").await {
        Ok(sock) => sock,
        Err(error) => return format!("bind failed: {error}"),
    };
    let started = Instant::now();
    let run = async {
        socket.send_to(&query, (server_ip, 53)).await?;
        let mut buf = [0u8; 1024];
        let (n, _) = socket.recv_from(&mut buf).await?;
        Ok::<(usize, Vec<u8>), std::io::Error>((n, buf[..n].to_vec()))
    };
    match tokio::time::timeout(Duration::from_millis(1_600), run).await {
        Ok(Ok((n, data))) if n >= 12 => {
            let r_id = u16::from_be_bytes([data[0], data[1]]);
            let rcode = data[3] & 0x0f;
            let ancount = u16::from_be_bytes([data[6], data[7]]);
            let ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
            if r_id != id {
                format!("response ID mismatch ({ms} ms)")
            } else if rcode != 0 {
                format!("DNS rcode {rcode} ({ms} ms — resolver reachable but refused/failed)")
            } else {
                format!("OK · {ms} ms · {ancount} answers (UDP/53 reachable)")
            }
        }
        Ok(Ok(_)) => format!("short UDP response ({} ms)", started.elapsed().as_millis()),
        Ok(Err(error)) => format!("network error: {error}"),
        Err(_) => format!(
            "timeout ({} ms — ISP drops/hijacks external UDP/53)",
            started.elapsed().as_millis()
        ),
    }
}

async fn system_dns_one(domain: &str) -> String {
    let started = Instant::now();
    match tokio::time::timeout(
        Duration::from_millis(1_800),
        tokio::net::lookup_host((domain, 443)),
    )
    .await
    {
        Ok(Ok(iter)) => {
            let unique: HashSet<String> = iter.map(|addr| addr.ip().to_string()).collect();
            if unique.is_empty() {
                format!("{domain}: no addresses returned")
            } else {
                format!(
                    "{domain} OK ({} IP, {} ms)",
                    unique.len(),
                    started.elapsed().as_millis()
                )
            }
        }
        Ok(Err(error)) => format!("{domain} FAIL ({})", short_err(&error.to_string(), 50)),
        Err(_) => format!("{domain} timeout (>1800 ms)"),
    }
}

async fn probe_dns_all() -> (String, String, String) {
    let sys_a = system_dns_one("example.com");
    let sys_b = system_dns_one("www.google.com");
    let cf = udp_dns_check("1.1.1.1");
    let gg = udp_dns_check("8.8.8.8");
    let (a, b, c, g) = tokio::join!(sys_a, sys_b, cf, gg);
    (format!("{a}; {b}"), c, g)
}

async fn probe_direct_ip() -> String {
    let client = match version_feed::direct_client(Duration::from_millis(1_500)) {
        Ok(client) => client,
        Err(_) => return "unavailable".into(),
    };
    let fut = async {
        if let Ok(resp) = client.get("https://1.1.1.1/cdn-cgi/trace").send().await {
            if let Ok(text) = resp.text().await {
                for line in text.lines() {
                    if let Some(ip) = line.strip_prefix("ip=") {
                        if ip.trim().parse::<std::net::IpAddr>().is_ok() {
                            return format!(
                                "{} (masked to /24 or /48; full IP withheld)",
                                mask_ip(ip)
                            );
                        }
                    }
                }
            }
        }
        if let Ok(resp) = client.get("https://api.ipify.org").send().await {
            if let Ok(text) = resp.text().await {
                let candidate = text.trim();
                if candidate.parse::<std::net::IpAddr>().is_ok() {
                    return format!(
                        "{} (masked to /24 or /48; full IP withheld)",
                        mask_ip(candidate)
                    );
                }
            }
        }
        "unavailable (direct IP trace unreachable from this ISP)".to_string()
    };
    tokio::time::timeout(Duration::from_millis(2_800), fut)
        .await
        .unwrap_or_else(|_| "timeout (>2.8s — direct trace endpoints blocked)".into())
}

fn free_local_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .ok()
        .and_then(|l| l.local_addr().ok())
        .map(|addr| addr.port())
        .unwrap_or(0)
}

fn node_flow_or_network(node: &EndpointNode) -> String {
    let flow = node.config.flow.as_deref().unwrap_or("");
    if !flow.is_empty() {
        return flow.to_string();
    }
    match node.config.network.as_deref() {
        Some(net) => format!("net:{net}"),
        None if node.config.reality_public_key.is_some() => "reality-tcp".into(),
        None => "tls-tcp".into(),
    }
}

struct RowChoice {
    key: &'static str,
    label: &'static str,
    kind: &'static str,
    stealth: bool,
    node: Option<EndpointNode>,
    unavailable_reason: String,
}

fn pick_for_row(
    pool: &[EndpointNode],
    used_hosts: &mut HashSet<String>,
    used_ips: &mut HashSet<String>,
    pred: impl Fn(&EndpointNode) -> bool,
) -> Option<EndpointNode> {
    let mut candidates: Vec<EndpointNode> = pool
        .iter()
        .filter(|node| {
            node.config.insecure != Some(true)
                && pred(node)
                && !used_hosts.contains(&node.host)
                && (node.exit_ip.is_empty() || !used_ips.contains(&node.exit_ip))
        })
        .cloned()
        .collect();
    candidates.sort_by(|a, b| {
        diversity::node_is_throttled(a)
            .cmp(&diversity::node_is_throttled(b))
            .then_with(|| {
                b.quality_score
                    .partial_cmp(&a.quality_score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.latency_ms.cmp(&b.latency_ms))
            .then_with(|| a.id.cmp(&b.id))
    });
    let picked = candidates.into_iter().next()?;
    used_hosts.insert(picked.host.clone());
    if !picked.exit_ip.is_empty() {
        used_ips.insert(picked.exit_ip.clone());
    }
    Some(picked)
}

fn build_plan(
    nodes: &[EndpointNode],
    warp_device: Option<&crate::warp::WarpDevice>,
    clash_secret: &str,
) -> BuiltPlan {
    let mut used_hosts: HashSet<String> = HashSet::new();
    let mut used_ips: HashSet<String> = HashSet::new();
    let mut sensitive: Vec<String> = Vec::new();

    let nonraw = |n: &EndpointNode| diversity::has_non_raw_transport(&n.config);
    let vision_flow = |n: &EndpointNode| {
        n.config
            .flow
            .as_deref()
            .is_some_and(|f| f.contains("vision"))
    };

    let mut choices: Vec<RowChoice> = Vec::new();

    let r1 = pick_for_row(nodes, &mut used_hosts, &mut used_ips, |n| {
        n.protocol == ProtocolKind::VlessReality
            && n.config
                .reality_public_key
                .as_deref()
                .is_some_and(|k| !k.is_empty())
            && nonraw(n)
    })
    .or_else(|| {
        pick_for_row(nodes, &mut used_hosts, &mut used_ips, |n| {
            n.protocol == ProtocolKind::VlessReality && nonraw(n) && n.config.tls == Some(true)
        })
    });
    choices.push(RowChoice {
        key: "reality_nonraw",
        label: LABEL_REALITY_NONRAW,
        kind: "tcp_tls",
        stealth: false,
        unavailable_reason: if r1.is_some() {
            String::new()
        } else {
            "no non-raw VLESS Reality/TLS candidate in loaded directory".into()
        },
        node: r1,
    });

    let r2 = pick_for_row(nodes, &mut used_hosts, &mut used_ips, |n| {
        n.protocol == ProtocolKind::VlessReality
            && n.config
                .reality_public_key
                .as_deref()
                .is_some_and(|k| !k.is_empty())
            && vision_flow(n)
    })
    .or_else(|| {
        pick_for_row(nodes, &mut used_hosts, &mut used_ips, |n| {
            n.protocol == ProtocolKind::VlessReality
                && n.config
                    .reality_public_key
                    .as_deref()
                    .is_some_and(|k| !k.is_empty())
                && !nonraw(n)
        })
    });
    choices.push(RowChoice {
        key: "reality_vision",
        label: LABEL_REALITY_VISION,
        kind: "tcp_tls",
        stealth: true,
        unavailable_reason: if r2.is_some() {
            String::new()
        } else {
            "no VLESS Reality TCP candidate in loaded directory".into()
        },
        node: r2,
    });

    let r3 = pick_for_row(nodes, &mut used_hosts, &mut used_ips, |n| {
        n.protocol == ProtocolKind::Hysteria2
    });
    choices.push(RowChoice {
        key: "hysteria2",
        label: LABEL_HYSTERIA2,
        kind: "udp_hy2",
        stealth: false,
        unavailable_reason: if r3.is_some() {
            String::new()
        } else {
            "no Hysteria2 node in loaded directory".into()
        },
        node: r3,
    });

    let r4 = pick_for_row(nodes, &mut used_hosts, &mut used_ips, |n| {
        n.protocol == ProtocolKind::Trojan && nonraw(n) && n.config.tls != Some(false)
    })
    .or_else(|| {
        pick_for_row(nodes, &mut used_hosts, &mut used_ips, |n| {
            n.protocol == ProtocolKind::VlessReality
                && nonraw(n)
                && (n.config.tls == Some(true) || n.config.sni.is_some())
        })
    })
    .or_else(|| {
        pick_for_row(nodes, &mut used_hosts, &mut used_ips, |n| {
            n.protocol == ProtocolKind::Trojan && n.config.tls != Some(false)
        })
    });
    choices.push(RowChoice {
        key: "tls_fragment_ws",
        label: LABEL_TLS_WS_FRAGMENT,
        kind: "tcp_tls",
        stealth: true,
        unavailable_reason: if r4.is_some() {
            String::new()
        } else {
            "no Trojan/VLESS TLS+WS candidate in loaded directory".into()
        },
        node: r4,
    });

    let mut outbounds: Vec<Value> = Vec::new();
    let mut endpoints: Vec<Value> = Vec::new();
    let mut inbounds: Vec<Value> = Vec::new();
    let mut route_rules: Vec<Value> = Vec::new();
    let mut targets: Vec<DiagnosticTargetSpec> = Vec::new();

    for (index, choice) in choices.into_iter().enumerate() {
        let local_port = free_local_port();
        match &choice.node {
            Some(node) => {
                let tag = format!("node-{index}");
                if let Ok(outbound) =
                    config_builder::compile_diag_outbound(node, &tag, choice.stealth)
                {
                    outbounds.push(outbound);
                    if let Some(u) = node.config.uuid.as_deref().filter(|s| s.len() >= 6) {
                        sensitive.push(u.to_string());
                    }
                    if let Some(p) = node.config.password.as_deref().filter(|s| s.len() >= 6) {
                        sensitive.push(p.to_string());
                    }
                    if let Some(sid) = node
                        .config
                        .reality_short_id
                        .as_deref()
                        .filter(|s| s.len() >= 6)
                    {
                        sensitive.push(sid.to_string());
                    }
                    inbounds.push(json!({
                        "type": "mixed",
                        "tag": format!("diag-in-{index}"),
                        "listen": "127.0.0.1",
                        "listen_port": local_port
                    }));
                    route_rules.push(json!({
                        "inbound": [format!("diag-in-{index}")],
                        "action": "route",
                        "outbound": tag
                    }));
                    targets.push(DiagnosticTargetSpec {
                        key: choice.key.into(),
                        label: choice.label.into(),
                        kind: choice.kind.into(),
                        host: node.host.clone(),
                        port: node.port,
                        local_port,
                        outbound_tag: tag,
                        transport: diversity::node_transport_key(node),
                        asn_group: diversity::node_asn_key(node),
                        tspu_throttled_asn: diversity::node_is_throttled(node),
                        flow: node_flow_or_network(node),
                        available: true,
                        unavailable_reason: String::new(),
                    });
                    continue;
                } else {
                    targets.push(unavailable_spec(
                        choice.key,
                        choice.label,
                        choice.kind,
                        choice.unavailable_reason,
                        local_port,
                        format!("{index}"),
                    ));
                }
            }
            None => {
                targets.push(DiagnosticTargetSpec {
                    key: choice.key.into(),
                    label: choice.label.into(),
                    kind: choice.kind.into(),
                    host: String::new(),
                    port: 0,
                    local_port,
                    outbound_tag: String::new(),
                    transport: "unavailable".into(),
                    asn_group: "-".into(),
                    tspu_throttled_asn: false,
                    flow: "-".into(),
                    available: false,
                    unavailable_reason: choice.unavailable_reason,
                });
            }
        }
    }

    let warp_spec_idx = targets.len();
    let warp_local_port = free_local_port();
    let mut warp_ok = false;
    if let Some(device) = warp_device {
        if let Some(endpoint) = device.endpoint_candidates().into_iter().next() {
            if let Ok(ep_json) = config_builder::compile_diag_warp_endpoint(device, &endpoint) {
                endpoints.push(ep_json);
                inbounds.push(json!({
                    "type": "mixed",
                    "tag": format!("diag-in-{warp_spec_idx}"),
                    "listen": "127.0.0.1",
                    "listen_port": warp_local_port
                }));
                route_rules.push(json!({
                    "inbound": [format!("diag-in-{warp_spec_idx}")],
                    "action": "route",
                    "outbound": "warp"
                }));
                for secret in [
                    &device.private_key,
                    &device.access_token,
                    &device.ecdsa_private_pkcs8_b64,
                    &device.client_id,
                    &device.device_id,
                ] {
                    if secret.len() >= 6 {
                        sensitive.push(secret.clone());
                    }
                }
                targets.push(DiagnosticTargetSpec {
                    key: "warp".into(),
                    label: LABEL_WARP.into(),
                    kind: "warp".into(),
                    host: endpoint.host.clone(),
                    port: endpoint.port,
                    local_port: warp_local_port,
                    outbound_tag: "warp".into(),
                    transport: "wireguard_udp".into(),
                    asn_group: "cloudflare_warp".into(),
                    tspu_throttled_asn: true,
                    flow: format!("udp/{}", endpoint.port),
                    available: true,
                    unavailable_reason: String::new(),
                });
                warp_ok = true;
            }
        }
    }
    if !warp_ok {
        targets.push(DiagnosticTargetSpec {
            key: "warp".into(),
            label: LABEL_WARP.into(),
            kind: "warp".into(),
            host: "engage.cloudflareclient.com".into(),
            port: 2408,
            local_port: warp_local_port,
            outbound_tag: "warp".into(),
            transport: "wireguard_udp".into(),
            asn_group: "cloudflare_warp".into(),
            tspu_throttled_asn: true,
            flow: "udp/2408".into(),
            available: false,
            unavailable_reason:
                "WARP device not enrolled or enrollment failed on direct ISP path within 2.5s"
                    .into(),
        });
    }

    if sensitive.is_empty() {
        sensitive.push(clash_secret.to_string());
    }

    outbounds.push(json!({
        "type": "direct",
        "tag": "direct",
        "domain_resolver": "bootstrap",
        "connect_timeout": "2s",
        "tcp_fast_open": false
    }));

    let config = json!({
        "log": { "level": "warn", "timestamp": true },
        "dns": {
            "servers": [
                { "type": "local", "tag": "bootstrap" }
            ],
            "final": "bootstrap",
            "strategy": "ipv4_only",
            "timeout": "4s"
        },
        "inbounds": inbounds,
        "outbounds": outbounds,
        "endpoints": endpoints,
        "route": {
            "rules": route_rules,
            "final": "direct",
            "auto_detect_interface": true
        }
    });

    BuiltPlan {
        config,
        targets,
        sensitive,
    }
}

fn unavailable_spec(
    key: &str,
    label: &str,
    kind: &str,
    reason: String,
    local_port: u16,
    slot: String,
) -> DiagnosticTargetSpec {
    DiagnosticTargetSpec {
        key: key.into(),
        label: label.into(),
        kind: kind.into(),
        host: String::new(),
        port: 0,
        local_port,
        outbound_tag: format!("unavailable-{slot}"),
        transport: "unavailable".into(),
        asn_group: "-".into(),
        tspu_throttled_asn: false,
        flow: "-".into(),
        available: false,
        unavailable_reason: reason,
    }
}

async fn warp_device_for_diag() -> Option<crate::warp::WarpDevice> {
    if let Ok(device) = crate::supervisor::android_warp_device() {
        return Some(device);
    }
    let enrolled = tokio::time::timeout(
        Duration::from_millis(2_500),
        crate::supervisor::ensure_warp_device(),
    )
    .await;
    match enrolled {
        Ok(Ok(_)) => crate::supervisor::android_warp_device().ok(),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn diagnostic_prepare_json(
    nodes: Vec<EndpointNode>,
    app_version: String,
    os_label: String,
    transport_label: String,
    loaded_nodes: u32,
    loaded_stealth: u32,
    loaded_source: String,
    stealth_mode: String,
    regional_bypass: String,
) -> String {
    crypto::ensure_provider();

    let seed_info = manifest::verify_signed_manifest(
        SEED_MANIFEST_BYTES,
        String::from_utf8_lossy(SEED_SIG_BYTES).trim(),
    )
    .ok();
    let (
        bundled_nodes,
        bundled_stealth,
        bundled_non_throttled,
        bundled_throttled,
        transport_summary,
        ladder_count,
    ) = if let Some(seed) = &seed_info {
        let seed_nodes: Vec<EndpointNode> = seed
            .locations
            .iter()
            .flat_map(|loc| loc.nodes.iter().cloned())
            .collect();
        let stealth = seed_nodes.iter().filter(|n| n.stealth_capable).count() as u32;
        let throttled = seed_nodes
            .iter()
            .filter(|n| diversity::node_is_throttled(n))
            .count() as u32;
        let mut tc: BTreeMap<String, u32> = BTreeMap::new();
        for n in &seed_nodes {
            *tc.entry(diversity::node_transport_key(n)).or_insert(0) += 1;
        }
        let summary = tc
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(", ");
        let ladder = diversity::build_stealth_ladder(&seed_nodes).len() as u32;
        (
            seed_nodes.len() as u32,
            stealth,
            seed_nodes.len() as u32 - throttled,
            throttled,
            summary,
            ladder,
        )
    } else {
        (0, 0, 0, 0, "seed signature invalid".into(), 0)
    };

    let (mirrors, version_outcome, dns, direct_ip, warp_device) = tokio::join!(
        probe_mirrors(),
        version_feed::fetch_version_multi_mirror_budgeted(
            Duration::from_millis(1_800),
            Duration::from_millis(3_500),
        ),
        probe_dns_all(),
        probe_direct_ip(),
        warp_device_for_diag(),
    );

    let version_summary = if version_outcome.verified {
        format!(
            "v{} build {} · deadline {} · HTTP Date {}",
            version_outcome
                .latest_version
                .clone()
                .unwrap_or_else(|| "?".into()),
            version_outcome
                .latest_build
                .map(|b| b.to_string())
                .unwrap_or_else(|| "?".into()),
            version_outcome
                .deadline_utc
                .clone()
                .unwrap_or_else(|| "none".into()),
            version_outcome
                .date_header
                .clone()
                .unwrap_or_else(|| "?".into()),
        )
    } else {
        "version.json signature could not be verified on any mirror".into()
    };

    let cached_counts = crate::loader::load_cached().ok().flatten().map(|load| {
        let all: Vec<&EndpointNode> = load
            .manifest
            .locations
            .iter()
            .flat_map(|l| l.nodes.iter())
            .collect();
        (
            all.len() as u32,
            all.iter().filter(|n| n.stealth_capable).count() as u32,
        )
    });
    let effective_loaded = if loaded_nodes > 0 {
        loaded_nodes
    } else {
        cached_counts.map(|c| c.0).unwrap_or(nodes.len() as u32)
    };
    let effective_loaded_stealth = if loaded_stealth > 0 {
        loaded_stealth
    } else {
        cached_counts
            .map(|c| c.1)
            .unwrap_or_else(|| nodes.iter().filter(|n| n.stealth_capable).count() as u32)
    };

    let plan = build_plan(&nodes, warp_device.as_ref(), "diagnostic-no-clash");
    let plan_config_json = serde_json::to_string(&plan.config).unwrap_or_else(|_| "{}".into());

    let prep = DiagnosticPrep {
        app_version,
        os_label,
        transport_label,
        tls_backend: format!(
            "aws-lc-rs ({}) · non-ring JA3 (X25519MLKEM768 + AES-256 first)",
            crypto::provider_name()
        ),
        engine_label: format!("sing-box {} (pinned)", crate::engine::PINNED_ENGINE_VERSION),
        direct_ip_masked: direct_ip,
        mirrors,
        version_verified: version_outcome.verified,
        version_source: version_outcome
            .source_url
            .unwrap_or_else(|| "none (all mirrors failed)".into()),
        version_summary,
        version_mirror_errors: version_outcome.mirror_errors,
        directory_source: loaded_source,
        loaded_nodes: effective_loaded,
        loaded_stealth: effective_loaded_stealth,
        bundled_nodes,
        bundled_stealth,
        bundled_non_throttled,
        bundled_throttled,
        bundled_transport_summary: transport_summary,
        seed_ladder_nodes: ladder_count,
        stealth_mode,
        regional_bypass,
        dns_system: dns.0,
        dns_cf: dns.1,
        dns_google: dns.2,
        plan_config_json,
        targets: plan.targets,
        sensitive: plan.sensitive,
    };

    serde_json::to_string(&prep).unwrap_or_else(|_| "{}".into())
}

fn socks_probe_client(local_port: u16) -> reqwest::Result<reqwest::Client> {
    crypto::ensure_provider();
    reqwest::Client::builder()
        .proxy(reqwest::Proxy::all(format!(
            "socks5h://127.0.0.1:{local_port}"
        ))?)
        .timeout(Duration::from_millis(3_500))
        .connect_timeout(Duration::from_millis(1_500))
        .pool_max_idle_per_host(0)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("VesperDiag/1.1")
        .build()
}

pub async fn probe_one_target(target: &DiagnosticTargetSpec) -> ProtocolProbeRaw {
    let mut raw = ProtocolProbeRaw {
        key: target.key.clone(),
        ..ProtocolProbeRaw::default()
    };
    if !target.available {
        raw.detail = Some(target.unavailable_reason.clone());
        return raw;
    }
    let client = match socks_probe_client(target.local_port) {
        Ok(client) => client,
        Err(error) => {
            raw.detail = Some(format!("SOCKS client init failed: {error}"));
            return raw;
        }
    };

    if target.kind == "warp" {
        let started = Instant::now();
        let run = async {
            let resp = client
                .get("https://www.cloudflare.com/cdn-cgi/trace")
                .send()
                .await
                .map_err(|error| short_err(&error.to_string(), 120))?;
            let text = resp
                .text()
                .await
                .map_err(|error| short_err(&error.to_string(), 120))?;
            Ok::<String, String>(text)
        };
        match tokio::time::timeout(Duration::from_millis(4_000), run).await {
            Ok(Ok(text)) => {
                let ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
                let warp_on = text.lines().any(|line| line.trim() == "warp=on");
                let ip = text
                    .lines()
                    .find_map(|line| line.strip_prefix("ip="))
                    .unwrap_or("")
                    .trim()
                    .to_string();
                raw.warp_on = Some(warp_on);
                raw.handshake_ms = Some(ms);
                raw.handshake_ok = warp_on;
                if !ip.is_empty() {
                    raw.exit_ip_masked = Some(mask_ip(&ip));
                }
                if !warp_on {
                    raw.detail = Some(format!("WARP trace returned warp=off after {ms} ms"));
                }
            }
            Ok(Err(error)) => {
                raw.handshake_ok = false;
                raw.detail = Some(format!("WARP handshake/UDP failed: {error}"));
            }
            Err(_) => {
                raw.handshake_ok = false;
                raw.detail = Some("WARP handshake timed out within 4000 ms".into());
            }
        }
        return raw;
    }

    if target.kind == "udp_hy2" {
        let started = Instant::now();
        let probe = timeout_ms(Duration::from_millis(2_000), watchdog::probe_204(&client)).await;
        match probe {
            Ok(Ok(())) => {
                let ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
                raw.handshake_ok = true;
                raw.handshake_ms = Some(ms);
                raw.tls204_ok = true;
                raw.tls204_ms = Some(ms);
                let s_start = Instant::now();
                match watchdog::fetch_64kib_stream(&client).await {
                    Ok(bytes) => {
                        raw.stream_ok = true;
                        raw.stream_bytes = u32::try_from(bytes).unwrap_or(u32::MAX);
                        raw.stream_ms =
                            Some(u32::try_from(s_start.elapsed().as_millis()).unwrap_or(u32::MAX));
                    }
                    Err(error) => {
                        raw.stream_error = Some(error.label());
                    }
                }
            }
            Ok(Err(error)) => {
                raw.handshake_ok = false;
                raw.http204_error = Some(short_err(&error, 140));
                raw.detail = Some(format!(
                    "Hysteria2 QUIC handshake/204 failed: {}",
                    short_err(&error, 140)
                ));
            }
            Err(_) => {
                raw.handshake_ok = false;
                raw.http204_error = Some("timeout after 2000 ms".into());
                raw.detail = Some("Hysteria2 handshake/204 timed out after 2000 ms".into());
            }
        }
        return raw;
    }

    let tcp_started = Instant::now();
    let tcp_result = tokio::time::timeout(
        Duration::from_millis(1_200),
        tokio::net::TcpStream::connect((target.host.as_str(), target.port)),
    )
    .await;
    match tcp_result {
        Ok(Ok(stream)) => {
            drop(stream);
            raw.tcp_ms = Some(u32::try_from(tcp_started.elapsed().as_millis()).unwrap_or(u32::MAX));
        }
        Ok(Err(error)) => {
            raw.tcp_error = Some(short_err(&error.to_string(), 100));
            raw.detail = Some(format!(
                "TCP connect failed: {}",
                short_err(&error.to_string(), 100)
            ));
            return raw;
        }
        Err(_) => {
            raw.tcp_error = Some("timeout after 1200 ms".into());
            raw.detail = Some("TCP connect timeout after 1200 ms".into());
            return raw;
        }
    }

    let http_started = Instant::now();
    match tokio::time::timeout(Duration::from_millis(1_000), watchdog::probe_204(&client)).await {
        Ok(Ok(())) => {
            raw.tls204_ok = true;
            raw.tls204_ms =
                Some(u32::try_from(http_started.elapsed().as_millis()).unwrap_or(u32::MAX));
        }
        Ok(Err(error)) => {
            let tls_note = if is_tls_like(&error) {
                "TLS fail"
            } else {
                "204 fail"
            };
            raw.http204_error = Some(format!("{tls_note}: {}", short_err(&error, 120)));
            raw.detail = raw.http204_error.clone();
            return raw;
        }
        Err(_) => {
            raw.http204_error = Some("TLS/204 timeout after 1000 ms".into());
            raw.detail = raw.http204_error.clone();
            return raw;
        }
    }

    let s_start = Instant::now();
    match watchdog::fetch_64kib_stream(&client).await {
        Ok(bytes) => {
            raw.stream_ok = true;
            raw.stream_bytes = u32::try_from(bytes).unwrap_or(u32::MAX);
            raw.stream_ms = Some(u32::try_from(s_start.elapsed().as_millis()).unwrap_or(u32::MAX));
        }
        Err(error) => {
            raw.stream_bytes = u32::try_from(error.received).unwrap_or(u32::MAX);
            raw.stream_error = Some(error.label());
        }
    }
    raw
}

async fn timeout_ms<F: std::future::Future>(
    duration: Duration,
    fut: F,
) -> std::result::Result<F::Output, ()> {
    match tokio::time::timeout(duration, fut).await {
        Ok(value) => Ok(value),
        Err(_) => Err(()),
    }
}

pub async fn run_available_targets(targets: &[DiagnosticTargetSpec]) -> Vec<ProtocolProbeRaw> {
    let mut set = tokio::task::JoinSet::new();
    for (idx, target) in targets.iter().cloned().enumerate() {
        set.spawn(async move {
            let res =
                tokio::time::timeout(Duration::from_millis(4_500), probe_one_target(&target)).await;
            let raw = match res {
                Ok(raw) => raw,
                Err(_) => ProtocolProbeRaw {
                    key: target.key.clone(),
                    detail: Some("protocol probe exceeded 4.5s safety budget".into()),
                    ..ProtocolProbeRaw::default()
                },
            };
            (idx, raw)
        });
    }
    let mut out: Vec<(usize, ProtocolProbeRaw)> = Vec::new();
    while let Some(Ok(item)) = set.join_next().await {
        out.push(item);
    }
    out.sort_by_key(|(idx, _)| *idx);
    out.into_iter().map(|(_, raw)| raw).collect()
}

#[cfg(windows)]
pub async fn desktop_protocols_json(config_json: String, targets_json: String) -> String {
    let targets: Vec<DiagnosticTargetSpec> =
        serde_json::from_str(&targets_json).unwrap_or_default();
    let Some(results) = desktop_run_inner(&config_json, &targets).await else {
        return "[]".into();
    };
    serde_json::to_string(&results).unwrap_or_else(|_| "[]".into())
}

#[cfg(not(windows))]
pub async fn desktop_protocols_json(_config_json: String, _targets_json: String) -> String {
    "[]".into()
}

#[cfg(windows)]
async fn desktop_run_inner(
    config_json: &str,
    targets: &[DiagnosticTargetSpec],
) -> Option<Vec<ProtocolProbeRaw>> {
    use tokio::process::Command;

    crypto::ensure_provider();
    let engine = match crate::engine::engine_binary_path() {
        Ok(path) => path,
        Err(_) => return None,
    };
    let dir = std::env::temp_dir().join(format!(
        "vesper-diag-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    if std::fs::create_dir_all(&dir).is_err() {
        return None;
    }
    let config_path = dir.join("diag.json");
    let log_path = dir.join("engine.log");
    if std::fs::write(&config_path, config_json.as_bytes()).is_err() {
        return None;
    }

    let mut check_cmd = Command::new(&engine);
    check_cmd.arg("check").arg("-c").arg(&config_path);
    check_cmd.creation_flags(0x0800_0000);
    let check_out = tokio::time::timeout(Duration::from_secs(12), check_cmd.output()).await;
    let check_ok = matches!(&check_out, Ok(Ok(out)) if out.status.success());
    if !check_ok {
        let msg = match check_out {
            Ok(Ok(out)) => short_err(&String::from_utf8_lossy(&out.stderr), 180),
            Ok(Err(e)) => format!("spawn failed: {e}"),
            Err(_) => "sing-box check timed out".into(),
        };
        let results: Vec<ProtocolProbeRaw> = targets
            .iter()
            .map(|t| {
                if t.available {
                    ProtocolProbeRaw {
                        key: t.key.clone(),
                        detail: Some(format!("sing-box 1.14.11 check failed: {msg}")),
                        ..ProtocolProbeRaw::default()
                    }
                } else {
                    ProtocolProbeRaw {
                        key: t.key.clone(),
                        detail: Some(t.unavailable_reason.clone()),
                        ..ProtocolProbeRaw::default()
                    }
                }
            })
            .collect();
        let _ = std::fs::remove_dir_all(&dir);
        return Some(results);
    }

    let log_file = match std::fs::File::create(&log_path) {
        Ok(file) => file,
        Err(_) => {
            let _ = std::fs::remove_dir_all(&dir);
            return None;
        }
    };
    let mut command = Command::new(&engine);
    command
        .arg("run")
        .arg("-c")
        .arg(&config_path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::from(log_file))
        .kill_on_drop(true);
    command.creation_flags(0x0800_0000);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(_) => {
            let _ = std::fs::remove_dir_all(&dir);
            return None;
        }
    };

    let available: Vec<&DiagnosticTargetSpec> = targets.iter().filter(|t| t.available).collect();
    let mut listening: HashSet<u16> = HashSet::new();
    let wait_deadline = Instant::now() + Duration::from_millis(3_000);
    while Instant::now() < wait_deadline {
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        for t in &available {
            if listening.contains(&t.local_port) {
                continue;
            }
            let connect = tokio::time::timeout(
                Duration::from_millis(150),
                tokio::net::TcpStream::connect(("127.0.0.1", t.local_port)),
            )
            .await;
            if matches!(connect, Ok(Ok(_))) {
                listening.insert(t.local_port);
            }
        }
        if available.iter().all(|t| listening.contains(&t.local_port)) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
    }

    let results = run_available_targets(targets).await;
    let _ = child.start_kill();
    let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
    let _ = std::fs::remove_dir_all(&dir);
    Some(results)
}

pub async fn run_full_host_diagnostic(
    nodes: Vec<EndpointNode>,
    app_version: &str,
    os_label: &str,
    transport_label: &str,
) -> String {
    let app_version = app_version.to_string();
    let os_label = os_label.to_string();
    let transport_label = transport_label.to_string();
    {
        let started = Instant::now();
        let prefs = crate::runtime::store()
            .and_then(|store| store.preferences())
            .ok();
        let stealth_mode = prefs
            .as_ref()
            .map(|p| p.stealth_mode.clone())
            .unwrap_or_else(|| "auto".into());
        let regional = prefs
            .as_ref()
            .map(|p| p.regional_bypass.clone())
            .unwrap_or_else(|| "off".into());
        let loaded_source = crate::loader::load_cached()
            .ok()
            .flatten()
            .map(|load| load.url)
            .unwrap_or_else(|| "bundled signed seed".into());
        let prep_json = diagnostic_prepare_json(
            nodes,
            app_version,
            os_label,
            transport_label,
            0,
            0,
            loaded_source,
            stealth_mode,
            regional,
        )
        .await;
        let prep_val: Value = serde_json::from_str(&prep_json).unwrap_or(Value::Null);
        let targets: Vec<DiagnosticTargetSpec> = serde_json::from_value(
            prep_val
                .get("targets")
                .cloned()
                .unwrap_or(Value::Array(Vec::new())),
        )
        .unwrap_or_default();
        let config_json = prep_val
            .get("planConfigJson")
            .and_then(Value::as_str)
            .unwrap_or("{}")
            .to_string();
        let results_json = desktop_protocols_json(
            config_json,
            serde_json::to_string(&targets).unwrap_or_else(|_| "[]".into()),
        )
        .await;
        let results: Vec<ProtocolProbeRaw> =
            serde_json::from_str(&results_json).unwrap_or_default();
        let elapsed_ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
        let envelope = serde_json::json!({
            "elapsedMs": elapsed_ms,
            "results": results
        })
        .to_string();
        format_report_json(&prep_json, &envelope)
    }
}

fn clean_for_report(text: &str, sensitive: &[String]) -> String {
    let mut out = short_err(text, 240);
    for secret in sensitive {
        if secret.chars().count() >= 6 {
            out = out.replace(secret, "[redacted]");
        }
    }
    out
}

fn format_protocol_row(
    target: &DiagnosticTargetSpec,
    raw: Option<&ProtocolProbeRaw>,
    sensitive: &[String],
) -> String {
    let clean = |s: &str| clean_for_report(s, sensitive);
    let host_label = if target.host.is_empty() {
        "-".to_string()
    } else {
        format!("{}:{}", target.host, target.port)
    };
    let meta = format!(
        "relay {} · transport={} · flow={} · asn={} · throttledASN={}",
        host_label,
        target.transport,
        target.flow,
        target.asn_group,
        if target.tspu_throttled_asn {
            "yes"
        } else {
            "no"
        }
    );
    if !target.available {
        return format!(
            "- {}\n    {} -> NOT TESTED: {}\n",
            target.label,
            meta,
            clean(&target.unavailable_reason)
        );
    }
    let Some(raw) = raw else {
        return format!(
            "- {}\n    {} -> NO RESULT returned by probe runner\n",
            target.label, meta
        );
    };
    let line = if target.kind == "warp" {
        if raw.handshake_ok {
            format!(
                "handshake OK (warp=on, {} ms{})",
                raw.handshake_ms
                    .map(|m| m.to_string())
                    .unwrap_or_else(|| "?".into()),
                raw.exit_ip_masked
                    .as_deref()
                    .map(|ip| format!(", exit {ip} (masked)"))
                    .unwrap_or_default()
            )
        } else {
            format!(
                "handshake FAIL: {}",
                clean(
                    raw.detail
                        .as_deref()
                        .unwrap_or("WARP handshake failed without detail")
                )
            )
        }
    } else if target.kind == "udp_hy2" {
        if !raw.handshake_ok {
            format!(
                "handshake FAIL: {}",
                clean(
                    raw.http204_error
                        .as_deref()
                        .or(raw.detail.as_deref())
                        .unwrap_or("Hysteria2 handshake failed")
                )
            )
        } else if raw.stream_ok {
            format!(
                "handshake OK ({} ms) · 204 OK · 64 KiB OK ({} B in {} ms)",
                raw.handshake_ms.map(|m| m.to_string()).unwrap_or_default(),
                raw.stream_bytes,
                raw.stream_ms.map(|m| m.to_string()).unwrap_or_default()
            )
        } else {
            format!(
                "handshake OK ({} ms) · 204 OK · 64 KiB FAIL: {}",
                raw.handshake_ms.map(|m| m.to_string()).unwrap_or_default(),
                clean(raw.stream_error.as_deref().unwrap_or("transfer failed"))
            )
        }
    } else {
        let tcp_part = if let Some(ms) = raw.tcp_ms {
            format!("TCP {ms} ms")
        } else {
            format!(
                "TCP FAIL ({})",
                clean(raw.tcp_error.as_deref().unwrap_or("unreachable"))
            )
        };
        if raw.tcp_ms.is_none() {
            format!("{tcp_part} · TLS/204 not attempted · 64 KiB not attempted")
        } else if !raw.tls204_ok {
            format!(
                "{tcp_part} · TLS/204 FAIL ({}) · 64 KiB not attempted",
                clean(raw.http204_error.as_deref().unwrap_or("204 failed"))
            )
        } else if raw.stream_ok {
            format!(
                "{tcp_part} · TLS OK (204 in {} ms) · 64 KiB OK ({} B in {} ms)",
                raw.tls204_ms.map(|m| m.to_string()).unwrap_or_default(),
                raw.stream_bytes,
                raw.stream_ms.map(|m| m.to_string()).unwrap_or_default()
            )
        } else {
            format!(
                "{tcp_part} · TLS OK (204 in {} ms) · 64 KiB FAIL: {}",
                raw.tls204_ms.map(|m| m.to_string()).unwrap_or_default(),
                clean(raw.stream_error.as_deref().unwrap_or("stream failed"))
            )
        }
    };
    format!("- {}\n    {}\n    -> {}\n", target.label, meta, line)
}

pub fn format_report_json(prep_json: &str, results_envelope_json: &str) -> String {
    let prep: DiagnosticPrep = match serde_json::from_str(prep_json) {
        Ok(prep) => prep,
        Err(error) => {
            return format!("Diagnostic report formatting error (prep parse failed: {error})")
        }
    };
    let envelope: ResultsEnvelope = serde_json::from_str(results_envelope_json).unwrap_or_default();
    let by_key: HashMap<&str, &ProtocolProbeRaw> = envelope
        .results
        .iter()
        .map(|r| (r.key.as_str(), r))
        .collect();
    let clean = |s: &str| clean_for_report(s, &prep.sensitive);

    let mut report = String::new();
    report.push_str("=== VESPER RUSSIA CONNECTION DIAGNOSTICS (privacy-safe) ===\n");
    report.push_str(&format!(
        "Elapsed: {:.2} s (10 s live test budget) · Client IP masked to /24 · No keys/credentials\n\n",
        f64::from(envelope.elapsed_ms) / 1000.0
    ));

    report.push_str("[1] APP / OS / ACTIVE TRANSPORT\n");
    report.push_str(&format!(
        "App: {} · OS: {} · Engine: {}\n",
        clean(&prep.app_version),
        clean(&prep.os_label),
        clean(&prep.engine_label)
    ));
    report.push_str(&format!(
        "Direct TLS backend: {}\n",
        clean(&prep.tls_backend)
    ));
    report.push_str(&format!(
        "Active transport: {}\n",
        clean(&prep.transport_label)
    ));
    if prep.transport_label.to_ascii_lowercase().contains("mobile") {
        report.push_str(
            "WARNING: Mobile Data active — carrier whitelist-only rules or Russian mobile TSPU mobile profiles may block non-whitelisted IPs/ports even when Wi-Fi works!\n",
        );
    }
    report.push_str(&format!(
        "Direct client IP: {}\n\n",
        clean(&prep.direct_ip_masked)
    ));

    report.push_str("[2] MIRROR REACHABILITY TABLE (direct ISP, aws-lc-rs TLS)\n");
    let mut emitted_mirror_hosts: HashSet<&str> = HashSet::new();
    for (host, _) in &MIRROR_BASES {
        if let Some(m) = prep.mirrors.iter().find(|row| row.host == *host) {
            emitted_mirror_hosts.insert(m.host.as_str());
            report.push_str(&format!(
                "- {}: manifest={} | version.json={} | {} {}\n",
                clean(&m.host),
                clean(&m.manifest_cell),
                clean(&m.version_cell),
                clean(&m.manifest_detail),
                m.sig_ok
                    .map(|ok| if ok { "(sig verified)" } else { "(sig BAD)" })
                    .unwrap_or(""),
            ));
        } else {
            report.push_str(&format!(
                "- {host}: manifest=not probed | version.json=not probed | missing mirror row\n"
            ));
        }
    }
    for m in &prep.mirrors {
        if !emitted_mirror_hosts.contains(m.host.as_str()) {
            report.push_str(&format!(
                "- {}: manifest={} | version.json={}\n",
                clean(&m.host),
                clean(&m.manifest_cell),
                clean(&m.version_cell),
            ));
        }
    }
    report.push('\n');

    report.push_str("[3] UPDATE GATE & DIRECTORY STATUS\n");
    if prep.version_verified {
        report.push_str(&format!(
            "Update Gate: ANCHORED/VERIFIED (Ed25519 OK + HTTP Date) · mirror={} · {}\n",
            clean(&prep.version_source),
            clean(&prep.version_summary)
        ));
    } else {
        report.push_str(&format!(
            "Update Gate: UNVERIFIED on mirrors in this test — graceful offline startup allowed. Status: {}\n",
            clean(&prep.version_summary)
        ));
    }
    if prep.version_mirror_errors.is_empty() {
        report.push_str(
            "version.json mirror fallback log: primary mirror succeeded (0 fallback errors)\n",
        );
    } else {
        report.push_str(&format!(
            "version.json per-mirror errors ({}):\n",
            prep.version_mirror_errors.len()
        ));
        for err in prep.version_mirror_errors.iter().take(8) {
            report.push_str(&format!("  * {}\n", clean(err)));
        }
    }
    report.push_str(&format!(
        "Directory: source={} · loaded nodes={} (stealth-capable {}) · bundled signed seed={} nodes (stealth-capable {}) · bundled non-throttled ASN nodes={} / throttled ASN nodes={} · seed ladder candidates={}\n",
        clean(&prep.directory_source),
        prep.loaded_nodes,
        prep.loaded_stealth,
        prep.bundled_nodes,
        prep.bundled_stealth,
        prep.bundled_non_throttled,
        prep.bundled_throttled,
        prep.seed_ladder_nodes
    ));
    report.push_str(&format!(
        "Bundled seed transports: {}\n",
        clean(&prep.bundled_transport_summary)
    ));
    report.push_str(&format!(
        "Prefs: adaptive=automatic · local_bypass={}\n\n",
        clean(&prep.regional_bypass)
    ));

    report.push_str("[4] DIRECT ISP DNS CHECK\n");
    report.push_str(&format!(
        "System local resolver: {}\n",
        clean(&prep.dns_system)
    ));
    report.push_str(&format!("1.1.1.1 UDP/53: {}\n", clean(&prep.dns_cf)));
    report.push_str(&format!("8.8.8.8 UDP/53: {}\n\n", clean(&prep.dns_google)));

    let mut pass_count = 0usize;
    for target in &prep.targets {
        if let Some(raw) = by_key.get(target.key.as_str()) {
            let ok = if target.kind == "warp" {
                raw.handshake_ok
            } else {
                raw.stream_ok && (target.kind != "udp_hy2" || raw.handshake_ok)
            };
            if ok {
                pass_count += 1;
            }
        }
    }

    report.push_str("[5] PER-PROTOCOL LIVE HANDSHAKE & 64 KiB TRANSFER TEST\n");
    report.push_str("(1 server per protocol/transport · distinct IPs per row · 1 in-flight connection per target IP · 3.5s 64 KiB budget, 1.2s chunk stall)\n");
    for target in &prep.targets {
        let raw = by_key.get(target.key.as_str()).copied();
        report.push_str(&format_protocol_row(target, raw, &prep.sensitive));
    }

    report.push_str(&format!(
        "\nSUMMARY: protocol rows passing full check (non-WARP = 64 KiB OK, WARP = handshake) = {}/{} · mirrors manifest 200 = {}/4 · version.json Ed25519 verified = {}\n",
        pass_count,
        prep.targets.len(),
        prep.mirrors.iter().filter(|m| m.manifest_cell.starts_with("200 OK")).count(),
        if prep.version_verified { "yes" } else { "no" }
    ));
    report.push_str("Privacy: client IP masked to /24; all private keys, tokens, passwords, UUIDs and credentials omitted/redacted.\n");

    let mut final_text = report;
    for secret in &prep.sensitive {
        if secret.chars().count() >= 6 {
            final_text = final_text.replace(secret, "[redacted]");
        }
    }
    final_text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::NodeConfig;
    use std::process::Command;

    fn node(
        id: &str,
        host: &str,
        exit_ip: &str,
        proto: ProtocolKind,
        cfg: NodeConfig,
    ) -> EndpointNode {
        EndpointNode {
            id: id.into(),
            host: host.into(),
            port: 443,
            protocol: proto,
            display_name: format!("Test · City · {id}"),
            credential_hash: "a".repeat(64),
            latency_ms: 70,
            ci_latency_ms: 70,
            median_rtt_ms: 70,
            jitter_ms: 5,
            uptime_ratio: 0.99,
            packet_stability: 0.99,
            quality_score: 0.85,
            throughput_kbps: 4_000,
            stealth_capable: crate::manifest::node_stealth_capable(proto, &cfg),
            exit_ip: exit_ip.into(),
            verified_at: 0,
            config: cfg,
            transport: String::new(),
            asn_group: String::new(),
            tspu_throttled_asn: false,
        }
    }

    fn vless_cfg(
        network: Option<&str>,
        flow: Option<&str>,
        reality: bool,
        tls: bool,
    ) -> NodeConfig {
        NodeConfig {
            uuid: Some("123e4567-e89b-12d3-a456-426614174000".into()),
            password: None,
            network: network.map(str::to_string),
            flow: flow.map(str::to_string),
            reality_public_key: if reality { Some("A".repeat(43)) } else { None },
            tls: Some(tls),
            sni: Some("edge.example.com".into()),
            service_name: if network == Some("grpc") {
                Some("grpcsvc".into())
            } else {
                None
            },
            path: if network == Some("ws") || network == Some("httpupgrade") {
                Some("/ws".into())
            } else {
                None
            },
            ..NodeConfig::default()
        }
    }

    fn rich_pool() -> Vec<EndpointNode> {
        let mut pool = vec![
            node(
                "grpc-reality-clean",
                "185.210.10.1",
                "185.210.10.1",
                ProtocolKind::VlessReality,
                vless_cfg(Some("grpc"), None, true, true),
            ),
            node(
                "ws-reality-cf",
                "104.21.8.9",
                "104.21.8.9",
                ProtocolKind::VlessReality,
                vless_cfg(Some("ws"), None, true, true),
            ),
            node(
                "httpupgrade-reality",
                "185.210.20.1",
                "185.210.20.1",
                ProtocolKind::VlessReality,
                vless_cfg(Some("httpupgrade"), None, true, true),
            ),
            node(
                "vision-reality",
                "185.210.30.1",
                "185.210.30.1",
                ProtocolKind::VlessReality,
                vless_cfg(None, Some("xtls-rprx-vision"), true, true),
            ),
            node(
                "hy2-node",
                "185.210.40.1",
                "185.210.40.1",
                ProtocolKind::Hysteria2,
                NodeConfig {
                    password: Some("hy2secretpass99".into()),
                    tls: Some(true),
                    ..NodeConfig::default()
                },
            ),
            node(
                "trojan-ws",
                "185.210.50.1",
                "185.210.50.1",
                ProtocolKind::Trojan,
                NodeConfig {
                    password: Some("trojansecretpass99".into()),
                    tls: Some(true),
                    network: Some("ws".into()),
                    ..NodeConfig::default()
                },
            ),
        ];
        pool[0].config.fingerprint = Some("chrome".into());
        pool
    }

    #[test]
    fn plan_has_five_distinct_ip_rows_fragments_and_passes_real_sing_box_check() {
        let plan = build_plan(&rich_pool(), None, "secret-clash-value-1234567890");
        assert_eq!(plan.targets.len(), 5);
        let available_hosts: HashSet<&str> = plan
            .targets
            .iter()
            .filter(|t| t.available)
            .map(|t| t.host.as_str())
            .collect();
        assert_eq!(
            available_hosts.len(),
            4,
            "4 node rows must use 4 distinct server IPs/hosts"
        );

        let outbounds = plan.config["outbounds"].as_array().unwrap();
        let by_tag = |tag: &str| outbounds.iter().find(|o| o["tag"] == tag).unwrap();
        let r1 = plan
            .targets
            .iter()
            .find(|t| t.key == "reality_nonraw")
            .unwrap();
        assert_eq!(r1.transport, "grpc");
        assert!(by_tag(&r1.outbound_tag)["tls"]["reality"]["enabled"] == true);
        assert!(by_tag(&r1.outbound_tag)["tls"]["fragment"].is_null());

        let r2 = plan
            .targets
            .iter()
            .find(|t| t.key == "reality_vision")
            .unwrap();
        assert!(by_tag(&r2.outbound_tag)["tls"]["fragment"].is_null());
        assert_eq!(
            by_tag(&r2.outbound_tag)["tls"]["record_fragment"],
            json!(true)
        );
        assert_eq!(by_tag(&r2.outbound_tag)["flow"], json!("xtls-rprx-vision"));

        let r4 = plan
            .targets
            .iter()
            .find(|t| t.key == "tls_fragment_ws")
            .unwrap();
        assert!(by_tag(&r4.outbound_tag)["tls"]["fragment"].is_null());
        assert_eq!(
            by_tag(&r4.outbound_tag)["tls"]["record_fragment"],
            json!(true)
        );

        let bootstrap_servers = plan.config["dns"]["servers"].as_array().unwrap();
        assert_eq!(bootstrap_servers[0]["type"], json!("local"));
        assert!(bootstrap_servers[0].get("server").is_none());

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("diag.json");
        std::fs::write(&path, serde_json::to_vec_pretty(&plan.config).unwrap()).unwrap();
        let sing_box = std::env::var("VESPER_SING_BOX_BIN")
            .map(std::path::PathBuf::from)
            .ok()
            .filter(|path| path.is_file())
            .unwrap_or_else(|| {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../app/tool/vendor/windows-amd64/sing-box.exe")
            });
        assert!(sing_box.is_file(), "sing-box 1.14.11 binary must be staged");
        let out = Command::new(&sing_box).arg("version").output().unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("1.14.11"));
        let check = Command::new(&sing_box)
            .arg("check")
            .arg("-c")
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            check.status.success(),
            "real sing-box 1.14.11 check failed: {}",
            String::from_utf8_lossy(&check.stderr)
        );
    }

    #[test]
    fn plan_demotes_throttled_cdn_asn_for_non_raw_reality_slot() {
        let plan = build_plan(&rich_pool(), None, "secret");
        let r1 = plan
            .targets
            .iter()
            .find(|t| t.key == "reality_nonraw")
            .unwrap();
        assert_eq!(r1.host, "185.210.10.1");
        assert!(!r1.tspu_throttled_asn);
    }

    #[test]
    fn masking_and_redaction_never_leak_full_client_ip_or_credentials() {
        let nodes = rich_pool();
        let plan = build_plan(&nodes, None, "secret");
        let prep = DiagnosticPrep {
            app_version: "Vesper 1.1.0".into(),
            os_label: "Android 17".into(),
            transport_label: "Mobile Data (mobile)".into(),
            tls_backend: "aws-lc-rs".into(),
            engine_label: "sing-box 1.14.11".into(),
            direct_ip_masked: mask_ip("85.140.23.45"),
            mirrors: vec![MirrorRow {
                host: "hasibm.com".into(),
                manifest_cell: "stalled_at_16kb".into(),
                manifest_detail: "16384 B received".into(),
                version_cell: "200 OK · 120 ms".into(),
                sig_ok: Some(true),
            }],
            version_verified: false,
            version_source: "none".into(),
            version_summary: "version.json signature could not be verified".into(),
            version_mirror_errors: vec![
                "https://hasibm.com/vesper/version.json -> TLS reset at 85.140.23.45".into(),
            ],
            directory_source: "asset://seed".into(),
            loaded_nodes: 6,
            loaded_stealth: 5,
            bundled_nodes: 6,
            bundled_stealth: 5,
            bundled_non_throttled: 5,
            bundled_throttled: 1,
            bundled_transport_summary: "grpc=1".into(),
            seed_ladder_nodes: 5,
            stealth_mode: "auto".into(),
            regional_bypass: "auto".into(),
            dns_system: "example.com OK".into(),
            dns_cf: "timeout".into(),
            dns_google: "OK".into(),
            plan_config_json: "{}".into(),
            targets: plan.targets,
            sensitive: plan.sensitive,
        };
        let results = vec![
            ProtocolProbeRaw {
                key: "reality_nonraw".into(),
                tcp_ms: Some(110),
                tls204_ok: true,
                tls204_ms: Some(180),
                stream_ok: false,
                stream_bytes: 16_384,
                stream_error: Some("stalled_after_16kb (16384 bytes)".into()),
                ..ProtocolProbeRaw::default()
            },
            ProtocolProbeRaw {
                key: "hysteria2".into(),
                handshake_ok: false,
                detail: Some(
                    "handshake failed near client 85.140.23.45 using password hy2secretpass99"
                        .into(),
                ),
                ..ProtocolProbeRaw::default()
            },
        ];
        let envelope = serde_json::json!({ "elapsedMs": 6430, "results": results }).to_string();
        let report = format_report_json(&serde_json::to_string(&prep).unwrap(), &envelope);

        for section in [
            "[1] APP / OS / ACTIVE TRANSPORT",
            "[2] MIRROR REACHABILITY TABLE",
            "[3] UPDATE GATE & DIRECTORY STATUS",
            "[4] DIRECT ISP DNS CHECK",
            "[5] PER-PROTOCOL LIVE HANDSHAKE & 64 KiB TRANSFER TEST",
            LABEL_REALITY_NONRAW,
            LABEL_REALITY_VISION,
            LABEL_HYSTERIA2,
            LABEL_TLS_WS_FRAGMENT,
            LABEL_WARP,
            "hasibm.com",
            "hm-dev3.github.io",
            "raw.githubusercontent.com",
            "cdn.jsdelivr.net",
            "stalled_after_16kb",
            "stalled_at_16kb",
            "85.140.23.x/24",
            "WARNING: Mobile Data active",
        ] {
            assert!(
                report.contains(section),
                "report missing {section}:\n{report}"
            );
        }
        assert!(
            !report.contains("85.140.23.45"),
            "full client IP leaked:\n{report}"
        );
        assert!(
            !report.contains("hy2secretpass99"),
            "Hysteria2 password leaked"
        );
        assert!(
            !report.contains("trojansecretpass99"),
            "Trojan password leaked"
        );
        assert!(
            !report.contains("123e4567-e89b-12d3-a456-426614174000"),
            "UUID leaked"
        );
    }

    #[test]
    fn dns_query_packet_has_valid_header_and_question() {
        let q = dns_a_query("example.com", 0x1234);
        assert_eq!(&q[0..2], &[0x12, 0x34]);
        assert_eq!(&q[2..4], &0x0100u16.to_be_bytes());
        assert!(q.ends_with(&[0, 1, 0, 1]));
        assert_eq!(mask_ip("104.28.199.22"), "104.28.199.x/24");
    }
}
