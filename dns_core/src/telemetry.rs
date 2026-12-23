use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use serde::{Deserialize, Serialize};

pub const RING_CAPACITY: usize = 500;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryEvent {
    pub seq: u64,
    pub dns_id: u16,
    pub timestamp_ms: u64,
    pub domain: String,
    pub qtype: String,
    pub decision: String,
    pub latency_us: u64,
    pub protocol: String,
    pub upstream_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EngineSnapshot {
    pub seq: u64,
    pub phase: String,
    pub resolver_id: String,
    pub resolver_label: String,
    pub transport: String,
    pub upstream_name: String,
    pub queries: u64,
    pub blocked: u64,
    pub allowed_overrides: u64,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub forwarded: u64,
    pub errors: u64,
    pub cached_samples: u64,
    pub avg_cached_latency_us: u64,
    pub cache_hit_rate: f64,
    pub uptime_secs: u64,
    pub events: Vec<QueryEvent>,
}

pub struct RingBuffer {
    events: Mutex<VecDeque<QueryEvent>>,
    next_seq: AtomicU64,
}

impl RingBuffer {
    pub fn new() -> Self {
        Self {
            events: Mutex::new(VecDeque::with_capacity(RING_CAPACITY)),
            next_seq: AtomicU64::new(1),
        }
    }

    pub fn push(&self, mut event: QueryEvent) -> u64 {
        if let Ok(mut events) = self.events.lock() {
            let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
            event.seq = seq;
            if events.len() == RING_CAPACITY {
                events.pop_front();
            }
            events.push_back(event);
            seq
        } else {
            let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
            event.seq = seq;
            seq
        }
    }

    pub fn since(&self, seq: u64, limit: usize) -> Vec<QueryEvent> {
        if limit == 0 {
            return Vec::new();
        }
        let Ok(events) = self.events.lock() else {
            return Vec::new();
        };
        events
            .iter()
            .filter(|event| event.seq > seq)
            .take(limit)
            .cloned()
            .collect()
    }

    pub fn latest_seq(&self) -> u64 {
        self.next_seq.load(Ordering::Relaxed).saturating_sub(1)
    }
}

impl Default for RingBuffer {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Default)]
pub struct Counters {
    pub queries: AtomicU64,
    pub blocked: AtomicU64,
    pub allowed_overrides: AtomicU64,
    pub cache_hits: AtomicU64,
    pub cache_misses: AtomicU64,
    pub forwarded: AtomicU64,
    pub errors: AtomicU64,
    pub cached_samples: AtomicU64,
    pub cached_latency_us: AtomicU64,
}

impl Counters {
    pub fn record_cached(&self, latency_us: u64) {
        self.cache_hits.fetch_add(1, Ordering::Relaxed);
        self.cached_samples.fetch_add(1, Ordering::Relaxed);
        self.cached_latency_us
            .fetch_add(latency_us, Ordering::Relaxed);
    }

    pub fn record_forwarded(&self) {
        self.forwarded.fetch_add(1, Ordering::Relaxed);
        self.cache_misses.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_error(&self) {
        self.errors.fetch_add(1, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone)]
struct EngineMeta {
    phase: String,
    resolver_id: String,
    resolver_label: String,
    transport: String,
    upstream_name: String,
    started: Instant,
}

impl Default for EngineMeta {
    fn default() -> Self {
        Self {
            phase: "starting".into(),
            resolver_id: String::new(),
            resolver_label: String::new(),
            transport: String::new(),
            upstream_name: String::new(),
            started: Instant::now(),
        }
    }
}

pub struct Telemetry {
    pub ring: RingBuffer,
    pub counters: Counters,
    meta: Mutex<EngineMeta>,
}

impl Telemetry {
    pub fn new() -> Self {
        Self {
            ring: RingBuffer::new(),
            counters: Counters::default(),
            meta: Mutex::new(EngineMeta::default()),
        }
    }

    pub fn set_meta(
        &self,
        phase: &str,
        resolver_id: &str,
        resolver_label: &str,
        transport: &str,
        upstream_name: &str,
    ) {
        if let Ok(mut meta) = self.meta.lock() {
            meta.phase = phase.into();
            meta.resolver_id = resolver_id.into();
            meta.resolver_label = resolver_label.into();
            meta.transport = transport.into();
            meta.upstream_name = upstream_name.into();
        }
    }

    pub fn snapshot(&self, since_seq: u64, limit: usize) -> EngineSnapshot {
        let meta = self
            .meta
            .lock()
            .map(|meta| meta.clone())
            .unwrap_or_default();
        let queries = self.counters.queries.load(Ordering::Relaxed);
        let cache_hits = self.counters.cache_hits.load(Ordering::Relaxed);
        let cached_samples = self.counters.cached_samples.load(Ordering::Relaxed);
        let cached_latency = self.counters.cached_latency_us.load(Ordering::Relaxed);
        let avg_cached = cached_latency.checked_div(cached_samples).unwrap_or(0);
        let hit_rate = if queries == 0 {
            0.0
        } else {
            cache_hits as f64 / queries as f64
        };
        EngineSnapshot {
            seq: self.ring.latest_seq(),
            phase: meta.phase,
            resolver_id: meta.resolver_id,
            resolver_label: meta.resolver_label,
            transport: meta.transport,
            upstream_name: meta.upstream_name,
            queries,
            blocked: self.counters.blocked.load(Ordering::Relaxed),
            allowed_overrides: self.counters.allowed_overrides.load(Ordering::Relaxed),
            cache_hits,
            cache_misses: self.counters.cache_misses.load(Ordering::Relaxed),
            forwarded: self.counters.forwarded.load(Ordering::Relaxed),
            errors: self.counters.errors.load(Ordering::Relaxed),
            cached_samples,
            avg_cached_latency_us: avg_cached,
            cache_hit_rate: hit_rate,
            uptime_secs: meta.started.elapsed().as_secs(),
            events: self.ring.since(since_seq, limit),
        }
    }
}

impl Default for Telemetry {
    fn default() -> Self {
        Self::new()
    }
}

pub fn qtype_label(qtype: u16) -> String {
    match qtype {
        1 => "A".into(),
        2 => "NS".into(),
        5 => "CNAME".into(),
        6 => "SOA".into(),
        12 => "PTR".into(),
        15 => "MX".into(),
        16 => "TXT".into(),
        28 => "AAAA".into(),
        33 => "SRV".into(),
        64 => "SVCB".into(),
        65 => "HTTPS".into(),
        255 => "ANY".into(),
        other => other.to_string(),
    }
}

pub fn epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_is_bounded_and_incremental() {
        let ring = RingBuffer::new();
        for index in 0..(RING_CAPACITY + 10) {
            ring.push(QueryEvent {
                seq: 0,
                dns_id: index as u16,
                timestamp_ms: index as u64,
                domain: format!("{index}.example"),
                qtype: "A".into(),
                decision: "forwarded".into(),
                latency_us: 10,
                protocol: "DoH".into(),
                upstream_name: "test".into(),
            });
        }
        assert_eq!(ring.latest_seq(), (RING_CAPACITY + 10) as u64);
        let recent = ring.since((RING_CAPACITY + 5) as u64, 1000);
        assert_eq!(recent.len(), 5);
        assert_eq!(recent[0].domain, "505.example");
    }
}
