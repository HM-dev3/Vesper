use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::presets::{self, RACER_PRESET_IDS};
use crate::upstream::{
    probe_name, probe_query, NoopProtector, SocketProtector, Target, UpstreamClient,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RaceOptions {
    pub preset_ids: Vec<String>,
    pub direct_resolver: Option<String>,
    pub samples: usize,
}

impl Default for RaceOptions {
    fn default() -> Self {
        Self {
            preset_ids: RACER_PRESET_IDS.iter().map(|id| id.to_string()).collect(),
            direct_resolver: None,
            samples: 5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RaceResult {
    pub preset_id: String,
    pub provider: String,
    pub label: String,
    pub protocol: String,
    pub fallback: bool,
    pub median_ms: f64,
    pub p95_ms: f64,
    pub jitter_ms: f64,
    pub loss_pct: f64,
    pub attempts: u32,
    pub successes: u32,
    pub last_error: Option<String>,
}

pub async fn race(options: RaceOptions) -> Result<Vec<RaceResult>> {
    race_with_protector(options, Arc::new(NoopProtector)).await
}

pub async fn race_with_protector(
    options: RaceOptions,
    protector: Arc<dyn SocketProtector>,
) -> Result<Vec<RaceResult>> {
    let samples = options.samples.clamp(3, 10) as u32;
    let ids: Vec<String> = if options.preset_ids.is_empty() {
        RACER_PRESET_IDS.iter().map(|id| id.to_string()).collect()
    } else {
        options.preset_ids.clone()
    };
    let mut targets = Vec::new();
    for id in ids {
        if let Some(preset) = presets::find(&id) {
            targets.push(Target::from_preset(preset));
        }
    }
    if let Some(direct) = options
        .direct_resolver
        .filter(|value| !value.trim().is_empty())
    {
        targets.push(Target {
            id: "direct-isp".into(),
            provider: "Direct ISP".into(),
            label: "Direct ISP resolver".into(),
            hostname: direct.clone(),
            bootstrap_v4: vec![direct.clone()],
            bootstrap_v6: Vec::new(),
            doq: None,
            doh: None,
            dot: None,
            udp: Some(if direct.contains(':') {
                direct
            } else {
                format!("{direct}:53")
            }),
        });
    }
    if targets.is_empty() {
        return Ok(Vec::new());
    }

    let mut tasks = tokio::task::JoinSet::new();
    for target in targets {
        let protector = protector.clone();
        tasks.spawn(async move { race_target(target, samples, protector).await });
    }
    let mut results = Vec::new();
    while let Some(joined) = tasks.join_next().await {
        if let Ok(result) = joined {
            results.push(result);
        }
    }
    results.sort_by(|left, right| {
        let left_ok = left.successes > 0;
        let right_ok = right.successes > 0;
        right_ok
            .cmp(&left_ok)
            .then_with(|| left.median_ms.total_cmp(&right.median_ms))
            .then_with(|| left.jitter_ms.total_cmp(&right.jitter_ms))
            .then_with(|| left.preset_id.cmp(&right.preset_id))
    });
    Ok(results)
}

async fn race_target(
    target: Target,
    samples: u32,
    protector: Arc<dyn SocketProtector>,
) -> RaceResult {
    let client = UpstreamClient::new(target.clone(), protector);
    let _ = client.probe_primary(&probe_query(&probe_name())).await;
    let mut latencies = Vec::new();
    let mut errors = HashMap::new();
    let mut protocol = String::new();
    let mut fallback = false;
    for index in 0..samples {
        if index > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        let name = probe_name();
        let query = probe_query(&name);
        let started = Instant::now();
        match client.probe_primary(&query).await {
            Ok(outcome) => {
                latencies.push(started.elapsed().as_secs_f64() * 1000.0);
                protocol = outcome.protocol;
                fallback = outcome.fallback;
            }
            Err(error) => {
                *errors.entry(error.to_string()).or_insert(0u32) += 1;
            }
        }
    }
    let mut sorted = latencies.clone();
    sorted.sort_by(f64::total_cmp);
    let median = median(&sorted);
    let p95 = percentile(&sorted, 0.95);
    let jitter = if latencies.len() < 2 {
        0.0
    } else {
        latencies
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .sum::<f64>()
            / (latencies.len() - 1) as f64
    };
    let successes = latencies.len() as u32;
    let loss_pct = ((samples - successes) as f64 / samples as f64) * 100.0;
    let last_error = errors
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(error, _)| error);
    RaceResult {
        preset_id: target.id,
        provider: target.provider,
        label: target.label,
        protocol: if protocol.is_empty() {
            "unreachable".into()
        } else {
            protocol
        },
        fallback,
        median_ms: round(median),
        p95_ms: round(p95),
        jitter_ms: round(jitter),
        loss_pct: round(loss_pct),
        attempts: samples,
        successes,
        last_error,
    }
}

fn median(sorted: &[f64]) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let middle = sorted.len() / 2;
    if sorted.len() % 2 == 0 {
        (sorted[middle - 1] + sorted[middle]) / 2.0
    } else {
        sorted[middle]
    }
}

fn percentile(sorted: &[f64], percentile: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let index = ((sorted.len() as f64 * percentile).ceil() as usize)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    sorted[index]
}

fn round(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}
