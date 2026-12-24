use std::sync::{Arc, Mutex};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use anyhow::{anyhow, bail, Context, Result};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::manifest::{EndpointNode, ProtocolKind};
use crate::models::{PingResult, PrivateImportResult, PrivateServer};
use crate::runtime;
use crate::secrets::{open_secret_store, SecretStore};
use crate::store::Store;
use crate::uri::{credential_hash, parse_import_text, ParsedNode};

const VAULT_KEY_SECRET: &str = "byos-vault-key-v1";
const VAULT_AAD: &[u8] = b"vesper-private-vault-v1";
const MAX_SERVERS: usize = 200;
const MAX_IMPORT: usize = 100;
const MAX_RAW_BYTES: usize = 64 * 1024;
const MAX_LABEL_CHARS: usize = 80;

static VAULT_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VaultDocument {
    version: u8,
    servers: Vec<PrivateServer>,
}

impl Default for VaultDocument {
    fn default() -> Self {
        Self {
            version: 1,
            servers: Vec::new(),
        }
    }
}

struct VaultBackend {
    store: Arc<Store>,
    secrets: Arc<dyn SecretStore>,
}

impl VaultBackend {
    fn open() -> Result<Self> {
        let store = runtime::store()?.clone();
        let secrets = open_secret_store(&runtime::data_dir()?)?;
        Ok(Self { store, secrets })
    }

    fn key(&self) -> Result<[u8; 32]> {
        if let Some(value) = self.secrets.get(VAULT_KEY_SECRET)? {
            let bytes = hex::decode(value.trim()).context("private vault key is not hex")?;
            return bytes
                .as_slice()
                .try_into()
                .map_err(|_| anyhow!("private vault key must be 32 bytes"));
        }
        let mut key = [0u8; 32];
        OsRng.fill_bytes(&mut key);
        self.secrets
            .set(VAULT_KEY_SECRET, &hex::encode(key))
            .context("storing the private vault key in secure storage")?;
        Ok(key)
    }

    fn load(&self) -> Result<Vec<PrivateServer>> {
        let Some((nonce, ciphertext, _)) = self.store.load_private_vault()? else {
            return Ok(Vec::new());
        };
        if nonce.len() != 12 {
            bail!("private vault nonce is malformed");
        }
        let cipher = Aes256Gcm::new_from_slice(&self.key()?).expect("32-byte key");
        let plaintext = cipher
            .decrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &ciphertext,
                    aad: VAULT_AAD,
                },
            )
            .map_err(|_| anyhow!("private vault decryption failed"))?;
        let document: VaultDocument =
            serde_json::from_slice(&plaintext).context("private vault payload is malformed")?;
        if document.version != 1 {
            bail!("unsupported private vault version {}", document.version);
        }
        Ok(document.servers)
    }

    fn save(&self, servers: &[PrivateServer]) -> Result<()> {
        if servers.len() > MAX_SERVERS {
            bail!("private vault is limited to {MAX_SERVERS} servers");
        }
        let document = VaultDocument {
            version: 1,
            servers: servers.to_vec(),
        };
        let plaintext = serde_json::to_vec(&document)?;
        let cipher = Aes256Gcm::new_from_slice(&self.key()?).expect("32-byte key");
        let mut nonce = [0u8; 12];
        OsRng.fill_bytes(&mut nonce);
        let ciphertext = cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &plaintext,
                    aad: VAULT_AAD,
                },
            )
            .map_err(|_| anyhow!("private vault encryption failed"))?;
        self.store
            .save_private_vault(&nonce, &ciphertext, crate::unix_now())
    }
}

fn to_server(parsed: &ParsedNode, raw: &str, label: Option<String>, now: u64) -> PrivateServer {
    let hash = credential_hash(parsed.protocol, &parsed.config);
    let digest = Sha256::digest(
        format!(
            "{}|{}|{}|{}",
            parsed.host,
            parsed.port,
            parsed.protocol.as_str(),
            hash
        )
        .as_bytes(),
    );
    let id = hex::encode(&digest[..8]);
    let display = label
        .map(|value| normalize_label(&value))
        .or_else(|| parsed.name.clone())
        .unwrap_or_else(|| format!("{} · {}", parsed.protocol.as_str(), parsed.host));
    let node = EndpointNode {
        id: id.clone(),
        host: parsed.host.clone(),
        port: parsed.port,
        protocol: parsed.protocol,
        display_name: display.clone(),
        credential_hash: hash,
        latency_ms: 0,
        ci_latency_ms: 0,
        median_rtt_ms: 0,
        jitter_ms: 0,
        uptime_ratio: 0.0,
        packet_stability: 0.0,
        quality_score: 0.6,
        throughput_kbps: 0,
        stealth_capable: crate::manifest::node_stealth_capable(parsed.protocol, &parsed.config),
        exit_ip: String::new(),
        verified_at: 0,
        config: parsed.config.clone(),
        transport: String::new(),
        asn_group: String::new(),
        tspu_throttled_asn: false,
    };
    PrivateServer {
        id,
        label: display,
        raw: raw.to_string(),
        node,
        added_at: now,
        updated_at: now,
        last_probe_at: None,
        last_probe_ms: None,
        last_probe_error: None,
    }
}

fn normalize_label(label: &str) -> String {
    let trimmed: String = label.trim().chars().take(MAX_LABEL_CHARS).collect();
    if trimmed.is_empty() {
        "Private server".into()
    } else {
        trimmed
    }
}

fn validate_raw(raw: &str) -> Result<()> {
    if raw.trim().is_empty() {
        bail!("the server definition is empty");
    }
    if raw.len() > MAX_RAW_BYTES {
        bail!("the server definition exceeds {MAX_RAW_BYTES} bytes");
    }
    Ok(())
}

fn raw_uri(parsed: &ParsedNode) -> Option<String> {
    if parsed.protocol == ProtocolKind::Wireguard {
        return None;
    }
    Some(format!(
        "{}://{}:{}",
        parsed.protocol.as_str(),
        parsed.host,
        parsed.port
    ))
}

pub fn list() -> Result<Vec<PrivateServer>> {
    let _guard = VAULT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    VaultBackend::open()?.load()
}

pub fn import(text: String, label_prefix: Option<String>) -> Result<PrivateImportResult> {
    validate_raw(&text)?;
    let _guard = VAULT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let backend = VaultBackend::open()?;
    let mut servers = backend.load()?;
    let batch = parse_import_text(&text);
    let crate::uri::ImportBatch {
        nodes,
        raw,
        errors: parse_errors,
    } = batch;
    let mut added = 0u32;
    let mut duplicates = 0u32;
    let mut errors = parse_errors;
    let now = crate::unix_now();
    let prefix = label_prefix
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    for (index, parsed) in nodes.into_iter().take(MAX_IMPORT).enumerate() {
        let raw = raw
            .get(index)
            .cloned()
            .or_else(|| raw_uri(&parsed))
            .unwrap_or_else(|| text.clone());
        let label = match (prefix, parsed.name.as_deref()) {
            (Some(prefix), Some(name)) => Some(format!("{prefix} · {name}")),
            (Some(prefix), None) => Some(prefix.to_string()),
            (None, name) => name.map(str::to_string),
        };
        let server = to_server(&parsed, &raw, label, now);
        if let Some(existing) = servers.iter_mut().find(|entry| entry.id == server.id) {
            existing.raw = raw;
            existing.updated_at = now;
            if server.label != existing.label {
                existing.label = server.label.clone();
                existing.node.display_name = server.label;
            }
            duplicates += 1;
            continue;
        }
        if servers.len() >= MAX_SERVERS {
            errors.push(format!(
                "private vault limit of {MAX_SERVERS} servers reached"
            ));
            break;
        }
        servers.push(server);
        added += 1;
    }
    backend.save(&servers)?;
    Ok(PrivateImportResult {
        servers,
        added,
        duplicates,
        errors,
    })
}

pub fn save(id: Option<String>, label: String, raw: String) -> Result<PrivateServer> {
    validate_raw(&raw)?;
    let batch = parse_import_text(&raw);
    let parsed = batch
        .nodes
        .first()
        .ok_or_else(|| anyhow!("the server definition did not contain a supported endpoint"))?;
    let _guard = VAULT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let backend = VaultBackend::open()?;
    let mut servers = backend.load()?;
    let now = crate::unix_now();
    let mut server = to_server(parsed, &raw, Some(label), now);
    match id.filter(|value| !value.trim().is_empty()) {
        Some(id) => {
            let index = servers
                .iter()
                .position(|entry| entry.id == id)
                .ok_or_else(|| anyhow!("private server {id} was not found"))?;
            server.id = id.clone();
            server.node.id = id;
            server.added_at = servers[index].added_at;
            server.last_probe_at = servers[index].last_probe_at;
            server.last_probe_ms = servers[index].last_probe_ms;
            server.last_probe_error = servers[index].last_probe_error.clone();
            server.updated_at = now;
            servers[index] = server.clone();
        }
        None => {
            if servers.iter().any(|entry| entry.id == server.id) {
                bail!("this server already exists in the private vault");
            }
            if servers.len() >= MAX_SERVERS {
                bail!("private vault is limited to {MAX_SERVERS} servers");
            }
            servers.push(server.clone());
        }
    }
    backend.save(&servers)?;
    Ok(server)
}

pub fn delete(id: &str) -> Result<()> {
    let _guard = VAULT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let backend = VaultBackend::open()?;
    let mut servers = backend.load()?;
    let before = servers.len();
    servers.retain(|entry| entry.id != id);
    if servers.len() == before {
        bail!("private server {id} was not found");
    }
    backend.save(&servers)
}

pub async fn probe(id: &str) -> Result<PingResult> {
    let server = {
        let _guard = VAULT_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let backend = VaultBackend::open()?;
        let servers = backend.load()?;
        servers
            .into_iter()
            .find(|entry| entry.id == id)
            .ok_or_else(|| anyhow!("private server {id} was not found"))?
    };
    let result = crate::prober::probe_node(&server.node).await;
    let _guard = VAULT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let backend = VaultBackend::open()?;
    let mut servers = backend.load()?;
    if let Some(entry) = servers.iter_mut().find(|entry| entry.id == id) {
        entry.last_probe_at = Some(crate::unix_now());
        entry.last_probe_ms = result.latency_ms;
        entry.last_probe_error = result.error.clone();
        entry.updated_at = crate::unix_now();
        backend.save(&servers)?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed_trojan() -> ParsedNode {
        crate::uri::parse_uri("trojan://secret@example.com:443?sni=example.com#Test").unwrap()
    }

    #[test]
    fn private_server_ids_are_stable_and_label_is_bounded() {
        let now = 1_700_000_000;
        let parsed = parsed_trojan();
        let first = to_server(&parsed, "trojan://secret@example.com:443", None, now);
        let second = to_server(&parsed, "trojan://secret@example.com:443", None, now);
        assert_eq!(first.id, second.id);
        assert_eq!(first.id.len(), 16);
        assert_eq!(first.node.credential_hash.len(), 64);
        let long = to_server(
            &parsed,
            "trojan://secret@example.com:443",
            Some("x".repeat(200)),
            now,
        );
        assert_eq!(long.label.chars().count(), MAX_LABEL_CHARS);
    }

    #[test]
    fn encrypted_vault_round_trip_does_not_store_credentials_in_plaintext() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(dir.path()).unwrap());
        let backend = VaultBackend {
            store: store.clone(),
            secrets: Arc::new(crate::secrets::MemorySecretStore::default()),
        };
        let parsed = parsed_trojan();
        let server = to_server(
            &parsed,
            "trojan://secret@example.com:443?sni=example.com",
            Some("Test".into()),
            1_700_000_000,
        );
        backend.save(std::slice::from_ref(&server)).unwrap();
        let loaded = backend.load().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, server.id);
        let raw = std::fs::read(store.db_path()).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("secret@example.com"));
    }

    #[test]
    fn import_parsing_accepts_wireguard_conf() {
        let batch = parse_import_text(
            "[Interface]\nPrivateKey = a\nAddress = 10.0.0.2/32\n[Peer]\nPublicKey = b\nEndpoint = wg.example.com:51820\n",
        );
        assert_eq!(batch.nodes.len(), 1);
        assert!(batch.errors.is_empty());
    }
}
