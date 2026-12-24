use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use rand::RngCore;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpSocket, TcpStream, UdpSocket};
use tokio::sync::Mutex as AsyncMutex;
use tokio_rustls::TlsConnector;
use url::Url;

use crate::presets::{self, ResolverPreset};
use crate::wire::parse_query;

const MAX_DNS_BYTES: usize = 65_535;
const QUERY_TIMEOUT: Duration = Duration::from_secs(3);
const DOT_TIMEOUT: Duration = Duration::from_secs(3);

pub trait SocketProtector: Send + Sync {
    fn protect(&self, fd: i32) -> bool;
    fn bind(&self, fd: i32) -> bool;
}

pub struct NoopProtector;

impl SocketProtector for NoopProtector {
    fn protect(&self, _fd: i32) -> bool {
        true
    }

    fn bind(&self, _fd: i32) -> bool {
        true
    }
}

#[derive(Debug, Clone)]
pub struct CustomResolver {
    pub id: String,
    pub name: String,
    pub protocol: String,
    pub hostname: String,
    pub endpoint: String,
    pub bootstrap_v4: Vec<String>,
    pub bootstrap_v6: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Target {
    pub id: String,
    pub provider: String,
    pub label: String,
    pub hostname: String,
    pub bootstrap_v4: Vec<String>,
    pub bootstrap_v6: Vec<String>,
    pub doq: Option<String>,
    pub doh: Option<String>,
    pub dot: Option<String>,
    pub udp: Option<String>,
}

impl Target {
    pub fn from_preset(preset: &ResolverPreset) -> Self {
        Self {
            id: preset.id.into(),
            provider: preset.provider.into(),
            label: preset.label.into(),
            hostname: preset.hostname.into(),
            bootstrap_v4: preset
                .bootstrap_v4
                .iter()
                .map(|value| value.to_string())
                .collect(),
            bootstrap_v6: preset
                .bootstrap_v6
                .iter()
                .map(|value| value.to_string())
                .collect(),
            doq: preset.doq.map(str::to_string),
            doh: preset.doh.map(str::to_string),
            dot: preset.dot.map(str::to_string),
            udp: preset.udp.map(str::to_string),
        }
    }

    pub fn from_custom(custom: &CustomResolver) -> Self {
        let protocol = custom.protocol.to_ascii_lowercase();
        let mut target = Self {
            id: custom.id.clone(),
            provider: "Custom".into(),
            label: custom.name.clone(),
            hostname: custom.hostname.clone(),
            bootstrap_v4: custom.bootstrap_v4.clone(),
            bootstrap_v6: custom.bootstrap_v6.clone(),
            doq: None,
            doh: None,
            dot: None,
            udp: None,
        };
        match protocol.as_str() {
            "doq" => target.doq = Some(custom.endpoint.clone()),
            "doh" => target.doh = Some(custom.endpoint.clone()),
            "dot" => target.dot = Some(custom.endpoint.clone()),
            _ => target.udp = Some(custom.endpoint.clone()),
        }
        target
    }

    pub fn from_id(id: &str, custom: Option<&CustomResolver>) -> Option<Self> {
        if id == "custom" {
            return custom.map(Self::from_custom);
        }
        presets::find(id).map(Self::from_preset)
    }

    fn primary_bootstrap(&self) -> Option<IpAddr> {
        self.bootstrap_v4
            .iter()
            .find_map(|value| value.parse::<Ipv4Addr>().ok().map(IpAddr::V4))
            .or_else(|| {
                self.bootstrap_v6
                    .iter()
                    .find_map(|value| value.parse::<Ipv6Addr>().ok().map(IpAddr::V6))
            })
    }
}

#[derive(Debug, Clone)]
pub struct ResolveOutcome {
    pub wire: Vec<u8>,
    pub protocol: String,
    pub fallback: bool,
    pub upstream_name: String,
    pub elapsed_ms: u64,
}

struct DoqPool {
    endpoint: quinn::Endpoint,
    connection: AsyncMutex<Option<quinn::Connection>>,
    remote: SocketAddr,
    server_name: String,
}

pub struct UpstreamClient {
    target: Target,
    protector: Arc<dyn SocketProtector>,
    dot: AsyncMutex<Option<tokio_rustls::client::TlsStream<TcpStream>>>,
    doq: AsyncMutex<Option<Arc<DoqPool>>>,
    doq_backoff_until: Mutex<Option<Instant>>,
    doh: Mutex<HashMap<String, reqwest::Client>>,
}

impl UpstreamClient {
    pub fn new(target: Target, protector: Arc<dyn SocketProtector>) -> Self {
        Self {
            target,
            protector,
            dot: AsyncMutex::new(None),
            doq: AsyncMutex::new(None),
            doq_backoff_until: Mutex::new(None),
            doh: Mutex::new(HashMap::new()),
        }
    }

    pub fn target(&self) -> &Target {
        &self.target
    }

    pub async fn resolve(&self, query: &[u8]) -> Result<ResolveOutcome> {
        self.resolve_with_timeout(query, QUERY_TIMEOUT).await
    }

    pub async fn resolve_with_timeout(
        &self,
        query: &[u8],
        query_timeout: Duration,
    ) -> Result<ResolveOutcome> {
        parse_query(query).context("DNS query is malformed")?;
        let started = Instant::now();
        let mut tried_doq = false;
        let mut errors = Vec::new();

        if let Some(doq) = self.target.doq.clone() {
            tried_doq = true;
            if self.doq_in_backoff() {
                errors.push("DoQ: cooling down after a failed handshake".into());
            } else {
                match timeout(query_timeout, self.query_doq(&doq, query)).await {
                    Ok(response) => {
                        self.clear_doq_backoff();
                        return Ok(outcome(response, "DoQ", false, &self.target.label, started));
                    }
                    Err(error) => {
                        self.start_doq_backoff();
                        errors.push(format!("DoQ: {error:#}"));
                    }
                }
            }
        }

        if let Some(doh) = self.target.doh.clone() {
            match timeout(query_timeout, self.query_doh(&doh, query)).await {
                Ok(response) => {
                    return Ok(outcome(
                        response,
                        if tried_doq { "DoH · fallback" } else { "DoH" },
                        tried_doq,
                        &self.target.label,
                        started,
                    ))
                }
                Err(error) => errors.push(format!("DoH: {error:#}")),
            }
        }

        if let Some(dot) = self.target.dot.clone() {
            match timeout(query_timeout, self.query_dot(&dot, query)).await {
                Ok(response) => {
                    return Ok(outcome(
                        response,
                        if tried_doq { "DoT · fallback" } else { "DoT" },
                        tried_doq,
                        &self.target.label,
                        started,
                    ))
                }
                Err(error) => errors.push(format!("DoT: {error:#}")),
            }
        }

        if let Some(udp) = self.target.udp.clone() {
            match timeout(query_timeout, self.query_udp(&udp, query)).await {
                Ok(response) => {
                    return Ok(outcome(
                        response,
                        if tried_doq { "UDP · fallback" } else { "UDP" },
                        tried_doq,
                        &self.target.label,
                        started,
                    ))
                }
                Err(error) => errors.push(format!("UDP: {error:#}")),
            }
        }

        bail!("all transports failed: {}", errors.join("; "))
    }

    pub async fn warm_up(&self) {
        let query = probe_query("cloudflare.com");
        let _ = self
            .resolve_with_timeout(&query, Duration::from_millis(1200))
            .await;
    }

    pub async fn probe_primary(&self, query: &[u8]) -> Result<ResolveOutcome> {
        self.resolve(query).await
    }

    fn doq_in_backoff(&self) -> bool {
        self.doq_backoff_until
            .lock()
            .ok()
            .and_then(|value| *value)
            .map(|until| Instant::now() < until)
            .unwrap_or(false)
    }

    fn start_doq_backoff(&self) {
        if let Ok(mut value) = self.doq_backoff_until.lock() {
            *value = Some(Instant::now() + Duration::from_secs(30));
        }
    }

    fn clear_doq_backoff(&self) {
        if let Ok(mut value) = self.doq_backoff_until.lock() {
            *value = None;
        }
    }

    async fn query_udp(&self, endpoint: &str, query: &[u8]) -> Result<Vec<u8>> {
        let remote: SocketAddr = endpoint.parse().context("UDP endpoint must be ip:port")?;
        let bind = if remote.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        };
        let socket = UdpSocket::bind(bind).await?;
        crate::udp_win::harden_udp(&socket);
        protect_async_socket(&socket, &self.protector)?;
        socket.connect(remote).await?;
        socket.send(query).await?;
        let mut buf = vec![0u8; MAX_DNS_BYTES];
        let size = socket.recv(&mut buf).await?;
        buf.truncate(size);
        validate_response(query, &buf)?;
        Ok(buf)
    }

    async fn query_dot(&self, endpoint: &str, query: &[u8]) -> Result<Vec<u8>> {
        let (host, port) = split_host_port(endpoint, 853)?;
        let addr = self.resolve_bootstrap(&host, port)?;
        let mut guard = self.dot.lock().await;
        for attempt in 0..2 {
            if guard.is_none() {
                *guard = Some(self.connect_dot(&host, addr).await?);
            }
            let stream = guard.as_mut().expect("DoT stream was just connected");
            let result = async {
                let mut frame = Vec::with_capacity(query.len() + 2);
                frame.extend_from_slice(&(query.len() as u16).to_be_bytes());
                frame.extend_from_slice(query);
                stream.write_all(&frame).await?;
                stream.flush().await?;
                let mut length = [0u8; 2];
                stream.read_exact(&mut length).await?;
                let size = u16::from_be_bytes(length) as usize;
                if size == 0 || size > MAX_DNS_BYTES {
                    bail!("invalid DoT response length");
                }
                let mut response = vec![0u8; size];
                stream.read_exact(&mut response).await?;
                validate_response(query, &response)?;
                Ok::<Vec<u8>, anyhow::Error>(response)
            }
            .await;
            match result {
                Ok(response) => return Ok(response),
                Err(error) if attempt == 0 => {
                    *guard = None;
                    let _ = error;
                }
                Err(error) => return Err(error),
            }
        }
        bail!("DoT retry exhausted")
    }

    async fn connect_dot(
        &self,
        host: &str,
        addr: SocketAddr,
    ) -> Result<tokio_rustls::client::TlsStream<TcpStream>> {
        let socket = if addr.is_ipv4() {
            TcpSocket::new_v4()?
        } else {
            TcpSocket::new_v6()?
        };
        protect_socket(&socket, &self.protector)?;
        let tcp = tokio::time::timeout(DOT_TIMEOUT, socket.connect(addr))
            .await
            .context("DoT TCP connect timeout")??;
        let _ = tcp.set_nodelay(true);
        let connector = TlsConnector::from(tls_config(b"dot"));
        let server_name =
            rustls_pki_types::ServerName::try_from(host.to_string()).context("invalid DoT SNI")?;
        let stream = connector.connect(server_name, tcp).await?;
        Ok(stream)
    }

    async fn query_doh(&self, url: &str, query: &[u8]) -> Result<Vec<u8>> {
        let parsed = Url::parse(url).context("invalid DoH URL")?;
        let host = parsed
            .host_str()
            .context("DoH URL has no host")?
            .to_string();
        let address = self.resolve_bootstrap(&host, 443)?;
        let client = {
            let mut clients = self.doh.lock().expect("DoH pool lock");
            clients
                .entry(format!("{url}|{address}"))
                .or_insert_with(|| {
                    install_crypto();
                    reqwest::Client::builder()
                        .resolve(&host, address)
                        .tcp_nodelay(true)
                        .http2_adaptive_window(true)
                        .http2_keep_alive_interval(Some(Duration::from_secs(15)))
                        .http2_keep_alive_while_idle(true)
                        .pool_idle_timeout(Some(Duration::from_secs(90)))
                        .pool_max_idle_per_host(4)
                        .timeout(QUERY_TIMEOUT)
                        .redirect(reqwest::redirect::Policy::none())
                        .build()
                        .expect("reqwest client with HTTPS roots")
                })
                .clone()
        };
        let response = client
            .post(url)
            .header(reqwest::header::CONTENT_TYPE, "application/dns-message")
            .header(reqwest::header::ACCEPT, "application/dns-message")
            .body(query.to_vec())
            .send()
            .await
            .with_context(|| format!("DoH POST {host}"))?;
        if !response.status().is_success() {
            bail!("DoH returned HTTP {}", response.status());
        }
        let bytes = response.bytes().await?;
        if bytes.len() > MAX_DNS_BYTES {
            bail!("DoH response exceeds DNS wire size");
        }
        validate_response(query, &bytes)?;
        Ok(bytes.to_vec())
    }

    async fn query_doq(&self, endpoint: &str, query: &[u8]) -> Result<Vec<u8>> {
        let (host, port) = split_host_port(endpoint, 853)?;
        let remote = self.resolve_bootstrap(&host, port)?;
        let pool = {
            let mut guard = self.doq.lock().await;
            if let Some(pool) = guard.as_ref() {
                pool.clone()
            } else {
                let pool = Arc::new(self.build_doq_pool(&host, remote)?);
                *guard = Some(pool.clone());
                pool
            }
        };
        let connection = {
            let mut guard = pool.connection.lock().await;
            let healthy = guard
                .as_ref()
                .map(|connection| connection.close_reason().is_none())
                .unwrap_or(false);
            if !healthy {
                *guard = None;
            }
            match guard.as_ref() {
                Some(connection) => connection.clone(),
                None => {
                    let connecting = pool
                        .endpoint
                        .connect(pool.remote, &pool.server_name)
                        .context("starting DoQ connection")?;
                    let connection = tokio::time::timeout(QUERY_TIMEOUT, connecting)
                        .await
                        .context("DoQ handshake timeout")??;
                    *guard = Some(connection.clone());
                    connection
                }
            }
        };
        let result = async {
            let (mut send, mut recv) = connection.open_bi().await?;
            let mut frame = Vec::with_capacity(query.len() + 2);
            frame.extend_from_slice(&(query.len() as u16).to_be_bytes());
            frame.extend_from_slice(query);
            send.write_all(&frame).await?;
            send.finish()?;
            let response = recv.read_to_end(MAX_DNS_BYTES).await?;
            if response.len() < 2 {
                bail!("DoQ response is too short");
            }
            let size = u16::from_be_bytes([response[0], response[1]]) as usize;
            if response.len() != size + 2 {
                bail!("DoQ length prefix mismatch");
            }
            validate_response(query, &response[2..])?;
            Ok::<Vec<u8>, anyhow::Error>(response[2..].to_vec())
        }
        .await;
        if result.is_err() {
            connection.close(0u32.into(), b"query failed");
            let mut guard = pool.connection.lock().await;
            if guard
                .as_ref()
                .map(|current| current.stable_id() == connection.stable_id())
                .unwrap_or(false)
            {
                *guard = None;
            }
        }
        result
    }

    fn build_doq_pool(&self, host: &str, remote: SocketAddr) -> Result<DoqPool> {
        let bind = if remote.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        };
        let socket = std::net::UdpSocket::bind(bind)?;
        socket.set_nonblocking(true)?;
        crate::udp_win::harden_std_udp(&socket);
        protect_std_socket(&socket, &self.protector)?;
        let runtime = quinn::default_runtime().context("no Tokio runtime for DoQ")?;
        let mut endpoint =
            quinn::Endpoint::new(quinn::EndpointConfig::default(), None, socket, runtime)?;
        let mut client_config = quinn::ClientConfig::new(Arc::new(
            quinn::crypto::rustls::QuicClientConfig::try_from(doq_tls_config())
                .context("building DoQ QUIC config")?,
        ));
        let mut transport = quinn::TransportConfig::default();
        transport.max_idle_timeout(Some(Duration::from_secs(20).try_into()?));
        transport.keep_alive_interval(Some(Duration::from_secs(10)));
        client_config.transport_config(Arc::new(transport));
        endpoint.set_default_client_config(client_config);
        Ok(DoqPool {
            endpoint,
            connection: AsyncMutex::new(None),
            remote,
            server_name: host.to_string(),
        })
    }

    fn resolve_bootstrap(&self, host: &str, port: u16) -> Result<SocketAddr> {
        if let Ok(ip) = host.parse::<IpAddr>() {
            return Ok(SocketAddr::new(ip, port));
        }
        let ip = self
            .target
            .primary_bootstrap()
            .with_context(|| format!("no bootstrap address for {host}"))?;
        Ok(SocketAddr::new(ip, port))
    }
}

fn outcome(
    wire: Vec<u8>,
    protocol: &str,
    fallback: bool,
    upstream: &str,
    started: Instant,
) -> ResolveOutcome {
    ResolveOutcome {
        wire,
        protocol: protocol.into(),
        fallback,
        upstream_name: upstream.into(),
        elapsed_ms: started.elapsed().as_millis() as u64,
    }
}

async fn timeout<F, T>(duration: Duration, future: F) -> Result<T>
where
    F: std::future::Future<Output = Result<T>>,
{
    tokio::time::timeout(duration, future)
        .await
        .map_err(|_| anyhow!("upstream timeout"))?
}

fn validate_response(query: &[u8], response: &[u8]) -> Result<()> {
    if response.len() < 12 {
        bail!("DNS response is too short");
    }
    let parsed = parse_query(query)?;
    let id = u16::from_be_bytes([response[0], response[1]]);
    if id != parsed.id {
        bail!("DNS response id mismatch");
    }
    if response[2] & 0x80 == 0 {
        bail!("DNS response is not a reply");
    }
    Ok(())
}

fn split_host_port(value: &str, default_port: u16) -> Result<(String, u16)> {
    if let Some(rest) = value.strip_prefix('[') {
        let (host, tail) = rest.split_once(']').context("invalid IPv6 endpoint")?;
        let port = tail
            .strip_prefix(':')
            .and_then(|port| port.parse().ok())
            .unwrap_or(default_port);
        return Ok((host.to_string(), port));
    }
    if let Some((host, port)) = value.rsplit_once(':') {
        if !host.contains(':') {
            if let Ok(port) = port.parse() {
                return Ok((host.to_string(), port));
            }
        }
    }
    Ok((value.to_string(), default_port))
}

#[cfg(unix)]
fn protect_socket<T: std::os::fd::AsRawFd>(
    socket: &T,
    protector: &Arc<dyn SocketProtector>,
) -> Result<()> {
    let fd = socket.as_raw_fd();
    if !protector.protect(fd) {
        bail!("VpnService.protect rejected an upstream socket");
    }
    if !protector.bind(fd) {
        bail!("Network.bindSocket rejected an upstream socket");
    }
    Ok(())
}

#[cfg(not(unix))]
fn protect_socket<T>(_socket: &T, _protector: &Arc<dyn SocketProtector>) -> Result<()> {
    Ok(())
}

#[cfg(unix)]
fn protect_std_socket(
    socket: &std::net::UdpSocket,
    protector: &Arc<dyn SocketProtector>,
) -> Result<()> {
    protect_socket(socket, protector)
}

#[cfg(not(unix))]
fn protect_std_socket(
    _socket: &std::net::UdpSocket,
    _protector: &Arc<dyn SocketProtector>,
) -> Result<()> {
    Ok(())
}

#[cfg(unix)]
fn protect_async_socket(
    socket: &tokio::net::UdpSocket,
    protector: &Arc<dyn SocketProtector>,
) -> Result<()> {
    protect_socket(socket, protector)
}

#[cfg(not(unix))]
fn protect_async_socket(
    _socket: &tokio::net::UdpSocket,
    _protector: &Arc<dyn SocketProtector>,
) -> Result<()> {
    Ok(())
}

fn root_store() -> rustls::RootCertStore {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    roots
}

pub(crate) fn install_crypto() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    });
}

fn tls_config(alpn: &[u8]) -> Arc<rustls::ClientConfig> {
    static DOT: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    static DOQ: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    if alpn == b"doq" {
        DOQ.get_or_init(|| build_tls_config(b"doq")).clone()
    } else {
        DOT.get_or_init(|| build_tls_config(b"dot")).clone()
    }
}

fn doq_tls_config() -> Arc<rustls::ClientConfig> {
    tls_config(b"doq")
}

fn build_tls_config(alpn: &[u8]) -> Arc<rustls::ClientConfig> {
    install_crypto();
    let mut config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .expect("aws-lc-rs provider supports the default TLS versions")
    .with_root_certificates(root_store())
    .with_no_client_auth();
    config.alpn_protocols = vec![alpn.to_vec()];
    Arc::new(config)
}

pub fn probe_query(name: &str) -> Vec<u8> {
    let mut id_bytes = [0u8; 2];
    rand::thread_rng().fill_bytes(&mut id_bytes);
    let id = u16::from_be_bytes(id_bytes);
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&0x0100u16.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    for label in name.trim_matches('.').split('.') {
        out.push(label.len() as u8);
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out
}

pub fn probe_name() -> String {
    let mut bytes = [0u8; 6];
    rand::thread_rng().fill_bytes(&mut bytes);
    format!(
        "probe-{}.example.com",
        bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_query_and_validates_id() {
        let query = probe_query("example.com");
        let parsed = parse_query(&query).unwrap();
        assert_eq!(parsed.qname, "example.com");
        assert_eq!(parsed.id, u16::from_be_bytes([query[0], query[1]]));
    }

    #[test]
    fn parses_host_ports() {
        assert_eq!(
            split_host_port("dns.example:853", 443).unwrap(),
            ("dns.example".into(), 853)
        );
        assert_eq!(
            split_host_port("[2606:4700::1111]", 853).unwrap(),
            ("2606:4700::1111".into(), 853)
        );
    }
}
