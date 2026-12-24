use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use quinn::crypto::rustls::QuicClientConfig;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use crate::manifest::{EndpointNode, ProtocolKind};
use crate::models::PingResult;

const SAMPLES: u32 = 3;
const SAMPLE_GAP: Duration = Duration::from_millis(120);
const TCP_TIMEOUT: Duration = Duration::from_millis(2_000);
const QUIC_TIMEOUT: Duration = Duration::from_millis(2_500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeMethod {
    Tcp,
    Tls,
    Quic,
    Unsupported(&'static str),
}

impl ProbeMethod {
    pub const fn label(self) -> &'static str {
        match self {
            ProbeMethod::Tcp => "tcp_connect",
            ProbeMethod::Tls => "tls_handshake",
            ProbeMethod::Quic => "quic_handshake",
            ProbeMethod::Unsupported(_) => "unsupported",
        }
    }
}

pub fn method_for(node: &EndpointNode) -> ProbeMethod {
    match node.protocol {
        ProtocolKind::VlessReality => {
            if node.config.reality_public_key.is_some() {
                ProbeMethod::Tcp
            } else if node.config.tls.unwrap_or(false) || node.config.sni.is_some() {
                ProbeMethod::Tls
            } else {
                ProbeMethod::Tcp
            }
        }
        ProtocolKind::Trojan => ProbeMethod::Tls,
        ProtocolKind::Hysteria2 | ProtocolKind::Tuic | ProtocolKind::Masque => ProbeMethod::Quic,
        ProtocolKind::Shadowsocks => ProbeMethod::Tcp,
        ProtocolKind::Wireguard => {
            ProbeMethod::Unsupported("wireguard handshake requires the tunnel engine")
        }
        ProtocolKind::OpenvpnVpngate => {
            if node.config.openvpn_proto.as_deref() == Some("udp") {
                ProbeMethod::Unsupported("OpenVPN/UDP latency requires the tunnel engine")
            } else {
                ProbeMethod::Tcp
            }
        }
    }
}

#[derive(Debug)]
struct NoCertificateVerification(Arc<rustls::crypto::CryptoProvider>);

impl ServerCertVerifier for NoCertificateVerification {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            certificate,
            signature,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            certificate,
            signature,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

fn tls_config(quic: bool) -> Result<ClientConfig> {
    crate::crypto::ensure_provider();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = Arc::new(NoCertificateVerification(provider.clone()));
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    if quic {
        config.alpn_protocols = vec![b"h3".to_vec()];
    }
    Ok(config)
}

fn server_name(host: &str) -> Result<ServerName<'static>> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(ServerName::IpAddress(ip.into()));
    }
    ServerName::try_from(host.to_string()).map_err(|err| anyhow!("invalid SNI {host}: {err}"))
}

fn elapsed_ms(start: Instant) -> u32 {
    u32::try_from(start.elapsed().as_millis())
        .unwrap_or(u32::MAX)
        .max(1)
}

pub(crate) async fn measure_tcp(host: &str, port: u16, timeout: Duration) -> Result<u32> {
    let start = Instant::now();
    let connect = async {
        let stream = TcpStream::connect((host, port)).await?;
        stream.set_nodelay(true)?;
        Ok::<(), std::io::Error>(())
    };
    tokio::time::timeout(timeout, connect)
        .await
        .map_err(|_| anyhow!("tcp connect timed out"))??;
    Ok(elapsed_ms(start))
}

pub(crate) async fn measure_tls(
    host: &str,
    port: u16,
    sni: &str,
    timeout: Duration,
) -> Result<u32> {
    let start = Instant::now();
    let handshake = async {
        let stream = TcpStream::connect((host, port)).await?;
        stream.set_nodelay(true)?;
        let connector = TlsConnector::from(Arc::new(tls_config(false)?));
        let _session = connector.connect(server_name(sni)?, stream).await?;
        Ok::<(), anyhow::Error>(())
    };
    tokio::time::timeout(timeout, handshake)
        .await
        .map_err(|_| anyhow!("tls handshake timed out"))??;
    Ok(elapsed_ms(start))
}

pub(crate) async fn measure_quic(
    host: &str,
    port: u16,
    sni: &str,
    timeout: Duration,
) -> Result<u32> {
    let start = Instant::now();
    let handshake = async {
        let addrs: Vec<_> = tokio::net::lookup_host((host, port)).await?.collect();
        let addr = addrs
            .iter()
            .find(|addr| addr.is_ipv4())
            .or_else(|| addrs.first())
            .copied()
            .ok_or_else(|| anyhow!("host {host} resolved to no addresses"))?;
        let bind: std::net::SocketAddr = if addr.is_ipv4() {
            "0.0.0.0:0".parse().expect("static IPv4 bind")
        } else {
            "[::]:0".parse().expect("static IPv6 bind")
        };
        let mut endpoint = quinn::Endpoint::client(bind)?;
        let config =
            quinn::ClientConfig::new(Arc::new(QuicClientConfig::try_from(tls_config(true)?)?));
        endpoint.set_default_client_config(config);
        let connection = endpoint.connect(addr, sni)?.await?;
        connection.close(0u32.into(), b"probe");
        Ok::<(), anyhow::Error>(())
    };
    tokio::time::timeout(timeout, handshake)
        .await
        .map_err(|_| anyhow!("quic handshake timed out"))??;
    Ok(elapsed_ms(start))
}

pub(crate) fn summarize(samples: &[u32]) -> Option<(u32, u32)> {
    if samples.is_empty() {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let median = if sorted.len() % 2 == 1 {
        sorted[sorted.len() / 2]
    } else {
        let upper = sorted[sorted.len() / 2];
        let lower = sorted[sorted.len() / 2 - 1];
        (u32::try_from((u64::from(lower) + u64::from(upper)) / 2).unwrap_or(u32::MAX)).max(1)
    };
    let jitter = sorted[sorted.len() - 1].saturating_sub(sorted[0]);
    Some((median.max(1), jitter))
}

pub async fn probe_node(node: &EndpointNode) -> PingResult {
    let method = method_for(node);
    if let ProbeMethod::Unsupported(reason) = method {
        return PingResult {
            node_id: node.id.clone(),
            ok: false,
            method: method.label().into(),
            latency_ms: None,
            jitter_ms: None,
            samples: 0,
            error: Some(reason.into()),
        };
    }

    let sni = node
        .config
        .sni
        .clone()
        .or_else(|| node.config.host_header.clone())
        .unwrap_or_else(|| node.host.clone());

    let mut samples = Vec::with_capacity(SAMPLES as usize);
    let mut last_error = None;

    for index in 0..SAMPLES {
        if index > 0 {
            tokio::time::sleep(SAMPLE_GAP).await;
        }
        let outcome = match method {
            ProbeMethod::Tcp => measure_tcp(&node.host, node.port, TCP_TIMEOUT).await,
            ProbeMethod::Tls => measure_tls(&node.host, node.port, &sni, TCP_TIMEOUT).await,
            ProbeMethod::Quic => measure_quic(&node.host, node.port, &sni, QUIC_TIMEOUT).await,
            ProbeMethod::Unsupported(_) => unreachable!(),
        };
        match outcome {
            Ok(latency) => samples.push(latency),
            Err(err) => {
                if last_error.is_none() {
                    last_error = Some(format!("{err:#}"));
                }
            }
        }
    }

    match summarize(&samples) {
        Some((latency_ms, jitter_ms)) => PingResult {
            node_id: node.id.clone(),
            ok: true,
            method: method.label().into(),
            latency_ms: Some(latency_ms),
            jitter_ms: Some(jitter_ms),
            samples: samples.len() as u32,
            error: None,
        },
        None => PingResult {
            node_id: node.id.clone(),
            ok: false,
            method: method.label().into(),
            latency_ms: None,
            jitter_ms: None,
            samples: 0,
            error: last_error.or_else(|| Some("probe failed".into())),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::NodeConfig;

    fn node(protocol: ProtocolKind, config: NodeConfig) -> EndpointNode {
        EndpointNode {
            id: "probe-test".into(),
            host: "127.0.0.1".into(),
            port: 443,
            protocol,
            display_name: "test".into(),
            credential_hash: "b".repeat(64),
            latency_ms: 10,
            ci_latency_ms: 10,
            median_rtt_ms: 10,
            jitter_ms: 1,
            uptime_ratio: 1.0,
            packet_stability: 1.0,
            quality_score: 1.0,
            throughput_kbps: 0,
            stealth_capable: false,
            exit_ip: "203.0.113.1".into(),
            verified_at: 0,
            config,
            transport: String::new(),
            asn_group: String::new(),
            tspu_throttled_asn: false,
        }
    }

    #[test]
    fn summarize_handles_odd_even_and_empty() {
        assert_eq!(summarize(&[]), None);
        assert_eq!(summarize(&[40, 30, 50]), Some((40, 20)));
        assert_eq!(summarize(&[10, 20, 30, 40]), Some((25, 30)));
        assert_eq!(summarize(&[0]), Some((1, 0)));
    }

    #[test]
    fn probe_methods_are_protocol_aware() {
        let mut reality = NodeConfig::default();
        reality.reality_public_key = Some("key".into());
        assert_eq!(
            method_for(&node(ProtocolKind::VlessReality, reality)),
            ProbeMethod::Tcp
        );

        let mut tls_vless = NodeConfig::default();
        tls_vless.tls = Some(true);
        assert_eq!(
            method_for(&node(ProtocolKind::VlessReality, tls_vless)),
            ProbeMethod::Tls
        );

        assert_eq!(
            method_for(&node(ProtocolKind::Trojan, NodeConfig::default())),
            ProbeMethod::Tls
        );
        assert_eq!(
            method_for(&node(ProtocolKind::Hysteria2, NodeConfig::default())),
            ProbeMethod::Quic
        );
        assert_eq!(
            method_for(&node(ProtocolKind::Wireguard, NodeConfig::default())),
            ProbeMethod::Unsupported("wireguard handshake requires the tunnel engine")
        );
        let mut ovpn_udp = NodeConfig::default();
        ovpn_udp.openvpn_proto = Some("udp".into());
        assert!(matches!(
            method_for(&node(ProtocolKind::OpenvpnVpngate, ovpn_udp)),
            ProbeMethod::Unsupported(_)
        ));
    }

    #[tokio::test]
    async fn tcp_probe_measures_a_loopback_listener() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            if let Ok((stream, _)) = listener.accept().await {
                drop(stream);
            }
        });
        let latency = measure_tcp("127.0.0.1", port, Duration::from_secs(1))
            .await
            .unwrap();
        assert!(latency >= 1);
    }

    #[tokio::test]
    async fn unsupported_protocols_return_structured_errors() {
        let result = probe_node(&node(ProtocolKind::Wireguard, NodeConfig::default())).await;
        assert!(!result.ok);
        assert_eq!(result.method, "unsupported");
        assert!(result.error.unwrap().contains("tunnel engine"));
    }
}
