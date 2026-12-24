use std::collections::HashSet;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::clash::ClashApiClient;
use crate::config_builder::{
    build, build_group, BuildSpec, InboundProfile, RegionalBypass, TransportMode, TunnelMode,
};
use crate::manifest::{EndpointNode, ProtocolKind};
use crate::watchdog;

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .ok()
        .and_then(|l| l.local_addr().ok())
        .map(|a| a.port())
        .unwrap_or(0)
}

fn base_spec(
    node: Option<EndpointNode>,
    stealth: bool,
    mixed_port: u16,
    clash_port: u16,
) -> BuildSpec {
    BuildSpec {
        mode: TunnelMode::Global,
        transport: TransportMode::Proxy,
        profile: InboundProfile::Desktop,
        node,
        warp: None,
        mixed_port,
        clash_port,
        clash_secret: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".into(),
        masque_capable: false,
        adblock_rule_set: None,
        quic_compatibility: false,
        direct_processes: Vec::new(),
        tun_stack: None,
        tun_mtu: None,
        stealth,
        regional_bypass: RegionalBypass::Off,
        regional_rule_set: None,
        blocked_packages: Vec::new(),
        blocked_processes: Vec::new(),
    }
}

fn engine_path() -> anyhow::Result<std::path::PathBuf> {
    crate::engine::engine_binary_path()
}

async fn spawn_engine(
    config: &Value,
    tag_prefix: &str,
) -> anyhow::Result<(
    tokio::process::Child,
    std::path::PathBuf,
    std::path::PathBuf,
)> {
    let engine = engine_path()?;
    let dir = std::env::temp_dir().join(format!(
        "{tag_prefix}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir)?;
    let cfg_path = dir.join("config.json");
    let log_path = dir.join("engine.log");
    std::fs::write(&cfg_path, serde_json::to_vec_pretty(config)?)?;

    let mut check = tokio::process::Command::new(&engine);
    check.arg("check").arg("-c").arg(&cfg_path);
    #[cfg(windows)]
    check.creation_flags(0x0800_0000);
    let check_out = check.output().await?;
    if !check_out.status.success() {
        let stderr = String::from_utf8_lossy(&check_out.stderr).to_string();
        let _ = std::fs::remove_dir_all(&dir);
        anyhow::bail!("sing-box check failed: {stderr}");
    }

    let log_file = std::fs::File::create(&log_path)?;
    let mut command = tokio::process::Command::new(&engine);
    command
        .arg("run")
        .arg("-c")
        .arg(&cfg_path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::from(log_file))
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let child = command.spawn()?;
    Ok((child, cfg_path, dir))
}

async fn stop_engine(child: &mut tokio::process::Child, dir: &std::path::Path) {
    let _ = child.start_kill();
    let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
    let _ = std::fs::remove_dir_all(dir);
}

async fn wait_mixed_ready(port: u16, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if tokio::time::timeout(
            Duration::from_millis(200),
            tokio::net::TcpStream::connect(("127.0.0.1", port)),
        )
        .await
        .is_ok()
        {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

pub async fn prove_stealth_transports(
    nodes: Vec<EndpointNode>,
    max_candidates_per_transport: usize,
) -> Value {
    let mut results = Vec::<Value>::new();
    let groups: [(&str, ProtocolKind, bool); 3] = [
        (
            "VLESS Reality (Vision/Raw TCP)",
            ProtocolKind::VlessReality,
            true,
        ),
        ("Hysteria2", ProtocolKind::Hysteria2, false),
        (
            "VLESS Reality non-raw (gRPC/WS/HTTPUpgrade)",
            ProtocolKind::VlessReality,
            false,
        ),
    ];

    for (label, kind, want_reality_tcp) in groups {
        let mut candidates: Vec<EndpointNode> = nodes
            .iter()
            .filter(|n| {
                if n.protocol != kind || n.config.insecure == Some(true) {
                    return false;
                }
                match (label, want_reality_tcp) {
                    ("VLESS Reality (Vision/Raw TCP)", _) => {
                        n.config.reality_public_key.is_some()
                            && !crate::diversity::has_non_raw_transport(&n.config)
                    }
                    ("VLESS Reality non-raw (gRPC/WS/HTTPUpgrade)", _) => {
                        n.config.reality_public_key.is_some()
                            && crate::diversity::has_non_raw_transport(&n.config)
                    }
                    _ => true,
                }
            })
            .cloned()
            .collect();
        candidates.sort_by(|a, b| {
            crate::diversity::node_is_throttled(a)
                .cmp(&crate::diversity::node_is_throttled(b))
                .then_with(|| {
                    b.quality_score
                        .partial_cmp(&a.quality_score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| a.latency_ms.cmp(&b.latency_ms))
        });
        candidates.truncate(max_candidates_per_transport.max(1));

        let mut chosen: Option<Value> = None;
        let mut attempts: Vec<Value> = Vec::new();
        for (idx, node) in candidates.iter().enumerate() {
            let mixed_port = free_port();
            let mut clash_port = free_port();
            while clash_port == mixed_port {
                clash_port = free_port();
            }
            let spec = base_spec(Some(node.clone()), true, mixed_port, clash_port);
            let built = match build(&spec) {
                Ok(b) => b,
                Err(e) => {
                    attempts.push(json!({"node": node.host, "error": e.to_string()}));
                    continue;
                }
            };
            let (mut child, _, dir) = match spawn_engine(&built.json, "vesper-stealth-proof").await
            {
                Ok(v) => v,
                Err(e) => {
                    attempts.push(json!({"node": node.host, "error": e.to_string()}));
                    continue;
                }
            };
            let started = Instant::now();
            let mut last_error = String::new();
            let mut ok_probe: Option<watchdog::WatchdogProbe> = None;
            let attempt_deadline = started + Duration::from_millis(6_500);
            while Instant::now() < attempt_deadline {
                if let Ok(Some(status)) = child.try_wait() {
                    last_error = format!("sing-box exited early ({status})");
                    break;
                }
                match watchdog::probe_through_proxy(
                    &format!("socks5h://127.0.0.1:{mixed_port}"),
                    watchdog::PROBE_BUDGET,
                )
                .await
                {
                    Ok(probe) if probe.bytes >= 65_536 => {
                        ok_probe = Some(probe);
                        break;
                    }
                    Ok(probe) => {
                        last_error = format!("short payload {} bytes", probe.bytes);
                    }
                    Err(error) => {
                        last_error = error.to_string();
                    }
                }
            }
            let connect_ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
            stop_engine(&mut child, &dir).await;
            if let Some(probe) = ok_probe {
                attempts.push(json!({
                    "node": node.host,
                    "port": node.port,
                    "ok": true,
                    "connect_ms": connect_ms,
                    "payload_bytes": probe.bytes,
                }));
                chosen = Some(json!({
                    "transport_label": label,
                    "ok": true,
                    "attempts_to_success": idx + 1,
                    "connect_ms": connect_ms,
                    "latency_probe_ms": probe.latency_ms,
                    "payload_bytes": probe.bytes,
                    "payload_64kib_passed": probe.bytes >= 65_536,
                    "stealth_fragment_enabled": true,
                    "node": {
                        "host": node.host,
                        "port": node.port,
                        "transport": crate::diversity::node_transport_key(node),
                        "asn_group": diversity_asn(node),
                        "tspu_throttled_asn": crate::diversity::node_is_throttled(node),
                        "exit_ip": node.exit_ip,
                    },
                    "attempts_log": attempts,
                }));
                break;
            } else {
                attempts.push(json!({
                    "node": node.host,
                    "port": node.port,
                    "ok": false,
                    "connect_ms": connect_ms,
                    "error": last_error.chars().take(200).collect::<String>(),
                }));
            }
        }
        results.push(chosen.unwrap_or_else(|| {
            json!({
                "transport_label": label,
                "ok": false,
                "attempts_log": attempts,
            })
        }));
    }

    json!({
        "engine_version": crate::engine::PINNED_ENGINE_VERSION,
        "results": results,
    })
}

fn diversity_asn(node: &EndpointNode) -> String {
    crate::diversity::node_asn_key(node)
}

pub async fn prove_simulated_stall_heal(nodes: Vec<EndpointNode>) -> Value {
    let mut slots = crate::diversity::build_stealth_ladder(&nodes)
        .into_iter()
        .filter(|n| crate::diversity::is_stealth_ladder_candidate(n))
        .collect::<Vec<_>>();
    if slots.len() < 3 {
        slots = nodes
            .iter()
            .filter(|n| crate::diversity::is_stealth_ladder_candidate(n))
            .cloned()
            .collect();
    }
    slots.truncate(8);
    if slots.len() < 3 {
        return json!({"ok": false, "error": "need at least 3 ladder-capable nodes in manifest"});
    }

    let listener = match tokio::net::TcpListener::bind("127.0.0.1:0").await {
        Ok(l) => l,
        Err(e) => return json!({"ok": false, "error": format!("blackhole bind failed: {e}")}),
    };
    let blackhole_port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    let (stop_tx, mut stop_rx) = tokio::sync::oneshot::channel::<()>();
    let accept_task = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut stop_rx => break,
                accepted = listener.accept() => {
                    if let Ok((socket, _)) = accepted {
                        tokio::spawn(async move {
                            let mut sock = socket;
                            let _ = tokio::time::timeout(Duration::from_secs(20), tokio::io::AsyncReadExt::read(&mut sock, &mut [0u8; 64])).await;
                            tokio::time::sleep(Duration::from_secs(15)).await;
                        });
                    }
                }
            }
        }
    });

    let mixed_port = free_port();
    let mut clash_port = free_port();
    while clash_port == mixed_port {
        clash_port = free_port();
    }
    let spec = base_spec(None, true, mixed_port, clash_port);
    let secret = spec.clash_secret.clone();
    let built = match build_group(&spec, &slots) {
        Ok(b) => b,
        Err(e) => {
            let _ = stop_tx.send(());
            accept_task.abort();
            return json!({"ok": false, "error": format!("build_group failed: {e}")});
        }
    };
    let heal_ports: std::collections::HashMap<String, u16> =
        built.heal_ports.iter().cloned().collect();
    let mut config_json = built.json.clone();
    if let Some(outbounds) = config_json["outbounds"].as_array_mut() {
        outbounds.insert(
            0,
            json!({
                "type": "socks",
                "tag": "sim-stall",
                "server": "127.0.0.1",
                "server_port": blackhole_port,
                "domain_resolver": "bootstrap"
            }),
        );
        for outbound in outbounds.iter_mut() {
            if outbound["tag"] == "active" && outbound["type"] == "selector" {
                if let Some(arr) = outbound["outbounds"].as_array_mut() {
                    arr.insert(0, Value::String("sim-stall".into()));
                }
                outbound["default"] = json!("sim-stall");
            }
        }
    }

    let (mut child, _, dir) = match spawn_engine(&config_json, "vesper-heal-proof").await {
        Ok(v) => v,
        Err(e) => {
            let _ = stop_tx.send(());
            accept_task.abort();
            return json!({"ok": false, "error": format!("spawn failed: {e}")});
        }
    };
    let summary: Value = match ClashApiClient::new(clash_port, &secret) {
        Ok(clash) => {
            if !wait_mixed_ready(mixed_port, Duration::from_secs(4)).await {
                json!({"ok": false, "error": "mixed inbound did not open in 4s"})
            } else {
                for _ in 0..20 {
                    if clash.version().await.is_ok() {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(80)).await;
                }
                let initial_selected = clash.select("active", "sim-stall").await.is_ok();
                let stall_probe = watchdog::probe_through_proxy(
                    &format!("socks5h://127.0.0.1:{mixed_port}"),
                    Duration::from_millis(1_200),
                )
                .await;

                let r1 = fast_heal_pick(&slots, &heal_ports, &clash, &HashSet::new()).await;
                let mut round1_json = Value::Null;
                let mut round2_json = Value::Null;
                if let Some((idx1, bytes1, ms1)) = &r1 {
                    let c = &slots[*idx1];
                    let sel_now = clash.selector_now("active").await.unwrap_or_default();
                    let main_after = watchdog::probe_through_proxy(
                        &format!("socks5h://127.0.0.1:{mixed_port}"),
                        watchdog::PROBE_BUDGET,
                    )
                    .await;
                    round1_json = json!({
                        "tag": format!("node-{idx1}"),
                        "host": c.host,
                        "protocol": format!("{:?}", c.protocol),
                        "transport": crate::diversity::node_transport_key(c),
                        "asn_group": crate::diversity::node_asn_key(c),
                        "payload_bytes": bytes1,
                        "hot_swap_ms": ms1,
                        "under_3s": ms1 < &3_000,
                        "selector_now": sel_now,
                        "main_mixed_64kib_after_swap": main_after.as_ref().map(|p| p.bytes >= 65_536).unwrap_or(false),
                    });

                    let mut excluded2: HashSet<usize> = HashSet::new();
                    for (i, other) in slots.iter().enumerate() {
                        if i == *idx1 || (!c.host.is_empty() && other.host == c.host) {
                            excluded2.insert(i);
                        }
                    }
                    let _ = clash.select("active", "sim-stall").await;
                    let r2 = fast_heal_pick(&slots, &heal_ports, &clash, &excluded2).await;
                    if let Some((idx2, bytes2, ms2)) = &r2 {
                        let to = &slots[*idx2];
                        let main_after2 = watchdog::probe_through_proxy(
                            &format!("socks5h://127.0.0.1:{mixed_port}"),
                            watchdog::PROBE_BUDGET,
                        )
                        .await;
                        round2_json = json!({
                            "from": {
                                "host": c.host,
                                "transport": crate::diversity::node_transport_key(c),
                                "asn_group": crate::diversity::node_asn_key(c),
                            },
                            "to": {
                                "host": to.host,
                                "transport": crate::diversity::node_transport_key(to),
                                "asn_group": crate::diversity::node_asn_key(to),
                            },
                            "different_ip": to.host != c.host || to.exit_ip != c.exit_ip,
                            "different_transport_or_protocol": crate::diversity::node_transport_key(to) != crate::diversity::node_transport_key(c) || to.protocol != c.protocol,
                            "different_asn": crate::diversity::node_asn_key(to) != crate::diversity::node_asn_key(c),
                            "payload_bytes": bytes2,
                            "hot_swap_ms": ms2,
                            "under_3s": ms2 < &3_000,
                            "main_mixed_64kib_after_swap": main_after2.as_ref().map(|p| p.bytes >= 65_536).unwrap_or(false),
                        });
                    }
                }

                let ok = initial_selected
                    && stall_probe.is_err()
                    && !round1_json.is_null()
                    && round1_json["under_3s"] == json!(true)
                    && round1_json["main_mixed_64kib_after_swap"] == json!(true)
                    && !round2_json.is_null()
                    && round2_json["under_3s"] == json!(true)
                    && round2_json["main_mixed_64kib_after_swap"] == json!(true);

                json!({
                    "ok": ok,
                    "simulation": "real local SOCKS blackhole on selector default sim-stall (accepts TCP, withholds bytes); heal probes run concurrently on distinct target IPs via pinned loopback mixed inbounds, then one selector switch",
                    "initial_stall_probe_failed_as_expected": stall_probe.is_err(),
                    "round1_blackhole_to_real": round1_json,
                    "round2_stall_to_diverse_real": round2_json,
                    "engine_version": crate::engine::PINNED_ENGINE_VERSION,
                })
            }
        }
        Err(e) => json!({"ok": false, "error": format!("clash client init: {e}")}),
    };

    stop_engine(&mut child, &dir).await;
    let _ = stop_tx.send(());
    accept_task.abort();
    summary
}

async fn fast_heal_pick(
    slots: &[EndpointNode],
    heal_ports: &std::collections::HashMap<String, u16>,
    clash: &ClashApiClient,
    excluded: &HashSet<usize>,
) -> Option<(usize, usize, u64)> {
    let started = Instant::now();
    let mut picks: Vec<(usize, u16)> = Vec::new();
    let mut seen_ip: HashSet<String> = HashSet::new();
    for (i, node) in slots.iter().enumerate() {
        if excluded.contains(&i) {
            continue;
        }
        let Some(port) = heal_ports.get(&format!("node-{i}")) else {
            continue;
        };
        let key = if node.exit_ip.is_empty() {
            node.host.clone()
        } else {
            node.exit_ip.clone()
        };
        if !seen_ip.insert(key) {
            continue;
        }
        picks.push((i, *port));
        if picks.len() >= 4 {
            break;
        }
    }
    if picks.is_empty() {
        return None;
    }
    let mut set = tokio::task::JoinSet::new();
    for (idx, port) in picks {
        set.spawn(async move {
            let probe = watchdog::verify_proxy_liveness(port, Duration::from_millis(1_900)).await;
            (idx, probe)
        });
    }
    let deadline = tokio::time::Instant::now() + Duration::from_millis(1_900);
    let mut winner: Option<(usize, usize)> = None;
    while let Ok(Some(joined)) = tokio::time::timeout_at(deadline, set.join_next()).await {
        if let Ok((idx, Ok(probe))) = joined {
            if probe.bytes >= 65_536 {
                winner = Some((idx, probe.bytes));
                break;
            }
        }
    }
    set.abort_all();
    let (idx, bytes) = winner?;
    clash.select("active", &format!("node-{idx}")).await.ok()?;
    let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    Some((idx, bytes, ms))
}
