use std::collections::HashSet;

use anyhow::{anyhow, Result};
use serde_yaml::{Mapping, Value};
use vpn_core::{NodeConfig, ProtocolKind};

use super::{LineError, NodeDraft, ParseOutcome};

pub fn parse_yaml(
    text: &str,
    limit: usize,
    source_id: &str,
    source_rank: usize,
    allowed: Option<&HashSet<ProtocolKind>>,
) -> Result<ParseOutcome> {
    let document: Value =
        serde_yaml::from_str(text).map_err(|error| anyhow!("invalid Clash YAML: {error}"))?;
    let proxies = document
        .get("proxies")
        .and_then(Value::as_sequence)
        .ok_or_else(|| anyhow!("Clash YAML has no proxies array"))?;

    let mut outcome = ParseOutcome::default();
    for proxy in proxies {
        let Some(map) = proxy.as_mapping() else {
            outcome.invalid += 1;
            continue;
        };
        match convert_proxy(map, source_id, source_rank) {
            Ok(node) => {
                if allowed.is_some_and(|allowed| !allowed.contains(&node.protocol)) {
                    outcome.ignored += 1;
                    continue;
                }
                if outcome.push(node, limit) {
                    outcome.limit_hit = true;
                    break;
                }
            }
            Err(LineError::Unsupported) => outcome.unsupported += 1,
            Err(LineError::Invalid(_)) => outcome.invalid += 1,
        }
    }
    Ok(outcome)
}

fn field<'a>(map: &'a Mapping, key: &str) -> Option<&'a Value> {
    map.get(Value::String(key.to_string()))
}

fn get_str<'a>(map: &'a Mapping, key: &str) -> Option<&'a str> {
    field(map, key).and_then(Value::as_str)
}

fn get_bool(map: &Mapping, key: &str) -> bool {
    field(map, key).and_then(Value::as_bool).unwrap_or(false)
}

fn get_u32(map: &Mapping, key: &str) -> Option<u32> {
    field(map, key)
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
}

fn nested<'a>(map: &'a Mapping, key: &str) -> Option<&'a Mapping> {
    field(map, key).and_then(Value::as_mapping)
}

fn get_ci_str<'a>(map: &'a Mapping, key: &str) -> Option<&'a str> {
    map.iter()
        .find(|(candidate, _)| {
            candidate
                .as_str()
                .is_some_and(|text| text.eq_ignore_ascii_case(key))
        })
        .and_then(|(_, value)| value.as_str())
}

fn string_list(map: &Mapping, key: &str) -> Vec<String> {
    match field(map, key) {
        Some(Value::Sequence(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .collect(),
        Some(Value::String(raw)) => raw
            .split(',')
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

fn transport(config: &mut NodeConfig, map: &Mapping) {
    config.network = get_str(map, "network")
        .map(str::to_ascii_lowercase)
        .filter(|network| {
            matches!(
                network.as_str(),
                "ws" | "grpc" | "http" | "h2" | "httpupgrade" | "tcp"
            )
        });
    if config.network.as_deref() == Some("h2") {
        config.network = Some("http".into());
    }
    if config.network.as_deref() == Some("tcp") {
        config.network = None;
    }
    if let Some(options) = nested(map, "ws-opts") {
        config.path = get_str(options, "path").map(str::to_string);
        if let Some(headers) = nested(options, "headers") {
            config.host_header = get_ci_str(headers, "Host").map(str::to_string);
        }
    }
    if let Some(options) = nested(map, "httpupgrade-opts") {
        config.path = get_str(options, "path").map(str::to_string);
        config.host_header = get_str(options, "host").map(str::to_string).or_else(|| {
            nested(options, "headers")
                .and_then(|headers| get_ci_str(headers, "Host").map(str::to_string))
        });
    }
    if let Some(options) = nested(map, "grpc-opts") {
        config.service_name = get_str(options, "grpc-service-name")
            .or_else(|| get_str(options, "service-name"))
            .map(str::to_string);
    }
}

fn shadowsocks_plugin(map: &Mapping) -> (Option<String>, Option<String>) {
    let Some(plugin) = get_str(map, "plugin") else {
        return (None, None);
    };
    let options = nested(map, "plugin-opts");
    match plugin {
        "obfs" => {
            let mode = options
                .and_then(|opts| get_str(opts, "mode"))
                .unwrap_or("http");
            let host = options.and_then(|opts| get_str(opts, "host"));
            let mut opts = format!("obfs={mode}");
            if let Some(host) = host {
                opts.push_str(&format!(";obfs-host={host}"));
            }
            (Some("obfs-local".into()), Some(opts))
        }
        "v2ray-plugin" => {
            let mut segments = Vec::new();
            if options.is_some_and(|opts| get_bool(opts, "tls")) {
                segments.push("tls".to_string());
            }
            if let Some(host) = options.and_then(|opts| get_str(opts, "host")) {
                segments.push(format!("host={host}"));
            }
            if let Some(path) = options.and_then(|opts| get_str(opts, "path")) {
                segments.push(format!("path={path}"));
            }
            (
                Some("v2ray-plugin".into()),
                (!segments.is_empty()).then(|| segments.join(";")),
            )
        }
        other => (Some(other.to_string()), None),
    }
}

fn convert_proxy(
    map: &Mapping,
    source_id: &str,
    source_rank: usize,
) -> Result<NodeDraft, LineError> {
    let kind = get_str(map, "type")
        .ok_or_else(|| LineError::Invalid("proxy type is missing".into()))?
        .to_ascii_lowercase();
    let server = get_str(map, "server")
        .ok_or_else(|| LineError::Invalid("proxy server is missing".into()))?;
    let port = get_u32(map, "port")
        .and_then(|value| u16::try_from(value).ok())
        .ok_or_else(|| LineError::Invalid("proxy port is missing".into()))?;
    let name = get_str(map, "name").map(str::to_string);
    let insecure = get_bool(map, "skip-cert-verify");
    let sni = get_str(map, "sni")
        .or_else(|| get_str(map, "servername"))
        .map(str::to_string);

    let (protocol, config) = match kind.as_str() {
        "vless" => {
            let uuid = get_str(map, "uuid")
                .ok_or_else(|| LineError::Invalid("VLESS UUID is missing".into()))?;
            let reality = nested(map, "reality-opts");
            let mut config = NodeConfig {
                uuid: Some(uuid.to_string()),
                tls: Some(get_bool(map, "tls") || sni.is_some() || reality.is_some()),
                sni,
                alpn: string_list(map, "alpn"),
                flow: get_str(map, "flow").map(str::to_string),
                fingerprint: get_str(map, "client-fingerprint").map(str::to_string),
                reality_public_key: reality
                    .and_then(|opts| get_str(opts, "public-key"))
                    .map(str::to_string),
                reality_short_id: reality
                    .and_then(|opts| get_str(opts, "short-id"))
                    .map(str::to_string),
                insecure: Some(insecure),
                ..NodeConfig::default()
            };
            transport(&mut config, map);
            (ProtocolKind::VlessReality, config)
        }
        "trojan" => {
            let mut config = NodeConfig {
                password: get_str(map, "password").map(str::to_string),
                tls: Some(true),
                sni,
                alpn: string_list(map, "alpn"),
                insecure: Some(insecure),
                ..NodeConfig::default()
            };
            transport(&mut config, map);
            (ProtocolKind::Trojan, config)
        }
        "ss" => {
            let (plugin, plugin_opts) = shadowsocks_plugin(map);
            let config = NodeConfig {
                method: get_str(map, "cipher").map(str::to_string),
                password: get_str(map, "password").map(str::to_string),
                plugin,
                plugin_opts,
                ..NodeConfig::default()
            };
            (ProtocolKind::Shadowsocks, config)
        }
        "hysteria2" => {
            let config = NodeConfig {
                password: get_str(map, "password").map(str::to_string),
                tls: Some(true),
                sni,
                alpn: string_list(map, "alpn"),
                insecure: Some(insecure),
                obfs: get_str(map, "obfs").map(str::to_string),
                obfs_password: get_str(map, "obfs-password").map(str::to_string),
                up_mbps: get_u32(map, "up"),
                down_mbps: get_u32(map, "down"),
                ..NodeConfig::default()
            };
            (ProtocolKind::Hysteria2, config)
        }
        "tuic" => {
            let mut alpn = string_list(map, "alpn");
            if alpn.is_empty() {
                alpn.push("h3".into());
            }
            let config = NodeConfig {
                uuid: get_str(map, "uuid").map(str::to_string),
                password: get_str(map, "password").map(str::to_string),
                tls: Some(true),
                sni,
                alpn,
                insecure: Some(insecure),
                congestion_control: get_str(map, "congestion-controller")
                    .or_else(|| get_str(map, "congestion_control"))
                    .map(str::to_string),
                ..NodeConfig::default()
            };
            (ProtocolKind::Tuic, config)
        }
        "wireguard" => {
            let address = match field(map, "ip") {
                Some(Value::String(value)) => Some(value.clone()),
                Some(Value::Sequence(items)) => {
                    items.first().and_then(Value::as_str).map(str::to_string)
                }
                _ => get_str(map, "address").map(str::to_string),
            };
            let config = NodeConfig {
                wireguard_private_key: get_str(map, "private-key").map(str::to_string),
                wireguard_peer_public_key: get_str(map, "public-key").map(str::to_string),
                wireguard_preshared_key: get_str(map, "preshared-key").map(str::to_string),
                wireguard_address: address,
                wireguard_mtu: get_u32(map, "mtu").and_then(|value| u16::try_from(value).ok()),
                ..NodeConfig::default()
            };
            (ProtocolKind::Wireguard, config)
        }
        "masque" | "warp" => {
            let config = NodeConfig {
                username: get_str(map, "username").map(str::to_string),
                password: get_str(map, "password").map(str::to_string),
                tls: Some(true),
                sni,
                insecure: Some(insecure),
                ..NodeConfig::default()
            };
            (ProtocolKind::Masque, config)
        }
        _ => return Err(LineError::Unsupported),
    };

    NodeDraft::new(source_id, source_rank, server, port, protocol, name, config)
        .map_err(|error| LineError::Invalid(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const YAML: &str = r#"
port: 7890
proxies:
  - name: "Reality DE"
    type: vless
    server: edge.example.com
    port: 8443
    uuid: 7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90
    tls: true
    servername: www.example.com
    client-fingerprint: chrome
    network: ws
    ws-opts:
      path: /ws
      headers:
        Host: cdn.example.com
    reality-opts:
      public-key: PUBKEY
      short-id: ab12
  - name: "SS"
    type: ss
    server: 198.51.100.9
    port: 8388
    cipher: aes-256-gcm
    password: secret
    plugin: obfs
    plugin-opts:
      mode: http
      host: bing.com
  - name: "Hy2"
    type: hysteria2
    server: hy.example.net
    port: 443
    password: pw
    sni: hy.example.net
    obfs: salamander
    obfs-password: xyz
  - name: "Insecure Hy2"
    type: hysteria2
    server: bad.example.net
    port: 443
    password: pw
    skip-cert-verify: true
  - name: "VMess"
    type: vmess
    server: vm.example.org
    port: 443
"#;

    #[test]
    fn parses_supported_clash_proxies_and_counts_unsupported() {
        let outcome = parse_yaml(YAML, 10, "clash", 0, None).unwrap();
        assert_eq!(outcome.nodes.len(), 3);
        assert_eq!(outcome.unsupported, 1);
        assert_eq!(outcome.invalid, 1);

        let reality = &outcome.nodes[0];
        assert_eq!(reality.protocol, ProtocolKind::VlessReality);
        assert_eq!(reality.config.network.as_deref(), Some("ws"));
        assert_eq!(
            reality.config.host_header.as_deref(),
            Some("cdn.example.com")
        );
        assert_eq!(reality.config.reality_short_id.as_deref(), Some("ab12"));

        let shadowsocks = &outcome.nodes[1];
        assert_eq!(shadowsocks.config.plugin.as_deref(), Some("obfs-local"));
        assert_eq!(
            shadowsocks.config.plugin_opts.as_deref(),
            Some("obfs=http;obfs-host=bing.com")
        );

        let hysteria2 = &outcome.nodes[2];
        assert_eq!(hysteria2.config.obfs.as_deref(), Some("salamander"));
        assert_eq!(hysteria2.config.insecure, Some(false));
        assert!(outcome
            .nodes
            .iter()
            .all(|node| node.config.insecure != Some(true)));
    }

    #[test]
    fn malformed_yaml_is_a_fatal_feed_error() {
        assert!(parse_yaml("proxies: [", 10, "clash", 0, None).is_err());
        assert!(parse_yaml("port: 1\n", 10, "clash", 0, None).is_err());
    }
}
