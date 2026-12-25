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
use crate::engine::{is_elevated, EngineInfo};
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
const WARP_ENDPOINT_BUDGET: Duration = Duration::from_millis(3000);
const DOUBLE_HOP_ATTEMPT_BUDGET: Duration = Duration::from_millis(5500);
const WATCHDOG_TICK: Duration = Duration::from_millis(500);
const WATCHDOG_NOTE_HOLD: Duration = Duration::from_secs(4);
const HYPER_RACE_BUDGET: Duration = Duration::from_millis(2600);
const HYPER_RACE_WARM_BUDGET: Duration = Duration::from_millis(2000);
const HYPER_RACE_TIE_WINDOW: Duration = Duration::from_millis(200);
const FAST_THROUGHPUT_KBPS: u32 = 10_000;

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
    match crate::engine::cached_engine() {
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
    connect_with_fingerprint(mode_raw, transport_raw, nodes, None).await
}

pub async fn connect_with_fingerprint(
    mode_raw: &str,
    transport_raw: &str,
    nodes: Vec<EndpointNode>,
    fingerprint: Option<&str>,
) -> TunnelStatus {
    connect_inner(mode_raw, transport_raw, nodes, fingerprint).await
}

fn resolve_fingerprint(fingerprint: Option<&str>) -> String {
    if let Some(raw) = fingerprint {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    crate::net_fingerprint::host_fingerprint()
}

async fn connect_inner(
    mode_raw: &str,
    transport_raw: &str,
    nodes: Vec<EndpointNode>,
    fingerprint: Option<&str>,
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

    let engine = match crate::engine::cached_engine() {
        Ok(engine) => engine,
        Err(error) => return failure_status("engine_missing", format!("{error:#}")),
    };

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
    let candidates: Vec<EndpointNode> = {
        let healthy: Vec<EndpointNode> = nodes
            .iter()
            .filter(|node| !quarantined.contains(&node.id))
            .take(NODE_ATTEMPT_LIMIT)
            .cloned()
            .collect();
        if healthy.is_empty() {
            nodes.iter().take(NODE_ATTEMPT_LIMIT).cloned().collect()
        } else {
            healthy
        }
    };
    let race_pool: Vec<EndpointNode> = {
        let healthy: Vec<EndpointNode> = nodes
            .iter()
            .filter(|node| !quarantined.contains(&node.id))
            .cloned()
            .collect();
        if healthy.len() >= 2 {
            healthy
        } else {
            nodes.clone()
        }
    };
    if matches!(mode, TunnelMode::Global | TunnelMode::DoubleHop) && candidates.is_empty() {
        return failure_status(
            "node_required",
            "Choose a verified location before connecting in this mode.",
        );
    }
    if mode == TunnelMode::Fastest && race_pool.is_empty() {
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
            .unwrap_or_else(|| "Adaptive Fastest".to_string())
    };

    let mut errors: Vec<String> = Vec::new();
    let warp_device = if mode.uses_warp() || mode == TunnelMode::Fastest {
        let enroll_budget = deadline.saturating_duration_since(Instant::now()).min(
            if mode == TunnelMode::Fastest {
                Duration::from_millis(1_600)
            } else {
                WARP_ENROLL_BUDGET
            },
        );
        match tokio::time::timeout(enroll_budget, runtime.warp.ensure_device()).await {
            Ok(Ok(device)) => Some(device),
            Ok(Err(error)) => {
                if candidates.is_empty() && mode != TunnelMode::Fastest {
                    return failure_status("warp_registration", format!("{error:#}"));
                }
                errors.push(format!("WARP enrollment -> {error:#}"));
                None
            }
            Err(_) => {
                if candidates.is_empty() && mode != TunnelMode::Fastest {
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
    let fingerprint = resolve_fingerprint(fingerprint);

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
            if !race_pool.is_empty() {
                match hyper_race_connect(
                    &race_pool,
                    transport,
                    None,
                    &engine,
                    &runtime,
                    deadline,
                    &fingerprint,
                    TunnelMode::Global,
                    TunFallback::Primary,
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
                    Err(error) => errors.push(format!("race fallback -> {}", error.message)),
                }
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
            if !race_pool.is_empty() {
                match hyper_race_connect(
                    &race_pool,
                    transport,
                    None,
                    &engine,
                    &runtime,
                    deadline,
                    &fingerprint,
                    TunnelMode::Global,
                    TunFallback::Primary,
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
                    Err(error) => errors.push(format!("race fallback -> {}", error.message)),
                }
            }
        }
        TunnelMode::Global | TunnelMode::Fastest => {
            let warp_ref = if mode == TunnelMode::Fastest {
                warp_device.as_ref()
            } else {
                None
            };
            let mut outcome = hyper_race_connect(
                &race_pool,
                transport,
                warp_ref,
                &engine,
                &runtime,
                deadline,
                &fingerprint,
                mode,
                TunFallback::Primary,
            )
            .await;
            if cfg!(windows)
                && transport == TransportMode::Tun
                && deadline.saturating_duration_since(Instant::now()) > Duration::from_secs(2)
            {
                if let Err(error) = &outcome {
                    if !error.fatal && matches!(error.code, "tunnel_failed" | "tunnel_timeout") {
                        outcome = hyper_race_connect(
                            &race_pool,
                            transport,
                            warp_ref,
                            &engine,
                            &runtime,
                            deadline,
                            &fingerprint,
                            mode,
                            TunFallback::Compatible,
                        )
                        .await;
                    }
                }
            }
            match outcome {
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
                Err(error) => errors.push(error.message),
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
    tokio::spawn(async move {
        refresh_exit_metadata(generation).await;
    });
    status
}

async fn refresh_exit_metadata(generation: u64) {
    let port = {
        let slot = session_mutex().lock().await;
        slot.as_ref().map(|current| current.mixed_port)
    };
    let Some(port) = port else {
        return;
    };
    let Ok(probe) = ProbeClient::new(port) else {
        return;
    };
    let Ok(Ok(trace)) = tokio::time::timeout(Duration::from_secs(4), probe.trace()).await else {
        return;
    };
    if WATCHDOG_GEN.load(Ordering::SeqCst) != generation {
        return;
    }
    let mut slot = session_mutex().lock().await;
    if let Some(current) = slot.as_mut() {
        if !trace.ip.is_empty() {
            current.exit_ip = trace.ip.clone();
        }
        if !trace.loc.is_empty() {
            current.exit_country = trace.loc.clone();
        }
        if trace.warp {
            current.warp_active = true;
        }
    }
}

struct RaceEntry {
    tag: String,
    class: u8,
    node_index: Option<usize>,
    port: u16,
}

#[allow(clippy::too_many_arguments)]
async fn hyper_race_connect(
    race_pool: &[EndpointNode],
    transport: TransportMode,
    warp: Option<&WarpDevice>,
    engine: &EngineInfo,
    runtime: &TunnelRuntime,
    deadline: Instant,
    fingerprint: &str,
    requested_mode: TunnelMode,
    fallback: TunFallback,
) -> Result<Session, TunnelFailure> {
    let started = Instant::now();
    let profile = crate::runtime::store()
        .ok()
        .and_then(|store| store.network_profile(fingerprint).ok())
        .flatten();
    let mut race_nodes: Vec<EndpointNode> = if requested_mode == TunnelMode::Fastest {
        crate::diversity::select_race_nodes(race_pool, 1)
    } else {
        crate::diversity::select_country_race_nodes(race_pool)
    };
    if race_nodes.is_empty() {
        return Err(TunnelFailure::new(
            "group_unavailable",
            "no protocol-diverse race candidates were available".to_string(),
        ));
    }
    if let Some(profile) = &profile {
        if let Some(pos) = race_nodes.iter().position(|node| {
            crate::diversity::class_name(crate::diversity::race_class(node))
                == profile.winning_class
        }) {
            if pos > 0 {
                let node = race_nodes.remove(pos);
                race_nodes.insert(0, node);
            }
        }
    }
    let resolved_nodes = crate::preresolve::resolve_nodes(&race_nodes).await;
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
    let block_warp = std::env::var("VESPER_SIMULATE_BLOCK_WARP")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let warp_pair = warp.and_then(|device| {
        device
            .endpoint_candidates()
            .into_iter()
            .next()
            .map(|mut endpoint| {
                if block_warp {
                    endpoint.host = "192.0.2.1".into();
                    endpoint.port = 9;
                }
                (device.clone(), endpoint)
            })
    });
    let build_spec = BuildSpec {
        mode: if requested_mode == TunnelMode::Fastest {
            TunnelMode::Fastest
        } else {
            TunnelMode::Global
        },
        transport,
        profile: InboundProfile::Desktop,
        node: None,
        warp: warp_pair.clone(),
        mixed_port,
        clash_port,
        clash_secret: clash_secret.clone(),
        masque_capable: engine.masque_capable,
        adblock_rule_set,
        quic_compatibility: preferences.quic_compatibility,
        direct_processes,
        tun_stack: fallback.stack(),
        tun_mtu: fallback.mtu(),
        stealth: true,
        regional_bypass,
        regional_rule_set,
        blocked_packages: Vec::new(),
        blocked_processes: blocked_processes(),
    };
    let built = build_group(&build_spec, &resolved_nodes)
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
        TunnelFailure::fatal("engine_spawn", format!("{error:#}"))
    })?;
    let engine_pid = child.id().unwrap_or_default();
    if let Err(error) = journal_engine(runtime, engine, &config_path, &log_path, engine_pid) {
        let _ = stop_child(&mut child).await;
        let _ = std::fs::remove_file(&config_path);
        let _ = std::fs::remove_file(&log_path);
        return Err(TunnelFailure::fatal("session_write", format!("{error:#}")));
    }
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
    let clash = match ClashApiClient::new(clash_port, &clash_secret) {
        Ok(clash) => clash,
        Err(error) => {
            let _ = stop_child(&mut child).await;
            finish_tunnel_journal();
            return Err(TunnelFailure::fatal("clash_client", format!("{error:#}")));
        }
    };
    for _ in 0..40 {
        if clash.version().await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let port_for = |tag: &str| -> Option<u16> {
        built
            .heal_ports
            .iter()
            .find(|(port_tag, _)| port_tag == tag)
            .map(|(_, port)| *port)
    };
    let mut entries: Vec<RaceEntry> = Vec::new();
    if warp_pair.is_some() {
        if let Some(port) = port_for("race-warp") {
            entries.push(RaceEntry {
                tag: "race-warp".into(),
                class: 1,
                node_index: None,
                port,
            });
        }
    }
    for (idx, node) in resolved_nodes.iter().enumerate() {
        let tag = format!("node-{idx}");
        if let Some(port) = port_for(&tag) {
            entries.push(RaceEntry {
                tag,
                class: crate::diversity::race_class(node),
                node_index: Some(idx),
                port,
            });
        }
    }
    if entries.is_empty() {
        let _ = stop_child(&mut child).await;
        let _ = std::fs::remove_file(&config_path);
        let _ = std::fs::remove_file(&log_path);
        finish_tunnel_journal();
        return Err(TunnelFailure::new(
            "tunnel_failed",
            "no race probe inbounds were compiled".to_string(),
        ));
    }
    let mut chosen: Option<usize> = None;
    let mut warm_failed = false;
    if let Some(profile) = &profile {
        let warm_indices: Vec<usize> = entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| crate::diversity::class_name(entry.class) == profile.winning_class)
            .map(|(idx, _)| idx)
            .collect();
        if !warm_indices.is_empty() {
            let warm_deadline = Instant::now() + HYPER_RACE_WARM_BUDGET;
            let mut set = tokio::task::JoinSet::new();
            for idx in &warm_indices {
                let port = entries[*idx].port;
                let idx = *idx;
                set.spawn(async move {
                    let result = crate::watchdog::verify_proxy_single_shot(
                        port,
                        crate::watchdog::SINGLE_SHOT_CONNECT_BUDGET,
                        crate::watchdog::SINGLE_SHOT_TOTAL_BUDGET,
                    )
                    .await;
                    (idx, result)
                });
            }
            while let Ok(Some(joined)) = tokio::time::timeout_at(
                tokio::time::Instant::from_std(warm_deadline),
                set.join_next(),
            )
            .await
            {
                if let Ok((idx, Ok(shot))) = joined {
                    if shot.bytes >= crate::watchdog::PROBE_MIN_BYTES {
                        chosen = Some(idx);
                        break;
                    }
                }
            }
            set.abort_all();
            if chosen.is_none() {
                warm_failed = true;
            }
        }
    }
    if let Some(windex) = chosen {
        if clash.select("active", &entries[windex].tag).await.is_err() {
            tokio::time::sleep(Duration::from_millis(60)).await;
            if clash.select("active", &entries[windex].tag).await.is_err() {
                let _ = stop_child(&mut child).await;
                let _ = std::fs::remove_file(&config_path);
                let _ = std::fs::remove_file(&log_path);
                finish_tunnel_journal();
                return Err(TunnelFailure::new(
                    "tunnel_failed",
                    "selector promotion failed for the cached protocol class".to_string(),
                ));
            }
        }
        eprintln!(
            "[vesper] hyper-race warm win {} ({}) in {}ms",
            entries[windex].tag,
            crate::diversity::class_name(entries[windex].class),
            started.elapsed().as_millis()
        );
    } else {
        let race_cap = HYPER_RACE_BUDGET.min(deadline.saturating_duration_since(Instant::now()));
        let race_deadline = tokio::time::Instant::now() + race_cap;
        let mut set = tokio::task::JoinSet::new();
        for (eidx, entry) in entries.iter().enumerate() {
            if warm_failed && profile.is_some() {
                if let Some(profile) = &profile {
                    if crate::diversity::class_name(entry.class) == profile.winning_class {
                        continue;
                    }
                }
            }
            let port = entry.port;
            set.spawn(async move {
                let result = crate::watchdog::verify_proxy_single_shot(
                    port,
                    crate::watchdog::SINGLE_SHOT_CONNECT_BUDGET,
                    crate::watchdog::SINGLE_SHOT_TOTAL_BUDGET,
                )
                .await;
                (eidx, result)
            });
        }
        let total = set.len();
        let mut completed = 0usize;
        let mut passing: Vec<(usize, crate::watchdog::SingleShotResult)> = Vec::new();
        let mut first_pass_at: Option<tokio::time::Instant> = None;
        let mut first_index: Option<usize> = None;
        while completed < total {
            let now = tokio::time::Instant::now();
            let wait_until = match first_pass_at {
                Some(first) => (first + HYPER_RACE_TIE_WINDOW).min(race_deadline),
                None => race_deadline,
            };
            if now >= wait_until {
                break;
            }
            let joined = tokio::time::timeout_at(wait_until, set.join_next()).await;
            let Ok(Some(result)) = joined else {
                break;
            };
            completed += 1;
            match result {
                Ok((eidx, Ok(shot))) if shot.bytes >= crate::watchdog::PROBE_MIN_BYTES => {
                    if first_pass_at.is_none() {
                        first_pass_at = Some(tokio::time::Instant::now());
                        first_index = Some(eidx);
                    }
                    passing.push((eidx, shot));
                }
                Ok((eidx, Err(error))) => {
                    let message = format!("{error:#}");
                    if message.contains("stalled_after_16kb") {
                        if let Some(node_idx) = entries[eidx].node_index {
                            if let Some(node) = resolved_nodes.get(node_idx) {
                                quarantine_server_ip_in(
                                    &resolved_nodes,
                                    node,
                                    crate::watchdog::QUARANTINE_SECS,
                                );
                                quarantine_for(node.id.as_str(), crate::watchdog::QUARANTINE_SECS);
                            }
                        }
                    }
                }
                _ => {}
            }
            if let Some(first) = first_pass_at {
                if tokio::time::Instant::now() >= first + HYPER_RACE_TIE_WINDOW {
                    break;
                }
            }
        }
        set.abort_all();
        if passing.is_empty() {
            let _ = stop_child(&mut child).await;
            let _ = std::fs::remove_file(&config_path);
            let _ = std::fs::remove_file(&log_path);
            finish_tunnel_journal();
            return Err(TunnelFailure::new(
                "tunnel_failed",
                "the hyper-race produced no passing protocol class".to_string(),
            ));
        }
        let warp_hit = passing.iter().find(|(idx, _)| entries[*idx].class == 1);
        let winner_idx = if let Some((idx, _)) = warp_hit {
            *idx
        } else {
            let fast: Vec<&(usize, crate::watchdog::SingleShotResult)> = passing
                .iter()
                .filter(|(idx, _)| {
                    entries[*idx]
                        .node_index
                        .map(|ni| resolved_nodes[ni].throughput_kbps >= FAST_THROUGHPUT_KBPS)
                        .unwrap_or(false)
                })
                .collect();
            if let Some(best) = fast.iter().max_by_key(|(idx, _)| {
                entries[*idx]
                    .node_index
                    .map(|ni| resolved_nodes[ni].throughput_kbps)
                    .unwrap_or(0)
            }) {
                best.0
            } else {
                first_index.unwrap_or(passing[0].0)
            }
        };
        if clash
            .select("active", &entries[winner_idx].tag)
            .await
            .is_err()
        {
            tokio::time::sleep(Duration::from_millis(60)).await;
            if clash
                .select("active", &entries[winner_idx].tag)
                .await
                .is_err()
            {
                let _ = stop_child(&mut child).await;
                let _ = std::fs::remove_file(&config_path);
                let _ = std::fs::remove_file(&log_path);
                finish_tunnel_journal();
                return Err(TunnelFailure::new(
                    "tunnel_failed",
                    "selector promotion failed after the hyper-race".to_string(),
                ));
            }
        }
        eprintln!(
            "[vesper] hyper-race win {} ({}) in {}ms (race {}ms)",
            entries[winner_idx].tag,
            crate::diversity::class_name(entries[winner_idx].class),
            started.elapsed().as_millis(),
            race_cap.as_millis()
        );
        chosen = Some(winner_idx);
    }
    let Some(winner_idx) = chosen else {
        let _ = stop_child(&mut child).await;
        let _ = std::fs::remove_file(&config_path);
        let _ = std::fs::remove_file(&log_path);
        finish_tunnel_journal();
        return Err(TunnelFailure::new(
            "tunnel_failed",
            "the hyper-race produced no winner".to_string(),
        ));
    };
    let winner = &entries[winner_idx];
    if !fingerprint.is_empty() {
        if let Ok(store) = crate::runtime::store() {
            let node_ids = winner
                .node_index
                .map(|idx| vec![resolved_nodes[idx].id.clone()])
                .unwrap_or_default();
            let _ = store.save_network_profile(&crate::store::NetworkProfile {
                fingerprint: fingerprint.to_string(),
                winning_class: crate::diversity::class_name(winner.class).to_string(),
                node_ids,
                updated_at: crate::unix_now(),
            });
        }
    }
    let (
        location_label,
        protocol_label,
        exit_ip,
        exit_city,
        warp_active,
        current_index,
        warp_current,
    ) = if winner.class == 1 {
        (
            "Cloudflare WARP".to_string(),
            "WARP · WG".to_string(),
            String::new(),
            None,
            true,
            0usize,
            true,
        )
    } else {
        let node_idx = winner.node_index.unwrap_or(0);
        let node = &resolved_nodes[node_idx];
        (
            node.display_name.clone(),
            crate::config_builder::protocol_label(&node.protocol).to_string(),
            node.exit_ip.clone(),
            node.display_name.split(" · ").nth(1).map(str::to_string),
            false,
            node_idx,
            false,
        )
    };
    let _ = std::fs::remove_file(&config_path);
    Ok(Session {
        child,
        log_path,
        mixed_port,
        clash_port,
        clash_secret,
        mode: requested_mode,
        transport,
        protocol_label,
        location_label,
        exit_ip,
        exit_country: String::new(),
        exit_city,
        warp_active,
        started_at: crate::unix_now(),
        proxy_backup: None,
        kill_switch: false,
        previous_totals: None,
        status_note: None,
        group: Some(GroupSession {
            nodes: resolved_nodes.clone(),
            current_index,
            heal_ports: built.heal_ports.clone(),
            warp_current,
        }),
        stealth: true,
    })
}

struct TunnelFailure {
    code: &'static str,
    message: String,
    fatal: bool,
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
/// Probe timeouts only: a cold first handshake or a busy link must not exile a
/// healthy server for half an hour, so rest it briefly.
fn quarantine_for(node_id: &str, seconds: u64) {
    let Ok(store) = crate::runtime::store() else {
        return;
    };
    let until = crate::unix_now().saturating_add(seconds);
    let _ = store.quarantine_nodes(&[node_id.to_string()], until);
}

fn quarantine_server_ip_in(nodes: &[EndpointNode], failed: &EndpointNode, seconds: u64) {
    let mut ids: Vec<String> = nodes
        .iter()
        .filter(|n| {
            (!n.host.is_empty() && n.host == failed.host)
                || (!failed.exit_ip.is_empty() && n.exit_ip == failed.exit_ip)
                || n.id == failed.id
        })
        .map(|n| n.id.clone())
        .collect();
    if ids.is_empty() {
        ids.push(failed.id.clone());
    }
    if let Ok(store) = crate::runtime::store() {
        let until = crate::unix_now().saturating_add(seconds);
        let _ = store.quarantine_nodes(&ids, until);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TunFallback {
    Primary,
    Compatible,
}

impl TunFallback {
    fn stack(self) -> Option<String> {
        match self {
            Self::Primary => Some("system".into()),
            Self::Compatible => Some("gvisor".into()),
        }
    }

    fn mtu(self) -> Option<u16> {
        match self {
            Self::Primary => Some(1400),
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
) -> Result<Session, TunnelFailure> {
    let node = match node {
        Some(node) => Some(crate::preresolve::resolve_node(&node).await),
        None => None,
    };
    let fallback_capable = transport == TransportMode::Tun && cfg!(windows);
    match attempt_variant(
        mode,
        transport,
        node.clone(),
        warp,
        engine,
        runtime,
        TunFallback::Primary,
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
        stealth: true,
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

    let shot = match tokio::time::timeout(
        crate::watchdog::SINGLE_SHOT_TOTAL_BUDGET + Duration::from_millis(400),
        crate::watchdog::verify_proxy_single_shot(
            mixed_port,
            crate::watchdog::SINGLE_SHOT_CONNECT_BUDGET,
            crate::watchdog::SINGLE_SHOT_TOTAL_BUDGET,
        ),
    )
    .await
    {
        Ok(Ok(shot)) if shot.bytes >= crate::watchdog::PROBE_MIN_BYTES => shot,
        Ok(Ok(shot)) => {
            let _ = stop_child(&mut child).await;
            let _ = std::fs::remove_file(&config_path);
            let _ = std::fs::remove_file(&log_path);
            return Err(TunnelFailure::new(
                "stalled_after_16kb",
                format!(
                    "stalled_after_16kb: single-shot received {} of {} bytes",
                    shot.bytes,
                    crate::watchdog::PROBE_MIN_BYTES
                ),
            ));
        }
        Ok(Err(error)) => {
            let message = format!("{error:#}");
            let _ = stop_child(&mut child).await;
            let detail = engine_log_tail(&log_path);
            let _ = std::fs::remove_file(&config_path);
            let _ = std::fs::remove_file(&log_path);
            let code = if message.contains("stalled_after_16kb") {
                "stalled_after_16kb"
            } else {
                "browser_probe"
            };
            return Err(TunnelFailure::new(code, format!("{message}. {detail}")));
        }
        Err(_) => {
            let _ = stop_child(&mut child).await;
            let detail = engine_log_tail(&log_path);
            let _ = std::fs::remove_file(&config_path);
            let _ = std::fs::remove_file(&log_path);
            return Err(TunnelFailure::new(
                "browser_probe",
                format!("single-shot readiness exceeded its budget. {detail}"),
            ));
        }
    };

    let location = match (&build_spec.node, mode) {
        (Some(node), _) => node.display_name.clone(),
        (None, TunnelMode::Warp) => "Cloudflare WARP".to_string(),
        _ => String::new(),
    };
    let exit_ip_initial = match (&build_spec.node, mode) {
        (Some(node), _) => node.exit_ip.clone(),
        _ => String::new(),
    };
    let warp_initial = mode == TunnelMode::Warp;
    let _ = shot;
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
        exit_ip: exit_ip_initial,
        exit_country: String::new(),
        exit_city,
        warp_active: warp_initial,
        started_at: crate::unix_now(),
        proxy_backup: None,
        kill_switch: false,
        previous_totals: None,
        status_note: None,
        group: None,
        stealth: true,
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
    heal_ports: Vec<(String, u16)>,
    warp_current: bool,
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
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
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
    let bypass = RegionalBypass::parse(&preferences.regional_bypass)
        .unwrap_or(RegionalBypass::Off)
        .resolve();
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
    let (clash_port, clash_secret, mixed_port, nodes, current_index, heal_ports, warp_current) = {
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
            group.heal_ports.clone(),
            group.warp_current,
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
    if !warp_current {
        if let Some(failed) = nodes.get(current_index) {
            quarantine_server_ip_in(&nodes, failed, crate::watchdog::QUARANTINE_SECS);
            local_quarantined.insert(failed.id.clone());
            for peer in &nodes {
                if (!failed.host.is_empty() && peer.host == failed.host)
                    || (!failed.exit_ip.is_empty() && peer.exit_ip == failed.exit_ip)
                {
                    local_quarantined.insert(peer.id.clone());
                }
            }
        }
    }
    let mut candidate_indices: Vec<usize> = Vec::new();
    let mut seen_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
    let candidate_count = nodes.len().max(1);
    for offset in 0..nodes.len() {
        let idx = if warp_current {
            offset
        } else {
            (current_index + offset + 1) % candidate_count
        };
        let Some(node) = nodes.get(idx) else {
            continue;
        };
        if local_quarantined.contains(&node.id) {
            continue;
        }
        let key = if !node.exit_ip.is_empty() {
            node.exit_ip.clone()
        } else if !node.host.is_empty() {
            node.host.clone()
        } else {
            node.id.clone()
        };
        if !seen_keys.insert(key) {
            continue;
        }
        candidate_indices.push(idx);
        if candidate_indices.len() >= 5 {
            break;
        }
    }

    let parallel_picks: Vec<(usize, u16)> = candidate_indices
        .iter()
        .filter_map(|idx| {
            let tag = format!("node-{idx}");
            heal_ports
                .iter()
                .find(|(port_tag, _)| port_tag == &tag)
                .map(|(_, port)| (*idx, *port))
        })
        .take(4)
        .collect();

    if !parallel_picks.is_empty() {
        let mut set = tokio::task::JoinSet::new();
        for (idx, port) in &parallel_picks {
            let idx = *idx;
            let port = *port;
            set.spawn(async move {
                let result =
                    crate::watchdog::verify_proxy_liveness(port, Duration::from_millis(1_900))
                        .await;
                (idx, result)
            });
        }
        let deadline = tokio::time::Instant::now() + Duration::from_millis(1_900);
        let mut winner: Option<(usize, crate::watchdog::WatchdogProbe)> = None;
        while let Ok(Some(joined)) = tokio::time::timeout_at(deadline, set.join_next()).await {
            let Ok((idx, result)) = joined else {
                continue;
            };
            match result {
                Ok(probe) if probe.bytes >= crate::watchdog::PROBE_MIN_BYTES => {
                    winner = Some((idx, probe));
                    break;
                }
                Ok(_) => {}
                Err(error) => {
                    if let Some(failed) = nodes.get(idx) {
                        if format!("{error:#}").contains("stalled_after_16kb") {
                            quarantine_server_ip_in(
                                &nodes,
                                failed,
                                crate::watchdog::QUARANTINE_SECS,
                            );
                            quarantine_for(&failed.id, crate::watchdog::QUARANTINE_SECS);
                        }
                    }
                }
            }
        }
        set.abort_all();
        let failed_note = || async {
            let mut slot = session_mutex().lock().await;
            if let Some(current) = slot.as_mut() {
                current.status_note = Some("Connection stalled · check your network".into());
            }
        };
        let Some((next_index, probe)) = winner else {
            failed_note().await;
            return false;
        };
        if WATCHDOG_GEN.load(Ordering::SeqCst) != generation {
            return false;
        }
        let tag = format!("node-{next_index}");
        if clash.select("active", &tag).await.is_err() {
            if let Some(failed) = nodes.get(next_index) {
                quarantine_for(&failed.id, crate::watchdog::QUARANTINE_SECS);
            }
            failed_note().await;
            return false;
        }
        let mut slot = session_mutex().lock().await;
        if let Some(current) = slot.as_mut() {
            if let Some(next) = nodes.get(next_index) {
                current.location_label = next.display_name.clone();
                current.exit_ip = next.exit_ip.clone();
                current.protocol_label =
                    crate::config_builder::protocol_label(&next.protocol).to_string();
                if let Some(group) = current.group.as_mut() {
                    group.current_index = next_index;
                    group.warp_current = false;
                }
                current.status_note = Some(format!(
                    "Re-routed to {} ({} B verified · {} ms heal probe)",
                    next.display_name, probe.bytes, probe.latency_ms
                ));
            }
        }
        return true;
    }

    for next_index in candidate_indices.into_iter().take(2) {
        let tag = format!("node-{next_index}");
        let Some(next) = nodes.get(next_index) else {
            continue;
        };
        if clash.select("active", &tag).await.is_err() {
            continue;
        }
        if crate::watchdog::verify_proxy_liveness(mixed_port, Duration::from_millis(1_200))
            .await
            .is_err()
        {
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
                group.warp_current = false;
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

pub async fn qa_auto_heal_once() -> serde_json::Value {
    let before = {
        let slot = session_mutex().lock().await;
        slot.as_ref().and_then(|s| {
            s.group.as_ref().map(|g| {
                (
                    g.current_index,
                    s.exit_ip.clone(),
                    s.location_label.clone(),
                    WATCHDOG_GEN.load(Ordering::SeqCst),
                )
            })
        })
    };
    let Some((before_idx, before_exit, before_label, generation)) = before else {
        return serde_json::json!({"healed": false, "under_3s": false, "error": "no active group session"});
    };
    let started = Instant::now();
    let healed = run_auto_heal(generation).await;
    let hot_swap_ms = started.elapsed().as_millis();
    let after = {
        let slot = session_mutex().lock().await;
        slot.as_ref().and_then(|s| {
            s.group
                .as_ref()
                .map(|g| (g.current_index, s.exit_ip.clone(), s.location_label.clone()))
        })
    };
    let (after_idx, after_exit, after_label) =
        after.unwrap_or((before_idx, before_exit.clone(), before_label.clone()));
    let changed = after_idx != before_idx || after_exit != before_exit;
    let status = status().await;
    let mixed_port = status.mixed_port.unwrap_or(0);
    let mut post_bytes = 0usize;
    let mut post_ok = false;
    if healed && mixed_port != 0 {
        if let Ok(probe) =
            crate::watchdog::verify_proxy_liveness(mixed_port, crate::watchdog::PROBE_BUDGET).await
        {
            post_bytes = probe.bytes;
            post_ok = probe.bytes >= crate::watchdog::PROBE_MIN_BYTES;
        }
    }
    serde_json::json!({
        "healed": healed,
        "hot_swap_ms": hot_swap_ms,
        "under_3s": healed && hot_swap_ms < 3_000,
        "changed_target": changed,
        "before_index": before_idx,
        "after_index": after_idx,
        "before_location": before_label,
        "after_location": after_label,
        "before_exit_ip": before_exit,
        "after_exit_ip": after_exit,
        "phase": status.phase,
        "mixed_port": mixed_port,
        "post_heal_payload_bytes": post_bytes,
        "post_heal_64kib_ok": post_ok,
    })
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
        crate::crypto::ensure_provider();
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

#[cfg(test)]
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
