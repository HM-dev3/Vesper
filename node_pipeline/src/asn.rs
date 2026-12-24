use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use vpn_core::diversity;

pub fn parse_cymru_origin_asn(txt: &str) -> Option<u32> {
    let line = txt
        .trim()
        .trim_matches('"')
        .lines()
        .next()?
        .trim()
        .to_string();
    let first = line.split('|').next()?.trim();
    let asn: u32 = first.parse().ok()?;
    (asn > 0).then_some(asn)
}

pub fn parse_cymru_as_org(txt: &str) -> Option<String> {
    let line = txt
        .trim()
        .trim_matches('"')
        .lines()
        .next()?
        .trim()
        .to_string();
    let org = line.rsplit('|').next()?.trim();
    if org.is_empty() {
        None
    } else {
        Some(org.to_string())
    }
}

pub fn reversed_ipv4(ip: &str) -> Option<String> {
    let octets: Vec<&str> = ip.trim().split('.').collect();
    if octets.len() != 4 || octets.iter().any(|part| part.parse::<u8>().is_err()) {
        return None;
    }
    Some(octets.into_iter().rev().collect::<Vec<_>>().join("."))
}

fn parse_doh_txt_json(bytes: &[u8]) -> Option<String> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    if value.get("Status").and_then(Value::as_u64) != Some(0) {
        return None;
    }
    let answers = value.get("Answer")?.as_array()?;
    for answer in answers {
        let data = answer.get("data").and_then(Value::as_str)?;
        let cleaned = data.replace('"', "");
        if cleaned.contains('|') {
            return Some(cleaned);
        }
    }
    answers.first().and_then(|answer| {
        answer
            .get("data")
            .and_then(Value::as_str)
            .map(|s| s.replace('"', ""))
    })
}

async fn query_txt_at(client: &reqwest::Client, endpoint: &str, name: &str) -> Option<String> {
    let response = client
        .get(endpoint)
        .query(&[("name", name), ("type", "TXT")])
        .header(reqwest::header::ACCEPT, "application/dns-json")
        .timeout(Duration::from_millis(3_500))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let bytes = response.bytes().await.ok()?;
    parse_doh_txt_json(&bytes)
}

async fn query_txt(client: &reqwest::Client, name: &str) -> Option<String> {
    if let Some(text) = query_txt_at(client, "https://dns.google/resolve", name).await {
        return Some(text);
    }
    query_txt_at(client, "https://cloudflare-dns.com/dns-query", name).await
}

pub async fn classify_exit_ips(ips: Vec<String>) -> HashMap<String, (String, bool)> {
    vpn_core::crypto::ensure_provider();
    let unique: BTreeSet<String> = ips
        .into_iter()
        .map(|ip| ip.trim().to_string())
        .filter(|ip| !ip.is_empty() && ip.parse::<std::net::Ipv4Addr>().is_ok())
        .collect();
    let mut out: HashMap<String, (String, bool)> = HashMap::new();
    for ip in &unique {
        out.insert(
            ip.clone(),
            diversity::static_asn_group(ip).unwrap_or_else(|| (format!("ip:{ip}"), false)),
        );
    }
    let client = match reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(4))
        .user_agent("VesperASNClassifier/1.0")
        .build()
    {
        Ok(client) => Arc::new(client),
        Err(_) => return out,
    };
    let results = Arc::new(Mutex::new(out));
    let org_cache: Arc<Mutex<HashMap<u32, Option<String>>>> = Arc::new(Mutex::new(HashMap::new()));
    let semaphore = Arc::new(Semaphore::new(32));
    let mut set = JoinSet::new();

    for ip in unique {
        let permit_sem = semaphore.clone();
        let client = client.clone();
        let results = results.clone();
        let org_cache = org_cache.clone();
        set.spawn(async move {
            let Ok(_permit) = permit_sem.acquire().await else {
                return;
            };
            let Some(rev) = reversed_ipv4(&ip) else {
                return;
            };
            let origin_name = format!("{rev}.origin.asn.cymru.com");
            let Some(origin_txt) = query_txt(&client, &origin_name).await else {
                return;
            };
            let Some(asn) = parse_cymru_origin_asn(&origin_txt) else {
                return;
            };
            let cached = org_cache
                .lock()
                .ok()
                .and_then(|cache| cache.get(&asn).cloned());
            let org = match cached {
                Some(org) => org,
                None => {
                    let as_name = format!("AS{asn}.asn.cymru.com");
                    let found = query_txt(&client, &as_name)
                        .await
                        .and_then(|txt| parse_cymru_as_org(&txt));
                    if let Ok(mut cache) = org_cache.lock() {
                        cache.insert(asn, found.clone());
                    }
                    found
                }
            };
            let (group, mut throttled) = match org.as_deref() {
                Some(org_text) => diversity::format_asn_group(asn, org_text),
                None => (
                    format!("as{asn}"),
                    diversity::is_tspu_throttled_asn_number(asn),
                ),
            };
            if diversity::static_throttled_provider(&ip).is_some() {
                throttled = true;
            }
            if let Ok(mut map) = results.lock() {
                map.insert(ip, (group, throttled));
            }
        });
    }
    while set.join_next().await.is_some() {}
    results.lock().map(|map| map.clone()).unwrap_or_default()
}

pub async fn classify_exit_ips_cached(
    ips: Vec<String>,
    cache_path: &std::path::Path,
) -> HashMap<String, (String, bool)> {
    let mut cache: HashMap<String, (String, bool)> = std::fs::read(cache_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let wanted: std::collections::HashSet<String> = ips.iter().cloned().collect();
    let mut misses: Vec<String> = Vec::new();
    let mut out: HashMap<String, (String, bool)> = HashMap::new();
    for ip in ips {
        if let Some((group, throttled)) = cache.get(&ip) {
            let t = *throttled || diversity::static_throttled_provider(&ip).is_some();
            out.insert(ip, (group.clone(), t));
        } else {
            misses.push(ip);
        }
    }
    if !misses.is_empty() {
        let fetched = classify_exit_ips(misses).await;
        for (ip, val) in fetched {
            cache.insert(ip, val);
        }
        if let Ok(encoded) = serde_json::to_vec(&cache) {
            let _ = std::fs::write(cache_path, encoded);
        }
    }
    for (ip, val) in &cache {
        out.entry(ip.clone()).or_insert_with(|| val.clone());
    }
    out.retain(|k, _| wanted.contains(k));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cymru_txt_parsers_extract_asn_and_org() {
        assert_eq!(
            parse_cymru_origin_asn("24940 | 5.75.128.0/17 | DE | ripencc | 2012-06-11"),
            Some(24940)
        );
        assert_eq!(
            parse_cymru_origin_asn("\"13335 | 104.16.0.0/13 | US | arin\""),
            Some(13335)
        );
        assert_eq!(
            parse_cymru_as_org("24940 | DE | ripencc | 2002-04-25 | HETZNER-AS-D, DE"),
            Some("HETZNER-AS-D, DE".to_string())
        );
        assert_eq!(reversed_ipv4("5.75.128.9").as_deref(), Some("9.128.75.5"));
        assert_eq!(reversed_ipv4("not-ip"), None);
    }

    #[test]
    fn doh_json_parser_reads_txt_answer() {
        let body = br#"{"Status":0,"Answer":[{"name":"x","type":16,"data":"\"14061 | 167.71.0.0/16 | US | arin\""}]}"#;
        let text = parse_doh_txt_json(body).unwrap();
        assert_eq!(parse_cymru_origin_asn(&text), Some(14061));
        assert!(parse_doh_txt_json(br#"{"Status":3}"#).is_none());
    }

    #[test]
    fn asn_group_format_flags_throttled_provider() {
        assert_eq!(
            diversity::format_asn_group(24940, "HETZNER-AS-D, DE"),
            ("as24940:hetzner".to_string(), true)
        );
        assert_eq!(
            diversity::format_asn_group(14061, "DIGITALOCEAN-ASN"),
            ("as14061:digitalocean".to_string(), true)
        );
        assert_eq!(
            diversity::format_asn_group(12345, "Example Transit Ltd"),
            ("as12345".to_string(), false)
        );
    }
}
