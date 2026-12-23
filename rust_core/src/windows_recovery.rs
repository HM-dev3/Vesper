use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::windows_dns::AdapterDnsSnapshot;
use crate::windows_proxy::ProxySnapshot;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DnsJournal {
    pub adapters: Vec<AdapterDnsSnapshot>,
    pub bind_v6: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineJournal {
    pub pid: u32,
    pub path: String,
    pub config_path: String,
    pub log_path: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RecoveryState {
    #[serde(default)]
    pub proxy: Option<ProxySnapshot>,
    #[serde(default)]
    pub dns: Option<DnsJournal>,
    #[serde(default)]
    pub kill_switch: bool,
    #[serde(default)]
    pub engine: Option<EngineJournal>,
    #[serde(default)]
    pub firewall_rules: Vec<String>,
    #[serde(default)]
    pub started_at: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RecoveryReport {
    pub recovered: bool,
    pub restored_proxy: bool,
    pub restored_dns: bool,
    pub removed_kill_switch: bool,
    pub removed_firewall_rules: bool,
    pub killed_engine: bool,
    pub errors: Vec<String>,
}

static LOCK: Mutex<()> = Mutex::new(());
static LAST_REPORT: OnceLock<Mutex<RecoveryReport>> = OnceLock::new();

fn report_cell() -> &'static Mutex<RecoveryReport> {
    LAST_REPORT.get_or_init(|| Mutex::new(RecoveryReport::default()))
}

pub fn journal_path(data_dir: &Path) -> PathBuf {
    data_dir.join("recovery.json")
}

pub fn read(data_dir: &Path) -> Option<RecoveryState> {
    let raw = std::fs::read(journal_path(data_dir)).ok()?;
    serde_json::from_slice(&raw).ok()
}

pub fn update(data_dir: &Path, mutate: impl FnOnce(&mut RecoveryState)) -> Result<()> {
    let _guard = LOCK
        .lock()
        .map_err(|_| anyhow::anyhow!("recovery journal lock poisoned"))?;
    let mut state = read(data_dir).unwrap_or_default();
    if state.started_at == 0 {
        state.started_at = crate::unix_now();
    }
    mutate(&mut state);
    write_locked(data_dir, &state)
}

pub fn finish_tunnel(data_dir: &Path) -> Result<()> {
    let _guard = LOCK
        .lock()
        .map_err(|_| anyhow::anyhow!("recovery journal lock poisoned"))?;
    let Some(mut state) = read(data_dir) else {
        return Ok(());
    };
    state.proxy = None;
    state.engine = None;
    state.kill_switch = false;
    if state.dns.is_none() && state.firewall_rules.is_empty() {
        return clear_locked(data_dir);
    }
    write_locked(data_dir, &state)
}

pub fn finish_dns(data_dir: &Path) -> Result<()> {
    let _guard = LOCK
        .lock()
        .map_err(|_| anyhow::anyhow!("recovery journal lock poisoned"))?;
    let Some(mut state) = read(data_dir) else {
        return Ok(());
    };
    state.dns = None;
    if state.proxy.is_none()
        && state.engine.is_none()
        && !state.kill_switch
        && state.firewall_rules.is_empty()
    {
        return clear_locked(data_dir);
    }
    write_locked(data_dir, &state)
}

fn clear_locked(data_dir: &Path) -> Result<()> {
    match std::fs::remove_file(journal_path(data_dir)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).context("removing the recovery journal"),
    }
}

pub fn clear(data_dir: &Path) -> Result<()> {
    let _guard = LOCK
        .lock()
        .map_err(|_| anyhow::anyhow!("recovery journal lock poisoned"))?;
    clear_locked(data_dir)
}

pub fn active(data_dir: &Path) -> Option<RecoveryState> {
    read(data_dir)
}

fn write_locked(data_dir: &Path, state: &RecoveryState) -> Result<()> {
    let path = journal_path(data_dir);
    let temp = path.with_extension("json.tmp");
    std::fs::create_dir_all(data_dir)
        .with_context(|| format!("creating {}", data_dir.display()))?;
    std::fs::write(&temp, serde_json::to_vec_pretty(state)?)
        .with_context(|| format!("writing {}", temp.display()))?;
    let _ = std::fs::remove_file(&path);
    std::fs::rename(&temp, &path).with_context(|| format!("committing {}", path.display()))?;
    Ok(())
}

pub fn recover_on_startup(data_dir: &Path) -> RecoveryReport {
    let mut report = RecoveryReport::default();
    let Some(state) = read(data_dir) else {
        match crate::windows_proxy::clear_dead_vesper_proxy() {
            Ok(true) => {
                report.recovered = true;
                report.restored_proxy = true;
            }
            Ok(false) => {}
            Err(error) => report.errors.push(format!("proxy restore: {error:#}")),
        }
        match crate::windows_dns::restore_orphaned_loopback_adapters() {
            Ok(true) => {
                report.recovered = true;
                report.restored_dns = true;
            }
            Ok(false) => {}
            Err(error) => report
                .errors
                .push(format!("adapter DNS restore: {error:#}")),
        }
        store_report(&report);
        return report;
    };
    report.recovered = true;
    let mut remaining = RecoveryState {
        started_at: state.started_at,
        ..Default::default()
    };
    if let Some(engine) = state.engine.as_ref() {
        if engine.pid > 0 && crate::supervisor::process_is_engine(engine.pid, &engine.path) {
            let _ = crate::windows_platform::kill_process(engine.pid);
            report.killed_engine = true;
        }
        let _ = std::fs::remove_file(&engine.config_path);
        let _ = std::fs::remove_file(&engine.log_path);
    }
    if let Some(proxy) = state.proxy.as_ref() {
        match crate::windows_proxy::restore_system_proxy(proxy) {
            Ok(()) => report.restored_proxy = true,
            Err(error) => {
                report.errors.push(format!("proxy restore: {error:#}"));
                remaining.proxy = Some(proxy.clone());
            }
        }
    } else {
        match crate::windows_proxy::clear_dead_vesper_proxy() {
            Ok(true) => report.restored_proxy = true,
            Ok(false) => {}
            Err(error) => report.errors.push(format!("proxy restore: {error:#}")),
        }
    }
    if let Some(dns) = state.dns.as_ref() {
        match crate::windows_dns::restore_adapters(&dns.adapters) {
            Ok(()) => report.restored_dns = true,
            Err(error) => {
                report
                    .errors
                    .push(format!("adapter DNS restore: {error:#}"));
                remaining.dns = Some(dns.clone());
            }
        }
    } else {
        match crate::windows_dns::restore_orphaned_loopback_adapters() {
            Ok(true) => report.restored_dns = true,
            Ok(false) => {}
            Err(error) => report
                .errors
                .push(format!("adapter DNS restore: {error:#}")),
        }
    }
    if state.kill_switch {
        match crate::windows_killswitch::remove() {
            Ok(()) => report.removed_kill_switch = true,
            Err(error) => {
                report
                    .errors
                    .push(format!("kill switch removal: {error:#}"));
                remaining.kill_switch = true;
            }
        }
    }
    if !state.firewall_rules.is_empty() {
        let errors = crate::windows_firewall::remove_logged_rules_on_recovery();
        if errors.is_empty() {
            report.removed_firewall_rules = true;
        } else {
            report.errors.extend(errors);
            remaining.firewall_rules = state.firewall_rules.clone();
        }
    }
    if remaining.proxy.is_none()
        && remaining.dns.is_none()
        && !remaining.kill_switch
        && remaining.firewall_rules.is_empty()
    {
        let _ = clear(data_dir);
    } else if let Ok(_guard) = LOCK.lock() {
        let _ = write_locked(data_dir, &remaining);
    }
    store_report(&report);
    report
}

fn store_report(report: &RecoveryReport) {
    if let Ok(mut cell) = report_cell().lock() {
        *cell = report.clone();
    }
}

pub fn last_report() -> RecoveryReport {
    report_cell()
        .lock()
        .map(|report| report.clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_adapter() -> AdapterDnsSnapshot {
        AdapterDnsSnapshot {
            alias: "Ethernet".into(),
            index: 1,
            static_v4: true,
            static_v6: false,
            v4: vec!["1.1.1.1".into()],
            v6: vec![],
        }
    }

    #[test]
    fn journal_round_trips_and_clears() {
        let dir = tempfile::tempdir().unwrap();
        update(dir.path(), |state| {
            state.proxy = Some(ProxySnapshot {
                enable: Some(1),
                server: Some("http=127.0.0.1:7890".into()),
                bypass: Some("<local>".into()),
            });
            state.dns = Some(DnsJournal {
                adapters: vec![sample_adapter()],
                bind_v6: true,
            });
            state.kill_switch = true;
            state.engine = Some(EngineJournal {
                pid: 42,
                path: "C:\\Vesper\\sing-box.exe".into(),
                config_path: "C:\\Vesper\\config.json".into(),
                log_path: "C:\\Vesper\\engine.log".into(),
            });
        })
        .unwrap();
        let state = read(dir.path()).expect("journal exists");
        assert_eq!(state.proxy.as_ref().unwrap().enable, Some(1));
        assert_eq!(state.dns.as_ref().unwrap().adapters[0].alias, "Ethernet");
        assert!(state.kill_switch);
        assert_eq!(state.engine.as_ref().unwrap().pid, 42);
        assert!(state.started_at > 0);
        clear(dir.path()).unwrap();
        assert!(read(dir.path()).is_none());
    }

    #[test]
    fn missing_journal_is_not_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read(dir.path()).is_none());
        clear(dir.path()).unwrap();
    }

    #[test]
    fn update_preserves_previous_entries() {
        let dir = tempfile::tempdir().unwrap();
        update(dir.path(), |state| state.kill_switch = true).unwrap();
        update(dir.path(), |state| {
            state.engine = Some(EngineJournal {
                pid: 7,
                path: "p".into(),
                config_path: "c".into(),
                log_path: "l".into(),
            })
        })
        .unwrap();
        let state = read(dir.path()).unwrap();
        assert!(state.kill_switch);
        assert_eq!(state.engine.unwrap().pid, 7);
    }
}
