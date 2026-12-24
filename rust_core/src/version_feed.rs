use std::time::Duration;

use base64::Engine as _;
use ed25519_dalek::{Signature, VerifyingKey};
use reqwest::header::{CACHE_CONTROL, DATE};
use reqwest::StatusCode;
use serde::Deserialize;

const VERSION_MIRROR_TIMEOUT: Duration = Duration::from_millis(4_000);
const MAX_VERSION_BYTES: usize = 131_072;
const MAX_SIG_BYTES: usize = 4_096;

#[derive(Debug, Deserialize)]
struct VersionFields {
    latest_version: String,
    #[serde(default)]
    latest_build: Option<u32>,
    #[serde(default)]
    deadline_utc: Option<String>,
}

#[derive(Debug, Clone)]
pub struct VersionFeedOutcome {
    pub verified: bool,
    pub source_url: Option<String>,
    pub latest_version: Option<String>,
    pub latest_build: Option<u32>,
    pub deadline_utc: Option<String>,
    pub date_header: Option<String>,
    pub mirror_errors: Vec<String>,
}

pub fn version_signature_url(url: &str) -> String {
    if let Some(stripped) = url.strip_suffix(".json") {
        format!("{stripped}.sig")
    } else {
        format!("{url}.sig")
    }
}

pub fn parse_http_date_ms(value: &str) -> Option<i64> {
    let trimmed = value.trim();
    if let Ok(dt) = chrono::DateTime::parse_from_rfc2822(trimmed) {
        return Some(dt.timestamp_millis());
    }
    chrono::NaiveDateTime::parse_from_str(trimmed, "%a, %d %b %Y %H:%M:%S GMT")
        .ok()
        .map(|nd| nd.and_utc().timestamp_millis())
}

pub fn verify_version_signature(body: &[u8], signature_b64: &str, public_key_hex: &str) -> bool {
    let Ok(pk_bytes) = hex::decode(public_key_hex.trim()) else {
        return false;
    };
    let Ok(pk_arr): Result<[u8; 32], _> = pk_bytes.try_into() else {
        return false;
    };
    let Ok(vk) = VerifyingKey::from_bytes(&pk_arr) else {
        return false;
    };
    let Ok(sig_bytes) = base64::engine::general_purpose::STANDARD.decode(signature_b64.trim())
    else {
        return false;
    };
    let Ok(sig) = Signature::from_slice(&sig_bytes) else {
        return false;
    };
    vk.verify_strict(body, &sig).is_ok()
}

pub fn direct_client(timeout: Duration) -> reqwest::Result<reqwest::Client> {
    crate::crypto::ensure_provider();
    reqwest::Client::builder()
        .no_proxy()
        .timeout(timeout)
        .connect_timeout(timeout.min(Duration::from_millis(2_000)))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("VspDirect/", env!("CARGO_PKG_VERSION")))
        .build()
}

pub async fn fetch_version_multi_mirror() -> VersionFeedOutcome {
    fetch_version_with_mirrors(
        crate::integrity_registry::version_mirrors(),
        crate::integrity_registry::version_public_key_hex(),
    )
    .await
}

pub async fn fetch_version_multi_mirror_budgeted(
    per_mirror_timeout: Duration,
    overall_budget: Duration,
) -> VersionFeedOutcome {
    let mirrors = crate::integrity_registry::version_mirrors();
    let pk = crate::integrity_registry::version_public_key_hex();
    let client = match direct_client(per_mirror_timeout) {
        Ok(client) => client,
        Err(error) => {
            return VersionFeedOutcome {
                verified: false,
                source_url: None,
                latest_version: None,
                latest_build: None,
                deadline_utc: None,
                date_header: None,
                mirror_errors: vec![format!("client init failed: {error}")],
            };
        }
    };
    let mut errors = Vec::new();
    let run = async {
        for mirror in &mirrors {
            match fetch_one(&client, mirror, &pk).await {
                Ok(ok) => {
                    return Some(VersionFeedOutcome {
                        verified: true,
                        source_url: Some(mirror.clone()),
                        latest_version: Some(ok.0.latest_version),
                        latest_build: ok.0.latest_build,
                        deadline_utc: ok.0.deadline_utc,
                        date_header: Some(ok.1),
                        mirror_errors: Vec::new(),
                    });
                }
                Err(reason) => {
                    errors.push(format!("{mirror} -> {reason}"));
                }
            }
        }
        None
    };
    if let Ok(found) = tokio::time::timeout(overall_budget, run).await {
        if let Some(mut outcome) = found {
            outcome.mirror_errors = std::mem::take(&mut errors);
            return outcome;
        }
    } else {
        errors.push(format!(
            "overall version.json mirror budget {} ms exceeded",
            overall_budget.as_millis()
        ));
    }
    VersionFeedOutcome {
        verified: false,
        source_url: None,
        latest_version: None,
        latest_build: None,
        deadline_utc: None,
        date_header: None,
        mirror_errors: errors,
    }
}

async fn fetch_version_with_mirrors(
    mirrors: Vec<String>,
    public_key_hex: String,
) -> VersionFeedOutcome {
    let client = match direct_client(VERSION_MIRROR_TIMEOUT) {
        Ok(client) => client,
        Err(error) => {
            return VersionFeedOutcome {
                verified: false,
                source_url: None,
                latest_version: None,
                latest_build: None,
                deadline_utc: None,
                date_header: None,
                mirror_errors: vec![format!("client init failed: {error}")],
            };
        }
    };
    fetch_with_client(&client, &mirrors, &public_key_hex).await
}

async fn fetch_with_client(
    client: &reqwest::Client,
    mirrors: &[String],
    public_key_hex: &str,
) -> VersionFeedOutcome {
    let mut errors = Vec::new();
    for mirror in mirrors {
        match fetch_one(client, mirror, public_key_hex).await {
            Ok(ok) => {
                return VersionFeedOutcome {
                    verified: true,
                    source_url: Some(mirror.clone()),
                    latest_version: Some(ok.0.latest_version),
                    latest_build: ok.0.latest_build,
                    deadline_utc: ok.0.deadline_utc,
                    date_header: Some(ok.1),
                    mirror_errors: errors,
                };
            }
            Err(reason) => {
                errors.push(format!("{mirror} -> {reason}"));
            }
        }
    }
    VersionFeedOutcome {
        verified: false,
        source_url: None,
        latest_version: None,
        latest_build: None,
        deadline_utc: None,
        date_header: None,
        mirror_errors: errors,
    }
}

async fn fetch_one(
    client: &reqwest::Client,
    url: &str,
    public_key_hex: &str,
) -> Result<(VersionFields, String), String> {
    let response = client
        .get(url)
        .header(CACHE_CONTROL, "no-cache")
        .send()
        .await
        .map_err(|error| {
            if error.is_timeout() {
                "timeout".to_string()
            } else {
                let lower = error.to_string().to_ascii_lowercase();
                if lower.contains("tls") || lower.contains("certificate") {
                    format!("TLS error: {error}")
                } else {
                    format!("network: {error}")
                }
            }
        })?;
    if response.status() != StatusCode::OK {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }
    let date_header = response
        .headers()
        .get(DATE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
        .ok_or_else(|| "missing HTTP Date header".to_string())?;
    if parse_http_date_ms(&date_header).is_none() {
        return Err("invalid HTTP Date header".into());
    }
    let body = response
        .bytes()
        .await
        .map_err(|error| format!("body read failed: {error}"))?;
    if body.len() > MAX_VERSION_BYTES {
        return Err("version.json exceeds size limit".into());
    }
    let sig_url = version_signature_url(url);
    let sig_response = client
        .get(&sig_url)
        .header(CACHE_CONTROL, "no-cache")
        .send()
        .await
        .map_err(|error| {
            if error.is_timeout() {
                "sig timeout".to_string()
            } else {
                format!("sig network: {error}")
            }
        })?;
    if !sig_response.status().is_success() {
        return Err(format!("sig HTTP {}", sig_response.status().as_u16()));
    }
    let sig_bytes = sig_response
        .bytes()
        .await
        .map_err(|error| format!("sig body read failed: {error}"))?;
    if sig_bytes.len() > MAX_SIG_BYTES {
        return Err("version.sig exceeds size limit".into());
    }
    let sig_text =
        String::from_utf8(sig_bytes.to_vec()).map_err(|_| "version.sig not UTF-8".to_string())?;
    let sig_trimmed = sig_text.trim();
    if !verify_version_signature(&body, sig_trimmed, public_key_hex) {
        return Err("Ed25519 signature invalid".into());
    }
    let fields: VersionFields = serde_json::from_slice(&body)
        .map_err(|error| format!("version.json parse failed: {error}"))?;
    if fields.latest_version.trim().is_empty() {
        return Err("version.json missing latest_version".into());
    }
    Ok((fields, date_header))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn prod_fixtures() -> (Vec<u8>, String) {
        let body = include_bytes!("../../version.json").to_vec();
        let sig = String::from_utf8(include_bytes!("../../version.sig").to_vec())
            .unwrap()
            .trim()
            .to_string();
        (body, sig)
    }

    #[test]
    fn signature_url_and_http_date_parsing() {
        assert_eq!(
            version_signature_url("https://example.com/a/version.json"),
            "https://example.com/a/version.sig"
        );
        assert_eq!(
            version_signature_url("https://example.com/a/version"),
            "https://example.com/a/version.sig"
        );
        assert_eq!(
            parse_http_date_ms("Wed, 23 Dec 2026 17:14:22 GMT"),
            Some(1_798_046_062_000)
        );
        assert_eq!(parse_http_date_ms("garbage"), None);
    }

    #[test]
    fn production_signature_verifies_and_tamper_fails() {
        let (body, sig) = prod_fixtures();
        let pk = crate::integrity_registry::version_public_key_hex();
        assert!(verify_version_signature(&body, &sig, &pk));
        assert!(!verify_version_signature(b"{}tampered", &sig, &pk));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn multi_mirror_skips_404_and_bad_sig_and_uses_verified_mirror() {
        let (body, sig) = prod_fixtures();
        let pk = crate::integrity_registry::version_public_key_hex();
        let bad_l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let bad_addr = bad_l.local_addr().unwrap();
        let body_b = body.clone();
        let bad_task = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = bad_l.accept().await else {
                    break;
                };
                let mut b = [0u8; 1024];
                let n = stream.read(&mut b).await.unwrap_or(0);
                let text = String::from_utf8_lossy(&b[..n]);
                if text.starts_with("GET /m1/") {
                    let r =
                        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    let _ = stream.write_all(r.as_bytes()).await;
                } else {
                    let payload: &[u8] = if text.contains(".sig") {
                        b"AAAA"
                    } else {
                        body_b.as_slice()
                    };
                    let h = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nDate: Wed, 23 Dec 2026 17:14:22 GMT\r\nConnection: close\r\n\r\n",
                        payload.len()
                    );
                    let _ = stream.write_all(h.as_bytes()).await;
                    let _ = stream.write_all(payload).await;
                }
            }
        });

        let good_l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let good_addr = good_l.local_addr().unwrap();
        let good_body = body.clone();
        let good_sig = sig.clone();
        let good_task = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = good_l.accept().await else {
                    break;
                };
                let mut b = [0u8; 1024];
                let n = stream.read(&mut b).await.unwrap_or(0);
                let text = String::from_utf8_lossy(&b[..n]);
                let payload: &[u8] = if text.contains(".sig") {
                    good_sig.as_bytes()
                } else {
                    good_body.as_slice()
                };
                let h = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nDate: Wed, 23 Dec 2026 17:14:22 GMT\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = stream.write_all(h.as_bytes()).await;
                let _ = stream.write_all(payload).await;
            }
        });

        let bad_url = format!("http://{bad_addr}/m1/version.json");
        let bad_sig_url = format!("http://{bad_addr}/m2/version.json");
        let good_url = format!("http://{good_addr}/version.json");
        let mirrors = vec![bad_url, bad_sig_url, good_url.clone()];
        let client = direct_client(Duration::from_secs(3)).unwrap();
        let outcome = fetch_with_client(&client, &mirrors, &pk).await;
        assert!(outcome.verified, "{:?}", outcome.mirror_errors);
        assert_eq!(outcome.source_url.as_deref(), Some(good_url.as_str()));
        assert_eq!(outcome.mirror_errors.len(), 2);
        assert!(outcome.mirror_errors[0].contains("HTTP 404"));
        assert!(outcome.mirror_errors[1].contains("Ed25519"));
        assert!(outcome.latest_version.is_some());
        bad_task.abort();
        good_task.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn all_mirrors_unreachable_returns_per_mirror_errors() {
        let pk = crate::integrity_registry::version_public_key_hex();
        let mirrors = vec![
            "http://127.0.0.1:1/version.json".to_string(),
            "http://127.0.0.1:2/version.json".to_string(),
        ];
        let client = direct_client(Duration::from_millis(800)).unwrap();
        let outcome = fetch_with_client(&client, &mirrors, &pk).await;
        assert!(!outcome.verified);
        assert!(outcome.source_url.is_none());
        assert_eq!(outcome.mirror_errors.len(), 2);
        assert!(outcome.mirror_errors.iter().all(|e| e.contains(" -> ")));
    }

    #[test]
    fn integrity_gate_accepts_official_mirror_urls_but_rejects_unlisted_domains() {
        let (body, sig) = prod_fixtures();
        let mirrors = crate::integrity_registry::version_mirrors();
        let now_ms = chrono::Utc::now().timestamp_millis();
        for url in &mirrors {
            let report = crate::integrity::verify_manifest(
                &body,
                &sig,
                now_ms,
                url,
                "1.1.0",
                Some(2),
                false,
                false,
            );
            assert_ne!(
                report.failure.as_deref(),
                Some("origin_mismatch"),
                "mirror {url} rejected"
            );
        }
        let rogue = crate::integrity::verify_manifest(
            &body,
            &sig,
            now_ms,
            "https://evil.example.com/version.json",
            "1.1.0",
            Some(2),
            false,
            false,
        );
        assert_eq!(rogue.failure.as_deref(), Some("origin_mismatch"));
    }
}
