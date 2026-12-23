use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

const MAX_SAMPLES: usize = 96;
const MAX_AGE_SECS: u64 = 30 * 24 * 3600;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct History {
    #[serde(default)]
    pub samples: Vec<bool>,
    #[serde(default)]
    pub last_seen: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct UptimeFile {
    #[serde(default = "version")]
    version: u32,
    #[serde(default)]
    nodes: BTreeMap<String, History>,
}

fn version() -> u32 {
    1
}

pub struct UptimeState {
    path: PathBuf,
    nodes: BTreeMap<String, History>,
}

impl UptimeState {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self {
                path: path.to_path_buf(),
                nodes: BTreeMap::new(),
            });
        }
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading uptime state {}", path.display()))?;
        let file: UptimeFile = serde_json::from_str(&text).context("parsing uptime state JSON")?;
        Ok(Self {
            path: path.to_path_buf(),
            nodes: file.nodes,
        })
    }

    pub fn empty(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            nodes: BTreeMap::new(),
        }
    }

    pub fn ratio(&self, node_id: &str) -> f32 {
        let Some(history) = self.nodes.get(node_id) else {
            return 0.5;
        };
        let attempts = history.samples.len() as f64;
        let successes = history.samples.iter().filter(|sample| **sample).count() as f64;
        (((successes + 1.0) / (attempts + 2.0)) as f32).clamp(0.0, 1.0)
    }

    pub fn record(&mut self, attempts: &[(String, bool)]) {
        let now = unix_now();
        for (node_id, success) in attempts {
            let entry = self.nodes.entry(node_id.clone()).or_default();
            entry.samples.push(*success);
            if entry.samples.len() > MAX_SAMPLES {
                let excess = entry.samples.len() - MAX_SAMPLES;
                entry.samples.drain(0..excess);
            }
            entry.last_seen = now;
        }
    }

    pub fn prune(&mut self) {
        let now = unix_now();
        self.nodes
            .retain(|_, history| now.saturating_sub(history.last_seen) < MAX_AGE_SECS);
    }

    pub fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating state dir {}", parent.display()))?;
        }
        let file = UptimeFile {
            version: version(),
            nodes: self.nodes.clone(),
        };
        let encoded = serde_json::to_string_pretty(&file)?;
        std::fs::write(&self.path, encoded)
            .with_context(|| format!("writing uptime state {}", self.path.display()))?;
        Ok(())
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_nodes_get_a_neutral_prior_and_history_moves_the_ratio() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = UptimeState::load(&dir.path().join("uptime.json")).unwrap();
        assert_eq!(state.ratio("node-a"), 0.5);

        state.record(&[("node-a".into(), true), ("node-a".into(), true)]);
        assert!((state.ratio("node-a") - 0.75).abs() < 1e-6);

        state.record(&[("node-a".into(), false)]);
        assert!((state.ratio("node-a") - 0.6).abs() < 1e-6);
    }

    #[test]
    fn rolling_window_is_bounded_and_state_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state/uptime.json");
        let mut state = UptimeState::load(&path).unwrap();
        state.record(&[("node-b".into(), true)]);
        for _ in 0..(MAX_SAMPLES + 10) {
            state.record(&[("node-b".into(), true)]);
        }
        state.save().unwrap();

        let reloaded = UptimeState::load(&path).unwrap();
        assert_eq!(reloaded.nodes["node-b"].samples.len(), MAX_SAMPLES);
        assert!(reloaded.ratio("node-b") > 0.98);
    }

    #[test]
    fn update_me_is_pinned_by_a_real_clock_value_in_prune_tests() {
        assert!(unix_now() > 1_700_000_000);
    }
}
