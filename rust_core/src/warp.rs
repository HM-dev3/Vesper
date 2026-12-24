use std::fmt;
use std::sync::Arc;

use anyhow::{bail, Context, Result};
use base64::Engine as _;
use chrono::Utc;
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use x25519_dalek::{PublicKey as X25519PublicKey, StaticSecret};

use crate::secrets::{SecretStore, WARP_DEVICE_KEY};

pub const WARP_API: &str = "https://api.cloudflareclient.com/v0a2158/reg";
pub const WARP_CLIENT_VERSION: &str = "a-6.30-2158";
pub const WARP_USER_AGENT: &str = "okhttp/3.12.1";
pub const DEFAULT_WARP_PORTS: [u16; 7] = [2408, 1701, 500, 4500, 854, 859, 864];

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct WarpEndpoint {
    pub host: String,
    pub port: u16,
}

impl fmt::Debug for WarpEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WarpEndpoint")
            .field("host", &self.host)
            .field("port", &self.port)
            .finish()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct WarpDevice {
    pub device_id: String,
    pub access_token: String,
    pub private_key: String,
    pub public_key: String,
    pub client_id: String,
    pub reserved: Vec<u8>,
    pub assigned_ipv4: String,
    pub assigned_ipv6: String,
    pub peer_public_key: String,
    pub endpoint_host: String,
    pub endpoint_v4: String,
    pub endpoint_v6: String,
    pub ports: Vec<u16>,
    pub preferred_port: Option<u16>,
    pub ecdsa_private_pkcs8_b64: String,
    pub ecdsa_public_sec1_b64: String,
    pub registered_at: u64,
}

impl fmt::Debug for WarpDevice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WarpDevice")
            .field("device_id", &self.device_id)
            .field("private_key", &"<redacted>")
            .field("access_token", &"<redacted>")
            .field("client_id", &self.client_id)
            .field("assigned_ipv4", &self.assigned_ipv4)
            .field("assigned_ipv6", &self.assigned_ipv6)
            .field("endpoint_host", &self.endpoint_host)
            .field("ports", &self.ports)
            .field("preferred_port", &self.preferred_port)
            .field("ecdsa_private_pkcs8_b64", &"<redacted>")
            .finish()
    }
}

impl WarpDevice {
    pub fn endpoint_candidates(&self) -> Vec<WarpEndpoint> {
        let mut candidates = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let ports = if self.ports.is_empty() {
            DEFAULT_WARP_PORTS.to_vec()
        } else {
            let mut ports = DEFAULT_WARP_PORTS.to_vec();
            for port in &self.ports {
                if !ports.contains(port) {
                    ports.push(*port);
                }
            }
            ports
        };
        let mut push = |host: &str, port: u16| {
            let host = host.trim();
            if host.is_empty() {
                return;
            }
            let endpoint = WarpEndpoint {
                host: host.to_string(),
                port,
            };
            if seen.insert((endpoint.host.clone(), endpoint.port)) {
                candidates.push(endpoint);
            }
        };

        let has_v4 = self
            .endpoint_v4
            .trim()
            .parse::<std::net::Ipv4Addr>()
            .is_ok();
        if has_v4 {
            if let Some(preferred) = self.preferred_port {
                push(&self.endpoint_v4, preferred);
            }
            for port in &ports {
                push(&self.endpoint_v4, *port);
            }
        }
        if let Some(preferred) = self.preferred_port {
            push(&self.endpoint_host, preferred);
        }
        for port in &ports {
            push(&self.endpoint_host, *port);
        }
        for port in &ports {
            push(&self.endpoint_v6, *port);
        }
        candidates.truncate(18);
        candidates
    }

    pub fn has_ecdsa_enrollment_key(&self) -> bool {
        !self.ecdsa_private_pkcs8_b64.is_empty() && !self.ecdsa_public_sec1_b64.is_empty()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct WarpStatus {
    pub enrolled: bool,
    pub backend: String,
    pub assigned_ipv4: String,
    pub assigned_ipv6: String,
    pub endpoint: String,
    pub message: Option<String>,
}

pub struct WarpManager {
    http: reqwest::Client,
    store: Arc<dyn SecretStore>,
    register_lock: Mutex<()>,
    cached: std::sync::Mutex<Option<WarpDevice>>,
}

impl WarpManager {
    pub fn new(store: Arc<dyn SecretStore>) -> Result<Self> {
        crate::crypto::ensure_provider();
        let http = reqwest::Client::builder()
            .user_agent(WARP_USER_AGENT)
            .timeout(std::time::Duration::from_secs(30))
            .connect_timeout(std::time::Duration::from_secs(15))
            .build()
            .context("building WARP HTTP client")?;
        Ok(Self {
            http,
            store,
            register_lock: Mutex::new(()),
            cached: std::sync::Mutex::new(None),
        })
    }

    pub fn backend(&self) -> &'static str {
        self.store.backend()
    }

    pub fn stored(&self) -> Result<Option<WarpDevice>> {
        if let Some(device) = self
            .cached
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
        {
            return Ok(Some(device));
        }
        let Some(raw) = self.store.get(WARP_DEVICE_KEY)? else {
            return Ok(None);
        };
        let device: WarpDevice = serde_json::from_str(&raw)
            .context("stored WARP device is malformed; refusing to re-register automatically")?;
        *self
            .cached
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(device.clone());
        Ok(Some(device))
    }

    pub async fn ensure_device(&self) -> Result<WarpDevice> {
        let _guard = self.register_lock.lock().await;
        if let Some(device) = self.stored()? {
            return Ok(device);
        }
        let device = self.register().await?;
        self.store
            .set(WARP_DEVICE_KEY, &serde_json::to_string(&device)?)
            .context("persisting WARP device in the secure store")?;
        *self
            .cached
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(device.clone());
        Ok(device)
    }

    async fn register(&self) -> Result<WarpDevice> {
        let wireguard = generate_wireguard_keypair();
        let ecdsa = generate_ecdsa_keypair()?;
        let tos = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let request = RegistrationRequest {
            key: wireguard.public_key.clone(),
            install_id: String::new(),
            fcm_token: String::new(),
            tos,
            model: "PC".into(),
            serial_number: String::new(),
            locale: "en_US".into(),
        };
        let response = self
            .http
            .post(WARP_API)
            .header("CF-Client-Version", WARP_CLIENT_VERSION)
            .header("Accept", "application/json")
            .json(&request)
            .send()
            .await
            .context("registering a free Cloudflare WARP device")?;
        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            bail!(
                "WARP registration rejected with HTTP {}: {}",
                status.as_u16(),
                body.chars().take(240).collect::<String>()
            );
        }
        let registration: RegistrationResponse = response
            .json()
            .await
            .context("parsing WARP registration response")?;
        WarpDevice::from_registration(&wireguard, &ecdsa, registration)
    }

    pub fn handle_authentication_failure(&self, status: u16) -> Result<bool> {
        if matches!(status, 401 | 403 | 404 | 410) {
            self.store.delete(WARP_DEVICE_KEY)?;
            *self
                .cached
                .lock()
                .unwrap_or_else(|error| error.into_inner()) = None;
            return Ok(true);
        }
        Ok(false)
    }

    pub fn update_preferred_port(&self, device: &WarpDevice, port: u16) -> Result<WarpDevice> {
        let mut updated = device.clone();
        updated.preferred_port = Some(port);
        self.store
            .set(WARP_DEVICE_KEY, &serde_json::to_string(&updated)?)?;
        *self
            .cached
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(updated.clone());
        Ok(updated)
    }

    pub fn status(&self) -> Result<WarpStatus> {
        let device = self.stored()?;
        Ok(match device {
            Some(device) => WarpStatus {
                enrolled: true,
                backend: self.backend().to_string(),
                assigned_ipv4: device.assigned_ipv4.clone(),
                assigned_ipv6: device.assigned_ipv6.clone(),
                endpoint: format!(
                    "{}:{}{}",
                    device.endpoint_host,
                    device.preferred_port.unwrap_or(2408),
                    if device.has_ecdsa_enrollment_key() {
                        " · MASQUE key ready"
                    } else {
                        ""
                    }
                ),
                message: None,
            },
            None => WarpStatus {
                enrolled: false,
                backend: self.backend().to_string(),
                assigned_ipv4: String::new(),
                assigned_ipv6: String::new(),
                endpoint: String::new(),
                message: Some("No WARP device enrolled yet".into()),
            },
        })
    }
}

impl WarpDevice {
    fn from_registration(
        wireguard: &WireGuardKeypair,
        ecdsa: &EcdsaKeypair,
        registration: RegistrationResponse,
    ) -> Result<Self> {
        let peer = registration
            .config
            .peers
            .first()
            .ok_or_else(|| anyhow::anyhow!("WARP registration returned no peer"))?;
        let endpoint = peer
            .endpoint
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("WARP registration returned no endpoint"))?;
        let reserved = base64::engine::general_purpose::STANDARD
            .decode(registration.config.client_id.as_bytes())
            .unwrap_or_default();
        let ports = if endpoint.ports.is_empty() {
            DEFAULT_WARP_PORTS.to_vec()
        } else {
            endpoint.ports.clone()
        };
        Ok(Self {
            device_id: registration.id,
            access_token: registration.token,
            private_key: wireguard.private_key.clone(),
            public_key: wireguard.public_key.clone(),
            client_id: registration.config.client_id,
            reserved: reserved.into_iter().take(3).collect(),
            assigned_ipv4: registration.config.interface.addresses.v4,
            assigned_ipv6: registration.config.interface.addresses.v6,
            peer_public_key: peer.public_key.clone(),
            endpoint_host: host_without_port(&endpoint.host),
            endpoint_v4: host_without_port(&endpoint.v4),
            endpoint_v6: host_without_port(&endpoint.v6),
            ports,
            preferred_port: None,
            ecdsa_private_pkcs8_b64: ecdsa.private_pkcs8_b64.clone(),
            ecdsa_public_sec1_b64: ecdsa.public_sec1_b64.clone(),
            registered_at: crate::unix_now(),
        })
    }
}

fn host_without_port(value: &str) -> String {
    let value = value.trim();
    if value.starts_with('[') {
        if let Some(end) = value.find(']') {
            return value[1..end].to_string();
        }
    }
    if let Some((host, port)) = value.rsplit_once(':') {
        if port.parse::<u16>().is_ok() {
            return host.to_string();
        }
    }
    value.to_string()
}

#[derive(Serialize)]
struct RegistrationRequest {
    key: String,
    install_id: String,
    fcm_token: String,
    tos: String,
    model: String,
    serial_number: String,
    locale: String,
}

#[derive(Deserialize)]
struct RegistrationResponse {
    id: String,
    token: String,
    config: RegistrationConfig,
}

#[derive(Deserialize)]
struct RegistrationConfig {
    client_id: String,
    interface: RegistrationInterface,
    peers: Vec<RegistrationPeer>,
}

#[derive(Deserialize)]
struct RegistrationInterface {
    addresses: RegistrationAddresses,
}

#[derive(Deserialize)]
struct RegistrationAddresses {
    v4: String,
    v6: String,
}

#[derive(Deserialize)]
struct RegistrationPeer {
    public_key: String,
    endpoint: Option<RegistrationEndpoint>,
}

#[derive(Deserialize)]
struct RegistrationEndpoint {
    host: String,
    #[serde(default)]
    v4: String,
    #[serde(default)]
    v6: String,
    #[serde(default)]
    ports: Vec<u16>,
}

struct WireGuardKeypair {
    private_key: String,
    public_key: String,
}

fn generate_wireguard_keypair() -> WireGuardKeypair {
    let secret = StaticSecret::random_from_rng(OsRng);
    let public = X25519PublicKey::from(&secret);
    WireGuardKeypair {
        private_key: base64::engine::general_purpose::STANDARD.encode(secret.to_bytes()),
        public_key: base64::engine::general_purpose::STANDARD.encode(public.to_bytes()),
    }
}

struct EcdsaKeypair {
    private_pkcs8_b64: String,
    public_sec1_b64: String,
}

fn generate_ecdsa_keypair() -> Result<EcdsaKeypair> {
    use p256::elliptic_curve::sec1::ToEncodedPoint;
    use p256::pkcs8::EncodePrivateKey;
    let secret = p256::SecretKey::random(&mut OsRng);
    let private_der = secret
        .to_pkcs8_der()
        .context("encoding the WARP MASQUE ECDSA key")?;
    let public_point = secret.public_key().to_encoded_point(false);
    Ok(EcdsaKeypair {
        private_pkcs8_b64: base64::engine::general_purpose::STANDARD.encode(private_der.as_bytes()),
        public_sec1_b64: base64::engine::general_purpose::STANDARD.encode(public_point.as_bytes()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemorySecretStore;

    const FIXTURE: &str = r#"{
      "id": "2e013ef8-f46a-4843-bc49-93304fcf96a7",
      "token": "token-value",
      "config": {
        "client_id": "meE4",
        "interface": { "addresses": { "v4": "172.16.0.2", "v6": "2606:4700:110:86f6::1" } },
        "peers": [{
          "public_key": "bmXOC+F1FxEMF9dyiK2H5/1SUtzH0JuVo51h2wPfgyo=",
          "endpoint": {
            "host": "engage.cloudflareclient.com:2408",
            "v4": "162.159.192.10:0",
            "v6": "[2606:4700:d0::a29f:c00a]:0",
            "ports": [2408, 500, 1701, 4500]
          }
        }]
      }
    }"#;

    fn sample_device() -> WarpDevice {
        let wireguard = generate_wireguard_keypair();
        let ecdsa = generate_ecdsa_keypair().unwrap();
        WarpDevice::from_registration(&wireguard, &ecdsa, serde_json::from_str(FIXTURE).unwrap())
            .unwrap()
    }

    #[test]
    fn registration_response_maps_into_reusable_device() {
        let device = sample_device();
        assert_eq!(device.assigned_ipv4, "172.16.0.2");
        assert_eq!(device.endpoint_host, "engage.cloudflareclient.com");
        assert_eq!(device.endpoint_v4, "162.159.192.10");
        assert_eq!(device.endpoint_v6, "2606:4700:d0::a29f:c00a");
        assert_eq!(device.reserved, vec![0x99, 0xe1, 0x38]);
        assert!(device.has_ecdsa_enrollment_key());
        assert_eq!(device.endpoint_candidates()[0].host, "162.159.192.10");
        assert_eq!(device.endpoint_candidates()[0].port, 2408);
        assert!(device
            .endpoint_candidates()
            .iter()
            .any(|endpoint| endpoint.port == 500));
        assert!(device
            .endpoint_candidates()
            .iter()
            .any(|endpoint| endpoint.host.contains("2606:4700")));
    }

    #[test]
    fn preferred_port_prioritizes_ipv4_endpoint_first() {
        let mut device = sample_device();
        device.preferred_port = Some(500);
        let candidates = device.endpoint_candidates();
        assert_eq!(candidates[0].host, "162.159.192.10");
        assert_eq!(candidates[0].port, 500);
        assert_eq!(candidates[1].host, "162.159.192.10");
        assert_eq!(candidates[1].port, 2408);
    }

    #[test]
    fn wireguard_and_ecdsa_keys_are_consistent() {
        let wireguard = generate_wireguard_keypair();
        let private = base64::engine::general_purpose::STANDARD
            .decode(&wireguard.private_key)
            .unwrap();
        let public = base64::engine::general_purpose::STANDARD
            .decode(&wireguard.public_key)
            .unwrap();
        let secret = StaticSecret::from(<[u8; 32]>::try_from(private).unwrap());
        assert_eq!(X25519PublicKey::from(&secret).as_bytes(), public.as_slice());

        let ecdsa = generate_ecdsa_keypair().unwrap();
        let public = base64::engine::general_purpose::STANDARD
            .decode(&ecdsa.public_sec1_b64)
            .unwrap();
        p256::PublicKey::from_sec1_bytes(&public).unwrap();
    }

    #[test]
    fn ensure_device_reuses_persisted_credentials_without_network() {
        let store = Arc::new(MemorySecretStore::default());
        let device = sample_device();
        store
            .set(WARP_DEVICE_KEY, &serde_json::to_string(&device).unwrap())
            .unwrap();
        let manager = WarpManager::new(store.clone()).unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let loaded = runtime.block_on(manager.ensure_device()).unwrap();
        assert_eq!(loaded.device_id, device.device_id);
        assert_eq!(manager.status().unwrap().enrolled, true);
        assert_eq!(store.backend(), "memory");
    }

    #[test]
    fn only_cloudflare_auth_rejections_rotate_the_device() {
        let store = Arc::new(MemorySecretStore::default());
        store
            .set(
                WARP_DEVICE_KEY,
                &serde_json::to_string(&sample_device()).unwrap(),
            )
            .unwrap();
        let manager = WarpManager::new(store.clone()).unwrap();
        assert!(!manager.handle_authentication_failure(500).unwrap());
        assert!(manager.stored().unwrap().is_some());
        for status in [401, 403, 404, 410] {
            store
                .set(
                    WARP_DEVICE_KEY,
                    &serde_json::to_string(&sample_device()).unwrap(),
                )
                .unwrap();
            assert!(manager.handle_authentication_failure(status).unwrap());
            assert!(manager.stored().unwrap().is_none());
        }
    }

    #[test]
    fn debug_output_redacts_all_secrets() {
        let device = sample_device();
        let debug = format!("{device:?}");
        assert!(!debug.contains(&device.private_key));
        assert!(!debug.contains(&device.access_token));
        assert!(!debug.contains(&device.ecdsa_private_pkcs8_b64));
    }

    #[test]
    fn endpoint_helper_handles_hostnames_and_ipv6() {
        assert_eq!(
            host_without_port("engage.cloudflareclient.com:2408"),
            "engage.cloudflareclient.com"
        );
        assert_eq!(host_without_port("[2606:4700::1]:0"), "2606:4700::1");
        assert_eq!(host_without_port("162.159.192.10:0"), "162.159.192.10");
        assert_eq!(host_without_port("162.159.192.10"), "162.159.192.10");
    }
}
