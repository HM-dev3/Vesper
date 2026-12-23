use std::collections::BTreeSet;
use std::net::TcpListener;

use std::net::{IpAddr, Ipv4Addr};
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
const NODE_ATTEMPTS: usize = 12;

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
    let preferences = runtime::store()?.preferences()?;
    let node_required = matches!(mode, TunnelMode::Global | TunnelMode::DoubleHop);
    let quarantined: std::collections::HashSet<String> = runtime::store()?
        .quarantined_node_ids(crate::unix_now())?
        .into_iter()
        .collect();
    let nodes: Vec<EndpointNode> = options
        .nodes
        .into_iter()
        .filter(android_protocol_supported)
        .collect();
    let nodes = filter_quarantined_preserving_primary(nodes, &quarantined);
    if node_required && nodes.is_empty() {
        bail!("the selected location uses a protocol this Android engine cannot run");
    }

    let warp = if mode.uses_warp() {
        let enrolled = tokio::time::timeout(
            Duration::from_millis(5500),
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

    let stealth_explicit = preferences.stealth_mode == "stealth";
    let stealth_auto = !stealth_explicit && preferences.stealth_mode == "auto";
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
        stealth_explicit,
        stealth_auto,
    };
    let candidates = rank_nodes(&nodes, stealth_explicit || preferences.auto_stealth);
    let candidates = if stealth_explicit {
        let stealth_only: Vec<EndpointNode> = candidates
            .iter()
            .filter(|node| node.stealth_capable)
            .cloned()
            .collect();
        if stealth_only.is_empty() {
            candidates
        } else {
            stealth_only
        }
    } else {
        candidates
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
    let slice = &candidates[..candidates.len().min(NODE_ATTEMPTS)];
    let resolved_candidates = resolve_nodes(slice).await;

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
            } else if resolved_candidates.is_empty() {
                bail!(
                    "enrolling the free WARP device failed and no fallback servers are available"
                );
            }
            if !resolved_candidates.is_empty() {
                push_global_candidates(&mut plans, &mut used_ports, &shared, &resolved_candidates)?;
            }
        }
        TunnelMode::Global => {
            push_global_candidates(&mut plans, &mut used_ports, &shared, &resolved_candidates)?;
        }
        TunnelMode::DoubleHop => {
            if let Some(device) = warp.as_ref() {
                'nodes: for node in resolved_candidates.iter().take(3) {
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
            push_global_candidates(&mut plans, &mut used_ports, &shared, &resolved_candidates)?;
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
    stealth_explicit: bool,
    stealth_auto: bool,
}

impl PlanShared {
    fn stealth_for(&self, plan_index: usize) -> bool {
        self.stealth_explicit || (self.stealth_auto && plan_index > 0)
    }
}

fn regional_settings(preferences: &crate::models::Preferences) -> (RegionalBypass, Option<String>) {
    let bypass = RegionalBypass::parse(&preferences.regional_bypass).unwrap_or(RegionalBypass::Off);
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
    let stealth = shared.stealth_for(plans.len());
    let built = build(&BuildSpec {
        mode,
        transport: TransportMode::Tun,
        profile: InboundProfile::Android,
        node: node.cloned(),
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
        stealth,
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
        stealth,
    });
    Ok(())
}

fn group_supported(node: &EndpointNode) -> bool {
    !matches!(
        node.protocol,
        ProtocolKind::Wireguard | ProtocolKind::OpenvpnVpngate | ProtocolKind::Masque
    )
}

fn push_global_candidates(
    plans: &mut Vec<PlanWire>,
    used_ports: &mut BTreeSet<u16>,
    shared: &PlanShared,
    candidates: &[EndpointNode],
) -> Result<()> {
    if candidates.is_empty() || plans.len() >= MAX_PLANS {
        return Ok(());
    }
    let first_non_group = !group_supported(&candidates[0]);
    if first_non_group {
        let _ = push_plan(
            plans,
            used_ports,
            shared,
            TunnelMode::Global,
            Some(&candidates[0]),
            None,
            None,
        );
    }
    let rest = if first_non_group {
        &candidates[1..]
    } else {
        candidates
    };
    let stealth_active =
        shared.stealth_explicit || shared.stealth_auto || shared.stealth_for(plans.len());
    let mut group_nodes: Vec<EndpointNode> = rest
        .iter()
        .filter(|node| group_supported(node))
        .filter(|node| !stealth_active || node.stealth_capable)
        .take(MAX_PLANS)
        .cloned()
        .collect();
    if group_nodes.len() < 2 && stealth_active {
        group_nodes = rest
            .iter()
            .filter(|node| group_supported(node))
            .take(MAX_PLANS)
            .cloned()
            .collect();
    }
    let mut grouped = false;
    if group_nodes.len() >= 2 && plans.len() < MAX_PLANS {
        grouped = push_group_plan(plans, used_ports, shared, &group_nodes).is_ok();
    }
    for node in rest {
        if plans.len() >= MAX_PLANS {
            break;
        }
        if grouped && group_supported(node) {
            continue;
        }
        let _ = push_plan(
            plans,
            used_ports,
            shared,
            TunnelMode::Global,
            Some(node),
            None,
            None,
        );
    }
    Ok(())
}

fn push_group_plan(
    plans: &mut Vec<PlanWire>,
    used_ports: &mut BTreeSet<u16>,
    shared: &PlanShared,
    nodes: &[EndpointNode],
) -> Result<()> {
    let mixed_port = free_port(used_ports)?;
    let clash_port = free_port(used_ports)?;
    let secret = random_hex(32);
    let stealth = shared.stealth_for(plans.len());
    let built = build_group(
        &BuildSpec {
            mode: TunnelMode::Global,
            transport: TransportMode::Tun,
            profile: InboundProfile::Android,
            node: None,
            warp: None,
            mixed_port,
            clash_port,
            clash_secret: secret.clone(),
            masque_capable: false,
            adblock_rule_set: shared.adblock.clone(),
            quic_compatibility: shared.quic_compatibility,
            direct_processes: Vec::new(),
            tun_stack: None,
            tun_mtu: None,
            stealth,
            regional_bypass: shared.regional_bypass,
            regional_rule_set: shared.regional_rule_set.clone(),
            blocked_packages: shared.blocked_packages.clone(),
            blocked_processes: Vec::new(),
        },
        nodes,
    )
    .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    let first = &nodes[0];
    let candidates = nodes
        .iter()
        .enumerate()
        .map(|(index, node)| PlanCandidateWire {
            id: node.id.clone(),
            tag: format!("node-{index}"),
            label: node.display_name.clone(),
            protocol: crate::config_builder::protocol_label(&node.protocol).to_string(),
            location: node.display_name.clone(),
            host: node.host.clone(),
            expected_exit_ip: node.exit_ip.clone(),
            expects_warp: false,
            stealth_capable: node.stealth_capable,
        })
        .collect::<Vec<_>>();
    plans.push(PlanWire {
        label: first.display_name.clone(),
        mode: TunnelMode::Global.as_str().into(),
        protocol: "MULTI".into(),
        location: first.display_name.clone(),
        expected_exit_ip: String::new(),
        expects_warp: false,
        clash_port,
        clash_secret: secret,
        config: built.json,
        group_tag: Some("proxy".into()),
        candidates,
        stealth,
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

async fn resolve_nodes(nodes: &[EndpointNode]) -> Vec<EndpointNode> {
    if nodes.is_empty() {
        return Vec::new();
    }
    let mut joined = tokio::task::JoinSet::new();
    for (index, node) in nodes.iter().cloned().enumerate() {
        joined.spawn(async move { (index, resolve_node(&node).await) });
    }
    let mut slots: Vec<Option<EndpointNode>> = vec![None; nodes.len()];
    while let Some(result) = joined.join_next().await {
        if let Ok((index, node)) = result {
            slots[index] = Some(node);
        }
    }
    slots
        .into_iter()
        .enumerate()
        .map(|(index, slot)| slot.unwrap_or_else(|| nodes[index].clone()))
        .collect()
}

async fn resolve_node(node: &EndpointNode) -> EndpointNode {
    if node.host.parse::<IpAddr>().is_ok() {
        return node.clone();
    }
    let resolved = tokio::time::timeout(
        Duration::from_millis(1500),
        tokio::net::lookup_host((node.host.as_str(), node.port)),
    )
    .await
    .ok()
    .and_then(Result::ok)
    .and_then(|mut addresses| {
        let mut fallback = None;
        for address in addresses.by_ref() {
            if address.is_ipv4() {
                return Some(address.ip());
            }
            fallback.get_or_insert(address.ip());
        }
        fallback
    });
    let Some(address) = resolved else {
        return node.clone();
    };
    let mut clone = node.clone();
    let original_host = clone.host.clone();
    clone.host = address.to_string();
    if clone.config.sni.as_deref().unwrap_or("").is_empty()
        && matches!(
            clone.protocol,
            ProtocolKind::VlessReality
                | ProtocolKind::Hysteria2
                | ProtocolKind::Tuic
                | ProtocolKind::Trojan
                | ProtocolKind::Masque
        )
    {
        clone.config.sni = Some(original_host);
    }
    clone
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

fn rank_nodes(nodes: &[EndpointNode], auto_stealth: bool) -> Vec<EndpointNode> {
    if nodes.len() <= 1 {
        return nodes.to_vec();
    }
    let selected = &nodes[0];
    let city = city_key(&selected.display_name);
    let mut same_city = Vec::new();
    let mut others = Vec::new();
    for (index, node) in nodes.iter().enumerate().skip(1) {
        if city_key(&node.display_name) == city {
            same_city.push((index, node.clone()));
        } else {
            others.push((index, node.clone()));
        }
    }
    let order = |left: &(usize, EndpointNode), right: &(usize, EndpointNode)| {
        if auto_stealth {
            stealth_rank(&left.1.protocol)
                .cmp(&stealth_rank(&right.1.protocol))
                .then_with(|| {
                    right
                        .1
                        .quality_score
                        .partial_cmp(&left.1.quality_score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| left.0.cmp(&right.0))
        } else {
            left.0.cmp(&right.0)
        }
    };
    same_city.sort_by(order);
    let mut ordered = vec![selected.clone()];
    ordered.extend(same_city.into_iter().map(|(_, node)| node));
    ordered.extend(others.into_iter().map(|(_, node)| node));
    ordered
}

fn city_key(display_name: &str) -> String {
    display_name
        .split('·')
        .nth(1)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(display_name)
        .to_ascii_lowercase()
}

fn stealth_rank(protocol: &ProtocolKind) -> u8 {
    match protocol {
        ProtocolKind::VlessReality => 0,
        ProtocolKind::Hysteria2 => 1,
        ProtocolKind::Tuic => 2,
        ProtocolKind::Trojan => 3,
        ProtocolKind::Wireguard => 4,
        ProtocolKind::Shadowsocks => 5,
        ProtocolKind::OpenvpnVpngate => 6,
        ProtocolKind::Masque => 7,
    }
}

pub async fn leak_check() -> LeakReport {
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
        }
    }

    fn shared() -> PlanShared {
        PlanShared {
            adblock: None,
            quic_compatibility: true,
            regional_bypass: RegionalBypass::Off,
            regional_rule_set: None,
            blocked_packages: Vec::new(),
            stealth_explicit: false,
            stealth_auto: false,
        }
    }

    #[test]
    fn stealth_ranking_prefers_same_city_and_reality() {
        let nodes = vec![
            node(ProtocolKind::Shadowsocks, "France · Paris · A", "1.1.1.1"),
            node(ProtocolKind::Trojan, "France · Paris · B", "1.1.1.2"),
            node(ProtocolKind::VlessReality, "France · Paris · C", "1.1.1.3"),
            node(ProtocolKind::Hysteria2, "Germany · Berlin · D", "1.1.1.4"),
        ];
        let ranked = rank_nodes(&nodes, true);
        assert_eq!(ranked[0].exit_ip, "1.1.1.1");
        assert_eq!(ranked[1].protocol, ProtocolKind::VlessReality);
        assert_eq!(ranked[2].protocol, ProtocolKind::Trojan);
        assert_eq!(ranked[3].protocol, ProtocolKind::Hysteria2);
    }

    #[test]
    fn city_and_trace_helpers_are_stable() {
        assert_eq!(city_key("United States · New York · Edge"), "new york");
        assert_eq!(
            trace_value("ip=203.0.113.9\nwarp=on\n", "warp").as_deref(),
            Some("on")
        );
    }

    #[test]
    fn global_mode_keeps_non_group_primary_before_multi_country_group() {
        let mut primary = node(ProtocolKind::Wireguard, "Canada · Toronto · WG", "1.1.1.10");
        primary.config.wireguard_private_key =
            Some("GIFh0Yi45wHxfOJCSXGRzHWWv/YmdOgf8pWiROeM13Q=".into());
        primary.config.wireguard_peer_public_key =
            Some("bmXOC+F1FxEMF9dyiK2H5/1SUtzH0JuVo51h2wPfgyo=".into());
        let b = node(
            ProtocolKind::VlessReality,
            "Germany · Frankfurt · B",
            "1.1.1.11",
        );
        let c = node(
            ProtocolKind::Hysteria2,
            "Netherlands · Amsterdam · C",
            "1.1.1.12",
        );
        let mut plans = Vec::new();
        let mut used = BTreeSet::new();
        push_global_candidates(&mut plans, &mut used, &shared(), &[primary, b, c]).unwrap();
        assert_eq!(plans.len(), 2);
        assert!(plans[0].group_tag.is_none());
        assert_eq!(plans[0].location, "Canada · Toronto · WG");
        assert_eq!(plans[1].group_tag.as_deref(), Some("proxy"));
        assert_eq!(plans[1].candidates.len(), 2);
    }

    #[test]
    fn malformed_primary_does_not_abort_multi_country_group_failover() {
        let malformed_wg = node(ProtocolKind::Wireguard, "Bad · Node · WG", "1.1.1.10");
        let b = node(
            ProtocolKind::VlessReality,
            "Germany · Frankfurt · B",
            "1.1.1.11",
        );
        let c = node(
            ProtocolKind::Hysteria2,
            "Netherlands · Amsterdam · C",
            "1.1.1.12",
        );
        let mut plans = Vec::new();
        let mut used = BTreeSet::new();
        push_global_candidates(&mut plans, &mut used, &shared(), &[malformed_wg, b, c]).unwrap();
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].group_tag.as_deref(), Some("proxy"));
        assert_eq!(plans[0].candidates.len(), 2);
    }

    #[test]
    fn rank_nodes_preserves_multi_country_order_in_others() {
        let a = node(ProtocolKind::Shadowsocks, "France · Paris · A", "1.1.1.1");
        let b = node(ProtocolKind::Shadowsocks, "Japan · Tokyo · B", "1.1.1.2");
        let c = node(
            ProtocolKind::VlessReality,
            "Germany · Berlin · C",
            "1.1.1.3",
        );
        let ranked = rank_nodes(&[a, b, c], true);
        assert_eq!(ranked[1].display_name, "Japan · Tokyo · B");
        assert_eq!(ranked[2].display_name, "Germany · Berlin · C");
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

        let all_bad: std::collections::HashSet<String> = [picked.id.clone(), bad_backup.id.clone()]
            .into_iter()
            .collect();
        let fallback = filter_quarantined_preserving_primary(
            vec![picked.clone(), bad_backup.clone()],
            &all_bad,
        );
        assert_eq!(fallback.len(), 2);
        assert_eq!(fallback[0].id, picked.id);
        assert_eq!(fallback[1].id, bad_backup.id);
    }
}
