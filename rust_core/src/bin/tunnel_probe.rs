use std::time::Duration;

use anyhow::{bail, Context, Result};
use vpn_core::api;
use vpn_core::models::TunnelConnectOptions;

#[tokio::main]
async fn main() -> Result<()> {
    let mut mode = "warp".to_string();
    let mut transport = "proxy".to_string();
    let mut node_filter: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mode" => mode = args.next().context("--mode value")?,
            "--transport" => transport = args.next().context("--transport value")?,
            "--node" => node_filter = args.next(),
            other => bail!("unknown argument {other}"),
        }
    }
    let data_dir =
        std::env::var("VESPER_PROBE_DATA").unwrap_or_else(|_| "D:/tooling/vesper-e2e".into());
    std::fs::create_dir_all(&data_dir)?;
    if std::env::var("VESPER_SING_BOX_BIN").is_err() {
        std::env::set_var("VESPER_SING_BOX_BIN", "D:/tooling/bin/sing-box.exe");
    }

    api::init_core(Some(data_dir.clone()))?;
    let support = api::engine_support();
    println!(
        "engine_available={} version={} sha256_ok={} elevated={}",
        support.available, support.version, support.hash_verified, support.elevated
    );
    if !support.available {
        bail!("engine unavailable: {:?}", support.message);
    }

    let manifest_path = std::env::var("VESPER_MANIFEST")
        .unwrap_or_else(|_| "D:/aaaaaa/VPN/dist/manifest.json".into());
    let manifest: vpn_core::Manifest = serde_json::from_slice(
        &std::fs::read(&manifest_path).with_context(|| format!("reading {manifest_path}"))?,
    )?;
    let mut nodes: Vec<_> = manifest
        .locations
        .iter()
        .flat_map(|location| location.nodes.iter().cloned())
        .collect();
    nodes.sort_by(|left, right| {
        right
            .quality_score
            .partial_cmp(&left.quality_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    if let Some(filter) = node_filter.as_deref() {
        nodes.sort_by_key(|node| if node.id == filter { 0 } else { 1 });
    }
    if nodes.is_empty() {
        bail!("manifest contains no nodes");
    }
    let mut chosen = Vec::new();
    for node in &nodes {
        chosen.push(node.clone());
        if chosen.len() >= 6 {
            break;
        }
    }

    if mode != "global_location" {
        let warp = api::warp_ensure_device().await?;
        println!(
            "warp_enrolled={} backend={} endpoint={} message={:?}",
            warp.enrolled, warp.backend, warp.endpoint, warp.message
        );
    }

    let status = api::tunnel_connect(TunnelConnectOptions {
        mode: mode.clone(),
        transport: transport.clone(),
        nodes: chosen,
        blocked_packages: Vec::new(),
        network_fingerprint: String::new(),
    })
    .await;
    println!(
        "phase={} mode={} protocol={} location={} exit_ip={:?} exit_country={:?} exit_city={:?} warp_on={} mixed_port={:?} started_at={:?} error={:?} message={:?}",
        status.phase, status.mode, status.protocol, status.location, status.exit_ip,
        status.exit_country, status.exit_city, status.warp, status.mixed_port,
        status.started_at, status.error_code, status.message
    );
    if status.phase != "connected" {
        bail!("tunnel did not connect");
    }

    tokio::time::sleep(Duration::from_secs(3)).await;
    let first = api::tunnel_metrics().await;
    println!(
        "metrics_1 ok={} down_bps={} up_bps={} connections={} memory={} uptime={} exit={:?}",
        first.ok,
        first.down_bps,
        first.up_bps,
        first.active_connections,
        first.memory_bytes,
        first.uptime_secs,
        first.exit_ip
    );
    tokio::time::sleep(Duration::from_secs(2)).await;
    let second = api::tunnel_metrics().await;
    println!(
        "metrics_2 ok={} down_bps={} up_bps={} connections={} memory={} uptime={} exit={:?}",
        second.ok,
        second.down_bps,
        second.up_bps,
        second.active_connections,
        second.memory_bytes,
        second.uptime_secs,
        second.exit_ip
    );
    if !first.ok || !second.ok {
        bail!(
            "telemetry query failed: {:?} {:?}",
            first.message,
            second.message
        );
    }

    let disconnected = api::tunnel_disconnect().await?;
    println!(
        "disconnect_phase={} message={:?}",
        disconnected.phase, disconnected.message
    );
    Ok(())
}
