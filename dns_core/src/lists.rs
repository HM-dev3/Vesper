use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{bail, Context, Result};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use futures_util::StreamExt;
use sha2::{Digest, Sha256};

use crate::catalog::{self, CatalogEntry};
use crate::filter::{parse_rule, DomainFilter};
use crate::store::{FilterListMeta, FilterSettings, OverrideStore};

#[derive(Debug, Clone, Default)]
pub struct UpdateProgress {
    pub phase: String,
    pub message: String,
    pub downloaded_bytes: u64,
    pub processed_domains: u64,
    pub base_domains: u64,
    pub tif_domains: u64,
}

#[derive(Debug, Clone)]
pub struct UpdateSummary {
    pub base_tier: String,
    pub tif_tier: String,
    pub base_domains: u64,
    pub tif_domains: u64,
    pub compiled_domains: u64,
    pub duplicates_removed: u64,
    pub downloaded_bytes: u64,
    pub not_modified: bool,
    pub vft_bytes: u64,
    pub load_ms: u64,
    pub filter_ram_bytes: u64,
    pub active_vft: String,
    pub updated_at: u64,
}

pub async fn update_filter(
    data_dir: &Path,
    base_tier: &str,
    tif_tier: &str,
    progress: impl Fn(UpdateProgress),
) -> Result<UpdateSummary> {
    if !catalog::validate_base(base_tier) {
        bail!("unknown HaGeZi base tier {base_tier}");
    }
    if !catalog::validate_tif(tif_tier) {
        bail!("unknown HaGeZi TIF tier {tif_tier}");
    }
    let list_dir = data_dir.join("filters").join("lists");
    std::fs::create_dir_all(&list_dir)?;
    let (base_meta_existing, tif_meta_existing) = {
        let store = OverrideStore::open(data_dir)?;
        let base_meta = catalog::find(base_tier)
            .map(|entry| store.filter_list(entry.id))
            .transpose()?
            .flatten();
        let tif_meta = catalog::find(tif_tier)
            .map(|entry| store.filter_list(entry.id))
            .transpose()?
            .flatten();
        (base_meta, tif_meta)
    };
    crate::upstream::install_crypto();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(90))
        .user_agent("Vsp-DNS-Shield/0.1")
        .build()
        .context("building the list downloader")?;

    let mut downloaded_bytes = 0u64;
    let mut not_modified = true;
    let mut base_rules = HashSet::new();
    let mut base_allows = HashSet::new();
    let mut tif_rules = HashSet::new();
    let mut tif_allows = HashSet::new();
    let mut base_meta = None;
    let mut tif_meta = None;

    if let Some(entry) = catalog::find(base_tier) {
        progress(UpdateProgress {
            phase: "downloading_base".into(),
            message: format!("Fetching {}", entry.label),
            ..Default::default()
        });
        let result = fetch_list(
            &client,
            &list_dir,
            entry,
            base_meta_existing.as_ref(),
            &progress,
            "base",
        )
        .await?;
        downloaded_bytes += result.downloaded_bytes;
        not_modified &= result.not_modified;
        base_rules = result.blocks;
        base_allows = result.allows;
        base_meta = Some(result.meta);
    }

    if let Some(entry) = catalog::find(tif_tier) {
        progress(UpdateProgress {
            phase: "downloading_tif".into(),
            message: format!("Fetching {}", entry.label),
            ..Default::default()
        });
        let result = fetch_list(
            &client,
            &list_dir,
            entry,
            tif_meta_existing.as_ref(),
            &progress,
            "tif",
        )
        .await?;
        downloaded_bytes += result.downloaded_bytes;
        not_modified &= result.not_modified;
        tif_rules = result.blocks;
        tif_allows = result.allows;
        tif_meta = Some(result.meta);
    }

    let base_domains = base_rules.len() as u64 + base_allows.len() as u64;
    let tif_domains = tif_rules.len() as u64 + tif_allows.len() as u64;
    progress(UpdateProgress {
        phase: "compiling".into(),
        message: "Compiling the compact reversed-label trie".into(),
        downloaded_bytes,
        processed_domains: base_domains + tif_domains,
        base_domains,
        tif_domains,
    });

    let mut combined: Vec<(String, bool)> =
        Vec::with_capacity((base_domains + tif_domains) as usize);
    combined.extend(base_rules.into_iter().map(|domain| (domain, false)));
    combined.extend(base_allows.into_iter().map(|domain| (domain, true)));
    combined.extend(tif_rules.into_iter().map(|domain| (domain, false)));
    combined.extend(tif_allows.into_iter().map(|domain| (domain, true)));
    let filter = DomainFilter::from_parsed_rules(combined);
    let compiled_domains = filter.rules() as u64;
    let duplicates_removed = (base_domains + tif_domains).saturating_sub(compiled_domains);

    let filters_dir = data_dir.join("filters");
    std::fs::create_dir_all(&filters_dir)?;
    let active_vft = filters_dir.join("filter_active.vft");
    let save_started = Instant::now();
    let vft_bytes = filter.save_vft(&active_vft)?;
    let _save_ms = save_started.elapsed().as_millis() as u64;
    let load_started = Instant::now();
    let loaded = DomainFilter::load_vft(&active_vft).context("verifying the compiled VFT")?;
    let load_ms = load_started.elapsed().as_millis() as u64;
    if loaded.rules() as u64 != compiled_domains {
        bail!("compiled filter count changed after reload");
    }
    let filter_ram_bytes = loaded.approximate_bytes() as u64;
    let updated_at = crate::now_secs();

    let store = OverrideStore::open(data_dir)?;
    if let Some(meta) = base_meta {
        store.save_filter_list(&meta)?;
    }
    if let Some(meta) = tif_meta {
        store.save_filter_list(&meta)?;
    }
    let settings = FilterSettings {
        base_tier: base_tier.into(),
        tif_tier: tif_tier.into(),
        active_vft: active_vft.display().to_string(),
        compiled_count: compiled_domains,
        vft_bytes,
        updated_at,
        load_ms,
    };
    store.save_filter_settings(&settings)?;

    progress(UpdateProgress {
        phase: "ready".into(),
        message: format!(
            "{compiled_domains} domains · {} KB binary · {load_ms} ms cold load",
            vft_bytes / 1024
        ),
        downloaded_bytes,
        processed_domains: base_domains + tif_domains,
        base_domains,
        tif_domains,
    });

    Ok(UpdateSummary {
        base_tier: base_tier.into(),
        tif_tier: tif_tier.into(),
        base_domains,
        tif_domains,
        compiled_domains,
        duplicates_removed,
        downloaded_bytes,
        not_modified,
        vft_bytes,
        load_ms,
        filter_ram_bytes,
        active_vft: active_vft.display().to_string(),
        updated_at,
    })
}

struct FetchResult {
    blocks: HashSet<String>,
    allows: HashSet<String>,
    meta: FilterListMeta,
    downloaded_bytes: u64,
    not_modified: bool,
}

async fn fetch_list(
    client: &reqwest::Client,
    list_dir: &Path,
    entry: &CatalogEntry,
    existing_meta: Option<&FilterListMeta>,
    progress: &impl Fn(UpdateProgress),
    role: &str,
) -> Result<FetchResult> {
    let cache_path = list_dir.join(format!("{}.domains.gz", entry.id));
    let mut urls = vec![entry.primary];
    urls.extend_from_slice(entry.mirrors);
    let mut last_error = None;

    for url in urls {
        let conditional = existing_meta.filter(|meta| meta.url == url && !meta.etag.is_empty());
        let mut request = client.get(url);
        if let Some(meta) = conditional {
            request = request.header(reqwest::header::IF_NONE_MATCH, &meta.etag);
            if !meta.last_modified.is_empty() {
                request = request.header(reqwest::header::IF_MODIFIED_SINCE, &meta.last_modified);
            }
        }
        let response = match request.send().await {
            Ok(response) => response,
            Err(error) => {
                last_error = Some(format!("{url}: {error}"));
                continue;
            }
        };
        if response.status() == reqwest::StatusCode::NOT_MODIFIED {
            let (blocks, allows, domains) = read_list_cache(&cache_path)?;
            let meta = existing_meta.cloned().unwrap_or_default();
            progress(UpdateProgress {
                phase: format!("{role}_not_modified"),
                message: format!("{} · 304 Not Modified", entry.label),
                downloaded_bytes: 0,
                processed_domains: domains,
                base_domains: if role == "base" { domains } else { 0 },
                tif_domains: if role == "tif" { domains } else { 0 },
            });
            return Ok(FetchResult {
                blocks,
                allows,
                meta,
                downloaded_bytes: 0,
                not_modified: true,
            });
        }
        if !response.status().is_success() {
            last_error = Some(format!("{url}: HTTP {}", response.status()));
            continue;
        }
        let etag = header(&response, reqwest::header::ETAG);
        let last_modified = header(&response, reqwest::header::LAST_MODIFIED);
        let mut blocks = HashSet::new();
        let mut allows = HashSet::new();
        let mut downloaded = 0u64;
        let mut lines = 0u64;
        let mut pending = Vec::new();
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.context("streaming a HaGeZi list")?;
            downloaded += chunk.len() as u64;
            pending.extend_from_slice(&chunk);
            while let Some(index) = pending.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = pending.drain(..=index).collect();
                if let Some((domain, allow)) =
                    parse_rule(&String::from_utf8_lossy(&line[..line.len() - 1]))
                {
                    if allow {
                        allows.insert(domain);
                    } else {
                        blocks.insert(domain);
                    }
                }
                lines += 1;
            }
            if lines % 2000 == 0 {
                progress(UpdateProgress {
                    phase: format!("downloading_{role}"),
                    message: format!("{} · {lines} lines", entry.label),
                    downloaded_bytes: downloaded,
                    processed_domains: (blocks.len() + allows.len()) as u64,
                    base_domains: if role == "base" {
                        (blocks.len() + allows.len()) as u64
                    } else {
                        0
                    },
                    tif_domains: if role == "tif" {
                        (blocks.len() + allows.len()) as u64
                    } else {
                        0
                    },
                });
            }
        }
        if !pending.is_empty() {
            if let Some((domain, allow)) = parse_rule(&String::from_utf8_lossy(&pending)) {
                if allow {
                    allows.insert(domain);
                } else {
                    blocks.insert(domain);
                }
            }
        }
        if blocks.len() + allows.len() < 50 {
            last_error = Some(format!("{url}: list looked empty"));
            continue;
        }
        write_list_cache(&cache_path, &blocks, &allows)?;
        let domains = (blocks.len() + allows.len()) as u64;
        let meta = FilterListMeta {
            id: entry.id.into(),
            url: url.into(),
            etag,
            last_modified,
            fetched_at: crate::now_secs(),
            bytes: downloaded,
            domains,
            sha256: list_hash(&blocks, &allows),
        };
        progress(UpdateProgress {
            phase: format!("downloaded_{role}"),
            message: format!("{} · {domains} domains", entry.label),
            downloaded_bytes: downloaded,
            processed_domains: domains,
            base_domains: if role == "base" { domains } else { 0 },
            tif_domains: if role == "tif" { domains } else { 0 },
        });
        return Ok(FetchResult {
            blocks,
            allows,
            meta,
            downloaded_bytes: downloaded,
            not_modified: false,
        });
    }
    bail!(
        "all mirrors failed for {}: {}",
        entry.label,
        last_error.unwrap_or_else(|| "unknown error".into())
    )
}

fn header(response: &reqwest::Response, name: reqwest::header::HeaderName) -> String {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string()
}

fn read_list_cache(path: &Path) -> Result<(HashSet<String>, HashSet<String>, u64)> {
    if !path.is_file() {
        bail!("cached list is missing for a 304 response");
    }
    let file = std::fs::File::open(path)?;
    let mut decoder = GzDecoder::new(file);
    let mut text = String::new();
    decoder.read_to_string(&mut text)?;
    let mut blocks = HashSet::new();
    let mut allows = HashSet::new();
    for line in text.lines() {
        if let Some(domain) = line.strip_prefix('+') {
            allows.insert(domain.to_string());
        } else if !line.is_empty() {
            blocks.insert(line.to_string());
        }
    }
    let domains = (blocks.len() + allows.len()) as u64;
    Ok((blocks, allows, domains))
}

fn write_list_cache(path: &Path, blocks: &HashSet<String>, allows: &HashSet<String>) -> Result<()> {
    let temporary = path.with_extension("domains.tmp");
    let file = std::fs::File::create(&temporary)?;
    let mut encoder = GzEncoder::new(file, Compression::best());
    for domain in blocks {
        encoder.write_all(domain.as_bytes())?;
        encoder.write_all(b"\n")?;
    }
    for domain in allows {
        encoder.write_all(b"+")?;
        encoder.write_all(domain.as_bytes())?;
        encoder.write_all(b"\n")?;
    }
    let mut file = encoder.finish()?;
    file.flush()?;
    if std::fs::rename(&temporary, path).is_err() {
        let _ = std::fs::remove_file(path);
        std::fs::rename(&temporary, path)?;
    }
    Ok(())
}

fn list_hash(blocks: &HashSet<String>, allows: &HashSet<String>) -> String {
    let mut hasher = Sha256::new();
    let mut sorted: Vec<&String> = blocks.iter().chain(allows.iter()).collect();
    sorted.sort();
    for domain in sorted {
        hasher.update(domain.as_bytes());
        hasher.update(b"\n");
    }
    format!("{:x}", hasher.finalize())
}

pub fn cache_path(data_dir: &Path, id: &str) -> PathBuf {
    data_dir
        .join("filters")
        .join("lists")
        .join(format!("{id}.domains.gz"))
}
