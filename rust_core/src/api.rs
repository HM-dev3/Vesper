use std::sync::Arc;

use anyhow::{bail, Context, Result};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::manifest::EndpointNode;
use crate::models::{
    AndroidTunnelBundle, AppFirewallRule, CoreStatus, Diagnostics, DirectoryLoad,
    DnsConnectOptions, DnsCustomResolver, DnsFilterSettings, DnsFilterUpdateStatus, DnsOverride,
    DnsPreset, DnsRaceOptions, DnsRaceResult, DnsSettings, DnsTunnelBundle, FastestRaceOptions,
    FastestRaceStatus, GateReport, IntegrityStatus, LeakReport, PingResult, Preferences,
    PrivateImportResult, PrivateServer, SocialLinkEntry, TunnelConnectOptions, TunnelMetrics,
    TunnelStatus, WindowsFirewallStatus,
};
use crate::warp::WarpStatus;
use crate::{
    android_plan, dns_shield, fastest_race, integrity, loader, private_vault, prober, runtime,
    supervisor,
};

const MAX_PROBE_BATCH: usize = 64;
const PROBE_CONCURRENCY: usize = 6;

pub fn init_core(app_data_dir: Option<String>) -> Result<CoreStatus> {
    let status = runtime::init(app_data_dir)?;
    integrity::initialize();
    #[cfg(all(target_os = "windows", feature = "ffi"))]
    crate::windows_wlan::restore_after_crash();
    #[cfg(target_os = "linux")]
    {
        if let Err(error) = crate::windows_proxy::clear_dead_vesper_proxy() {
            eprintln!("vesper: linux proxy cleanup failed during init: {error:#}");
        }
    }
    Ok(status)
}

pub fn update_manifest_url() -> String {
    integrity::current_manifest_url()
}

pub fn socials_list() -> Vec<SocialLinkEntry> {
    integrity::socials_entries()
}

pub fn socials_digest() -> String {
    integrity::socials_digest()
}

pub fn socials_authorize(digest: String) -> bool {
    integrity::authorize_socials(&digest)
}

pub fn integrity_status() -> IntegrityStatus {
    integrity::integrity_status()
}

pub fn gate_verify(
    manifest: Vec<u8>,
    signature_b64: String,
    http_date_utc_ms: i64,
    source_url: String,
    current_version: String,
    current_build: Option<u32>,
    prefer_windows_download: bool,
    allow_dev_origin: bool,
) -> GateReport {
    integrity::verify_manifest(
        &manifest,
        &signature_b64,
        http_date_utc_ms,
        &source_url,
        &current_version,
        current_build,
        prefer_windows_download,
        allow_dev_origin,
    )
}

pub fn gate_offline(
    current_version: String,
    current_build: Option<u32>,
    prefer_windows_download: bool,
) -> GateReport {
    integrity::offline_report(&current_version, current_build, prefer_windows_download)
}

pub fn quarantine_nodes(node_ids: Vec<String>) -> Result<u32> {
    let until = crate::unix_now().saturating_add(5 * 60);
    let stored = runtime::store()?.quarantine_nodes(&node_ids, until)?;
    Ok(stored as u32)
}

pub fn quarantine_nodes_for(node_ids: Vec<String>, seconds: u32) -> Result<u32> {
    let clamped = u64::from(seconds.clamp(1, 24 * 3600));
    let until = crate::unix_now().saturating_add(clamped);
    let stored = runtime::store()?.quarantine_nodes(&node_ids, until)?;
    Ok(stored as u32)
}

const VESPER_PACKAGE_ID: &str = "com.vesper.vesper";

fn is_protected_firewall_id(id: &str) -> bool {
    let trimmed = id.trim();
    if trimmed.eq_ignore_ascii_case(VESPER_PACKAGE_ID) {
        return true;
    }
    let lower = trimmed.replace('/', "\\").to_ascii_lowercase();
    if lower.ends_with("\\vesper.exe") || lower == "vesper.exe" {
        return true;
    }
    if let Ok(exe) = std::env::current_exe() {
        let current = exe
            .display()
            .to_string()
            .replace('/', "\\")
            .to_ascii_lowercase();
        if current == lower || current.ends_with(&format!("\\{lower}")) {
            return true;
        }
    }
    false
}

pub fn firewall_rules() -> Result<Vec<AppFirewallRule>> {
    runtime::store()?.firewall_rules()
}

pub fn firewall_save_rule(
    id: String,
    label: String,
    allow_wifi: bool,
    allow_mobile: bool,
) -> Result<Vec<AppFirewallRule>> {
    if is_protected_firewall_id(&id) {
        bail!("Vesper protects itself from being firewalled");
    }
    let store = runtime::store()?;
    store.save_firewall_rule(&AppFirewallRule {
        id,
        label,
        allow_wifi,
        allow_mobile,
    })?;
    store.firewall_rules()
}

pub fn firewall_remove_rule(id: String) -> Result<Vec<AppFirewallRule>> {
    let store = runtime::store()?;
    store.delete_firewall_rule(&id)?;
    store.firewall_rules()
}

pub fn firewall_reset() -> Result<Vec<AppFirewallRule>> {
    let store = runtime::store()?;
    store.clear_firewall_rules()?;
    let _ = crate::platform_api::firewall_cleanup();
    store.firewall_rules()
}

pub fn firewall_blocked_ids(transport: String) -> Result<Vec<String>> {
    let rules = runtime::store()?.firewall_rules()?;
    let normalized = transport.trim().to_ascii_lowercase();
    Ok(rules
        .iter()
        .filter(|rule| !rule.allows(&normalized))
        .map(|rule| rule.id.clone())
        .collect())
}

pub fn rulesets_install(ru: Vec<u8>, ir: Vec<u8>) -> Result<Vec<String>> {
    let directory = runtime::data_dir()?.join("rulesets");
    std::fs::create_dir_all(&directory)
        .with_context(|| format!("creating {}", directory.display()))?;
    let mut installed = Vec::new();
    for (name, bytes) in [("direct-ru.srs", ru), ("direct-ir.srs", ir)] {
        if bytes.len() < 16 || bytes.len() > 8 * 1024 * 1024 {
            bail!("rule set {name} has an invalid size");
        }
        if &bytes[..3] != b"SRS" {
            bail!("rule set {name} is not a compiled sing-box SRS file");
        }
        let path = directory.join(name);
        if std::fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
            let temporary = directory.join(format!("{name}.tmp"));
            std::fs::write(&temporary, &bytes)
                .with_context(|| format!("writing {}", temporary.display()))?;
            std::fs::rename(&temporary, &path).context("installing the rule set")?;
        }
        installed.push(path.display().to_string());
    }
    Ok(installed)
}

pub fn windows_firewall_status() -> WindowsFirewallStatus {
    crate::platform_api::firewall_status()
}

pub fn windows_firewall_sync() -> Result<WindowsFirewallStatus> {
    crate::platform_api::firewall_sync()
}

pub fn windows_firewall_cleanup() -> Result<u32> {
    crate::platform_api::firewall_cleanup()
}

pub fn quarantined_node_ids() -> Result<Vec<String>> {
    runtime::store()?.quarantined_node_ids(crate::unix_now())
}

pub fn get_preferences() -> Result<Preferences> {
    runtime::store()?.preferences()
}

pub fn save_preferences(preferences: Preferences) -> Result<Preferences> {
    runtime::store()?.save_preferences(&preferences)
}

pub async fn load_directory(url: Option<String>) -> Result<DirectoryLoad> {
    let stored = runtime::store()?.preferences()?;
    let target = url
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or(stored.manifest_url);
    if target.is_empty() {
        bail!("no directory source configured: set a signed manifest URL first");
    }
    loader::load(&target).await
}

pub fn load_cached_directory() -> Result<Option<DirectoryLoad>> {
    loader::load_cached()
}

pub fn load_directory_seed(manifest: Vec<u8>, signature: Vec<u8>) -> Result<DirectoryLoad> {
    loader::load_seed(manifest, signature)
}

pub async fn ping_nodes(nodes: Vec<EndpointNode>) -> Result<Vec<PingResult>> {
    if nodes.len() > MAX_PROBE_BATCH {
        bail!("at most {MAX_PROBE_BATCH} nodes can be probed per request");
    }
    if nodes.is_empty() {
        return Ok(Vec::new());
    }

    let semaphore = Arc::new(Semaphore::new(PROBE_CONCURRENCY));
    let mut tasks = JoinSet::new();
    for node in nodes {
        let semaphore = semaphore.clone();
        tasks.spawn(async move {
            let _permit = semaphore
                .acquire_owned()
                .await
                .expect("probe semaphore is never closed");
            prober::probe_node(&node).await
        });
    }

    let mut results = Vec::new();
    while let Some(joined) = tasks.join_next().await {
        match joined {
            Ok(result) => results.push(result),
            Err(error) => bail!("probe worker crashed: {error}"),
        }
    }
    results.sort_by(|left, right| left.node_id.cmp(&right.node_id));

    runtime::store()?.record_pings(&results, crate::unix_now())?;
    Ok(results)
}

pub fn diagnostics() -> Result<Diagnostics> {
    runtime::diagnostics()
}

pub fn engine_support() -> crate::models::EngineSupport {
    supervisor::engine_support()
}

pub fn warp_device_status() -> WarpStatus {
    supervisor::warp_status()
}

pub async fn warp_ensure_device() -> Result<WarpStatus> {
    supervisor::ensure_warp_device().await
}

pub async fn tunnel_connect(options: TunnelConnectOptions) -> TunnelStatus {
    supervisor::connect_with_fingerprint(
        &options.mode,
        &options.transport,
        options.nodes,
        Some(&options.network_fingerprint),
    )
    .await
}

pub fn record_network_winner(
    fingerprint: String,
    winning_class: String,
    node_ids: Vec<String>,
) -> Result<()> {
    let fp = fingerprint.trim();
    let class = winning_class.trim();
    if fp.is_empty() || class.is_empty() {
        return Ok(());
    }
    let store = runtime::store()?;
    store.save_network_profile(&crate::store::NetworkProfile {
        fingerprint: fp.to_string(),
        winning_class: class.to_string(),
        node_ids,
        updated_at: crate::unix_now(),
    })
}

pub async fn tunnel_disconnect() -> Result<TunnelStatus> {
    supervisor::disconnect().await
}

pub async fn tunnel_status() -> TunnelStatus {
    supervisor::status().await
}

pub async fn tunnel_metrics() -> TunnelMetrics {
    supervisor::metrics().await
}

pub async fn fastest_race_start(mut options: FastestRaceOptions) -> Result<FastestRaceStatus> {
    let quarantined: std::collections::HashSet<String> = runtime::store()?
        .quarantined_node_ids(crate::unix_now())?
        .into_iter()
        .collect();
    if !quarantined.is_empty() {
        let original = options.locations.clone();
        for bucket in options.locations.iter_mut() {
            bucket.nodes.retain(|node| !quarantined.contains(&node.id));
        }
        options.locations.retain(|bucket| !bucket.nodes.is_empty());
        if options.locations.is_empty() {
            options.locations = original;
        }
    }
    fastest_race::start_race(options).await
}

pub fn fastest_race_status() -> FastestRaceStatus {
    fastest_race::race_status()
}

pub fn fastest_race_cancel() -> FastestRaceStatus {
    fastest_race::cancel_race()
}

pub async fn android_prepare_tunnel(options: TunnelConnectOptions) -> Result<AndroidTunnelBundle> {
    android_plan::prepare(options).await
}

pub fn android_install_adblock(bytes: Vec<u8>) -> Result<String> {
    android_plan::install_adblock_rule_set(bytes)
}

pub async fn android_leak_check() -> LeakReport {
    android_plan::leak_check().await
}

pub fn private_servers() -> Result<Vec<PrivateServer>> {
    private_vault::list()
}

pub fn import_private_servers(
    text: String,
    label_prefix: Option<String>,
) -> Result<PrivateImportResult> {
    private_vault::import(text, label_prefix)
}

pub fn save_private_server(
    id: Option<String>,
    label: String,
    raw: String,
) -> Result<PrivateServer> {
    private_vault::save(id, label, raw)
}

pub fn delete_private_server(id: String) -> Result<()> {
    private_vault::delete(&id)
}

pub async fn probe_private_server(id: String) -> Result<PingResult> {
    private_vault::probe(&id).await
}

pub fn dns_presets() -> Vec<DnsPreset> {
    dns_shield::presets()
}

pub fn dns_settings() -> Result<DnsSettings> {
    dns_shield::settings()
}

pub fn dns_save_settings(settings: DnsSettings) -> Result<DnsSettings> {
    dns_shield::save_settings(settings)
}

pub fn dns_overrides() -> Result<Vec<DnsOverride>> {
    dns_shield::overrides()
}

pub fn dns_set_override(domain: String, allow: bool) -> Result<Vec<DnsOverride>> {
    dns_shield::set_override(domain, allow)
}

pub fn dns_remove_override(domain: String) -> Result<Vec<DnsOverride>> {
    dns_shield::remove_override(domain)
}

pub fn android_prepare_dns_shield(options: DnsConnectOptions) -> Result<DnsTunnelBundle> {
    dns_shield::prepare(options)
}

pub async fn dns_race(options: DnsRaceOptions) -> Result<Vec<DnsRaceResult>> {
    dns_shield::race(options).await
}

pub fn dns_filter_settings() -> Result<DnsFilterSettings> {
    dns_shield::filter_settings()
}

pub fn dns_filter_update_start(
    base_tier: String,
    tif_tier: String,
) -> Result<DnsFilterUpdateStatus> {
    dns_shield::start_filter_update(base_tier, tif_tier)
}

pub fn dns_filter_update_status() -> DnsFilterUpdateStatus {
    dns_shield::filter_update_status()
}

pub fn dns_clear_overrides() -> Result<Vec<DnsOverride>> {
    dns_shield::clear_overrides()
}

pub fn dns_custom_resolvers() -> Result<Vec<DnsCustomResolver>> {
    dns_shield::custom_resolvers()
}

pub fn dns_save_custom_resolver(
    id: Option<String>,
    name: String,
    protocol: String,
    endpoint: String,
    hostname: String,
    bootstrap_v4: Vec<String>,
    bootstrap_v6: Vec<String>,
) -> Result<DnsCustomResolver> {
    dns_shield::save_custom_resolver(
        id,
        name,
        protocol,
        endpoint,
        hostname,
        bootstrap_v4,
        bootstrap_v6,
    )
}

pub fn dns_delete_custom_resolver(id: String) -> Result<()> {
    dns_shield::delete_custom_resolver(id)
}

const UI_THEME_KEY: &str = "ui_theme_light";

pub fn ui_theme_light() -> bool {
    crate::runtime::store()
        .ok()
        .and_then(|store| store.kv_get(UI_THEME_KEY).ok().flatten())
        .map(|value| value == "true" || value == "1" || value == "light")
        .unwrap_or(false)
}

pub fn set_ui_theme_light(light: bool) -> Result<bool> {
    crate::runtime::store()?.kv_set(UI_THEME_KEY, if light { "true" } else { "false" })?;
    Ok(light)
}

pub fn windows_platform_status() -> crate::models::WindowsPlatformStatus {
    crate::platform_api::platform_status()
}

pub fn windows_relaunch_elevated(start: Option<String>) -> Result<()> {
    crate::platform_api::relaunch_elevated(start)
}

pub fn windows_set_launch_at_startup(enabled: bool) -> Result<bool> {
    crate::platform_api::set_launch_at_startup(enabled)
}

pub async fn windows_pick_executable() -> Result<Option<String>> {
    crate::platform_api::pick_executable().await
}

pub async fn windows_pick_image() -> Result<Option<String>> {
    crate::platform_api::pick_image().await
}

pub async fn windows_decode_qr_image(path: String) -> Result<String> {
    crate::platform_api::decode_qr_image(path).await
}

pub async fn windows_import_qr_clipboard() -> Result<Option<String>> {
    crate::platform_api::import_qr_clipboard().await
}

pub async fn windows_installed_apps() -> Result<Vec<crate::models::WindowsAppEntry>> {
    crate::platform_api::installed_apps().await
}

pub fn windows_kill_switch_status() -> crate::models::KillSwitchStatus {
    crate::platform_api::kill_switch_status()
}

pub fn windows_wlan_status() -> crate::models::WindowsWlanStatus {
    crate::platform_api::wlan_status()
}

pub fn windows_wlan_engage() -> Result<crate::models::WindowsWlanStatus> {
    crate::platform_api::wlan_engage()
}

pub fn windows_wlan_disengage() -> crate::models::WindowsWlanStatus {
    crate::platform_api::wlan_disengage()
}

pub async fn windows_dns_connect(
    options: DnsConnectOptions,
) -> Result<crate::models::DnsRuntimeStatus> {
    crate::platform_api::dns_connect(options).await
}

pub async fn windows_dns_disconnect() -> Result<crate::models::DnsRuntimeStatus> {
    crate::platform_api::dns_disconnect().await
}

pub fn windows_dns_status() -> crate::models::DnsRuntimeStatus {
    crate::platform_api::dns_status()
}

pub fn windows_dns_live(since_seq: u64, limit: u32) -> crate::models::DnsLiveSnapshot {
    crate::platform_api::dns_live(since_seq, limit)
}

pub async fn windows_dns_toggle_gaming() -> Result<crate::models::DnsWindowsGamingStatus> {
    crate::platform_api::dns_toggle_gaming().await
}

pub fn windows_dns_set_screen(screen_on: bool) -> bool {
    crate::platform_api::dns_set_screen(screen_on)
}

pub fn windows_dns_reload_filter() -> Result<()> {
    crate::platform_api::dns_reload_filter()
}

pub fn windows_dns_apply_override(domain: String, allow: bool) -> Result<()> {
    crate::platform_api::dns_apply_override(domain, allow)
}

pub fn windows_dns_clear_runtime_overrides() -> Result<()> {
    crate::platform_api::dns_clear_runtime_overrides()
}

pub fn windows_recovery_report() -> crate::models::WindowsRecoveryStatus {
    crate::platform_api::recovery_report()
}

#[allow(clippy::too_many_arguments)]
pub async fn diagnostic_prepare(
    nodes: Vec<EndpointNode>,
    app_version: String,
    os_label: String,
    transport_label: String,
    loaded_nodes: u32,
    loaded_stealth: u32,
    loaded_source: String,
    stealth_mode: String,
    regional_bypass: String,
) -> String {
    crate::diagnostics::diagnostic_prepare_json(
        nodes,
        app_version,
        os_label,
        transport_label,
        loaded_nodes,
        loaded_stealth,
        loaded_source,
        stealth_mode,
        regional_bypass,
    )
    .await
}

pub async fn diagnostic_desktop_protocols(
    plan_config_json: String,
    targets_json: String,
) -> String {
    crate::diagnostics::desktop_protocols_json(plan_config_json, targets_json).await
}

pub fn diagnostic_format_report(prep_json: String, results_envelope_json: String) -> String {
    crate::diagnostics::format_report_json(&prep_json, &results_envelope_json)
}
