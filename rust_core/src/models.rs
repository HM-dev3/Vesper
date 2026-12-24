use serde::{Deserialize, Serialize};

use crate::manifest::{EndpointNode, Manifest};

pub const TUNNEL_MODES: [&str; 4] = [
    "warp_fast_shield",
    "global_location",
    "double_hop",
    "fastest",
];
pub const TRANSPORT_MODES: [&str; 2] = ["proxy", "tun"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preferences {
    pub ad_block_dns: bool,
    pub auto_stealth: bool,
    pub kill_switch: bool,
    pub split_tunneling: bool,
    pub tunnel_mode: String,
    #[serde(default = "default_transport_mode")]
    pub transport_mode: String,
    pub manifest_url: String,
    pub selected_node_id: String,
    #[serde(default)]
    pub selected_private_id: String,
    #[serde(default)]
    pub excluded_packages: Vec<String>,
    #[serde(default = "default_true")]
    pub quic_compatibility: bool,
    #[serde(default = "default_true")]
    pub background_motion: bool,
    #[serde(default = "default_language")]
    pub app_language: String,
    #[serde(default)]
    pub launch_at_startup: bool,
    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,
    #[serde(default = "default_stealth_mode")]
    pub stealth_mode: String,
    #[serde(default = "default_regional_bypass")]
    pub regional_bypass: String,
}

pub const STEALTH_MODES: [&str; 2] = ["auto", "stealth"];
pub const REGIONAL_BYPASS_MODES: [&str; 2] = ["off", "auto"];

fn default_true() -> bool {
    true
}

fn default_stealth_mode() -> String {
    "auto".into()
}

fn default_regional_bypass() -> String {
    "off".into()
}

fn default_language() -> String {
    "en".into()
}

fn default_transport_mode() -> String {
    "proxy".into()
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            ad_block_dns: true,
            auto_stealth: true,
            kill_switch: false,
            split_tunneling: false,
            tunnel_mode: "fastest".into(),
            transport_mode: "proxy".into(),
            manifest_url: option_env!("VESPER_DEFAULT_MANIFEST_URL")
                .map(str::to_string)
                .unwrap_or_else(crate::default_manifest_url),
            selected_node_id: String::new(),
            selected_private_id: String::new(),
            excluded_packages: Vec::new(),
            quic_compatibility: true,
            background_motion: true,
            app_language: "en".into(),
            launch_at_startup: false,
            minimize_to_tray: true,
            stealth_mode: "auto".into(),
            regional_bypass: "off".into(),
        }
    }
}

impl Preferences {
    pub fn normalize(mut self) -> Self {
        if !TUNNEL_MODES.contains(&self.tunnel_mode.as_str()) {
            self.tunnel_mode = "fastest".into();
        }
        if !TRANSPORT_MODES.contains(&self.transport_mode.as_str()) {
            self.transport_mode = "proxy".into();
        }
        self.app_language = "en".into();
        if !STEALTH_MODES.contains(&self.stealth_mode.as_str()) {
            self.stealth_mode = "auto".into();
        }
        if !REGIONAL_BYPASS_MODES.contains(&self.regional_bypass.as_str()) {
            self.regional_bypass = match self.regional_bypass.trim().to_ascii_lowercase().as_str() {
                "ru" | "ir" | "lan" | "local" | "local_lan" | "auto" => "auto".into(),
                _ => "off".into(),
            };
        }
        self.manifest_url = self.manifest_url.trim().to_string();
        self.selected_private_id = self.selected_private_id.trim().to_string();
        self.excluded_packages.retain(|name| {
            let length_ok = !name.is_empty() && name.len() <= 1024;
            let clean = !name.chars().any(|character| {
                character == '\n' || character == '\r' || character == '"' || character.is_control()
            });
            let package_style = name.len() <= 255
                && name
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || "._".contains(character));
            let path_style = name.contains('\\')
                && name
                    .chars()
                    .all(|character| character != '\0' && character != ';');
            length_ok && clean && (package_style || path_style)
        });
        self.excluded_packages.sort();
        self.excluded_packages.dedup();
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if !TUNNEL_MODES.contains(&self.tunnel_mode.as_str()) {
            return Err(format!("unsupported tunnel mode: {}", self.tunnel_mode));
        }
        if !TRANSPORT_MODES.contains(&self.transport_mode.as_str()) {
            return Err(format!(
                "unsupported transport mode: {}",
                self.transport_mode
            ));
        }
        if self.app_language != "en" {
            return Err(format!("unsupported app language: {}", self.app_language));
        }
        if !STEALTH_MODES.contains(&self.stealth_mode.as_str()) {
            return Err(format!("unsupported stealth mode: {}", self.stealth_mode));
        }
        if !REGIONAL_BYPASS_MODES.contains(&self.regional_bypass.as_str()) {
            return Err(format!(
                "unsupported regional bypass: {}",
                self.regional_bypass
            ));
        }
        if !self.manifest_url.is_empty()
            && !self.manifest_url.starts_with("https://")
            && !self.manifest_url.starts_with("http://localhost")
            && !self.manifest_url.starts_with("http://127.0.0.1")
        {
            return Err("manifest_url must be HTTPS (http is allowed only for loopback)".into());
        }
        if self.excluded_packages.len() > 512 {
            return Err("at most 512 excluded packages can be persisted".into());
        }
        if !self.selected_private_id.is_empty()
            && (self.selected_private_id.len() != 16
                || !self
                    .selected_private_id
                    .chars()
                    .all(|character| character.is_ascii_hexdigit()))
        {
            return Err("selected_private_id must be a 16-character hex id".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FastestRaceOptions {
    pub locations: Vec<crate::manifest::LocationBucket>,
    #[serde(default)]
    pub network_fingerprint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FastestRaceCandidate {
    pub node: crate::manifest::EndpointNode,
    pub country_code: String,
    pub country_name: String,
    pub city: String,
    pub median_ms: u32,
    pub jitter_ms: u32,
    pub samples: u32,
    pub protocol: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FastestRaceStatus {
    pub running: bool,
    pub phase: String,
    pub scanned: u32,
    pub total: u32,
    pub best_label: Option<String>,
    pub best_median_ms: Option<u32>,
    pub cancelled: bool,
    #[serde(default)]
    pub cached: bool,
    pub error: Option<String>,
    pub elapsed_ms: u32,
    pub candidates: Vec<FastestRaceCandidate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AndroidTunnelBundle {
    pub json: String,
    pub plan_count: u32,
    pub excluded_packages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LeakReport {
    pub ok: bool,
    pub exit_ip: Option<String>,
    pub exit_country: Option<String>,
    pub exit_city: Option<String>,
    pub warp: bool,
    pub ipv6_exit_ip: Option<String>,
    pub dns_resolver_ip: Option<String>,
    pub dns_secure: bool,
    pub checked_at: u64,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivateServer {
    pub id: String,
    pub label: String,
    pub raw: String,
    pub node: EndpointNode,
    pub added_at: u64,
    pub updated_at: u64,
    pub last_probe_at: Option<u64>,
    pub last_probe_ms: Option<u32>,
    pub last_probe_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PrivateImportResult {
    pub servers: Vec<PrivateServer>,
    pub added: u32,
    pub duplicates: u32,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreStatus {
    pub core_version: String,
    pub db_path: String,
    pub sqlite_version: String,
    pub embedded_key_id: String,
    pub cached_manifest: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Diagnostics {
    pub core_version: String,
    pub db_path: String,
    pub sqlite_version: String,
    pub embedded_key_id: String,
    pub cached_manifest_key_id: Option<String>,
    pub cached_manifest_fetched_at: Option<u64>,
    pub ping_sample_count: u64,
    pub last_probe_at: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirectoryLoad {
    pub manifest: Manifest,
    pub url: String,
    pub fetched_at: u64,
    pub from_cache: bool,
    pub stale: bool,
    pub warning: Option<String>,
    #[serde(default)]
    pub http_status: Option<u16>,
    #[serde(default)]
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PingResult {
    pub node_id: String,
    pub ok: bool,
    pub method: String,
    pub latency_ms: Option<u32>,
    pub jitter_ms: Option<u32>,
    pub samples: u32,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineSupport {
    pub available: bool,
    pub binary_path: String,
    pub version: String,
    pub sha256: String,
    pub hash_verified: bool,
    pub masque_capable: bool,
    pub tun_supported: bool,
    pub elevated: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TunnelConnectOptions {
    pub mode: String,
    pub transport: String,
    pub nodes: Vec<crate::manifest::EndpointNode>,
    #[serde(default)]
    pub blocked_packages: Vec<String>,
    #[serde(default)]
    pub network_fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppFirewallRule {
    pub id: String,
    #[serde(default)]
    pub label: String,
    pub allow_wifi: bool,
    pub allow_mobile: bool,
}

impl AppFirewallRule {
    pub fn allows(&self, transport: &str) -> bool {
        match transport {
            "wifi" => self.allow_wifi,
            "mobile" | "cellular" => self.allow_mobile,
            _ => true,
        }
    }

    pub fn validates(&self) -> Result<(), String> {
        let id = self.id.trim();
        if id.is_empty() || id.len() > 1024 {
            return Err("app firewall rule id must be 1..=1024 characters".into());
        }
        if id.chars().any(|character| {
            character == '\n' || character == '\r' || character == '"' || character.is_control()
        }) {
            return Err("app firewall rule id contains control characters".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WindowsFirewallStatus {
    pub transport: String,
    pub adapter: Option<String>,
    pub elevated: bool,
    pub rule_count: u32,
    pub blocked: Vec<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TunnelStatus {
    pub phase: String,
    pub mode: String,
    pub transport: String,
    pub protocol: String,
    pub location: String,
    pub exit_ip: Option<String>,
    pub exit_country: Option<String>,
    pub exit_city: Option<String>,
    pub warp: bool,
    pub mixed_port: Option<u16>,
    pub engine_version: Option<String>,
    pub started_at: Option<u64>,
    pub message: Option<String>,
    pub error_code: Option<String>,
    #[serde(default)]
    pub stealth: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TunnelMetrics {
    pub ok: bool,
    pub down_bps: u64,
    pub up_bps: u64,
    pub active_connections: u32,
    pub memory_bytes: u64,
    pub uptime_secs: u64,
    pub exit_ip: Option<String>,
    pub exit_country: Option<String>,
    pub warp: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsPreset {
    pub id: String,
    pub provider: String,
    pub label: String,
    pub filter: String,
    pub hostname: String,
    pub bootstrap_v4: Vec<String>,
    pub bootstrap_v6: Vec<String>,
    pub doq: Option<String>,
    pub doh: Option<String>,
    pub dot: Option<String>,
    pub udp: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsSettings {
    pub resolver_id: String,
    pub block_mode: String,
}

impl Default for DnsSettings {
    fn default() -> Self {
        Self {
            resolver_id: "adguard-unfiltered".into(),
            block_mode: "zero".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsOverride {
    pub domain: String,
    pub action: String,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsConnectOptions {
    pub resolver_id: String,
    pub block_mode: String,
    #[serde(default)]
    pub blocked_packages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsTunnelBundle {
    pub json: String,
    pub resolver_id: String,
    pub resolver_label: String,
    pub excluded_packages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsRaceOptions {
    #[serde(default)]
    pub preset_ids: Vec<String>,
    #[serde(default)]
    pub direct_resolver: Option<String>,
    #[serde(default = "default_race_samples")]
    pub samples: u32,
}

fn default_race_samples() -> u32 {
    5
}

impl Default for DnsRaceOptions {
    fn default() -> Self {
        Self {
            preset_ids: Vec::new(),
            direct_resolver: None,
            samples: 5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsRaceResult {
    pub preset_id: String,
    pub provider: String,
    pub label: String,
    pub protocol: String,
    pub fallback: bool,
    pub median_ms: f64,
    pub p95_ms: f64,
    pub jitter_ms: f64,
    pub loss_pct: f64,
    pub attempts: u32,
    pub successes: u32,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsFilterSettings {
    pub base_tier: String,
    pub tif_tier: String,
    pub active_vft: String,
    pub compiled_count: u64,
    pub vft_bytes: u64,
    pub updated_at: u64,
    pub load_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsFilterUpdateSummary {
    pub base_tier: String,
    pub tif_tier: String,
    pub base_domains: u64,
    pub tif_domains: u64,
    pub compiled_domains: u64,
    pub duplicates_removed: u64,
    pub downloaded_bytes: u64,
    pub not_modified: bool,
    pub vft_bytes: u64,
    pub load_ms: u64,
    pub filter_ram_bytes: u64,
    pub active_vft: String,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DnsFilterUpdateStatus {
    pub running: bool,
    pub phase: String,
    pub message: String,
    pub downloaded_bytes: u64,
    pub processed_domains: u64,
    pub base_domains: u64,
    pub tif_domains: u64,
    pub base_tier: String,
    pub tif_tier: String,
    pub result: Option<DnsFilterUpdateSummary>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsCustomResolver {
    pub id: String,
    pub name: String,
    pub protocol: String,
    pub endpoint: String,
    pub hostname: String,
    pub bootstrap_v4: Vec<String>,
    pub bootstrap_v6: Vec<String>,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DnsGamingStatus {
    pub enabled: bool,
    pub pinned_resolver: String,
    pub jitter_ms: f64,
    pub prewarmed_domains: u32,
    pub cache_hit_us: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DnsRuntimeStatus {
    pub phase: String,
    pub message: String,
    pub bind_address: String,
    pub elevated: bool,
    pub system_dns: bool,
    pub adapters: u32,
    pub resolver_id: String,
    pub resolver_label: String,
    pub transport: String,
    pub upstream_name: String,
    pub queries: u64,
    pub blocked: u64,
    pub cache_hits: u64,
    pub cache_samples: u64,
    pub avg_cached_latency_us: u64,
    pub gaming_enabled: bool,
    pub gaming_resolver: String,
    pub gaming_jitter_ms: f64,
    pub gaming_prewarmed: u32,
    pub gaming_cache_hit_us: u64,
    pub wifi_optimized: bool,
    pub wifi_adapter: Option<String>,
    pub ethernet_direct: bool,
    pub wlan_message: Option<String>,
    pub media_streaming: Option<bool>,
    pub background_scan: Option<bool>,
    pub started_at: Option<u64>,
    pub error_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DnsLiveQuery {
    pub seq: u64,
    pub domain: String,
    pub qtype: String,
    pub decision: String,
    pub latency_us: u64,
    pub protocol: String,
    pub upstream_name: String,
    pub timestamp_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DnsLiveSnapshot {
    pub seq: u64,
    pub queries: u64,
    pub blocked: u64,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub forwarded: u64,
    pub errors: u64,
    pub avg_cached_latency_us: u64,
    pub gaming_enabled: bool,
    pub gaming_resolver: String,
    pub gaming_jitter_ms: f64,
    pub gaming_prewarmed: u32,
    pub gaming_cache_hit_us: u64,
    pub events: Vec<DnsLiveQuery>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DnsWindowsGamingStatus {
    pub enabled: bool,
    pub pinned_resolver: String,
    pub jitter_ms: f64,
    pub prewarmed_domains: u32,
    pub cache_hit_us: u64,
    pub wifi_optimized: bool,
    pub wifi_adapter: Option<String>,
    pub ethernet_direct: bool,
    pub wlan_message: Option<String>,
    pub media_streaming: Option<bool>,
    pub background_scan: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WindowsWlanStatus {
    pub supported: bool,
    pub active: bool,
    pub adapter: Option<String>,
    pub media_streaming: Option<bool>,
    pub background_scan: Option<bool>,
    pub ethernet_only: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WindowsRecoveryStatus {
    pub recovered: bool,
    pub restored_proxy: bool,
    pub restored_dns: bool,
    pub removed_kill_switch: bool,
    #[serde(default)]
    pub removed_firewall_rules: bool,
    pub killed_engine: bool,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct KillSwitchStatus {
    pub active: bool,
    pub physical_adapters: u32,
    pub filters: u32,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WindowsAppEntry {
    pub name: String,
    pub path: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WindowsPlatformStatus {
    pub elevated: bool,
    pub launch_at_startup: bool,
    pub minimize_to_tray: bool,
    pub kill_switch_active: bool,
    pub wintun_present: bool,
    pub engine_present: bool,
    pub recovery_pending: bool,
    pub recovery: WindowsRecoveryStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SocialLinkEntry {
    pub platform: String,
    pub name: String,
    pub handle: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GateReport {
    pub status: String,
    pub failure: Option<String>,
    pub latest_version: Option<String>,
    pub latest_build: Option<u32>,
    pub release_utc_ms: Option<i64>,
    pub deadline_utc_ms: Option<i64>,
    pub trusted_utc_ms: Option<i64>,
    pub remaining_ms: Option<i64>,
    pub days_left: Option<u32>,
    pub download_url: Option<String>,
    pub release_page_url: Option<String>,
    pub notes_en: Option<String>,
    pub notes_fa_af: Option<String>,
    pub platform_ok: bool,
    pub platform_reason: Option<String>,
    pub socials_digest: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IntegrityStatus {
    pub platform_ok: bool,
    pub platform_reason: Option<String>,
    pub socials_digest: String,
    pub compromised: bool,
}
