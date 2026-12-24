use std::collections::BTreeSet;
use std::net::TcpListener;

use std::net::Ipv4Addr;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::Serialize;
use serde_json::Value;

use crate::config_builder::{
    build, build_group, BuildSpec, InboundProfile, RegionalBypass, TransportMode, TunnelMode,
};
use crate::manifest::{EndpointNode, ProtocolKind};
use crate::models::{AndroidTunnelBundle, LeakReport, TunnelConnectOptions};
use crate::runtime;
use crate::warp::{WarpDevice, WarpEndpoint, DEFAULT_WARP_PORTS};

const MAX_PLANS: usize = 12;
const WARP_PORT_ATTEMPTS: usize = 3;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct PlanCandidateWire {
    id: String,
    tag: String,
    label: String,
    protocol: String,
    location: String,
    host: String,
    expected_exit_ip: String,
    expects_warp: bool,
    stealth_capable: bool,
    transport: String,
    asn_group: String,
    race_class: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlanWire {
    label: String,
    mode: String,
    protocol: String,
    location: String,
    expected_exit_ip: String,
    expects_warp: bool,
    clash_port: u16,
    clash_secret: String,
    config: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    group_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    candidates: Vec<PlanCandidateWire>,
    #[serde(default)]
    stealth: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    warm_class: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BundleWire<'a> {
    mode: &'a str,
    plans: Vec<PlanWire>,
    excluded_packages: &'a [String],
}

fn filter_quarantined_preserving_primary(
    nodes: Vec<EndpointNode>,
    quarantined: &std::collections::HashSet<String>,
) -> Vec<EndpointNode> {
    if nodes.is_empty() || quarantined.is_empty() {
        return nodes;
    }
    let mut iter = nodes.into_iter();
    let primary = iter.next().expect("checked non-empty");
    let backups: Vec<EndpointNode> = iter.collect();
    let healthy_backups: Vec<EndpointNode> = backups
        .iter()
        .filter(|node| !quarantined.contains(&node.id))
        .cloned()
        .collect();
    let chosen_backups = if healthy_backups.is_empty() {
        backups
    } else {
        healthy_backups
    };
    let mut result = Vec::with_capacity(1 + chosen_backups.len());
    result.push(primary);
    result.extend(chosen_backups);
    result
}

pub async fn prepare(options: TunnelConnectOptions) -> Result<AndroidTunnelBundle> {
    crate::integrity::engine_guard("tunnel")?;
    let mode = TunnelMode::parse(&options.mode)
        .with_context(|| format!("unknown tunnel mode {}", options.mode))?;
    let store = runtime::store()?;
    let preferences = store.preferences()?;
    let quarantined: std::collections::HashSet<String> = store
        .quarantined_node_ids(crate::unix_now())?
        .into_iter()
        .collect();
    let fingerprint = {
        let trimmed = options.network_fingerprint.trim().to_string();
        if trimmed.is_empty() {
            std::env::var("VESPER_NETWORK_FINGERPRINT").unwrap_or_default()
        } else {
            trimmed
        }
    };
    let warm_class: Option<String> = if fingerprint.is_empty() {
        None
    } else {
        store
            .network_profile(&fingerprint)
            .ok()
            .flatten()
            .map(|profile| profile.winning_class)
    };
    let nodes: Vec<EndpointNode> = options
        .nodes
        .into_iter()
        .filter(android_protocol_supported)
        .collect();
    let nodes = filter_quarantined_preserving_primary(nodes, &quarantined);
    let node_required = matches!(
        mode,
        TunnelMode::Global | TunnelMode::DoubleHop | TunnelMode::Fastest
    );
    if node_required && nodes.is_empty() {
        bail!("the selected location uses a protocol this Android engine cannot run");
    }

    let warp = if mode.uses_warp() || mode == TunnelMode::Fastest {
        let enrolled = tokio::time::timeout(
            Duration::from_millis(if mode == TunnelMode::Fastest {
                1_600
            } else {
                5500
            }),
            crate::supervisor::ensure_warp_device(),
        )
        .await;
        match enrolled {
            Ok(Ok(_)) => crate::supervisor::android_warp_device().ok(),
            _ => None,
        }
    } else {
        None
    };

    let adblock = adblock_path()?;
    let blocked_packages: Vec<String> = options
        .blocked_packages
        .iter()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect();
    let (regional_bypass, regional_rule_set) = regional_settings(&preferences);
    let shared = PlanShared {
        adblock,
        quic_compatibility: preferences.quic_compatibility,
        regional_bypass,
        regional_rule_set,
        blocked_packages,
    };
    let endpoints = warp
        .as_ref()
        .map(android_warp_endpoints)
        .unwrap_or_default();
    let excluded = if preferences.split_tunneling {
        preferences.excluded_packages.clone()
    } else {
        Vec::new()
    };
    let mut used_ports = BTreeSet::new();
    let mut plans = Vec::<PlanWire>::new();
    match mode {
        TunnelMode::Warp => {
            if let Some(device) = warp.as_ref() {
                for endpoint in endpoints.iter().take(WARP_PORT_ATTEMPTS) {
                    push_plan(
                        &mut plans,
                        &mut used_ports,
                        &shared,
                        mode,
                        None,
                        Some((device, endpoint)),
                        None,
                    )?;
                }
            } else if nodes.is_empty() {
                bail!(
                    "enrolling the free WARP device failed and no fallback servers are available"
                );
            }
            if plans.is_empty() || !nodes.is_empty() {
                let _ = push_race_group_plan(
                    &mut plans,
                    &mut used_ports,
                    &shared,
                    TunnelMode::Global,
                    &nodes,
                    None,
                    warm_class.as_deref(),
                )
                .await;
            }
        }
        TunnelMode::Global => {
            push_race_group_plan(
                &mut plans,
                &mut used_ports,
                &shared,
                TunnelMode::Global,
                &nodes,
                None,
                warm_class.as_deref(),
            )
            .await?;
        }
        TunnelMode::Fastest => {
            let warp_pair = warp
                .as_ref()
                .and_then(|device| endpoints.first().map(|endpoint| (device, endpoint)));
            push_race_group_plan(
                &mut plans,
                &mut used_ports,
                &shared,
                TunnelMode::Fastest,
                &nodes,
                warp_pair,
                warm_class.as_deref(),
            )
            .await?;
        }
        TunnelMode::DoubleHop => {
            if let Some(device) = warp.as_ref() {
                'nodes: for node in nodes.iter().take(3) {
                    for endpoint in endpoints.iter().take(1) {
                        push_plan(
                            &mut plans,
                            &mut used_ports,
                            &shared,
                            mode,
                            Some(node),
                            Some((device, endpoint)),
                            Some(format!(
                                "{} → WARP {}:{}",
                                node.display_name, endpoint.host, endpoint.port
                            )),
                        )?;
                        if plans.len() >= 3 {
                            break 'nodes;
                        }
                    }
                }
            }
            let _ = push_race_group_plan(
                &mut plans,
                &mut used_ports,
                &shared,
                TunnelMode::Global,
                &nodes,
                None,
                warm_class.as_deref(),
            )
            .await;
        }
    }

    if plans.is_empty() {
        bail!("no Android tunnel candidate could be compiled");
    }
    let plan_count = plans
        .iter()
        .map(|plan| {
            if plan.candidates.is_empty() {
                1
            } else {
                plan.candidates.len() as u32
            }
        })
        .sum::<u32>()
        .max(1);
    let wire = BundleWire {
        mode: mode.as_str(),
        plans,
        excluded_packages: &excluded,
    };
    Ok(AndroidTunnelBundle {
        json: serde_json::to_string(&wire)?,
        plan_count,
        excluded_packages: excluded,
    })
}

fn android_protocol_supported(node: &EndpointNode) -> bool {
    !matches!(
        node.protocol,
        ProtocolKind::OpenvpnVpngate | ProtocolKind::Masque
    ) && (node.exit_ip.trim().is_empty() || node.exit_ip.parse::<std::net::Ipv4Addr>().is_ok())
}

struct PlanShared {
    adblock: Option<String>,
    quic_compatibility: bool,
    regional_bypass: RegionalBypass,
    regional_rule_set: Option<String>,
    blocked_packages: Vec<String>,
}

fn regional_settings(preferences: &crate::models::Preferences) -> (RegionalBypass, Option<String>) {
    let bypass = RegionalBypass::parse(&preferences.regional_bypass)
        .unwrap_or(RegionalBypass::Off)
        .resolve();
    let Some(file) = bypass.rule_set_file() else {
        return (bypass, None);
    };
    let mut candidates = Vec::new();
    if let Ok(data_dir) = crate::runtime::data_dir() {
        candidates.push(data_dir.join("rulesets").join(file));
    }
    let path = candidates
        .into_iter()
        .find(|path| path.is_file())
        .map(|path| path.display().to_string());
    (bypass, path)
}

fn push_plan(
    plans: &mut Vec<PlanWire>,
    used_ports: &mut BTreeSet<u16>,
    shared: &PlanShared,
    mode: TunnelMode,
    node: Option<&EndpointNode>,
    warp: Option<(&WarpDevice, &WarpEndpoint)>,
    custom_label: Option<String>,
) -> Result<()> {
    let mixed_port = free_port(used_ports)?;
    let clash_port = free_port(used_ports)?;
    let secret = random_hex(32);
    let resolved: Option<EndpointNode> = node.cloned();
    let built = build(&BuildSpec {
        mode,
        transport: TransportMode::Tun,
        profile: InboundProfile::Android,
        node: resolved.clone(),
        warp: warp.map(|(device, endpoint)| (device.clone(), endpoint.clone())),
        mixed_port,
        clash_port,
        clash_secret: secret.clone(),
        masque_capable: false,
        adblock_rule_set: shared.adblock.clone(),
        quic_compatibility: shared.quic_compatibility,
        direct_processes: Vec::new(),
        tun_stack: None,
        tun_mtu: None,
        stealth: true,
        regional_bypass: shared.regional_bypass,
        regional_rule_set: shared.regional_rule_set.clone(),
        blocked_packages: shared.blocked_packages.clone(),
        blocked_processes: Vec::new(),
    })
    .map_err(|error| anyhow::anyhow!(error.to_string()))?;

    let location = node
        .map(|value| value.display_name.clone())
        .unwrap_or_else(|| "Cloudflare WARP".into());
    let protocol = node
        .map(|value| crate::config_builder::protocol_label(&value.protocol).to_string())
        .unwrap_or_else(|| "WARP · WG".into());
    let label = custom_label.unwrap_or_else(|| match node {
        Some(value) => format!("{} · {}", value.display_name, protocol),
        None => match warp {
            Some((_, endpoint)) => format!("WARP · {}:{}", endpoint.host, endpoint.port),
            None => "Vesper tunnel".into(),
        },
    });
    plans.push(PlanWire {
        label,
        mode: mode.as_str().into(),
        protocol: if mode == TunnelMode::DoubleHop {
            "DOUBLE-HOP".into()
        } else {
            protocol
        },
        location,
        expected_exit_ip: node.map(|value| value.exit_ip.clone()).unwrap_or_default(),
        expects_warp: mode == TunnelMode::Warp,
        clash_port,
        clash_secret: secret,
        config: built.json,
        group_tag: None,
        candidates: Vec::new(),
        stealth: true,
        warm_class: None,
    });
    Ok(())
}

async fn push_race_group_plan(
    plans: &mut Vec<PlanWire>,
    used_ports: &mut BTreeSet<u16>,
    shared: &PlanShared,
    mode: TunnelMode,
    nodes: &[EndpointNode],
    warp: Option<(&WarpDevice, &WarpEndpoint)>,
    warm_class: Option<&str>,
) -> Result<()> {
    if nodes.is_empty() || plans.len() >= MAX_PLANS {
        return Ok(());
    }
    let mut race_nodes: Vec<EndpointNode> = if mode == TunnelMode::Fastest {
        crate::diversity::select_race_nodes(nodes, 1)
    } else {
        crate::diversity::select_country_race_nodes(nodes)
    };
    if race_nodes.is_empty() {
        bail!("no protocol-diverse race candidates were available");
    }
    if let Some(warm) = warm_class {
        if let Some(pos) = race_nodes.iter().position(|node| {
            crate::diversity::class_name(crate::diversity::race_class(node)) == warm
        }) {
            if pos > 0 {
                let node = race_nodes.remove(pos);
                race_nodes.insert(0, node);
            }
        }
    }
    let resolved = crate::preresolve::resolve_nodes(&race_nodes).await;
    let mixed_port = free_port(used_ports)?;
    let clash_port = free_port(used_ports)?;
    let secret = random_hex(32);
    let built = build_group(
        &BuildSpec {
            mode,
            transport: TransportMode::Tun,
            profile: InboundProfile::Android,
            node: None,
            warp: warp.map(|(device, endpoint)| (device.clone(), endpoint.clone())),
            mixed_port,
            clash_port,
            clash_secret: secret.clone(),
            masque_capable: false,
            adblock_rule_set: shared.adblock.clone(),
            quic_compatibility: shared.quic_compatibility,
            direct_processes: Vec::new(),
            tun_stack: None,
            tun_mtu: None,
            stealth: true,
            regional_bypass: shared.regional_bypass,
            regional_rule_set: shared.regional_rule_set.clone(),
            blocked_packages: shared.blocked_packages.clone(),
            blocked_processes: Vec::new(),
        },
        &resolved,
    )
    .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    let mut candidates = Vec::<PlanCandidateWire>::new();
    if let Some((_, endpoint)) = warp {
        if built.heal_ports.iter().any(|(tag, _)| tag == "race-warp") {
            candidates.push(PlanCandidateWire {
                id: "race-warp".into(),
                tag: "race-warp".into(),
                label: format!("Cloudflare WARP · {}:{}", endpoint.host, endpoint.port),
                protocol: "WARP · WG".into(),
                location: "Cloudflare WARP".into(),
                host: endpoint.host.clone(),
                expected_exit_ip: String::new(),
                expects_warp: true,
                stealth_capable: true,
                transport: "wireguard_udp".into(),
                asn_group: "cloudflare_warp".into(),
                race_class: "warp".into(),
            });
        }
    }
    for (index, node) in resolved.iter().enumerate() {
        candidates.push(PlanCandidateWire {
            id: node.id.clone(),
            tag: format!("node-{index}"),
            label: node.display_name.clone(),
            protocol: crate::config_builder::protocol_label(&node.protocol).to_string(),
            location: node.display_name.clone(),
            host: node.host.clone(),
            expected_exit_ip: node.exit_ip.clone(),
            expects_warp: false,
            stealth_capable: node.stealth_capable,
            transport: crate::diversity::node_transport_key(node),
            asn_group: crate::diversity::node_asn_key(node),
            race_class: crate::diversity::class_name(crate::diversity::race_class(node)).into(),
        });
    }
    let first = &resolved[0];
    plans.push(PlanWire {
        label: if mode == TunnelMode::Fastest {
            "Adaptive Fastest".into()
        } else {
            first.display_name.clone()
        },
        mode: mode.as_str().into(),
        protocol: "MULTI".into(),
        location: first.display_name.clone(),
        expected_exit_ip: String::new(),
        expects_warp: false,
        clash_port,
        clash_secret: secret,
        config: built.json,
        group_tag: Some("active".into()),
        candidates,
        stealth: true,
        warm_class: warm_class.map(str::to_string),
    });
    Ok(())
}

fn android_warp_endpoints(device: &WarpDevice) -> Vec<WarpEndpoint> {
    let mut ports = device.ports.clone();
    for fallback in DEFAULT_WARP_PORTS {
        if !ports.contains(&fallback) {
            ports.push(fallback);
        }
    }
    if let Some(preferred) = device.preferred_port {
        ports.retain(|port| *port != preferred);
        ports.insert(0, preferred);
    }
    let mut endpoints = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let v4 = device.endpoint_v4.trim();
    for port in &ports {
        if v4.parse::<Ipv4Addr>().is_ok() && seen.insert((v4.to_string(), *port)) {
            endpoints.push(WarpEndpoint {
                host: v4.to_string(),
                port: *port,
            });
        }
    }
    let host = device.endpoint_host.trim();
    for port in &ports {
        if !host.is_empty() && seen.insert((host.to_string(), *port)) {
            endpoints.push(WarpEndpoint {
                host: host.to_string(),
                port: *port,
            });
        }
    }
    endpoints.truncate(WARP_PORT_ATTEMPTS);
    endpoints
}

fn free_port(used: &mut BTreeSet<u16>) -> Result<u16> {
    for _ in 0..64 {
        let listener =
            TcpListener::bind(("127.0.0.1", 0)).context("allocating a loopback Clash API port")?;
        let port = listener.local_addr()?.port();
        drop(listener);
        if used.insert(port) {
            return Ok(port);
        }
    }
    bail!("could not allocate a distinct loopback Clash API port")
}

fn random_hex(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    OsRng.fill_bytes(&mut buffer);
    buffer.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn adblock_path() -> Result<Option<String>> {
    let preferences = runtime::store()?.preferences()?;
    if !preferences.ad_block_dns {
        return Ok(None);
    }
    let path = runtime::data_dir()?.join("shield").join("adblock.srs");
    if !path.is_file() {
        bail!(
            "ad-block ruleset is missing; the app must install its bundled HaGeZi Light ruleset first"
        );
    }
    Ok(Some(path.display().to_string()))
}

pub fn install_adblock_rule_set(bytes: Vec<u8>) -> Result<String> {
    if bytes.len() < 16 || bytes.len() > 16 * 1024 * 1024 {
        bail!("ad-block ruleset has an invalid size");
    }
    if &bytes[..3] != b"SRS" {
        bail!("ad-block ruleset is not a compiled sing-box SRS file");
    }
    let directory = runtime::data_dir()?.join("shield");
    std::fs::create_dir_all(&directory)
        .with_context(|| format!("creating {}", directory.display()))?;
    let path = directory.join("adblock.srs");
    if let Ok(existing) = std::fs::read(&path) {
        if existing == bytes {
            return Ok(path.display().to_string());
        }
    }
    let temporary = directory.join("adblock.srs.tmp");
    std::fs::write(&temporary, &bytes)
        .with_context(|| format!("writing {}", temporary.display()))?;
    std::fs::rename(&temporary, &path).context("installing the ad-block ruleset")?;
    Ok(path.display().to_string())
}

pub async fn leak_check() -> LeakReport {
    crate::crypto::ensure_provider();
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            return LeakReport {
                checked_at: crate::unix_now(),
                message: Some(format!("HTTP client failed: {error}")),
                ..LeakReport::default()
            }
        }
    };
    let mut report = LeakReport {
        checked_at: crate::unix_now(),
        ..LeakReport::default()
    };
    let (trace, ipv6, resolver) = tokio::join!(
        fetch_trace(&client, "https://1.1.1.1/cdn-cgi/trace"),
        fetch_trace(&client, "https://[2606:4700:4700::1111]/cdn-cgi/trace"),
        fetch_dns_resolver(&client)
    );
    match trace {
        Ok(trace) => {
            report.exit_ip = trace_value(&trace, "ip");
            report.exit_country = trace_value(&trace, "loc");
            report.exit_city = trace_value(&trace, "colo");
            report.warp = trace_value(&trace, "warp").as_deref() == Some("on");
            report.ok = true;
        }
        Err(error) => {
            report.message = Some(format!("Exit trace failed: {error:#}"));
        }
    }
    if let Ok(trace) = ipv6 {
        report.ipv6_exit_ip = trace_value(&trace, "ip");
    }
    match resolver {
        Ok(value) => {
            report.dns_secure = true;
            report.dns_resolver_ip = Some(value);
        }
        Err(error) => {
            if report.message.is_none() {
                report.message = Some(format!("DNS check failed: {error:#}"));
            }
        }
    }
    report
}

async fn fetch_trace(client: &reqwest::Client, url: &str) -> Result<String> {
    let response = client.get(url).send().await?;
    if !response.status().is_success() {
        bail!("trace returned HTTP {}", response.status());
    }
    Ok(response.text().await?)
}

fn trace_value(trace: &str, key: &str) -> Option<String> {
    trace.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name == key && !value.trim().is_empty()).then(|| value.trim().to_string())
    })
}

async fn fetch_dns_resolver(client: &reqwest::Client) -> Result<String> {
    let response = client
        .get("https://cloudflare-dns.com/dns-query?name=o-o.myaddr.l.google.com&type=TXT")
        .header("Accept", "application/dns-json")
        .send()
        .await?;
    if !response.status().is_success() {
        bail!("DoH returned HTTP {}", response.status());
    }
    let body: Value = response.json().await?;
    let answer = body
        .get("Answer")
        .and_then(Value::as_array)
        .and_then(|answers| answers.first())
        .and_then(|answer| answer.get("data"))
        .and_then(Value::as_str)
        .map(|value| value.trim_matches('"').to_string())
        .filter(|value| value.parse::<std::net::IpAddr>().is_ok());
    answer.context("DoH TXT answer did not contain a resolver address")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::NodeConfig;

    fn node(protocol: ProtocolKind, display_name: &str, exit: &str) -> EndpointNode {
        EndpointNode {
            id: format!("{display_name}-{exit}"),
            host: "edge.example.com".into(),
            port: 443,
            protocol,
            display_name: display_name.into(),
            credential_hash: "a".repeat(64),
            latency_ms: 100,
            ci_latency_ms: 100,
            median_rtt_ms: 100,
            jitter_ms: 5,
            uptime_ratio: 0.9,
            packet_stability: 0.9,
            quality_score: 0.8,
            throughput_kbps: 0,
            stealth_capable: true,
            exit_ip: exit.into(),
            verified_at: 1_900_000_000,
            config: NodeConfig {
                uuid: Some("7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90".into()),
                password: Some("secret".into()),
                method: Some("aes-256-gcm".into()),
                tls: Some(true),
                ..Default::default()
            },
            transport: String::new(),
            asn_group: String::new(),
            tspu_throttled_asn: false,
        }
    }

    fn shared() -> PlanShared {
        PlanShared {
            adblock: None,
            quic_compatibility: true,
            regional_bypass: RegionalBypass::Off,
            regional_rule_set: None,
            blocked_packages: Vec::new(),
        }
    }

    #[test]
    fn trace_helper_is_stable() {
        assert_eq!(
            trace_value("ip=203.0.113.9\nwarp=on\n", "warp").as_deref(),
            Some("on")
        );
    }

    #[tokio::test]
    async fn fastest_race_group_uses_active_selector_and_protocol_classes() {
        let mut vision = node(
            ProtocolKind::VlessReality,
            "Germany · Frankfurt · Vision",
            "185.100.10.1",
        );
        vision.id = "vision".into();
        vision.host = "185.100.10.1".into();
        vision.config.network = None;
        vision.config.flow = Some("xtls-rprx-vision".into());
        vision.config.reality_public_key = Some("A".repeat(43));
        vision.config.reality_short_id = Some("ab12".into());
        vision.config.fingerprint = Some("chrome".into());

        let mut grpc = node(
            ProtocolKind::VlessReality,
            "Germany · Frankfurt · gRPC",
            "185.100.11.1",
        );
        grpc.id = "grpc".into();
        grpc.host = "185.100.11.1".into();
        grpc.config.network = Some("grpc".into());
        grpc.config.service_name = Some("svc".into());
        grpc.config.reality_public_key = Some("A".repeat(43));
        grpc.config.reality_short_id = Some("ab12".into());

        let mut hy2 = node(
            ProtocolKind::Hysteria2,
            "Germany · Frankfurt · Hy2",
            "185.100.12.1",
        );
        hy2.id = "hy2".into();
        hy2.host = "185.100.12.1".into();
        hy2.config.password = Some("pw".into());

        let mut legacy = node(
            ProtocolKind::Shadowsocks,
            "Germany · Frankfurt · Legacy",
            "185.100.13.1",
        );
        legacy.id = "legacy-ss".into();
        legacy.host = "185.100.13.1".into();

        let mut plans = Vec::new();
        let mut used = BTreeSet::new();
        push_race_group_plan(
            &mut plans,
            &mut used,
            &shared(),
            TunnelMode::Fastest,
            &[hy2, grpc, vision, legacy],
            None,
            Some("quic"),
        )
        .await
        .unwrap();
        assert_eq!(plans.len(), 1);
        let plan = &plans[0];
        assert_eq!(plan.group_tag.as_deref(), Some("active"));
        assert_eq!(plan.mode, "fastest");
        assert_eq!(plan.warm_class.as_deref(), Some("quic"));
        let classes: Vec<&str> = plan
            .candidates
            .iter()
            .map(|c| c.race_class.as_str())
            .collect();
        assert!(classes.contains(&"quic"));
        assert!(classes.contains(&"nonraw-reality"));
        assert!(classes.contains(&"record-fragment"));
        assert!(!plan.candidates.iter().any(|c| c.id == "legacy-ss"));
        let selector = plan.config["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|outbound| outbound["tag"] == "active")
            .unwrap();
        assert_eq!(selector["type"], "selector");
        let rules = plan.config["route"]["rules"].as_array().unwrap();
        assert!(!rules.iter().any(|rule| rule["action"] == "route-options"));
        assert_eq!(
            plan.config["dns"]["servers"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()["type"],
            "local"
        );
    }

    #[test]
    fn quarantined_primary_is_preserved_while_quarantined_backup_is_filtered() {
        let mut picked = node(ProtocolKind::Shadowsocks, "France · Paris · A", "1.1.1.1");
        picked.id = "picked-node".into();
        let mut bad_backup = node(
            ProtocolKind::Shadowsocks,
            "Germany · Frankfurt · B",
            "1.1.1.2",
        );
        bad_backup.id = "bad-backup".into();
        let mut good_backup = node(
            ProtocolKind::VlessReality,
            "Netherlands · Amsterdam · C",
            "1.1.1.3",
        );
        good_backup.id = "good-backup".into();
        let quarantined: std::collections::HashSet<String> =
            [picked.id.clone(), bad_backup.id.clone()]
                .into_iter()
                .collect();
        let result = filter_quarantined_preserving_primary(
            vec![picked.clone(), bad_backup.clone(), good_backup.clone()],
            &quarantined,
        );
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].id, picked.id);
        assert_eq!(result[1].id, good_backup.id);
    }
}
