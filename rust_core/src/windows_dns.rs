use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;

#[cfg(windows)]
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE};
#[cfg(windows)]
use winreg::RegKey;

use crate::windows_shell;

const CAPTURE_TIMEOUT: Duration = Duration::from_secs(25);
const APPLY_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AdapterDnsSnapshot {
    pub alias: String,
    pub index: u32,
    pub static_v4: bool,
    pub static_v6: bool,
    pub v4: Vec<String>,
    pub v6: Vec<String>,
}

const CAPTURE_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$physical = @{}
Get-NetAdapter -Physical -ErrorAction SilentlyContinue | ForEach-Object {
  if ($_.Status -eq 'Up') { $physical[[uint32]$_.ifIndex] = $_.InterfaceAlias }
}
$rows = @()
foreach ($c in (Get-CimInstance Win32_NetworkAdapterConfiguration -ErrorAction Stop)) {
  if (-not $c.IPEnabled) { continue }
  $index = [uint32]$c.InterfaceIndex
  $alias = $null
  if ($physical.ContainsKey($index)) { $alias = $physical[$index] }
  if (-not $alias) {
    $name = [string]$c.NetConnectionID
    if (-not $name) { continue }
    if ($name -match 'vEthernet|Hyper-V|WSL|Docker|Loopback|TAP|VPN|Virtual|Bluetooth|Pseudo') { continue }
    if (-not $physical.ContainsKey($index) -and $physical.Count -gt 0) { continue }
    $alias = $name
  }
  $setting = [string]$c.SettingID
  $ns4 = $null
  $ns6 = $null
  if ($setting) {
    $ns4 = (Get-ItemProperty -Path "HKLM:\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\$setting" -Name NameServer -ErrorAction SilentlyContinue).NameServer
    $ns6 = (Get-ItemProperty -Path "HKLM:\SYSTEM\CurrentControlSet\Services\Tcpip6\Parameters\Interfaces\$setting" -Name NameServer -ErrorAction SilentlyContinue).NameServer
  }
  $servers = @($c.DNSServerSearchOrder | Where-Object { $_ })
  $v4 = @($servers | Where-Object { $_ -notmatch ':' })
  $v6 = @($servers | Where-Object { $_ -match ':' })
  if ($v6.Count -eq 0 -and $ns6) {
    $v6 = @(([string]$ns6 -split '[,\s]+' | Where-Object { $_ -match ':' }))
  }
  $rows += [pscustomobject]@{
    alias = [string]$alias;
    index = $index;
    static_v4 = [bool]$ns4;
    static_v6 = [bool]$ns6;
    v4 = $v4;
    v6 = $v6
  }
}
ConvertTo-Json -InputObject @($rows) -Compress -Depth 4
"#;

pub fn is_loopback_v4(addr: &str) -> bool {
    addr.trim()
        .parse::<Ipv4Addr>()
        .is_ok_and(|ip| ip.is_loopback())
}

pub fn is_loopback_v6(addr: &str) -> bool {
    addr.trim()
        .parse::<Ipv6Addr>()
        .is_ok_and(|ip| ip.is_loopback())
}

pub fn strip_loopback_dns_value(raw: &str, ipv6: bool) -> Option<String> {
    let mut found_loopback = false;
    let mut kept = Vec::new();
    for token in raw
        .split(|ch: char| ch == ',' || ch.is_ascii_whitespace())
        .filter(|part| !part.is_empty())
    {
        let is_loopback = if ipv6 {
            is_loopback_v6(token)
        } else {
            is_loopback_v4(token)
        };
        if is_loopback {
            found_loopback = true;
        } else {
            kept.push(token);
        }
    }
    if found_loopback {
        Some(kept.join(","))
    } else {
        None
    }
}

#[cfg(windows)]
fn clean_loopback_props_on_key(parent: &RegKey, subkey_name: &str, ipv6: bool) -> usize {
    let Ok(read_key) = parent.open_subkey_with_flags(subkey_name, KEY_READ) else {
        return 0;
    };
    let mut pending: Vec<(&'static str, String)> = Vec::new();
    for prop in ["NameServer", "ProfileNameServer"] {
        if let Ok(raw) = read_key.get_value::<String, _>(prop) {
            if let Some(cleaned) = strip_loopback_dns_value(&raw, ipv6) {
                pending.push((prop, cleaned));
            }
        }
    }
    if pending.is_empty() {
        return 0;
    }
    let Ok(write_key) = parent.open_subkey_with_flags(subkey_name, KEY_READ | KEY_WRITE) else {
        return 0;
    };
    let mut cleared = 0usize;
    for (prop, cleaned) in pending {
        if write_key.set_value(prop, &cleaned).is_ok() {
            cleared += 1;
        }
    }
    cleared
}

#[cfg(windows)]
pub fn clear_loopback_registry_subkeys(clear_v4: bool, clear_v6: bool) -> Result<usize> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut cleared = 0usize;
    for (enabled, root_path, ipv6) in [
        (
            clear_v4,
            "SYSTEM\\CurrentControlSet\\Services\\Tcpip\\Parameters\\Interfaces",
            false,
        ),
        (
            clear_v6,
            "SYSTEM\\CurrentControlSet\\Services\\Tcpip6\\Parameters\\Interfaces",
            true,
        ),
    ] {
        if !enabled {
            continue;
        }
        let Ok(root) = hklm.open_subkey_with_flags(root_path, KEY_READ) else {
            continue;
        };
        let iface_names: Vec<String> = root.enum_keys().flatten().collect();
        for iface_name in iface_names {
            cleared += clean_loopback_props_on_key(&root, &iface_name, ipv6);
            let Ok(iface_read) = root.open_subkey_with_flags(&iface_name, KEY_READ) else {
                continue;
            };
            let ssid_names: Vec<String> = iface_read.enum_keys().flatten().collect();
            for ssid_name in ssid_names {
                cleared += clean_loopback_props_on_key(&iface_read, &ssid_name, ipv6);
            }
        }
    }
    Ok(cleared)
}

pub fn sanitize_adapter(mut adapter: AdapterDnsSnapshot) -> AdapterDnsSnapshot {
    let orig_v4_len = adapter.v4.len();
    adapter.v4.retain(|ip| !is_loopback_v4(ip));
    if orig_v4_len != adapter.v4.len() && adapter.v4.is_empty() {
        adapter.static_v4 = false;
    }
    let orig_v6_len = adapter.v6.len();
    adapter.v6.retain(|ip| !is_loopback_v6(ip));
    if (orig_v6_len != adapter.v6.len() || adapter.static_v6) && adapter.v6.is_empty() {
        adapter.static_v6 = false;
    }
    adapter
}

pub fn snapshot_active_adapters() -> Result<Vec<AdapterDnsSnapshot>> {
    let raw = windows_shell::powershell(CAPTURE_SCRIPT, CAPTURE_TIMEOUT)
        .context("capturing the active Windows adapter DNS state")?;
    parse_snapshot(&raw)
}

fn parse_raw_snapshot(raw: &str) -> Result<Vec<AdapterDnsSnapshot>> {
    if raw.trim().is_empty() || raw.trim() == "null" {
        return Ok(Vec::new());
    }
    let value: serde_json::Value =
        serde_json::from_str(raw).context("parsing the adapter DNS snapshot")?;
    let rows: Vec<AdapterDnsSnapshot> = match value {
        serde_json::Value::Array(_) => serde_json::from_value(value)?,
        serde_json::Value::Object(_) => vec![serde_json::from_value(value)?],
        serde_json::Value::Null => Vec::new(),
        _ => bail!("unexpected adapter DNS snapshot payload"),
    };
    Ok(rows.into_iter().filter(|row| row.index > 0).collect())
}

fn parse_snapshot(raw: &str) -> Result<Vec<AdapterDnsSnapshot>> {
    Ok(parse_raw_snapshot(raw)?
        .into_iter()
        .map(sanitize_adapter)
        .collect())
}

pub fn apply_loopback(
    adapters: &[AdapterDnsSnapshot],
    bind_v6: bool,
    primary: Ipv4Addr,
    secondary: Ipv4Addr,
) -> Result<()> {
    let script = loopback_script(adapters, bind_v6, primary, secondary)?;
    windows_shell::powershell(&script, APPLY_TIMEOUT)
        .context("switching adapter DNS to the Vesper loopback shield")?;
    flush_cache();
    Ok(())
}

fn loopback_script(
    adapters: &[AdapterDnsSnapshot],
    bind_v6: bool,
    primary: Ipv4Addr,
    secondary: Ipv4Addr,
) -> Result<String> {
    let mut script = String::from("$ErrorActionPreference = 'Stop'\n");
    for adapter in adapters {
        let name = quote(&adapter.alias)?;
        script.push_str(&format!(
            "netsh interface ipv4 set dnsservers name={name} source=static address={primary} register=primary validate=no | Out-Null\n"
        ));
        script.push_str(&format!(
            "netsh interface ipv4 add dnsservers name={name} address={secondary} index=2 validate=no | Out-Null\n"
        ));
        if bind_v6 {
            script.push_str(&format!(
                "netsh interface ipv6 set dnsservers name={name} source=static address=::1 register=primary validate=no | Out-Null\n"
            ));
        } else {
            script.push_str(&format!(
                "netsh interface ipv6 set dnsservers name={name} source=static address=none register=primary validate=no | Out-Null\n"
            ));
        }
    }
    Ok(script)
}

pub fn restore_adapters(adapters: &[AdapterDnsSnapshot]) -> Result<()> {
    let clean: Vec<AdapterDnsSnapshot> = adapters.iter().cloned().map(sanitize_adapter).collect();
    if clean.is_empty() {
        return Ok(());
    }
    let mut script = String::from("$ErrorActionPreference = 'Stop'\n$failed = @()\n");
    for adapter in &clean {
        for line in family_restore(&adapter.alias, "ipv4", adapter.static_v4, &adapter.v4)?.lines()
        {
            script.push_str(&format!(
                "{line}\nif ($LASTEXITCODE -ne 0) {{ $failed += 'ipv4-restore-exit-' + $LASTEXITCODE }}\n"
            ));
        }
        for line in family_restore(&adapter.alias, "ipv6", adapter.static_v6, &adapter.v6)?.lines()
        {
            script.push_str(&format!(
                "{line}\nif ($LASTEXITCODE -ne 0) {{ $failed += 'ipv6-restore-exit-' + $LASTEXITCODE }}\n"
            ));
        }
    }
    script.push_str("if ($failed.Count -gt 0) { throw ($failed -join '; ') }\n");
    windows_shell::powershell(&script, APPLY_TIMEOUT)
        .context("restoring the original adapter DNS configuration")?;
    #[cfg(windows)]
    let _ = clear_loopback_registry_subkeys(true, true);
    flush_cache();
    Ok(())
}

#[cfg(windows)]
pub fn restore_orphaned_loopback_adapters() -> Result<bool> {
    if !crate::engine::is_elevated() {
        return Ok(false);
    }
    let v4_unbound = std::net::UdpSocket::bind("127.0.0.1:53").is_ok()
        && std::net::UdpSocket::bind("127.0.0.2:53").is_ok();
    let v6_unbound = std::net::UdpSocket::bind("[::1]:53").is_ok();
    if !v4_unbound && !v6_unbound {
        return Ok(false);
    }
    let raw = windows_shell::powershell(CAPTURE_SCRIPT, CAPTURE_TIMEOUT)
        .context("capturing active Windows adapters during orphaned DNS check")?;
    let affected: Vec<AdapterDnsSnapshot> = parse_raw_snapshot(&raw)?
        .into_iter()
        .filter(|row| {
            (v4_unbound && row.v4.iter().any(|ip| is_loopback_v4(ip)))
                || (v6_unbound && row.v6.iter().any(|ip| is_loopback_v6(ip)))
        })
        .map(sanitize_adapter)
        .collect();
    let adapters_restored = !affected.is_empty();
    if adapters_restored {
        restore_adapters(&affected)?;
    }
    let reg_cleared = clear_loopback_registry_subkeys(v4_unbound, v6_unbound)?;
    if adapters_restored || reg_cleared > 0 {
        flush_cache();
        return Ok(true);
    }
    Ok(false)
}

#[cfg(not(windows))]
pub fn restore_orphaned_loopback_adapters() -> Result<bool> {
    Ok(false)
}

fn family_restore(
    alias: &str,
    family: &str,
    is_static: bool,
    servers: &[String],
) -> Result<String> {
    if !is_static || servers.is_empty() {
        return Ok(format!(
            "netsh interface {family} set dnsservers name={} source=dhcp | Out-Null\n",
            quote(alias)?
        ));
    }
    let mut script = String::new();
    for (position, server) in servers.iter().enumerate() {
        parse_ip(server)?;
        if position == 0 {
            script.push_str(&format!(
                "netsh interface {family} set dnsservers name={} source=static address={server} register=primary validate=no | Out-Null\n",
                quote(alias)?
            ));
        } else {
            script.push_str(&format!(
                "netsh interface {family} add dnsservers name={} address={server} index={} validate=no | Out-Null\n",
                quote(alias)?,
                position + 1
            ));
        }
    }
    Ok(script)
}

#[link(name = "dnsapi")]
extern "system" {
    fn DnsFlushResolverCache() -> i32;
}

pub fn flush_cache() {
    let flushed = unsafe { DnsFlushResolverCache() } != 0;
    if !flushed {
        let _ = windows_shell::run_hidden("ipconfig.exe", &["/flushdns"], Duration::from_secs(15));
    }
}

fn parse_ip(value: &str) -> Result<IpAddr> {
    value
        .parse::<IpAddr>()
        .with_context(|| format!("{value} is not an IP address"))
}

fn quote(value: &str) -> Result<String> {
    if value.contains('"')
        || value.contains('\n')
        || value.contains('\r')
        || value.contains('$')
        || value.contains('`')
    {
        bail!("adapter alias contains unsupported characters");
    }
    Ok(format!("\"{value}\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_adapter_payload_is_accepted() {
        let raw = r#"{"alias":"Wi-Fi","index":7,"static_v4":false,"static_v6":false,"v4":["192.168.1.1"],"v6":[]}"#;
        let rows = parse_snapshot(raw).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].alias, "Wi-Fi");
        assert_eq!(rows[0].v4, vec!["192.168.1.1".to_string()]);
    }

    #[test]
    fn array_payload_is_accepted_and_invalid_rows_dropped() {
        let raw = r#"[{"alias":"Ethernet","index":3,"static_v4":true,"static_v6":false,"v4":["1.1.1.1","8.8.8.8"],"v6":[]},{"alias":"x","index":0}]"#;
        let rows = parse_snapshot(raw).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].static_v4);
        assert_eq!(rows[0].v4.len(), 2);
    }

    #[test]
    fn restore_script_uses_dhcp_when_dynamic() {
        let adapter = AdapterDnsSnapshot {
            alias: "Ethernet 2".into(),
            index: 4,
            static_v4: false,
            static_v6: false,
            v4: vec!["192.168.1.1".into()],
            v6: vec![],
        };
        let script =
            family_restore(&adapter.alias, "ipv4", adapter.static_v4, &adapter.v4).unwrap();
        assert!(script.contains("source=dhcp"));
        assert!(script.contains("\"Ethernet 2\""));
    }

    #[test]
    fn restore_script_rebuilds_static_lists() {
        let servers = vec!["1.1.1.1".to_string(), "8.8.8.8".to_string()];
        let script = family_restore("Wi-Fi", "ipv4", true, &servers).unwrap();
        assert!(script.contains("address=1.1.1.1 register=primary"));
        assert!(script.contains("address=8.8.8.8 index=2"));
    }

    #[test]
    fn invalid_ip_is_rejected_before_scripting() {
        assert!(parse_ip("1.1.1.1; shutdown").is_err());
    }

    #[test]
    fn loopback_script_points_v4_and_clears_ipv6_when_unbound() {
        let adapter = AdapterDnsSnapshot {
            alias: "Wi-Fi".into(),
            index: 5,
            static_v4: true,
            static_v6: true,
            v4: vec!["1.1.1.1".into()],
            v6: vec!["2606:4700::1111".into()],
        };
        let script = loopback_script(
            &[adapter.clone()],
            false,
            Ipv4Addr::LOCALHOST,
            Ipv4Addr::new(127, 0, 0, 2),
        )
        .unwrap();
        assert!(script.contains("address=127.0.0.1"));
        assert!(script.contains("address=127.0.0.2"));
        assert!(script.contains("ipv6 set dnsservers name=\"Wi-Fi\" source=static address=none"));
        let bound = loopback_script(
            &[adapter],
            true,
            Ipv4Addr::new(127, 0, 0, 2),
            Ipv4Addr::LOCALHOST,
        )
        .unwrap();
        assert!(bound.contains("set dnsservers name=\"Wi-Fi\" source=static address=127.0.0.2"));
        assert!(bound.contains("add dnsservers name=\"Wi-Fi\" address=127.0.0.1 index=2"));
        assert!(bound.contains("ipv6 set dnsservers name=\"Wi-Fi\" source=static address=::1"));
    }

    #[test]
    fn sanitize_adapter_clears_loopback_dns_and_preserves_real_static_dns() {
        let poisoned = AdapterDnsSnapshot {
            alias: "Wi-Fi".into(),
            index: 5,
            static_v4: true,
            static_v6: true,
            v4: vec!["127.0.0.1".into(), "127.0.0.2".into()],
            v6: vec!["::1".into()],
        };
        let cleaned = sanitize_adapter(poisoned);
        assert!(!cleaned.static_v4);
        assert!(!cleaned.static_v6);
        assert!(cleaned.v4.is_empty());
        assert!(cleaned.v6.is_empty());

        let legitimate = AdapterDnsSnapshot {
            alias: "Ethernet".into(),
            index: 2,
            static_v4: true,
            static_v6: true,
            v4: vec!["1.1.1.1".into(), "8.8.8.8".into()],
            v6: vec!["2606:4700:4700::1111".into()],
        };
        assert_eq!(sanitize_adapter(legitimate.clone()), legitimate);
    }

    #[test]
    fn strip_loopback_dns_value_handles_per_ssid_lists() {
        assert_eq!(
            strip_loopback_dns_value("127.0.0.1,127.0.0.2", false),
            Some(String::new())
        );
        assert_eq!(
            strip_loopback_dns_value("127.0.0.1 127.0.0.2", false),
            Some(String::new())
        );
        assert_eq!(
            strip_loopback_dns_value("127.0.0.1,1.1.1.1", false),
            Some("1.1.1.1".into())
        );
        assert_eq!(strip_loopback_dns_value("8.8.8.8,1.1.1.1", false), None);
        assert_eq!(strip_loopback_dns_value("", false), None);
        assert_eq!(strip_loopback_dns_value("::1", true), Some(String::new()));
        assert_eq!(strip_loopback_dns_value("2606:4700:4700::1111", true), None);
    }
}
