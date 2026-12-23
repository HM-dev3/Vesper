use std::sync::Mutex;

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};

use crate::models::{AppFirewallRule, WindowsFirewallStatus};

pub const RULE_PREFIX: &str = "VesperAppFirewall";

static BLOCKED_CACHE: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn rule_name_for(id: &str) -> String {
    let digest = Sha256::digest(id.trim().to_ascii_lowercase().as_bytes());
    format!("{RULE_PREFIX}-{}", hex::encode(&digest[..8]))
}

pub fn blocked_ids(rules: &[AppFirewallRule], transport: &str) -> Vec<String> {
    if transport != "wifi" && transport != "mobile" {
        return Vec::new();
    }
    rules
        .iter()
        .filter(|rule| !rule.allows(transport))
        .map(|rule| rule.id.clone())
        .collect()
}

pub fn is_executable_identifier(id: &str) -> bool {
    let trimmed = id.trim();
    let lower = trimmed.to_ascii_lowercase();
    lower.ends_with(".exe") && (trimmed.contains('\\') || trimmed.contains('/'))
}

pub fn blocked_processes() -> Vec<String> {
    BLOCKED_CACHE
        .lock()
        .map(|value| value.clone())
        .unwrap_or_default()
}

fn set_blocked_cache(blocked: &[String]) {
    if let Ok(mut cache) = BLOCKED_CACHE.lock() {
        *cache = blocked.to_vec();
    }
}

pub fn active_transport() -> (String, Option<String>) {
    #[cfg(windows)]
    {
        windows_transport()
    }
    #[cfg(not(windows))]
    {
        ("unknown".into(), None)
    }
}

#[cfg(windows)]
fn windows_transport() -> (String, Option<String>) {
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, IF_TYPE_IEEE80211, IF_TYPE_WWANPP, IF_TYPE_WWANPP2,
        IP_ADAPTER_ADDRESSES_LH,
    };
    const AF_UNSPEC: u32 = 0;
    const ERROR_SUCCESS: u32 = 0;
    const ERROR_BUFFER_OVERFLOW: u32 = 111;
    const GAA_FLAG_SKIP_UNICAST: u32 = 0x1;
    const GAA_FLAG_SKIP_ANYCAST: u32 = 0x2;
    const GAA_FLAG_SKIP_MULTICAST: u32 = 0x4;
    const GAA_FLAG_SKIP_DNS_SERVER: u32 = 0x8;
    const IF_OPER_STATUS_UP: u32 = 1;
    let flags = GAA_FLAG_SKIP_UNICAST
        | GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size: u32 = 16 * 1024;
    let mut buffer: Vec<u8> = Vec::new();
    let mut ok = false;
    for _ in 0..4 {
        buffer = vec![0u8; size as usize];
        let result = unsafe {
            GetAdaptersAddresses(
                AF_UNSPEC,
                flags,
                std::ptr::null_mut(),
                buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
                &mut size,
            )
        };
        if result == ERROR_SUCCESS {
            ok = true;
            break;
        }
        if result != ERROR_BUFFER_OVERFLOW {
            break;
        }
    }
    if !ok {
        return ("unknown".into(), None);
    }
    let mut wifi: Option<String> = None;
    let mut mobile: Option<String> = None;
    let mut other: Option<String> = None;
    unsafe {
        let mut current = buffer.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while !current.is_null() {
            let entry = &*current;
            let if_type = entry.IfType;
            let up = entry.OperStatus as u32 == IF_OPER_STATUS_UP;
            let loopback = if_type == 24;
            let tunnel = if_type == 131;
            if up && !loopback && !tunnel {
                let name = if entry.FriendlyName.is_null() {
                    String::new()
                } else {
                    let mut len = 0usize;
                    while *entry.FriendlyName.add(len) != 0 && len < 512 {
                        len += 1;
                    }
                    String::from_utf16_lossy(std::slice::from_raw_parts(entry.FriendlyName, len))
                };
                let lower = name.to_ascii_lowercase();
                let virtual_adapter = lower.contains("vethernet")
                    || lower.contains("hyper-v")
                    || lower.contains("wsl")
                    || lower.contains("bluetooth")
                    || lower.contains("virtualbox")
                    || lower.contains("vmware")
                    || lower.contains("tap-windows")
                    || lower.contains("wintun")
                    || lower.contains("loopback");
                if !virtual_adapter {
                    if if_type == IF_TYPE_IEEE80211 {
                        wifi.get_or_insert(name);
                    } else if if_type == IF_TYPE_WWANPP || if_type == IF_TYPE_WWANPP2 {
                        mobile.get_or_insert(name);
                    } else {
                        other.get_or_insert(name);
                    }
                }
            }
            current = entry.Next;
        }
    }
    if let Some(name) = wifi {
        ("wifi".into(), Some(name))
    } else if let Some(name) = mobile {
        ("mobile".into(), Some(name))
    } else if let Some(name) = other {
        ("ethernet".into(), Some(name))
    } else {
        ("unknown".into(), None)
    }
}

#[cfg(windows)]
fn run_netsh(args: &[String]) -> Result<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let output = std::process::Command::new("netsh")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("running netsh")?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    if !output.status.success() && !stdout.to_ascii_lowercase().contains("no rules match") {
        bail!(
            "netsh failed: {}",
            format!(
                "{}{}",
                stdout.trim(),
                String::from_utf8_lossy(&output.stderr).trim()
            )
        );
    }
    Ok(stdout)
}

#[cfg(windows)]
pub fn add_rule(name: &str, exe: &str) -> Result<()> {
    run_netsh(&[
        "advfirewall".into(),
        "firewall".into(),
        "add".into(),
        "rule".into(),
        format!("name={name}"),
        "dir=out".into(),
        "action=block".into(),
        format!("program=\"{}\"", exe.trim()),
        "enable=yes".into(),
        "profile=any".into(),
    ])?;
    Ok(())
}

#[cfg(windows)]
pub fn delete_rule(name: &str) -> Result<()> {
    run_netsh(&[
        "advfirewall".into(),
        "firewall".into(),
        "delete".into(),
        "rule".into(),
        format!("name={name}"),
    ])?;
    Ok(())
}

#[cfg(not(windows))]
pub fn add_rule(_name: &str, _exe: &str) -> Result<()> {
    bail!("Windows firewall rules are only available on Windows")
}

#[cfg(not(windows))]
pub fn delete_rule(_name: &str) -> Result<()> {
    Ok(())
}

#[cfg(windows)]
pub fn list_existing_rules() -> Vec<String> {
    let Ok(output) = run_netsh(&[
        "advfirewall".into(),
        "firewall".into(),
        "show".into(),
        "rule".into(),
        "name=all".into(),
    ]) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Rule Name:") {
            let name = rest.trim();
            if name.starts_with(RULE_PREFIX) && !names.iter().any(|existing| existing == name) {
                names.push(name.to_string());
            }
        }
    }
    names
}

#[cfg(not(windows))]
pub fn list_existing_rules() -> Vec<String> {
    Vec::new()
}

fn logged_rules() -> Vec<String> {
    crate::runtime::data_dir()
        .ok()
        .and_then(|dir| crate::windows_recovery::read(&dir))
        .map(|state| state.firewall_rules)
        .unwrap_or_default()
}

fn persist_logged_rules(rules: &[String]) -> Result<()> {
    let data_dir = crate::runtime::data_dir()?;
    crate::windows_recovery::update(&data_dir, |state| {
        state.firewall_rules = rules.to_vec();
    })?;
    if rules.is_empty() {
        if let Some(state) = crate::windows_recovery::read(&data_dir) {
            if state.proxy.is_none()
                && state.dns.is_none()
                && state.engine.is_none()
                && !state.kill_switch
                && state.firewall_rules.is_empty()
            {
                let _ = crate::windows_recovery::clear(&data_dir);
            }
        }
    }
    Ok(())
}

pub fn sync() -> Result<WindowsFirewallStatus> {
    let rules = crate::runtime::store()?.firewall_rules()?;
    let (transport, adapter) = active_transport();
    let blocked_ids_now = blocked_ids(&rules, &transport);
    let blocked_exes: Vec<String> = blocked_ids_now
        .iter()
        .filter(|id| is_executable_identifier(id))
        .cloned()
        .collect();
    set_blocked_cache(&blocked_exes);
    let elevated = crate::engine::is_elevated();
    let desired: Vec<(String, String)> = blocked_exes
        .iter()
        .map(|exe| (rule_name_for(exe), exe.clone()))
        .collect();
    let desired_names: Vec<String> = desired.iter().map(|(name, _)| name.clone()).collect();
    let mut logged = logged_rules();
    let mut errors: Vec<String> = Vec::new();
    for name in logged.clone() {
        if !desired_names.contains(&name) {
            match delete_rule(&name) {
                Ok(()) => logged.retain(|existing| existing != &name),
                Err(error) => errors.push(format!("{name}: {error}")),
            }
        }
    }
    for (name, exe) in &desired {
        if logged.iter().any(|existing| existing == name) {
            continue;
        }
        if !elevated {
            errors.push(format!(
                "{name}: Administrator privileges are required to enforce Windows Firewall rules"
            ));
            continue;
        }
        match add_rule(name, exe) {
            Ok(()) => logged.push(name.clone()),
            Err(error) => errors.push(format!("{name}: {error}")),
        }
    }
    if elevated || !logged.is_empty() {
        persist_logged_rules(&logged)?;
    }
    let message = if !errors.is_empty() {
        errors.join(" | ")
    } else if blocked_exes.is_empty() {
        format!("No apps are blocked on the active {transport} network")
    } else {
        format!(
            "{} app(s) blocked on the active {transport} network",
            blocked_exes.len()
        )
    };
    Ok(WindowsFirewallStatus {
        transport,
        adapter,
        elevated,
        rule_count: logged.len() as u32,
        blocked: blocked_exes,
        message,
    })
}

pub fn cleanup_all() -> Result<u32> {
    let mut names: Vec<String> = logged_rules();
    for existing in list_existing_rules() {
        if !names.iter().any(|name| name == &existing) {
            names.push(existing);
        }
    }
    let mut removed = 0u32;
    for name in &names {
        if delete_rule(name).is_ok() {
            removed += 1;
        }
    }
    set_blocked_cache(&[]);
    if crate::runtime::data_dir().is_ok() {
        persist_logged_rules(&[])?;
    }
    Ok(removed)
}

pub fn remove_logged_rules_on_recovery() -> Vec<String> {
    let mut errors = Vec::new();
    for name in logged_rules() {
        if let Err(error) = delete_rule(&name) {
            errors.push(format!("{name}: {error}"));
        }
    }
    set_blocked_cache(&[]);
    errors
}

pub fn status() -> WindowsFirewallStatus {
    let (transport, adapter) = active_transport();
    let logged = logged_rules();
    let blocked = blocked_processes();
    WindowsFirewallStatus {
        transport,
        adapter,
        elevated: crate::engine::is_elevated(),
        rule_count: logged.len() as u32,
        blocked,
        message: if logged.is_empty() {
            "No VesperAppFirewall rules are installed".into()
        } else {
            format!("{} VesperAppFirewall rule(s) installed", logged.len())
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(id: &str, allow_wifi: bool, allow_mobile: bool) -> AppFirewallRule {
        AppFirewallRule {
            id: id.into(),
            label: id.into(),
            allow_wifi,
            allow_mobile,
        }
    }

    #[test]
    fn transport_selection_blocks_only_the_disallowed_network() {
        let rules = vec![
            rule("C:\\Apps\\chat.exe", false, true),
            rule("C:\\Apps\\stream.exe", true, false),
            rule("C:\\Apps\\both.exe", false, false),
            rule("C:\\Apps\\allowed.exe", true, true),
        ];
        let wifi = blocked_ids(&rules, "wifi");
        assert_eq!(wifi, vec!["C:\\Apps\\chat.exe", "C:\\Apps\\both.exe"]);
        let mobile = blocked_ids(&rules, "mobile");
        assert_eq!(mobile, vec!["C:\\Apps\\stream.exe", "C:\\Apps\\both.exe"]);
        assert!(blocked_ids(&rules, "ethernet").is_empty());
        assert!(blocked_ids(&rules, "unknown").is_empty());
    }

    #[test]
    fn rule_names_are_stable_and_tagged() {
        let first = rule_name_for("C:\\Apps\\Chat.exe");
        let second = rule_name_for("c:\\apps\\chat.exe");
        assert_eq!(first, second);
        assert!(first.starts_with(RULE_PREFIX));
        assert_ne!(first, rule_name_for("C:\\Apps\\Other.exe"));
        assert!(is_executable_identifier("C:\\Tools\\curl.exe"));
        assert!(!is_executable_identifier("com.example.chat"));
    }

    #[test]
    fn blocked_process_cache_round_trips() {
        set_blocked_cache(&["C:\\Apps\\both.exe".into()]);
        assert_eq!(blocked_processes(), vec!["C:\\Apps\\both.exe"]);
        set_blocked_cache(&[]);
        assert!(blocked_processes().is_empty());
    }
}
