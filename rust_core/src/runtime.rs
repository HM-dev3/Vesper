use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use anyhow::{Context, Result};

use crate::manifest::{self, SIGNING_PUBLIC_KEY_HEX};
use crate::models::{CoreStatus, Diagnostics};
use crate::store::Store;

static STORE: OnceLock<Arc<Store>> = OnceLock::new();

pub fn init(app_data_dir: Option<String>) -> Result<CoreStatus> {
    let directory = resolve_data_dir(app_data_dir.as_deref())?;
    if STORE.get().is_none() {
        let store = Store::open(&directory)?;
        let _ = STORE.set(Arc::new(store));
        let _ = crate::supervisor::init(&directory);
    }
    status()
}

fn resolve_data_dir(requested: Option<&str>) -> Result<PathBuf> {
    if let Some(path) = requested.map(str::trim).filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    let base = dirs::data_local_dir()
        .or_else(dirs::data_dir)
        .context("no platform application-data directory is available")?;
    Ok(base.join("Vesper"))
}

pub fn store() -> Result<&'static Arc<Store>> {
    STORE
        .get()
        .context("core is not initialized: call init_core before any other API")
}

pub fn data_dir() -> Result<PathBuf> {
    let db = &store()?.db_path();
    db.parent()
        .map(Path::to_path_buf)
        .context("core database has no parent directory")
}

fn embedded_key_id() -> String {
    manifest::signing_key_id(SIGNING_PUBLIC_KEY_HEX).unwrap_or_else(|_| "invalid".into())
}

pub fn status() -> Result<CoreStatus> {
    let store = store()?;
    Ok(CoreStatus {
        core_version: env!("CARGO_PKG_VERSION").into(),
        db_path: store.db_path().display().to_string(),
        sqlite_version: store.sqlite_version(),
        embedded_key_id: embedded_key_id(),
        cached_manifest: store.has_cached_manifest(),
    })
}

pub fn diagnostics() -> Result<Diagnostics> {
    let store = store()?;
    let (ping_sample_count, last_probe_at) = store.ping_stats()?;
    let cached = store.cached_manifest()?;
    Ok(Diagnostics {
        core_version: env!("CARGO_PKG_VERSION").into(),
        db_path: store.db_path().display().to_string(),
        sqlite_version: store.sqlite_version(),
        embedded_key_id: embedded_key_id(),
        cached_manifest_key_id: cached.as_ref().map(|entry| entry.key_id.clone()),
        cached_manifest_fetched_at: cached.as_ref().map(|entry| entry.fetched_at),
        ping_sample_count,
        last_probe_at,
    })
}
