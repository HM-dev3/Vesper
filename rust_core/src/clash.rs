use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde::Deserialize;

#[derive(Debug, Clone)]
pub struct ClashApiClient {
    client: reqwest::Client,
    base: String,
    secret: String,
}

#[derive(Debug, Clone, Default)]
pub struct ClashSnapshot {
    pub download_total: u64,
    pub upload_total: u64,
    pub memory_bytes: u64,
    pub active_connections: u32,
}

#[derive(Debug, Deserialize)]
struct ConnectionsResponse {
    #[serde(default)]
    #[serde(rename = "downloadTotal")]
    download_total: u64,
    #[serde(default)]
    #[serde(rename = "uploadTotal")]
    upload_total: u64,
    #[serde(default)]
    memory: u64,
    #[serde(default)]
    connections: Vec<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct VersionResponse {
    version: String,
}

#[derive(Debug, Deserialize)]
struct SelectorResponse {
    #[serde(default)]
    now: String,
}

impl ClashApiClient {
    pub fn new(port: u16, secret: &str) -> Result<Self> {
        crate::crypto::ensure_provider();
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(3))
            .build()
            .context("building Clash API client")?;
        Ok(Self {
            client,
            base: format!("http://127.0.0.1:{port}"),
            secret: secret.to_string(),
        })
    }

    fn request(&self, path: &str) -> reqwest::RequestBuilder {
        self.client
            .get(format!("{}{}", self.base, path))
            .bearer_auth(&self.secret)
    }

    pub async fn selector_now(&self, group: &str) -> Result<String> {
        let response = self.request(&format!("/proxies/{group}")).send().await?;
        if !response.status().is_success() {
            bail!("Clash API selector returned HTTP {}", response.status());
        }
        let parsed: SelectorResponse = response.json().await?;
        Ok(parsed.now)
    }

    pub async fn select(&self, group: &str, tag: &str) -> Result<()> {
        let response = self
            .client
            .put(format!("{}/proxies/{}", self.base, group))
            .bearer_auth(&self.secret)
            .json(&serde_json::json!({ "name": tag }))
            .timeout(Duration::from_millis(800))
            .send()
            .await?;
        if !response.status().is_success() {
            bail!("Clash API select returned HTTP {}", response.status());
        }
        Ok(())
    }

    pub async fn version(&self) -> Result<String> {
        let response = self.request("/version").send().await?;
        if !response.status().is_success() {
            bail!("Clash API /version returned HTTP {}", response.status());
        }
        let version: VersionResponse = response.json().await?;
        Ok(version.version)
    }

    pub async fn snapshot(&self) -> Result<ClashSnapshot> {
        let response = self.request("/connections").send().await?;
        if !response.status().is_success() {
            bail!("Clash API /connections returned HTTP {}", response.status());
        }
        let parsed: ConnectionsResponse = response
            .json()
            .await
            .context("parsing Clash API connections")?;
        Ok(ClashSnapshot {
            download_total: parsed.download_total,
            upload_total: parsed.upload_total,
            memory_bytes: parsed.memory,
            active_connections: u32::try_from(parsed.connections.len()).unwrap_or(u32::MAX),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn mock_server(secret: &'static str) -> (u16, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let mut buffer = [0u8; 2048];
                let read = socket.read(&mut buffer).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]).to_string();
                let authorized = request
                    .contains(&format!("authorization: Bearer {secret}").to_lowercase())
                    || request
                        .to_lowercase()
                        .contains(&format!("authorization: bearer {secret}"));
                let is_selector = request.starts_with("GET /proxies/proxy");
                let is_put = request.starts_with("PUT /proxies/proxy");
                let (status, body) = if !authorized {
                    ("401 Unauthorized", "{}")
                } else if is_selector {
                    ("200 OK", r#"{"name":"proxy","now":"node-1"}"#)
                } else if is_put {
                    ("204 No Content", "")
                } else {
                    (
                        "200 OK",
                        r#"{"connections":[{},{}],"downloadTotal":1200,"uploadTotal":300,"memory":5242880}"#,
                    )
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });
        (port, handle)
    }

    #[tokio::test]
    async fn bearer_auth_is_enforced_and_snapshots_parse() {
        let (port, handle) = mock_server("test-secret-1234567890").await;
        let client = ClashApiClient::new(port, "test-secret-1234567890").unwrap();
        let snapshot = client.snapshot().await.unwrap();
        assert_eq!(snapshot.download_total, 1200);
        assert_eq!(snapshot.upload_total, 300);
        assert_eq!(snapshot.memory_bytes, 5_242_880);
        assert_eq!(snapshot.active_connections, 2);

        let bad = ClashApiClient::new(port, "wrong-secret").unwrap();
        assert!(bad.snapshot().await.is_err());
        handle.abort();
    }

    #[tokio::test]
    async fn selector_reads_and_switches_are_authenticated() {
        let (port, handle) = mock_server("switch-secret-1234567890").await;
        let client = ClashApiClient::new(port, "switch-secret-1234567890").unwrap();
        assert_eq!(client.selector_now("proxy").await.unwrap(), "node-1");
        client.select("proxy", "node-2").await.unwrap();
        let bad = ClashApiClient::new(port, "wrong").unwrap();
        assert!(bad.select("proxy", "node-2").await.is_err());
        handle.abort();
    }
}
