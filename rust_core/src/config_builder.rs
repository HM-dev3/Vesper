use base64::Engine as _;
use serde_json::{json, Map, Value};

use crate::manifest::{EndpointNode, NodeConfig, ProtocolKind};
use crate::warp::{WarpDevice, WarpEndpoint};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TunnelMode {
    Warp,
    Global,
    DoubleHop,
    Fastest,
}

impl TunnelMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "warp_fast_shield" => Some(Self::Warp),
            "global_location" => Some(Self::Global),
            "double_hop" => Some(Self::DoubleHop),
            "fastest" => Some(Self::Fastest),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Warp => "warp_fast_shield",
            Self::Global => "global_location",
            Self::DoubleHop => "double_hop",
            Self::Fastest => "fastest",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Warp => "WARP Fast Shield",
            Self::Global => "Global Location",
            Self::DoubleHop => "Double-Hop: WARP + Location",
            Self::Fastest => "Adaptive Fastest",
        }
    }

    pub fn uses_warp(self) -> bool {
        matches!(self, Self::Warp | Self::DoubleHop)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportMode {
    Proxy,
    Tun,
}

impl TransportMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "proxy" => Some(Self::Proxy),
            "tun" => Some(Self::Tun),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Proxy => "proxy",
            Self::Tun => "tun",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboundProfile {
    Desktop,
    Android,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RegionalBypass {
    #[default]
    Off,
    Auto,
    Russia,
    Iran,
    Lan,
}

impl RegionalBypass {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "off" => Some(Self::Off),
            "auto" | "ru" | "russia" | "ru_direct" | "ir" | "iran" | "ir_direct" | "lan"
            | "local" | "local_lan" => Some(Self::Auto),
            _ => None,
        }
    }

    pub fn resolve(self) -> Self {
        match self {
            Self::Auto => match crate::local_hint::detect_domestic_country() {
                Some("ru") => Self::Russia,
                Some("ir") => Self::Iran,
                _ => Self::Off,
            },
            other => other,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Auto => "auto",
            Self::Russia => "ru",
            Self::Iran => "ir",
            Self::Lan => "lan",
        }
    }

    pub fn rule_set_tag(self) -> Option<&'static str> {
        match self {
            Self::Russia => Some("vsp-direct-ru"),
            Self::Iran => Some("vsp-direct-ir"),
            Self::Off | Self::Auto | Self::Lan => None,
        }
    }

    pub fn rule_set_file(self) -> Option<&'static str> {
        match self {
            Self::Russia => Some("direct-ru.srs"),
            Self::Iran => Some("direct-ir.srs"),
            Self::Off | Self::Auto | Self::Lan => None,
        }
    }

    pub fn direct_dns_server(self) -> Option<&'static str> {
        match self {
            Self::Russia => Some("77.88.8.8"),
            Self::Iran => Some("178.22.122.100"),
            Self::Off | Self::Auto | Self::Lan => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BuildSpec {
    pub mode: TunnelMode,
    pub transport: TransportMode,
    pub profile: InboundProfile,
    pub node: Option<EndpointNode>,
    pub warp: Option<(WarpDevice, WarpEndpoint)>,
    pub mixed_port: u16,
    pub clash_port: u16,
    pub clash_secret: String,
    pub masque_capable: bool,
    pub adblock_rule_set: Option<String>,
    pub quic_compatibility: bool,
    pub direct_processes: Vec<String>,
    pub tun_stack: Option<String>,
    pub tun_mtu: Option<u16>,
    pub stealth: bool,
    pub regional_bypass: RegionalBypass,
    pub regional_rule_set: Option<String>,
    pub blocked_packages: Vec<String>,
    pub blocked_processes: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Unsupported(String),
}

pub struct BuiltConfig {
    pub json: Value,
    pub route_tag: String,
    pub protocol_label: String,
    pub used_warp: bool,
    pub heal_ports: Vec<(String, u16)>,
}

pub fn build(spec: &BuildSpec) -> Result<BuiltConfig, ConfigError> {
    validate(spec)?;
    let inbounds = inbounds_for(spec);
    let mut outbounds = Vec::<Value>::new();
    let mut endpoints = Vec::<Value>::new();
    let mut used_warp = false;
    let protocol_tag: String;
    let route_tag: String;

    let desktop_tun = cfg!(any(windows, target_os = "linux"))
        && spec.profile == InboundProfile::Desktop
        && spec.transport == TransportMode::Tun;
    let warp_detour = desktop_tun.then(|| "direct".to_string());

    match spec.mode {
        TunnelMode::Warp => {
            let (device, endpoint) = spec.warp.as_ref().ok_or_else(|| {
                ConfigError::Invalid("WARP mode requires an enrolled WARP device".into())
            })?;
            endpoints.push(warp_endpoint(device, endpoint, warp_detour)?);
            used_warp = true;
            protocol_tag = "WARP · WG".into();
            route_tag = "warp".to_string();
        }
        TunnelMode::Global => {
            let node = spec.node.as_ref().ok_or_else(|| {
                ConfigError::Invalid("Global Location requires a verified node".into())
            })?;
            let global_detour = (desktop_tun && node.protocol == ProtocolKind::Wireguard)
                .then(|| "direct".to_string());
            let mut compiled = compile_node(
                node,
                global_detour,
                spec.masque_capable,
                "proxy",
                spec.stealth && crate::diversity::race_class(node) == 4,
            )?;
            outbounds.append(&mut compiled.outbounds);
            endpoints.append(&mut compiled.endpoints);
            protocol_tag = protocol_label(&node.protocol).to_string();
            route_tag = "proxy".to_string();
        }
        TunnelMode::DoubleHop => {
            let node = spec.node.as_ref().ok_or_else(|| {
                ConfigError::Invalid("Double-Hop requires a verified node".into())
            })?;
            let (device, endpoint) = spec.warp.as_ref().ok_or_else(|| {
                ConfigError::Invalid("Double-Hop requires an enrolled WARP device".into())
            })?;
            endpoints.push(warp_endpoint(device, endpoint, warp_detour)?);
            let mut compiled = compile_node(
                node,
                Some("warp".into()),
                spec.masque_capable,
                "proxy",
                spec.stealth && crate::diversity::race_class(node) == 4,
            )?;
            outbounds.append(&mut compiled.outbounds);
            endpoints.append(&mut compiled.endpoints);
            used_warp = true;
            protocol_tag = "DOUBLE-HOP".into();
            route_tag = "proxy".to_string();
        }
        TunnelMode::Fastest => {
            return Err(ConfigError::Invalid(
                "Adaptive Fastest requires a multi-class node group".into(),
            ));
        }
    }
    finish(
        spec,
        inbounds,
        outbounds,
        endpoints,
        used_warp,
        protocol_tag,
        route_tag,
    )
}

pub fn build_group(spec: &BuildSpec, nodes: &[EndpointNode]) -> Result<BuiltConfig, ConfigError> {
    validate(spec)?;
    if !matches!(spec.mode, TunnelMode::Global | TunnelMode::Fastest) {
        return Err(ConfigError::Invalid(
            "outbound groups are only compiled for Global Location or Adaptive Fastest mode".into(),
        ));
    }
    let inbounds = inbounds_for(spec);
    let mut outbounds = Vec::<Value>::new();
    let mut endpoints = Vec::<Value>::new();
    let mut group_tags = Vec::<String>::new();
    for node in nodes {
        if node.config.insecure == Some(true) {
            continue;
        }
        if matches!(
            node.protocol,
            ProtocolKind::Wireguard | ProtocolKind::OpenvpnVpngate | ProtocolKind::Masque
        ) {
            continue;
        }
        let tag = format!("node-{}", group_tags.len());
        let record_fragment = crate::diversity::race_class(node) == 4;
        let mut compiled = compile_node(node, None, spec.masque_capable, &tag, record_fragment)?;
        if compiled.outbounds.is_empty() {
            continue;
        }
        outbounds.append(&mut compiled.outbounds);
        endpoints.append(&mut compiled.endpoints);
        group_tags.push(tag);
    }
    if group_tags.is_empty() {
        return Err(ConfigError::Invalid(
            "no outbound-capable nodes were available for the group".into(),
        ));
    }
    let warp_present = if let Some((device, endpoint)) = &spec.warp {
        endpoints.push(warp_endpoint_with_tag(device, endpoint, None, "race-warp")?);
        true
    } else {
        false
    };
    let mut selector = Map::new();
    selector.insert("type".into(), json!("selector"));
    selector.insert("tag".into(), json!("active"));
    let mut selector_outbounds = Vec::<Value>::new();
    if warp_present {
        selector_outbounds.push(Value::String("race-warp".into()));
    }
    selector_outbounds.extend(group_tags.iter().cloned().map(Value::String));
    selector.insert("outbounds".into(), Value::Array(selector_outbounds));
    selector.insert("default".into(), json!(group_tags[0]));
    selector.insert("interrupt_exist_connections".into(), json!(true));
    outbounds.push(Value::Object(selector));
    let mut built = finish(
        spec,
        inbounds,
        outbounds,
        endpoints,
        warp_present,
        "MULTI".into(),
        "active".to_string(),
    )?;
    let mut listeners = Vec::new();
    let mut heal_inbounds = Vec::new();
    let mut heal_rules = Vec::new();
    let mut heal_ports = Vec::new();
    let mut probe_targets: Vec<(String, String, String)> = Vec::new();
    for (slot, tag) in group_tags.iter().enumerate() {
        probe_targets.push((format!("heal-in-{slot}"), tag.clone(), tag.clone()));
    }
    if warp_present {
        probe_targets.push((
            "heal-in-warp".into(),
            "race-warp".into(),
            "race-warp".into(),
        ));
    }
    for (inbound_tag, outbound_tag, port_key) in probe_targets {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")
            .map_err(|e| ConfigError::Invalid(format!("probe inbound port bind failed: {e}")))?;
        let port = listener
            .local_addr()
            .map_err(|e| ConfigError::Invalid(format!("probe inbound local_addr failed: {e}")))?
            .port();
        if port == 0 || port == spec.mixed_port || port == spec.clash_port {
            continue;
        }
        listeners.push(listener);
        heal_inbounds.push(json!({
            "type": "mixed",
            "tag": inbound_tag,
            "listen": "127.0.0.1",
            "listen_port": port
        }));
        heal_rules.push(json!({
            "inbound": [inbound_tag],
            "action": "route",
            "outbound": outbound_tag
        }));
        heal_ports.push((port_key, port));
    }
    drop(listeners);
    if let Some(arr) = built.json.get_mut("inbounds").and_then(Value::as_array_mut) {
        arr.extend(heal_inbounds);
    }
    if let Some(route) = built.json.get_mut("route").and_then(Value::as_object_mut) {
        let rules = route
            .entry("rules".to_string())
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Some(rules) = rules.as_array_mut() {
            for (idx, rule) in heal_rules.into_iter().enumerate() {
                rules.insert(idx, rule);
            }
        }
    }
    built.heal_ports = heal_ports;
    Ok(built)
}

fn validate(spec: &BuildSpec) -> Result<(), ConfigError> {
    if spec.clash_secret.len() < 32 {
        return Err(ConfigError::Invalid(
            "Clash API secret must be at least 32 characters".into(),
        ));
    }
    if spec.mixed_port == 0 || spec.clash_port == 0 || spec.mixed_port == spec.clash_port {
        return Err(ConfigError::Invalid("invalid ephemeral ports".into()));
    }
    if spec.profile == InboundProfile::Android && spec.transport != TransportMode::Tun {
        return Err(ConfigError::Invalid(
            "Android uses the VpnService TUN fd exclusively".into(),
        ));
    }
    Ok(())
}

fn inbounds_for(spec: &BuildSpec) -> Vec<Value> {
    let mut inbounds = Vec::<Value>::new();
    if spec.profile == InboundProfile::Desktop {
        inbounds.push(json!({
            "type": "mixed",
            "tag": "in",
            "listen": "127.0.0.1",
            "listen_port": spec.mixed_port
        }));
    }
    if spec.transport == TransportMode::Tun {
        let android = spec.profile == InboundProfile::Android;
        let mtu = spec
            .tun_mtu
            .map(u64::from)
            .unwrap_or(if android || spec.mode.uses_warp() {
                1280
            } else if cfg!(windows) && spec.profile == InboundProfile::Desktop {
                1400
            } else {
                1420
            });
        let mut tun = json!({
            "type": "tun",
            "tag": "tun-in",
            "address": if android {
                json!(["172.19.0.1/30"])
            } else {
                json!(["172.19.0.1/30", "fdfe:dcba:9876::1/126"])
            },
            "auto_route": true,
            "strict_route": true,
            "mtu": mtu
        });
        if android {
            tun["stack"] = json!("system");
        }
        if cfg!(any(windows, target_os = "linux")) && !android {
            tun["stack"] = json!(spec.tun_stack.as_deref().unwrap_or("system"));
            tun["interface_name"] = json!("Vesper");
        }
        inbounds.push(tun);
    }
    inbounds
}

fn finish(
    spec: &BuildSpec,
    inbounds: Vec<Value>,
    mut outbounds: Vec<Value>,
    endpoints: Vec<Value>,
    used_warp: bool,
    protocol_tag: String,
    route_tag: String,
) -> Result<BuiltConfig, ConfigError> {
    let adblock = spec
        .adblock_rule_set
        .as_ref()
        .filter(|path| !path.trim().is_empty());
    let blocked_packages: Vec<String> = spec
        .blocked_packages
        .iter()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect();
    let blocked_processes: Vec<String> = spec
        .blocked_processes
        .iter()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect();
    let regional_tag = spec.regional_bypass.rule_set_tag();
    let regional_path = regional_tag.and_then(|_| {
        spec.regional_rule_set
            .as_deref()
            .map(str::trim)
            .filter(|path| !path.is_empty())
    });
    let regional = regional_tag.zip(regional_path);
    let mut rules = Vec::<Value>::new();
    if !blocked_packages.is_empty() {
        rules.push(json!({
            "package_name": blocked_packages,
            "action": "reject"
        }));
    }
    if !blocked_processes.is_empty() {
        rules.push(json!({
            "process_path": blocked_processes,
            "action": "reject"
        }));
    }
    if spec.transport == TransportMode::Tun {
        rules.push(json!({
            "action": "sniff",
            "sniffer": ["tls", "http", "quic"],
            "timeout": "300ms"
        }));
        rules.push(json!({ "protocol": "dns", "action": "hijack-dns" }));
        let (paths, names) = split_process_lists(&spec.direct_processes);
        if !paths.is_empty() {
            rules.push(json!({
                "process_path": paths,
                "action": "route",
                "outbound": "direct"
            }));
        }
        if !names.is_empty() {
            rules.push(json!({
                "process_name": names,
                "action": "route",
                "outbound": "direct"
            }));
        }
        rules.push(json!({
            "ip_is_private": true,
            "action": "route",
            "outbound": "direct"
        }));
        if cfg!(windows) && spec.profile == InboundProfile::Desktop {
            let mut direct_cidrs = Vec::<String>::new();
            for endpoint in &endpoints {
                if endpoint["type"] != "wireguard" {
                    continue;
                }
                let Some(peers) = endpoint["peers"].as_array() else {
                    continue;
                };
                for peer in peers {
                    let Some(addr) = peer["address"].as_str() else {
                        continue;
                    };
                    if let Ok(ip) = addr.trim().parse::<std::net::IpAddr>() {
                        let cidr = match ip {
                            std::net::IpAddr::V4(v4) => format!("{v4}/32"),
                            std::net::IpAddr::V6(v6) => format!("{v6}/128"),
                        };
                        if !direct_cidrs.contains(&cidr) {
                            direct_cidrs.push(cidr);
                        }
                    }
                }
            }
            if !direct_cidrs.is_empty() {
                rules.push(json!({
                    "ip_cidr": direct_cidrs,
                    "action": "route",
                    "outbound": "direct"
                }));
            }
        }
    }
    if let Some((tag, _)) = regional {
        rules.push(json!({
            "rule_set": [tag],
            "action": "route",
            "outbound": "direct"
        }));
    }
    if spec.regional_bypass == RegionalBypass::Russia {
        rules.push(json!({
            "domain_suffix": ["ru", "su", "xn--p1ai"],
            "action": "route",
            "outbound": "direct"
        }));
    }
    if adblock.is_some() {
        rules.push(json!({ "rule_set": ["vsp-adblock"], "action": "reject" }));
    }
    if spec.quic_compatibility && spec.mode != TunnelMode::Warp {
        rules.push(json!({
            "network": ["udp"],
            "port": [443],
            "protocol": ["quic"],
            "action": "reject"
        }));
    }
    let mut route = Map::new();
    if !rules.is_empty() {
        route.insert("rules".into(), json!(rules));
    }
    let mut rule_sets = Vec::<Value>::new();
    if let Some(path) = adblock {
        rule_sets.push(json!({
            "tag": "vsp-adblock",
            "type": "local",
            "format": "binary",
            "path": path.trim()
        }));
    }
    if let Some((tag, path)) = regional {
        rule_sets.push(json!({
            "tag": tag,
            "type": "local",
            "format": "binary",
            "path": path
        }));
    }
    if !rule_sets.is_empty() {
        route.insert("rule_set".into(), json!(rule_sets));
    }
    if spec.profile == InboundProfile::Android || spec.transport == TransportMode::Tun {
        route.insert("auto_detect_interface".into(), json!(true));
    }
    route.insert("final".into(), Value::String(route_tag.clone()));

    let mut root = Map::new();
    root.insert("log".into(), json!({"level": "warn", "timestamp": true}));
    root.insert(
        "dns".into(),
        dns_config(
            &route_tag,
            adblock.is_some(),
            &blocked_packages,
            &blocked_processes,
            spec.regional_bypass
                .direct_dns_server()
                .map(|dns| (spec.regional_bypass.rule_set_tag(), dns)),
        ),
    );
    root.insert("inbounds".into(), json!(inbounds));
    if !outbounds.iter().any(|outbound| outbound["tag"] == "direct") {
        outbounds.push(json!({
            "type": "direct",
            "tag": "direct",
            "domain_resolver": "bootstrap",
            "connect_timeout": "2s",
            "tcp_fast_open": false
        }));
    }
    root.insert("outbounds".into(), json!(outbounds));
    root.insert("endpoints".into(), json!(endpoints));
    root.insert("route".into(), Value::Object(route));
    root.insert(
        "experimental".into(),
        json!({
            "clash_api": {
                "external_controller": format!("127.0.0.1:{}", spec.clash_port),
                "secret": spec.clash_secret,
                "default_mode": "rule"
            }
        }),
    );

    Ok(BuiltConfig {
        json: Value::Object(root),
        route_tag,
        protocol_label: protocol_tag,
        used_warp,
        heal_ports: Vec::new(),
    })
}

fn split_process_lists(entries: &[String]) -> (Vec<String>, Vec<String>) {
    let mut paths = Vec::<String>::new();
    let mut names = vec!["sing-box.exe".to_string(), "vesper.exe".to_string()];
    for entry in entries {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.contains('\\') || trimmed.contains('/') {
            paths.push(trimmed.to_string());
        } else {
            names.push(trimmed.to_string());
        }
    }
    dedupe(&mut paths);
    dedupe(&mut names);
    (paths, names)
}

fn dedupe(values: &mut Vec<String>) {
    let mut seen = std::collections::BTreeSet::<String>::new();
    values.retain(|value| seen.insert(value.to_ascii_lowercase()));
}

fn dns_config(
    route_tag: &str,
    adblock: bool,
    blocked_packages: &[String],
    blocked_processes: &[String],
    regional: Option<(Option<&str>, &str)>,
) -> Value {
    let bootstrap = json!({
        "type": "local",
        "tag": "bootstrap"
    });
    let mut servers = vec![
        json!({
            "type": "https",
            "tag": "doh",
            "server": "1.1.1.1",
            "path": "/dns-query",
            "domain_resolver": "bootstrap",
            "detour": route_tag,
            "connect_timeout": "3s",
            "tls": {
                "enabled": true,
                "server_name": "cloudflare-dns.com"
            }
        }),
        json!({
            "type": "https",
            "tag": "doh-fallback",
            "server": "8.8.8.8",
            "path": "/dns-query",
            "domain_resolver": "bootstrap",
            "detour": route_tag,
            "connect_timeout": "3s",
            "tls": {
                "enabled": true,
                "server_name": "dns.google"
            }
        }),
    ];
    let mut dns_rules = Vec::<Value>::new();
    if !blocked_packages.is_empty() {
        dns_rules.push(json!({
            "package_name": blocked_packages,
            "action": "reject"
        }));
    }
    if !blocked_processes.is_empty() {
        dns_rules.push(json!({
            "process_path": blocked_processes,
            "action": "reject"
        }));
    }
    if adblock {
        dns_rules.push(json!({ "rule_set": ["vsp-adblock"], "action": "reject" }));
    }
    if let Some((tag, server)) = regional {
        servers.push(json!({
            "type": "udp",
            "tag": "direct-regional",
            "server": server,
            "detour": "direct"
        }));
        if let Some(tag) = tag {
            dns_rules.push(json!({
                "rule_set": [tag],
                "action": "route",
                "server": "direct-regional",
                "strategy": "ipv4_only"
            }));
        }
        if server == "77.88.8.8" {
            dns_rules.push(json!({
                "domain_suffix": ["ru", "su", "xn--p1ai"],
                "action": "route",
                "server": "direct-regional",
                "strategy": "ipv4_only"
            }));
        }
    }
    servers.push(bootstrap);
    let mut dns = json!({
        "servers": servers,
        "final": "doh",
        "strategy": "ipv4_only",
        "timeout": "6s"
    });
    if !dns_rules.is_empty() {
        dns["rules"] = json!(dns_rules);
    }
    dns
}

fn warp_endpoint(
    device: &WarpDevice,
    endpoint: &WarpEndpoint,
    detour: Option<String>,
) -> Result<Value, ConfigError> {
    warp_endpoint_with_tag(device, endpoint, detour, "warp")
}

fn warp_endpoint_with_tag(
    device: &WarpDevice,
    endpoint: &WarpEndpoint,
    detour: Option<String>,
    tag: &str,
) -> Result<Value, ConfigError> {
    if device.private_key.is_empty()
        || device.assigned_ipv4.is_empty()
        || device.assigned_ipv6.is_empty()
    {
        return Err(ConfigError::Invalid(
            "WARP credentials are incomplete".into(),
        ));
    }
    let mut value = json!({
        "type": "wireguard",
        "tag": tag,
        "system": false,
        "mtu": 1280,
        "workers": 0,
        "address": [
            format!("{}/32", device.assigned_ipv4),
            format!("{}/128", device.assigned_ipv6)
        ],
        "private_key": device.private_key,
        "domain_resolver": "bootstrap",
        "peers": [{
            "address": endpoint.host,
            "port": endpoint.port,
            "public_key": device.peer_public_key,
            "reserved": device.reserved,
            "persistent_keepalive_interval": 25,
            "allowed_ips": ["0.0.0.0/0", "::/0"]
        }]
    });
    if let Some(detour) = detour {
        if let Value::Object(map) = &mut value {
            map.insert("detour".into(), json!(detour));
        }
    }
    Ok(value)
}

struct CompiledNode {
    outbounds: Vec<Value>,
    endpoints: Vec<Value>,
}

fn compile_node(
    node: &EndpointNode,
    detour: Option<String>,
    masque_capable: bool,
    tag: &str,
    record_fragment: bool,
) -> Result<CompiledNode, ConfigError> {
    if node.config.insecure == Some(true) {
        return Err(ConfigError::Invalid(
            "insecure TLS nodes are rejected by the zero-MITM gate".into(),
        ));
    }
    match node.protocol {
        ProtocolKind::Wireguard => Ok(CompiledNode {
            outbounds: vec![],
            endpoints: vec![wireguard_node_endpoint(node, detour, tag)?],
        }),
        ProtocolKind::OpenvpnVpngate => Ok(CompiledNode {
            outbounds: vec![],
            endpoints: vec![openvpn_node_endpoint(node, detour, tag)?],
        }),
        ProtocolKind::Masque => {
            if !masque_capable {
                return Err(ConfigError::Unsupported(
                    "MASQUE nodes require sing-box 1.15+".into(),
                ));
            }
            Ok(CompiledNode {
                outbounds: vec![],
                endpoints: vec![masque_node_endpoint(node, detour, tag)?],
            })
        }
        _ => Ok(CompiledNode {
            outbounds: vec![outbound_node(node, detour, tag, record_fragment)?],
            endpoints: vec![],
        }),
    }
}

fn add_dial_options(proxy: &mut Map<String, Value>, detour: Option<String>, tag: &str) {
    proxy.insert("tag".into(), json!(tag));
    proxy.insert("domain_resolver".into(), json!("bootstrap"));
    proxy.insert("connect_timeout".into(), json!("2s"));
    proxy.insert("tcp_fast_open".into(), json!(false));
    if let Some(detour) = detour {
        proxy.insert("detour".into(), json!(detour));
    }
}

fn outbound_node(
    node: &EndpointNode,
    detour: Option<String>,
    tag: &str,
    record_fragment: bool,
) -> Result<Value, ConfigError> {
    let config = &node.config;
    let fragment = record_fragment
        && matches!(
            node.protocol,
            ProtocolKind::VlessReality | ProtocolKind::Trojan
        );
    let mut proxy = Map::new();
    match node.protocol {
        ProtocolKind::VlessReality => {
            proxy.insert("type".into(), json!("vless"));
            proxy.insert("server".into(), json!(node.host));
            proxy.insert("server_port".into(), json!(node.port));
            proxy.insert(
                "uuid".into(),
                json!(config
                    .uuid
                    .clone()
                    .ok_or_else(|| ConfigError::Invalid("VLESS UUID missing".into()))?),
            );
            if let Some(flow) = config.flow.as_ref().filter(|value| !value.is_empty()) {
                proxy.insert("flow".into(), json!(flow));
            }
            if let Some(public_key) = config.reality_public_key.as_ref() {
                let mut tls = tls_value(config, &node.host, true, None, fragment);
                if let Value::Object(map) = &mut tls {
                    map.insert(
                        "reality".into(),
                        json!({
                            "enabled": true,
                            "public_key": public_key,
                            "short_id": config.reality_short_id.clone().unwrap_or_default()
                        }),
                    );
                }
                proxy.insert("tls".into(), tls);
            } else if config.tls.unwrap_or(false) || config.sni.is_some() {
                proxy.insert(
                    "tls".into(),
                    tls_value(config, &node.host, true, None, fragment),
                );
            }
            attach_transport(&mut proxy, config)?;
        }
        ProtocolKind::Hysteria2 => {
            proxy.insert("type".into(), json!("hysteria2"));
            proxy.insert("server".into(), json!(node.host));
            proxy.insert("server_port".into(), json!(node.port));
            proxy.insert(
                "password".into(),
                json!(config
                    .password
                    .clone()
                    .ok_or_else(|| ConfigError::Invalid("Hysteria 2 password missing".into()))?),
            );
            if let Some(obfs) = config.obfs.as_ref().filter(|value| !value.is_empty()) {
                proxy.insert(
                    "obfs".into(),
                    json!({
                        "type": obfs,
                        "password": config.obfs_password.clone().ok_or_else(|| {
                            ConfigError::Invalid("Hysteria 2 obfs password missing".into())
                        })?
                    }),
                );
            }
            if let Some(up) = config.up_mbps {
                proxy.insert("up_mbps".into(), json!(up));
            }
            if let Some(down) = config.down_mbps {
                proxy.insert("down_mbps".into(), json!(down));
            }
            proxy.insert(
                "tls".into(),
                tls_value(config, &node.host, false, None, false),
            );
        }
        ProtocolKind::Tuic => {
            proxy.insert("type".into(), json!("tuic"));
            proxy.insert("server".into(), json!(node.host));
            proxy.insert("server_port".into(), json!(node.port));
            proxy.insert(
                "uuid".into(),
                json!(config
                    .uuid
                    .clone()
                    .ok_or_else(|| ConfigError::Invalid("TUIC UUID missing".into()))?),
            );
            proxy.insert(
                "password".into(),
                json!(config
                    .password
                    .clone()
                    .ok_or_else(|| ConfigError::Invalid("TUIC password missing".into()))?),
            );
            proxy.insert(
                "congestion_control".into(),
                json!(config
                    .congestion_control
                    .clone()
                    .unwrap_or_else(|| "bbr".into())),
            );
            proxy.insert(
                "tls".into(),
                tls_value(config, &node.host, false, Some(&["h3"]), false),
            );
        }
        ProtocolKind::Trojan => {
            proxy.insert("type".into(), json!("trojan"));
            proxy.insert("server".into(), json!(node.host));
            proxy.insert("server_port".into(), json!(node.port));
            proxy.insert(
                "password".into(),
                json!(config
                    .password
                    .clone()
                    .ok_or_else(|| ConfigError::Invalid("Trojan password missing".into()))?),
            );
            proxy.insert(
                "tls".into(),
                tls_value(config, &node.host, true, None, fragment),
            );
            attach_transport(&mut proxy, config)?;
        }
        ProtocolKind::Shadowsocks => {
            proxy.insert("type".into(), json!("shadowsocks"));
            proxy.insert("server".into(), json!(node.host));
            proxy.insert("server_port".into(), json!(node.port));
            proxy.insert(
                "method".into(),
                json!(config
                    .method
                    .clone()
                    .ok_or_else(|| ConfigError::Invalid("Shadowsocks method missing".into()))?),
            );
            proxy.insert(
                "password".into(),
                json!(config
                    .password
                    .clone()
                    .ok_or_else(|| ConfigError::Invalid("Shadowsocks password missing".into()))?),
            );
            if let Some(plugin) = config.plugin.as_ref().filter(|value| !value.is_empty()) {
                proxy.insert("plugin".into(), json!(plugin));
                if let Some(opts) = config
                    .plugin_opts
                    .as_ref()
                    .filter(|value| !value.is_empty())
                {
                    proxy.insert("plugin_opts".into(), json!(opts));
                }
            }
        }
        _ => {
            return Err(ConfigError::Unsupported(
                "node protocol is not an outbound protocol".into(),
            ))
        }
    }
    add_dial_options(&mut proxy, detour, tag);
    Ok(Value::Object(proxy))
}

pub fn compile_diag_outbound(
    node: &EndpointNode,
    tag: &str,
    record_fragment: bool,
) -> Result<Value, ConfigError> {
    outbound_node(node, None, tag, record_fragment)
}

pub fn compile_diag_warp_endpoint(
    device: &WarpDevice,
    endpoint: &WarpEndpoint,
) -> Result<Value, ConfigError> {
    warp_endpoint(device, endpoint, Some("direct".into()))
}

fn wireguard_node_endpoint(
    node: &EndpointNode,
    detour: Option<String>,
    tag: &str,
) -> Result<Value, ConfigError> {
    let config = &node.config;
    let private_key = config
        .wireguard_private_key
        .clone()
        .ok_or_else(|| ConfigError::Invalid("WireGuard private key missing".into()))?;
    let peer_public_key = config
        .wireguard_peer_public_key
        .clone()
        .ok_or_else(|| ConfigError::Invalid("WireGuard peer key missing".into()))?;
    let address = config
        .wireguard_address
        .clone()
        .unwrap_or_else(|| "172.16.0.2/32".into());
    let mut peer = Map::new();
    peer.insert("address".into(), json!(node.host));
    peer.insert("port".into(), json!(node.port));
    peer.insert("public_key".into(), json!(peer_public_key));
    peer.insert("allowed_ips".into(), json!(["0.0.0.0/0", "::/0"]));
    if let Some(preshared) = config
        .wireguard_preshared_key
        .clone()
        .filter(|value| !value.is_empty())
    {
        peer.insert("pre_shared_key".into(), json!(preshared));
    }
    let mut endpoint = Map::new();
    endpoint.insert("type".into(), json!("wireguard"));
    endpoint.insert("system".into(), json!(false));
    endpoint.insert("workers".into(), json!(0));
    endpoint.insert(
        "address".into(),
        json!(address.split(',').map(str::trim).collect::<Vec<_>>()),
    );
    endpoint.insert("private_key".into(), json!(private_key));
    endpoint.insert("peers".into(), json!([Value::Object(peer)]));
    endpoint.insert("domain_resolver".into(), json!("bootstrap"));
    if let Some(mtu) = config.wireguard_mtu {
        endpoint.insert("mtu".into(), json!(mtu));
    }
    endpoint.insert("tag".into(), json!(tag));
    if let Some(detour) = detour {
        endpoint.insert("detour".into(), json!(detour));
    }
    Ok(Value::Object(endpoint))
}

fn openvpn_node_endpoint(
    node: &EndpointNode,
    detour: Option<String>,
    tag: &str,
) -> Result<Value, ConfigError> {
    let config = &node.config;
    let encoded = config
        .openvpn_config_b64
        .as_ref()
        .ok_or_else(|| ConfigError::Invalid("OpenVPN config missing".into()))?;
    let bytes = decode_base64_flexible(encoded)
        .ok_or_else(|| ConfigError::Invalid("OpenVPN config is not base64".into()))?;
    let text = String::from_utf8_lossy(&bytes);
    let ca = extract_block(&text, "ca")
        .ok_or_else(|| ConfigError::Invalid("OpenVPN CA missing".into()))?;
    let cert = extract_block(&text, "cert")
        .ok_or_else(|| ConfigError::Invalid("OpenVPN client cert missing".into()))?;
    let key = extract_block(&text, "key")
        .ok_or_else(|| ConfigError::Invalid("OpenVPN client key missing".into()))?;
    let network = config
        .openvpn_proto
        .clone()
        .filter(|value| value == "tcp" || value == "udp")
        .unwrap_or_else(|| "udp".into());
    let cipher = directive(&text, "data-ciphers")
        .or_else(|| directive(&text, "cipher"))
        .unwrap_or_else(|| "AES-128-CBC".into());
    let auth = directive(&text, "auth").unwrap_or_else(|| "SHA1".into());
    let mut endpoint = Map::new();
    endpoint.insert("type".into(), json!("openvpn-client"));
    endpoint.insert("tag".into(), json!(tag));
    endpoint.insert("mode".into(), json!("tls"));
    endpoint.insert("server".into(), json!(node.host));
    endpoint.insert("server_port".into(), json!(node.port));
    endpoint.insert("network".into(), json!(network));
    endpoint.insert("username".into(), json!("vpn"));
    endpoint.insert("password".into(), json!("vpn"));
    endpoint.insert(
        "tls".into(),
        json!({
            "certificate": [ca],
            "client_certificate": [cert],
            "client_key": [key]
        }),
    );
    endpoint.insert("data_ciphers".into(), json!([cipher]));
    endpoint.insert("data_ciphers_fallback".into(), json!(cipher));
    endpoint.insert("auth".into(), json!(auth));
    endpoint.insert("route_no_pull".into(), json!(true));
    endpoint.insert("system".into(), json!(false));
    endpoint.insert("domain_resolver".into(), json!("bootstrap"));
    if text
        .lines()
        .any(|line| line.trim() == "comp-lzo" || line.trim() == "comp-lzo yes")
    {
        endpoint.insert("compression_lzo".into(), json!("yes"));
        endpoint.insert("allow_compression".into(), json!("yes"));
    } else if text.lines().any(|line| line.trim() == "comp-lzo adaptive") {
        endpoint.insert("compression_lzo".into(), json!("adaptive"));
        endpoint.insert("allow_compression".into(), json!("yes"));
    }
    if let Some(detour) = detour {
        endpoint.insert("detour".into(), json!(detour));
    }
    Ok(Value::Object(endpoint))
}

fn masque_node_endpoint(
    node: &EndpointNode,
    detour: Option<String>,
    tag: &str,
) -> Result<Value, ConfigError> {
    let config = &node.config;
    let mut endpoint = Map::new();
    endpoint.insert("type".into(), json!("masque-client"));
    endpoint.insert("tag".into(), json!(tag));
    endpoint.insert("server".into(), json!(node.host));
    endpoint.insert("server_port".into(), json!(node.port));
    if let Some(username) = config.username.as_ref().filter(|value| !value.is_empty()) {
        endpoint.insert("username".into(), json!(username));
    }
    if let Some(password) = config.password.as_ref().filter(|value| !value.is_empty()) {
        endpoint.insert("password".into(), json!(password));
    }
    endpoint.insert(
        "tls".into(),
        tls_value(config, &node.host, false, Some(&["h3"]), false),
    );
    endpoint.insert("version".into(), json!(3));
    endpoint.insert("system".into(), json!(false));
    endpoint.insert("domain_resolver".into(), json!("bootstrap"));
    if let Some(detour) = detour {
        endpoint.insert("detour".into(), json!(detour));
    }
    Ok(Value::Object(endpoint))
}

fn tls_value(
    config: &NodeConfig,
    host: &str,
    utls: bool,
    default_alpn: Option<&[&str]>,
    fragment: bool,
) -> Value {
    let mut tls = Map::new();
    tls.insert("enabled".into(), json!(true));
    tls.insert(
        "server_name".into(),
        json!(config
            .sni
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| host.to_string())),
    );
    if fragment {
        tls.insert("record_fragment".into(), json!(true));
    }
    let alpn: Vec<&str> = if config.alpn.is_empty() {
        default_alpn
            .map(|values| values.to_vec())
            .unwrap_or_default()
    } else {
        config.alpn.iter().map(String::as_str).collect()
    };
    if !alpn.is_empty() {
        tls.insert("alpn".into(), json!(alpn));
    }
    if utls {
        tls.insert(
            "utls".into(),
            json!({
                "enabled": true,
                "fingerprint": config
                    .fingerprint
                    .clone()
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| "chrome".into())
            }),
        );
    }
    Value::Object(tls)
}

fn attach_transport(
    proxy: &mut Map<String, Value>,
    config: &NodeConfig,
) -> Result<(), ConfigError> {
    match config.network.as_deref() {
        Some("ws") => {
            let mut transport = Map::new();
            transport.insert("type".into(), json!("ws"));
            transport.insert(
                "path".into(),
                json!(config.path.clone().unwrap_or_else(|| "/".into())),
            );
            if let Some(host) = config
                .host_header
                .clone()
                .or_else(|| config.sni.clone())
                .filter(|value| !value.is_empty())
            {
                transport.insert("headers".into(), json!({"Host": host}));
            }
            proxy.insert("transport".into(), Value::Object(transport));
        }
        Some("grpc") => {
            let service_name = config.service_name.clone().ok_or_else(|| {
                ConfigError::Invalid("gRPC transport is missing service_name".into())
            })?;
            proxy.insert(
                "transport".into(),
                json!({"type": "grpc", "service_name": service_name}),
            );
        }
        Some("httpupgrade") => {
            let mut transport = Map::new();
            transport.insert("type".into(), json!("httpupgrade"));
            transport.insert(
                "path".into(),
                json!(config.path.clone().unwrap_or_else(|| "/".into())),
            );
            if let Some(host) = config
                .host_header
                .clone()
                .or_else(|| config.sni.clone())
                .filter(|value| !value.is_empty())
            {
                transport.insert("host".into(), json!(host));
            }
            proxy.insert("transport".into(), Value::Object(transport));
        }
        Some("http") => {
            let mut transport = Map::new();
            transport.insert("type".into(), json!("http"));
            if let Some(path) = &config.path {
                transport.insert("path".into(), json!(path));
            }
            if let Some(host) = config
                .host_header
                .clone()
                .or_else(|| config.sni.clone())
                .filter(|value| !value.is_empty())
            {
                transport.insert("host".into(), json!([host]));
            }
            proxy.insert("transport".into(), Value::Object(transport));
        }
        _ => {}
    }
    Ok(())
}

fn extract_block<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&close)? + start;
    Some(text[start..end].trim())
}

fn directive(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let line = line.trim();
        line.strip_prefix(name)
            .filter(|rest| rest.starts_with(char::is_whitespace))
            .map(|rest| rest.trim().to_string())
            .filter(|value| !value.is_empty())
    })
}

fn decode_base64_flexible(raw: &str) -> Option<Vec<u8>> {
    let cleaned: String = raw
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    for engine in [
        &base64::engine::general_purpose::STANDARD,
        &base64::engine::general_purpose::STANDARD_NO_PAD,
        &base64::engine::general_purpose::URL_SAFE,
        &base64::engine::general_purpose::URL_SAFE_NO_PAD,
    ] {
        if let Ok(bytes) = engine.decode(cleaned.as_bytes()) {
            if !bytes.is_empty() {
                return Some(bytes);
            }
        }
    }
    None
}

pub fn protocol_label(protocol: &ProtocolKind) -> &'static str {
    match protocol {
        ProtocolKind::Masque => "MASQUE",
        ProtocolKind::Wireguard => "WIREGUARD",
        ProtocolKind::VlessReality => "VLESS-REALITY",
        ProtocolKind::Hysteria2 => "HYSTERIA2",
        ProtocolKind::Tuic => "TUIC",
        ProtocolKind::Shadowsocks => "SHADOWSOCKS",
        ProtocolKind::Trojan => "TROJAN",
        ProtocolKind::OpenvpnVpngate => "OPENVPN",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{LocationTier, MANIFEST_SCHEMA_VERSION};
    use std::path::PathBuf;
    use std::process::Command;

    fn sample_warp() -> (WarpDevice, WarpEndpoint) {
        let device = WarpDevice {
            device_id: "device".into(),
            access_token: "token".into(),
            private_key: "GIFh0Yi45wHxfOJCSXGRzHWWv/YmdOgf8pWiROeM13Q=".into(),
            public_key: "aGVsbG8=".into(),
            client_id: "meE4".into(),
            reserved: vec![0x99, 0xe1, 0x38],
            assigned_ipv4: "172.16.0.2".into(),
            assigned_ipv6: "2606:4700:110:86f6:370d:f508:a466:8224".into(),
            peer_public_key: "bmXOC+F1FxEMF9dyiK2H5/1SUtzH0JuVo51h2wPfgyo=".into(),
            endpoint_host: "engage.cloudflareclient.com".into(),
            endpoint_v4: "162.159.192.10".into(),
            endpoint_v6: "2606:4700:d0::a29f:c00a".into(),
            ports: vec![2408, 500],
            preferred_port: None,
            ecdsa_private_pkcs8_b64: "cGxhY2Vob2xkZXI=".into(),
            ecdsa_public_sec1_b64: "cGxhY2Vob2xkZXI=".into(),
            registered_at: 1_900_000_000,
        };
        (
            device,
            WarpEndpoint {
                host: "162.159.192.10".into(),
                port: 2408,
            },
        )
    }

    fn node(protocol: ProtocolKind, config: NodeConfig) -> EndpointNode {
        EndpointNode {
            id: "node-id".into(),
            host: "edge.example.com".into(),
            port: 443,
            protocol,
            display_name: "Germany · Frankfurt · Test".into(),
            credential_hash: "a".repeat(64),
            latency_ms: 100,
            ci_latency_ms: 100,
            median_rtt_ms: 100,
            jitter_ms: 5,
            uptime_ratio: 0.9,
            packet_stability: 0.9,
            quality_score: 0.9,
            throughput_kbps: 0,
            stealth_capable: true,
            exit_ip: "203.0.113.7".into(),
            verified_at: 1_900_000_000,
            config,
            transport: String::new(),
            asn_group: String::new(),
            tspu_throttled_asn: false,
        }
    }

    fn spec(
        mode: TunnelMode,
        node: Option<EndpointNode>,
        warp: Option<(WarpDevice, WarpEndpoint)>,
        transport: TransportMode,
    ) -> BuildSpec {
        BuildSpec {
            mode,
            transport,
            profile: InboundProfile::Desktop,
            node,
            warp,
            mixed_port: 2080,
            clash_port: 2081,
            clash_secret: "a".repeat(64),
            masque_capable: false,
            adblock_rule_set: None,
            quic_compatibility: true,
            direct_processes: Vec::new(),
            tun_stack: None,
            tun_mtu: None,
            stealth: false,
            regional_bypass: RegionalBypass::Off,
            regional_rule_set: None,
            blocked_packages: Vec::new(),
            blocked_processes: Vec::new(),
        }
    }

    #[test]
    fn group_build_links_candidates_through_one_selector() {
        let first = node(
            ProtocolKind::Shadowsocks,
            NodeConfig {
                method: Some("aes-256-gcm".into()),
                password: Some("pw".into()),
                ..NodeConfig::default()
            },
        );
        let second = node(
            ProtocolKind::Trojan,
            NodeConfig {
                password: Some("pw".into()),
                tls: Some(true),
                ..NodeConfig::default()
            },
        );
        let mut group_spec = spec(TunnelMode::Global, None, None, TransportMode::Tun);
        group_spec.profile = InboundProfile::Android;
        let built = build_group(&group_spec, &[first, second]).unwrap();
        let outbounds = built.json["outbounds"].as_array().unwrap();
        let selector = outbounds
            .iter()
            .find(|value| value["type"] == "selector")
            .expect("selector outbound");
        assert_eq!(selector["tag"], "active");
        assert_eq!(selector["interrupt_exist_connections"], true);
        let members = selector["outbounds"].as_array().unwrap();
        assert_eq!(members.len(), 2);
        assert_eq!(members[0], "node-0");
        assert_eq!(members[1], "node-1");
        for value in outbounds.iter().filter(|value| value["type"] != "selector") {
            if value["type"] == "direct" {
                continue;
            }
            assert_eq!(value["connect_timeout"], "2s");
            assert_eq!(value["tcp_fast_open"], false);
        }
        assert_eq!(built.json["route"]["final"], "active");
        assert_eq!(built.json["dns"]["servers"][0]["detour"], "active");
        assert_eq!(built.json["dns"]["strategy"], "ipv4_only");
    }

    #[test]
    fn build_is_deterministic_and_three_modes_have_the_right_shape() {
        let (device, endpoint) = sample_warp();
        let vless = node(
            ProtocolKind::VlessReality,
            NodeConfig {
                uuid: Some("7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90".into()),
                tls: Some(true),
                sni: Some("www.example.com".into()),
                reality_public_key: Some("PUB".into()),
                reality_short_id: Some("ab12".into()),
                ..NodeConfig::default()
            },
        );

        let warp = build(&spec(
            TunnelMode::Warp,
            None,
            Some((device.clone(), endpoint.clone())),
            TransportMode::Proxy,
        ))
        .unwrap();
        assert_eq!(warp.route_tag, "warp");
        assert_eq!(warp.json["endpoints"][0]["type"], "wireguard");
        assert_eq!(warp.json["route"]["final"], "warp");
        assert_eq!(
            warp.json["experimental"]["clash_api"]["secret"],
            "a".repeat(64)
        );

        let global = build(&spec(
            TunnelMode::Global,
            Some(vless.clone()),
            None,
            TransportMode::Proxy,
        ))
        .unwrap();
        assert_eq!(global.route_tag, "proxy");
        assert_eq!(global.json["outbounds"][0]["type"], "vless");
        assert_eq!(global.json["outbounds"][0]["connect_timeout"], "2s");
        assert_eq!(global.json["outbounds"][0]["tcp_fast_open"], false);

        let double = build(&spec(
            TunnelMode::DoubleHop,
            Some(vless),
            Some((device.clone(), endpoint.clone())),
            TransportMode::Proxy,
        ))
        .unwrap();
        assert_eq!(double.json["endpoints"][0]["tag"], "warp");
        assert_eq!(double.json["outbounds"][0]["detour"], "warp");
        assert_eq!(double.json["route"]["final"], "proxy");

        let again = build(&spec(
            TunnelMode::DoubleHop,
            Some(node(
                ProtocolKind::VlessReality,
                NodeConfig {
                    uuid: Some("7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90".into()),
                    tls: Some(true),
                    sni: Some("www.example.com".into()),
                    reality_public_key: Some("PUB".into()),
                    reality_short_id: Some("ab12".into()),
                    ..NodeConfig::default()
                },
            )),
            Some((device, endpoint)),
            TransportMode::Proxy,
        ))
        .unwrap();
        assert_eq!(double.json, again.json);
    }

    #[test]
    fn tun_transport_adds_tun_and_dns_hijack() {
        let (device, endpoint) = sample_warp();
        let built = build(&spec(
            TunnelMode::Warp,
            None,
            Some((device, endpoint)),
            TransportMode::Tun,
        ))
        .unwrap();
        let inbounds = built.json["inbounds"].as_array().unwrap();
        assert!(inbounds.iter().any(|inbound| inbound["type"] == "tun"));
        assert_eq!(built.json["route"]["rules"][0]["action"], "sniff");
        assert_eq!(built.json["route"]["rules"][1]["action"], "hijack-dns");
        assert_eq!(built.json["inbounds"][1]["mtu"], 1280);
        if cfg!(any(windows, target_os = "linux")) {
            assert_eq!(built.json["inbounds"][1]["stack"], "system");
        }

        let vless = node(
            ProtocolKind::VlessReality,
            NodeConfig {
                uuid: Some("7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90".into()),
                tls: Some(true),
                sni: Some("www.example.com".into()),
                reality_public_key: Some("PUB".into()),
                reality_short_id: Some("ab12".into()),
                ..NodeConfig::default()
            },
        );
        let global_tun = build(&spec(
            TunnelMode::Global,
            Some(vless),
            None,
            TransportMode::Tun,
        ))
        .unwrap();
        assert_eq!(
            global_tun.json["inbounds"][1]["mtu"],
            if cfg!(windows) { 1400 } else { 1420 }
        );
    }

    #[test]
    fn android_tun_profile_is_exclusive_and_passes_real_check() {
        let (device, endpoint) = sample_warp();
        let srs =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../app/assets/shield/adblock.srs");
        assert!(srs.is_file(), "bundled ad-block ruleset is missing");
        let mut spec = spec(
            TunnelMode::Warp,
            None,
            Some((device, endpoint)),
            TransportMode::Tun,
        );
        spec.profile = InboundProfile::Android;
        spec.adblock_rule_set = Some(srs.display().to_string());
        let built = build(&spec).unwrap();
        let inbounds = built.json["inbounds"].as_array().unwrap();
        assert_eq!(inbounds.len(), 1);
        assert_eq!(inbounds[0]["type"], "tun");
        assert_eq!(inbounds[0]["stack"], "system");
        assert_eq!(inbounds[0]["address"].as_array().unwrap().len(), 1);
        assert_eq!(inbounds[0]["address"][0], "172.19.0.1/30");
        assert_eq!(inbounds[0]["mtu"], 1280);
        assert_eq!(built.json["dns"]["strategy"], "ipv4_only");
        assert_eq!(built.json["dns"]["servers"][1]["tag"], "doh-fallback");
        assert_eq!(built.json["dns"]["servers"][0]["connect_timeout"], "3s");
        assert_eq!(built.json["route"]["auto_detect_interface"], true);
        assert_eq!(built.json["route"]["rule_set"][0]["tag"], "vsp-adblock");
        assert_eq!(built.json["dns"]["rules"][0]["action"], "reject");
        run_check(&built.json);

        let mut proxy = spec.clone();
        proxy.transport = TransportMode::Proxy;
        assert!(build(&proxy).is_err());
    }

    #[test]
    fn public_proxies_reject_quic_unless_disabled() {
        let ss = node(
            ProtocolKind::Shadowsocks,
            NodeConfig {
                method: Some("aes-256-gcm".into()),
                password: Some("secret".into()),
                ..NodeConfig::default()
            },
        );
        let mut proxy_spec = spec(TunnelMode::Global, Some(ss), None, TransportMode::Tun);
        proxy_spec.profile = InboundProfile::Android;
        let built = build(&proxy_spec).unwrap();
        assert!(built.json["route"]["rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|rule| rule["protocol"] == json!(["quic"]) && rule["port"] == json!([443])));
        assert_eq!(built.json["dns"]["strategy"], "ipv4_only");

        proxy_spec.quic_compatibility = false;
        let built = build(&proxy_spec).unwrap();
        assert!(!built.json["route"]["rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|rule| rule["protocol"] == json!(["quic"])));

        let (device, endpoint) = sample_warp();
        let warp = build(&spec(
            TunnelMode::Warp,
            None,
            Some((device, endpoint)),
            TransportMode::Tun,
        ))
        .unwrap();
        assert!(!warp.json["route"]["rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|rule| rule["protocol"] == json!(["quic"])));
    }

    #[test]
    fn modes_require_their_inputs() {
        assert!(build(&spec(TunnelMode::Global, None, None, TransportMode::Proxy)).is_err());
        assert!(build(&spec(
            TunnelMode::DoubleHop,
            None,
            None,
            TransportMode::Proxy
        ))
        .is_err());
        assert!(build(&spec(TunnelMode::Warp, None, None, TransportMode::Proxy)).is_err());
    }

    #[test]
    fn clash_secret_must_be_strong() {
        let (device, endpoint) = sample_warp();
        let mut bad = spec(
            TunnelMode::Warp,
            None,
            Some((device, endpoint)),
            TransportMode::Proxy,
        );
        bad.clash_secret = "short".into();
        assert!(build(&bad).is_err());
    }

    fn engine() -> Option<PathBuf> {
        std::env::var("VESPER_SING_BOX_BIN")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                if !cfg!(windows) {
                    return None;
                }
                let candidate = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../app/tool/vendor/windows-amd64/sing-box.exe");
                candidate.exists().then_some(candidate)
            })
    }

    fn run_check(config: &Value) {
        let Some(engine) = engine() else {
            eprintln!("skipping sing-box check: engine binary not available");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(&path, serde_json::to_vec_pretty(config).unwrap()).unwrap();
        let output = Command::new(engine)
            .arg("check")
            .arg("-c")
            .arg(&path)
            .output()
            .expect("run sing-box check");
        assert!(
            output.status.success(),
            "sing-box check failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn group_heal_inbounds_pin_each_outbound_and_pass_real_check() {
        let mut nodes = Vec::new();
        for i in 0..3 {
            let mut n = node(
                ProtocolKind::VlessReality,
                NodeConfig {
                    uuid: Some("7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90".into()),
                    tls: Some(true),
                    sni: Some("www.example.com".into()),
                    reality_public_key: Some("A".repeat(43)),
                    reality_short_id: Some("ab12".into()),
                    ..NodeConfig::default()
                },
            );
            n.host = format!("relay-{i}.example.com");
            nodes.push(n);
        }
        let built = build_group(
            &spec(TunnelMode::Global, None, None, TransportMode::Proxy),
            &nodes,
        )
        .unwrap();
        assert_eq!(built.heal_ports.len(), 3);
        let ports: std::collections::HashSet<u16> =
            built.heal_ports.iter().map(|(_, p)| *p).collect();
        assert_eq!(ports.len(), 3);
        let inbounds = built.json["inbounds"].as_array().unwrap();
        for (idx, (slot, _)) in built.heal_ports.iter().enumerate() {
            assert_eq!(slot, &format!("node-{idx}"));
            let expected_in = format!("heal-in-{idx}");
            assert!(inbounds
                .iter()
                .any(|ib| ib["tag"] == expected_in.as_str() && ib["type"] == "mixed"));
        }
        let rules = built.json["route"]["rules"].as_array().unwrap();
        for (idx, rule) in rules.iter().take(3).enumerate() {
            assert_eq!(rule["inbound"][0], format!("heal-in-{idx}"));
            assert_eq!(rule["outbound"], format!("node-{idx}"));
        }
        run_check(&built.json);
    }

    #[test]
    fn all_three_modes_pass_sing_box_check() {
        let (device, endpoint) = sample_warp();
        let warp = build(&spec(
            TunnelMode::Warp,
            None,
            Some((device.clone(), endpoint.clone())),
            TransportMode::Proxy,
        ))
        .unwrap();
        run_check(&warp.json);

        let ss = node(
            ProtocolKind::Shadowsocks,
            NodeConfig {
                method: Some("aes-256-gcm".into()),
                password: Some("secret".into()),
                ..NodeConfig::default()
            },
        );
        let global = build(&spec(
            TunnelMode::Global,
            Some(ss.clone()),
            None,
            TransportMode::Proxy,
        ))
        .unwrap();
        run_check(&global.json);

        let double = build(&spec(
            TunnelMode::DoubleHop,
            Some(ss),
            Some((device, endpoint)),
            TransportMode::Tun,
        ))
        .unwrap();
        run_check(&double.json);
    }

    #[cfg(windows)]
    #[test]
    fn windows_tun_split_tunnel_and_adblock_pass_real_check() {
        let srs =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../app/assets/shield/adblock.srs");
        assert!(srs.is_file(), "bundled ad-block ruleset is missing");
        let ss = node(
            ProtocolKind::Shadowsocks,
            NodeConfig {
                method: Some("aes-256-gcm".into()),
                password: Some("pw".into()),
                ..NodeConfig::default()
            },
        );
        let mut spec = spec(TunnelMode::Global, Some(ss), None, TransportMode::Tun);
        spec.adblock_rule_set = Some(srs.display().to_string());
        spec.direct_processes = vec![
            "C:\\Games\\Example Game\\game.exe".into(),
            "teams.exe".into(),
        ];
        let built = build(&spec).unwrap();
        assert_eq!(built.json["inbounds"][1]["interface_name"], "Vesper");
        assert_eq!(built.json["inbounds"][1]["mtu"], 1400);
        assert_eq!(built.json["inbounds"][1]["stack"], "system");
        assert_eq!(built.json["route"]["auto_detect_interface"], true);
        assert_eq!(built.json["inbounds"][1]["auto_route"], true);
        assert_eq!(built.json["inbounds"][1]["strict_route"], true);
        let rules = built.json["route"]["rules"].as_array().unwrap();
        assert!(rules.iter().any(|rule| {
            rule["process_path"]
                .as_array()
                .map(|values| {
                    values
                        .iter()
                        .any(|value| value == "C:\\Games\\Example Game\\game.exe")
                })
                .unwrap_or(false)
        }));
        assert!(rules.iter().any(|rule| {
            rule["process_name"]
                .as_array()
                .map(|values| values.iter().any(|value| value == "sing-box.exe"))
                .unwrap_or(false)
        }));
        assert!(rules.iter().any(|rule| {
            rule["process_name"]
                .as_array()
                .map(|values| values.iter().any(|value| value == "teams.exe"))
                .unwrap_or(false)
        }));
        assert_eq!(built.json["route"]["rule_set"][0]["tag"], "vsp-adblock");
        assert_eq!(built.json["dns"]["rules"][0]["action"], "reject");
        assert_eq!(built.json["dns"]["strategy"], "ipv4_only");
        run_check(&built.json);
    }

    #[cfg(windows)]
    #[test]
    fn windows_tun_warp_and_double_hop_use_direct_detour_and_pass_check() {
        let (device, endpoint) = sample_warp();
        let warp = build(&spec(
            TunnelMode::Warp,
            None,
            Some((device.clone(), endpoint.clone())),
            TransportMode::Tun,
        ))
        .unwrap();
        assert_eq!(warp.json["endpoints"][0]["detour"], "direct");
        let warp_rules = warp.json["route"]["rules"].as_array().unwrap();
        assert!(warp_rules.iter().any(|rule| {
            rule["outbound"] == "direct"
                && rule["ip_cidr"]
                    .as_array()
                    .is_some_and(|cidrs| cidrs.iter().any(|c| c == "162.159.192.10/32"))
        }));
        run_check(&warp.json);

        let ss = node(
            ProtocolKind::Shadowsocks,
            NodeConfig {
                method: Some("aes-256-gcm".into()),
                password: Some("pw".into()),
                ..NodeConfig::default()
            },
        );
        let double = build(&spec(
            TunnelMode::DoubleHop,
            Some(ss),
            Some((device, endpoint)),
            TransportMode::Tun,
        ))
        .unwrap();
        assert_eq!(double.json["endpoints"][0]["detour"], "direct");
        assert_eq!(double.json["outbounds"][0]["detour"], "warp");
        let double_rules = double.json["route"]["rules"].as_array().unwrap();
        assert!(double_rules.iter().any(|rule| {
            rule["outbound"] == "direct"
                && rule["ip_cidr"]
                    .as_array()
                    .is_some_and(|cidrs| cidrs.iter().any(|c| c == "162.159.192.10/32"))
        }));
        run_check(&double.json);
    }

    #[test]
    fn stealth_config_emits_fragment_and_passes_real_check() {
        let vless = node(
            ProtocolKind::VlessReality,
            NodeConfig {
                uuid: Some("7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90".into()),
                tls: Some(true),
                sni: Some("www.example.com".into()),
                reality_public_key: Some("7cpxvlf8aR8zwd5mTky86J0oR135SJZ6u6FV59S_SSU".into()),
                reality_short_id: Some("ab12".into()),
                ..NodeConfig::default()
            },
        );
        let mut stealth_spec = spec(TunnelMode::Global, Some(vless), None, TransportMode::Tun);
        stealth_spec.profile = InboundProfile::Android;
        stealth_spec.stealth = true;
        let built = build(&stealth_spec).unwrap();
        let outbound = &built.json["outbounds"][0];
        assert!(outbound["tls"]["fragment"].is_null());
        assert!(outbound["tls"]["fragment_fallback_delay"].is_null());
        assert_eq!(outbound["tls"]["record_fragment"], true);
        let rules = built.json["route"]["rules"].as_array().unwrap();
        assert!(!rules.iter().any(|rule| rule["action"] == "route-options"));
        run_check(&built.json);
    }

    #[test]
    fn hyper_race_group_marks_only_class_four_with_record_fragment_and_passes_real_check() {
        let mut hy2 = node(
            ProtocolKind::Hysteria2,
            NodeConfig {
                password: Some("pw".into()),
                ..NodeConfig::default()
            },
        );
        hy2.host = "hy2.example.com".into();
        hy2.exit_ip = "203.0.113.20".into();
        let mut grpc = node(
            ProtocolKind::VlessReality,
            NodeConfig {
                uuid: Some("7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90".into()),
                tls: Some(true),
                sni: Some("www.example.com".into()),
                network: Some("grpc".into()),
                service_name: Some("svc".into()),
                reality_public_key: Some("7cpxvlf8aR8zwd5mTky86J0oR135SJZ6u6FV59S_SSU".into()),
                reality_short_id: Some("ab12".into()),
                ..NodeConfig::default()
            },
        );
        grpc.host = "grpc.example.com".into();
        grpc.exit_ip = "203.0.113.21".into();
        let mut vision = node(
            ProtocolKind::VlessReality,
            NodeConfig {
                uuid: Some("7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90".into()),
                tls: Some(true),
                sni: Some("www.example.com".into()),
                flow: Some("xtls-rprx-vision".into()),
                reality_public_key: Some("7cpxvlf8aR8zwd5mTky86J0oR135SJZ6u6FV59S_SSU".into()),
                reality_short_id: Some("ab12".into()),
                ..NodeConfig::default()
            },
        );
        vision.host = "vision.example.com".into();
        vision.exit_ip = "203.0.113.22".into();
        let group_spec = spec(TunnelMode::Fastest, None, None, TransportMode::Proxy);
        let built = build_group(&group_spec, &[hy2, grpc, vision]).unwrap();
        let outbounds = built.json["outbounds"].as_array().unwrap();
        let selector = outbounds
            .iter()
            .find(|outbound| outbound["type"] == "selector")
            .unwrap();
        assert_eq!(selector["tag"], "active");
        for outbound in outbounds {
            assert!(outbound["tls"]["fragment"].is_null());
            assert!(outbound["tls"]["fragment_fallback_delay"].is_null());
        }
        let hy_out = outbounds
            .iter()
            .find(|outbound| outbound["type"] == "hysteria2")
            .unwrap();
        assert!(hy_out["tls"]["record_fragment"].is_null());
        let record_flags: Vec<bool> = outbounds
            .iter()
            .filter(|outbound| outbound["type"] == "vless")
            .map(|outbound| outbound["tls"]["record_fragment"] == true)
            .collect();
        assert!(record_flags.contains(&true));
        assert!(record_flags.contains(&false));
        let rules = built.json["route"]["rules"].as_array().unwrap();
        assert!(!rules.iter().any(|rule| rule["action"] == "route-options"));
        run_check(&built.json);
    }

    #[test]
    fn group_without_other_rules_still_pins_heal_inbounds() {
        let mut hy2 = node(
            ProtocolKind::Hysteria2,
            NodeConfig {
                password: Some("pw".into()),
                ..NodeConfig::default()
            },
        );
        hy2.host = "hy2.example.com".into();
        hy2.exit_ip = "203.0.113.20".into();
        let mut group_spec = spec(TunnelMode::Fastest, None, None, TransportMode::Proxy);
        group_spec.quic_compatibility = false;
        group_spec.adblock_rule_set = None;
        group_spec.direct_processes = Vec::new();
        let built = build_group(&group_spec, &[hy2]).unwrap();
        let rules = built.json["route"]["rules"].as_array().unwrap();
        assert!(rules
            .iter()
            .any(|rule| { rule["inbound"][0] == "heal-in-0" && rule["outbound"] == "node-0" }));
        assert!(built.heal_ports.iter().any(|(tag, _)| tag == "node-0"));
        run_check(&built.json);
    }

    #[test]
    fn regional_bypass_and_firewall_rules_pass_real_check() {
        let ru =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../app/assets/rulesets/direct-ru.srs");
        let ir =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../app/assets/rulesets/direct-ir.srs");
        assert!(ru.is_file(), "direct-ru.srs is missing");
        assert!(ir.is_file(), "direct-ir.srs is missing");
        for (bypass, path, tag, server) in [
            (RegionalBypass::Russia, ru, "vsp-direct-ru", "77.88.8.8"),
            (RegionalBypass::Iran, ir, "vsp-direct-ir", "178.22.122.100"),
        ] {
            let ss = node(
                ProtocolKind::Shadowsocks,
                NodeConfig {
                    method: Some("aes-256-gcm".into()),
                    password: Some("pw".into()),
                    ..NodeConfig::default()
                },
            );
            let mut custom = spec(TunnelMode::Global, Some(ss), None, TransportMode::Tun);
            custom.regional_bypass = bypass;
            custom.regional_rule_set = Some(path.display().to_string());
            custom.blocked_packages = vec!["com.example.chat".into()];
            custom.blocked_processes = vec!["C:\\Tools\\game.exe".into()];
            let built = build(&custom).unwrap();
            let rules = built.json["route"]["rules"].as_array().unwrap();
            assert_eq!(rules[0]["package_name"][0], "com.example.chat");
            assert_eq!(rules[0]["action"], "reject");
            assert_eq!(rules[1]["process_path"][0], "C:\\Tools\\game.exe");
            assert!(rules
                .iter()
                .any(|rule| rule["ip_is_private"] == true && rule["outbound"] == "direct"));
            assert!(rules
                .iter()
                .any(|rule| { rule["rule_set"] == json!([tag]) && rule["outbound"] == "direct" }));
            let rule_sets = built.json["route"]["rule_set"].as_array().unwrap();
            assert!(rule_sets.iter().any(|set| set["tag"] == tag));
            let dns_rules = built.json["dns"]["rules"].as_array().unwrap();
            assert_eq!(dns_rules[0]["package_name"][0], "com.example.chat");
            assert_eq!(dns_rules[0]["action"], "reject");
            assert!(dns_rules.iter().any(|rule| {
                rule["rule_set"] == json!([tag])
                    && rule["server"] == "direct-regional"
                    && rule["strategy"] == "ipv4_only"
            }));
            let servers = built.json["dns"]["servers"].as_array().unwrap();
            assert!(servers.iter().any(|entry| entry["tag"] == "direct-regional"
                && entry["server"] == server
                && entry["detour"] == "direct"));
            run_check(&built.json);
        }
    }

    #[test]
    fn insecure_node_is_rejected_by_config_builder() {
        let bad = node(
            ProtocolKind::Trojan,
            NodeConfig {
                password: Some("pw".into()),
                tls: Some(true),
                insecure: Some(true),
                ..NodeConfig::default()
            },
        );
        let built = build(&spec(
            TunnelMode::Global,
            Some(bad),
            None,
            TransportMode::Tun,
        ));
        assert!(built.is_err());
    }

    #[test]
    fn tls_and_base64_helpers_are_stable() {
        assert_eq!(
            base64::engine::general_purpose::STANDARD.encode("test"),
            "dGVzdA=="
        );
        let manifest = crate::Manifest {
            schema_version: MANIFEST_SCHEMA_VERSION,
            generated_at: 0,
            expires_at: 0,
            key_id: "0".repeat(16),
            total_locations: 0,
            total_nodes: 0,
            locations: vec![],
        };
        assert_eq!(manifest.schema_version, 1);
        let _ = LocationTier::Tier1;
    }
    #[test]
    fn bootstrap_dns_is_local_direct_and_doh_stays_inside_tunnel_and_russia_direct_routes() {
        let node = node(
            ProtocolKind::VlessReality,
            NodeConfig {
                uuid: Some("00000000-0000-0000-0000-000000000001".into()),
                reality_public_key: Some("A".repeat(43)),
                tls: Some(true),
                ..NodeConfig::default()
            },
        );
        let mut s = spec(TunnelMode::Global, Some(node), None, TransportMode::Tun);
        s.stealth = true;
        s.regional_bypass = RegionalBypass::Russia;
        s.regional_rule_set = Some(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../app/assets/rulesets/direct-ru.srs")
                .display()
                .to_string(),
        );
        let built = build(&s).unwrap();
        let servers = built.json["dns"]["servers"].as_array().unwrap();
        let bootstrap = servers
            .iter()
            .find(|entry| entry["tag"] == "bootstrap")
            .unwrap();
        assert_eq!(bootstrap["type"], json!("local"));
        assert!(
            bootstrap.get("detour").is_none(),
            "bootstrap local DNS must use raw socket dialer without outbound detour"
        );
        assert!(bootstrap.get("server").is_none());
        let doh = servers.iter().find(|entry| entry["tag"] == "doh").unwrap();
        let doh_fallback = servers
            .iter()
            .find(|entry| entry["tag"] == "doh-fallback")
            .unwrap();
        assert_eq!(doh["detour"], json!("proxy"));
        assert_eq!(doh_fallback["detour"], json!("proxy"));
        assert_ne!(doh["detour"], json!("direct"));
        assert_ne!(doh_fallback["detour"], json!("direct"));

        let rules = built.json["route"]["rules"].as_array().unwrap();
        let sniff_pos = rules.iter().position(|r| r["action"] == "sniff").unwrap();
        let ru_pos = rules
            .iter()
            .position(|r| r["domain_suffix"].is_array())
            .unwrap();
        assert!(sniff_pos < ru_pos);
        assert!(!rules.iter().any(|r| r["action"] == "route-options"));
        run_check(&built.json);
    }
}
