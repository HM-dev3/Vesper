use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use rand::rngs::OsRng;
use rand::RngCore;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

use crate::clash::ClashApiClient;
use crate::config_builder::{
    build, build_group, BuildSpec, InboundProfile, RegionalBypass, TransportMode, TunnelMode,
};
use crate::engine::{discover_engine, is_elevated, verify_engine_before_launch, EngineInfo};
use crate::manifest::EndpointNode;
use crate::models::{TunnelMetrics, TunnelStatus};
use crate::secrets::open_secret_store;
use crate::warp::{WarpDevice, WarpManager, WarpStatus};
use crate::windows_proxy::{restore_system_proxy, ProxySnapshot};

const TRACE_URL: &str = "https://1.1.1.1/cdn-cgi/trace";
const READY_TIMEOUT: Duration = Duration::from_millis(6500);
const CONNECT_DEADLINE: Duration = Duration::from_millis(18_000);
const WARP_ENROLL_BUDGET: Duration = Duration::from_millis(5500);
const NODE_ATTEMPT_LIMIT: usize = 12;
const WARP_ENDPOINT_LIMIT: usize = 3;
const WARP_ENDPOINT_BUDGET: Duration = Duration::from_millis(5500);
const DOUBLE_HOP_ATTEMPT_BUDGET: Duration = Duration::from_millis(5500);
const WATCHDOG_TICK: Duration = Duration::from_millis(500);
const WATCHDOG_NOTE_HOLD: Duration = Duration::from_secs(4);

static WATCHDOG_GEN: AtomicU64 = AtomicU64::new(0);

struct TunnelRuntime {
    data_dir: PathBuf,
    warp: Arc<WarpManager>,
}

static RUNTIME: OnceLock<Result<Arc<TunnelRuntime>, String>> = OnceLock::new();
static SESSION: OnceLock<Mutex<Option<Session>>> = OnceLock::new();

fn session_mutex() -> &'static Mutex<Option<Session>> {
    SESSION.get_or_init(|| Mutex::new(None))
}

pub fn init(data_dir: &Path) -> Result<()> {
    let result =
        RUNTIME.get_or_init(|| initialize_runtime(data_dir).map_err(|error| format!("{error:#}")));
    match result {
        Ok(_) => Ok(()),
        Err(error) => bail!("{error}"),
    }
}

fn initialize_runtime(data_dir: &Path) -> Result<Arc<TunnelRuntime>> {
    let tunnel_dir = data_dir.join("tunnel");
    std::fs::create_dir_all(&tunnel_dir)
        .with_context(|| format!("creating {}", tunnel_dir.display()))?;
    #[cfg(windows)]
    {
        let report = crate::windows_recovery::recover_on_startup(data_dir);
        if !report.errors.is_empty() {
            eprintln!(
                "Vesper recovery completed with warnings: {}",
                report.errors.join(" | ")
            );
        }
    }
    cleanup_orphan_engines();
    cleanup_stale_artifacts(&tunnel_dir);
    let secrets = open_secret_store(data_dir)?;
    let warp = Arc::new(WarpManager::new(secrets)?);
    Ok(Arc::new(TunnelRuntime {
        data_dir: data_dir.to_path_buf(),
        warp,
    }))
}

fn runtime() -> Result<&'static Arc<TunnelRuntime>> {
    match RUNTIME.get() {
        Some(Ok(runtime)) => Ok(runtime),
        Some(Err(error)) => Err(anyhow!("tunnel runtime unavailable: {error}")),
        None => Err(anyhow!("core is not initialized")),
    }
}

pub fn engine_support() -> crate::models::EngineSupport {
    #[cfg(target_os = "android")]
    {
        return crate::models::EngineSupport {
            available: true,
            binary_path: "libbox.aar · arm64-v8a".into(),
            version: crate::engine::PINNED_ENGINE_VERSION.into(),
            sha256: String::new(),
            hash_verified: true,
            masque_capable: false,
            tun_supported: true,
            elevated: false,
            message: None,
        };
    }
    #[cfg(not(target_os = "android"))]
    match discover_engine() {
        Ok(engine) => engine.support(None),
        Err(error) => crate::models::EngineSupport {
            available: false,
            binary_path: String::new(),
            version: String::new(),
            sha256: String::new(),
            hash_verified: false,
            masque_capable: false,
            tun_supported: cfg!(any(windows, target_os = "linux")),
            elevated: is_elevated(),
            message: Some(format!("{error:#}")),
        },
    }
}

pub fn warp_status() -> WarpStatus {
    match runtime().and_then(|runtime| runtime.warp.status()) {
        Ok(status) => status,
        Err(error) => WarpStatus {
            enrolled: false,
            backend: String::new(),
            assigned_ipv4: String::new(),
            assigned_ipv6: String::new(),
            endpoint: String::new(),
            message: Some(format!("{error:#}")),
        },
    }
}

pub async fn ensure_warp_device() -> Result<WarpStatus> {
    let runtime = runtime()?;
    runtime.warp.ensure_device().await?;
    runtime.warp.status()
}

pub fn android_warp_device() -> Result<WarpDevice> {
    runtime()?
        .warp
        .stored()?
        .context("the WARP device is not enrolled")
}

pub async fn connect(
    mode_raw: &str,
    transport_raw: &str,
    nodes: Vec<EndpointNode>,
) -> TunnelStatus {
    let prefs = crate::runtime::store()
        .ok()
        .and_then(|store| store.preferences().ok());
    let stealth_mode = prefs
        .as_ref()
        .map(|value| value.stealth_mode.clone())
        .unwrap_or_else(|| "auto".into());
    let explicit = stealth_mode == "stealth";
    let status = connect_inner(mode_raw, transport_raw, nodes.clone(), explicit).await;
    if !explicit && stealth_mode == "auto" && status.phase != "connected" {
        let retry = connect_inner(mode_raw, transport_raw, nodes, true).await;
        if retry.phase == "connected" {
            return retry;
        }
    }
    status
}

async fn connect_inner(
    mode_raw: &str,
    transport_raw: &str,
    nodes: Vec<EndpointNode>,
    stealth: bool,
) -> TunnelStatus {
    if let Err(error) = crate::integrity::engine_guard("tunnel") {
        let text = error.to_string();
        let code = if text.starts_with(crate::integrity::ERR_UPDATE_REQUIRED) {
            "update_required"
        } else if text.starts_with(crate::integrity::ERR_INTEGRITY_FAILED) {
            "integrity_failed"
        } else {
            "integrity_gate"
        };
        return failure_status(code, text);
    }
    let mode = match TunnelMode::parse(mode_raw) {
        Some(mode) => mode,
        None => return failure_status("invalid_mode", format!("Unknown tunnel mode {mode_raw}")),
    };
    let transport = match TransportMode::parse(transport_raw) {
        Some(transport) => transport,
        None => {
            return failure_status(
                "invalid_transport",
                format!("Unknown transport {transport_raw}"),
            )
        }
    };

    if transport == TransportMode::Tun && !is_elevated() {
        let message = if cfg!(windows) {
            "TUN mode needs Administrator elevation. Switch to Proxy · No Admin or relaunch elevated."
        } else if cfg!(target_os = "linux") {
            "TUN mode needs root on Linux. Run Vesper with elevated privileges (pkexec) or switch to Proxy."
        } else {
            "TUN mode needs elevated privileges on this platform."
        };
        return failure_status("elevation_required", message);
    }
    if transport == TransportMode::Proxy && cfg!(not(any(windows, target_os = "linux"))) {
        return failure_status(
            "unsupported_transport",
            "System proxy mode is not implemented on this platform; use a native TUN backend.",
        );
    }

    let engine = match discover_engine() {
        Ok(engine) => engine,
        Err(error) => return failure_status("engine_missing", format!("{error:#}")),
    };
    if let Err(error) = verify_engine_before_launch(&engine) {
        return failure_status("engine_checksum", format!("{error:#}"));
    }

    let runtime = match runtime() {
        Ok(runtime) => runtime,
        Err(error) => return failure_status("core_unavailable", format!("{error:#}")),
    };

    let mut session = session_mutex().lock().await;
    if session.is_some() {
        let _ = stop_session(&mut session).await;
    }

    let deadline = Instant::now() + connect_deadline();
    let quarantined: std::collections::HashSet<String> = crate::runtime::store()
        .and_then(|store| store.quarantined_node_ids(crate::unix_now()))
        .unwrap_or_default()
        .into_iter()
        .collect();
    let mut candidates: Vec<EndpointNode> =
        nodes.iter().take(NODE_ATTEMPT_LIMIT).cloned().collect();
    if !quarantined.is_empty() && !candidates.is_empty() {
        // The first candidate is the server the user (or the fastest race)
        // asked for. Never silently drop it because of an earlier blip: try it
        // first and let the healthy ones behind it be the fallbacks.
        let requested = candidates[0].clone();
        let mut healthy: Vec<EndpointNode> = candidates
            .iter()
            .skip(1)
            .filter(|node| !quarantined.contains(&node.id))
            .cloned()
            .collect();
        healthy.insert(0, requested);
        candidates = healthy;
    }
    if stealth && candidates.len() > 1 {
        candidates = order_stealth_candidates(&candidates);
    }
    if mode != TunnelMode::Warp && candidates.is_empty() {
        return failure_status(
            "node_required",
            "Choose a verified location before connecting in this mode.",
        );
    }
    let requested_label = if mode == TunnelMode::Warp {
        "Cloudflare WARP".to_string()
    } else {
        candidates
            .first()
            .map(|node| node.display_name.clone())
            .unwrap_or_default()
    };

    let mut errors: Vec<String> = Vec::new();
    let warp_device = if mode.uses_warp() {
        let enroll_budget = deadline
            .saturating_duration_since(Instant::now())
            .min(WARP_ENROLL_BUDGET);
        match tokio::time::timeout(enroll_budget, runtime.warp.ensure_device()).await {
            Ok(Ok(device)) => Some(device),
            Ok(Err(error)) => {
                if candidates.is_empty() {
                    return failure_status("warp_registration", format!("{error:#}"));
                }
                errors.push(format!("WARP enrollment -> {error:#}"));
                None
            }
            Err(_) => {
                if candidates.is_empty() {
                    return failure_status(
                        "warp_registration",
                        "WARP enrollment exceeded its connection budget",
                    );
                }
                errors.push("WARP enrollment -> timed out".into());
                None
            }
        }
    } else {
        None
    };

    let kill_switch_requested = crate::runtime::store()
        .and_then(|store| store.preferences())
        .map(|prefs| prefs.kill_switch && transport == TransportMode::Tun)
        .unwrap_or(false);

    match mode {
        TunnelMode::Warp => {
            if let Some(device) = warp_device.as_ref() {
                for endpoint in device
                    .endpoint_candidates()
                    .into_iter()
                    .take(WARP_ENDPOINT_LIMIT)
                {
                    match attempt_with_budget(
                        deadline,
                        WARP_ENDPOINT_BUDGET,
                        attempt(
                            mode,
                            transport,
                            None,
                            Some((device, &endpoint)),
                            &engine,
                            &runtime,
                            stealth,
                        ),
                    )
                    .await
                    {
                        Ok(connected) => {
                            let _ = runtime.warp.update_preferred_port(device, endpoint.port);
                            return finalize_connected_session(
                                &runtime,
                                &mut session,
                                connected,
                                &requested_label,
                                kill_switch_requested,
                            )
                            .await;
                        }
                        Err(error) => {
                            errors.push(format!(
                                "{}:{} -> {}",
                                endpoint.host, endpoint.port, error.message
                            ));
                            if error.fatal {
                                return failure_status(error.code, error.message);
                            }
                        }
                    }
                }
            }
            if !candidates.is_empty() {
                match connect_global_pool(
                    &candidates,
                    transport,
                    &engine,
                    &runtime,
                    deadline,
                    &mut errors,
                    stealth,
                )
                .await
                {
                    Ok(connected) => {
                        return finalize_connected_session(
                            &runtime,
                            &mut session,
                            connected,
                            &requested_label,
                            kill_switch_requested,
                        )
                        .await;
                    }
                    Err(error) if error.fatal => {
                        return failure_status(error.code, error.message);
                    }
                    Err(_) => {}
                }
            }
        }
        TunnelMode::Global => {
            match connect_global_pool(
                &candidates,
                transport,
                &engine,
                &runtime,
                deadline,
                &mut errors,
                stealth,
            )
            .await
            {
                Ok(connected) => {
                    return finalize_connected_session(
                        &runtime,
                        &mut session,
                        connected,
                        &requested_label,
                        kill_switch_requested,
                    )
                    .await;
                }
                Err(error) if error.fatal => {
                    return failure_status(error.code, error.message);
                }
                Err(_) => {}
            }
        }
        TunnelMode::DoubleHop => {
            if let Some(device) = warp_device.as_ref() {
                let endpoints: Vec<_> = device.endpoint_candidates().into_iter().take(1).collect();
                for node in candidates.iter().take(2) {
                    for endpoint in &endpoints {
                        match attempt_with_budget(
                            deadline,
                            DOUBLE_HOP_ATTEMPT_BUDGET,
                            attempt(
                                mode,
                                transport,
                                Some(node.clone()),
                                Some((device, endpoint)),
                                &engine,
                                &runtime,
                                stealth,
                            ),
                        )
                        .await
                        {
                            Ok(connected) => {
                                let _ = runtime.warp.update_preferred_port(device, endpoint.port);
                                return finalize_connected_session(
                                    &runtime,
                                    &mut session,
                                    connected,
                                    &requested_label,
                                    kill_switch_requested,
                                )
                                .await;
                            }
                            Err(error) => {
                                errors.push(format!(
                                    "{} via {}:{} -> {}",
                                    node.display_name, endpoint.host, endpoint.port, error.message
                                ));
                                if error.fatal {
                                    return failure_status(error.code, error.message);
                                }
                            }
                        }
                    }
                }
            }
            if !candidates.is_empty() {
                match connect_global_pool(
                    &candidates,
                    transport,
                    &engine,
                    &runtime,
                    deadline,
                    &mut errors,
                    stealth,
                )
                .await
                {
                    Ok(connected) => {
                        return finalize_connected_session(
                            &runtime,
                            &mut session,
                            connected,
                            &requested_label,
                            kill_switch_requested,
                        )
                        .await;
                    }
                    Err(error) if error.fatal => {
                        return failure_status(error.code, error.message);
                    }
                    Err(_) => {}
                }
            }
        }
    }

    let detail = errors
        .iter()
        .rev()
        .take(4)
        .cloned()
        .collect::<Vec<_>>()
        .join(" | ");
    finish_tunnel_journal();
    failure_status(
        "tunnel_failed",
        format!("No tunnel could be established. {detail}"),
    )
}

fn is_groupable_protocol(protocol: &crate::manifest::ProtocolKind) -> bool {
    matches!(
        protocol,
        crate::manifest::ProtocolKind::Shadowsocks
            | crate::manifest::ProtocolKind::VlessReality
            | crate::manifest::ProtocolKind::Hysteria2
            | crate::manifest::ProtocolKind::Tuic
            | crate::manifest::ProtocolKind::Trojan
    )
}

async fn finalize_connected_session(
    runtime: &TunnelRuntime,
    session_slot: &mut Option<Session>,
    mut connected: Session,
    requested_label: &str,
    kill_switch_requested: bool,
) -> TunnelStatus {
    if !requested_label.is_empty()
        && !connected.location_label.is_empty()
        && connected.location_label != requested_label
    {
        connected.status_note = Some(format!("Auto-switched to {}", connected.location_label));
    }
    if let Err(error) =
        activate_desktop_routing(runtime, &mut connected, kill_switch_requested).await
    {
        return failure_status(error.code, error.message);
    }
    let status = connected.status();
    *session_slot = Some(connected);
    let generation = WATCHDOG_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    tokio::spawn(async move {
        watchdog_loop(generation).await;
    });
    status
}

async fn connect_global_pool(
    candidates: &[EndpointNode],
    transport: TransportMode,
    engine: &EngineInfo,
    runtime: &TunnelRuntime,
    deadline: Instant,
    errors: &mut Vec<String>,
    stealth: bool,
) -> Result<Session, TunnelFailure> {
    let mut group_tried = false;
    let first_non_groupable = candidates
        .first()
        .is_some_and(|node| !is_groupable_protocol(&node.protocol));
    if first_non_groupable {
        let primary = &candidates[0];
        match attempt_with_budget(
            deadline,
            Duration::from_millis(4500),
            attempt(
                TunnelMode::Global,
                transport,
                Some(primary.clone()),
                None,
                engine,
                runtime,
                stealth,
            ),
        )
        .await
        {
            Ok(session) => return Ok(session),
            Err(error) => {
                match error.code {
                    "exit_verification" => quarantine_node(&primary.id),
                    "tunnel_timeout" | "browser_probe" => quarantine_node_soft(&primary.id),
                    _ => {}
                }
                errors.push(format!("{} -> {}", primary.display_name, error.message));
                if error.fatal {
                    return Err(error);
                }
            }
        }
    }

    let pool_slice = if first_non_groupable {
        &candidates[1..]
    } else {
        candidates
    };
    let groupable: Vec<EndpointNode> = pool_slice
        .iter()
        .filter(|node| is_groupable_protocol(&node.protocol))
        .cloned()
        .collect();
    if groupable.len() >= 2 {
        let mut outcome = attempt_with_deadline(
            deadline,
            attempt_group(
                &groupable,
                transport,
                engine,
                runtime,
                deadline,
                TunFallback::Primary,
                stealth,
            ),
        )
        .await;
        // Windows TUN: if the default 'system' stack could not carry a single
        // verified connection, retry the whole group once on gvisor + MTU 1280
        // (the same fallback single-node attempts already get).
        if cfg!(windows)
            && transport == TransportMode::Tun
            && deadline.saturating_duration_since(Instant::now()) > Duration::from_secs(5)
        {
            if let Err(error) = &outcome {
                if !error.fatal && matches!(error.code, "tunnel_failed" | "tunnel_timeout") {
                    eprintln!(
                        "[vesper] grouped TUN 'system' stack failed ({}); retrying once with gvisor + MTU 1280",
                        error.message
                    );
                    outcome = attempt_with_deadline(
                        deadline,
                        attempt_group(
                            &groupable,
                            transport,
                            engine,
                            runtime,
                            deadline,
                            TunFallback::Compatible,
                            stealth,
                        ),
                    )
                    .await;
                }
            }
        }
        match outcome {
            Ok(session) => return Ok(session),
            Err(error) => {
                eprintln!(
                    "[vesper] grouped connect failed: [{}] {}",
                    error.code, error.message
                );
                errors.push(format!("group selector -> {}", error.message));
                if error.fatal {
                    return Err(error);
                }
                group_tried = error.code == "tunnel_failed";
            }
        }
    }

    for node in pool_slice {
        if group_tried && is_groupable_protocol(&node.protocol) {
            continue;
        }
        match attempt_with_deadline(
            deadline,
            attempt(
                TunnelMode::Global,
                transport,
                Some(node.clone()),
                None,
                engine,
                runtime,
                stealth,
            ),
        )
        .await
        {
            Ok(session) => return Ok(session),
            Err(error) => {
                match error.code {
                    "exit_verification" => quarantine_node(&node.id),
                    "tunnel_timeout" | "browser_probe" => quarantine_node_soft(&node.id),
                    _ => {}
                }
                errors.push(format!("{} -> {}", node.display_name, error.message));
                if error.fatal {
                    return Err(error);
                }
            }
        }
    }

    Err(TunnelFailure::new(
        "tunnel_failed",
        errors
            .last()
            .cloned()
            .unwrap_or_else(|| "all candidates failed".into()),
    ))
}

struct TunnelFailure {
    code: &'static str,
    message: String,
    fatal: bool,
}

async fn attempt_with_deadline(
    deadline: Instant,
    attempt: impl std::future::Future<Output = Result<Session, TunnelFailure>>,
) -> Result<Session, TunnelFailure> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(TunnelFailure::new(
            "connect_deadline",
            "the connect budget expired",
        ));
    }
    match tokio::time::timeout(remaining, attempt).await {
        Ok(result) => result,
        Err(_) => Err(TunnelFailure::new(
            "connect_deadline",
            "the connect budget expired",
        )),
    }
}

async fn attempt_with_budget(
    deadline: Instant,
    budget: Duration,
    attempt: impl std::future::Future<Output = Result<Session, TunnelFailure>>,
) -> Result<Session, TunnelFailure> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(TunnelFailure::new(
            "connect_deadline",
            "the connect budget expired",
        ));
    }
    match tokio::time::timeout(remaining.min(budget), attempt).await {
        Ok(result) => result,
        Err(_) => Err(TunnelFailure::new(
            "endpoint_timeout",
            "the endpoint handshake exceeded its share of the connect budget",
        )),
    }
}

fn connect_deadline() -> Duration {
    std::env::var("VESPER_CONNECT_DEADLINE_MS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .map(Duration::from_millis)
        .unwrap_or(CONNECT_DEADLINE)
}

impl TunnelFailure {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            fatal: false,
        }
    }

    fn fatal(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            fatal: true,
        }
    }
}

/// Hard failures (wrong exit, errored handshake): keep the node out of rotation
/// for 30 minutes.
fn quarantine_node(node_id: &str) {
    quarantine_for(node_id, 30 * 60);
}

/// Probe timeouts only: a cold first handshake or a busy link must not exile a
/// healthy server for half an hour, so rest it briefly.
fn quarantine_node_soft(node_id: &str) {
    quarantine_for(node_id, 3 * 60);
}

fn quarantine_for(node_id: &str, seconds: u64) {
    let Ok(store) = crate::runtime::store() else {
        return;
    };
    let until = crate::unix_now().saturating_add(seconds);
    let _ = store.quarantine_nodes(&[node_id.to_string()], until);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TunFallback {
    Primary,
    Compatible,
}

impl TunFallback {
    fn stack(self) -> Option<String> {
        match self {
            Self::Primary => None,
            Self::Compatible => Some("gvisor".into()),
        }
    }

    fn mtu(self) -> Option<u16> {
        match self {
            Self::Primary => None,
            Self::Compatible => Some(1280),
        }
    }
}

async fn attempt(
    mode: TunnelMode,
    transport: TransportMode,
    node: Option<EndpointNode>,
    warp: Option<(&WarpDevice, &crate::warp::WarpEndpoint)>,
    engine: &EngineInfo,
    runtime: &TunnelRuntime,
    stealth: bool,
) -> Result<Session, TunnelFailure> {
    let fallback_capable = transport == TransportMode::Tun && cfg!(windows);
    match attempt_variant(
        mode,
        transport,
        node.clone(),
        warp,
        engine,
        runtime,
        TunFallback::Primary,
        stealth,
    )
    .await
    {
        Err(error)
            if fallback_capable
                && !error.fatal
                && !matches!(error.code, "config_invalid" | "exit_mismatch") =>
        {
            eprintln!(
                "[vesper] TUN 'system' stack failed ({}); retrying once with gvisor + MTU 1280",
                error.message
            );
            attempt_variant(
                mode,
                transport,
                node,
                warp,
                engine,
                runtime,
                TunFallback::Compatible,
                stealth,
            )
            .await
        }
        result => result,
    }
}

#[allow(clippy::too_many_arguments)]
async fn attempt_variant(
    mode: TunnelMode,
    transport: TransportMode,
    node: Option<EndpointNode>,
    warp: Option<(&WarpDevice, &crate::warp::WarpEndpoint)>,
    engine: &EngineInfo,
    runtime: &TunnelRuntime,
    fallback: TunFallback,
    stealth: bool,
) -> Result<Session, TunnelFailure> {
    let mixed_port = free_port()
        .await
        .map_err(|error| TunnelFailure::fatal("port_allocation", format!("{error:#}")))?;
    let clash_port = loop {
        let candidate = free_port()
            .await
            .map_err(|error| TunnelFailure::fatal("port_allocation", format!("{error:#}")))?;
        if candidate != mixed_port {
            break candidate;
        }
    };
    let clash_secret = random_hex(32);
    let preferences = crate::runtime::store()
        .and_then(|store| store.preferences())
        .map_err(|error| TunnelFailure::fatal("core_unavailable", format!("{error:#}")))?;
    let adblock_rule_set = if preferences.ad_block_dns {
        bundled_adblock_path(engine)
    } else {
        None
    };
    let direct_processes = if preferences.split_tunneling {
        preferences.excluded_packages.clone()
    } else {
        Vec::new()
    };
    let (regional_bypass, regional_rule_set) = regional_settings(&preferences);
    let build_spec = BuildSpec {
        mode,
        transport,
        profile: InboundProfile::Desktop,
        node,
        warp: warp.map(|(device, endpoint)| (device.clone(), endpoint.clone())),
        mixed_port,
        clash_port,
        clash_secret: clash_secret.clone(),
        masque_capable: engine.masque_capable,
        adblock_rule_set,
        quic_compatibility: preferences.quic_compatibility,
        direct_processes,
        tun_stack: fallback.stack(),
        tun_mtu: fallback.mtu(),
        stealth,
        regional_bypass,
        regional_rule_set,
        blocked_packages: Vec::new(),
        blocked_processes: blocked_processes(),
    };
    let built = build(&build_spec)
        .map_err(|error| TunnelFailure::new("config_invalid", error.to_string()))?;

    let session_id = random_hex(8);
    let tunnel_dir = runtime.data_dir.join("tunnel");
    let config_path = tunnel_dir.join(format!("config-{session_id}.json"));
    let log_path = tunnel_dir.join(format!("engine-{session_id}.log"));
    write_private(
        &config_path,
        serde_json::to_vec_pretty(&built.json).unwrap().as_slice(),
    )
    .map_err(|error| TunnelFailure::fatal("config_write", format!("{error:#}")))?;

    if let Err(error) = check_config(engine, &config_path).await {
        let _ = std::fs::remove_file(&config_path);
        return Err(TunnelFailure::new("config_invalid", format!("{error:#}")));
    }

    let log_file = std::fs::File::create(&log_path)
        .map_err(|error| TunnelFailure::fatal("log_write", format!("{error:#}")))?;
    let mut command = Command::new(&engine.path);
    command
        .arg("run")
        .arg("-c")
        .arg(&config_path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::from(log_file))
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(|error| {
        let _ = std::fs::remove_file(&config_path);
        TunnelFailure::new("engine_spawn", format!("{error:#}"))
    })?;

    let probe = match ProbeClient::new(mixed_port) {
        Ok(probe) => probe,
        Err(error) => {
            let _ = stop_child(&mut child).await;
            let _ = std::fs::remove_file(&config_path);
            return Err(TunnelFailure::fatal("probe_client", format!("{error:#}")));
        }
    };

    if let Err(error) =
        wait_mixed_listening(&mut child, mixed_port, Instant::now() + READY_TIMEOUT).await
    {
        let _ = stop_child(&mut child).await;
        let detail = engine_log_tail(&log_path);
        let _ = std::fs::remove_file(&config_path);
        let _ = std::fs::remove_file(&log_path);
        return Err(TunnelFailure::new(
            "tunnel_timeout",
            format!("{error}. {detail}"),
        ));
    }

    let (trace_res, browser_res) = tokio::join!(probe.trace(), probe.browser_ready());
    let trace = match trace_res {
        Ok(trace) => trace,
        Err(error) => {
            let _ = stop_child(&mut child).await;
            let detail = engine_log_tail(&log_path);
            let _ = std::fs::remove_file(&config_path);
            let _ = std::fs::remove_file(&log_path);
            return Err(TunnelFailure::new(
                "exit_verification",
                format!("{error:#}. {detail}"),
            ));
        }
    };
    if trace.ip.is_empty() {
        let _ = stop_child(&mut child).await;
        let _ = std::fs::remove_file(&config_path);
        return Err(TunnelFailure::new(
            "exit_verification",
            "tunnel trace returned no exit IP",
        ));
    }
    match mode {
        TunnelMode::Warp => {
            if !trace.warp {
                let _ = stop_child(&mut child).await;
                let _ = std::fs::remove_file(&config_path);
                let _ = std::fs::remove_file(&log_path);
                return Err(TunnelFailure::new(
                    "exit_verification",
                    "Cloudflare trace reported warp=off through the WARP tunnel",
                ));
            }
        }
        TunnelMode::Global | TunnelMode::DoubleHop => {
            let node = build_spec.node.as_ref().expect("node");
            if !exit_ip_matches(&trace.ip, &node.exit_ip) {
                let _ = stop_child(&mut child).await;
                let _ = std::fs::remove_file(&config_path);
                let _ = std::fs::remove_file(&log_path);
                return Err(TunnelFailure::new(
                    "exit_mismatch",
                    format!(
                        "observed exit {} does not match manifest exit {}",
                        trace.ip, node.exit_ip
                    ),
                ));
            }
        }
    }

    let location = match (&build_spec.node, mode) {
        (Some(node), _) => node.display_name.clone(),
        (None, TunnelMode::Warp) => "Cloudflare WARP".to_string(),
        _ => String::new(),
    };
    if let Err(error) = browser_res {
        let _ = stop_child(&mut child).await;
        let _ = std::fs::remove_file(&config_path);
        let _ = std::fs::remove_file(&log_path);
        finish_tunnel_journal();
        return Err(TunnelFailure::new("browser_probe", format!("{error:#}")));
    }
    let exit_city = build_spec
        .node
        .as_ref()
        .and_then(|node| node.display_name.split(" · ").nth(1).map(str::to_string));

    let engine_pid = child.id().unwrap_or_default();
    if let Err(error) = journal_engine(runtime, engine, &config_path, &log_path, engine_pid) {
        let _ = stop_child(&mut child).await;
        let _ = std::fs::remove_file(&config_path);
        let _ = std::fs::remove_file(&log_path);
        return Err(TunnelFailure::fatal("session_write", format!("{error:#}")));
    }

    let _ = std::fs::remove_file(&config_path);

    Ok(Session {
        child,
        log_path,
        mixed_port,
        clash_port,
        clash_secret,
        mode,
        transport,
        protocol_label: built.protocol_label,
        location_label: location,
        exit_ip: trace.ip,
        exit_country: trace.loc,
        exit_city,
        warp_active: trace.warp,
        started_at: crate::unix_now(),
        proxy_backup: None,
        kill_switch: false,
        previous_totals: None,
        status_note: None,
        group: None,
        stealth,
    })
}

struct Session {
    child: Child,
    log_path: PathBuf,
    mixed_port: u16,
    clash_port: u16,
    clash_secret: String,
    mode: TunnelMode,
    transport: TransportMode,
    protocol_label: String,
    location_label: String,
    exit_ip: String,
    exit_country: String,
    exit_city: Option<String>,
    warp_active: bool,
    started_at: u64,
    proxy_backup: Option<ProxySnapshot>,
    kill_switch: bool,
    previous_totals: Option<(u64, u64, Instant)>,
    status_note: Option<String>,
    group: Option<GroupSession>,
    stealth: bool,
}

#[derive(Debug, Clone)]
struct GroupSession {
    nodes: Vec<EndpointNode>,
    current_index: usize,
}

async fn wait_mixed_listening(child: &mut Child, port: u16, deadline: Instant) -> Result<()> {
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            bail!("sing-box exited during startup ({status})");
        }
        if Instant::now() >= deadline {
            bail!("the mixed inbound did not open before the connect ceiling");
        }
        let attempt = tokio::time::timeout(
            Duration::from_millis(400),
            tokio::net::TcpStream::connect(("127.0.0.1", port)),
        )
        .await;
        if matches!(attempt, Ok(Ok(_))) {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
}

async fn attempt_group(
    nodes: &[EndpointNode],
    transport: TransportMode,
    engine: &EngineInfo,
    runtime: &TunnelRuntime,
    deadline: Instant,
    fallback: TunFallback,
    stealth: bool,
) -> Result<Session, TunnelFailure> {
    use crate::manifest::ProtocolKind;
    let supported: Vec<EndpointNode> = nodes
        .iter()
        .filter(|node| {
            matches!(
                node.protocol,
                ProtocolKind::Shadowsocks
                    | ProtocolKind::VlessReality
                    | ProtocolKind::Hysteria2
                    | ProtocolKind::Tuic
                    | ProtocolKind::Trojan
            )
        })
        .cloned()
        .collect();
    if supported.len() < 2 {
        return Err(TunnelFailure::new(
            "group_unavailable",
            "fewer than two outbound-capable nodes were provided",
        ));
    }
    let group_started = Instant::now();
    let mixed_port = free_port()
        .await
        .map_err(|error| TunnelFailure::fatal("port_allocation", format!("{error:#}")))?;
    let clash_port = loop {
        let candidate = free_port()
            .await
            .map_err(|error| TunnelFailure::fatal("port_allocation", format!("{error:#}")))?;
        if candidate != mixed_port {
            break candidate;
        }
    };
    let clash_secret = random_hex(32);
    let preferences = crate::runtime::store()
        .and_then(|store| store.preferences())
        .map_err(|error| TunnelFailure::fatal("core_unavailable", format!("{error:#}")))?;
    let adblock_rule_set = if preferences.ad_block_dns {
        bundled_adblock_path(engine)
    } else {
        None
    };
    let direct_processes = if preferences.split_tunneling {
        preferences.excluded_packages.clone()
    } else {
        Vec::new()
    };
    let (regional_bypass, regional_rule_set) = regional_settings(&preferences);
    let build_spec = BuildSpec {
        mode: TunnelMode::Global,
        transport,
        profile: InboundProfile::Desktop,
        node: None,
        warp: None,
        mixed_port,
        clash_port,
        clash_secret: clash_secret.clone(),
        masque_capable: engine.masque_capable,
        adblock_rule_set,
        quic_compatibility: preferences.quic_compatibility,
        direct_processes,
        tun_stack: fallback.stack(),
        tun_mtu: fallback.mtu(),
        stealth,
        regional_bypass,
        regional_rule_set,
        blocked_packages: Vec::new(),
        blocked_processes: blocked_processes(),
    };
    let built = build_group(&build_spec, &supported)
        .map_err(|error| TunnelFailure::new("config_invalid", error.to_string()))?;

    let session_id = random_hex(8);
    let tunnel_dir = runtime.data_dir.join("tunnel");
    let config_path = tunnel_dir.join(format!("config-{session_id}.json"));
    let log_path = tunnel_dir.join(format!("engine-{session_id}.log"));
    write_private(
        &config_path,
        serde_json::to_vec_pretty(&built.json).unwrap().as_slice(),
    )
    .map_err(|error| TunnelFailure::fatal("config_write", format!("{error:#}")))?;
    if let Err(error) = check_config(engine, &config_path).await {
        let _ = std::fs::remove_file(&config_path);
        return Err(TunnelFailure::new("config_invalid", format!("{error:#}")));
    }
    let log_file = std::fs::File::create(&log_path)
        .map_err(|error| TunnelFailure::fatal("log_write", format!("{error:#}")))?;
    let mut command = Command::new(&engine.path);
    command
        .arg("run")
        .arg("-c")
        .arg(&config_path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::from(log_file))
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(|error| {
        let _ = std::fs::remove_file(&config_path);
        TunnelFailure::new("engine_spawn", format!("{error:#}"))
    })?;
    let engine_pid = child.id().unwrap_or_default();
    if let Err(error) = journal_engine(runtime, engine, &config_path, &log_path, engine_pid) {
        let _ = stop_child(&mut child).await;
        let _ = std::fs::remove_file(&config_path);
        let _ = std::fs::remove_file(&log_path);
        return Err(TunnelFailure::fatal("session_write", format!("{error:#}")));
    }
    let probe = match ProbeClient::new(mixed_port) {
        Ok(probe) => probe,
        Err(error) => {
            let _ = stop_child(&mut child).await;
            finish_tunnel_journal();
            return Err(TunnelFailure::fatal("probe_client", format!("{error:#}")));
        }
    };
    if let Err(error) = wait_mixed_listening(&mut child, mixed_port, deadline).await {
        let _ = stop_child(&mut child).await;
        let detail = engine_log_tail(&log_path);
        let _ = std::fs::remove_file(&config_path);
        let _ = std::fs::remove_file(&log_path);
        finish_tunnel_journal();
        return Err(TunnelFailure::new(
            "tunnel_timeout",
            format!("{error}. {detail}"),
        ));
    }
    let mut notes = vec![format!("ready {}ms", group_started.elapsed().as_millis())];
    let clash = match ClashApiClient::new(clash_port, &clash_secret) {
        Ok(clash) => clash,
        Err(error) => {
            let _ = stop_child(&mut child).await;
            finish_tunnel_journal();
            return Err(TunnelFailure::fatal("clash_client", format!("{error:#}")));
        }
    };
    for _ in 0..20 {
        match clash.version().await {
            Ok(_) => break,
            Err(_) => tokio::time::sleep(Duration::from_millis(80)).await,
        }
    }
    let mut matched: Option<(usize, EndpointNode, TraceInfo)> = None;
    for (index, node) in supported.iter().enumerate() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            notes.push("the connect budget expired".into());
            break;
        }
        let tag = format!("node-{index}");
        let mut selected = clash.select("proxy", &tag).await;
        if selected.is_err() {
            tokio::time::sleep(Duration::from_millis(80)).await;
            selected = clash.select("proxy", &tag).await;
        }
        if let Err(error) = selected {
            notes.push(format!("{}: selector {error:#}", node.display_name));
            continue;
        }
        let trace_started = Instant::now();
        // The server the user asked for (index 0) gets room for a cold Reality /
        // QUIC handshake plus two TLS round trips; fallbacks stay snappy.
        let probe_cap = remaining.min(Duration::from_millis(if index == 0 { 6000 } else { 3500 }));
        let (trace_res, browser_res) = tokio::join!(
            tokio::time::timeout(probe_cap, probe.trace()),
            tokio::time::timeout(probe_cap, probe.browser_ready())
        );
        match trace_res {
            Ok(Ok(trace)) if exit_ip_matches(&trace.ip, &node.exit_ip) => match browser_res {
                Ok(Ok(bytes)) => {
                    notes.push(format!(
                        "{}: verified in {}ms ({} B payload)",
                        node.display_name,
                        trace_started.elapsed().as_millis(),
                        bytes
                    ));
                    matched = Some((index, node.clone(), trace));
                    break;
                }
                Ok(Err(error)) => {
                    quarantine_node(&node.id);
                    notes.push(format!(
                        "{}: browser probe {error:#} ({}ms)",
                        node.display_name,
                        trace_started.elapsed().as_millis()
                    ));
                }
                Err(_) => {
                    quarantine_node_soft(&node.id);
                    notes.push(format!(
                        "{}: browser probe timed out ({}ms)",
                        node.display_name,
                        trace_started.elapsed().as_millis()
                    ));
                }
            },
            Ok(Ok(trace)) => {
                quarantine_node(&node.id);
                notes.push(format!(
                    "{}: exit {} does not match {} ({}ms)",
                    node.display_name,
                    trace.ip,
                    node.exit_ip,
                    trace_started.elapsed().as_millis()
                ));
            }
            Ok(Err(error)) => {
                quarantine_node(&node.id);
                notes.push(format!(
                    "{}: {error:#} ({}ms)",
                    node.display_name,
                    trace_started.elapsed().as_millis()
                ));
            }
            Err(_) => {
                quarantine_node_soft(&node.id);
                notes.push(format!(
                    "{}: trace timed out ({}ms)",
                    node.display_name,
                    trace_started.elapsed().as_millis()
                ));
            }
        }
    }
    let Some((matched_index, node, trace)) = matched else {
        let detail = notes.join(" | ");
        eprintln!("[vesper] selector failover exhausted: {detail}");
        let _ = stop_child(&mut child).await;
        let _ = std::fs::remove_file(&config_path);
        let _ = std::fs::remove_file(&log_path);
        finish_tunnel_journal();
        return Err(TunnelFailure::new(
            "tunnel_failed",
            format!("selector failover failed. {detail}"),
        ));
    };
    if !notes.is_empty() {
        eprintln!("[vesper] selector failover notes: {}", notes.join(" | "));
    }
    let _ = std::fs::remove_file(&config_path);

    Ok(Session {
        child,
        log_path,
        mixed_port,
        clash_port,
        clash_secret,
        mode: TunnelMode::Global,
        transport,
        protocol_label: "MULTI".into(),
        location_label: node.display_name.clone(),
        exit_ip: trace.ip,
        exit_country: trace.loc,
        exit_city: node.display_name.split(" · ").nth(1).map(str::to_string),
        warp_active: trace.warp,
        started_at: crate::unix_now(),
        proxy_backup: None,
        kill_switch: false,
        previous_totals: None,
        status_note: None,
        group: Some(GroupSession {
            nodes: supported.clone(),
            current_index: matched_index,
        }),
        stealth,
    })
}

async fn activate_desktop_routing(
    runtime: &TunnelRuntime,
    session: &mut Session,
    kill_switch_requested: bool,
) -> Result<(), TunnelFailure> {
    let _ = kill_switch_requested;
    if session.transport == TransportMode::Proxy {
        #[cfg(target_os = "linux")]
        {
            if std::process::Command::new("gsettings")
                .arg("--version")
                .output()
                .is_err()
            {
                let _ = stop_child(&mut session.child).await;
                let _ = std::fs::remove_file(&session.log_path);
                return Err(TunnelFailure::fatal(
                    "proxy_unavailable",
                    "System proxy mode on Linux requires gsettings (GNOME/GTK desktop). Use TUN instead.",
                ));
            }
        }
        let snapshot = match crate::windows_proxy::capture_system_proxy() {
            Ok(snapshot) => snapshot,
            Err(error) => {
                let _ = stop_child(&mut session.child).await;
                let _ = std::fs::remove_file(&session.log_path);
                finish_tunnel_journal();
                return Err(TunnelFailure::fatal("proxy_capture", format!("{error:#}")));
            }
        };
        if let Err(error) = journal_proxy(runtime, &snapshot) {
            let _ = stop_child(&mut session.child).await;
            let _ = std::fs::remove_file(&session.log_path);
            finish_tunnel_journal();
            return Err(TunnelFailure::fatal("session_write", format!("{error:#}")));
        }
        if let Err(error) = crate::windows_proxy::apply_system_proxy(session.mixed_port) {
            let _ = crate::windows_proxy::restore_system_proxy(&snapshot);
            finish_tunnel_journal();
            let _ = stop_child(&mut session.child).await;
            let _ = std::fs::remove_file(&session.log_path);
            return Err(TunnelFailure::fatal("proxy_apply", format!("{error:#}")));
        }
        session.proxy_backup = Some(snapshot);
    }
    if kill_switch_requested {
        match apply_kill_switch(runtime) {
            Ok(active) => session.kill_switch = active,
            Err(error) => {
                if let Some(snapshot) = session.proxy_backup.as_ref() {
                    let _ = crate::windows_proxy::restore_system_proxy(snapshot);
                }
                finish_tunnel_journal();
                let _ = stop_child(&mut session.child).await;
                let _ = std::fs::remove_file(&session.log_path);
                return Err(TunnelFailure::fatal("kill_switch", format!("{error:#}")));
            }
        }
    }
    Ok(())
}

impl Session {
    fn status(&self) -> TunnelStatus {
        TunnelStatus {
            phase: "connected".into(),
            mode: self.mode.as_str().into(),
            transport: self.transport.as_str().into(),
            protocol: self.protocol_label.clone(),
            location: self.location_label.clone(),
            exit_ip: Some(self.exit_ip.clone()),
            exit_country: Some(self.exit_country.clone()),
            exit_city: self.exit_city.clone(),
            warp: self.warp_active,
            mixed_port: Some(self.mixed_port),
            engine_version: Some(crate::engine::PINNED_ENGINE_VERSION.into()),
            started_at: Some(self.started_at),
            message: self.status_note.clone(),
            error_code: None,
            stealth: self.stealth,
        }
    }
}

fn regional_settings(preferences: &crate::models::Preferences) -> (RegionalBypass, Option<String>) {
    let bypass = RegionalBypass::parse(&preferences.regional_bypass).unwrap_or(RegionalBypass::Off);
    let Some(file) = bypass.rule_set_file() else {
        return (bypass, None);
    };
    let mut candidates = Vec::new();
    if let Ok(data_dir) = crate::runtime::data_dir() {
        candidates.push(data_dir.join("rulesets").join(file));
    }
    if let Ok(exe) = crate::engine::engine_binary_path() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(file));
            candidates.push(dir.join("rulesets").join(file));
        }
    }
    let path = candidates
        .into_iter()
        .find(|path| path.is_file())
        .map(|path| path.display().to_string());
    (bypass, path)
}

fn blocked_processes() -> Vec<String> {
    #[cfg(windows)]
    {
        crate::windows_firewall::blocked_processes()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

fn order_stealth_candidates(nodes: &[EndpointNode]) -> Vec<EndpointNode> {
    let stealth_pool: Vec<EndpointNode> = nodes
        .iter()
        .filter(|node| node.stealth_capable)
        .cloned()
        .collect();
    let pool = if stealth_pool.is_empty() {
        nodes.to_vec()
    } else {
        stealth_pool
    };
    if pool.len() <= 1 {
        return pool;
    }
    let mut remaining = pool;
    let mut ordered = Vec::with_capacity(remaining.len());
    ordered.push(remaining.remove(0));
    while !remaining.is_empty() {
        let last = ordered.last().expect("non-empty");
        let pick = remaining
            .iter()
            .position(|node| node.host != last.host && node.protocol != last.protocol)
            .or_else(|| remaining.iter().position(|node| node.host != last.host))
            .or_else(|| {
                remaining
                    .iter()
                    .position(|node| node.protocol != last.protocol)
            })
            .unwrap_or(0);
        ordered.push(remaining.remove(pick));
    }
    ordered
}

async fn watchdog_loop(generation: u64) {
    let mut tracker = crate::watchdog::StallTracker::default();
    let mut last_heartbeat = Instant::now();
    let mut note_clear_at: Option<Instant> = None;
    loop {
        tokio::time::sleep(WATCHDOG_TICK).await;
        if WATCHDOG_GEN.load(Ordering::SeqCst) != generation {
            return;
        }
        let info = {
            let mut slot = session_mutex().lock().await;
            let Some(current) = slot.as_mut() else {
                return;
            };
            if current.child.try_wait().ok().flatten().is_some() {
                return;
            }
            if note_clear_at.is_some_and(|deadline| Instant::now() >= deadline) {
                current.status_note = None;
                note_clear_at = None;
            }
            (
                current.mixed_port,
                current.clash_port,
                current.clash_secret.clone(),
                current.group.is_some(),
            )
        };
        let (mixed_port, clash_port, clash_secret, is_group) = info;
        let Ok(clash) = ClashApiClient::new(clash_port, &clash_secret) else {
            continue;
        };
        let snapshot = match clash.snapshot().await {
            Ok(snapshot) => snapshot,
            Err(_) => continue,
        };
        let stalled = tracker.observe(
            Instant::now(),
            snapshot.upload_total,
            snapshot.download_total,
        );
        let heartbeat_due = last_heartbeat.elapsed() >= crate::watchdog::HEARTBEAT_INTERVAL;
        let mut probe_failed = false;
        if heartbeat_due {
            last_heartbeat = Instant::now();
            if crate::watchdog::verify_proxy_liveness(mixed_port, crate::watchdog::PROBE_BUDGET)
                .await
                .is_err()
            {
                probe_failed = true;
            }
        }
        if !(stalled || probe_failed) {
            continue;
        }
        tracker.reset();
        last_heartbeat = Instant::now();
        let healed = if is_group {
            run_auto_heal(generation).await
        } else {
            let mut slot = session_mutex().lock().await;
            if let Some(current) = slot.as_mut() {
                current.status_note =
                    Some("Connection stalled · check your network or tap reconnect".into());
            }
            false
        };
        if healed {
            note_clear_at = Some(Instant::now() + WATCHDOG_NOTE_HOLD);
        }
    }
}

async fn run_auto_heal(generation: u64) -> bool {
    let (clash_port, clash_secret, mixed_port, nodes, current_index) = {
        let mut slot = session_mutex().lock().await;
        let Some(current) = slot.as_mut() else {
            return false;
        };
        let Some(group) = current.group.as_ref() else {
            return false;
        };
        current.status_note = Some("Re-routing...".into());
        (
            current.clash_port,
            current.clash_secret.clone(),
            current.mixed_port,
            group.nodes.clone(),
            group.current_index,
        )
    };
    let Ok(clash) = ClashApiClient::new(clash_port, &clash_secret) else {
        return false;
    };
    let mut local_quarantined: std::collections::HashSet<String> = crate::runtime::store()
        .ok()
        .and_then(|store| store.quarantined_node_ids(crate::unix_now()).ok())
        .unwrap_or_default()
        .into_iter()
        .collect();
    if let Some(failed) = nodes.get(current_index) {
        quarantine_for(&failed.id, crate::watchdog::QUARANTINE_SECS);
        local_quarantined.insert(failed.id.clone());
    }
    let mut cursor = current_index;
    for _ in 0..nodes.len().saturating_sub(1) {
        let Some((next_index, next)) =
            crate::watchdog::pick_next_outbound(&nodes, cursor, &local_quarantined, true)
        else {
            break;
        };
        let tag = format!("node-{next_index}");
        if clash.select("proxy", &tag).await.is_err() {
            local_quarantined.insert(next.id.clone());
            cursor = next_index;
            continue;
        }
        if crate::watchdog::verify_proxy_liveness(mixed_port, crate::watchdog::PROBE_BUDGET)
            .await
            .is_err()
        {
            local_quarantined.insert(next.id.clone());
            quarantine_for(&next.id, crate::watchdog::QUARANTINE_SECS);
            cursor = next_index;
            continue;
        }
        if WATCHDOG_GEN.load(Ordering::SeqCst) != generation {
            return false;
        }
        let mut slot = session_mutex().lock().await;
        if let Some(current) = slot.as_mut() {
            current.location_label = next.display_name.clone();
            current.exit_ip = next.exit_ip.clone();
            current.protocol_label =
                crate::config_builder::protocol_label(&next.protocol).to_string();
            if let Some(group) = current.group.as_mut() {
                group.current_index = next_index;
            }
            current.status_note = Some(format!("Re-routed to {}", next.display_name));
        }
        return true;
    }
    let mut slot = session_mutex().lock().await;
    if let Some(current) = slot.as_mut() {
        current.status_note = Some("Connection stalled · check your network".into());
    }
    false
}

pub async fn disconnect() -> Result<TunnelStatus> {
    let mut session = session_mutex().lock().await;
    match stop_session(&mut session).await {
        Ok(()) => Ok(disconnected_status(None)),
        Err(error) => bail!("disconnect completed with warnings: {error:#}"),
    }
}

pub async fn status() -> TunnelStatus {
    let mut session = session_mutex().lock().await;
    if let Some(current) = session.as_mut() {
        match current.child.try_wait() {
            Ok(Some(exit)) => {
                let message = format!(
                    "sing-box exited unexpectedly ({exit}). {}",
                    engine_log_tail(&current.log_path)
                );
                let mut taken = session.take().expect("session");
                let warnings = teardown_session(&mut taken).await;
                if !warnings.is_empty() {
                    return failure_status(
                        "engine_exited",
                        format!("{message} {}", warnings.join("; ")),
                    );
                }
                return failure_status("engine_exited", message);
            }
            Ok(None) => current.status(),
            Err(error) => failure_status("engine_state", format!("{error:#}")),
        }
    } else {
        disconnected_status(None)
    }
}

pub async fn metrics() -> TunnelMetrics {
    let mut session = session_mutex().lock().await;
    let Some(current) = session.as_mut() else {
        return TunnelMetrics {
            ok: false,
            message: Some("No active tunnel".into()),
            ..TunnelMetrics::default()
        };
    };
    if let Ok(Some(exit)) = current.child.try_wait() {
        return TunnelMetrics {
            ok: false,
            exit_ip: Some(current.exit_ip.clone()),
            exit_country: Some(current.exit_country.clone()),
            warp: current.warp_active,
            uptime_secs: crate::unix_now().saturating_sub(current.started_at),
            message: Some(format!("sing-box exited unexpectedly ({exit})")),
            ..TunnelMetrics::default()
        };
    }
    let client = match ClashApiClient::new(current.clash_port, &current.clash_secret) {
        Ok(client) => client,
        Err(error) => {
            return TunnelMetrics {
                ok: false,
                message: Some(format!("{error:#}")),
                ..TunnelMetrics::default()
            }
        }
    };
    let snapshot = match client.snapshot().await {
        Ok(snapshot) => snapshot,
        Err(error) => {
            return TunnelMetrics {
                ok: false,
                exit_ip: Some(current.exit_ip.clone()),
                exit_country: Some(current.exit_country.clone()),
                warp: current.warp_active,
                uptime_secs: crate::unix_now().saturating_sub(current.started_at),
                message: Some(format!("{error:#}")),
                ..TunnelMetrics::default()
            };
        }
    };
    let now = Instant::now();
    let (down_bps, up_bps) = if let Some((last_down, last_up, last_at)) = current.previous_totals {
        let elapsed = now.duration_since(last_at).as_secs_f64().max(0.001);
        let down = snapshot.download_total.saturating_sub(last_down) as f64 * 8.0 / elapsed;
        let up = snapshot.upload_total.saturating_sub(last_up) as f64 * 8.0 / elapsed;
        (down as u64, up as u64)
    } else {
        (0, 0)
    };
    current.previous_totals = Some((snapshot.download_total, snapshot.upload_total, now));
    TunnelMetrics {
        ok: true,
        down_bps,
        up_bps,
        active_connections: snapshot.active_connections,
        memory_bytes: snapshot.memory_bytes,
        uptime_secs: crate::unix_now().saturating_sub(current.started_at),
        exit_ip: Some(current.exit_ip.clone()),
        exit_country: Some(current.exit_country.clone()),
        warp: current.warp_active,
        message: None,
    }
}

fn disconnected_status(message: Option<String>) -> TunnelStatus {
    TunnelStatus {
        phase: "disconnected".into(),
        message,
        ..TunnelStatus::default()
    }
}

fn failure_status(code: &'static str, message: impl Into<String>) -> TunnelStatus {
    TunnelStatus {
        phase: "error".into(),
        error_code: Some(code.into()),
        message: Some(message.into()),
        ..TunnelStatus::default()
    }
}

struct ProbeClient {
    client: reqwest::Client,
}

impl ProbeClient {
    fn new(port: u16) -> Result<Self> {
        let client = reqwest::Client::builder()
            .proxy(reqwest::Proxy::all(format!("socks5h://127.0.0.1:{port}"))?)
            .timeout(Duration::from_secs(8))
            .pool_max_idle_per_host(0)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("VspTunnel/0.1")
            .build()?;
        Ok(Self { client })
    }

    async fn trace(&self) -> Result<TraceInfo> {
        let response =
            tokio::time::timeout(Duration::from_secs(15), self.client.get(TRACE_URL).send())
                .await
                .map_err(|_| anyhow!("exit trace timed out"))??;
        if !response.status().is_success() {
            bail!("exit trace returned HTTP {}", response.status());
        }
        let text = response.text().await?;
        let mut info = TraceInfo {
            ip: String::new(),
            loc: String::new(),
            warp: false,
        };
        for line in text.lines() {
            if let Some(value) = line.strip_prefix("ip=") {
                info.ip = value.trim().to_string();
            } else if let Some(value) = line.strip_prefix("loc=") {
                info.loc = value.trim().to_string();
            } else if let Some(value) = line.strip_prefix("warp=") {
                info.warp = value.trim() == "on";
            }
        }
        if info.ip.is_empty() {
            bail!("exit trace contained no IP");
        }
        Ok(info)
    }

    async fn browser_ready(&self) -> Result<usize> {
        let ready = tokio::time::timeout(
            Duration::from_millis(2800),
            self.client
                .get("https://www.gstatic.com/generate_204")
                .send(),
        )
        .await
        .map_err(|_| anyhow!("gstatic readiness probe timed out"))??;
        if ready.status() != reqwest::StatusCode::NO_CONTENT {
            bail!("gstatic readiness probe returned HTTP {}", ready.status());
        }
        let payload = tokio::time::timeout(
            Duration::from_secs(3),
            self.client
                .get("https://www.gstatic.com/webp/gallery/1.webp")
                .send(),
        )
        .await
        .map_err(|_| anyhow!("browser payload probe timed out"))??;
        if !payload.status().is_success() {
            bail!("browser payload probe returned HTTP {}", payload.status());
        }
        let bytes = payload.bytes().await?;
        if bytes.len() < 16_384 {
            bail!(
                "browser payload was only {} bytes (16 KiB required)",
                bytes.len()
            );
        }
        Ok(bytes.len())
    }
}

struct TraceInfo {
    ip: String,
    loc: String,
    warp: bool,
}

async fn check_config(engine: &EngineInfo, path: &Path) -> Result<()> {
    let mut check = Command::new(&engine.path);
    check.arg("check").arg("-c").arg(path);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        check.creation_flags(CREATE_NO_WINDOW);
    }
    let output = tokio::time::timeout(Duration::from_secs(12), check.output())
        .await
        .map_err(|_| anyhow!("sing-box check timed out"))??;
    if !output.status.success() {
        bail!(
            "sing-box rejected the config: {}",
            String::from_utf8_lossy(&output.stderr)
                .chars()
                .rev()
                .take(600)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<String>()
        );
    }
    Ok(())
}

async fn free_port() -> Result<u16> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    Ok(listener.local_addr()?.port())
}

async fn stop_child(child: &mut Child) -> Result<()> {
    let _ = child.start_kill();
    tokio::time::timeout(Duration::from_secs(4), child.wait())
        .await
        .map_err(|_| anyhow!("sing-box did not exit within 4s"))??;
    Ok(())
}

async fn stop_session(slot: &mut Option<Session>) -> Result<()> {
    let Some(mut current) = slot.take() else {
        return Ok(());
    };
    let warnings = teardown_session(&mut current).await;
    if warnings.is_empty() {
        Ok(())
    } else {
        bail!("session cleanup: {}", warnings.join("; "))
    }
}

async fn teardown_session(current: &mut Session) -> Vec<String> {
    let mut warnings = Vec::new();
    if let Err(error) = stop_child(&mut current.child).await {
        warnings.push(format!("engine stop: {error:#}"));
    }
    if current.kill_switch {
        if let Err(error) = remove_kill_switch() {
            warnings.push(format!("kill switch removal: {error:#}"));
        }
    }
    let mut proxy_restored = true;
    if let Some(snapshot) = current.proxy_backup.as_ref() {
        if let Err(error) = restore_system_proxy(snapshot) {
            proxy_restored = false;
            warnings.push(format!("proxy restore: {error:#}"));
        }
    }
    if proxy_restored {
        finish_tunnel_journal();
    }
    let _ = std::fs::remove_file(&current.log_path);
    warnings
}

#[cfg(windows)]
fn journal_engine(
    runtime: &TunnelRuntime,
    engine: &EngineInfo,
    config_path: &Path,
    log_path: &Path,
    pid: u32,
) -> Result<()> {
    crate::windows_recovery::update(&runtime.data_dir, |state| {
        state.engine = Some(crate::windows_recovery::EngineJournal {
            pid,
            path: engine.path.display().to_string(),
            config_path: config_path.display().to_string(),
            log_path: log_path.display().to_string(),
        });
    })
}

#[cfg(not(windows))]
fn journal_engine(
    _runtime: &TunnelRuntime,
    _engine: &EngineInfo,
    _config_path: &Path,
    _log_path: &Path,
    _pid: u32,
) -> Result<()> {
    Ok(())
}

#[cfg(windows)]
fn journal_proxy(runtime: &TunnelRuntime, snapshot: &ProxySnapshot) -> Result<()> {
    crate::windows_recovery::update(&runtime.data_dir, |state| {
        state.proxy = Some(snapshot.clone());
    })
}

#[cfg(not(windows))]
fn journal_proxy(_runtime: &TunnelRuntime, _snapshot: &ProxySnapshot) -> Result<()> {
    Ok(())
}

#[cfg(windows)]
fn apply_kill_switch(runtime: &TunnelRuntime) -> Result<bool> {
    crate::windows_killswitch::apply()?;
    crate::windows_recovery::update(&runtime.data_dir, |state| state.kill_switch = true)?;
    Ok(true)
}

#[cfg(not(windows))]
fn apply_kill_switch(_runtime: &TunnelRuntime) -> Result<bool> {
    Ok(false)
}

#[cfg(windows)]
fn remove_kill_switch() -> Result<()> {
    crate::windows_killswitch::remove()
}

#[cfg(not(windows))]
fn remove_kill_switch() -> Result<()> {
    Ok(())
}

#[cfg(windows)]
fn finish_tunnel_journal() {
    if let Ok(data_dir) = crate::runtime::data_dir() {
        let _ = crate::windows_recovery::finish_tunnel(&data_dir);
    }
}

#[cfg(not(windows))]
fn finish_tunnel_journal() {}

fn bundled_adblock_path(engine: &EngineInfo) -> Option<String> {
    let directory = engine.path.parent()?;
    let candidate = directory.join("adblock.srs");
    candidate.is_file().then(|| candidate.display().to_string())
}

fn engine_log_tail(path: &Path) -> String {
    std::fs::read(path)
        .ok()
        .map(|bytes| {
            String::from_utf8_lossy(&bytes)
                .trim()
                .chars()
                .rev()
                .take(500)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<String>()
                .replace('\n', " ")
        })
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "no engine stderr".into())
}

fn random_hex(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    OsRng.fill_bytes(&mut buffer);
    hex::encode(buffer)
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.create(true).write(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .with_context(|| format!("opening {}", path.display()))?;
    file.write_all(bytes)?;
    Ok(())
}

fn cleanup_stale_artifacts(tunnel_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(tunnel_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("config-") || name.starts_with("engine-") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(windows)]
fn cleanup_orphan_engines() {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let Ok(engine) = crate::engine::engine_binary_path() else {
        return;
    };
    let expected = engine.display().to_string();
    let Ok(output) = std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq sing-box.exe", "/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return;
    };
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let mut fields = line.split(',');
        let _image = fields.next();
        let Some(pid) = fields.next().map(|value| value.trim_matches('"')) else {
            continue;
        };
        let Ok(pid) = pid.parse::<u32>() else {
            continue;
        };
        if process_is_engine(pid, &expected) {
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/F"])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
    }
}

#[cfg(not(windows))]
fn cleanup_orphan_engines() {}

#[cfg(windows)]
pub(crate) fn process_is_engine(pid: u32, expected_path: &str) -> bool {
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut buffer = vec![0u16; 32768];
        let mut size = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut size);
        windows_sys::Win32::Foundation::CloseHandle(handle);
        if ok == 0 {
            return false;
        }
        let actual = String::from_utf16_lossy(&buffer[..size as usize]);
        normalize_win_path(&actual) == normalize_win_path(expected_path)
    }
}

#[cfg(windows)]
fn normalize_win_path(path: &str) -> String {
    std::fs::canonicalize(path)
        .map(|value| value.display().to_string())
        .unwrap_or_else(|_| path.to_string())
        .replace('/', "\\")
        .to_ascii_lowercase()
}

#[cfg(not(windows))]
#[allow(dead_code)]
pub(crate) fn process_is_engine(_pid: u32, _expected_path: &str) -> bool {
    false
}

fn exit_ip_matches(observed: &str, expected: &str) -> bool {
    let exp = expected.trim();
    let obs = observed.trim();
    if exp.is_empty() || obs == exp {
        return true;
    }
    match (
        obs.parse::<std::net::IpAddr>(),
        exp.parse::<std::net::IpAddr>(),
    ) {
        (Ok(std::net::IpAddr::V4(a)), Ok(std::net::IpAddr::V4(b))) => {
            a.octets()[..3] == b.octets()[..3]
        }
        (Ok(std::net::IpAddr::V6(a)), Ok(std::net::IpAddr::V6(b))) => {
            a.segments()[..3] == b.segments()[..3]
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_ip_matches_accepts_same_ipv4_subnet_and_rejects_different_blocks() {
        assert!(exit_ip_matches("80.174.118.87", "80.174.118.87"));
        assert!(exit_ip_matches("80.174.118.88", "80.174.118.87"));
        assert!(exit_ip_matches("80.174.118.148", "80.174.118.15"));
        assert!(!exit_ip_matches("89.218.20.42", "80.174.118.87"));
        assert!(!exit_ip_matches("23.94.103.194", "107.174.40.115"));
        assert!(exit_ip_matches("203.0.113.5", ""));
    }
}
