#[cfg(not(any(windows, target_os = "linux")))]
use anyhow::bail;
use anyhow::Result;
#[cfg(any(windows, target_os = "linux"))]
use anyhow::{bail, Context};
use serde::{Deserialize, Serialize};

#[cfg_attr(not(windows), allow(dead_code))]
pub fn vesper_loopback_port(server: &str) -> Option<u16> {
    let mut http_port: Option<u16> = None;
    let mut https_port: Option<u16> = None;
    let mut socks_port: Option<u16> = None;
    let mut count = 0usize;
    for part in server.split(';') {
        let part = part.trim();
        if part.is_empty() {
            return None;
        }
        count += 1;
        let (scheme, target) = part.split_once('=')?;
        let port_str = target.trim().strip_prefix("127.0.0.1:")?;
        let port: u16 = port_str.parse().ok()?;
        if port == 0 {
            return None;
        }
        match scheme.trim().to_ascii_lowercase().as_str() {
            "http" if http_port.is_none() => http_port = Some(port),
            "https" if https_port.is_none() => https_port = Some(port),
            "socks" if socks_port.is_none() => socks_port = Some(port),
            _ => return None,
        }
    }
    if count != 3 {
        return None;
    }
    match (http_port, https_port, socks_port) {
        (Some(a), Some(b), Some(c)) if a == b && b == c => Some(a),
        _ => None,
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn is_vesper_loopback_proxy(server: &str) -> bool {
    vesper_loopback_port(server).is_some()
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn sanitize_snapshot(snapshot: ProxySnapshot) -> ProxySnapshot {
    if snapshot
        .server
        .as_deref()
        .is_some_and(is_vesper_loopback_proxy)
    {
        ProxySnapshot {
            enable: Some(0),
            server: None,
            bypass: None,
            #[cfg(target_os = "linux")]
            linux: snapshot.linux.clone(),
        }
    } else {
        snapshot
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProxySnapshot {
    #[serde(default)]
    pub enable: Option<u32>,
    #[serde(default)]
    pub server: Option<String>,
    #[serde(default)]
    pub bypass: Option<String>,
    #[cfg(target_os = "linux")]
    #[serde(default)]
    pub linux: Option<LinuxProxySnapshot>,
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LinuxProxySnapshot {
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub http_host: Option<String>,
    #[serde(default)]
    pub http_port: Option<u32>,
    #[serde(default)]
    pub https_host: Option<String>,
    #[serde(default)]
    pub https_port: Option<u32>,
    #[serde(default)]
    pub socks_host: Option<String>,
    #[serde(default)]
    pub socks_port: Option<u32>,
    #[serde(default)]
    pub ignore_hosts: Option<Vec<String>>,
    #[serde(default)]
    pub same_proxy: Option<bool>,
}

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use windows_sys::Win32::Networking::WinInet::{
        InternetSetOptionW, INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED,
    };
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
    use winreg::RegKey;

    const INTERNET_SETTINGS: &str =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";
    const PROXY_ENABLE: &str = "ProxyEnable";
    const PROXY_SERVER: &str = "ProxyServer";
    const PROXY_OVERRIDE: &str = "ProxyOverride";

    fn open(read_write: bool) -> Result<RegKey> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let permissions = if read_write {
            KEY_READ | KEY_WRITE
        } else {
            KEY_READ
        };
        hkcu.open_subkey_with_flags(INTERNET_SETTINGS, permissions)
            .context("opening WinINet Internet Settings")
    }

    fn read_u32(key: &RegKey, name: &str) -> Result<Option<u32>> {
        match key.get_value::<u32, _>(name) {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).with_context(|| format!("reading {name}")),
        }
    }

    fn read_string(key: &RegKey, name: &str) -> Result<Option<String>> {
        match key.get_value::<String, _>(name) {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).with_context(|| format!("reading {name}")),
        }
    }

    fn capture_raw() -> Result<ProxySnapshot> {
        let key = open(false)?;
        Ok(ProxySnapshot {
            enable: read_u32(&key, PROXY_ENABLE)?,
            server: read_string(&key, PROXY_SERVER)?,
            bypass: read_string(&key, PROXY_OVERRIDE)?,
        })
    }

    pub fn capture() -> Result<ProxySnapshot> {
        Ok(sanitize_snapshot(capture_raw()?))
    }

    pub fn apply(port: u16) -> Result<ProxySnapshot> {
        let snapshot = capture()?;
        let key = open(true)?;
        let server = format!("http=127.0.0.1:{port};https=127.0.0.1:{port};socks=127.0.0.1:{port}");
        let mut bypass = snapshot.bypass.clone().unwrap_or_default();
        if !bypass.split(';').any(|entry| entry.trim() == "<local>") {
            if !bypass.is_empty() {
                bypass.push(';');
            }
            bypass.push_str("<local>");
        }
        let result = (|| -> Result<()> {
            key.set_value(PROXY_ENABLE, &1u32)?;
            key.set_value(PROXY_SERVER, &server)?;
            key.set_value(PROXY_OVERRIDE, &bypass)?;
            refresh();
            Ok(())
        })();
        if let Err(error) = result {
            let _ = restore(&snapshot);
            return Err(error.context("applying the WinINet system proxy"));
        }
        Ok(snapshot)
    }

    pub fn restore(snapshot: &ProxySnapshot) -> Result<()> {
        let clean = sanitize_snapshot(snapshot.clone());
        let key = open(true)?;
        restore_value(&key, PROXY_ENABLE, clean.enable)?;
        restore_value(&key, PROXY_SERVER, clean.server.as_deref())?;
        restore_value(&key, PROXY_OVERRIDE, clean.bypass.as_deref())?;
        refresh();
        Ok(())
    }

    pub fn clear_dead_vesper_proxy() -> Result<bool> {
        let raw = capture_raw()?;
        if raw.enable != Some(1) {
            return Ok(false);
        }
        let Some(port) = raw.server.as_deref().and_then(vesper_loopback_port) else {
            return Ok(false);
        };
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        if std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(50)).is_ok()
        {
            return Ok(false);
        }
        restore(&ProxySnapshot {
            enable: Some(0),
            server: None,
            bypass: None,
        })?;
        Ok(true)
    }

    fn restore_value<T: winreg::types::ToRegValue>(
        key: &RegKey,
        name: &str,
        value: Option<T>,
    ) -> Result<()> {
        match value {
            Some(value) => key
                .set_value(name, &value)
                .with_context(|| format!("restoring {name}")),
            None => match key.delete_value(name) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error).with_context(|| format!("deleting {name}")),
            },
        }
    }

    fn refresh() {
        unsafe {
            InternetSetOptionW(
                std::ptr::null_mut(),
                INTERNET_OPTION_SETTINGS_CHANGED,
                std::ptr::null_mut(),
                0,
            );
            InternetSetOptionW(
                std::ptr::null_mut(),
                INTERNET_OPTION_REFRESH,
                std::ptr::null_mut(),
                0,
            );
        }
    }
}

#[cfg(windows)]
pub use windows_impl::{
    apply as apply_system_proxy, capture as capture_system_proxy, clear_dead_vesper_proxy,
    restore as restore_system_proxy,
};

#[cfg(target_os = "linux")]
mod linux_impl {
    use super::*;

    fn gsettings(args: &[&str]) -> Result<String> {
        let output = std::process::Command::new("gsettings")
            .args(args)
            .output()
            .with_context(|| format!("running gsettings {}", args.join(" ")))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            bail!("gsettings {} failed: {}", args.join(" "), stderr);
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    fn get(schema: &str, key: &str) -> Result<String> {
        gsettings(&["get", schema, key])
    }

    fn set(schema: &str, key: &str, value: &str) -> Result<()> {
        let _ = gsettings(&["set", schema, key, value])?;
        Ok(())
    }

    fn parse_u32(raw: &str) -> Option<u32> {
        raw.trim().parse().ok()
    }

    fn parse_string(raw: &str) -> Option<String> {
        let trimmed = raw.trim();
        if trimmed == "''" || trimmed.is_empty() {
            return None;
        }
        if let Some(value) = trimmed
            .strip_prefix('\'')
            .and_then(|v| v.strip_suffix('\''))
        {
            return Some(value.to_string());
        }
        if let Some(value) = trimmed.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
            return Some(value.to_string());
        }
        Some(trimmed.to_string())
    }

    fn parse_bool(raw: &str) -> Option<bool> {
        match raw.trim() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }

    pub(super) fn parse_strv(raw: &str) -> Vec<String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == "[]" || trimmed.starts_with("@as") {
            return Vec::new();
        }
        let inner = trimmed
            .strip_prefix('[')
            .and_then(|v| v.strip_suffix(']'))
            .unwrap_or(trimmed);
        if inner.trim().is_empty() {
            return Vec::new();
        }
        inner
            .split(',')
            .filter_map(|part| parse_string(part.trim()))
            .filter(|s| !s.is_empty())
            .collect()
    }

    fn format_strv(values: &[String]) -> String {
        let quoted = values
            .iter()
            .map(|v| format!("'{}'", v.replace('\'', "")))
            .collect::<Vec<_>>()
            .join(", ");
        format!("[{}]", quoted)
    }

    pub fn capture() -> Result<ProxySnapshot> {
        let mode = parse_string(&get("org.gnome.system.proxy", "mode")?);
        let ignore_hosts = parse_strv(&get("org.gnome.system.proxy", "ignore-hosts")?);
        let http_host = parse_string(&get("org.gnome.system.proxy.http", "host")?);
        let http_port = parse_u32(&get("org.gnome.system.proxy.http", "port")?);
        let https_host = parse_string(&get("org.gnome.system.proxy.https", "host")?);
        let https_port = parse_u32(&get("org.gnome.system.proxy.https", "port")?);
        let socks_host = parse_string(&get("org.gnome.system.proxy.socks", "host")?);
        let socks_port = parse_u32(&get("org.gnome.system.proxy.socks", "port")?);
        let same_proxy = parse_bool(&get("org.gnome.system.proxy", "use-same-proxy")?);
        let linux = LinuxProxySnapshot {
            mode: mode.clone(),
            http_host: http_host.clone(),
            http_port,
            https_host: https_host.clone(),
            https_port,
            socks_host: socks_host.clone(),
            socks_port,
            ignore_hosts: Some(ignore_hosts.clone()),
            same_proxy,
        };
        let enable = Some(if mode.as_deref() == Some("manual") {
            1
        } else {
            0
        });
        let server = if mode.as_deref() == Some("manual") {
            if http_host.as_deref() == Some("127.0.0.1")
                && https_host.as_deref() == Some("127.0.0.1")
                && socks_host.as_deref() == Some("127.0.0.1")
                && http_port.is_some()
                && http_port == https_port
                && http_port == socks_port
            {
                Some(format!(
                    "http=127.0.0.1:{0};https=127.0.0.1:{0};socks=127.0.0.1:{0}",
                    http_port.unwrap()
                ))
            } else {
                None
            }
        } else {
            None
        };
        let bypass = if ignore_hosts.is_empty() {
            None
        } else {
            Some(ignore_hosts.join(";"))
        };
        Ok(sanitize_snapshot(ProxySnapshot {
            enable,
            server,
            bypass,
            linux: Some(linux),
        }))
    }

    pub fn apply(port: u16) -> Result<ProxySnapshot> {
        let snapshot = capture()?;
        let backup = snapshot.clone();
        let mut ignore_hosts = snapshot
            .linux
            .as_ref()
            .and_then(|l| l.ignore_hosts.clone())
            .unwrap_or_default();
        for host in ["localhost", "127.0.0.0/8", "::1"] {
            if !ignore_hosts.iter().any(|v| v == host) {
                ignore_hosts.push(host.to_string());
            }
        }
        set("org.gnome.system.proxy.http", "host", "'127.0.0.1'")?;
        set("org.gnome.system.proxy.http", "port", &port.to_string())?;
        set("org.gnome.system.proxy.https", "host", "'127.0.0.1'")?;
        set("org.gnome.system.proxy.https", "port", &port.to_string())?;
        set("org.gnome.system.proxy.socks", "host", "'127.0.0.1'")?;
        set("org.gnome.system.proxy.socks", "port", &port.to_string())?;
        set(
            "org.gnome.system.proxy",
            "ignore-hosts",
            &format_strv(&ignore_hosts),
        )?;
        set("org.gnome.system.proxy", "mode", "'manual'")?;
        Ok(backup)
    }

    pub fn restore(snapshot: &ProxySnapshot) -> Result<()> {
        let Some(linux) = snapshot.linux.as_ref() else {
            // Best-effort fallback: disable manual proxy.
            let _ = set("org.gnome.system.proxy", "mode", "'none'");
            return Ok(());
        };
        if let Some(host) = linux.http_host.as_ref() {
            set(
                "org.gnome.system.proxy.http",
                "host",
                &format!("'{}'", host.replace('\'', "")),
            )?;
        }
        if let Some(port) = linux.http_port {
            set("org.gnome.system.proxy.http", "port", &port.to_string())?;
        }
        if let Some(host) = linux.https_host.as_ref() {
            set(
                "org.gnome.system.proxy.https",
                "host",
                &format!("'{}'", host.replace('\'', "")),
            )?;
        }
        if let Some(port) = linux.https_port {
            set("org.gnome.system.proxy.https", "port", &port.to_string())?;
        }
        if let Some(host) = linux.socks_host.as_ref() {
            set(
                "org.gnome.system.proxy.socks",
                "host",
                &format!("'{}'", host.replace('\'', "")),
            )?;
        }
        if let Some(port) = linux.socks_port {
            set("org.gnome.system.proxy.socks", "port", &port.to_string())?;
        }
        if let Some(ignore) = linux.ignore_hosts.as_ref() {
            set(
                "org.gnome.system.proxy",
                "ignore-hosts",
                &format_strv(ignore),
            )?;
        }
        if let Some(same) = linux.same_proxy {
            set(
                "org.gnome.system.proxy",
                "use-same-proxy",
                if same { "true" } else { "false" },
            )?;
        }
        let mode = linux.mode.as_deref().unwrap_or("none");
        set(
            "org.gnome.system.proxy",
            "mode",
            &format!("'{}'", mode.replace('\'', "")),
        )?;
        Ok(())
    }

    pub fn clear_dead_vesper_proxy() -> Result<bool> {
        let snapshot = capture()?;
        let is_dead = snapshot.linux.as_ref().and_then(|l| l.mode.as_deref()) == Some("manual")
            && snapshot
                .server
                .as_deref()
                .is_some_and(is_vesper_loopback_proxy);
        if !is_dead {
            return Ok(false);
        }
        let mut cleaned = snapshot.clone();
        cleaned.enable = Some(0);
        cleaned.server = None;
        if let Some(linux) = cleaned.linux.as_mut() {
            linux.mode = Some("none".into());
        }
        restore(&cleaned)?;
        Ok(true)
    }
}

#[cfg(target_os = "linux")]
pub use linux_impl::{
    apply as apply_system_proxy, capture as capture_system_proxy, clear_dead_vesper_proxy,
    restore as restore_system_proxy,
};

#[cfg(all(test, target_os = "linux"))]
mod linux_impl_test {
    pub fn parse_strv(raw: &str) -> Vec<String> {
        super::linux_impl::parse_strv(raw)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn apply_system_proxy(_port: u16) -> Result<ProxySnapshot> {
    bail!("system proxy mode is not implemented on this platform; use a TUN backend")
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn capture_system_proxy() -> Result<ProxySnapshot> {
    Ok(ProxySnapshot::default())
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn restore_system_proxy(_snapshot: &ProxySnapshot) -> Result<()> {
    Ok(())
}

#[cfg(not(any(windows, target_os = "linux")))]
#[allow(dead_code)]
pub fn clear_dead_vesper_proxy() -> Result<bool> {
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_round_trips_for_crash_recovery() {
        let snapshot = ProxySnapshot {
            enable: Some(1),
            server: Some("http=127.0.0.1:7890".into()),
            bypass: Some("<local>".into()),
            #[cfg(target_os = "linux")]
            linux: None,
        };
        let encoded = serde_json::to_string(&snapshot).unwrap();
        let decoded: ProxySnapshot = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, snapshot);
    }

    #[test]
    fn recognizes_only_exact_vesper_loopback_proxy_format() {
        assert_eq!(
            vesper_loopback_port(
                "http=127.0.0.1:17890;https=127.0.0.1:17890;socks=127.0.0.1:17890"
            ),
            Some(17890)
        );
        assert!(is_vesper_loopback_proxy(
            " HTTP=127.0.0.1:8080 ; HTTPS=127.0.0.1:8080 ; SOCKS=127.0.0.1:8080 "
        ));
        assert!(!is_vesper_loopback_proxy("http=127.0.0.1:7890"));
        assert!(!is_vesper_loopback_proxy(
            "http=127.0.0.1:17890;https=127.0.0.1:17891;socks=127.0.0.1:17890"
        ));
        assert!(!is_vesper_loopback_proxy(
            "http=10.0.0.2:8080;https=10.0.0.2:8080;socks=10.0.0.2:8080"
        ));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_parse_strv_handles_gvariant_forms() {
        use super::linux_impl_test::parse_strv;
        assert!(parse_strv("@as []").is_empty());
        assert!(parse_strv("[]").is_empty());
        assert_eq!(
            parse_strv("['localhost', '127.0.0.0/8']"),
            vec!["localhost".to_string(), "127.0.0.0/8".to_string()]
        );
    }

    #[test]
    fn sanitize_snapshot_clears_vesper_loopback_and_preserves_other_proxies() {
        let poisoned = ProxySnapshot {
            enable: Some(1),
            server: Some("http=127.0.0.1:17890;https=127.0.0.1:17890;socks=127.0.0.1:17890".into()),
            bypass: Some("<local>".into()),
            #[cfg(target_os = "linux")]
            linux: None,
        };
        assert_eq!(
            sanitize_snapshot(poisoned),
            ProxySnapshot {
                enable: Some(0),
                server: None,
                bypass: None,
                #[cfg(target_os = "linux")]
                linux: None,
            }
        );

        let third_party = ProxySnapshot {
            enable: Some(1),
            server: Some("http=127.0.0.1:7890".into()),
            bypass: Some("<local>;10.*".into()),
            #[cfg(target_os = "linux")]
            linux: None,
        };
        assert_eq!(sanitize_snapshot(third_party.clone()), third_party);
    }
}
