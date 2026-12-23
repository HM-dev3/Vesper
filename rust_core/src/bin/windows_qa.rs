use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use tokio::net::UdpSocket;

use vpn_core::api;
use vpn_core::manifest::EndpointNode;
use vpn_core::models::{DnsConnectOptions, TunnelConnectOptions};

fn main() -> Result<()> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(8 * 1024 * 1024)
        .build()?;
    rt.block_on(rt.spawn(async_main()))?
}

#[cfg(windows)]
fn host_powershell(script: &str, timeout: Duration) -> Result<String> {
    vpn_core::windows_shell::powershell(script, timeout)
}

#[cfg(not(windows))]
fn host_powershell(_script: &str, _timeout: Duration) -> Result<String> {
    bail!("Windows PowerShell QA helpers are only available on Windows hosts")
}

async fn async_main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let command = args.get(1).map(String::as_str).unwrap_or("help");
    match command {
        "platform" => platform(&args),
        "proxy" => proxy_state(),
        "apps" => apps(&args).await,
        "qr" => qr(&args).await,
        "tunnel" => tunnel(&args).await,
        "recover" => recover(&args),
        "dns" => dns(&args).await,
        "wlan" => wlan(&args).await,
        "gate" => gate(&args),
        "socials" => socials(&args),
        "dns-stop" => {
            api::init_core(Some(data_dir(&args).display().to_string()))?;
            let status = api::windows_dns_disconnect().await?;
            println!("{}", serde_json::to_string_pretty(&status)?);
            Ok(())
        }
        "filter" => filter(&args).await,
        "race" => race(&args).await,
        "sweep" => sweep(&args).await,
        "firewall" => firewall(&args),
        _ => {
            println!(
                "windows_qa platform <data_dir>\nwindows_qa proxy\nwindows_qa apps <data_dir>\nwindows_qa qr <data_dir> <image>\nwindows_qa tunnel <data_dir> <transport> <hold_secs|hold> [manifest] [sig]\nwindows_qa recover <data_dir>\nwindows_qa dns <data_dir> <port> [resolver]\nwindows_qa firewall <data_dir> <status|sync|block-wifi|block-mobile|allow|reset|cleanup> [exe] [label]\nwindows_qa sweep <data_dir> <manifest> <sig> [transport] [out_json]"
            );
            Ok(())
        }
    }
}

fn data_dir(args: &[String]) -> PathBuf {
    args.get(2)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("qa-data"))
}

fn gate(args: &[String]) -> Result<()> {
    let directory = data_dir(args);
    let version = args.get(3).cloned().unwrap_or_else(|| "1.1.0".into());
    api::init_core(Some(directory.display().to_string()))?;
    let report = api::gate_offline(version, Some(2), false);
    let guard = vpn_core::integrity::engine_guard("qa");
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "gate": report,
            "engine_guard": match &guard {
                Ok(()) => "allowed".to_string(),
                Err(error) => error.to_string(),
            },
        }))?
    );
    if let Err(error) = guard {
        bail!(error.to_string());
    }
    Ok(())
}

/// Performs the same online verification the shipped app does at startup:
/// fetch the signed version manifest, read the server `Date` header and hand
/// both to the native gate. Nothing is bypassed; if the network or signature
/// is bad the gate stays closed and the tunnel refuses to start.
async fn gate_online() -> Result<()> {
    let url = api::update_manifest_url();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()?;
    let response = client
        .get(&url)
        .send()
        .await
        .context("fetching version manifest")?;
    let date = response
        .headers()
        .get(reqwest::header::DATE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| chrono::DateTime::parse_from_rfc2822(value).ok())
        .map(|value| value.timestamp_millis())
        .context("server Date header")?;
    let manifest = response.bytes().await?.to_vec();
    let sig_url = url.replace("version.json", "version.sig");
    let signature = client
        .get(&sig_url)
        .send()
        .await
        .context("fetching version signature")?
        .text()
        .await?;
    let report = api::gate_verify(
        manifest,
        signature.trim().to_string(),
        date,
        url,
        "1.1.0".into(),
        Some(2),
        true,
        false,
    );
    println!(
        "gate: status={} failure={:?}",
        report.status, report.failure
    );
    Ok(())
}

fn socials(args: &[String]) -> Result<()> {
    let directory = data_dir(args);
    api::init_core(Some(directory.display().to_string()))?;
    let entries = api::socials_list();
    let digest = api::socials_digest();
    let authorized = api::socials_authorize(digest.clone());
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "entries": entries,
            "digest": digest,
            "authorized": authorized,
            "status": api::integrity_status(),
        }))?
    );
    Ok(())
}

fn platform(args: &[String]) -> Result<()> {
    let directory = data_dir(args);
    let core = api::init_core(Some(directory.display().to_string()))?;
    let status = api::windows_platform_status();
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "core": core,
            "platform": status,
            "engine": api::engine_support(),
            "warp": api::warp_device_status(),
        }))?
    );
    Ok(())
}

fn proxy_state() -> Result<()> {
    let raw = host_powershell(
        "Get-ItemProperty 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings' | Select-Object ProxyEnable,ProxyServer,ProxyOverride | ConvertTo-Json -Compress",
        Duration::from_secs(20),
    )?;
    println!("{raw}");
    Ok(())
}

async fn apps(args: &[String]) -> Result<()> {
    let directory = data_dir(args);
    api::init_core(Some(directory.display().to_string()))?;
    let started = Instant::now();
    let entries = api::windows_installed_apps().await?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "count": entries.len(),
            "elapsed_ms": started.elapsed().as_millis(),
            "sample": entries.iter().take(12).collect::<Vec<_>>(),
        }))?
    );
    Ok(())
}

async fn qr(args: &[String]) -> Result<()> {
    let directory = data_dir(args);
    let image = args
        .get(3)
        .cloned()
        .context("windows_qa qr <data_dir> <image>")?;
    api::init_core(Some(directory.display().to_string()))?;
    let text = api::windows_decode_qr_image(image).await?;
    println!("{text}");
    Ok(())
}

async fn tunnel(args: &[String]) -> Result<()> {
    let directory = data_dir(args);
    let transport = args.get(3).map(String::as_str).unwrap_or("proxy");
    let hold = args.get(4).map(String::as_str).unwrap_or("0");
    let manifest_path = args
        .get(5)
        .cloned()
        .unwrap_or_else(|| "app/assets/directory/manifest.json".into());
    let signature_path = args
        .get(6)
        .cloned()
        .unwrap_or_else(|| "app/assets/directory/manifest.sig".into());
    let pick = args.get(7).cloned().unwrap_or_default();
    let tunnel_mode = args.get(8).cloned().unwrap_or_else(|| "global".into());
    let qa_options = args.get(9).cloned().unwrap_or_default();
    api::init_core(Some(directory.display().to_string()))?;
    let original_preferences = if qa_options.contains("killswitch")
        || qa_options.contains("split")
        || qa_options.contains("stealth")
        || qa_options.contains("ru")
        || qa_options.contains("ir")
    {
        let snapshot = api::get_preferences().ok();
        if let Some(mut prefs) = snapshot.clone() {
            if qa_options.contains("killswitch") {
                prefs.kill_switch = true;
            }
            if qa_options.contains("stealth") {
                prefs.stealth_mode = "stealth".into();
            }
            if qa_options.contains("ru") {
                prefs.regional_bypass = "ru".into();
            }
            if qa_options.contains("ir") {
                prefs.regional_bypass = "ir".into();
            }
            if qa_options.contains("split")
                && !prefs
                    .excluded_packages
                    .iter()
                    .any(|name| name == "curl.exe")
            {
                prefs.split_tunneling = true;
                prefs.excluded_packages.push("curl.exe".into());
            }
            api::save_preferences(prefs)?;
        }
        snapshot
    } else {
        None
    };
    let manifest = std::fs::read(&manifest_path).with_context(|| manifest_path.clone())?;
    let signature = std::fs::read(&signature_path).with_context(|| signature_path.clone())?;
    gate_online().await?;
    let loaded = api::load_directory_seed(manifest, signature)?;
    let mut nodes: Vec<EndpointNode> = loaded
        .manifest
        .locations
        .iter()
        .flat_map(|bucket| bucket.nodes.iter().cloned())
        .collect();
    if !pick.is_empty() {
        nodes.sort_by_key(|node| !node.display_name.contains(&pick));
    }
    nodes.truncate(24);
    if nodes.is_empty() {
        bail!("the signed directory contains no nodes");
    }
    let (mode, nodes) = match tunnel_mode.as_str() {
        "warp" => ("warp_fast_shield".to_string(), Vec::new()),
        "double" => ("double_hop".to_string(), nodes),
        _ => ("global_location".to_string(), nodes),
    };
    println!(
        "candidates: {}",
        nodes
            .iter()
            .take(8)
            .map(|node| format!("{} [{}]", node.display_name, node.exit_ip))
            .collect::<Vec<_>>()
            .join(" | ")
    );
    let started = Instant::now();
    let run = Box::pin(async {
        let status = api::tunnel_connect(TunnelConnectOptions {
            mode,
            transport: transport.into(),
            nodes,
            blocked_packages: Vec::new(),
        })
        .await;
        let kill_switch = api::windows_kill_switch_status();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "connect_ms": started.elapsed().as_millis(),
                "status": status,
                "kill_switch": kill_switch,
            }))?
        );
        if status.phase != "connected" {
            bail!("tunnel did not connect");
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
        let metrics = api::tunnel_metrics().await;
        println!("{}", serde_json::to_string_pretty(&metrics)?);
        if let Some(port) = status.mixed_port {
            match throughput(port).await {
                Ok(report) => println!("{}", serde_json::to_string_pretty(&report)?),
                Err(error) => println!("{}", json!({ "throughput_error": format!("{error:#}") })),
            }
        }
        if hold == "hold" {
            println!("HOLDING");
            loop {
                tokio::time::sleep(Duration::from_secs(30)).await;
                let status = api::tunnel_status().await;
                println!("{}", serde_json::to_string(&status)?);
                if status.phase != "connected" {
                    break;
                }
            }
            return Ok::<(), anyhow::Error>(());
        }
        let hold_secs: u64 = hold.parse().unwrap_or(0);
        if hold_secs > 0 {
            let watch = qa_options.contains("watch");
            let mut elapsed = 0u64;
            while elapsed < hold_secs {
                let step = if watch { 2 } else { hold_secs };
                tokio::time::sleep(Duration::from_secs(step)).await;
                elapsed += step;
                if watch {
                    let status = api::tunnel_status().await;
                    println!(
                        "{}",
                        json!({
                            "t": elapsed,
                            "phase": status.phase,
                            "protocol": status.protocol,
                            "location": status.location,
                            "exit_ip": status.exit_ip,
                            "stealth": status.stealth,
                            "message": status.message,
                            "error_code": status.error_code,
                        })
                    );
                }
            }
        }
        Ok::<(), anyhow::Error>(())
    });
    let clean = tokio::select! {
        res = run => res,
        _ = tokio::signal::ctrl_c() => {
            eprintln!("windows_qa interrupted; cleaning up tunnel...");
            Ok(())
        }
    };
    match api::tunnel_disconnect().await {
        Ok(stopped) => println!("{}", serde_json::to_string_pretty(&stopped)?),
        Err(error) => eprintln!("cleanup disconnect error: {error:#}"),
    }
    if let Some(prefs) = original_preferences {
        let _ = api::save_preferences(prefs);
    }
    clean
}

async fn throughput(port: u16) -> Result<Value> {
    let sources = [
        "https://speed.cloudflare.com/__down?bytes=25000000",
        "https://proof.ovh.net/files/10Mb.dat",
    ];
    let mut first_report: Option<Value> = None;
    for url in sources {
        let report = measure_source(port, url).await?;
        let status_ok = report["http_status"].as_u64() == Some(200);
        let large = report["bytes"].as_u64().unwrap_or(0) >= 5_000_000;
        if status_ok && large {
            return Ok(report);
        }
        if first_report.is_none() {
            first_report = Some(report);
        }
    }
    Ok(first_report.unwrap_or_else(|| json!({ "throughput_error": "no source answered" })))
}

async fn measure_source(port: u16, url: &str) -> Result<Value> {
    let client = reqwest::Client::builder()
        .proxy(reqwest::Proxy::all(format!("socks5h://127.0.0.1:{port}"))?)
        .timeout(Duration::from_secs(90))
        .build()?;
    let started = Instant::now();
    let mut response = client.get(url).send().await?;
    let status = response.status().as_u16();
    let mut bytes = 0usize;
    while let Some(chunk) = response.chunk().await? {
        bytes += chunk.len();
    }
    let elapsed = started.elapsed().as_secs_f64().max(0.001);
    Ok(json!({
        "http_status": status,
        "bytes": bytes,
        "elapsed_ms": elapsed * 1000.0,
        "speed_kb_s": (bytes as f64 / 1024.0) / elapsed,
    }))
}

async fn node_probe(port: u16) -> Value {
    let proxy = match reqwest::Proxy::all(format!("socks5h://127.0.0.1:{port}")) {
        Ok(proxy) => proxy,
        Err(error) => return json!({ "ok": false, "error": format!("{error:#}") }),
    };
    let client = match reqwest::Client::builder()
        .proxy(proxy)
        .timeout(Duration::from_secs(25))
        .build()
    {
        Ok(client) => client,
        Err(error) => return json!({ "ok": false, "error": format!("{error:#}") }),
    };
    let started = Instant::now();
    let mut response = match client
        .get("https://speed.cloudflare.com/__down?bytes=524288")
        .send()
        .await
    {
        Ok(response) => response,
        Err(error) => return json!({ "ok": false, "error": format!("{error:#}") }),
    };
    let http_status = response.status().as_u16();
    let mut bytes = 0usize;
    let mut read_error: Option<String> = None;
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) => bytes += chunk.len(),
            Ok(None) => break,
            Err(error) => {
                read_error = Some(format!("{error:#}"));
                break;
            }
        }
    }
    let elapsed = started.elapsed().as_secs_f64().max(0.001);
    json!({
        "ok": http_status == 200 && read_error.is_none() && bytes >= 500_000,
        "http_status": http_status,
        "bytes": bytes,
        "elapsed_ms": (elapsed * 1000.0) as u64,
        "speed_kb_s": ((bytes as f64 / 1024.0) / elapsed).round(),
        "error": read_error,
    })
}

fn exit_matches(observed: &str, expected: &str) -> bool {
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

async fn sweep_node(index: usize, node: &EndpointNode, transport: &str) -> Value {
    let started = Instant::now();
    let status = api::tunnel_connect(TunnelConnectOptions {
        mode: "global_location".into(),
        transport: transport.to_string(),
        nodes: vec![node.clone()],
        blocked_packages: Vec::new(),
    })
    .await;
    let connect_ms = started.elapsed().as_millis() as u64;
    let mut probe = Value::Null;
    if status.phase == "connected" {
        if let Some(port) = status.mixed_port {
            probe = node_probe(port).await;
        }
    }
    let _ = api::tunnel_disconnect().await;
    tokio::time::sleep(Duration::from_millis(350)).await;
    let exact_exit = status.exit_ip.as_deref() == Some(node.exit_ip.as_str());
    let exit_match = status
        .exit_ip
        .as_deref()
        .map(|value| exit_matches(value, &node.exit_ip))
        .unwrap_or(false);
    let ok = status.phase == "connected" && exit_match && probe["ok"] == json!(true);
    json!({
        "index": index,
        "id": node.id,
        "display_name": node.display_name,
        "protocol": node.protocol,
        "host": node.host,
        "port": node.port,
        "expected_exit": node.exit_ip,
        "ok": ok,
        "phase": status.phase,
        "connect_ms": connect_ms,
        "stealth": status.stealth,
        "connected_protocol": status.protocol,
        "location": status.location,
        "exit_ip": status.exit_ip,
        "exit_country": status.exit_country,
        "exit_match": exit_match,
        "exact_exit": exact_exit,
        "error_code": status.error_code,
        "message": status.message,
        "probe": probe,
    })
}

async fn sweep(args: &[String]) -> Result<()> {
    let directory = data_dir(args);
    let manifest_path = args
        .get(3)
        .cloned()
        .unwrap_or_else(|| "app/assets/directory/manifest.json".into());
    let signature_path = args
        .get(4)
        .cloned()
        .unwrap_or_else(|| "app/assets/directory/manifest.sig".into());
    let transport = args.get(5).cloned().unwrap_or_else(|| "proxy".into());
    let out_path = args.get(6).cloned();
    api::init_core(Some(directory.display().to_string()))?;
    gate_online().await?;
    let manifest = std::fs::read(&manifest_path).with_context(|| manifest_path.clone())?;
    let signature = std::fs::read(&signature_path).with_context(|| signature_path.clone())?;
    let loaded = api::load_directory_seed(manifest, signature)?;
    let nodes: Vec<EndpointNode> = loaded
        .manifest
        .locations
        .iter()
        .flat_map(|bucket| bucket.nodes.iter().cloned())
        .collect();
    println!(
        "{}",
        json!({
            "event": "sweep_start",
            "nodes": nodes.len(),
            "locations": loaded.manifest.locations.len(),
            "transport": transport,
        })
    );
    let mut latest: std::collections::BTreeMap<String, Value> = std::collections::BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut failed: Vec<EndpointNode> = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        let value = sweep_node(index, node, &transport).await;
        if value["ok"] != json!(true) {
            failed.push(node.clone());
        }
        println!("{value}");
        if !latest.contains_key(&node.id) {
            order.push(node.id.clone());
        }
        latest.insert(node.id.clone(), value);
    }
    if !failed.is_empty() {
        println!("{}", json!({ "event": "retry", "count": failed.len() }));
        for node in failed.iter() {
            let index = nodes
                .iter()
                .position(|candidate| candidate.id == node.id)
                .unwrap_or(0);
            let value = sweep_node(index, node, &transport).await;
            println!("{value}");
            latest.insert(node.id.clone(), value);
        }
    }
    let mut passed = 0usize;
    let mut failed_nodes: Vec<Value> = Vec::new();
    let mut by_protocol: std::collections::BTreeMap<String, (usize, usize)> =
        std::collections::BTreeMap::new();
    for id in &order {
        let value = &latest[id];
        let protocol = value["protocol"].to_string();
        let entry = by_protocol.entry(protocol).or_insert((0, 0));
        if value["ok"] == json!(true) {
            passed += 1;
            entry.0 += 1;
        } else {
            entry.1 += 1;
            failed_nodes.push(json!({
                "id": value["id"],
                "display_name": value["display_name"],
                "protocol": value["protocol"],
                "phase": value["phase"],
                "error_code": value["error_code"],
                "message": value["message"],
            }));
        }
    }
    let summary = json!({
        "total": order.len(),
        "passed": passed,
        "failed": failed_nodes.len(),
        "failed_nodes": failed_nodes,
        "by_protocol": by_protocol
            .iter()
            .map(|(protocol, (ok, bad))| json!({ "protocol": protocol, "passed": ok, "failed": bad }))
            .collect::<Vec<_>>(),
    });
    println!(
        "{}",
        json!({ "event": "sweep_summary", "summary": summary })
    );
    if let Some(path) = out_path {
        let mut results = Vec::new();
        for id in &order {
            results.push(latest[id].clone());
        }
        let document = json!({ "summary": summary, "results": results });
        std::fs::write(&path, serde_json::to_string_pretty(&document)?)
            .with_context(|| format!("writing {path}"))?;
    }
    Ok(())
}

fn firewall(args: &[String]) -> Result<()> {
    let directory = data_dir(args);
    let action = args.get(3).map(String::as_str).unwrap_or("status");
    api::init_core(Some(directory.display().to_string()))?;
    match action {
        "block-wifi" | "block-mobile" => {
            let id = args
                .get(4)
                .cloned()
                .context("windows_qa firewall <dir> block-wifi <exe> [label]")?;
            let label = args.get(5).cloned().unwrap_or_else(|| id.clone());
            let allow_wifi = action == "block-mobile";
            let allow_mobile = action == "block-wifi";
            let rules = api::firewall_save_rule(id, label, allow_wifi, allow_mobile)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({ "rules": rules }))?
            );
            let status = api::windows_firewall_sync()?;
            println!("{}", serde_json::to_string_pretty(&status)?);
        }
        "allow" => {
            let id = args
                .get(4)
                .cloned()
                .context("windows_qa firewall <dir> allow <exe>")?;
            let rules = api::firewall_remove_rule(id)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({ "rules": rules }))?
            );
            let status = api::windows_firewall_sync()?;
            println!("{}", serde_json::to_string_pretty(&status)?);
        }
        "reset" => {
            let rules = api::firewall_reset()?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({ "rules": rules }))?
            );
            let status = api::windows_firewall_status();
            println!("{}", serde_json::to_string_pretty(&status)?);
        }
        "cleanup" => {
            let removed = api::windows_firewall_cleanup()?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({ "removed": removed }))?
            );
        }
        "sync" => {
            let status = api::windows_firewall_sync()?;
            println!("{}", serde_json::to_string_pretty(&status)?);
        }
        _ => {
            let status = api::windows_firewall_status();
            println!("{}", serde_json::to_string_pretty(&status)?);
        }
    }
    Ok(())
}

async fn filter(args: &[String]) -> Result<()> {
    let directory = data_dir(args);
    let base = args.get(3).cloned().unwrap_or_else(|| "pro_mini".into());
    let tif = args.get(4).cloned().unwrap_or_else(|| "tif_mini".into());
    api::init_core(Some(directory.display().to_string()))?;
    let started = Instant::now();
    let initial = api::dns_filter_update_start(base.clone(), tif.clone())?;
    println!("{}", serde_json::to_string(&initial)?);
    loop {
        let status = api::dns_filter_update_status();
        if !status.running {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "elapsed_ms": started.elapsed().as_millis(),
                    "status": status,
                    "settings": api::dns_filter_settings()?,
                }))?
            );
            break;
        }
        if started.elapsed() > Duration::from_secs(300) {
            bail!("filter update exceeded 300s");
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    Ok(())
}

async fn race(args: &[String]) -> Result<()> {
    let directory = data_dir(args);
    api::init_core(Some(directory.display().to_string()))?;
    let started = Instant::now();
    let results = api::dns_race(vpn_core::models::DnsRaceOptions {
        preset_ids: Vec::new(),
        direct_resolver: None,
        samples: 5,
    })
    .await?;
    let rows: Vec<Value> = results
        .iter()
        .map(|result| {
            json!({
                "preset": result.preset_id,
                "protocol": result.protocol,
                "median_ms": result.median_ms,
                "p95_ms": result.p95_ms,
                "jitter_ms": result.jitter_ms,
                "loss_pct": result.loss_pct,
                "successes": result.successes,
                "attempts": result.attempts,
            })
        })
        .collect();
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "elapsed_ms": started.elapsed().as_millis(),
            "results": rows,
        }))?
    );
    Ok(())
}

fn recover(args: &[String]) -> Result<()> {
    let directory = data_dir(args);
    api::init_core(Some(directory.display().to_string()))?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "recovery": api::windows_recovery_report(),
            "journal_pending": directory.join("recovery.json").is_file(),
            "kill_switch": api::windows_kill_switch_status(),
        }))?
    );
    let raw = host_powershell(
        "Get-ItemProperty 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings' | Select-Object ProxyEnable,ProxyServer | ConvertTo-Json -Compress",
        Duration::from_secs(20),
    )?;
    println!("{raw}");
    Ok(())
}

async fn dns(args: &[String]) -> Result<()> {
    let directory = data_dir(args);
    let port: u16 = args
        .get(3)
        .cloned()
        .unwrap_or_else(|| "5353".into())
        .parse()
        .context("dns port")?;
    let resolver = args
        .get(4)
        .cloned()
        .unwrap_or_else(|| "adguard-unfiltered".into());
    if port != 53 {
        std::env::set_var("VESPER_DNS_TEST_PORT", port.to_string());
    }
    api::init_core(Some(directory.display().to_string()))?;
    let started = Instant::now();
    let status = api::windows_dns_connect(DnsConnectOptions {
        resolver_id: resolver,
        block_mode: "zero".into(),
        blocked_packages: Vec::new(),
    })
    .await?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "start_ms": started.elapsed().as_millis(),
            "status": status,
        }))?
    );
    let canary = resolve(port, "vsp-healthcheck.invalid").await?;
    let first = resolve(port, "example.com").await?;
    tokio::time::sleep(Duration::from_millis(30)).await;
    let cache_started = Instant::now();
    let second = resolve(port, "example.com").await?;
    let cache_elapsed = cache_started.elapsed();
    let blocked = resolve(port, "telemetry.001-studio.com").await?;
    let live = api::windows_dns_live(0, 50);
    let override_apply = api::windows_dns_apply_override("telemetry.001-studio.com".into(), true);
    let override_allowed = if override_apply.is_ok() {
        resolve(port, "telemetry.001-studio.com").await.ok()
    } else {
        None
    };
    let override_clear = api::windows_dns_clear_runtime_overrides();
    let override_reblocked = if override_clear.is_ok() {
        resolve(port, "telemetry.001-studio.com").await.ok()
    } else {
        None
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "canary": canary,
            "first": first,
            "second": second,
            "cache_round_trip_ms": cache_elapsed.as_secs_f64() * 1000.0,
            "blocked": blocked,
            "avg_cached_latency_us": live.avg_cached_latency_us,
            "queries": live.queries,
            "cache_hits": live.cache_hits,
            "events": live.events.len(),
            "override_apply_ok": override_apply.is_ok(),
            "override_allowed": override_allowed,
            "override_clear_ok": override_clear.is_ok(),
            "override_reblocked": override_reblocked,
        }))?
    );
    let gaming_started = Instant::now();
    match api::windows_dns_toggle_gaming().await {
        Ok(gaming) => println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "gaming_ms": gaming_started.elapsed().as_millis(),
                "gaming": gaming,
            }))?
        ),
        Err(error) => println!("{}", json!({"gaming_error": format!("{error:#}")})),
    }
    let tcp = resolve_tcp(port, "example.com").await?;
    let before_off = resolve(port, "telemetry.001-studio.com").await?;
    let gaming_off = api::windows_dns_toggle_gaming().await?;
    let after_off = resolve(port, "telemetry.001-studio.com").await?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "tcp": tcp,
            "blocked_before_off": before_off,
            "gaming_off": gaming_off,
            "blocked_after_off": after_off,
        }))?
    );
    api::windows_dns_set_screen(false);
    let stopped = api::windows_dns_disconnect().await?;
    println!("{}", serde_json::to_string_pretty(&stopped)?);
    Ok(())
}

async fn resolve_tcp(port: u16, domain: &str) -> Result<Value> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let started = Instant::now();
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await?;
    let query = build_query(domain);
    stream
        .write_all(&(query.len() as u16).to_be_bytes())
        .await?;
    stream.write_all(&query).await?;
    let mut length = [0u8; 2];
    stream.read_exact(&mut length).await?;
    let size = u16::from_be_bytes(length) as usize;
    let mut response = vec![0u8; size];
    stream.read_exact(&mut response).await?;
    Ok(json!({
        "domain": domain,
        "elapsed_ms": started.elapsed().as_secs_f64() * 1000.0,
        "bytes": size,
        "answers": parse_answers(&response),
    }))
}

fn build_query(domain: &str) -> Vec<u8> {
    let mut query = Vec::new();
    query.extend_from_slice(&0x7a11u16.to_be_bytes());
    query.extend_from_slice(&0x0100u16.to_be_bytes());
    query.extend_from_slice(&1u16.to_be_bytes());
    query.extend_from_slice(&0u16.to_be_bytes());
    query.extend_from_slice(&0u16.to_be_bytes());
    query.extend_from_slice(&0u16.to_be_bytes());
    for label in domain.split('.') {
        query.push(label.len() as u8);
        query.extend_from_slice(label.as_bytes());
    }
    query.push(0);
    query.extend_from_slice(&1u16.to_be_bytes());
    query.extend_from_slice(&1u16.to_be_bytes());
    query
}

async fn wlan(args: &[String]) -> Result<()> {
    let action = args.get(2).map(String::as_str).unwrap_or("status");
    let report = |status: vpn_core::models::WindowsWlanStatus| {
        serde_json::to_string_pretty(&json!({
            "supported": status.supported,
            "active": status.active,
            "adapter": status.adapter,
            "media_streaming": status.media_streaming,
            "background_scan": status.background_scan,
            "ethernet_only": status.ethernet_only,
            "message": status.message,
        }))
    };
    match action {
        "on" => {
            let status = api::windows_wlan_engage()?;
            println!("{}", report(status)?);
        }
        "off" => {
            let status = api::windows_wlan_disengage();
            println!("{}", report(status)?);
        }
        "hold" => {
            let hold_secs: u64 = args.get(3).and_then(|raw| raw.parse().ok()).unwrap_or(10);
            let engaged = api::windows_wlan_engage()?;
            println!("ENGAGED {}", report(engaged)?);
            tokio::time::sleep(Duration::from_secs(hold_secs)).await;
            let live = api::windows_wlan_status();
            println!("LIVE {}", report(live)?);
            let restored = api::windows_wlan_disengage();
            println!("RESTORED {}", report(restored)?);
        }
        _ => {
            let status = api::windows_wlan_status();
            println!("{}", report(status)?);
        }
    }
    Ok(())
}

async fn resolve(port: u16, domain: &str) -> Result<Value> {
    let socket = UdpSocket::bind("127.0.0.1:0").await?;
    socket.connect(("127.0.0.1", port)).await?;
    let started = Instant::now();
    socket.send(&build_query(domain)).await?;
    let mut buffer = vec![0u8; 4096];
    let size = tokio::time::timeout(Duration::from_secs(6), socket.recv(&mut buffer))
        .await
        .context("DNS query timed out")??;
    let response = &buffer[..size];
    let elapsed = started.elapsed();
    let rcode = response.get(3).map(|flags| flags & 0x0f).unwrap_or(15);
    let answers = parse_answers(response);
    Ok(json!({
        "domain": domain,
        "elapsed_ms": elapsed.as_secs_f64() * 1000.0,
        "bytes": size,
        "rcode": rcode,
        "answers": answers,
    }))
}

fn parse_answers(packet: &[u8]) -> Vec<String> {
    if packet.len() < 12 {
        return Vec::new();
    }
    let count = u16::from_be_bytes([packet[6], packet[7]]) as usize;
    let mut offset = 12;
    for _ in 0..1 {
        loop {
            let Some(&length) = packet.get(offset) else {
                return Vec::new();
            };
            offset += 1;
            if length == 0 {
                break;
            }
            if length & 0xc0 == 0xc0 {
                offset += 1;
                break;
            }
            offset += length as usize;
        }
        offset += 4;
    }
    let mut answers = Vec::new();
    for _ in 0..count.min(8) {
        if packet.get(offset).is_none() {
            break;
        }
        if packet[offset] & 0xc0 == 0xc0 {
            offset += 2;
        } else {
            loop {
                let Some(&length) = packet.get(offset) else {
                    return answers;
                };
                offset += 1;
                if length == 0 {
                    break;
                }
                offset += length as usize;
            }
        }
        let Some(kind) = packet.get(offset..offset + 2) else {
            break;
        };
        let kind = u16::from_be_bytes([kind[0], kind[1]]);
        offset += 8;
        let Some(rdlength) = packet.get(offset..offset + 2) else {
            break;
        };
        let rdlength = u16::from_be_bytes([rdlength[0], rdlength[1]]) as usize;
        offset += 2;
        let Some(rdata) = packet.get(offset..offset + rdlength) else {
            break;
        };
        if kind == 1 && rdlength == 4 {
            answers.push(format!(
                "A {}.{}.{}.{}",
                rdata[0], rdata[1], rdata[2], rdata[3]
            ));
        } else if kind == 28 && rdlength == 16 {
            let mut segments = Vec::new();
            for chunk in rdata.chunks(2) {
                segments.push(format!("{:x}", u16::from_be_bytes([chunk[0], chunk[1]])));
            }
            answers.push(format!("AAAA {}", segments.join(":")));
        } else if kind == 5 {
            answers.push("CNAME".into());
        }
        offset += rdlength;
    }
    answers
}
