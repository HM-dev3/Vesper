use anyhow::{bail, Result};

use crate::models::{
    DnsConnectOptions, DnsLiveSnapshot, DnsRuntimeStatus, DnsWindowsGamingStatus, KillSwitchStatus,
    WindowsAppEntry, WindowsFirewallStatus, WindowsPlatformStatus, WindowsRecoveryStatus,
    WindowsWlanStatus,
};

pub fn firewall_status() -> WindowsFirewallStatus {
    WindowsFirewallStatus::default()
}

pub fn firewall_sync() -> Result<WindowsFirewallStatus> {
    Ok(WindowsFirewallStatus::default())
}

pub fn firewall_cleanup() -> Result<u32> {
    Ok(0)
}

pub fn platform_status() -> WindowsPlatformStatus {
    WindowsPlatformStatus::default()
}

pub fn relaunch_elevated(_start: Option<String>) -> Result<()> {
    bail!("elevation is only available on Windows")
}

pub fn set_launch_at_startup(_enabled: bool) -> Result<bool> {
    bail!("startup registration is only available on Windows")
}

pub async fn pick_executable() -> Result<Option<String>> {
    Ok(None)
}

pub async fn pick_image() -> Result<Option<String>> {
    Ok(None)
}

pub async fn decode_qr_image(_path: String) -> Result<String> {
    bail!("QR image import is only available on Windows")
}

pub async fn import_qr_clipboard() -> Result<Option<String>> {
    Ok(None)
}

pub async fn installed_apps() -> Result<Vec<WindowsAppEntry>> {
    Ok(Vec::new())
}

pub fn kill_switch_status() -> KillSwitchStatus {
    KillSwitchStatus::default()
}

pub async fn dns_connect(_options: DnsConnectOptions) -> Result<DnsRuntimeStatus> {
    bail!("the loopback DNS shield is only available on Windows")
}

pub async fn dns_disconnect() -> Result<DnsRuntimeStatus> {
    bail!("the loopback DNS shield is only available on Windows")
}

pub fn dns_status() -> DnsRuntimeStatus {
    DnsRuntimeStatus::default()
}

pub fn dns_live(_since_seq: u64, _limit: u32) -> DnsLiveSnapshot {
    DnsLiveSnapshot::default()
}

pub async fn dns_toggle_gaming() -> Result<DnsWindowsGamingStatus> {
    bail!("Gaming Mode is only available on Windows")
}

pub fn dns_set_screen(_screen_on: bool) -> bool {
    false
}

pub fn dns_reload_filter() -> Result<()> {
    Ok(())
}

pub fn dns_apply_override(_domain: String, _allow: bool) -> Result<()> {
    Ok(())
}

pub fn dns_clear_runtime_overrides() -> Result<()> {
    Ok(())
}

pub fn recovery_report() -> WindowsRecoveryStatus {
    WindowsRecoveryStatus::default()
}

pub fn wlan_status() -> WindowsWlanStatus {
    WindowsWlanStatus::default()
}

pub fn wlan_engage() -> Result<WindowsWlanStatus> {
    Ok(WindowsWlanStatus::default())
}

pub fn wlan_disengage() -> WindowsWlanStatus {
    WindowsWlanStatus::default()
}
