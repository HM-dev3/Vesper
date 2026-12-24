use std::collections::HashMap;

use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine as _;
use percent_encoding::percent_decode_str;

use crate::manifest::{NodeConfig, ProtocolKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedNode {
    pub host: String,
    pub port: u16,
    pub protocol: ProtocolKind,
    pub name: Option<String>,
    pub config: NodeConfig,
}

#[derive(Debug, thiserror::Error)]
pub enum UriError {
    #[error("unsupported protocol")]
    Unsupported,
    #[error("{0}")]
    Invalid(String),
}

impl ParsedNode {
    pub fn new(
        host: String,
        port: u16,
        protocol: ProtocolKind,
        name: Option<String>,
        config: NodeConfig,
    ) -> Result<Self, UriError> {
        let host = normalize_host(&host).map_err(|error| UriError::Invalid(error.into()))?;
        if port == 0 {
            return Err(UriError::Invalid("port must be non-zero".into()));
        }
        validate_credentials(protocol, &config)?;
        let name = name
            .map(|value| value.trim().chars().take(80).collect::<String>())
            .filter(|value| !value.is_empty());
        Ok(Self {
            host,
            port,
            protocol,
            name,
            config,
        })
    }
}

pub fn normalize_host(raw: &str) -> Result<String, &'static str> {
    let host = raw.trim().trim_end_matches('.').trim();
    if host.is_empty() {
        return Err("host is empty");
    }
    if host.len() > 253 {
        return Err("host is too long");
    }
    if host
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
        || host.contains('/')
        || host.contains('@')
    {
        return Err("host contains invalid characters");
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return Ok(ip.to_string());
    }
    if host.starts_with('-')
        || host.ends_with('-')
        || host.starts_with('.')
        || host.contains("..")
        || !host.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '.' | '_')
        })
    {
        return Err("host is not a valid domain or IP");
    }
    Ok(host.to_ascii_lowercase())
}

pub fn decode_base64_flexible(raw: &str) -> Option<Vec<u8>> {
    let cleaned: String = raw
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    for engine in [&STANDARD, &STANDARD_NO_PAD, &URL_SAFE, &URL_SAFE_NO_PAD] {
        if let Ok(bytes) = engine.decode(cleaned.as_bytes()) {
            if !bytes.is_empty() {
                return Some(bytes);
            }
        }
    }
    None
}

pub fn is_uuid(value: &str) -> bool {
    let compact: String = value
        .chars()
        .filter(|character| *character != '-')
        .collect();
    compact.len() == 32
        && compact
            .chars()
            .all(|character| character.is_ascii_hexdigit())
}

fn percent_decode(value: &str) -> String {
    percent_decode_str(value).decode_utf8_lossy().into_owned()
}

fn truthy(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

pub fn credential_material(protocol: ProtocolKind, config: &NodeConfig) -> String {
    match protocol {
        ProtocolKind::VlessReality => format!(
            "uuid={};reality={}",
            config.uuid.as_deref().unwrap_or(""),
            config.reality_public_key.as_deref().unwrap_or("")
        ),
        ProtocolKind::Hysteria2 => format!(
            "password={};sni={}",
            config.password.as_deref().unwrap_or(""),
            config.sni.as_deref().unwrap_or("")
        ),
        ProtocolKind::Tuic => format!(
            "uuid={};password={}",
            config.uuid.as_deref().unwrap_or(""),
            config.password.as_deref().unwrap_or("")
        ),
        ProtocolKind::Trojan => format!("password={}", config.password.as_deref().unwrap_or("")),
        ProtocolKind::Shadowsocks => format!(
            "method={};password={}",
            config.method.as_deref().unwrap_or(""),
            config.password.as_deref().unwrap_or("")
        ),
        ProtocolKind::Wireguard => format!(
            "private={};peer={}",
            config.wireguard_private_key.as_deref().unwrap_or(""),
            config.wireguard_peer_public_key.as_deref().unwrap_or("")
        ),
        ProtocolKind::Masque => format!(
            "user={};password={}",
            config.username.as_deref().unwrap_or(""),
            config.password.as_deref().unwrap_or("")
        ),
        ProtocolKind::OpenvpnVpngate => {
            format!(
                "config={}",
                config.openvpn_config_b64.as_deref().unwrap_or("")
            )
        }
    }
}

pub fn credential_hash(protocol: ProtocolKind, config: &NodeConfig) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(
        credential_material(protocol, config).as_bytes(),
    ))
}

fn validate_credentials(protocol: ProtocolKind, config: &NodeConfig) -> Result<(), UriError> {
    let non_empty = |value: &Option<String>| value.as_deref().is_some_and(|text| !text.is_empty());
    match protocol {
        ProtocolKind::VlessReality => {
            if !non_empty(&config.uuid) || !is_uuid(config.uuid.as_deref().unwrap_or("")) {
                return Err(UriError::Invalid("VLESS requires a valid UUID".into()));
            }
            if config
                .reality_public_key
                .as_deref()
                .is_some_and(str::is_empty)
            {
                return Err(UriError::Invalid("REALITY public key is empty".into()));
            }
        }
        ProtocolKind::Hysteria2 | ProtocolKind::Trojan => {
            if !non_empty(&config.password) {
                return Err(UriError::Invalid("password is required".into()));
            }
        }
        ProtocolKind::Tuic => {
            if !non_empty(&config.uuid) || !non_empty(&config.password) {
                return Err(UriError::Invalid("TUIC requires UUID and password".into()));
            }
        }
        ProtocolKind::Shadowsocks => {
            if !non_empty(&config.method) || !non_empty(&config.password) {
                return Err(UriError::Invalid(
                    "Shadowsocks requires method and password".into(),
                ));
            }
        }
        ProtocolKind::Wireguard => {
            if !non_empty(&config.wireguard_private_key)
                || !non_empty(&config.wireguard_peer_public_key)
            {
                return Err(UriError::Invalid(
                    "WireGuard requires private and peer keys".into(),
                ));
            }
        }
        ProtocolKind::Masque => {}
        ProtocolKind::OpenvpnVpngate => {
            if !non_empty(&config.openvpn_config_b64) {
                return Err(UriError::Invalid(
                    "OpenVPN config payload is required".into(),
                ));
            }
        }
    }
    Ok(())
}

const DEFAULT_TLS_PORT: u16 = 443;
const DEFAULT_SS_PORT: u16 = 8388;
const DEFAULT_WG_PORT: u16 = 51820;

struct Parts {
    authority: String,
    query: HashMap<String, String>,
    name: Option<String>,
}

impl Parts {
    fn get(&self, key: &str) -> Option<&str> {
        self.query
            .get(key)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }

    fn flag(&self, keys: &[&str]) -> bool {
        keys.iter().filter_map(|key| self.get(key)).any(truthy)
    }

    fn alpn(&self) -> Vec<String> {
        self.get("alpn")
            .map(|raw| {
                raw.split(',')
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    fn network(&self) -> Option<String> {
        match self.get("type").map(str::to_ascii_lowercase).as_deref() {
            Some("ws") => Some("ws".into()),
            Some("grpc") => Some("grpc".into()),
            Some("httpupgrade") => Some("httpupgrade".into()),
            Some("http") | Some("h2") => Some("http".into()),
            _ => None,
        }
    }

    fn transport_fields(&self, config: &mut NodeConfig) {
        config.network = self.network();
        config.path = self.get("path").map(str::to_string);
        config.host_header = self.get("host").map(str::to_string);
        config.service_name = self.get("servicename").map(str::to_string);
        if matches!(config.network.as_deref(), Some("ws" | "httpupgrade")) && config.path.is_none()
        {
            config.path = Some("/".into());
        }
    }
}

fn split_parts(input: &str) -> Result<Parts, UriError> {
    let (rest, fragment) = match input.split_once('#') {
        Some((rest, fragment)) => (rest, Some(fragment)),
        None => (input, None),
    };
    let (authority, query_string) = match rest.split_once('?') {
        Some((authority, query)) => (authority, query),
        None => (rest, ""),
    };
    let mut query = HashMap::new();
    for (key, value) in url::form_urlencoded::parse(query_string.as_bytes()) {
        query.insert(key.to_ascii_lowercase(), value.into_owned());
    }
    let name = fragment
        .map(percent_decode)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    Ok(Parts {
        authority: authority.trim().trim_end_matches('/').to_string(),
        query,
        name,
    })
}

fn split_userinfo(authority: &str) -> (Option<String>, &str) {
    match authority.rsplit_once('@') {
        Some((userinfo, hostport)) => {
            let userinfo = percent_decode(userinfo);
            (Some(userinfo), hostport)
        }
        None => (None, authority),
    }
}

fn parse_host_port(input: &str, default_port: u16) -> Result<(String, u16), UriError> {
    let input = input.trim().trim_end_matches('/');
    if input.is_empty() {
        return Err(UriError::Invalid("missing host".into()));
    }
    if let Some(rest) = input.strip_prefix('[') {
        let close = rest
            .find(']')
            .ok_or_else(|| UriError::Invalid("unterminated IPv6 literal".into()))?;
        let host = &rest[..close];
        let after = &rest[close + 1..];
        let port = if after.is_empty() {
            default_port
        } else if let Some(port) = after.strip_prefix(':') {
            parse_port(port)?
        } else {
            return Err(UriError::Invalid("invalid IPv6 authority".into()));
        };
        return Ok((host.to_string(), port));
    }
    if input.matches(':').count() == 1 {
        let (host, port) = input.rsplit_once(':').expect("one colon");
        if !port.is_empty() && port.chars().all(|character| character.is_ascii_digit()) {
            return Ok((host.to_string(), parse_port(port)?));
        }
    }
    Ok((input.to_string(), default_port))
}

fn parse_port(raw: &str) -> Result<u16, UriError> {
    raw.parse::<u16>()
        .ok()
        .filter(|port| *port > 0)
        .ok_or_else(|| UriError::Invalid(format!("invalid port {raw:?}")))
}

fn build(
    _source_id: &str,
    _source_rank: usize,
    host: String,
    port: u16,
    protocol: ProtocolKind,
    name: Option<String>,
    config: NodeConfig,
) -> Result<ParsedNode, UriError> {
    ParsedNode::new(host, port, protocol, name, config)
}

fn parse_u32(raw: &str) -> Option<u32> {
    let digits: String = raw
        .chars()
        .skip_while(|character| !character.is_ascii_digit())
        .take_while(|character| character.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

pub fn parse_uri(line: &str) -> Result<ParsedNode, UriError> {
    let (scheme, body) = line
        .split_once("://")
        .ok_or_else(|| UriError::Invalid("missing URI scheme".into()))?;
    let scheme = scheme.trim().to_ascii_lowercase();
    match scheme.as_str() {
        "vless" => parse_vless(body, "", 0),
        "hysteria2" | "hy2" => parse_hysteria2(body, "", 0),
        "tuic" => parse_tuic(body, "", 0),
        "trojan" => parse_trojan(body, "", 0),
        "ss" => parse_shadowsocks(body, "", 0),
        "wireguard" | "wg" => parse_wireguard(body, "", 0),
        "masque" => parse_masque(body, "", 0),
        _ => Err(UriError::Unsupported),
    }
}

#[derive(Debug, Default)]
pub struct ImportBatch {
    pub nodes: Vec<ParsedNode>,
    pub raw: Vec<String>,
    pub errors: Vec<String>,
}

pub fn parse_import_text(raw: &str) -> ImportBatch {
    let mut batch = ImportBatch::default();
    let mut text = raw.trim().to_string();
    if text.is_empty() {
        batch.errors.push("nothing to import".into());
        return batch;
    }
    if !text.contains("://") && !text.contains("[Interface]") {
        if let Some(decoded) =
            decode_base64_flexible(&text).and_then(|bytes| String::from_utf8(bytes).ok())
        {
            text = decoded;
        }
    }

    let mut config_block: Vec<&str> = Vec::new();
    let push_block = |block: &mut Vec<&str>, batch: &mut ImportBatch| {
        if block.is_empty() {
            return;
        }
        let block_text = block.join("\n");
        block.clear();
        match parse_wireguard_config(&block_text) {
            Ok(node) => {
                batch.nodes.push(node);
                batch.raw.push(block_text);
            }
            Err(error) => batch.errors.push(error.to_string()),
        }
    };
    let mut in_config = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("[Interface]") {
            if in_config {
                push_block(&mut config_block, &mut batch);
            }
            in_config = true;
            config_block.push(line);
            continue;
        }
        if in_config {
            if trimmed.contains("://") {
                push_block(&mut config_block, &mut batch);
                in_config = false;
            } else {
                config_block.push(line);
                continue;
            }
        }
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        match parse_uri(trimmed) {
            Ok(node) => {
                batch.nodes.push(node);
                batch.raw.push(trimmed.to_string());
            }
            Err(UriError::Unsupported) => {
                batch.errors.push("unsupported protocol".into());
            }
            Err(UriError::Invalid(message)) => batch.errors.push(message),
        }
    }
    push_block(&mut config_block, &mut batch);
    batch
}

pub fn parse_wireguard_config(text: &str) -> Result<ParsedNode, UriError> {
    let mut section = "";
    let mut private_key = None;
    let mut address = None;
    let mut mtu = None;
    let mut peer_public_key = None;
    let mut preshared_key = None;
    let mut endpoint = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line;
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim().to_string();
        if value.is_empty() {
            continue;
        }
        match (section.to_ascii_lowercase().as_str(), key.as_str()) {
            ("[interface]", "privatekey") => private_key = Some(value),
            ("[interface]", "address") => address = Some(value),
            ("[interface]", "mtu") => mtu = value.parse().ok(),
            ("[peer]", "publickey") => peer_public_key = Some(value),
            ("[peer]", "presharedkey") => preshared_key = Some(value),
            ("[peer]", "endpoint") => endpoint = Some(value),
            _ => {}
        }
    }
    let endpoint =
        endpoint.ok_or_else(|| UriError::Invalid("WireGuard Endpoint is missing".into()))?;
    let (host, port) = parse_host_port(&endpoint, DEFAULT_WG_PORT)?;
    let config = NodeConfig {
        wireguard_private_key: private_key,
        wireguard_peer_public_key: peer_public_key,
        wireguard_preshared_key: preshared_key,
        wireguard_address: address,
        wireguard_mtu: mtu,
        ..NodeConfig::default()
    };
    ParsedNode::new(
        host,
        port,
        ProtocolKind::Wireguard,
        Some("WireGuard".into()),
        config,
    )
}

fn parse_vless(body: &str, source_id: &str, source_rank: usize) -> Result<ParsedNode, UriError> {
    let parts = split_parts(body)?;
    if matches!(
        parts.get("type").map(str::to_ascii_lowercase).as_deref(),
        Some("xhttp" | "splithttp" | "quic")
    ) {
        return Err(UriError::Unsupported);
    }
    let (userinfo, hostport) = split_userinfo(&parts.authority);
    let uuid = userinfo
        .filter(|value| !value.is_empty())
        .ok_or_else(|| UriError::Invalid("VLESS UUID is missing".into()))?;
    if !is_uuid(&uuid) {
        return Err(UriError::Invalid("VLESS UUID is malformed".into()));
    }
    let (host, port) = parse_host_port(hostport, DEFAULT_TLS_PORT)?;

    let security = parts.get("security").unwrap_or("none").to_ascii_lowercase();
    let reality = security == "reality";
    let tls = reality || security == "tls";
    let reality_public_key = parts
        .get("pbk")
        .or_else(|| parts.get("publickey"))
        .map(str::to_string);
    if reality && reality_public_key.is_none() {
        return Err(UriError::Invalid(
            "REALITY URI is missing its public key".into(),
        ));
    }

    let mut config = NodeConfig {
        uuid: Some(uuid),
        tls: Some(tls),
        sni: parts
            .get("sni")
            .or_else(|| parts.get("servername"))
            .or_else(|| parts.get("peer"))
            .map(str::to_string),
        alpn: parts.alpn(),
        flow: parts.get("flow").map(str::to_string),
        fingerprint: parts.get("fp").map(str::to_string),
        reality_public_key,
        reality_short_id: parts.get("sid").map(str::to_string),
        insecure: Some(parts.flag(&["allowinsecure", "insecure"])),
        ..NodeConfig::default()
    };
    parts.transport_fields(&mut config);
    build(
        source_id,
        source_rank,
        host,
        port,
        ProtocolKind::VlessReality,
        parts.name,
        config,
    )
}

fn parse_hysteria2(
    body: &str,
    source_id: &str,
    source_rank: usize,
) -> Result<ParsedNode, UriError> {
    let parts = split_parts(body)?;
    let (userinfo, hostport) = split_userinfo(&parts.authority);
    let password = userinfo
        .filter(|value| !value.is_empty())
        .or_else(|| {
            parts
                .get("password")
                .or_else(|| parts.get("auth"))
                .map(str::to_string)
        })
        .ok_or_else(|| UriError::Invalid("Hysteria 2 password is missing".into()))?;
    let (host, port) = parse_host_port(hostport, DEFAULT_TLS_PORT)?;
    let config = NodeConfig {
        password: Some(password),
        tls: Some(true),
        sni: parts.get("sni").map(str::to_string),
        alpn: parts.alpn(),
        insecure: Some(parts.flag(&["insecure", "allowinsecure"])),
        obfs: parts.get("obfs").map(str::to_string),
        obfs_password: parts.get("obfs-password").map(str::to_string),
        up_mbps: parts.get("up").and_then(parse_u32),
        down_mbps: parts.get("down").and_then(parse_u32),
        ..NodeConfig::default()
    };
    build(
        source_id,
        source_rank,
        host,
        port,
        ProtocolKind::Hysteria2,
        parts.name,
        config,
    )
}

fn parse_tuic(body: &str, source_id: &str, source_rank: usize) -> Result<ParsedNode, UriError> {
    let parts = split_parts(body)?;
    let (userinfo, hostport) = split_userinfo(&parts.authority);
    let (uuid, password) = match userinfo.as_deref() {
        Some(value) if value.contains(':') => {
            let (uuid, password) = value.split_once(':').expect("contains colon");
            (Some(uuid.to_string()), Some(password.to_string()))
        }
        other => (
            other.map(str::to_string),
            parts.get("password").map(str::to_string),
        ),
    };
    let uuid = uuid
        .filter(|value| !value.is_empty())
        .or_else(|| parts.get("uuid").map(str::to_string))
        .ok_or_else(|| UriError::Invalid("TUIC UUID is missing".into()))?;
    let password = password
        .filter(|value| !value.is_empty())
        .ok_or_else(|| UriError::Invalid("TUIC password is missing".into()))?;
    let (host, port) = parse_host_port(hostport, DEFAULT_TLS_PORT)?;
    let mut alpn = parts.alpn();
    if alpn.is_empty() {
        alpn.push("h3".into());
    }
    let config = NodeConfig {
        uuid: Some(uuid),
        password: Some(password),
        tls: Some(true),
        sni: parts.get("sni").map(str::to_string),
        alpn,
        insecure: Some(parts.flag(&["allowinsecure", "insecure"])),
        congestion_control: parts
            .get("congestion_control")
            .or_else(|| parts.get("congestion-controller"))
            .map(str::to_string),
        ..NodeConfig::default()
    };
    build(
        source_id,
        source_rank,
        host,
        port,
        ProtocolKind::Tuic,
        parts.name,
        config,
    )
}

fn parse_trojan(body: &str, source_id: &str, source_rank: usize) -> Result<ParsedNode, UriError> {
    let parts = split_parts(body)?;
    if matches!(
        parts.get("type").map(str::to_ascii_lowercase).as_deref(),
        Some("xhttp" | "splithttp" | "quic")
    ) {
        return Err(UriError::Unsupported);
    }
    let (userinfo, hostport) = split_userinfo(&parts.authority);
    let password = userinfo
        .filter(|value| !value.is_empty())
        .ok_or_else(|| UriError::Invalid("Trojan password is missing".into()))?;
    let (host, port) = parse_host_port(hostport, DEFAULT_TLS_PORT)?;
    let mut config = NodeConfig {
        password: Some(password),
        tls: Some(true),
        sni: parts
            .get("sni")
            .or_else(|| parts.get("servername"))
            .or_else(|| parts.get("peer"))
            .map(str::to_string),
        alpn: parts.alpn(),
        insecure: Some(parts.flag(&["allowinsecure", "insecure"])),
        ..NodeConfig::default()
    };
    parts.transport_fields(&mut config);
    build(
        source_id,
        source_rank,
        host,
        port,
        ProtocolKind::Trojan,
        parts.name,
        config,
    )
}

fn parse_shadowsocks(
    body: &str,
    source_id: &str,
    source_rank: usize,
) -> Result<ParsedNode, UriError> {
    let parts = split_parts(body)?;
    let (authority, hostport) = match parts.authority.rsplit_once('@') {
        Some((credentials, hostport)) => (credentials.to_string(), hostport.to_string()),
        None => {
            let decoded = decode_base64_flexible(&parts.authority)
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .ok_or_else(|| UriError::Invalid("invalid Shadowsocks URI".into()))?;
            let (credentials, hostport) = decoded
                .rsplit_once('@')
                .ok_or_else(|| UriError::Invalid("Shadowsocks endpoint is missing".into()))?;
            (credentials.to_string(), hostport.to_string())
        }
    };
    let credentials = if authority.contains(':') {
        percent_decode(&authority)
    } else {
        let decoded = decode_base64_flexible(&authority)
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .ok_or_else(|| UriError::Invalid("invalid Shadowsocks credentials".into()))?;
        decoded
    };
    let (method, password) = credentials
        .split_once(':')
        .ok_or_else(|| UriError::Invalid("Shadowsocks credentials are malformed".into()))?;
    if method.is_empty() || password.is_empty() {
        return Err(UriError::Invalid(
            "Shadowsocks method/password is empty".into(),
        ));
    }
    let (host, port) = parse_host_port(&hostport, DEFAULT_SS_PORT)?;
    let config = NodeConfig {
        method: Some(method.to_string()),
        password: Some(password.to_string()),
        plugin: parts
            .get("plugin")
            .map(|raw| raw.split(';').next().unwrap_or(raw).trim().to_string()),
        plugin_opts: parts.get("plugin").map(|raw| {
            let mut segments = raw.split(';');
            segments.next();
            segments.collect::<Vec<_>>().join(";")
        }),
        ..NodeConfig::default()
    };
    build(
        source_id,
        source_rank,
        host,
        port,
        ProtocolKind::Shadowsocks,
        parts.name,
        config,
    )
}

fn parse_wireguard(
    body: &str,
    source_id: &str,
    source_rank: usize,
) -> Result<ParsedNode, UriError> {
    let parts = split_parts(body)?;
    let (userinfo, hostport) = split_userinfo(&parts.authority);
    let private_key = userinfo
        .filter(|value| !value.is_empty())
        .or_else(|| {
            parts
                .get("privatekey")
                .or_else(|| parts.get("private_key"))
                .map(str::to_string)
        })
        .ok_or_else(|| UriError::Invalid("WireGuard private key is missing".into()))?;
    let peer_public_key = parts
        .get("publickey")
        .or_else(|| parts.get("public_key"))
        .or_else(|| parts.get("peer_public_key"))
        .or_else(|| parts.get("peer"))
        .map(str::to_string)
        .ok_or_else(|| UriError::Invalid("WireGuard peer public key is missing".into()))?;
    let (host, port) = parse_host_port(hostport, DEFAULT_WG_PORT)?;
    let config = NodeConfig {
        wireguard_private_key: Some(private_key),
        wireguard_peer_public_key: Some(peer_public_key),
        wireguard_preshared_key: parts
            .get("presharedkey")
            .or_else(|| parts.get("preshared_key"))
            .or_else(|| parts.get("psk"))
            .map(str::to_string),
        wireguard_address: parts
            .get("address")
            .or_else(|| parts.get("ip"))
            .or_else(|| parts.get("local_address"))
            .map(str::to_string),
        wireguard_mtu: parts.get("mtu").and_then(|raw| raw.parse().ok()),
        ..NodeConfig::default()
    };
    build(
        source_id,
        source_rank,
        host,
        port,
        ProtocolKind::Wireguard,
        parts.name,
        config,
    )
}

fn parse_masque(body: &str, source_id: &str, source_rank: usize) -> Result<ParsedNode, UriError> {
    let parts = split_parts(body)?;
    let (userinfo, hostport) = split_userinfo(&parts.authority);
    let (username, password) = match userinfo {
        Some(value) if value.contains(':') => {
            let (user, password) = value.split_once(':').expect("contains colon");
            (Some(user.to_string()), Some(password.to_string()))
        }
        Some(value) => (None, Some(value)),
        None => (
            parts.get("username").map(str::to_string),
            parts
                .get("password")
                .or_else(|| parts.get("token"))
                .map(str::to_string),
        ),
    };
    let (host, port) = parse_host_port(hostport, DEFAULT_TLS_PORT)?;
    let config = NodeConfig {
        username,
        password,
        tls: Some(true),
        sni: parts.get("sni").map(str::to_string),
        insecure: Some(parts.flag(&["insecure", "allowinsecure"])),
        ..NodeConfig::default()
    };
    build(
        source_id,
        source_rank,
        host,
        port,
        ProtocolKind::Masque,
        parts.name,
        config,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(uri: &str) -> ParsedNode {
        parse_uri(uri).unwrap()
    }

    #[test]
    fn parses_vless_reality() {
        let node = parse(
            "vless://7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90@edge.example.com:8443?encryption=none&security=reality&sni=www.example.com&fp=chrome&pbk=PUBKEY&sid=ab12&type=ws&path=%2Fws&host=cdn.example.com&alpn=h2,http%2F1.1#DE%20Frankfurt",
        );
        assert_eq!(node.protocol, ProtocolKind::VlessReality);
        assert_eq!(node.host, "edge.example.com");
        assert_eq!(node.port, 8443);
        assert_eq!(node.name.as_deref(), Some("DE Frankfurt"));
        assert_eq!(node.config.tls, Some(true));
        assert_eq!(node.config.reality_public_key.as_deref(), Some("PUBKEY"));
        assert_eq!(node.config.reality_short_id.as_deref(), Some("ab12"));
        assert_eq!(node.config.network.as_deref(), Some("ws"));
        assert_eq!(node.config.path.as_deref(), Some("/ws"));
        assert_eq!(node.config.host_header.as_deref(), Some("cdn.example.com"));
        assert_eq!(node.config.alpn, vec!["h2", "http/1.1"]);
    }

    #[test]
    fn parses_hysteria2_with_obfs() {
        let node = parse(
            "hysteria2://s3cret@hy.example.net:443?sni=hy.example.net&insecure=1&obfs=salamander&obfs-password=xyz&up=120&down=500",
        );
        assert_eq!(node.protocol, ProtocolKind::Hysteria2);
        assert_eq!(node.config.password.as_deref(), Some("s3cret"));
        assert_eq!(node.config.obfs.as_deref(), Some("salamander"));
        assert_eq!(node.config.obfs_password.as_deref(), Some("xyz"));
        assert_eq!(node.config.up_mbps, Some(120));
        assert_eq!(node.config.down_mbps, Some(500));
        assert_eq!(node.config.insecure, Some(true));
    }

    #[test]
    fn parses_tuic_and_defaults_alpn_to_h3() {
        let node = parse(
            "tuic://7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90:pass@tuic.example.org:443?sni=tuic.example.org&congestion_control=bbr",
        );
        assert_eq!(node.protocol, ProtocolKind::Tuic);
        assert_eq!(node.config.uuid.as_deref().map(str::len), Some(36));
        assert_eq!(node.config.alpn, vec!["h3"]);
        assert_eq!(node.config.congestion_control.as_deref(), Some("bbr"));
    }

    #[test]
    fn parses_trojan_with_transport() {
        let node = parse(
            "trojan://pass@tr.example.com:443?sni=tr.example.com&type=grpc&serviceName=svc#Trojan",
        );
        assert_eq!(node.protocol, ProtocolKind::Trojan);
        assert_eq!(node.config.network.as_deref(), Some("grpc"));
        assert_eq!(node.config.service_name.as_deref(), Some("svc"));
    }

    #[test]
    fn parses_shadowsocks_sip002_and_legacy_forms() {
        use base64::Engine as _;
        let userinfo = base64::engine::general_purpose::STANDARD.encode("aes-256-gcm:secret");
        let modern = parse(&format!(
            "ss://{userinfo}@ss.example.com:8388?plugin=obfs-local%3Bobfs%3Dhttp%3Bobfs-host%3Dbing.com#SS"
        ));
        assert_eq!(modern.protocol, ProtocolKind::Shadowsocks);
        assert_eq!(modern.config.method.as_deref(), Some("aes-256-gcm"));
        assert_eq!(modern.config.password.as_deref(), Some("secret"));
        assert_eq!(modern.config.plugin.as_deref(), Some("obfs-local"));
        assert_eq!(
            modern.config.plugin_opts.as_deref(),
            Some("obfs=http;obfs-host=bing.com")
        );

        let legacy_payload = base64::engine::general_purpose::STANDARD
            .encode("chacha20-ietf-poly1305:pw@1.2.3.4:9000");
        let legacy = parse(&format!("ss://{legacy_payload}#Legacy"));
        assert_eq!(legacy.host, "1.2.3.4");
        assert_eq!(legacy.port, 9000);
    }

    #[test]
    fn parses_wireguard_and_masque() {
        let wg = parse(
            "wireguard://cHJpdmF0eWtleQ@wg.example.net:51820?publickey=cHVibGlja2V5&address=10.0.0.2%2F32&mtu=1420#WG",
        );
        assert_eq!(wg.protocol, ProtocolKind::Wireguard);
        assert_eq!(
            wg.config.wireguard_peer_public_key.as_deref(),
            Some("cHVibGlja2V5")
        );
        assert_eq!(wg.config.wireguard_mtu, Some(1420));

        let masque = parse("masque://user:token@warp.example.com:443?sni=warp.example.com#WARP");
        assert_eq!(masque.protocol, ProtocolKind::Masque);
        assert_eq!(masque.config.username.as_deref(), Some("user"));
        assert_eq!(masque.config.password.as_deref(), Some("token"));
    }

    #[test]
    fn parses_ipv6_authorities() {
        let node = parse("trojan://pw@[2001:db8::7]:443?sni=example.com");
        assert_eq!(node.host, "2001:db8::7");
        assert_eq!(node.port, 443);
    }

    #[test]
    fn rejects_unsupported_and_invalid_uris() {
        assert!(matches!(
            parse_uri("vmess://eyJhZGQiOiJ4In0="),
            Err(UriError::Unsupported)
        ));
        assert!(matches!(
            parse_uri("vless://not-a-uuid@example.com:443"),
            Err(UriError::Invalid(_))
        ));
        assert!(matches!(
            parse_uri("vless://7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90@example.com:443?security=reality&sni=x"),
            Err(UriError::Invalid(_))
        ));
    }
    #[test]
    fn parses_wireguard_config_file() {
        let config = r#"
[Interface]
PrivateKey = private-key
Address = 172.16.0.2/32,fd00::2/128
MTU = 1420

[Peer]
PublicKey = peer-key
PresharedKey = psk
Endpoint = wg.example.com:51820
AllowedIPs = 0.0.0.0/0,::/0
"#;
        let node = parse_wireguard_config(config).unwrap();
        assert_eq!(node.protocol, ProtocolKind::Wireguard);
        assert_eq!(node.host, "wg.example.com");
        assert_eq!(node.port, 51820);
        assert_eq!(node.config.wireguard_mtu, Some(1420));
        assert_eq!(node.config.wireguard_preshared_key.as_deref(), Some("psk"));
    }

    #[test]
    fn imports_mixed_uri_batches() {
        let batch = parse_import_text(
            "trojan://pw@tr.example.com:443#Trojan\n\n[Interface]\nPrivateKey = private\nAddress = 10.0.0.2/32\n[Peer]\nPublicKey = peer\nEndpoint = wg.example.com:51820\n",
        );
        assert_eq!(batch.nodes.len(), 2);
        assert_eq!(batch.nodes[0].protocol, ProtocolKind::Trojan);
        assert_eq!(batch.nodes[1].protocol, ProtocolKind::Wireguard);
    }
    #[test]
    fn httpupgrade_transport_parses_and_xhttp_is_unsupported() {
        let ok = parse_uri("vless://00000000-0000-0000-0000-000000000001@example.com:443?security=tls&type=httpupgrade&path=/up&host=cdn.example.com#test").unwrap();
        assert_eq!(ok.config.network.as_deref(), Some("httpupgrade"));
        assert_eq!(ok.config.path.as_deref(), Some("/up"));
        let xhttp = parse_uri("vless://00000000-0000-0000-0000-000000000001@example.com:443?security=reality&type=xhttp&pbk=abc#test");
        assert!(matches!(xhttp, Err(UriError::Unsupported)));
    }
}
