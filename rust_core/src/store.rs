use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::models::{AppFirewallRule, PingResult, Preferences};

const PREFERENCES_KEY: &str = "preferences";
const MAX_PING_ROWS: i64 = 5_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NetworkProfile {
    pub fingerprint: String,
    pub winning_class: String,
    #[serde(default)]
    pub node_ids: Vec<String>,
    pub updated_at: u64,
}

pub struct Store {
    conn: Mutex<Connection>,
    db_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct CachedManifest {
    pub body: Vec<u8>,
    pub signature: String,
    pub source_url: String,
    pub fetched_at: u64,
    pub key_id: String,
}

impl Store {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("creating app data dir {}", dir.display()))?;
        let db_path = dir.join("vesper-core.sqlite3");
        let conn =
            Connection::open(&db_path).with_context(|| format!("opening {}", db_path.display()))?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS kv (
                key TEXT PRIMARY KEY NOT NULL,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS manifest_cache (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                body BLOB NOT NULL,
                signature TEXT NOT NULL,
                source_url TEXT NOT NULL,
                fetched_at INTEGER NOT NULL,
                key_id TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS ping_samples (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                node_id TEXT NOT NULL,
                measured_at INTEGER NOT NULL,
                method TEXT NOT NULL,
                latency_ms INTEGER,
                jitter_ms INTEGER,
                ok INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_ping_samples_node
                ON ping_samples (node_id, measured_at DESC);
            CREATE TABLE IF NOT EXISTS private_vault (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                nonce BLOB NOT NULL,
                ciphertext BLOB NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS node_quarantine (
                node_id TEXT PRIMARY KEY NOT NULL,
                until INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS app_firewall (
                id TEXT PRIMARY KEY NOT NULL,
                label TEXT NOT NULL,
                allow_wifi INTEGER NOT NULL,
                allow_mobile INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS network_profiles (
                fingerprint TEXT PRIMARY KEY NOT NULL,
                winning_class TEXT NOT NULL,
                node_ids TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );
            "#,
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
            db_path,
        })
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    fn connection(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn kv_get(&self, key: &str) -> Result<Option<String>> {
        let conn = self.connection();
        let value = conn
            .query_row("SELECT value FROM kv WHERE key = ?1", params![key], |row| {
                row.get(0)
            })
            .optional()?;
        Ok(value)
    }

    pub fn kv_set(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.connection();
        conn.execute(
            "INSERT INTO kv (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn kv_delete(&self, key: &str) -> Result<()> {
        let conn = self.connection();
        conn.execute("DELETE FROM kv WHERE key = ?1", params![key])?;
        Ok(())
    }

    pub fn network_profile(&self, fingerprint: &str) -> Result<Option<NetworkProfile>> {
        let conn = self.connection();
        let row = conn
            .query_row(
                "SELECT winning_class, node_ids, updated_at FROM network_profiles WHERE fingerprint = ?1",
                params![fingerprint],
                |row| {
                    let winning_class: String = row.get(0)?;
                    let node_ids: String = row.get(1)?;
                    let updated_at: i64 = row.get(2)?;
                    Ok((winning_class, node_ids, updated_at))
                },
            )
            .optional()?;
        Ok(
            row.map(|(winning_class, node_ids, updated_at)| NetworkProfile {
                fingerprint: fingerprint.to_string(),
                winning_class,
                node_ids: serde_json::from_str(&node_ids).unwrap_or_default(),
                updated_at: updated_at.max(0) as u64,
            }),
        )
    }

    pub fn save_network_profile(&self, profile: &NetworkProfile) -> Result<()> {
        let conn = self.connection();
        let node_ids = serde_json::to_string(&profile.node_ids)?;
        conn.execute(
            "INSERT INTO network_profiles (fingerprint, winning_class, node_ids, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(fingerprint) DO UPDATE SET winning_class = excluded.winning_class,
             node_ids = excluded.node_ids, updated_at = excluded.updated_at",
            params![
                profile.fingerprint,
                profile.winning_class,
                node_ids,
                profile.updated_at as i64
            ],
        )?;
        Ok(())
    }

    pub fn quarantine_nodes(&self, node_ids: &[String], until: u64) -> Result<usize> {
        let conn = self.connection();
        let mut stored = 0usize;
        for node_id in node_ids {
            let trimmed = node_id.trim();
            if trimmed.is_empty() {
                continue;
            }
            conn.execute(
                "INSERT INTO node_quarantine (node_id, until) VALUES (?1, ?2)
                 ON CONFLICT(node_id) DO UPDATE SET until = excluded.until",
                params![trimmed, until],
            )?;
            stored += 1;
        }
        Ok(stored)
    }

    pub fn quarantined_node_ids(&self, now: u64) -> Result<Vec<String>> {
        let conn = self.connection();
        conn.execute(
            "DELETE FROM node_quarantine WHERE until <= ?1",
            params![now],
        )?;
        let mut statement = conn.prepare("SELECT node_id FROM node_quarantine")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        let mut ids = Vec::new();
        for row in rows {
            ids.push(row?);
        }
        Ok(ids)
    }

    pub fn firewall_rules(&self) -> Result<Vec<AppFirewallRule>> {
        let conn = self.connection();
        let mut statement = conn
            .prepare("SELECT id, label, allow_wifi, allow_mobile FROM app_firewall ORDER BY id")?;
        let rows = statement.query_map([], |row| {
            Ok(AppFirewallRule {
                id: row.get(0)?,
                label: row.get(1)?,
                allow_wifi: row.get::<_, i64>(2)? != 0,
                allow_mobile: row.get::<_, i64>(3)? != 0,
            })
        })?;
        let mut rules = Vec::new();
        for row in rows {
            rules.push(row?);
        }
        Ok(rules)
    }

    pub fn save_firewall_rule(&self, rule: &AppFirewallRule) -> Result<AppFirewallRule> {
        let mut cleaned = rule.clone();
        cleaned.id = cleaned.id.trim().to_string();
        cleaned.label = cleaned.label.trim().chars().take(160).collect();
        cleaned.validates().map_err(anyhow::Error::msg)?;
        let conn = self.connection();
        conn.execute(
            "INSERT INTO app_firewall (id, label, allow_wifi, allow_mobile)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET
                label = excluded.label,
                allow_wifi = excluded.allow_wifi,
                allow_mobile = excluded.allow_mobile",
            params![
                cleaned.id,
                cleaned.label,
                i64::from(cleaned.allow_wifi),
                i64::from(cleaned.allow_mobile),
            ],
        )?;
        Ok(cleaned)
    }

    pub fn delete_firewall_rule(&self, id: &str) -> Result<usize> {
        let conn = self.connection();
        Ok(conn.execute("DELETE FROM app_firewall WHERE id = ?1", params![id.trim()])?)
    }

    pub fn clear_firewall_rules(&self) -> Result<usize> {
        let conn = self.connection();
        Ok(conn.execute("DELETE FROM app_firewall", [])?)
    }

    pub fn preferences(&self) -> Result<Preferences> {
        let conn = self.connection();
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM kv WHERE key = ?1",
                params![PREFERENCES_KEY],
                |row| row.get(0),
            )
            .optional()?;
        let prefs = raw
            .and_then(|value| serde_json::from_str::<Preferences>(&value).ok())
            .unwrap_or_default()
            .normalize();
        Ok(prefs)
    }

    pub fn save_preferences(&self, preferences: &Preferences) -> Result<Preferences> {
        let mut normalized = preferences.clone();
        normalized.manifest_url = normalized.manifest_url.trim().to_string();
        normalized.validate().map_err(anyhow::Error::msg)?;
        let encoded = serde_json::to_string(&normalized)?;
        let conn = self.connection();
        conn.execute(
            "INSERT INTO kv (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![PREFERENCES_KEY, encoded],
        )?;
        Ok(normalized)
    }

    pub fn cache_manifest(
        &self,
        body: &[u8],
        signature: &str,
        source_url: &str,
        fetched_at: u64,
        key_id: &str,
    ) -> Result<()> {
        let conn = self.connection();
        conn.execute(
            "INSERT INTO manifest_cache (id, body, signature, source_url, fetched_at, key_id)
             VALUES (1, ?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                body = excluded.body,
                signature = excluded.signature,
                source_url = excluded.source_url,
                fetched_at = excluded.fetched_at,
                key_id = excluded.key_id",
            params![body, signature, source_url, fetched_at as i64, key_id],
        )?;
        Ok(())
    }

    pub fn cached_manifest(&self) -> Result<Option<CachedManifest>> {
        let conn = self.connection();
        let row = conn
            .query_row(
                "SELECT body, signature, source_url, fetched_at, key_id
                 FROM manifest_cache WHERE id = 1",
                [],
                |row| {
                    Ok(CachedManifest {
                        body: row.get(0)?,
                        signature: row.get(1)?,
                        source_url: row.get(2)?,
                        fetched_at: row.get::<_, i64>(3)? as u64,
                        key_id: row.get(4)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn save_private_vault(
        &self,
        nonce: &[u8],
        ciphertext: &[u8],
        updated_at: u64,
    ) -> Result<()> {
        let conn = self.connection();
        conn.execute(
            "INSERT INTO private_vault (id, nonce, ciphertext, updated_at)
             VALUES (1, ?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET
                nonce = excluded.nonce,
                ciphertext = excluded.ciphertext,
                updated_at = excluded.updated_at",
            params![nonce, ciphertext, updated_at as i64],
        )?;
        Ok(())
    }

    pub fn load_private_vault(&self) -> Result<Option<(Vec<u8>, Vec<u8>, u64)>> {
        let conn = self.connection();
        let row = conn
            .query_row(
                "SELECT nonce, ciphertext, updated_at FROM private_vault WHERE id = 1",
                [],
                |row| {
                    Ok((
                        row.get::<_, Vec<u8>>(0)?,
                        row.get::<_, Vec<u8>>(1)?,
                        row.get::<_, i64>(2)? as u64,
                    ))
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn has_cached_manifest(&self) -> bool {
        self.connection()
            .query_row("SELECT COUNT(*) FROM manifest_cache", [], |row| {
                row.get::<_, i64>(0)
            })
            .map(|count| count > 0)
            .unwrap_or(false)
    }

    pub fn record_pings(&self, results: &[PingResult], measured_at: u64) -> Result<()> {
        let mut conn = self.connection();
        let tx = conn.transaction()?;
        {
            let mut statement = tx.prepare(
                "INSERT INTO ping_samples
                 (node_id, measured_at, method, latency_ms, jitter_ms, ok)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for result in results {
                statement.execute(params![
                    result.node_id,
                    measured_at as i64,
                    result.method,
                    result.latency_ms.map(i64::from),
                    result.jitter_ms.map(i64::from),
                    i64::from(result.ok),
                ])?;
            }
        }
        tx.execute(
            "DELETE FROM ping_samples WHERE id <= (
                SELECT COALESCE(MAX(id), 0) - ?1 FROM ping_samples
            )",
            params![MAX_PING_ROWS],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn ping_stats(&self) -> Result<(u64, Option<u64>)> {
        let conn = self.connection();
        let (count, last): (i64, Option<i64>) = conn.query_row(
            "SELECT COUNT(*), MAX(measured_at) FROM ping_samples",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok((count as u64, last.map(|value| value as u64)))
    }

    pub fn sqlite_version(&self) -> String {
        self.connection()
            .query_row("SELECT sqlite_version()", [], |row| row.get(0))
            .unwrap_or_else(|_| "unknown".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        (dir, store)
    }

    #[test]
    fn quarantine_round_trip_and_expiry() {
        let (_dir, store) = store();
        store
            .quarantine_nodes(&["node-a".into(), "node-b".into(), " ".into()], 2_000)
            .unwrap();
        let active = store.quarantined_node_ids(1_000).unwrap();
        assert_eq!(active.len(), 2);
        assert!(active.contains(&"node-a".to_string()));
        assert!(active.contains(&"node-b".to_string()));
        let expired = store.quarantined_node_ids(2_000).unwrap();
        assert!(expired.is_empty());
    }

    #[test]
    fn preferences_defaults_and_round_trip() {
        let (_dir, store) = store();
        let defaults = store.preferences().unwrap();
        assert!(defaults.ad_block_dns);
        assert!(defaults.auto_stealth);
        assert_eq!(defaults.tunnel_mode, "fastest");

        let mut changed = defaults.clone();
        changed.kill_switch = true;
        changed.tunnel_mode = "double_hop".into();
        changed.selected_node_id = "node-1".into();
        let saved = store.save_preferences(&changed).unwrap();
        assert_eq!(saved, changed);

        let reloaded = store.preferences().unwrap();
        assert!(reloaded.kill_switch);
        assert_eq!(reloaded.tunnel_mode, "double_hop");
        assert_eq!(reloaded.selected_node_id, "node-1");
    }

    #[test]
    fn invalid_mode_falls_back_on_load_and_is_rejected_on_save() {
        let (_dir, store) = store();
        {
            let conn = store.connection();
            conn.execute(
                "INSERT INTO kv (key, value) VALUES (?1, ?2)",
                params![PREFERENCES_KEY, r#"{"ad_block_dns":true,"auto_stealth":true,"kill_switch":false,"split_tunneling":false,"tunnel_mode":"bogus","manifest_url":"","selected_node_id":""}"#],
            )
            .unwrap();
        }
        assert_eq!(store.preferences().unwrap().tunnel_mode, "fastest");

        let mut prefs = Preferences::default();
        prefs.tunnel_mode = "bogus".into();
        assert!(store.save_preferences(&prefs).is_err());
    }

    #[test]
    fn manifest_cache_round_trip() {
        let (_dir, store) = store();
        assert!(!store.has_cached_manifest());
        store
            .cache_manifest(
                b"{\"x\":1}",
                "sig",
                "https://example.com/manifest.json",
                42,
                "abcdabcdabcdabcd",
            )
            .unwrap();
        assert!(store.has_cached_manifest());
        let cached = store.cached_manifest().unwrap().unwrap();
        assert_eq!(cached.body, b"{\"x\":1}");
        assert_eq!(cached.fetched_at, 42);
        assert_eq!(cached.key_id, "abcdabcdabcdabcd");
    }

    #[test]
    fn network_profiles_round_trip_and_upsert() {
        let (_dir, store) = store();
        assert!(store.network_profile("net-a").unwrap().is_none());
        let profile = NetworkProfile {
            fingerprint: "net-a".into(),
            winning_class: "quic".into(),
            node_ids: vec!["n1".into(), "n2".into()],
            updated_at: 123,
        };
        store.save_network_profile(&profile).unwrap();
        assert_eq!(store.network_profile("net-a").unwrap().unwrap(), profile);
        let updated = NetworkProfile {
            fingerprint: "net-a".into(),
            winning_class: "warp".into(),
            node_ids: Vec::new(),
            updated_at: 456,
        };
        store.save_network_profile(&updated).unwrap();
        assert_eq!(store.network_profile("net-a").unwrap().unwrap(), updated);
        assert!(store.network_profile("net-b").unwrap().is_none());
    }

    #[test]
    fn firewall_rules_round_trip_and_reset() {
        let (_dir, store) = store();
        assert!(store.firewall_rules().unwrap().is_empty());
        store
            .save_firewall_rule(&AppFirewallRule {
                id: "com.example.chat".into(),
                label: "Chat".into(),
                allow_wifi: false,
                allow_mobile: true,
            })
            .unwrap();
        store
            .save_firewall_rule(&AppFirewallRule {
                id: "C:\\Tools\\game.exe".into(),
                label: "Game".into(),
                allow_wifi: true,
                allow_mobile: true,
            })
            .unwrap();
        let rules = store.firewall_rules().unwrap();
        assert_eq!(rules.len(), 2);
        let chat = rules
            .iter()
            .find(|rule| rule.id == "com.example.chat")
            .unwrap();
        assert!(!chat.allow_wifi);
        assert!(chat.allow_mobile);
        assert!(chat.allows("mobile"));
        assert!(!chat.allows("wifi"));
        assert!(chat.allows("ethernet"));
        store.delete_firewall_rule("C:\\Tools\\game.exe").unwrap();
        assert_eq!(store.firewall_rules().unwrap().len(), 1);
        store.clear_firewall_rules().unwrap();
        assert!(store.firewall_rules().unwrap().is_empty());
        assert!(store
            .save_firewall_rule(&AppFirewallRule {
                id: "bad\nid".into(),
                label: String::new(),
                allow_wifi: false,
                allow_mobile: false,
            })
            .is_err());
    }

    #[test]
    fn ping_stats_track_samples() {
        let (_dir, store) = store();
        let results = vec![PingResult {
            node_id: "n1".into(),
            ok: true,
            method: "tcp_connect".into(),
            latency_ms: Some(31),
            jitter_ms: Some(2),
            samples: 3,
            error: None,
        }];
        store.record_pings(&results, 1_700_000_000).unwrap();
        let (count, last) = store.ping_stats().unwrap();
        assert_eq!(count, 1);
        assert_eq!(last, Some(1_700_000_000));
    }
}
