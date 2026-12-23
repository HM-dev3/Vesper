use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};

use crate::filter::normalize_domain;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredOverride {
    pub domain: String,
    pub action: String,
    pub updated_at: u64,
}

#[derive(Debug, Clone)]
pub struct FilterSettings {
    pub base_tier: String,
    pub tif_tier: String,
    pub active_vft: String,
    pub compiled_count: u64,
    pub vft_bytes: u64,
    pub updated_at: u64,
    pub load_ms: u64,
}

impl Default for FilterSettings {
    fn default() -> Self {
        Self {
            base_tier: "pro_mini".into(),
            tif_tier: "tif_mini".into(),
            active_vft: String::new(),
            compiled_count: 0,
            vft_bytes: 0,
            updated_at: 0,
            load_ms: 0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct FilterListMeta {
    pub id: String,
    pub url: String,
    pub etag: String,
    pub last_modified: String,
    pub fetched_at: u64,
    pub bytes: u64,
    pub domains: u64,
    pub sha256: String,
}

#[derive(Debug, Clone)]
pub struct CustomResolverRow {
    pub id: String,
    pub name: String,
    pub protocol: String,
    pub endpoint: String,
    pub hostname: String,
    pub bootstrap_v4: Vec<String>,
    pub bootstrap_v6: Vec<String>,
    pub updated_at: u64,
}

pub struct OverrideStore {
    conn: Connection,
    path: PathBuf,
}

impl OverrideStore {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("creating DNS state dir {}", dir.display()))?;
        let path = dir.join("dns-shield.sqlite3");
        let conn =
            Connection::open(&path).with_context(|| format!("opening {}", path.display()))?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS dns_overrides (
                domain TEXT PRIMARY KEY NOT NULL,
                action TEXT NOT NULL CHECK (action IN ('allow', 'block')),
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS dns_meta (
                key TEXT PRIMARY KEY NOT NULL,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS dns_filter_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                base_tier TEXT NOT NULL,
                tif_tier TEXT NOT NULL,
                active_vft TEXT NOT NULL,
                compiled_count INTEGER NOT NULL,
                vft_bytes INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                load_ms INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS dns_filter_lists (
                id TEXT PRIMARY KEY NOT NULL,
                url TEXT NOT NULL,
                etag TEXT NOT NULL,
                last_modified TEXT NOT NULL,
                fetched_at INTEGER NOT NULL,
                bytes INTEGER NOT NULL,
                domains INTEGER NOT NULL,
                sha256 TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS dns_custom_resolvers (
                id TEXT PRIMARY KEY NOT NULL,
                name TEXT NOT NULL,
                protocol TEXT NOT NULL,
                endpoint TEXT NOT NULL,
                hostname TEXT NOT NULL,
                bootstrap_v4 TEXT NOT NULL,
                bootstrap_v6 TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );
            "#,
        )?;
        let migrated: Option<String> = conn
            .query_row(
                "SELECT value FROM dns_meta WHERE key = 'cleanup_ga_v1'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if migrated.is_none() {
            conn.execute(
                "DELETE FROM dns_overrides WHERE domain = 'google-analytics.com' AND action = 'allow'",
                [],
            )?;
            conn.execute(
                "INSERT INTO dns_meta(key, value) VALUES ('cleanup_ga_v1', '1')",
                [],
            )?;
        }
        Ok(Self { conn, path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn set(&self, domain: &str, allow: bool, now: u64) -> Result<()> {
        let domain = normalize_domain(domain).context("invalid override domain")?;
        let action = if allow { "allow" } else { "block" };
        self.conn.execute(
            "INSERT INTO dns_overrides(domain, action, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(domain) DO UPDATE SET action = excluded.action, updated_at = excluded.updated_at",
            params![domain, action, now as i64],
        )?;
        Ok(())
    }

    pub fn clear(&self) -> Result<()> {
        self.conn.execute("DELETE FROM dns_overrides", [])?;
        Ok(())
    }

    pub fn remove(&self, domain: &str) -> Result<()> {
        let Some(domain) = normalize_domain(domain) else {
            return Ok(());
        };
        self.conn.execute(
            "DELETE FROM dns_overrides WHERE domain = ?1",
            params![domain],
        )?;
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<StoredOverride>> {
        let mut statement = self
            .conn
            .prepare("SELECT domain, action, updated_at FROM dns_overrides ORDER BY domain")?;
        let rows = statement.query_map([], |row| {
            Ok(StoredOverride {
                domain: row.get(0)?,
                action: row.get(1)?,
                updated_at: row.get::<_, i64>(2)? as u64,
            })
        })?;
        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    pub fn load_filter_data(&self) -> Result<(Vec<String>, Vec<String>)> {
        let mut allow = Vec::new();
        let mut block = Vec::new();
        for entry in self.list()? {
            if entry.action == "allow" {
                allow.push(entry.domain);
            } else {
                block.push(entry.domain);
            }
        }
        Ok((allow, block))
    }

    pub fn filter_settings(&self) -> Result<FilterSettings> {
        let settings = self
            .conn
            .query_row(
                "SELECT base_tier, tif_tier, active_vft, compiled_count, vft_bytes, updated_at, load_ms
                 FROM dns_filter_settings WHERE id = 1",
                [],
                |row| {
                    Ok(FilterSettings {
                        base_tier: row.get(0)?,
                        tif_tier: row.get(1)?,
                        active_vft: row.get(2)?,
                        compiled_count: row.get::<_, i64>(3)? as u64,
                        vft_bytes: row.get::<_, i64>(4)? as u64,
                        updated_at: row.get::<_, i64>(5)? as u64,
                        load_ms: row.get::<_, i64>(6)? as u64,
                    })
                },
            )
            .optional()?;
        Ok(settings.unwrap_or_default())
    }

    pub fn save_filter_settings(&self, settings: &FilterSettings) -> Result<()> {
        self.conn.execute(
            "INSERT INTO dns_filter_settings(id, base_tier, tif_tier, active_vft, compiled_count, vft_bytes, updated_at, load_ms)
             VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
               base_tier = excluded.base_tier,
               tif_tier = excluded.tif_tier,
               active_vft = excluded.active_vft,
               compiled_count = excluded.compiled_count,
               vft_bytes = excluded.vft_bytes,
               updated_at = excluded.updated_at,
               load_ms = excluded.load_ms",
            params![
                settings.base_tier,
                settings.tif_tier,
                settings.active_vft,
                settings.compiled_count as i64,
                settings.vft_bytes as i64,
                settings.updated_at as i64,
                settings.load_ms as i64
            ],
        )?;
        Ok(())
    }

    pub fn filter_list(&self, id: &str) -> Result<Option<FilterListMeta>> {
        self.conn
            .query_row(
                "SELECT id, url, etag, last_modified, fetched_at, bytes, domains, sha256
                 FROM dns_filter_lists WHERE id = ?1",
                params![id],
                |row| {
                    Ok(FilterListMeta {
                        id: row.get(0)?,
                        url: row.get(1)?,
                        etag: row.get(2)?,
                        last_modified: row.get(3)?,
                        fetched_at: row.get::<_, i64>(4)? as u64,
                        bytes: row.get::<_, i64>(5)? as u64,
                        domains: row.get::<_, i64>(6)? as u64,
                        sha256: row.get(7)?,
                    })
                },
            )
            .optional()
            .context("reading filter list metadata")
    }

    pub fn save_filter_list(&self, meta: &FilterListMeta) -> Result<()> {
        self.conn.execute(
            "INSERT INTO dns_filter_lists(id, url, etag, last_modified, fetched_at, bytes, domains, sha256)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
               url = excluded.url,
               etag = excluded.etag,
               last_modified = excluded.last_modified,
               fetched_at = excluded.fetched_at,
               bytes = excluded.bytes,
               domains = excluded.domains,
               sha256 = excluded.sha256",
            params![
                meta.id,
                meta.url,
                meta.etag,
                meta.last_modified,
                meta.fetched_at as i64,
                meta.bytes as i64,
                meta.domains as i64,
                meta.sha256
            ],
        )?;
        Ok(())
    }

    pub fn custom_resolvers(&self) -> Result<Vec<CustomResolverRow>> {
        let mut statement = self.conn.prepare(
            "SELECT id, name, protocol, endpoint, hostname, bootstrap_v4, bootstrap_v6, updated_at
             FROM dns_custom_resolvers ORDER BY name",
        )?;
        let rows = statement.query_map([], |row| {
            let v4: String = row.get(5)?;
            let v6: String = row.get(6)?;
            Ok(CustomResolverRow {
                id: row.get(0)?,
                name: row.get(1)?,
                protocol: row.get(2)?,
                endpoint: row.get(3)?,
                hostname: row.get(4)?,
                bootstrap_v4: serde_json::from_str(&v4).unwrap_or_default(),
                bootstrap_v6: serde_json::from_str(&v6).unwrap_or_default(),
                updated_at: row.get::<_, i64>(7)? as u64,
            })
        })?;
        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    pub fn save_custom_resolver(&self, resolver: &CustomResolverRow) -> Result<()> {
        let v4 = serde_json::to_string(&resolver.bootstrap_v4)?;
        let v6 = serde_json::to_string(&resolver.bootstrap_v6)?;
        self.conn.execute(
            "INSERT INTO dns_custom_resolvers(id, name, protocol, endpoint, hostname, bootstrap_v4, bootstrap_v6, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               protocol = excluded.protocol,
               endpoint = excluded.endpoint,
               hostname = excluded.hostname,
               bootstrap_v4 = excluded.bootstrap_v4,
               bootstrap_v6 = excluded.bootstrap_v6,
               updated_at = excluded.updated_at",
            params![
                resolver.id,
                resolver.name,
                resolver.protocol,
                resolver.endpoint,
                resolver.hostname,
                v4,
                v6,
                resolver.updated_at as i64
            ],
        )?;
        Ok(())
    }

    pub fn delete_custom_resolver(&self, id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM dns_custom_resolvers WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

    pub fn action(&self, domain: &str) -> Result<Option<String>> {
        let Some(domain) = normalize_domain(domain) else {
            return Ok(None);
        };
        self.conn
            .query_row(
                "SELECT action FROM dns_overrides WHERE domain = ?1",
                params![domain],
                |row| row.get(0),
            )
            .optional()
            .context("reading DNS override")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_overrides_in_sqlite() {
        let directory = tempfile::tempdir().unwrap();
        let store = OverrideStore::open(directory.path()).unwrap();
        store.set("ads.example.com", false, 10).unwrap();
        store.set("safe.example.com", true, 11).unwrap();
        let (allow, block) = store.load_filter_data().unwrap();
        assert_eq!(allow, vec!["safe.example.com".to_string()]);
        assert_eq!(block, vec!["ads.example.com".to_string()]);
        store.set("Ads.Example.com", true, 12).unwrap();
        assert_eq!(
            store.action("ads.example.com").unwrap().as_deref(),
            Some("allow")
        );
        store.remove("ads.example.com").unwrap();
        assert!(store.action("ads.example.com").unwrap().is_none());
    }
}

#[cfg(test)]
mod filter_store_tests {
    use super::*;

    #[test]
    fn removes_legacy_google_analytics_allow_once() {
        let directory = tempfile::tempdir().unwrap();
        {
            let store = OverrideStore::open(directory.path()).unwrap();
            store.set("google-analytics.com", true, 10).unwrap();
            store
                .conn
                .execute("DELETE FROM dns_meta WHERE key = 'cleanup_ga_v1'", [])
                .unwrap();
        }
        let store = OverrideStore::open(directory.path()).unwrap();
        assert!(store.action("google-analytics.com").unwrap().is_none());
        store.set("google-analytics.com", true, 20).unwrap();
        let reopened = OverrideStore::open(directory.path()).unwrap();
        assert_eq!(
            reopened.action("google-analytics.com").unwrap().as_deref(),
            Some("allow")
        );
    }

    #[test]
    fn persists_filter_metadata_and_custom_resolvers() {
        let directory = tempfile::tempdir().unwrap();
        let store = OverrideStore::open(directory.path()).unwrap();
        store
            .save_filter_list(&FilterListMeta {
                id: "pro_mini".into(),
                url: "https://example/pro.mini.txt".into(),
                etag: "\"etag\"".into(),
                last_modified: "today".into(),
                fetched_at: 1,
                bytes: 2,
                domains: 3,
                sha256: "hash".into(),
            })
            .unwrap();
        let meta = store.filter_list("pro_mini").unwrap().unwrap();
        assert_eq!(meta.domains, 3);
        store
            .save_filter_settings(&FilterSettings {
                base_tier: "pro_mini".into(),
                tif_tier: "tif_mini".into(),
                active_vft: "/tmp/filter.vft".into(),
                compiled_count: 100,
                vft_bytes: 200,
                updated_at: 3,
                load_ms: 4,
            })
            .unwrap();
        assert_eq!(store.filter_settings().unwrap().compiled_count, 100);
        let resolver = CustomResolverRow {
            id: "abcdef0123456789".into(),
            name: "Test".into(),
            protocol: "doh".into(),
            endpoint: "https://dns.example/q".into(),
            hostname: "dns.example".into(),
            bootstrap_v4: vec!["203.0.113.53".into()],
            bootstrap_v6: Vec::new(),
            updated_at: 4,
        };
        store.save_custom_resolver(&resolver).unwrap();
        assert_eq!(store.custom_resolvers().unwrap().len(), 1);
        store.delete_custom_resolver(&resolver.id).unwrap();
        assert!(store.custom_resolvers().unwrap().is_empty());
    }
}
