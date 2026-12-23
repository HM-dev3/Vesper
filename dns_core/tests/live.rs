use std::sync::Arc;

use dns_core::presets;
use dns_core::upstream::{probe_query, NoopProtector, Target, UpstreamClient};
use dns_core::{race, RaceOptions};

fn query() -> Vec<u8> {
    probe_query("example.com")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_doh_cloudflare_resolves() {
    let preset = presets::find("cloudflare-fast").expect("preset");
    let client = UpstreamClient::new(Target::from_preset(preset), Arc::new(NoopProtector));
    let outcome = client.resolve(&query()).await.expect("Cloudflare DoH");
    assert!(outcome.protocol.starts_with("DoH"), "{}", outcome.protocol);
    assert!(outcome.wire.len() > 12);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_dot_cloudflare_resolves() {
    let preset = presets::find("cloudflare-fast").expect("preset");
    let mut target = Target::from_preset(preset);
    target.doh = None;
    target.udp = None;
    target.doq = None;
    let client = UpstreamClient::new(target, Arc::new(NoopProtector));
    let outcome = client.resolve(&query()).await.expect("Cloudflare DoT");
    assert_eq!(outcome.protocol, "DoT");
    assert!(outcome.wire.len() > 12);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_adguard_doq_or_honest_fallback() {
    let preset = presets::find("adguard-unfiltered").expect("preset");
    let client = UpstreamClient::new(Target::from_preset(preset), Arc::new(NoopProtector));
    let outcome = client.resolve(&query()).await.expect("AdGuard DoQ/DoH");
    assert!(
        outcome.protocol == "DoQ" || outcome.protocol == "DoH · fallback",
        "unexpected protocol {}",
        outcome.protocol
    );
    assert!(outcome.wire.len() > 12);
    eprintln!(
        "AdGuard live: {} via {} in {} ms",
        outcome.protocol, outcome.upstream_name, outcome.elapsed_ms
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn live_isp_racer_returns_real_measurements() {
    let results = race(RaceOptions {
        preset_ids: Vec::new(),
        direct_resolver: None,
        samples: 3,
    })
    .await
    .expect("racer");
    assert!(!results.is_empty());
    assert!(results.iter().any(|result| result.successes > 0));
    for result in &results {
        eprintln!(
            "{} | {} | median {:.1} ms | p95 {:.1} ms | jitter {:.1} ms | loss {:.0}%",
            result.label,
            result.protocol,
            result.median_ms,
            result.p95_ms,
            result.jitter_ms,
            result.loss_pct
        );
    }
}
