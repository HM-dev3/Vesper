//! Re-verifies every node of a signed directory manifest end-to-end through a
//! real sing-box tunnel and prints a per-node health table.
//!
//! cargo run -p node_aggregator --example check_manifest -- <manifest.json> <sing-box.exe> [workers]
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use node_aggregator::parse::NodeDraft;
use node_aggregator::verify::tunnel::{local_exit_ip, verify_all, Verifier};

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let manifest_path = args.next().context("manifest path")?;
    let sing_box = args.next().context("sing-box path")?;
    let workers: usize = args.next().map(|v| v.parse()).transpose()?.unwrap_or(8);

    let manifest: vpn_core::Manifest =
        serde_json::from_slice(&std::fs::read(&manifest_path).context("read manifest")?)?;
    let mut drafts = Vec::new();
    let mut names = std::collections::HashMap::new();
    for bucket in &manifest.locations {
        for node in &bucket.nodes {
            let draft = NodeDraft {
                source_id: "manifest".into(),
                source_rank: 0,
                host: node.host.clone(),
                port: node.port,
                protocol: node.protocol,
                name: Some(node.display_name.clone()),
                config: node.config.clone(),
            };
            names.insert(
                draft.node_id(),
                (node.id.clone(), node.display_name.clone()),
            );
            drafts.push(draft);
        }
    }
    let verifier = Arc::new(Verifier::detect(Some(sing_box.into())).await?);
    let local_ip = local_exit_ip().await?;
    eprintln!(
        "sing-box {} local ip {local_ip} nodes {}",
        verifier.version(),
        drafts.len()
    );
    let outcomes = verify_all(
        verifier,
        drafts,
        workers,
        Duration::from_secs(600),
        local_ip,
    )
    .await;
    let mut ok = 0;
    for outcome in &outcomes {
        let (id, name) = names
            .get(&outcome.node_id)
            .cloned()
            .unwrap_or_else(|| (outcome.node_id.clone(), String::new()));
        match &outcome.result {
            Ok(v) => {
                ok += 1;
                println!(
                    "OK   {id} {:<14} lat={}ms jit={}ms tput={}kbps exit={} | {name}",
                    outcome.protocol.as_str(),
                    v.latency_ms,
                    v.jitter_ms,
                    v.throughput_kbps,
                    v.exit_ip
                );
            }
            Err(r) => println!(
                "FAIL {id} {:<14} {} {} | {name}",
                outcome.protocol.as_str(),
                r.code,
                r.detail.chars().take(140).collect::<String>()
            ),
        }
    }
    println!("TOTAL ok={ok}/{}", outcomes.len());
    Ok(())
}
