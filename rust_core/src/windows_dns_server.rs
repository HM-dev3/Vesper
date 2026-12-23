use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::watch;

use dns_core::{DnsEngine, NoopProtector};

use crate::models::{
    DnsConnectOptions, DnsLiveQuery, DnsLiveSnapshot, DnsRuntimeStatus, DnsWindowsGamingStatus,
};
use crate::windows_dns::AdapterDnsSnapshot;
use crate::windows_recovery::{self, DnsJournal};

const FALLBACK_LISTEN: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 2);

struct RunningServer {
    stop: watch::Sender<bool>,
    join: Option<std::thread::JoinHandle<()>>,
    engine: Arc<DnsEngine>,
    runtime: tokio::runtime::Handle,
    bind_address: String,
    adapters: Vec<AdapterDnsSnapshot>,
    system_dns: bool,
    started_at: u64,
}

static SERVER: OnceLock<Mutex<Option<RunningServer>>> = OnceLock::new();
static GAMING_PIN: OnceLock<Mutex<Option<(Instant, dns_core::upstream::Target, f64)>>> =
    OnceLock::new();

fn server_cell() -> &'static Mutex<Option<RunningServer>> {
    SERVER.get_or_init(|| Mutex::new(None))
}

fn gaming_pin() -> &'static Mutex<Option<(Instant, dns_core::upstream::Target, f64)>> {
    GAMING_PIN.get_or_init(|| Mutex::new(None))
}

pub fn test_port() -> Option<u16> {
    std::env::var("VESPER_DNS_TEST_PORT")
        .ok()
        .and_then(|value| value.trim().parse::<u16>().ok())
        .filter(|value| *value > 0)
}

pub fn is_active() -> bool {
    server_cell()
        .lock()
        .map(|cell| cell.is_some())
        .unwrap_or(false)
}

pub fn connect(options: DnsConnectOptions, data_dir: &Path) -> Result<DnsRuntimeStatus> {
    if is_active() {
        disconnect()?;
    }
    let (config, _, _) = crate::dns_shield::engine_config(&options)?;
    let engine = DnsEngine::new(config, Arc::new(NoopProtector))
        .context("building the DNS shield engine")?;
    let port_override = test_port();
    let system_dns = port_override.is_none();
    if system_dns && !crate::engine::is_elevated() {
        bail!("system-wide DNS Shield needs Administrator elevation to switch adapter DNS");
    }
    let adapters = if system_dns {
        let snapshot = crate::windows_dns::snapshot_active_adapters()?;
        if snapshot.is_empty() {
            bail!("no active network adapters were found for DNS Shield");
        }
        snapshot
    } else {
        Vec::new()
    };
    let port = port_override.unwrap_or(53);
    let (stop, join, runtime_handle, bind_address, bind_v6) = spawn_engine(engine.clone(), port)?;
    if system_dns {
        let journaled = windows_recovery::update(data_dir, |state| {
            state.dns = Some(DnsJournal {
                adapters: adapters.clone(),
                bind_v6,
            });
        });
        if let Err(error) = journaled {
            stop_engine(stop, Some(join));
            return Err(error.context("writing the DNS recovery journal"));
        }
        let primary_v4: Ipv4Addr = bind_address
            .split(':')
            .next()
            .and_then(|raw| raw.parse().ok())
            .unwrap_or(Ipv4Addr::LOCALHOST);
        let secondary_v4 = if primary_v4 == Ipv4Addr::LOCALHOST {
            Ipv4Addr::new(127, 0, 0, 2)
        } else {
            Ipv4Addr::LOCALHOST
        };
        if let Err(error) =
            crate::windows_dns::apply_loopback(&adapters, bind_v6, primary_v4, secondary_v4)
        {
            stop_engine(stop, Some(join));
            let _ = crate::windows_dns::restore_adapters(&adapters);
            let _ = windows_recovery::finish_dns(data_dir);
            return Err(error);
        }
        if let Err(error) = verify_system_canary(&engine) {
            let _ = crate::windows_dns::restore_adapters(&adapters);
            stop_engine(stop, Some(join));
            let _ = windows_recovery::finish_dns(data_dir);
            return Err(
                error.context("Windows resolver verification failed; adapter DNS was rolled back")
            );
        }
    }
    let mut cell = server_cell()
        .lock()
        .map_err(|_| anyhow!("DNS shield lock poisoned"))?;
    *cell = Some(RunningServer {
        stop,
        join: Some(join),
        engine,
        runtime: runtime_handle,
        bind_address,
        adapters,
        system_dns,
        started_at: crate::unix_now(),
    });
    drop(cell);
    Ok(status())
}

pub fn disconnect() -> Result<()> {
    let _ = crate::windows_wlan::disengage();
    let mut warnings = Vec::new();
    if let Some(mut server) = take_server() {
        let _ = server.engine.disable_gaming();
        let _ = server.stop.send(true);
        if let Some(join) = server.join.take() {
            let _ = join.join();
        }
        if server.system_dns {
            if let Err(error) = crate::windows_dns::restore_adapters(&server.adapters) {
                warnings.push(format!("adapter DNS restore: {error:#}"));
            }
        }
    }
    let data_dir = crate::runtime::data_dir()?;
    if warnings.is_empty() {
        let _ = windows_recovery::finish_dns(&data_dir);
        Ok(())
    } else {
        bail!("{}", warnings.join("; "))
    }
}

pub fn status() -> DnsRuntimeStatus {
    let Ok(cell) = server_cell().lock() else {
        return disconnected_status("DNS shield lock is unavailable", Some("lock_poisoned"));
    };
    let Some(server) = cell.as_ref() else {
        return disconnected_status("", None);
    };
    let snapshot = server.engine.telemetry().snapshot(u64::MAX, 1);
    let gaming = server.engine.gaming_status();
    let wlan = crate::windows_wlan::status();
    DnsRuntimeStatus {
        phase: "connected".into(),
        message: format!(
            "Listening on {} · {} adapter{}",
            server.bind_address,
            server.adapters.len(),
            if server.adapters.len() == 1 { "" } else { "s" }
        ),
        bind_address: server.bind_address.clone(),
        elevated: crate::engine::is_elevated(),
        system_dns: server.system_dns,
        adapters: server.adapters.len() as u32,
        resolver_id: snapshot.resolver_id.clone(),
        resolver_label: snapshot.resolver_label.clone(),
        transport: snapshot.transport.clone(),
        upstream_name: snapshot.upstream_name.clone(),
        queries: snapshot.queries,
        blocked: snapshot.blocked,
        cache_hits: snapshot.cache_hits,
        cache_samples: snapshot.cached_samples,
        avg_cached_latency_us: snapshot.avg_cached_latency_us,
        gaming_enabled: gaming.enabled,
        gaming_resolver: gaming.pinned_resolver,
        gaming_jitter_ms: gaming.jitter_ms,
        gaming_prewarmed: gaming.prewarmed_domains,
        gaming_cache_hit_us: gaming.cache_hit_us,
        wifi_optimized: wlan.active
            && wlan.media_streaming == Some(true)
            && wlan.background_scan == Some(false),
        wifi_adapter: wlan.adapter,
        ethernet_direct: wlan.ethernet_only,
        wlan_message: Some(wlan.message),
        media_streaming: wlan.media_streaming,
        background_scan: wlan.background_scan,
        started_at: Some(server.started_at),
        ..DnsRuntimeStatus::default()
    }
}

pub fn live_snapshot(since_seq: u64, limit: u32) -> DnsLiveSnapshot {
    let Ok(cell) = server_cell().lock() else {
        return DnsLiveSnapshot::default();
    };
    let Some(server) = cell.as_ref() else {
        return DnsLiveSnapshot::default();
    };
    let snapshot = server
        .engine
        .telemetry()
        .snapshot(since_seq, limit.clamp(1, 500) as usize);
    let gaming = server.engine.gaming_status();
    DnsLiveSnapshot {
        seq: snapshot.seq,
        queries: snapshot.queries,
        blocked: snapshot.blocked,
        cache_hits: snapshot.cache_hits,
        cache_misses: snapshot.cache_misses,
        forwarded: snapshot.forwarded,
        errors: snapshot.errors,
        avg_cached_latency_us: snapshot.avg_cached_latency_us,
        gaming_enabled: gaming.enabled,
        gaming_resolver: gaming.pinned_resolver,
        gaming_jitter_ms: gaming.jitter_ms,
        gaming_prewarmed: gaming.prewarmed_domains,
        gaming_cache_hit_us: gaming.cache_hit_us,
        events: snapshot
            .events
            .into_iter()
            .map(|event| DnsLiveQuery {
                seq: event.seq,
                domain: event.domain,
                qtype: event.qtype,
                decision: event.decision,
                latency_us: event.latency_us,
                protocol: event.protocol,
                upstream_name: event.upstream_name,
                timestamp_ms: event.timestamp_ms,
            })
            .collect(),
    }
}

pub async fn toggle_gaming() -> Result<DnsWindowsGamingStatus> {
    let engine = {
        let cell = server_cell()
            .lock()
            .map_err(|_| anyhow!("DNS shield lock poisoned"))?;
        cell.as_ref()
            .map(|server| server.engine.clone())
            .context("DNS Shield is not running")?
    };
    if engine.gaming_status().enabled {
        let status = engine.disable_gaming()?;
        let _ = crate::windows_wlan::disengage();
        return Ok(gaming_status(status));
    }
    let cached = gaming_pin()
        .lock()
        .ok()
        .and_then(|pin| pin.as_ref().cloned())
        .filter(|(at, _, _)| at.elapsed() < Duration::from_secs(300));
    let from_cache = cached.is_some();
    let (target, jitter_ms) = match cached {
        Some((_, target, jitter)) => (target, jitter),
        None => (
            dns_core::upstream::Target::from_id("google-ecs", None)
                .or_else(|| dns_core::upstream::Target::from_id("cloudflare-fast", None))
                .context("the default Gaming Mode resolver is unavailable")?,
            0.0,
        ),
    };
    engine
        .enable_gaming_fast(target, jitter_ms)
        .await
        .context("engaging Gaming Mode")?;
    let _ = crate::windows_wlan::engage();
    let upgrade_engine = engine.clone();
    tokio::spawn(async move {
        let Ok((winner, winner_jitter)) = race_gaming_resolver().await else {
            return;
        };
        let current = upgrade_engine.gaming_status();
        if !current.enabled {
            return;
        }
        let improvement =
            !from_cache || winner_jitter + 1.5 < current.jitter_ms || current.jitter_ms == 0.0;
        if improvement && (current.pinned_resolver != winner.label || current.jitter_ms == 0.0) {
            let _ = upgrade_engine.retarget_gaming(winner.clone(), winner_jitter);
            if let Ok(mut pin) = gaming_pin().lock() {
                *pin = Some((Instant::now(), winner, winner_jitter));
            }
        }
    });
    Ok(gaming_status(engine.gaming_status()))
}

async fn race_gaming_resolver() -> Result<(dns_core::upstream::Target, f64)> {
    let ids: Vec<String> = dns_core::presets::GAMING_PRESET_IDS
        .iter()
        .map(|id| (*id).to_string())
        .collect();
    let results = dns_core::race(dns_core::RaceOptions {
        preset_ids: ids,
        direct_resolver: None,
        samples: 5,
    })
    .await
    .context("racing DNS resolvers for Gaming Mode")?;
    let candidates: Vec<dns_core::gaming::GamingCandidate> = results
        .iter()
        .map(|result| dns_core::gaming::GamingCandidate {
            ecs: dns_core::presets::is_ecs(&result.preset_id),
            rtt_ms: result.median_ms,
            jitter_ms: result.jitter_ms,
            loss_pct: if result.successes > 0 {
                result.loss_pct
            } else {
                100.0
            },
        })
        .collect();
    let best = dns_core::gaming::rank_gaming(&candidates)
        .and_then(|index| results.get(index))
        .context("no DNS resolver answered the Gaming Mode race")?;
    let target = dns_core::upstream::Target::from_id(&best.preset_id, None)
        .context("the winning DNS preset disappeared")?;
    Ok((target, best.jitter_ms))
}

pub fn set_gaming_screen(screen_on: bool) -> bool {
    let Ok(cell) = server_cell().lock() else {
        return false;
    };
    let Some(server) = cell.as_ref() else {
        return false;
    };
    let _guard = server.runtime.enter();
    server.engine.set_gaming_screen(screen_on);
    server.engine.gaming_status().enabled
}

pub fn reload_filter() -> Result<()> {
    let engine = {
        let cell = server_cell()
            .lock()
            .map_err(|_| anyhow!("DNS shield lock poisoned"))?;
        cell.as_ref().map(|server| server.engine.clone())
    };
    let Some(engine) = engine else {
        return Ok(());
    };
    let directory = crate::runtime::data_dir()?;
    let path = directory.join("filters").join("filter_active.vft");
    if path.is_file() {
        engine.reload_filter(&path)?;
    }
    Ok(())
}

pub fn apply_override(domain: &str, allow: bool) -> Result<()> {
    let engine = {
        let cell = server_cell()
            .lock()
            .map_err(|_| anyhow!("DNS shield lock poisoned"))?;
        cell.as_ref().map(|server| server.engine.clone())
    };
    if let Some(engine) = engine {
        engine.apply_override(domain, allow)?;
        crate::windows_dns::flush_cache();
    }
    Ok(())
}

pub fn remove_override(domain: &str) -> Result<()> {
    let engine = {
        let cell = server_cell()
            .lock()
            .map_err(|_| anyhow!("DNS shield lock poisoned"))?;
        cell.as_ref().map(|server| server.engine.clone())
    };
    if let Some(engine) = engine {
        engine.remove_override(domain)?;
        crate::windows_dns::flush_cache();
    }
    Ok(())
}

pub fn clear_runtime_overrides() -> Result<()> {
    let engine = {
        let cell = server_cell()
            .lock()
            .map_err(|_| anyhow!("DNS shield lock poisoned"))?;
        cell.as_ref().map(|server| server.engine.clone())
    };
    if let Some(engine) = engine {
        engine.clear_overrides()?;
        crate::windows_dns::flush_cache();
    }
    Ok(())
}

fn verify_system_canary(engine: &Arc<DnsEngine>) -> Result<()> {
    let script = format!(
        "(Resolve-DnsName {} -Type A -DnsOnly -ErrorAction Stop).IPAddress",
        dns_core::HEALTHCHECK_DOMAIN
    );
    let mut last_error = String::new();
    for _ in 0..4 {
        match crate::windows_shell::powershell(&script, Duration::from_secs(15)) {
            Ok(output) => {
                if output.contains("127.0.0.1") {
                    let snapshot = engine.telemetry().snapshot(0, 500);
                    if snapshot.events.iter().any(|event| {
                        event
                            .domain
                            .eq_ignore_ascii_case(dns_core::HEALTHCHECK_DOMAIN)
                    }) {
                        return Ok(());
                    }
                    last_error = "Windows resolved the canary but Vesper never received it".into();
                } else if output.trim().is_empty() {
                    last_error = "Windows returned no canary answer".into();
                } else {
                    last_error = format!("Windows canary answer was {}", output.trim());
                }
            }
            Err(error) => last_error = format!("{error:#}"),
        }
        std::thread::sleep(Duration::from_millis(400));
    }
    bail!(
        "the Windows resolver did not answer through Vesper ({}). Check Windows DoH enforcement or adapter permissions",
        last_error
    )
}

fn gaming_status(status: dns_core::gaming::GamingStatus) -> DnsWindowsGamingStatus {
    let wlan = crate::windows_wlan::status();
    DnsWindowsGamingStatus {
        enabled: status.enabled,
        pinned_resolver: status.pinned_resolver,
        jitter_ms: status.jitter_ms,
        prewarmed_domains: status.prewarmed_domains,
        cache_hit_us: status.cache_hit_us,
        wifi_optimized: wlan.active
            && wlan.media_streaming == Some(true)
            && wlan.background_scan == Some(false),
        wifi_adapter: wlan.adapter,
        ethernet_direct: wlan.ethernet_only,
        wlan_message: Some(wlan.message),
        media_streaming: wlan.media_streaming,
        background_scan: wlan.background_scan,
    }
}

fn take_server() -> Option<RunningServer> {
    server_cell().lock().ok().and_then(|mut cell| cell.take())
}

fn stop_engine(stop: watch::Sender<bool>, join: Option<std::thread::JoinHandle<()>>) {
    let _ = stop.send(true);
    if let Some(join) = join {
        let _ = join.join();
    }
}

fn disconnected_status(message: &str, error: Option<&str>) -> DnsRuntimeStatus {
    DnsRuntimeStatus {
        phase: "disconnected".into(),
        message: message.to_string(),
        elevated: crate::engine::is_elevated(),
        error_code: error.map(str::to_string),
        ..DnsRuntimeStatus::default()
    }
}

fn spawn_engine(
    engine: Arc<DnsEngine>,
    port: u16,
) -> Result<(
    watch::Sender<bool>,
    std::thread::JoinHandle<()>,
    tokio::runtime::Handle,
    String,
    bool,
)> {
    let (ready_tx, ready_rx) =
        mpsc::channel::<Result<(tokio::runtime::Handle, String, bool), String>>();
    let (stop_tx, stop_rx) = watch::channel(false);
    let join = std::thread::Builder::new()
        .name("vesper-dns".into())
        .spawn(move || {
            unsafe {
                use windows_sys::Win32::System::Threading::{
                    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
                };
                SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
            }
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = ready_tx.send(Err(format!("{error:#}")));
                    return;
                }
            };
            let handle = runtime.handle().clone();
            runtime.block_on(async move {
                match bind_listeners(port).await {
                    Ok(bound) => {
                        let label = bound.label.clone();
                        let v6 = bound.v6_udp.is_some();
                        let _ = ready_tx.send(Ok((handle, label, v6)));
                        serve(engine, bound, stop_rx).await;
                    }
                    Err(error) => {
                        let _ = ready_tx.send(Err(format!("{error:#}")));
                    }
                }
            });
        })
        .context("spawning the DNS shield thread")?;
    match ready_rx.recv_timeout(Duration::from_secs(10)) {
        Ok(Ok((handle, label, v6))) => Ok((stop_tx, join, handle, label, v6)),
        Ok(Err(error)) => {
            let _ = join.join();
            bail!("{error}");
        }
        Err(error) => {
            let _ = stop_tx.send(true);
            let _ = join.join();
            bail!("the DNS shield did not bind in time: {error}");
        }
    }
}

struct BoundSockets {
    label: String,
    v4_udp: UdpSocket,
    v4_tcp: TcpListener,
    v6_udp: Option<UdpSocket>,
    v6_tcp: Option<TcpListener>,
}

async fn bind_listeners(port: u16) -> Result<BoundSockets> {
    let primary = Ipv4Addr::LOCALHOST;
    let (v4_udp, v4_tcp, label) = match bind_v4(primary, port).await {
        Ok((udp, tcp)) => (udp, tcp, format!("{primary}:{port}")),
        Err(primary_error) => {
            let (udp, tcp) = bind_v4(FALLBACK_LISTEN, port).await.with_context(|| {
                format!("127.0.0.1:{port} and 127.0.0.2:{port} are unavailable: {primary_error:#}")
            })?;
            (udp, tcp, format!("{FALLBACK_LISTEN}:{port}"))
        }
    };
    let v6 = if port == 53 {
        bind_v6(port).await.ok()
    } else {
        None
    };
    let (v6_udp, v6_tcp) = match v6 {
        Some((udp, tcp)) => (Some(udp), Some(tcp)),
        None => (None, None),
    };
    Ok(BoundSockets {
        label,
        v4_udp,
        v4_tcp,
        v6_udp,
        v6_tcp,
    })
}

async fn bind_v4(addr: Ipv4Addr, port: u16) -> Result<(UdpSocket, TcpListener)> {
    let udp = UdpSocket::bind((addr, port))
        .await
        .with_context(|| format!("binding UDP {addr}:{port}{}", owner_hint(port)))?;
    dns_core::udp_win::harden_udp(&udp);
    let tcp = TcpListener::bind((addr, port))
        .await
        .with_context(|| format!("binding TCP {addr}:{port}{}", owner_hint(port)))?;
    Ok((udp, tcp))
}

async fn bind_v6(port: u16) -> Result<(UdpSocket, TcpListener)> {
    let udp = UdpSocket::bind(("::1", port))
        .await
        .with_context(|| format!("binding UDP [::1]:{port}{}", owner_hint(port)))?;
    dns_core::udp_win::harden_udp(&udp);
    let tcp = TcpListener::bind(("::1", port))
        .await
        .with_context(|| format!("binding TCP [::1]:{port}{}", owner_hint(port)))?;
    Ok((udp, tcp))
}

fn owner_hint(port: u16) -> String {
    let script = format!(
        "$p = (Get-NetUDPEndpoint -LocalPort {port} -ErrorAction SilentlyContinue | Select-Object -First 1).OwningProcess; if ($p) {{ $name = (Get-Process -Id $p -ErrorAction SilentlyContinue).ProcessName; \" (held by $name pid $p)\" }}"
    );
    match crate::windows_shell::powershell(&script, Duration::from_secs(8)) {
        Ok(value) if !value.trim().is_empty() => value.trim().to_string(),
        _ => String::new(),
    }
}

async fn serve(engine: Arc<DnsEngine>, bound: BoundSockets, stop: watch::Receiver<bool>) {
    match (bound.v6_udp, bound.v6_tcp) {
        (Some(v6_udp), Some(v6_tcp)) => {
            tokio::join!(
                serve_pair(engine.clone(), bound.v4_udp, bound.v4_tcp, stop.clone()),
                serve_pair(engine, v6_udp, v6_tcp, stop),
            );
        }
        _ => {
            serve_pair(engine, bound.v4_udp, bound.v4_tcp, stop).await;
        }
    }
}

async fn serve_pair(
    engine: Arc<DnsEngine>,
    udp: UdpSocket,
    tcp: TcpListener,
    mut stop: watch::Receiver<bool>,
) {
    let udp = Arc::new(udp);
    let mut buffer = vec![0u8; 65_535];
    loop {
        tokio::select! {
            changed = stop.changed() => {
                if changed.is_err() || *stop.borrow() {
                    break;
                }
            }
            received = udp.recv_from(&mut buffer) => {
                match received {
                    Ok((size, peer)) => {
                        let query = buffer[..size].to_vec();
                        let engine = engine.clone();
                        let socket = udp.clone();
                        tokio::spawn(async move {
                            let answer = engine.handle_query(&query).await;
                            let _ = socket.send_to(&answer, peer).await;
                        });
                    }
                    Err(_) => {
                        if *stop.borrow() {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                }
            }
            accepted = tcp.accept() => {
                match accepted {
                    Ok((stream, _)) => {
                        let engine = engine.clone();
                        tokio::spawn(async move {
                            let _ = handle_tcp(stream, engine).await;
                        });
                    }
                    Err(_) => {
                        if *stop.borrow() {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                }
            }
        }
    }
}

async fn handle_tcp(mut stream: TcpStream, engine: Arc<DnsEngine>) -> Result<()> {
    let _ = stream.set_nodelay(true);
    loop {
        let mut length = [0u8; 2];
        if tokio::time::timeout(Duration::from_secs(10), stream.read_exact(&mut length))
            .await
            .is_err()
        {
            return Ok(());
        }
        let size = u16::from_be_bytes(length) as usize;
        if size == 0 {
            return Ok(());
        }
        let mut query = vec![0u8; size];
        tokio::time::timeout(Duration::from_secs(10), stream.read_exact(&mut query))
            .await
            .map_err(|_| anyhow!("DNS TCP read timed out"))??;
        let answer = engine.handle_query(&query).await;
        let send_len = answer.len().min(u16::MAX as usize);
        stream.write_all(&(send_len as u16).to_be_bytes()).await?;
        stream.write_all(&answer[..send_len]).await?;
        stream.flush().await?;
    }
}
