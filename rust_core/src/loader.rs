use std::io::Read;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use flate2::read::GzDecoder;
use reqwest::header::{HeaderMap, ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED};
use reqwest::{StatusCode, Url};

use crate::manifest::{self, Manifest};
use crate::models::DirectoryLoad;
use crate::runtime;
use crate::store::Store;

const MAX_MANIFEST_BYTES: usize = 4 * 1024 * 1024;
const MAX_SIGNATURE_BYTES: usize = 4 * 1024;
const FETCH_TIMEOUT: Duration = Duration::from_secs(25);
const MIRROR_TIMEOUT: Duration = Duration::from_secs(4);
const HTTP_URL_KEY: &str = "manifest.http.url";
const HTTP_ETAG_KEY: &str = "manifest.http.etag";
const HTTP_LAST_MODIFIED_KEY: &str = "manifest.http.last_modified";

struct FetchedDirectory {
    body: Vec<u8>,
    signature: String,
    manifest: Manifest,
    fetched_at: u64,
    etag: Option<String>,
    last_modified: Option<String>,
    bytes: u64,
}

enum ManifestFetch {
    NotModified,
    Changed {
        body: Vec<u8>,
        etag: Option<String>,
        last_modified: Option<String>,
    },
}

enum NetworkFetch {
    NotModified,
    Fetched(FetchedDirectory),
}

pub fn signature_url(manifest_url: &str) -> Result<Url> {
    let mut url =
        Url::parse(manifest_url).with_context(|| format!("invalid URL {manifest_url}"))?;
    let path = url.path().to_string();
    let directory = path.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
    url.set_path(&format!("{directory}/manifest.sig"));
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

fn client_with_timeout(timeout: Duration) -> Result<reqwest::Client> {
    crate::crypto::ensure_provider();
    Ok(reqwest::Client::builder()
        .user_agent(concat!("VspCore/", env!("CARGO_PKG_VERSION")))
        .timeout(timeout)
        .no_proxy()
        .build()?)
}

fn header_text(headers: &HeaderMap, name: reqwest::header::HeaderName) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

async fn fetch_manifest(
    client: &reqwest::Client,
    url: &Url,
    etag: Option<&str>,
    last_modified: Option<&str>,
) -> Result<ManifestFetch> {
    let mut request = client.get(url.clone());
    if let Some(etag) = etag {
        request = request.header(IF_NONE_MATCH, etag);
    }
    if let Some(last_modified) = last_modified {
        request = request.header(IF_MODIFIED_SINCE, last_modified);
    }
    let response = request.send().await?;
    if response.status() == StatusCode::NOT_MODIFIED {
        return Ok(ManifestFetch::NotModified);
    }
    if !response.status().is_success() {
        bail!("{} returned HTTP {}", url, response.status());
    }
    if let Some(length) = response.content_length() {
        if length > MAX_MANIFEST_BYTES as u64 {
            bail!("{} response exceeds {MAX_MANIFEST_BYTES} bytes", url);
        }
    }
    let etag = header_text(response.headers(), ETAG);
    let last_modified = header_text(response.headers(), LAST_MODIFIED);
    let body = response.bytes().await?;
    if body.len() > MAX_MANIFEST_BYTES {
        bail!("{} response exceeds {MAX_MANIFEST_BYTES} bytes", url);
    }
    Ok(ManifestFetch::Changed {
        body: body.to_vec(),
        etag,
        last_modified,
    })
}

async fn fetch_small(client: &reqwest::Client, url: &Url, limit: usize) -> Result<Vec<u8>> {
    let response = client.get(url.clone()).send().await?;
    if !response.status().is_success() {
        bail!("{} returned HTTP {}", url, response.status());
    }
    if let Some(length) = response.content_length() {
        if length > limit as u64 {
            bail!("{} response exceeds {limit} bytes", url);
        }
    }
    let bytes = response.bytes().await?;
    if bytes.len() > limit {
        bail!("{} response exceeds {limit} bytes", url);
    }
    Ok(bytes.to_vec())
}

fn decode_body(body: Vec<u8>) -> Result<Vec<u8>> {
    if body.len() >= 2 && body[0] == 0x1f && body[1] == 0x8b {
        let decoder = GzDecoder::new(body.as_slice());
        let mut decoded = Vec::new();
        decoder
            .take(MAX_MANIFEST_BYTES as u64 + 1)
            .read_to_end(&mut decoded)
            .context("decompressing gzipped manifest")?;
        if decoded.len() > MAX_MANIFEST_BYTES {
            bail!("decompressed manifest exceeds {MAX_MANIFEST_BYTES} bytes");
        }
        Ok(decoded)
    } else {
        Ok(body)
    }
}

fn cached_http_meta(store: &Store, url: &str) -> Result<(Option<String>, Option<String>)> {
    if store.kv_get(HTTP_URL_KEY)?.as_deref() != Some(url) {
        return Ok((None, None));
    }
    Ok((
        store.kv_get(HTTP_ETAG_KEY)?,
        store.kv_get(HTTP_LAST_MODIFIED_KEY)?,
    ))
}

fn save_http_meta(
    store: &Store,
    url: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
) -> Result<()> {
    store.kv_set(HTTP_URL_KEY, url)?;
    match etag {
        Some(value) => store.kv_set(HTTP_ETAG_KEY, value)?,
        None => store.kv_delete(HTTP_ETAG_KEY)?,
    }
    match last_modified {
        Some(value) => store.kv_set(HTTP_LAST_MODIFIED_KEY, value)?,
        None => store.kv_delete(HTTP_LAST_MODIFIED_KEY)?,
    }
    Ok(())
}

async fn fetch_network(url: &str, store: &Store) -> Result<NetworkFetch> {
    fetch_network_with_timeout(url, store, FETCH_TIMEOUT).await
}

async fn fetch_network_with_timeout(
    url: &str,
    store: &Store,
    timeout: Duration,
) -> Result<NetworkFetch> {
    let manifest_url = Url::parse(url).with_context(|| format!("invalid URL {url}"))?;
    if manifest_url.scheme() != "https"
        && !(manifest_url.scheme() == "http"
            && matches!(manifest_url.host_str(), Some("127.0.0.1" | "localhost")))
    {
        bail!("directory URL must use HTTPS (loopback HTTP allowed for local verification)");
    }
    let signature_url = signature_url(url)?;
    let client = client_with_timeout(timeout)?;
    let (etag, last_modified) = cached_http_meta(store, url)?;
    let manifest_fetch = fetch_manifest(
        &client,
        &manifest_url,
        etag.as_deref(),
        last_modified.as_deref(),
    )
    .await?;
    let (body, etag, last_modified) = match manifest_fetch {
        ManifestFetch::NotModified => return Ok(NetworkFetch::NotModified),
        ManifestFetch::Changed {
            body,
            etag,
            last_modified,
        } => (body, etag, last_modified),
    };
    let signature_bytes = fetch_small(&client, &signature_url, MAX_SIGNATURE_BYTES).await?;
    let signature =
        String::from_utf8(signature_bytes).context("manifest signature is not valid UTF-8")?;
    let body = decode_body(body)?;
    let manifest = manifest::verify_signed_manifest(&body, &signature)
        .context("manifest signature verification failed")?;
    let fetched_at = crate::unix_now();
    let bytes = body.len() as u64 + signature.as_bytes().len() as u64;

    Ok(NetworkFetch::Fetched(FetchedDirectory {
        body,
        signature,
        manifest,
        fetched_at,
        etag,
        last_modified,
        bytes,
    }))
}

fn to_load(
    manifest: Manifest,
    url: String,
    fetched_at: u64,
    from_cache: bool,
    warning: Option<String>,
    http_status: Option<u16>,
    bytes: u64,
) -> DirectoryLoad {
    let stale = crate::unix_now() > manifest.expires_at;
    DirectoryLoad {
        manifest,
        url,
        fetched_at,
        from_cache,
        stale,
        warning,
        http_status,
        bytes,
    }
}

fn keep_newer_cached(
    url: &str,
    fetched_generated_at: u64,
    cached: Option<DirectoryLoad>,
) -> Option<DirectoryLoad> {
    let cached = cached?;
    if fetched_generated_at >= cached.manifest.generated_at {
        return None;
    }
    let mut kept = cached;
    kept.url = url.to_string();
    kept.http_status = Some(200);
    kept.bytes = 0;
    kept.from_cache = true;
    kept.warning = Some(
        "Directory mirror is older than the verified local copy; keeping the newer directory."
            .into(),
    );
    Some(kept)
}

pub async fn load(url: &str) -> Result<DirectoryLoad> {
    let store = runtime::store()?;
    let mut chain: Vec<String> = Vec::new();
    let primary = url.trim();
    if !primary.is_empty() {
        chain.push(primary.to_string());
    }
    let default_url = crate::default_manifest_url();
    let mirrors = crate::directory_mirrors();
    if primary == default_url || primary.is_empty() || !is_custom_source(primary, &mirrors) {
        for mirror in mirrors {
            if !chain.iter().any(|existing| existing == &mirror) {
                chain.push(mirror);
            }
        }
    }
    if chain.len() <= 1 {
        return load_with_store(url, store).await;
    }
    load_chain_with_store(&chain, store).await
}

fn is_custom_source(url: &str, mirrors: &[String]) -> bool {
    let default_url = crate::default_manifest_url();
    let default_host = default_url
        .split('/')
        .nth(2)
        .unwrap_or_default()
        .to_string();
    url != default_url
        && mirrors.iter().all(|mirror| mirror != url)
        && !url.contains(&default_host)
        && !url.to_ascii_lowercase().contains("vesper")
}

async fn load_chain_with_store(chain: &[String], store: &Store) -> Result<DirectoryLoad> {
    let mut errors = Vec::new();
    for url in chain {
        match fetch_network_with_timeout(url, store, MIRROR_TIMEOUT).await {
            Ok(NetworkFetch::Fetched(fetched)) => {
                let cached = load_cached_with_store(store).ok().flatten();
                if let Some(kept) = keep_newer_cached(url, fetched.manifest.generated_at, cached) {
                    return Ok(kept);
                }
                store.cache_manifest(
                    &fetched.body,
                    &fetched.signature,
                    url,
                    fetched.fetched_at,
                    &fetched.manifest.key_id,
                )?;
                save_http_meta(
                    store,
                    url,
                    fetched.etag.as_deref(),
                    fetched.last_modified.as_deref(),
                )?;
                return Ok(to_load(
                    fetched.manifest,
                    url.to_string(),
                    fetched.fetched_at,
                    false,
                    if errors.is_empty() {
                        None
                    } else {
                        Some(format!(
                            "Synced from mirror after {} unreachable source(s).",
                            errors.len()
                        ))
                    },
                    Some(200),
                    fetched.bytes,
                ));
            }
            Ok(NetworkFetch::NotModified) => match load_cached_with_store(store)? {
                Some(mut cached) => {
                    cached.url = url.to_string();
                    cached.from_cache = true;
                    cached.http_status = Some(304);
                    cached.bytes = 0;
                    cached.warning = None;
                    return Ok(cached);
                }
                None => errors.push(format!("{url}: 304 without a verified cache")),
            },
            Err(error) => errors.push(format!("{url}: {error:#}")),
        }
    }
    match load_cached_with_store(store) {
        Ok(Some(mut cached)) => {
            cached.warning = Some(format!(
                "Directory sync is offline; showing the last signature-verified copy. Retrying in the background. ({})",
                errors.join(" | ")
            ));
            cached.http_status = None;
            cached.bytes = 0;
            Ok(cached)
        }
        Ok(None) => Err(anyhow!(
            "no directory mirror could be reached: {}",
            errors.join(" | ")
        )),
        Err(cache_error) => Err(anyhow!(
            "no directory mirror could be reached ({}); cached directory is also unusable: {cache_error:#}",
            errors.join(" | ")
        )),
    }
}

async fn load_with_store(url: &str, store: &Store) -> Result<DirectoryLoad> {
    match fetch_network(url, store).await {
        Ok(NetworkFetch::Fetched(fetched)) => {
            let cached = load_cached_with_store(store).ok().flatten();
            if let Some(kept) = keep_newer_cached(url, fetched.manifest.generated_at, cached) {
                return Ok(kept);
            }
            store.cache_manifest(
                &fetched.body,
                &fetched.signature,
                url,
                fetched.fetched_at,
                &fetched.manifest.key_id,
            )?;
            save_http_meta(
                store,
                url,
                fetched.etag.as_deref(),
                fetched.last_modified.as_deref(),
            )?;
            Ok(to_load(
                fetched.manifest,
                url.to_string(),
                fetched.fetched_at,
                false,
                None,
                Some(200),
                fetched.bytes,
            ))
        }
        Ok(NetworkFetch::NotModified) => {
            let mut cached = load_cached_with_store(store)?
                .ok_or_else(|| anyhow!("server returned 304 but no verified cache exists"))?;
            cached.url = url.to_string();
            cached.from_cache = true;
            cached.http_status = Some(304);
            cached.bytes = 0;
            cached.warning = None;
            Ok(cached)
        }
        Err(network_error) => match load_cached_with_store(store) {
            Ok(Some(mut cached)) => {
                cached.warning = Some(format!(
                    "Live refresh failed ({network_error:#}). Showing the last signature-verified cache."
                ));
                cached.http_status = None;
                cached.bytes = 0;
                Ok(cached)
            }
            Ok(None) => Err(network_error),
            Err(cache_error) => Err(network_error.context(format!(
                "cached directory is also unusable: {cache_error:#}"
            ))),
        },
    }
}

pub fn load_seed(body: Vec<u8>, signature_bytes: Vec<u8>) -> Result<DirectoryLoad> {
    if body.len() > MAX_MANIFEST_BYTES {
        bail!("bundled manifest exceeds {MAX_MANIFEST_BYTES} bytes");
    }
    if signature_bytes.len() > MAX_SIGNATURE_BYTES {
        bail!("bundled signature exceeds {MAX_SIGNATURE_BYTES} bytes");
    }
    let signature =
        String::from_utf8(signature_bytes).context("bundled signature is not valid UTF-8")?;
    let manifest = manifest::verify_signed_manifest(&body, signature.trim())
        .context("bundled manifest signature verification failed")?;
    let fetched_at = crate::unix_now();
    let store = runtime::store()?;
    let cached = load_cached_with_store(&store).ok().flatten();
    let seed_is_newer = cached
        .as_ref()
        .map(|existing| manifest.generated_at > existing.manifest.generated_at)
        .unwrap_or(true);
    if seed_is_newer {
        store.cache_manifest(
            &body,
            signature.trim(),
            "asset://vesper/directory/manifest.json",
            fetched_at,
            &manifest.key_id,
        )?;
    }
    let from_cache = !seed_is_newer;
    let chosen = if from_cache {
        cached.map(|mut existing| {
            existing.warning = Some("Loaded the newer signature-verified cached directory.".into());
            existing
        })
    } else {
        None
    };
    Ok(chosen.unwrap_or_else(|| {
        to_load(
            manifest,
            "asset://vesper/directory/manifest.json".into(),
            fetched_at,
            true,
            Some("Loaded from the signed directory bundled in the APK.".into()),
            None,
            0,
        )
    }))
}

pub fn load_cached() -> Result<Option<DirectoryLoad>> {
    load_cached_with_store(runtime::store()?)
}

fn load_cached_with_store(store: &Store) -> Result<Option<DirectoryLoad>> {
    let Some(cached) = store.cached_manifest()? else {
        return Ok(None);
    };
    let manifest = manifest::verify_signed_manifest(&cached.body, &cached.signature)
        .context("cached manifest signature verification failed")?;
    if manifest.key_id != cached.key_id {
        return Err(anyhow!(
            "cached manifest key id does not match cache metadata"
        ));
    }
    Ok(Some(to_load(
        manifest,
        cached.source_url,
        cached.fetched_at,
        true,
        None,
        None,
        0,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn stale_mirror_never_replaces_newer_cached_directory() {
        let body = include_bytes!("../../app/assets/directory/manifest.json").to_vec();
        let sig =
            String::from_utf8(include_bytes!("../../app/assets/directory/manifest.sig").to_vec())
                .unwrap();
        let manifest = crate::manifest::verify_signed_manifest(&body, sig.trim()).unwrap();
        let newer = manifest.generated_at;
        let cached = to_load(
            manifest,
            "asset://vesper/directory/manifest.json".into(),
            1,
            true,
            None,
            None,
            0,
        );
        assert!(keep_newer_cached(
            "https://mirror.example/manifest.json",
            newer.saturating_sub(1),
            Some(cached.clone())
        )
        .is_some());
        assert!(keep_newer_cached(
            "https://mirror.example/manifest.json",
            newer,
            Some(cached.clone())
        )
        .is_none());
        assert!(keep_newer_cached(
            "https://mirror.example/manifest.json",
            newer + 1,
            Some(cached)
        )
        .is_none());
        assert!(keep_newer_cached("https://mirror.example/manifest.json", newer, None).is_none());
    }

    #[test]
    fn signature_url_is_a_sibling_of_manifest_json() {
        assert_eq!(
            signature_url("https://cdn.example.com/vpn/manifest.json")
                .unwrap()
                .as_str(),
            "https://cdn.example.com/vpn/manifest.sig"
        );
        assert_eq!(
            signature_url("https://cdn.example.com/manifest.json.gz")
                .unwrap()
                .as_str(),
            "https://cdn.example.com/manifest.sig"
        );
        assert_eq!(
            signature_url("https://cdn.example.com/vpn/manifest.json?token=1")
                .unwrap()
                .as_str(),
            "https://cdn.example.com/vpn/manifest.sig"
        );
    }

    #[test]
    fn gzip_bodies_are_decoded() {
        use flate2::write::GzEncoder;
        use flate2::Compression;
        use std::io::Write;

        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(b"{\"hello\":\"world\"}").unwrap();
        let compressed = encoder.finish().unwrap();
        assert_eq!(decode_body(compressed).unwrap(), b"{\"hello\":\"world\"}");
        assert_eq!(decode_body(b"plain".to_vec()).unwrap(), b"plain");
    }

    async fn respond(
        stream: &mut tokio::net::TcpStream,
        status: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) {
        let mut response = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\n", body.len());
        for (key, value) in headers {
            response.push_str(&format!("{key}: {value}\r\n"));
        }
        response.push_str("Connection: close\r\n\r\n");
        stream.write_all(response.as_bytes()).await.unwrap();
        stream.write_all(body).await.unwrap();
        stream.flush().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn mirror_chain_falls_back_past_a_broken_mirror_then_serves_cache() {
        let body = include_bytes!("../../app/assets/directory/manifest.json").to_vec();
        let signature = include_bytes!("../../app/assets/directory/manifest.sig").to_vec();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let signature_clone = signature.clone();
        let server = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    return;
                };
                let mut request = Vec::new();
                let mut buffer = [0u8; 2048];
                loop {
                    let read = stream.read(&mut buffer).await.unwrap_or(0);
                    if read == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..read]);
                    if request.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&request).to_ascii_lowercase();
                if text.contains("manifest.sig") {
                    respond(
                        &mut stream,
                        "200 OK",
                        &[("Content-Type", "text/plain")],
                        &signature_clone,
                    )
                    .await;
                } else {
                    respond(
                        &mut stream,
                        "200 OK",
                        &[("Content-Type", "application/json")],
                        &body,
                    )
                    .await;
                }
            }
        });

        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let broken = "http://127.0.0.1:1/manifest.json".to_string();
        let healthy = format!("http://127.0.0.1:{}/manifest.json", address.port());
        let chain = vec![broken.clone(), healthy.clone()];
        let loaded = load_chain_with_store(&chain, &store).await.unwrap();
        assert_eq!(loaded.url, healthy);
        assert_eq!(loaded.http_status, Some(200));
        assert!(!loaded.from_cache);
        assert!(loaded.warning.is_some());

        server.abort();
        let offline = vec![broken];
        let cached = load_chain_with_store(&offline, &store).await.unwrap();
        assert!(cached.from_cache);
        assert!(cached.warning.unwrap().contains("offline"));
        assert_eq!(cached.manifest.total_nodes, loaded.manifest.total_nodes);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn conditional_refresh_uses_etag_and_skips_signature_on_304() {
        let body = include_bytes!("../../app/assets/directory/manifest.json").to_vec();
        let signature = include_bytes!("../../app/assets/directory/manifest.sig").to_vec();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let manifest_requests = Arc::new(AtomicUsize::new(0));
        let signature_requests = Arc::new(AtomicUsize::new(0));
        let manifest_counter = manifest_requests.clone();
        let signature_counter = signature_requests.clone();
        let body_clone = body.clone();
        let signature_clone = signature.clone();
        let server = tokio::spawn(async move {
            for _ in 0..3 {
                let Ok((mut stream, _)) = listener.accept().await else {
                    return;
                };
                let mut request = Vec::new();
                let mut buffer = [0u8; 2048];
                loop {
                    let read = stream.read(&mut buffer).await.unwrap_or(0);
                    if read == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..read]);
                    if request.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
                let request_text = String::from_utf8_lossy(&request).to_ascii_lowercase();
                if request_text.contains("manifest.sig") {
                    signature_counter.fetch_add(1, Ordering::SeqCst);
                    respond(
                        &mut stream,
                        "200 OK",
                        &[("Content-Type", "text/plain")],
                        &signature_clone,
                    )
                    .await;
                } else if request_text.contains("if-none-match: \"vesper-test-v1\"") {
                    manifest_counter.fetch_add(1, Ordering::SeqCst);
                    respond(
                        &mut stream,
                        "304 Not Modified",
                        &[("ETag", "\"vesper-test-v1\"")],
                        b"",
                    )
                    .await;
                } else {
                    manifest_counter.fetch_add(1, Ordering::SeqCst);
                    respond(
                        &mut stream,
                        "200 OK",
                        &[
                            ("Content-Type", "application/json"),
                            ("ETag", "\"vesper-test-v1\""),
                        ],
                        &body_clone,
                    )
                    .await;
                }
            }
        });

        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let url = format!("http://127.0.0.1:{}/manifest.json", address.port());
        let first = load_with_store(&url, &store).await.unwrap();
        assert_eq!(first.http_status, Some(200));
        assert!(first.bytes > 0);
        let second = load_with_store(&url, &store).await.unwrap();
        assert_eq!(second.http_status, Some(304));
        assert_eq!(second.bytes, 0);
        assert_eq!(manifest_requests.load(Ordering::SeqCst), 2);
        assert_eq!(signature_requests.load(Ordering::SeqCst), 1);
        server.abort();
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn four_mirror_chain_falls_back_from_three_dead_mirrors_to_fourth() {
        let body = include_bytes!("../../app/assets/directory/manifest.json").to_vec();
        let signature = include_bytes!("../../app/assets/directory/manifest.sig").to_vec();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    return;
                };
                let mut request = Vec::new();
                let mut buffer = [0u8; 1024];
                loop {
                    let read = stream.read(&mut buffer).await.unwrap_or(0);
                    if read == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..read]);
                    if request.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&request);
                if text.contains("manifest.sig") {
                    respond(
                        &mut stream,
                        "200 OK",
                        &[("Content-Type", "text/plain")],
                        &signature,
                    )
                    .await;
                } else {
                    respond(
                        &mut stream,
                        "200 OK",
                        &[("Content-Type", "application/json")],
                        &body,
                    )
                    .await;
                }
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let chain = vec![
            "http://127.0.0.1:1/manifest.json".to_string(),
            "http://127.0.0.1:2/manifest.json".to_string(),
            "http://127.0.0.1:3/manifest.json".to_string(),
            format!("http://127.0.0.1:{}/manifest.json", address.port()),
        ];
        assert_eq!(crate::directory_mirrors().len(), 4);
        let loaded = load_chain_with_store(&chain, &store).await.unwrap();
        assert_eq!(loaded.url, chain[3]);
        assert_eq!(loaded.http_status, Some(200));
        assert!(!loaded.from_cache);
        server.abort();
    }
}
