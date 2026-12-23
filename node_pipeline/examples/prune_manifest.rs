//! Removes every node that failed an independent `check_manifest` run, drops
//! locations left empty, and re-signs the result so nothing that failed a
//! health check can ship.
//!
//! cargo run -p node_aggregator --example prune_manifest -- \
//!     <manifest.json> <check_output.txt> <signing_key.hex> <out_dir>
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use node_aggregator::emit::emit;
use node_aggregator::sign::Signer;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let manifest_path = args.next().context("manifest path")?;
    let check_path = args.next().context("check_manifest output path")?;
    let key_path = PathBuf::from(args.next().context("signing key path")?);
    let out_dir = PathBuf::from(args.next().context("output directory")?);

    let mut manifest: vpn_core::Manifest =
        serde_json::from_slice(&std::fs::read(&manifest_path).context("read manifest")?)?;
    // PowerShell redirection may write UTF-16; decode either encoding.
    let raw = std::fs::read(&check_path).context("read check output")?;
    let text = if raw.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = raw[2..]
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(&raw).into_owned()
    };
    let failed: HashSet<String> = text
        .lines()
        .filter_map(|line| line.strip_prefix("FAIL "))
        .filter_map(|rest| rest.split_whitespace().next())
        .map(str::to_string)
        .collect();

    let before = manifest
        .locations
        .iter()
        .map(|l| l.nodes.len())
        .sum::<usize>();
    for location in &mut manifest.locations {
        location.nodes.retain(|node| {
            !failed.contains(&node.id) && node.exit_ip.parse::<std::net::Ipv4Addr>().is_ok()
        });
    }
    manifest
        .locations
        .retain(|location| !location.nodes.is_empty());
    manifest.total_locations = manifest.locations.len() as u32;
    manifest.total_nodes = manifest
        .locations
        .iter()
        .map(|l| l.nodes.len() as u32)
        .sum();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    manifest.generated_at = now;
    manifest.expires_at = now.saturating_add(6 * 3600);

    let signer = Signer::load(Some(Path::new(&key_path)))?;
    let result = emit(&out_dir, &manifest, &signer)?;
    println!(
        "pruned {} failed node(s): {} -> {} nodes, {} locations; sha256 {}",
        failed.len(),
        before,
        manifest.total_nodes,
        manifest.total_locations,
        result.sha256
    );
    Ok(())
}
