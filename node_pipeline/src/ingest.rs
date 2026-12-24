use std::collections::BTreeMap;
use std::time::Duration;

use anyhow::Result;
use reqwest::Client;
use tokio::task::JoinSet;
use tokio::time::sleep;
use tracing::{info, warn};

use crate::config::{SourceKind, SourceSpec};
use crate::parse::{self, NodeDraft, ParseOutcome};

#[derive(Debug, Clone)]
pub struct SourceStat {
    pub id: String,
    pub kind: SourceKind,
    pub url: String,
    pub http_status: Option<u16>,
    pub bytes: usize,
    pub parsed: usize,
    pub invalid: u64,
    pub unsupported: u64,
    pub ignored: u64,
    pub limit_hit: bool,
    pub error: Option<String>,
}

pub struct IngestResult {
    pub drafts: Vec<NodeDraft>,
    pub stats: Vec<SourceStat>,
    pub parsed_total: usize,
    pub duplicates: usize,
    pub protocol_counts: BTreeMap<String, u64>,
}

struct SourceProduct {
    index: usize,
    stat: SourceStat,
    outcome: Option<ParseOutcome>,
}

pub async fn ingest(sources: &[SourceSpec], limit_per_source: usize) -> IngestResult {
    vpn_core::crypto::ensure_provider();
    let client = match Client::builder()
        .user_agent(concat!(
            "VesperDirectoryBot/",
            env!("CARGO_PKG_VERSION"),
            " (+https://github.com/)"
        ))
        .timeout(Duration::from_secs(240))
        .connect_timeout(Duration::from_secs(15))
        .gzip(false)
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            return IngestResult {
                drafts: Vec::new(),
                stats: sources
                    .iter()
                    .map(|source| failed_stat(source, format!("client init failed: {error}")))
                    .collect(),
                parsed_total: 0,
                duplicates: 0,
                protocol_counts: BTreeMap::new(),
            }
        }
    };

    let mut tasks = JoinSet::new();
    for (index, source) in sources.iter().cloned().enumerate() {
        let client = client.clone();
        tasks.spawn(async move {
            let product = ingest_source(&client, index, &source, limit_per_source).await;
            product
        });
    }

    let mut slots: Vec<Option<SourceProduct>> = (0..sources.len()).map(|_| None).collect();
    while let Some(joined) = tasks.join_next().await {
        match joined {
            Ok(product) => {
                let index = product.index;
                slots[index] = Some(product);
            }
            Err(error) => warn!(%error, "source worker crashed"),
        }
    }

    let mut drafts = Vec::new();
    let mut stats = Vec::new();
    let mut protocol_counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut parsed_total = 0usize;

    for (index, source) in sources.iter().enumerate() {
        let product = slots[index].take().unwrap_or_else(|| SourceProduct {
            index,
            stat: failed_stat(source, "source worker did not return".into()),
            outcome: None,
        });
        if let Some(outcome) = product.outcome {
            parsed_total += outcome.nodes.len();
            for (protocol, count) in &outcome.protocol_counts {
                *protocol_counts.entry(protocol.clone()).or_default() += count;
            }
            drafts.extend(outcome.nodes);
        }
        stats.push(product.stat);
    }

    let raw_len = drafts.len();
    let (drafts, duplicates) = parse::dedupe(drafts);
    info!(
        parsed = raw_len,
        unique = drafts.len(),
        duplicates,
        "ingestion complete"
    );

    IngestResult {
        drafts,
        stats,
        parsed_total,
        duplicates,
        protocol_counts,
    }
}

fn failed_stat(source: &SourceSpec, error: String) -> SourceStat {
    SourceStat {
        id: source.id.clone(),
        kind: source.kind,
        url: source.url.clone(),
        http_status: None,
        bytes: 0,
        parsed: 0,
        invalid: 0,
        unsupported: 0,
        ignored: 0,
        limit_hit: false,
        error: Some(error),
    }
}

async fn ingest_source(
    client: &Client,
    index: usize,
    source: &SourceSpec,
    limit: usize,
) -> SourceProduct {
    let mut status = None;
    let mut last_error = None;

    for attempt in 0..2u32 {
        match fetch_once(client, source).await {
            Ok((http_status, body)) => {
                let allowed = match source.protocol_filter() {
                    Ok(allowed) => allowed,
                    Err(error) => {
                        return SourceProduct {
                            index,
                            stat: SourceStat {
                                id: source.id.clone(),
                                kind: source.kind,
                                url: source.url.clone(),
                                http_status: Some(http_status),
                                bytes: body.len(),
                                parsed: 0,
                                invalid: 0,
                                unsupported: 0,
                                ignored: 0,
                                limit_hit: false,
                                error: Some(format!("{error:#}")),
                            },
                            outcome: None,
                        };
                    }
                };
                match parse::parse_feed(
                    &body,
                    source.kind,
                    limit,
                    &source.id,
                    index,
                    allowed.as_ref(),
                ) {
                    Ok(outcome) => {
                        info!(
                            source = %source.id,
                            bytes = body.len(),
                            parsed = outcome.nodes.len(),
                            unsupported = outcome.unsupported,
                            invalid = outcome.invalid,
                            "source parsed"
                        );
                        return SourceProduct {
                            index,
                            stat: SourceStat {
                                id: source.id.clone(),
                                kind: source.kind,
                                url: source.url.clone(),
                                http_status: Some(http_status),
                                bytes: body.len(),
                                parsed: outcome.nodes.len(),
                                invalid: outcome.invalid,
                                unsupported: outcome.unsupported,
                                ignored: outcome.ignored,
                                limit_hit: outcome.limit_hit,
                                error: None,
                            },
                            outcome: Some(outcome),
                        };
                    }
                    Err(error) => {
                        let message = format!("{error:#}");
                        warn!(source = %source.id, %message, "source parse failed");
                        return SourceProduct {
                            index,
                            stat: SourceStat {
                                id: source.id.clone(),
                                kind: source.kind,
                                url: source.url.clone(),
                                http_status: Some(http_status),
                                bytes: body.len(),
                                parsed: 0,
                                invalid: 1,
                                unsupported: 0,
                                ignored: 0,
                                limit_hit: false,
                                error: Some(message),
                            },
                            outcome: None,
                        };
                    }
                }
            }
            Err((http_status, error)) => {
                status = http_status.or(status);
                last_error = Some(error);
                if attempt < 1 && http_status.is_none_or(|code| code >= 500) {
                    sleep(Duration::from_millis(250 * u64::from(attempt + 1))).await;
                    continue;
                }
                break;
            }
        }
    }

    let error = last_error.unwrap_or_else(|| "source fetch failed".into());
    warn!(source = %source.id, %error, "source unavailable");
    let mut stat = failed_stat(source, error);
    stat.http_status = status;
    SourceProduct {
        index,
        stat,
        outcome: None,
    }
}

async fn fetch_once(
    client: &Client,
    source: &SourceSpec,
) -> Result<(u16, Vec<u8>), (Option<u16>, String)> {
    let response = client
        .get(&source.url)
        .timeout(Duration::from_secs(source.timeout_secs))
        .send()
        .await
        .map_err(|error| (None, format!("{error:#}")))?;
    let status = response.status();
    let code = status.as_u16();
    if !status.is_success() {
        return Err((Some(code), format!("HTTP {code}")));
    }
    if let Some(length) = response.content_length() {
        if length > source.max_bytes as u64 {
            return Err((
                Some(code),
                format!(
                    "response content-length {length} exceeds {}",
                    source.max_bytes
                ),
            ));
        }
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| (Some(code), format!("body read failed: {error:#}")))?;
    if bytes.len() > source.max_bytes {
        return Err((
            Some(code),
            format!("response {} exceeds cap {}", bytes.len(), source.max_bytes),
        ));
    }
    Ok((code, bytes.to_vec()))
}
