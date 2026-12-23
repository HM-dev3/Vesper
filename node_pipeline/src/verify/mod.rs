pub mod singbox;
pub mod tunnel;

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::timeout;

use crate::parse::NodeDraft;
use vpn_core::ProtocolKind;

pub use tunnel::{local_exit_ip, verify_all, VerifiedNode, Verifier, VerifyOutcome, VerifyReject};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReachReject {
    pub code: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Tcp,
    Udp,
}

pub fn reach_transport(node: &NodeDraft) -> Transport {
    match node.protocol {
        ProtocolKind::VlessReality | ProtocolKind::Trojan | ProtocolKind::Shadowsocks => {
            Transport::Tcp
        }
        ProtocolKind::OpenvpnVpngate => {
            if node.config.openvpn_proto.as_deref() == Some("tcp") {
                Transport::Tcp
            } else {
                Transport::Udp
            }
        }
        ProtocolKind::Hysteria2
        | ProtocolKind::Tuic
        | ProtocolKind::Masque
        | ProtocolKind::Wireguard => Transport::Udp,
    }
}

pub async fn stage1_filter(
    nodes: &[NodeDraft],
    concurrency: usize,
    per_node: Duration,
) -> Vec<(usize, Result<IpAddr, ReachReject>)> {
    let semaphore = Arc::new(Semaphore::new(concurrency.max(1)));
    let mut tasks = JoinSet::new();
    for (index, node) in nodes.iter().cloned().enumerate() {
        let semaphore = semaphore.clone();
        tasks.spawn(async move {
            let _permit = semaphore
                .acquire_owned()
                .await
                .expect("stage-1 semaphore is never closed");
            let result = check_reachable(&node, per_node).await;
            (index, result)
        });
    }
    let mut slots: Vec<Option<(usize, Result<IpAddr, ReachReject>)>> =
        (0..nodes.len()).map(|_| None).collect();
    while let Some(joined) = tasks.join_next().await {
        if let Ok((index, result)) = joined {
            slots[index] = Some((index, result));
        }
    }
    slots.into_iter().flatten().collect()
}

pub async fn check_reachable(node: &NodeDraft, per_node: Duration) -> Result<IpAddr, ReachReject> {
    match timeout(per_node, reachable_inner(node)).await {
        Ok(result) => result,
        Err(_) => Err(ReachReject {
            code: "reach_timeout",
            detail: "stage 1 reachability timed out".into(),
        }),
    }
}

async fn reachable_inner(node: &NodeDraft) -> Result<IpAddr, ReachReject> {
    let (addresses, was_domain) = if let Ok(ip) = node.host.parse::<IpAddr>() {
        if !is_public_ip(&ip) {
            return Err(ReachReject {
                code: "non_public_endpoint",
                detail: format!("{} is not a public internet address", node.host),
            });
        }
        (vec![SocketAddr::new(ip, node.port)], false)
    } else {
        let resolved = tokio::net::lookup_host((node.host.as_str(), node.port))
            .await
            .map_err(|error| ReachReject {
                code: "dns_unresolvable",
                detail: format!("{error:#}"),
            })?
            .collect::<Vec<_>>();
        if resolved.is_empty() {
            return Err(ReachReject {
                code: "dns_unresolvable",
                detail: "host resolved to no addresses".into(),
            });
        }
        (resolved, true)
    };

    let public: Vec<SocketAddr> = addresses
        .iter()
        .copied()
        .filter(|address| is_public_ip(&address.ip()))
        .collect();
    if public.is_empty() {
        return Err(ReachReject {
            code: if was_domain {
                "dns_hijack"
            } else {
                "non_public_endpoint"
            },
            detail: "endpoint resolved only to non-public addresses".into(),
        });
    }
    if was_domain && public.len() != addresses.len() {
        return Err(ReachReject {
            code: "dns_hijack",
            detail: "DNS returned a mix of public and non-public addresses".into(),
        });
    }

    match reach_transport(node) {
        Transport::Tcp => tcp_reachable(&public).await,
        Transport::Udp => udp_reachable(&public).await,
    }
}

async fn tcp_reachable(addresses: &[SocketAddr]) -> Result<IpAddr, ReachReject> {
    let mut last_error = None;
    for address in addresses.iter().take(4) {
        match timeout(Duration::from_millis(600), TcpStream::connect(address)).await {
            Ok(Ok(stream)) => {
                stream.set_nodelay(true).ok();
                return Ok(address.ip());
            }
            Ok(Err(error)) => last_error = Some(error.to_string()),
            Err(_) => last_error = Some("connect timed out".into()),
        }
    }
    Err(ReachReject {
        code: "tcp_unreachable",
        detail: last_error.unwrap_or_else(|| "no candidate address".into()),
    })
}

async fn udp_reachable(addresses: &[SocketAddr]) -> Result<IpAddr, ReachReject> {
    let mut last_error = None;
    for address in addresses.iter().take(4) {
        let bind: SocketAddr = if address.is_ipv4() {
            "0.0.0.0:0".parse().expect("static bind")
        } else {
            "[::]:0".parse().expect("static bind")
        };
        let socket = match UdpSocket::bind(bind).await {
            Ok(socket) => socket,
            Err(error) => {
                last_error = Some(error.to_string());
                continue;
            }
        };
        if let Err(error) = socket.connect(address).await {
            last_error = Some(error.to_string());
            continue;
        }
        let payload = [
            (std::process::id() & 0xff) as u8,
            0x51,
            0x55,
            0x49,
            0x43,
            (address.port() >> 8) as u8,
            address.port() as u8,
        ];
        if let Err(error) = socket.send(&payload).await {
            last_error = Some(error.to_string());
            continue;
        }
        let mut buffer = [0u8; 64];
        match timeout(Duration::from_millis(700), socket.recv(&mut buffer)).await {
            Ok(Ok(_)) => return Ok(address.ip()),
            Err(_) => return Ok(address.ip()),
            Ok(Err(error)) => {
                last_error = Some(error.to_string());
            }
        }
    }
    Err(ReachReject {
        code: "udp_unreachable",
        detail: last_error.unwrap_or_else(|| "no UDP response".into()),
    })
}

pub fn is_public_ip(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_v4(&v4);
            }
            is_public_v6(v6)
        }
    }
}

fn is_public_v4(ip: &Ipv4Addr) -> bool {
    let octets = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.is_documentation()
        || (octets[0] == 100 && (64..=127).contains(&octets[1]))
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 0)
        || (octets[0] == 198 && (octets[1] == 18 || octets[1] == 19))
        || octets[0] >= 240)
}

fn is_public_v6(ip: &Ipv6Addr) -> bool {
    let segments = ip.segments();
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (segments[0] & 0xfe00) == 0xfc00
        || (segments[0] & 0xffc0) == 0xfe80
        || (segments[0] == 0x2001 && segments[1] == 0x0db8))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vpn_core::NodeConfig;

    fn node(protocol: ProtocolKind, proto: Option<&str>) -> NodeDraft {
        NodeDraft::new(
            "test",
            0,
            "127.0.0.1",
            443,
            protocol,
            None,
            NodeConfig {
                uuid: Some("7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90".into()),
                password: Some("pw".into()),
                method: Some("aes-256-gcm".into()),
                wireguard_private_key: Some("priv".into()),
                wireguard_peer_public_key: Some("peer".into()),
                openvpn_config_b64: Some("ZGV2IHR1bg==".into()),
                openvpn_proto: proto.map(str::to_string),
                ..NodeConfig::default()
            },
        )
        .unwrap()
    }

    #[test]
    fn public_ip_classification_covers_special_ranges() {
        for public in ["8.8.8.8", "1.1.1.1", "2001:4860:4860::8888"] {
            assert!(is_public_ip(&public.parse().unwrap()), "{public}");
        }
        for private in [
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "127.0.0.1",
            "100.64.0.1",
            "192.0.2.1",
            "198.18.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "::1",
            "fd00::1",
            "fe80::1",
            "2001:db8::1",
        ] {
            assert!(!is_public_ip(&private.parse().unwrap()), "{private}");
        }
    }

    #[test]
    fn transport_mapping_follows_protocol_semantics() {
        assert_eq!(
            reach_transport(&node(ProtocolKind::VlessReality, None)),
            Transport::Tcp
        );
        assert_eq!(
            reach_transport(&node(ProtocolKind::Trojan, None)),
            Transport::Tcp
        );
        assert_eq!(
            reach_transport(&node(ProtocolKind::Hysteria2, None)),
            Transport::Udp
        );
        assert_eq!(
            reach_transport(&node(ProtocolKind::Wireguard, None)),
            Transport::Udp
        );
        assert_eq!(
            reach_transport(&node(ProtocolKind::OpenvpnVpngate, Some("tcp"))),
            Transport::Tcp
        );
        assert_eq!(
            reach_transport(&node(ProtocolKind::OpenvpnVpngate, Some("udp"))),
            Transport::Udp
        );
    }

    #[tokio::test]
    async fn loopback_targets_are_rejected_before_probing() {
        let error = check_reachable(
            &node(ProtocolKind::Trojan, None),
            Duration::from_millis(300),
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, "non_public_endpoint");
    }
}
