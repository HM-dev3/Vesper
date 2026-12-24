use serde_json::{json, Map, Value};
use vpn_core::{NodeConfig, ProtocolKind};

use crate::parse::{decode_base64_flexible, NodeDraft};

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Unsupported(String),
}

pub struct GeneratedConfig {
    pub json: Value,
    pub uses_endpoint: bool,
}

fn insert(map: &mut Map<String, Value>, key: &str, value: Value) {
    map.insert(key.to_string(), value);
}

fn tls_value(config: &NodeConfig, host: &str, utls: bool, default_alpn: Option<&[&str]>) -> Value {
    let mut tls = Map::new();
    insert(&mut tls, "enabled", Value::Bool(true));
    insert(
        &mut tls,
        "server_name",
        Value::String(
            config
                .sni
                .clone()
                .filter(|sni| !sni.is_empty())
                .unwrap_or_else(|| host.to_string()),
        ),
    );
    let alpn: Vec<&str> = if config.alpn.is_empty() {
        default_alpn
            .map(|values| values.to_vec())
            .unwrap_or_default()
    } else {
        config.alpn.iter().map(String::as_str).collect()
    };
    if !alpn.is_empty() {
        insert(&mut tls, "alpn", json!(alpn));
    }
    if utls {
        let fingerprint = config
            .fingerprint
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "chrome".into());
        insert(
            &mut tls,
            "utls",
            json!({"enabled": true, "fingerprint": fingerprint}),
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
            insert(&mut transport, "type", json!("ws"));
            insert(
                &mut transport,
                "path",
                json!(config.path.clone().unwrap_or_else(|| "/".into())),
            );
            if let Some(host) = config
                .host_header
                .clone()
                .or_else(|| config.sni.clone())
                .filter(|value| !value.is_empty())
            {
                insert(&mut transport, "headers", json!({"Host": host}));
            }
            insert(proxy, "transport", Value::Object(transport));
        }
        Some("grpc") => {
            let service_name = config.service_name.clone().ok_or_else(|| {
                ConfigError::Invalid("gRPC transport is missing service_name".into())
            })?;
            insert(
                proxy,
                "transport",
                json!({"type": "grpc", "service_name": service_name}),
            );
        }
        Some("httpupgrade") => {
            let mut transport = Map::new();
            insert(&mut transport, "type", json!("httpupgrade"));
            insert(
                &mut transport,
                "path",
                json!(config.path.clone().unwrap_or_else(|| "/".into())),
            );
            if let Some(host) = config
                .host_header
                .clone()
                .or_else(|| config.sni.clone())
                .filter(|value| !value.is_empty())
            {
                insert(&mut transport, "host", json!(host));
            }
            insert(proxy, "transport", Value::Object(transport));
        }
        Some("http") => {
            let mut transport = Map::new();
            insert(&mut transport, "type", json!("http"));
            if let Some(path) = &config.path {
                insert(&mut transport, "path", json!(path));
            }
            if let Some(host) = config
                .host_header
                .clone()
                .or_else(|| config.sni.clone())
                .filter(|value| !value.is_empty())
            {
                insert(&mut transport, "host", json!([host]));
            }
            insert(proxy, "transport", Value::Object(transport));
        }
        _ => {}
    }
    Ok(())
}

pub fn build_config(
    node: &NodeDraft,
    listen_port: u16,
    singbox_version: &str,
) -> Result<GeneratedConfig, ConfigError> {
    let config = &node.config;
    if config.insecure == Some(true) {
        return Err(ConfigError::Invalid(
            "insecure TLS is forbidden by the zero-MITM gate".into(),
        ));
    }
    let mut proxy = Map::new();
    let mut endpoint = false;

    match node.protocol {
        ProtocolKind::VlessReality => {
            let uuid = config
                .uuid
                .clone()
                .ok_or_else(|| ConfigError::Invalid("VLESS UUID is missing".into()))?;
            insert(&mut proxy, "type", json!("vless"));
            insert(&mut proxy, "tag", json!("proxy"));
            insert(&mut proxy, "server", json!(node.host));
            insert(&mut proxy, "server_port", json!(node.port));
            insert(&mut proxy, "uuid", json!(uuid));
            if let Some(flow) = config.flow.as_ref().filter(|value| !value.is_empty()) {
                insert(&mut proxy, "flow", json!(flow));
            }
            let reality = config.reality_public_key.is_some();
            if let Some(public_key) = &config.reality_public_key {
                let mut tls = tls_value(config, &node.host, true, None);
                let mut reality_value = Map::new();
                insert(&mut reality_value, "enabled", Value::Bool(true));
                insert(&mut reality_value, "public_key", json!(public_key));
                if let Some(short_id) = config
                    .reality_short_id
                    .clone()
                    .filter(|value| !value.is_empty())
                {
                    insert(&mut reality_value, "short_id", json!(short_id));
                }
                if let Value::Object(map) = &mut tls {
                    insert(map, "reality", Value::Object(reality_value));
                }
                insert(&mut proxy, "tls", tls);
            } else if config.tls.unwrap_or(false) || config.sni.is_some() {
                insert(&mut proxy, "tls", tls_value(config, &node.host, true, None));
            }
            attach_transport(&mut proxy, config)?;
            let _ = reality;
        }
        ProtocolKind::Hysteria2 => {
            let password = config
                .password
                .clone()
                .ok_or_else(|| ConfigError::Invalid("Hysteria 2 password is missing".into()))?;
            insert(&mut proxy, "type", json!("hysteria2"));
            insert(&mut proxy, "tag", json!("proxy"));
            insert(&mut proxy, "server", json!(node.host));
            insert(&mut proxy, "server_port", json!(node.port));
            insert(&mut proxy, "password", json!(password));
            if let Some(obfs) = config.obfs.as_ref().filter(|value| !value.is_empty()) {
                let obfs_password = config.obfs_password.clone().ok_or_else(|| {
                    ConfigError::Invalid("Hysteria 2 obfs is missing its password".into())
                })?;
                insert(
                    &mut proxy,
                    "obfs",
                    json!({"type": obfs, "password": obfs_password}),
                );
            }
            if let Some(up) = config.up_mbps {
                insert(&mut proxy, "up_mbps", json!(up));
            }
            if let Some(down) = config.down_mbps {
                insert(&mut proxy, "down_mbps", json!(down));
            }
            insert(
                &mut proxy,
                "tls",
                tls_value(config, &node.host, false, None),
            );
        }
        ProtocolKind::Tuic => {
            let uuid = config
                .uuid
                .clone()
                .ok_or_else(|| ConfigError::Invalid("TUIC UUID is missing".into()))?;
            let password = config
                .password
                .clone()
                .ok_or_else(|| ConfigError::Invalid("TUIC password is missing".into()))?;
            insert(&mut proxy, "type", json!("tuic"));
            insert(&mut proxy, "tag", json!("proxy"));
            insert(&mut proxy, "server", json!(node.host));
            insert(&mut proxy, "server_port", json!(node.port));
            insert(&mut proxy, "uuid", json!(uuid));
            insert(&mut proxy, "password", json!(password));
            insert(
                &mut proxy,
                "congestion_control",
                json!(config
                    .congestion_control
                    .clone()
                    .unwrap_or_else(|| "bbr".into())),
            );
            insert(
                &mut proxy,
                "tls",
                tls_value(config, &node.host, false, Some(&["h3"])),
            );
        }
        ProtocolKind::Trojan => {
            let password = config
                .password
                .clone()
                .ok_or_else(|| ConfigError::Invalid("Trojan password is missing".into()))?;
            insert(&mut proxy, "type", json!("trojan"));
            insert(&mut proxy, "tag", json!("proxy"));
            insert(&mut proxy, "server", json!(node.host));
            insert(&mut proxy, "server_port", json!(node.port));
            insert(&mut proxy, "password", json!(password));
            insert(&mut proxy, "tls", tls_value(config, &node.host, true, None));
            attach_transport(&mut proxy, config)?;
        }
        ProtocolKind::Shadowsocks => {
            let method = config
                .method
                .clone()
                .ok_or_else(|| ConfigError::Invalid("Shadowsocks method is missing".into()))?;
            let password = config
                .password
                .clone()
                .ok_or_else(|| ConfigError::Invalid("Shadowsocks password is missing".into()))?;
            insert(&mut proxy, "type", json!("shadowsocks"));
            insert(&mut proxy, "tag", json!("proxy"));
            insert(&mut proxy, "server", json!(node.host));
            insert(&mut proxy, "server_port", json!(node.port));
            insert(&mut proxy, "method", json!(method));
            insert(&mut proxy, "password", json!(password));
            if let Some(plugin) = config.plugin.as_ref().filter(|value| !value.is_empty()) {
                insert(&mut proxy, "plugin", json!(plugin));
                if let Some(opts) = config
                    .plugin_opts
                    .as_ref()
                    .filter(|value| !value.is_empty())
                {
                    insert(&mut proxy, "plugin_opts", json!(opts));
                }
            }
        }
        ProtocolKind::OpenvpnVpngate => {
            if !version_at_least(singbox_version, 1, 14) {
                return Err(ConfigError::Unsupported(
                    "OpenVPN endpoints require sing-box 1.14+".into(),
                ));
            }
            proxy = openvpn_endpoint(node)?;
            endpoint = true;
        }
        ProtocolKind::Wireguard => {
            proxy = wireguard_endpoint(node, &config.clone())?;
            endpoint = true;
        }
        ProtocolKind::Masque => {
            if !version_at_least(singbox_version, 1, 15) {
                return Err(ConfigError::Unsupported(
                    "MASQUE endpoints require sing-box 1.15+".into(),
                ));
            }
            proxy = masque_endpoint(node)?;
            endpoint = true;
        }
    }

    let inbound = json!({
        "type": "mixed",
        "tag": "in",
        "listen": "127.0.0.1",
        "listen_port": listen_port
    });
    let mut root = Map::new();
    insert(&mut root, "log", json!({"level": "warn"}));
    insert(&mut root, "inbounds", json!([inbound]));
    insert(&mut root, "route", json!({"final": "proxy"}));
    if endpoint {
        insert(&mut root, "endpoints", json!([proxy]));
        insert(&mut root, "outbounds", json!([]));
    } else {
        insert(&mut root, "outbounds", json!([proxy]));
    }
    Ok(GeneratedConfig {
        json: Value::Object(root),
        uses_endpoint: endpoint,
    })
}

fn openvpn_endpoint(node: &NodeDraft) -> Result<Map<String, Value>, ConfigError> {
    let config = &node.config;
    let encoded = config
        .openvpn_config_b64
        .as_ref()
        .ok_or_else(|| ConfigError::Invalid("OpenVPN config payload is missing".into()))?;
    let bytes = decode_base64_flexible(encoded)
        .ok_or_else(|| ConfigError::Invalid("OpenVPN config is not valid base64".into()))?;
    let text = String::from_utf8_lossy(&bytes);
    let ca = extract_block(&text, "ca")
        .ok_or_else(|| ConfigError::Invalid("OpenVPN CA block is missing".into()))?;
    let cert = extract_block(&text, "cert")
        .ok_or_else(|| ConfigError::Invalid("OpenVPN client certificate is missing".into()))?;
    let key = extract_block(&text, "key")
        .ok_or_else(|| ConfigError::Invalid("OpenVPN client key is missing".into()))?;

    let network = config
        .openvpn_proto
        .clone()
        .filter(|value| value == "tcp" || value == "udp")
        .unwrap_or_else(|| "udp".into());
    let cipher = directive(&text, "data-ciphers")
        .or_else(|| directive(&text, "cipher"))
        .unwrap_or_else(|| "AES-128-CBC".into());
    let auth = directive(&text, "auth").unwrap_or_else(|| "SHA1".into());

    let mut proxy = Map::new();
    insert(&mut proxy, "type", json!("openvpn-client"));
    insert(&mut proxy, "tag", json!("proxy"));
    insert(&mut proxy, "mode", json!("tls"));
    insert(&mut proxy, "server", json!(node.host));
    insert(&mut proxy, "server_port", json!(node.port));
    insert(&mut proxy, "network", json!(network));
    insert(&mut proxy, "username", json!("vpn"));
    insert(&mut proxy, "password", json!("vpn"));
    insert(
        &mut proxy,
        "tls",
        json!({
            "certificate": [ca],
            "client_certificate": [cert],
            "client_key": [key]
        }),
    );
    insert(&mut proxy, "data_ciphers", json!([cipher]));
    insert(&mut proxy, "data_ciphers_fallback", json!(cipher));
    insert(&mut proxy, "auth", json!(auth));
    insert(&mut proxy, "route_no_pull", json!(true));
    insert(&mut proxy, "system", json!(false));
    if text
        .lines()
        .any(|line| line.trim() == "comp-lzo" || line.trim() == "comp-lzo yes")
    {
        insert(&mut proxy, "compression_lzo", json!("yes"));
        insert(&mut proxy, "allow_compression", json!("yes"));
    } else if text.lines().any(|line| line.trim() == "comp-lzo adaptive") {
        insert(&mut proxy, "compression_lzo", json!("adaptive"));
        insert(&mut proxy, "allow_compression", json!("yes"));
    }
    Ok(proxy)
}

fn wireguard_endpoint(
    node: &NodeDraft,
    config: &NodeConfig,
) -> Result<Map<String, Value>, ConfigError> {
    let private_key = config
        .wireguard_private_key
        .clone()
        .ok_or_else(|| ConfigError::Invalid("WireGuard private key is missing".into()))?;
    let peer_public_key = config
        .wireguard_peer_public_key
        .clone()
        .ok_or_else(|| ConfigError::Invalid("WireGuard peer key is missing".into()))?;
    let address = config
        .wireguard_address
        .clone()
        .unwrap_or_else(|| "172.16.0.2/32".into());
    let addresses: Vec<&str> = address
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .collect();

    let mut peer = Map::new();
    insert(&mut peer, "address", json!(node.host));
    insert(&mut peer, "port", json!(node.port));
    insert(&mut peer, "public_key", json!(peer_public_key));
    insert(&mut peer, "allowed_ips", json!(["0.0.0.0/0", "::/0"]));
    if let Some(preshared) = config
        .wireguard_preshared_key
        .clone()
        .filter(|value| !value.is_empty())
    {
        insert(&mut peer, "pre_shared_key", json!(preshared));
    }

    let mut proxy = Map::new();
    insert(&mut proxy, "type", json!("wireguard"));
    insert(&mut proxy, "tag", json!("proxy"));
    insert(&mut proxy, "system", json!(false));
    insert(&mut proxy, "address", json!(addresses));
    insert(&mut proxy, "private_key", json!(private_key));
    insert(&mut proxy, "peers", json!([Value::Object(peer)]));
    if let Some(mtu) = config.wireguard_mtu {
        insert(&mut proxy, "mtu", json!(mtu));
    }
    Ok(proxy)
}

fn masque_endpoint(node: &NodeDraft) -> Result<Map<String, Value>, ConfigError> {
    let config = &node.config;
    let mut proxy = Map::new();
    insert(&mut proxy, "type", json!("masque-client"));
    insert(&mut proxy, "tag", json!("proxy"));
    insert(&mut proxy, "server", json!(node.host));
    insert(&mut proxy, "server_port", json!(node.port));
    if let Some(username) = config.username.as_ref().filter(|value| !value.is_empty()) {
        insert(&mut proxy, "username", json!(username));
    }
    if let Some(password) = config.password.as_ref().filter(|value| !value.is_empty()) {
        insert(&mut proxy, "password", json!(password));
    }
    insert(
        &mut proxy,
        "tls",
        tls_value(config, &node.host, false, Some(&["h3"])),
    );
    insert(&mut proxy, "version", json!(3));
    insert(&mut proxy, "system", json!(false));
    Ok(proxy)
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

pub fn version_at_least(raw: &str, major: u32, minor: u32) -> bool {
    let version = raw.split_whitespace().find_map(|token| {
        let token = token.trim_start_matches('v');
        let mut parts = token.split('.');
        let first: u32 = parts.next()?.parse().ok()?;
        let second: u32 = parts
            .next()?
            .trim_end_matches(|c: char| !c.is_ascii_digit())
            .parse()
            .ok()?;
        Some((first, second))
    });
    version.is_some_and(|(first, second)| (first, second) >= (major, minor))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(protocol: ProtocolKind, config: NodeConfig) -> NodeDraft {
        NodeDraft::new(
            "test",
            0,
            "edge.example.com",
            443,
            protocol,
            Some("test".into()),
            config,
        )
        .unwrap()
    }

    #[test]
    fn vless_reality_config_is_complete() {
        let node = node(
            ProtocolKind::VlessReality,
            NodeConfig {
                uuid: Some("7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90".into()),
                tls: Some(true),
                sni: Some("www.example.com".into()),
                fingerprint: Some("chrome".into()),
                reality_public_key: Some("PUB".into()),
                reality_short_id: Some("ab12".into()),
                network: Some("ws".into()),
                path: Some("/ws".into()),
                host_header: Some("cdn.example.com".into()),
                ..NodeConfig::default()
            },
        );
        let generated = build_config(&node, 18080, "1.14.4").unwrap();
        let outbound = &generated.json["outbounds"][0];
        assert_eq!(outbound["type"], "vless");
        assert_eq!(outbound["tls"]["reality"]["public_key"], "PUB");
        assert_eq!(outbound["tls"]["utls"]["fingerprint"], "chrome");
        assert_eq!(outbound["transport"]["type"], "ws");
        assert_eq!(outbound["transport"]["headers"]["Host"], "cdn.example.com");
        assert!(!generated.uses_endpoint);
    }

    #[test]
    fn hysteria2_requires_obfs_password() {
        let mut config = NodeConfig {
            password: Some("pw".into()),
            sni: Some("hy.example.com".into()),
            obfs: Some("salamander".into()),
            ..NodeConfig::default()
        };
        let generated = build_config(
            &node(ProtocolKind::Hysteria2, config.clone()),
            18080,
            "1.14.4",
        );
        assert!(matches!(generated, Err(ConfigError::Invalid(_))));
        config.obfs_password = Some("xyz".into());
        let generated =
            build_config(&node(ProtocolKind::Hysteria2, config), 18080, "1.14.4").unwrap();
        assert_eq!(generated.json["outbounds"][0]["obfs"]["password"], "xyz");
    }

    #[test]
    fn wireguard_uses_endpoint_peer_shape() {
        let generated = build_config(
            &node(
                ProtocolKind::Wireguard,
                NodeConfig {
                    wireguard_private_key: Some("priv".into()),
                    wireguard_peer_public_key: Some("peer".into()),
                    wireguard_address: Some("10.0.0.2/32".into()),
                    wireguard_mtu: Some(1420),
                    ..NodeConfig::default()
                },
            ),
            18080,
            "1.14.4",
        )
        .unwrap();
        assert!(generated.uses_endpoint);
        let endpoint = &generated.json["endpoints"][0];
        assert_eq!(endpoint["type"], "wireguard");
        assert_eq!(endpoint["peers"][0]["public_key"], "peer");
        assert_eq!(endpoint["peers"][0]["address"], "edge.example.com");
        assert_eq!(endpoint["address"][0], "10.0.0.2/32");
    }

    #[test]
    fn openvpn_endpoint_embeds_inline_tls_material() {
        use base64::Engine as _;
        let text = "dev tun\nproto tcp\nremote edge.example.com 443\ncipher AES-128-CBC\ncomp-lzo adaptive\n<ca>\nCA-PEM\n</ca>\n<cert>\nCERT-PEM\n</cert>\n<key>\nKEY-PEM\n</key>\n";
        let encoded = base64::engine::general_purpose::STANDARD.encode(text);
        let generated = build_config(
            &node(
                ProtocolKind::OpenvpnVpngate,
                NodeConfig {
                    openvpn_config_b64: Some(encoded),
                    openvpn_proto: Some("tcp".into()),
                    ..NodeConfig::default()
                },
            ),
            18080,
            "1.14.4",
        )
        .unwrap();
        let endpoint = &generated.json["endpoints"][0];
        assert_eq!(endpoint["type"], "openvpn-client");
        assert_eq!(endpoint["tls"]["certificate"][0], "CA-PEM");
        assert_eq!(endpoint["tls"]["client_key"][0], "KEY-PEM");
        assert_eq!(endpoint["data_ciphers"][0], "AES-128-CBC");
        assert_eq!(endpoint["compression_lzo"], "adaptive");
    }

    #[test]
    fn masque_requires_sing_box_1_15() {
        let masque = node(
            ProtocolKind::Masque,
            NodeConfig {
                username: Some("user".into()),
                password: Some("pass".into()),
                sni: Some("warp.example.com".into()),
                ..NodeConfig::default()
            },
        );
        assert!(matches!(
            build_config(&masque, 18080, "1.14.4"),
            Err(ConfigError::Unsupported(_))
        ));
        let generated = build_config(&masque, 18080, "1.15.0").unwrap();
        assert_eq!(generated.json["endpoints"][0]["type"], "masque-client");
    }

    #[test]
    fn version_comparisons_are_robust() {
        assert!(version_at_least("sing-box version 1.14.4", 1, 14));
        assert!(version_at_least("sing-box version 1.15.0-beta.3", 1, 15));
        assert!(!version_at_least("sing-box version 1.13.9", 1, 14));
        assert!(!version_at_least("unknown", 1, 14));
    }
}
