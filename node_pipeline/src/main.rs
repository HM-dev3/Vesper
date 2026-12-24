use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use clap::Parser;
use tracing_subscriber::EnvFilter;

use node_aggregator::run::{self, RunOptions};

#[derive(Debug, Parser)]
#[command(
    name = "node-aggregator",
    version,
    about = "Build, tunnel-verify, rank, sign and emit the Vesper VPN location directory"
)]
struct Cli {
    #[arg(long, default_value = "sources.toml")]
    sources: PathBuf,

    #[arg(long, default_value = "tiers.toml")]
    tiers: PathBuf,

    #[arg(long, default_value_t = 100)]
    limit_per_source: usize,

    #[arg(long, default_value = "dist")]
    out: PathBuf,

    #[arg(long)]
    sing_box: Option<PathBuf>,

    #[arg(long)]
    mmdb: Option<PathBuf>,

    #[arg(long, default_value = "state")]
    state: PathBuf,

    #[arg(long)]
    signing_key: Option<PathBuf>,

    #[arg(long, default_value_t = 8, value_parser = clap::value_parser!(u16).range(1..=32))]
    workers: u16,

    #[arg(long, default_value_t = 720, value_parser = clap::value_parser!(u64).range(30..=3600))]
    verify_budget_secs: u64,

    #[arg(long, alias = "max-candidates", default_value_t = 0)]
    max_verify: usize,

    #[arg(long, default_value_t = 1500, value_parser = clap::value_parser!(u64).range(200..=10_000))]
    reach_timeout_ms: u64,

    #[arg(long)]
    rerank_from: Option<PathBuf>,

    #[arg(long, default_value_t = 0)]
    nodes_per_location: usize,

    #[arg(long, default_value_t = 0)]
    max_emitted_nodes: usize,
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("node_aggregator=info,warn"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .compact()
        .init();
}

fn resolve_mmdb(explicit: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(path) = explicit {
        if !path.exists() {
            bail!("GeoIP database not found at {}", path.display());
        }
        return Ok(path);
    }
    if let Ok(path) = std::env::var("GEOIP_MMDB") {
        let path = PathBuf::from(path);
        if path.exists() {
            return Ok(path);
        }
    }
    for candidate in [
        PathBuf::from("dbip-city-lite.mmdb"),
        PathBuf::from("dbip-city.mmdb"),
        PathBuf::from("GeoLite2-City.mmdb"),
    ] {
        if candidate.exists() {
            return Ok(candidate);
        }
    }
    bail!(
        "no GeoIP City database found. Pass --mmdb <path> or set GEOIP_MMDB.\nCI downloads the free DB-IP City Lite MMDB; see docs/architecture.md."
    )
}

async fn run_cli() -> Result<()> {
    let cli = Cli::parse();
    let mmdb = resolve_mmdb(cli.mmdb)?;
    let options = RunOptions {
        sources_path: cli.sources,
        tiers_path: cli.tiers,
        limit_per_source: cli.limit_per_source,
        out_dir: cli.out,
        sing_box: cli.sing_box,
        mmdb,
        state_dir: cli.state,
        signing_key: cli.signing_key,
        workers: cli.workers as usize,
        verify_budget: Duration::from_secs(cli.verify_budget_secs),
        max_verify: cli.max_verify,
        reach_timeout: Duration::from_millis(cli.reach_timeout_ms),
        nodes_per_location: cli.nodes_per_location,
        max_emit_nodes: cli.max_emitted_nodes,
    };
    if let Some(path) = cli.rerank_from {
        run::execute_rerank(&options, &path)
            .await
            .context("offline rerank failed")?;
    } else {
        run::execute(options)
            .await
            .context("directory build failed")?;
    }
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    init_tracing();
    match run_cli().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("node-aggregator failed: {error:#}");
            ExitCode::FAILURE
        }
    }
}
