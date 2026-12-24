use std::fmt;
use std::str::FromStr;

use base64::Engine as _;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

pub const MANIFEST_SCHEMA_VERSION: u16 = 1;

pub const SIGNING_PUBLIC_KEY_HEX: &str =
    "71026b68235bc49fc4791c82aef4b6b3ca120d8dc3c4b2c86addc90aa5216e86";

pub const MAX_NODES_PER_LOCATION: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolKind {
    Masque,
    Wireguard,
    VlessReality,
    Hysteria2,
    Tuic,
    Shadowsocks,
    Trojan,
    OpenvpnVpngate,
}

impl ProtocolKind {
    pub const ALL: [ProtocolKind; 8] = [
        ProtocolKind::Masque,
        ProtocolKind::Wireguard,
        ProtocolKind::VlessReality,
        ProtocolKind::Hysteria2,
        ProtocolKind::Tuic,
        ProtocolKind::Shadowsocks,
        ProtocolKind::Trojan,
        ProtocolKind::OpenvpnVpngate,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            ProtocolKind::Masque => "masque",
            ProtocolKind::Wireguard => "wireguard",
            ProtocolKind::VlessReality => "vless_reality",
            ProtocolKind::Hysteria2 => "hysteria2",
            ProtocolKind::Tuic => "tuic",
            ProtocolKind::Shadowsocks => "shadowsocks",
            ProtocolKind::Trojan => "trojan",
            ProtocolKind::OpenvpnVpngate => "openvpn_vpngate",
        }
    }

    pub const fn stealth_weight(self) -> f32 {
        match self {
            ProtocolKind::VlessReality => 1.0,
            ProtocolKind::Hysteria2 => 0.96,
            ProtocolKind::Wireguard => 0.92,
            ProtocolKind::Masque => 0.90,
            ProtocolKind::Tuic => 0.82,
            ProtocolKind::Trojan => 0.66,
            ProtocolKind::Shadowsocks => 0.56,
            ProtocolKind::OpenvpnVpngate => 0.40,
        }
    }
}

impl fmt::Display for ProtocolKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ProtocolKind {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        ProtocolKind::ALL
            .iter()
            .copied()
            .find(|kind| kind.as_str() == value)
            .ok_or_else(|| format!("unknown protocol kind: {value}"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocationTier {
    Tier1,
    Tier2,
    Tier3,
    Tier4,
}

impl LocationTier {
    pub const fn as_u8(self) -> u8 {
        match self {
            LocationTier::Tier1 => 1,
            LocationTier::Tier2 => 2,
            LocationTier::Tier3 => 3,
            LocationTier::Tier4 => 4,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            LocationTier::Tier1 => "Tier 1",
            LocationTier::Tier2 => "Tier 2",
            LocationTier::Tier3 => "Tier 3",
            LocationTier::Tier4 => "Tier 4",
        }
    }
}

impl fmt::Display for LocationTier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sni: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alpn: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_header: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reality_public_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reality_short_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obfs: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obfs_password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insecure: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_opts: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub congestion_control: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up_mbps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub down_mbps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openvpn_config_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openvpn_proto: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wireguard_private_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wireguard_peer_public_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wireguard_preshared_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wireguard_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wireguard_mtu: Option<u16>,
}

pub fn node_stealth_capable(protocol: ProtocolKind, config: &NodeConfig) -> bool {
    if config.insecure == Some(true) {
        return false;
    }
    match protocol {
        ProtocolKind::VlessReality => {
            config
                .reality_public_key
                .as_deref()
                .is_some_and(|value| !value.is_empty())
                || config.tls == Some(true)
        }
        ProtocolKind::Hysteria2 | ProtocolKind::Tuic | ProtocolKind::Trojan => true,
        ProtocolKind::Shadowsocks => config
            .method
            .as_deref()
            .is_some_and(|method| method.starts_with("2022-")),
        ProtocolKind::Wireguard | ProtocolKind::Masque | ProtocolKind::OpenvpnVpngate => false,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EndpointNode {
    pub id: String,
    pub host: String,
    pub port: u16,
    pub protocol: ProtocolKind,
    pub display_name: String,
    pub credential_hash: String,
    pub latency_ms: u32,
    #[serde(default)]
    pub ci_latency_ms: u32,
    #[serde(default)]
    pub median_rtt_ms: u32,
    pub jitter_ms: u32,
    pub uptime_ratio: f32,
    pub packet_stability: f32,
    pub quality_score: f32,
    #[serde(default)]
    pub throughput_kbps: u32,
    #[serde(default)]
    pub stealth_capable: bool,
    pub exit_ip: String,
    pub verified_at: u64,
    #[serde(default)]
    pub config: NodeConfig,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub transport: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub asn_group: String,
    #[serde(default)]
    pub tspu_throttled_asn: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocationBucket {
    pub country_code: String,
    pub country_name: String,
    pub city: String,
    pub tier: LocationTier,
    pub nodes: Vec<EndpointNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub schema_version: u16,
    pub generated_at: u64,
    pub expires_at: u64,
    pub key_id: String,
    pub total_locations: u32,
    pub total_nodes: u32,
    pub locations: Vec<LocationBucket>,
}

impl Manifest {
    pub fn best_latency_ms(&self) -> Option<u32> {
        self.locations
            .iter()
            .flat_map(|location| location.nodes.iter())
            .map(|node| node.latency_ms)
            .min()
    }
}

#[derive(Debug, Error)]
pub enum ManifestError {
    #[error("signature is not valid base64: {0}")]
    SignatureEncoding(#[from] base64::DecodeError),
    #[error("public key is not valid 32-byte hex: {0}")]
    PublicKeyEncoding(String),
    #[error("signature does not verify against the embedded public key")]
    InvalidSignature,
    #[error("manifest JSON is malformed: {0}")]
    Json(#[from] serde_json::Error),
    #[error("manifest failed validation: {0}")]
    Validation(String),
}

pub fn signing_key_id_hex(public_key: &[u8; 32]) -> String {
    let digest = Sha256::digest(public_key);
    hex::encode(&digest[..8])
}

pub fn signing_key_id(public_key_hex: &str) -> Result<String, ManifestError> {
    let key = parse_public_key(public_key_hex)?;
    Ok(signing_key_id_hex(key.as_bytes()))
}

fn parse_public_key(public_key_hex: &str) -> Result<VerifyingKey, ManifestError> {
    let raw = hex::decode(public_key_hex.trim())
        .map_err(|err| ManifestError::PublicKeyEncoding(err.to_string()))?;
    let bytes: [u8; 32] = raw
        .try_into()
        .map_err(|_| ManifestError::PublicKeyEncoding("expected 32 bytes".into()))?;
    VerifyingKey::from_bytes(&bytes)
        .map_err(|err| ManifestError::PublicKeyEncoding(err.to_string()))
}

pub fn decode_signature(signature_b64: &str) -> Result<Signature, ManifestError> {
    let raw = base64::engine::general_purpose::STANDARD.decode(signature_b64.trim().as_bytes())?;
    Signature::from_slice(&raw).map_err(|_| ManifestError::InvalidSignature)
}

pub fn verify_signed_manifest_with_key(
    manifest_json: &[u8],
    signature_b64: &str,
    public_key_hex: &str,
) -> Result<Manifest, ManifestError> {
    let key = parse_public_key(public_key_hex)?;
    let signature = decode_signature(signature_b64)?;
    key.verify_strict(manifest_json, &signature)
        .map_err(|_| ManifestError::InvalidSignature)?;

    let manifest: Manifest = serde_json::from_slice(manifest_json)?;
    manifest.validate(Some(&signing_key_id_hex(key.as_bytes())))?;
    Ok(manifest)
}

pub fn verify_signed_manifest(
    manifest_json: &[u8],
    signature_b64: &str,
) -> Result<Manifest, ManifestError> {
    verify_signed_manifest_with_key(manifest_json, signature_b64, SIGNING_PUBLIC_KEY_HEX)
}

impl Manifest {
    pub fn validate(&self, expected_key_id: Option<&str>) -> Result<(), ManifestError> {
        if self.schema_version != MANIFEST_SCHEMA_VERSION {
            return Err(ManifestError::Validation(format!(
                "unsupported schema_version {} (expected {})",
                self.schema_version, MANIFEST_SCHEMA_VERSION
            )));
        }
        if self.expires_at < self.generated_at {
            return Err(ManifestError::Validation(
                "expires_at precedes generated_at".into(),
            ));
        }
        if self.key_id.len() != 16 || !self.key_id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(ManifestError::Validation(
                "key_id must be 16 hex chars".into(),
            ));
        }
        if let Some(expected) = expected_key_id {
            if self.key_id != expected {
                return Err(ManifestError::Validation(format!(
                    "key_id {} does not match signing key {}",
                    self.key_id, expected
                )));
            }
        }
        if self.total_locations as usize != self.locations.len() {
            return Err(ManifestError::Validation(
                "total_locations does not match locations[]".into(),
            ));
        }

        let mut total_nodes = 0usize;
        let mut seen_locations = std::collections::HashSet::new();
        let mut seen_ids = std::collections::HashSet::new();

        for location in &self.locations {
            if location.country_code.len() != 2
                || !location
                    .country_code
                    .bytes()
                    .all(|b| b.is_ascii_uppercase())
            {
                return Err(ManifestError::Validation(format!(
                    "invalid country_code {:?}",
                    location.country_code
                )));
            }
            if location.city.trim().is_empty() || location.country_name.trim().is_empty() {
                return Err(ManifestError::Validation(
                    "city and country_name are required".into(),
                ));
            }
            if !seen_locations.insert((location.country_code.as_str(), location.city.as_str())) {
                return Err(ManifestError::Validation(
                    "duplicate country/city bucket".into(),
                ));
            }
            if location.nodes.is_empty() || location.nodes.len() > MAX_NODES_PER_LOCATION {
                return Err(ManifestError::Validation(format!(
                    "bucket {} {} must hold 1..={} nodes",
                    location.country_code, location.city, MAX_NODES_PER_LOCATION
                )));
            }
            for node in &location.nodes {
                total_nodes += 1;
                if node.id.trim().is_empty() || !seen_ids.insert(node.id.as_str()) {
                    return Err(ManifestError::Validation(
                        "node ids must be non-empty and unique".into(),
                    ));
                }
                if node.host.trim().is_empty() || node.port == 0 {
                    return Err(ManifestError::Validation("invalid node endpoint".into()));
                }
                if node.credential_hash.len() != 64
                    || !node.credential_hash.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    return Err(ManifestError::Validation(
                        "credential_hash must be 64 hex chars".into(),
                    ));
                }
                if !(0.0..=1.0).contains(&node.uptime_ratio)
                    || !(0.0..=1.0).contains(&node.packet_stability)
                    || !(0.0..=1.0).contains(&node.quality_score)
                {
                    return Err(ManifestError::Validation(format!(
                        "node {} has a score outside 0..=1",
                        node.id
                    )));
                }
                if node.latency_ms == 0 || node.latency_ms > 20_000 {
                    return Err(ManifestError::Validation(format!(
                        "node {} latency out of range",
                        node.id
                    )));
                }
                if node.ci_latency_ms > 20_000 {
                    return Err(ManifestError::Validation(format!(
                        "node {} ci_latency_ms out of range",
                        node.id
                    )));
                }
                if node.jitter_ms > 5_000 {
                    return Err(ManifestError::Validation(format!(
                        "node {} jitter out of range",
                        node.id
                    )));
                }
                if node.config.insecure == Some(true) {
                    return Err(ManifestError::Validation(format!(
                        "node {} requests insecure TLS; the zero-MITM gate forbids it",
                        node.id
                    )));
                }
            }
        }

        if self.total_nodes as usize != total_nodes {
            return Err(ManifestError::Validation(
                "total_nodes does not match nodes[]".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    pub(crate) const TEST_SEED: [u8; 32] = [7u8; 32];

    pub(crate) fn sample_manifest() -> Manifest {
        Manifest {
            schema_version: MANIFEST_SCHEMA_VERSION,
            generated_at: 1_800_000_000,
            expires_at: 1_800_007_200,
            key_id: signing_key_id_hex(
                &SigningKey::from_bytes(&TEST_SEED)
                    .verifying_key()
                    .to_bytes(),
            ),
            total_locations: 1,
            total_nodes: 1,
            locations: vec![LocationBucket {
                country_code: "DE".into(),
                country_name: "Germany".into(),
                city: "Frankfurt".into(),
                tier: LocationTier::Tier1,
                nodes: vec![EndpointNode {
                    id: "node-de-fra-1".into(),
                    host: "198.51.100.10".into(),
                    port: 443,
                    protocol: ProtocolKind::VlessReality,
                    display_name: "DE · Frankfurt · Reality".into(),
                    credential_hash: "a".repeat(64),
                    latency_ms: 42,
                    ci_latency_ms: 42,
                    median_rtt_ms: 42,
                    jitter_ms: 3,
                    uptime_ratio: 0.998,
                    packet_stability: 0.97,
                    quality_score: 0.94,
                    throughput_kbps: 0,
                    stealth_capable: true,
                    exit_ip: "203.0.113.7".into(),
                    verified_at: 1_800_000_000,
                    config: NodeConfig {
                        uuid: Some("7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90".into()),
                        tls: Some(true),
                        sni: Some("www.example.com".into()),
                        reality_public_key: Some("pubkey".into()),
                        reality_short_id: Some("ab12".into()),
                        ..NodeConfig::default()
                    },
                    transport: String::new(),
                    asn_group: String::new(),
                    tspu_throttled_asn: false,
                }],
            }],
        }
    }

    pub(crate) fn sign(bytes: &[u8]) -> String {
        let key = SigningKey::from_bytes(&TEST_SEED);
        base64::engine::general_purpose::STANDARD.encode(key.sign(bytes).to_bytes())
    }

    pub(crate) fn test_public_hex() -> String {
        hex::encode(
            SigningKey::from_bytes(&TEST_SEED)
                .verifying_key()
                .to_bytes(),
        )
    }

    fn signed_json(manifest: &Manifest) -> (Vec<u8>, String) {
        let bytes = serde_json::to_vec(manifest).unwrap();
        let signature = sign(&bytes);
        (bytes, signature)
    }

    #[test]
    fn signed_manifest_round_trip() {
        let manifest = sample_manifest();
        let (bytes, signature) = signed_json(&manifest);
        let verified =
            verify_signed_manifest_with_key(&bytes, &signature, &test_public_hex()).unwrap();
        assert_eq!(verified.total_nodes, 1);
        assert_eq!(verified.locations[0].city, "Frankfurt");
        assert_eq!(verified.locations[0].tier, LocationTier::Tier1);
        assert_eq!(verified.key_id, manifest.key_id);
    }

    #[test]
    fn tampered_payload_is_rejected() {
        let manifest = sample_manifest();
        let (mut bytes, signature) = signed_json(&manifest);
        let position = bytes.len() / 2;
        bytes[position] ^= 0x01;
        let error =
            verify_signed_manifest_with_key(&bytes, &signature, &test_public_hex()).unwrap_err();
        assert!(matches!(error, ManifestError::InvalidSignature));
    }

    #[test]
    fn wrong_key_is_rejected() {
        let manifest = sample_manifest();
        let (bytes, signature) = signed_json(&manifest);
        let other = SigningKey::from_bytes(&[9u8; 32]).verifying_key();
        let error =
            verify_signed_manifest_with_key(&bytes, &signature, &hex::encode(other.to_bytes()))
                .unwrap_err();
        assert!(matches!(error, ManifestError::InvalidSignature));
    }

    #[test]
    fn key_id_mismatch_is_rejected() {
        let mut manifest = sample_manifest();
        manifest.key_id = "0000000000000000".into();
        let (bytes, signature) = signed_json(&manifest);
        let error =
            verify_signed_manifest_with_key(&bytes, &signature, &test_public_hex()).unwrap_err();
        assert!(matches!(error, ManifestError::Validation(_)));
    }

    #[test]
    fn schema_version_is_enforced() {
        let mut manifest = sample_manifest();
        manifest.schema_version = 99;
        let (bytes, signature) = signed_json(&manifest);
        let error =
            verify_signed_manifest_with_key(&bytes, &signature, &test_public_hex()).unwrap_err();
        assert!(matches!(error, ManifestError::Validation(_)));
    }

    #[test]
    fn bucket_cap_is_enforced() {
        let mut manifest = sample_manifest();
        let template = manifest.locations[0].nodes[0].clone();
        while manifest.locations[0].nodes.len() <= MAX_NODES_PER_LOCATION {
            let mut node = template.clone();
            node.id = format!("extra-{}", manifest.locations[0].nodes.len());
            manifest.locations[0].nodes.push(node);
        }
        manifest.total_nodes = manifest.locations[0].nodes.len() as u32;
        let (bytes, signature) = signed_json(&manifest);
        let error =
            verify_signed_manifest_with_key(&bytes, &signature, &test_public_hex()).unwrap_err();
        assert!(matches!(error, ManifestError::Validation(_)));
    }

    #[test]
    fn every_protocol_round_trips_as_snake_case() {
        for protocol in ProtocolKind::ALL {
            let json = serde_json::to_string(&protocol).unwrap();
            assert_eq!(json, format!("\"{}\"", protocol.as_str()));
            let parsed: ProtocolKind = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, protocol);
            assert_eq!(
                protocol.to_string().parse::<ProtocolKind>().unwrap(),
                protocol
            );
        }
    }

    #[test]
    fn stealth_weights_follow_product_order() {
        let weights: Vec<f32> = [
            ProtocolKind::VlessReality,
            ProtocolKind::Hysteria2,
            ProtocolKind::Wireguard,
            ProtocolKind::Masque,
            ProtocolKind::Tuic,
            ProtocolKind::Trojan,
            ProtocolKind::Shadowsocks,
            ProtocolKind::OpenvpnVpngate,
        ]
        .iter()
        .map(|protocol| protocol.stealth_weight())
        .collect();
        assert!(weights.windows(2).all(|pair| pair[0] > pair[1]));
    }

    #[test]
    fn insecure_tls_nodes_are_rejected_by_the_manifest_gate() {
        let mut manifest = sample_manifest();
        manifest.locations[0].nodes[0].config.insecure = Some(true);
        let (bytes, signature) = signed_json(&manifest);
        let error =
            verify_signed_manifest_with_key(&bytes, &signature, &test_public_hex()).unwrap_err();
        assert!(matches!(error, ManifestError::Validation(_)));
        assert!(node_stealth_capable(
            ProtocolKind::VlessReality,
            &NodeConfig {
                reality_public_key: Some("PUB".into()),
                ..NodeConfig::default()
            }
        ));
        assert!(!node_stealth_capable(
            ProtocolKind::Wireguard,
            &NodeConfig::default()
        ));
        assert!(node_stealth_capable(
            ProtocolKind::Shadowsocks,
            &NodeConfig {
                method: Some("2022-blake3-aes-128-gcm".into()),
                ..NodeConfig::default()
            }
        ));
        assert!(!node_stealth_capable(
            ProtocolKind::Shadowsocks,
            &NodeConfig {
                method: Some("aes-256-gcm".into()),
                ..NodeConfig::default()
            }
        ));
    }

    #[test]
    fn embedded_public_key_parses() {
        let key_id = signing_key_id(SIGNING_PUBLIC_KEY_HEX).unwrap();
        assert_eq!(key_id.len(), 16);
        assert!(key_id.bytes().all(|b| b.is_ascii_hexdigit()));
    }
}
