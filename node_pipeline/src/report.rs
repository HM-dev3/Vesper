use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

use crate::ingest::SourceStat;
use crate::rank::LiveCity;

#[derive(Debug, Clone, Serialize)]
pub struct SourceHealth {
    pub id: String,
    pub kind: String,
    pub url: String,
    pub http_status: Option<u16>,
    pub bytes: usize,
    pub parsed: usize,
    pub invalid: u64,
    pub unsupported: u64,
    pub ignored: u64,
    pub limit_hit: bool,
    pub error: Option<String>,
}

impl From<&SourceStat> for SourceHealth {
    fn from(stat: &SourceStat) -> Self {
        Self {
            id: stat.id.clone(),
            kind: stat.kind.as_str().to_string(),
            url: stat.url.clone(),
            http_status: stat.http_status,
            bytes: stat.bytes,
            parsed: stat.parsed,
            invalid: stat.invalid,
            unsupported: stat.unsupported,
            ignored: stat.ignored,
            limit_hit: stat.limit_hit,
            error: stat.error.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Totals {
    pub configured_sources: usize,
    pub fetched_sources: usize,
    pub parsed_nodes: usize,
    pub deduped_nodes: usize,
    pub duplicates_removed: usize,
    pub stage1_passed: usize,
    pub scheduling_buckets: usize,
    pub tunnel_verified: usize,
    pub verified_locations: usize,
    pub verification_skipped: usize,
    pub emitted_nodes: usize,
    pub emitted_locations: usize,
    pub target_locations: usize,
    pub insecure_nodes_count: usize,
    pub stealth_nodes: usize,
    pub min_throughput_kbps: u32,
    pub median_throughput_kbps: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct TierHealth {
    pub target_buckets: usize,
    pub live_buckets: u32,
    pub emitted_nodes: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ManifestHealth {
    pub file: String,
    pub schema_version: u16,
    pub generated_at: u64,
    pub expires_at: u64,
    pub bytes: usize,
    pub gzip_bytes: usize,
    pub sha256: String,
    pub key_id: String,
    pub locations: u32,
    pub nodes: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct HealthReport {
    pub schema_version: u16,
    pub generated_at: u64,
    pub duration_ms: u64,
    pub pipeline_version: String,
    pub sing_box_version: String,
    pub geoip_database: String,
    pub sources: Vec<SourceHealth>,
    pub totals: Totals,
    pub tiers: BTreeMap<String, TierHealth>,
    pub parsed_protocol_breakdown: BTreeMap<String, u64>,
    pub protocol_breakdown: BTreeMap<String, u64>,
    pub transport_breakdown: BTreeMap<String, u64>,
    pub non_throttled_asn_nodes: usize,
    pub throttled_asn_nodes: usize,
    pub live_country_codes: Vec<String>,
    pub live_city_locations: Vec<LiveCity>,
    pub rejections: BTreeMap<String, u64>,
    pub manifest: ManifestHealth,
    pub warnings: Vec<String>,
}

pub fn write(out_dir: &Path, report: &HealthReport) -> Result<PathBuf> {
    std::fs::create_dir_all(out_dir)
        .with_context(|| format!("creating output directory {}", out_dir.display()))?;
    let path = out_dir.join("health_report.json");
    let encoded = serde_json::to_vec_pretty(report)?;
    std::fs::write(&path, encoded).with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}
