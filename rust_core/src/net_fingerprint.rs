use sha2::{Digest, Sha256};

pub fn host_fingerprint() -> String {
    if let Ok(raw) = std::env::var("VESPER_NETWORK_FINGERPRINT") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    #[cfg(all(windows, feature = "ffi"))]
    {
        if let Some(found) = windows_fingerprint() {
            return found;
        }
    }
    "host-default".to_string()
}

pub fn fingerprint_from_parts(parts: &[String]) -> String {
    let mut sorted: Vec<&str> = parts
        .iter()
        .map(String::as_str)
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    sorted.sort_unstable();
    sorted.dedup();
    let mut hasher = Sha256::new();
    hasher.update(sorted.join("|").as_bytes());
    let digest = hasher.finalize();
    let hex: String = digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("net-{hex}")
}

#[cfg(all(windows, feature = "ffi"))]
fn windows_fingerprint() -> Option<String> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::AF_INET;

    const GAA_FLAG_INCLUDE_GATEWAYS: u32 = 0x0080;
    const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;
    const ERROR_BUFFER_OVERFLOW: u32 = 111;
    const ERROR_SUCCESS: u32 = 0;

    unsafe fn ipv4_of(
        sockaddr: *const windows_sys::Win32::Networking::WinSock::SOCKADDR,
    ) -> Option<[u8; 4]> {
        if sockaddr.is_null() {
            return None;
        }
        let family = (*sockaddr).sa_family;
        if family != AF_INET {
            return None;
        }
        let raw = std::slice::from_raw_parts(sockaddr as *const u8, 8);
        Some([raw[4], raw[5], raw[6], raw[7]])
    }

    unsafe {
        let mut size: u32 = 16 * 1024;
        let mut buffer: Vec<u64> = Vec::new();
        for _ in 0..3 {
            buffer = vec![0u64; (size as usize + 7) / 8];
            let rc = GetAdaptersAddresses(
                AF_INET as u32,
                GAA_FLAG_INCLUDE_GATEWAYS,
                std::ptr::null(),
                buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
                &mut size,
            );
            if rc == ERROR_SUCCESS {
                break;
            }
            if rc != ERROR_BUFFER_OVERFLOW {
                return None;
            }
        }
        let mut current = buffer.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        let header_size = std::mem::size_of::<IP_ADAPTER_ADDRESSES_LH>();
        let buffer_start = buffer.as_ptr() as usize;
        let buffer_end = buffer_start + buffer.len() * 8;
        let mut parts: Vec<String> = Vec::new();
        let mut guard = 0usize;
        while !current.is_null() && guard < 256 {
            guard += 1;
            let addr = current as usize;
            if addr < buffer_start || addr + header_size > buffer_end {
                break;
            }
            let adapter = &*current;
            let next = adapter.Next;
            if adapter.IfType != IF_TYPE_SOFTWARE_LOOPBACK && adapter.OperStatus == IfOperStatusUp {
                let mut unicast: Option<[u8; 4]> = None;
                let mut unicast_ptr = adapter.FirstUnicastAddress;
                let mut steps = 0;
                while !unicast_ptr.is_null() && steps < 32 {
                    steps += 1;
                    let entry = &*unicast_ptr;
                    if let Some(ip) = ipv4_of(entry.Address.lpSockaddr) {
                        unicast = Some(ip);
                        break;
                    }
                    unicast_ptr = entry.Next;
                }
                let mut gateway: Option<[u8; 4]> = None;
                let mut gateway_ptr = adapter.FirstGatewayAddress;
                let mut gsteps = 0;
                while !gateway_ptr.is_null() && gsteps < 16 {
                    gsteps += 1;
                    let entry = &*gateway_ptr;
                    if let Some(ip) = ipv4_of(entry.Address.lpSockaddr) {
                        gateway = Some(ip);
                        break;
                    }
                    gateway_ptr = entry.Next;
                }
                if let Some(ip) = unicast {
                    let if_index = adapter.Anonymous1.Anonymous.IfIndex;
                    let gw_text = gateway
                        .map(|g| format!("{}.{}.{}.{}", g[0], g[1], g[2], g[3]))
                        .unwrap_or_default();
                    parts.push(format!(
                        "if{}:{}.{}.{}.{}:{gw_text}",
                        if_index, ip[0], ip[1], ip[2], ip[3]
                    ));
                }
            }
            current = next;
        }
        if parts.is_empty() {
            return None;
        }
        Some(fingerprint_from_parts(&parts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_is_stable_order_independent_and_hex() {
        let a = fingerprint_from_parts(&["10.0.0.5".into(), "10.0.0.1".into()]);
        let b = fingerprint_from_parts(&["10.0.0.1".into(), "10.0.0.5".into(), "".into()]);
        assert_eq!(a, b);
        assert!(a.starts_with("net-"));
        assert_eq!(a.len(), 4 + 16);
        assert_ne!(a, fingerprint_from_parts(&["10.0.0.9".into()]));
    }
}
