use anyhow::{bail, Context, Result};

use crate::models::{
    DnsConnectOptions, DnsLiveSnapshot, DnsRuntimeStatus, DnsSettings, DnsWindowsGamingStatus,
    KillSwitchStatus, WindowsAppEntry, WindowsFirewallStatus, WindowsPlatformStatus,
    WindowsRecoveryStatus,
};
use crate::{
    dns_shield, runtime, supervisor, windows_apps, windows_dns_server, windows_firewall,
    windows_killswitch, windows_platform, windows_recovery,
};

pub fn firewall_status() -> WindowsFirewallStatus {
    windows_firewall::status()
}

pub fn firewall_sync() -> Result<WindowsFirewallStatus> {
    windows_firewall::sync()
}

pub fn firewall_cleanup() -> Result<u32> {
    windows_firewall::cleanup_all()
}

pub fn platform_status() -> WindowsPlatformStatus {
    let preferences = runtime::store()
        .ok()
        .and_then(|store| store.preferences().ok());
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(std::path::Path::to_path_buf));
    let engine_present = exe_dir
        .as_ref()
        .map(|dir| dir.join("sing-box.exe").is_file())
        .unwrap_or(false);
    let wintun_present = exe_dir
        .as_ref()
        .map(|dir| dir.join("wintun.dll").is_file())
        .unwrap_or(false);
    let recovery_pending = runtime::data_dir()
        .map(|dir| windows_recovery::journal_path(&dir).is_file())
        .unwrap_or(false);
    let report = windows_recovery::last_report();
    WindowsPlatformStatus {
        elevated: crate::engine::is_elevated(),
        launch_at_startup: windows_platform::launch_at_startup(),
        minimize_to_tray: preferences
            .as_ref()
            .map(|value| value.minimize_to_tray)
            .unwrap_or(true),
        kill_switch_active: windows_killswitch::is_active(),
        wintun_present,
        engine_present,
        recovery_pending,
        recovery: WindowsRecoveryStatus {
            recovered: report.recovered,
            restored_proxy: report.restored_proxy,
            restored_dns: report.restored_dns,
            removed_kill_switch: report.removed_kill_switch,
            removed_firewall_rules: report.removed_firewall_rules,
            killed_engine: report.killed_engine,
            errors: report.errors,
        },
    }
}

pub fn relaunch_elevated(start: Option<String>) -> Result<()> {
    windows_platform::relaunch_elevated(start.as_deref())
}

pub fn set_launch_at_startup(enabled: bool) -> Result<bool> {
    windows_platform::set_launch_at_startup(enabled)
}

pub async fn pick_executable() -> Result<Option<String>> {
    let path = tokio::task::spawn_blocking(|| {
        windows_platform::choose_file(windows_platform::FileKind::Executable)
    })
    .await
    .context("joining the executable picker")??;
    Ok(path.map(|value| value.display().to_string()))
}

pub async fn pick_image() -> Result<Option<String>> {
    let path = tokio::task::spawn_blocking(|| {
        windows_platform::choose_file(windows_platform::FileKind::Image)
    })
    .await
    .context("joining the image picker")??;
    Ok(path.map(|value| value.display().to_string()))
}

pub async fn decode_qr_image(path: String) -> Result<String> {
    tokio::task::spawn_blocking(move || {
        windows_platform::decode_qr_image(std::path::Path::new(&path))
    })
    .await
    .context("joining the QR decoder")?
}

pub async fn import_qr_clipboard() -> Result<Option<String>> {
    let directory = runtime::data_dir()?;
    tokio::task::spawn_blocking(move || windows_platform::clipboard_qr_image(&directory))
        .await
        .context("joining the clipboard QR decoder")?
}

fn wlan_model(
    status: crate::windows_wlan::WlanOptimizationStatus,
) -> crate::models::WindowsWlanStatus {
    crate::models::WindowsWlanStatus {
        supported: status.supported,
        active: status.active,
        adapter: status.adapter,
        media_streaming: status.media_streaming,
        background_scan: status.background_scan,
        ethernet_only: status.ethernet_only,
        message: status.message,
    }
}

pub fn wlan_status() -> crate::models::WindowsWlanStatus {
    wlan_model(crate::windows_wlan::status())
}

pub fn wlan_engage() -> Result<crate::models::WindowsWlanStatus> {
    crate::integrity::engine_guard("gaming")?;
    crate::windows_wlan::engage().map(wlan_model)
}

pub fn wlan_disengage() -> crate::models::WindowsWlanStatus {
    wlan_model(crate::windows_wlan::disengage())
}

pub async fn installed_apps() -> Result<Vec<WindowsAppEntry>> {
    windows_apps::installed_apps().await
}

pub fn kill_switch_status() -> KillSwitchStatus {
    let active = windows_killswitch::is_active();
    let (physical_adapters, filters) = windows_killswitch::measured_status();
    KillSwitchStatus {
        active,
        physical_adapters,
        filters,
        message: if active {
            "VesperKillSwitch filters are enforcing the tunnel".into()
        } else {
            "No kill switch filters are installed".into()
        },
    }
}

pub async fn dns_connect(options: DnsConnectOptions) -> Result<DnsRuntimeStatus> {
    crate::integrity::engine_guard("dns")?;
    let tunnel = supervisor::status().await;
    if tunnel.phase == "connected" {
        bail!("disconnect the VPN tunnel before switching to DNS Shield");
    }
    let saved = dns_shield::save_settings(DnsSettings {
        resolver_id: options.resolver_id.clone(),
        block_mode: options.block_mode.clone(),
    })?;
    let options = DnsConnectOptions {
        resolver_id: options.resolver_id,
        block_mode: saved.block_mode,
        blocked_packages: Vec::new(),
    };
    let directory = runtime::data_dir()?;
    tokio::task::spawn_blocking(move || windows_dns_server::connect(options, &directory))
        .await
        .context("joining the DNS shield startup")?
}

pub async fn dns_disconnect() -> Result<DnsRuntimeStatus> {
    tokio::task::spawn_blocking(windows_dns_server::disconnect)
        .await
        .context("joining the DNS shield shutdown")??;
    Ok(windows_dns_server::status())
}

pub fn dns_status() -> DnsRuntimeStatus {
    windows_dns_server::status()
}

pub fn dns_live(since_seq: u64, limit: u32) -> DnsLiveSnapshot {
    windows_dns_server::live_snapshot(since_seq, limit)
}

pub async fn dns_toggle_gaming() -> Result<DnsWindowsGamingStatus> {
    crate::integrity::engine_guard("gaming")?;
    windows_dns_server::toggle_gaming().await
}

pub fn dns_set_screen(screen_on: bool) -> bool {
    windows_dns_server::set_gaming_screen(screen_on)
}

pub fn dns_reload_filter() -> Result<()> {
    windows_dns_server::reload_filter()
}

pub fn dns_apply_override(domain: String, allow: bool) -> Result<()> {
    windows_dns_server::apply_override(&domain, allow)
}

pub fn dns_clear_runtime_overrides() -> Result<()> {
    windows_dns_server::clear_runtime_overrides()
}

pub fn recovery_report() -> WindowsRecoveryStatus {
    let report = windows_recovery::last_report();
    WindowsRecoveryStatus {
        recovered: report.recovered,
        restored_proxy: report.restored_proxy,
        restored_dns: report.restored_dns,
        removed_kill_switch: report.removed_kill_switch,
        removed_firewall_rules: report.removed_firewall_rules,
        killed_engine: report.killed_engine,
        errors: report.errors,
    }
}
