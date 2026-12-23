#[cfg(not(windows))]
use anyhow::bail;
#[cfg(windows)]
use anyhow::Context;
use anyhow::Result;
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

#[cfg(not(windows))]
pub fn apply_system_proxy(_port: u16) -> Result<ProxySnapshot> {
    bail!("system proxy mode is implemented on Windows; use a TUN backend on this platform")
}

#[cfg(not(windows))]
pub fn capture_system_proxy() -> Result<ProxySnapshot> {
    Ok(ProxySnapshot::default())
}

#[cfg(not(windows))]
pub fn restore_system_proxy(_snapshot: &ProxySnapshot) -> Result<()> {
    Ok(())
}

#[cfg(not(windows))]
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

    #[test]
    fn sanitize_snapshot_clears_vesper_loopback_and_preserves_other_proxies() {
        let poisoned = ProxySnapshot {
            enable: Some(1),
            server: Some("http=127.0.0.1:17890;https=127.0.0.1:17890;socks=127.0.0.1:17890".into()),
            bypass: Some("<local>".into()),
        };
        assert_eq!(
            sanitize_snapshot(poisoned),
            ProxySnapshot {
                enable: Some(0),
                server: None,
                bypass: None,
            }
        );

        let third_party = ProxySnapshot {
            enable: Some(1),
            server: Some("http=127.0.0.1:7890".into()),
            bypass: Some("<local>;10.*".into()),
        };
        assert_eq!(sanitize_snapshot(third_party.clone()), third_party);
    }
}
