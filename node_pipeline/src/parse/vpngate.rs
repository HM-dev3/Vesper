use std::collections::HashSet;

use anyhow::Result;
use vpn_core::{NodeConfig, ProtocolKind};

use super::{decode_base64_flexible, NodeDraft, ParseOutcome};

struct OpenVpnConfig {
    host: String,
    port: u16,
    network: String,
}

pub fn parse_csv(
    text: &str,
    limit: usize,
    source_id: &str,
    source_rank: usize,
    allowed: Option<&HashSet<ProtocolKind>>,
) -> Result<ParseOutcome> {
    let mut outcome = ParseOutcome::default();

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('*') || line.starts_with('#') {
            continue;
        }
        let Some((head, payload)) = line.rsplit_once(',') else {
            outcome.invalid += 1;
            continue;
        };
        let columns: Vec<&str> = head.splitn(7, ',').collect();
        if columns.len() < 7 {
            outcome.invalid += 1;
            continue;
        }
        let country = columns[5].trim();

        let Some(bytes) = decode_base64_flexible(payload) else {
            outcome.invalid += 1;
            continue;
        };
        let config_text = String::from_utf8_lossy(&bytes);
        let Some(openvpn) = parse_openvpn_config(&config_text) else {
            outcome.invalid += 1;
            continue;
        };

        let config = NodeConfig {
            tls: Some(true),
            openvpn_config_b64: Some(payload.trim().to_string()),
            openvpn_proto: Some(openvpn.network.clone()),
            ..NodeConfig::default()
        };
        let name = Some(format!("{country} · VPNGate"));
        match NodeDraft::new(
            source_id,
            source_rank,
            &openvpn.host,
            openvpn.port,
            ProtocolKind::OpenvpnVpngate,
            name,
            config,
        ) {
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
            Err(_) => outcome.invalid += 1,
        }
    }
    Ok(outcome)
}

fn parse_openvpn_config(config: &str) -> Option<OpenVpnConfig> {
    let mut host = None;
    let mut port = None;
    let mut network = "udp".to_string();

    for line in config.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("remote ") {
            let mut parts = rest.split_whitespace();
            if let (Some(candidate_host), Some(candidate_port)) = (parts.next(), parts.next()) {
                host = Some(candidate_host.to_string());
                port = candidate_port
                    .parse::<u16>()
                    .ok()
                    .filter(|value| *value > 0);
            }
        } else if let Some(rest) = line.strip_prefix("proto ") {
            network = match rest.trim() {
                "tcp" | "tcp-client" | "tcp4" | "tcp6" => "tcp".to_string(),
                _ => "udp".to_string(),
            };
        }
    }

    if !config.contains("<ca>")
        || !config.contains("</ca>")
        || !config.contains("<cert>")
        || !config.contains("<key>")
    {
        return None;
    }

    Some(OpenVpnConfig {
        host: host?,
        port: port?,
        network,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;

    fn sample_config(proto: &str, port: u16) -> String {
        format!(
            "dev tun\nproto {proto}\nremote vpn.example.net {port}\ncipher AES-128-CBC\nauth SHA1\n<ca>\n-----BEGIN CERTIFICATE-----\nAAA\n-----END CERTIFICATE-----\n</ca>\n<cert>\n-----BEGIN CERTIFICATE-----\nBBB\n-----END CERTIFICATE-----\n</cert>\n<key>\n-----BEGIN PRIVATE KEY-----\nCCC\n-----END PRIVATE KEY-----\n</key>\n"
        )
    }

    #[test]
    fn parses_vpngate_csv_with_messy_operator_fields() {
        let encoded = base64::engine::general_purpose::STANDARD.encode(sample_config("tcp", 443));
        let csv = format!(
            "*vpn_servers\n#HostName,IP,Score,Ping,Speed,CountryLong,CountryShort,NumVpnSessions,Uptime,TotalUsers,TotalTraffic,LogType,Operator,Message,OpenVPN_ConfigData_Base64\npublic-vpn-1,203.0.113.9,100,20,1000,Japan,JP,10,99,100,200,1,Yamada, Tokyo, JP,{encoded}\n*"
        );
        let outcome = parse_csv(&csv, 10, "vpngate", 0, None).unwrap();
        assert_eq!(outcome.nodes.len(), 1);
        let node = &outcome.nodes[0];
        assert_eq!(node.protocol, ProtocolKind::OpenvpnVpngate);
        assert_eq!(node.host, "vpn.example.net");
        assert_eq!(node.port, 443);
        assert_eq!(node.config.openvpn_proto.as_deref(), Some("tcp"));
        assert!(node.config.openvpn_config_b64.is_some());
        assert_eq!(node.name.as_deref(), Some("Japan · VPNGate"));
    }

    #[test]
    fn rejects_vpngate_rows_without_inline_tls_material() {
        let encoded = base64::engine::general_purpose::STANDARD
            .encode("dev tun\nproto udp\nremote 203.0.113.1 1194\n");
        let csv = format!("h,203.0.113.1,1,1,1,Nowhere,ZZ,0,0,0,0,1,op,msg,{encoded}\n");
        let outcome = parse_csv(&csv, 10, "vpngate", 0, None).unwrap();
        assert!(outcome.nodes.is_empty());
        assert_eq!(outcome.invalid, 1);
    }

    #[test]
    fn proto_variants_normalize_to_tcp_or_udp() {
        assert_eq!(
            parse_openvpn_config(&sample_config("tcp-client", 443))
                .unwrap()
                .network,
            "tcp"
        );
        assert_eq!(
            parse_openvpn_config(&sample_config("udp4", 1194))
                .unwrap()
                .network,
            "udp"
        );
    }
}
