pub mod clash;
pub mod uri;
pub mod vpngate;

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use vpn_core::uri::{credential_hash, is_uuid};
pub(crate) use vpn_core::uri::{decode_base64_flexible, normalize_host};
use vpn_core::{NodeConfig, ProtocolKind};

use crate::config::SourceKind;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeDraft {
    pub source_id: String,
    pub source_rank: usize,
    pub host: String,
    pub port: u16,
    pub protocol: ProtocolKind,
    pub name: Option<String>,
    pub config: NodeConfig,
}

#[derive(Debug, thiserror::Error)]
pub enum DraftError {
    #[error("{0}")]
    Invalid(&'static str),
}

impl NodeDraft {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        source_id: &str,
        source_rank: usize,
        host: &str,
        port: u16,
        protocol: ProtocolKind,
        name: Option<String>,
        config: NodeConfig,
    ) -> Result<Self, DraftError> {
        let host = normalize_host(host).map_err(DraftError::Invalid)?;
        if port == 0 {
            return Err(DraftError::Invalid("port must be non-zero"));
        }
        validate_credentials(protocol, &config)?;
        let name = name
            .map(|value| value.trim().chars().take(80).collect::<String>())
            .filter(|value| !value.is_empty());
        Ok(Self {
            source_id: source_id.to_string(),
            source_rank,
            host,
            port,
            protocol,
            name,
            config,
        })
    }

    pub fn credential_hash(&self) -> String {
        credential_hash(self.protocol, &self.config)
    }

    pub fn dedup_key(&self) -> String {
        format!(
            "{}|{}|{}|{}",
            self.host,
            self.port,
            self.protocol.as_str(),
            self.credential_hash()
        )
    }

    pub fn node_id(&self) -> String {
        let digest = Sha256::digest(self.dedup_key().as_bytes());
        hex::encode(&digest[..8])
    }

    pub fn richness(&self) -> usize {
        let config = &self.config;
        [
            config.uuid.is_some(),
            config.password.is_some(),
            config.username.is_some(),
            config.method.is_some(),
            config.tls.is_some(),
            config.sni.is_some(),
            !config.alpn.is_empty(),
            config.network.is_some(),
            config.path.is_some(),
            config.host_header.is_some(),
            config.service_name.is_some(),
            config.flow.is_some(),
            config.fingerprint.is_some(),
            config.reality_public_key.is_some(),
            config.reality_short_id.is_some(),
            config.obfs.is_some(),
            config.plugin.is_some(),
            config.openvpn_config_b64.is_some(),
            config.wireguard_private_key.is_some(),
            config.congestion_control.is_some(),
        ]
        .iter()
        .filter(|present| **present)
        .count()
    }
}

fn validate_credentials(protocol: ProtocolKind, config: &NodeConfig) -> Result<(), DraftError> {
    if config.insecure == Some(true) {
        return Err(DraftError::Invalid(
            "insecure TLS (allowInsecure / skip-cert-verify) is forbidden",
        ));
    }
    let non_empty = |value: &Option<String>| value.as_deref().is_some_and(|text| !text.is_empty());
    match protocol {
        ProtocolKind::VlessReality => {
            if !non_empty(&config.uuid) || !is_uuid(config.uuid.as_deref().unwrap_or("")) {
                return Err(DraftError::Invalid("VLESS requires a valid UUID"));
            }
            if config
                .reality_public_key
                .as_deref()
                .is_some_and(str::is_empty)
            {
                return Err(DraftError::Invalid("REALITY public key is empty"));
            }
        }
        ProtocolKind::Hysteria2 | ProtocolKind::Trojan => {
            if !non_empty(&config.password) {
                return Err(DraftError::Invalid("password is required"));
            }
        }
        ProtocolKind::Tuic => {
            if !non_empty(&config.uuid) || !non_empty(&config.password) {
                return Err(DraftError::Invalid("TUIC requires UUID and password"));
            }
        }
        ProtocolKind::Shadowsocks => {
            if !non_empty(&config.method) || !non_empty(&config.password) {
                return Err(DraftError::Invalid(
                    "Shadowsocks requires method and password",
                ));
            }
            let method = config.method.as_deref().unwrap_or("").to_ascii_lowercase();
            let strong = matches!(
                method.as_str(),
                "aes-128-gcm"
                    | "aes-256-gcm"
                    | "chacha20-ietf-poly1305"
                    | "xchacha20-ietf-poly1305"
                    | "2022-blake3-aes-128-gcm"
                    | "2022-blake3-aes-256-gcm"
                    | "2022-blake3-chacha20-poly1305"
            );
            if !strong {
                return Err(DraftError::Invalid(
                    "legacy or weak Shadowsocks ciphers are not allowed",
                ));
            }
        }
        ProtocolKind::Wireguard => {
            if !non_empty(&config.wireguard_private_key)
                || !non_empty(&config.wireguard_peer_public_key)
            {
                return Err(DraftError::Invalid(
                    "WireGuard requires private and peer keys",
                ));
            }
        }
        ProtocolKind::Masque => {}
        ProtocolKind::OpenvpnVpngate => {
            if !non_empty(&config.openvpn_config_b64) {
                return Err(DraftError::Invalid("OpenVPN config payload is required"));
            }
        }
    }
    Ok(())
}

#[derive(Debug, Default)]
pub struct ParseOutcome {
    pub nodes: Vec<NodeDraft>,
    pub invalid: u64,
    pub unsupported: u64,
    pub ignored: u64,
    pub limit_hit: bool,
    pub protocol_counts: BTreeMap<String, u64>,
}

impl ParseOutcome {
    fn push(&mut self, node: NodeDraft, limit: usize) -> bool {
        *self
            .protocol_counts
            .entry(node.protocol.as_str().to_string())
            .or_default() += 1;
        self.nodes.push(node);
        limit > 0 && self.nodes.len() >= limit
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LineError {
    #[error("unsupported protocol")]
    Unsupported,
    #[error("{0}")]
    Invalid(String),
}

enum FeedText {
    UriList(String),
    Yaml(String),
}

fn decode_feed(raw: &[u8], kind: SourceKind) -> Result<FeedText> {
    let text = String::from_utf8(raw.to_vec())
        .map(|text| text.trim_start_matches('\u{feff}').to_string())
        .map_err(|_| anyhow::anyhow!("feed is not UTF-8"))?;
    match kind {
        SourceKind::VpngateCsv => Ok(FeedText::UriList(text)),
        SourceKind::ClashYaml => Ok(FeedText::Yaml(text)),
        SourceKind::UriList => Ok(FeedText::UriList(text)),
        SourceKind::Base64 => decode_to_feed(&text)
            .ok_or_else(|| anyhow::anyhow!("base64 feed did not decode to URIs or Clash YAML")),
        SourceKind::Auto => {
            if looks_like_yaml(&text) {
                Ok(FeedText::Yaml(text))
            } else if text.contains("://") {
                Ok(FeedText::UriList(text))
            } else {
                decode_to_feed(&text).ok_or_else(|| anyhow::anyhow!("unrecognized feed encoding"))
            }
        }
    }
}

fn decode_to_feed(text: &str) -> Option<FeedText> {
    let decoded = decode_base64_flexible(text)?;
    let decoded = String::from_utf8(decoded).ok()?;
    if looks_like_yaml(&decoded) {
        Some(FeedText::Yaml(decoded))
    } else if decoded.contains("://") {
        Some(FeedText::UriList(decoded))
    } else {
        None
    }
}

fn looks_like_yaml(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .is_some_and(|line| {
            line.starts_with("port:")
                || line.starts_with("proxies:")
                || line.starts_with("mixed-port:")
        })
}

pub fn parse_feed(
    raw: &[u8],
    kind: SourceKind,
    limit: usize,
    source_id: &str,
    source_rank: usize,
    allowed: Option<&HashSet<ProtocolKind>>,
) -> Result<ParseOutcome> {
    let feed = decode_feed(raw, kind)?;
    let effective_limit = if limit == 0 { usize::MAX } else { limit };
    match feed {
        FeedText::Yaml(text) => {
            clash::parse_yaml(&text, effective_limit, source_id, source_rank, allowed)
        }
        FeedText::UriList(text) => {
            if kind == SourceKind::VpngateCsv {
                vpngate::parse_csv(&text, effective_limit, source_id, source_rank, allowed)
            } else {
                parse_uri_list(&text, effective_limit, source_id, source_rank, allowed)
            }
        }
    }
}

pub fn parse_uri_list(
    text: &str,
    limit: usize,
    source_id: &str,
    source_rank: usize,
    allowed: Option<&HashSet<ProtocolKind>>,
) -> Result<ParseOutcome> {
    let mut outcome = ParseOutcome::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty()
            || line.starts_with('#')
            || line.starts_with("//")
            || line.starts_with(';')
            || line.starts_with('*')
        {
            continue;
        }
        if !line.contains("://") {
            if line.len() > 12 && !line.contains(' ') {
                outcome.invalid += 1;
            } else {
                outcome.ignored += 1;
            }
            continue;
        }
        match uri::parse_uri(line, source_id, source_rank) {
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

pub fn dedupe(nodes: Vec<NodeDraft>) -> (Vec<NodeDraft>, usize) {
    let mut positions: HashMap<String, usize> = HashMap::new();
    let mut unique: Vec<NodeDraft> = Vec::with_capacity(nodes.len());
    let mut duplicates = 0usize;
    for node in nodes {
        let key = node.dedup_key();
        match positions.get(&key) {
            Some(index) => {
                duplicates += 1;
                if unique[*index].richness() < node.richness() {
                    unique[*index] = node;
                }
            }
            None => {
                positions.insert(key, unique.len());
                unique.push(node);
            }
        }
    }
    (unique, duplicates)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(host: &str, rich: bool) -> NodeDraft {
        NodeDraft::new(
            "test",
            0,
            host,
            443,
            ProtocolKind::Trojan,
            None,
            NodeConfig {
                password: Some("secret".into()),
                sni: rich.then(|| "example.com".into()),
                ..NodeConfig::default()
            },
        )
        .unwrap()
    }

    #[test]
    fn host_normalization_handles_domains_and_ipv6() {
        assert_eq!(normalize_host("Example.COM.").unwrap(), "example.com");
        assert_eq!(normalize_host("2001:0db8::1").unwrap(), "2001:db8::1");
        assert!(normalize_host("bad host").is_err());
        assert!(normalize_host("-bad.example").is_err());
    }

    #[test]
    fn dedupe_prefers_the_richer_duplicate() {
        let nodes = vec![draft("example.com", false), draft("EXAMPLE.com", true)];
        let (unique, duplicated) = dedupe(nodes);
        assert_eq!(duplicated, 1);
        assert_eq!(unique.len(), 1);
        assert_eq!(unique[0].config.sni.as_deref(), Some("example.com"));
    }

    #[test]
    fn node_ids_and_credential_hashes_are_stable_and_distinct() {
        let first = draft("a.example.com", false);
        let second = draft("b.example.com", false);
        assert_eq!(first.node_id().len(), 16);
        assert_eq!(first.credential_hash().len(), 64);
        assert_ne!(first.node_id(), second.node_id());
        assert_eq!(first.credential_hash(), second.credential_hash());
    }

    #[test]
    fn unsupported_and_malformed_lines_are_counted_separately() {
        let feed = "\n# comment\nvmess://abc\nvless://not-a-uuid@example.com:443\n";
        let outcome = parse_uri_list(feed, 0, "test", 0, None).unwrap();
        assert_eq!(outcome.unsupported, 1);
        assert_eq!(outcome.invalid, 1);
        assert!(outcome.nodes.is_empty());
    }

    #[test]
    fn base64_uri_feed_is_decoded() {
        use base64::engine::general_purpose::STANDARD;
        use base64::Engine as _;
        let plain = "trojan://secret@example.com:443?sni=example.com#Node\n";
        let encoded = STANDARD.encode(plain.as_bytes());
        let outcome =
            parse_feed(encoded.as_bytes(), SourceKind::Base64, 10, "test", 0, None).unwrap();
        assert_eq!(outcome.nodes.len(), 1);
        assert_eq!(outcome.nodes[0].port, 443);
    }

    #[test]
    fn insecure_tls_nodes_are_hard_rejected_at_parse_time() {
        let feed = "trojan://secret@example.com:443?allowInsecure=1#bad\ntrojan://secret@good.example.com:443?allowInsecure=0#good\n";
        let outcome = parse_uri_list(feed, 0, "test", 0, None).unwrap();
        assert_eq!(outcome.nodes.len(), 1);
        assert_eq!(outcome.nodes[0].host, "good.example.com");
        assert_eq!(outcome.invalid, 1);
        let forged = NodeDraft::new(
            "test",
            0,
            "example.com",
            443,
            ProtocolKind::Trojan,
            None,
            NodeConfig {
                password: Some("secret".into()),
                insecure: Some(true),
                ..NodeConfig::default()
            },
        );
        assert!(forged.is_err());
    }

    #[test]
    fn limits_are_enforced() {
        let feed = (0..10)
            .map(|index| format!("trojan://secret{index}@host{index}.example.com:443"))
            .collect::<Vec<_>>()
            .join("\n");
        let outcome = parse_uri_list(&feed, 3, "test", 0, None).unwrap();
        assert_eq!(outcome.nodes.len(), 3);
        assert!(outcome.limit_hit);
    }
}
