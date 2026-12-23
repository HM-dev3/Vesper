use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lru::LruCache;
use tokio::sync::watch;

use crate::wire;

const SHARDS: usize = 16;
const DEFAULT_CAPACITY: usize = 4096;
const DEFAULT_STALE_GRACE_SECS: u64 = 600;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CacheKey {
    pub name: String,
    pub qtype: u16,
    pub qclass: u16,
}

impl CacheKey {
    pub fn new(name: &str, qtype: u16, qclass: u16) -> Self {
        Self {
            name: wire::normalize_name(name),
            qtype,
            qclass,
        }
    }
}

#[derive(Debug, Clone)]
struct Entry {
    wire: Vec<u8>,
    inserted: Instant,
    ttl_secs: u32,
}

#[derive(Debug, Clone)]
pub struct CacheHit {
    pub wire: Vec<u8>,
    pub fresh: bool,
    pub age_ms: u64,
    pub ttl_secs: u32,
}

pub struct ShardedCache {
    shards: Vec<Mutex<LruCache<CacheKey, Entry>>>,
    stale_grace: Duration,
}

impl ShardedCache {
    pub fn new(capacity: usize, stale_grace_secs: u64) -> Self {
        let per_shard = (capacity.max(SHARDS) / SHARDS).max(1);
        let shards = (0..SHARDS)
            .map(|_| {
                Mutex::new(LruCache::new(
                    std::num::NonZeroUsize::new(per_shard).unwrap(),
                ))
            })
            .collect();
        Self {
            shards,
            stale_grace: Duration::from_secs(stale_grace_secs),
        }
    }

    pub fn default_shape() -> Self {
        Self::new(DEFAULT_CAPACITY, DEFAULT_STALE_GRACE_SECS)
    }

    pub fn get(&self, key: &CacheKey) -> Option<CacheHit> {
        let shard = self.shard(key);
        let mut cache = shard.lock().ok()?;
        let entry = cache.get(key)?;
        let elapsed = entry.inserted.elapsed();
        let age_secs = elapsed.as_secs();
        let fresh = age_secs < entry.ttl_secs as u64;
        let stale_limit = entry.ttl_secs as u64 + self.stale_grace.as_secs();
        if age_secs > stale_limit {
            cache.pop(key);
            return None;
        }
        let wire = wire::age_ttls(&entry.wire, age_secs).unwrap_or_else(|_| entry.wire.clone());
        Some(CacheHit {
            wire,
            fresh,
            age_ms: elapsed.as_millis() as u64,
            ttl_secs: entry.ttl_secs,
        })
    }

    pub fn put(&self, key: CacheKey, wire: Vec<u8>) {
        let ttl = wire::min_ttl(&wire) as u32;
        let entry = Entry {
            wire,
            inserted: Instant::now(),
            ttl_secs: ttl.max(1),
        };
        if let Ok(mut cache) = self.shard(&key).lock() {
            cache.put(key, entry);
        }
    }

    fn shard(&self, key: &CacheKey) -> &Mutex<LruCache<CacheKey, Entry>> {
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        &self.shards[(hasher.finish() as usize) % SHARDS]
    }
}

struct Flight {
    done: watch::Sender<bool>,
}

#[derive(Default)]
pub struct SingleFlight {
    flights: Arc<Mutex<std::collections::HashMap<CacheKey, Flight>>>,
}

pub struct FlightGuard {
    flights: Arc<Mutex<std::collections::HashMap<CacheKey, Flight>>>,
    key: CacheKey,
}

impl FlightGuard {
    pub fn finish(self) {
        drop(self);
    }
}

impl Drop for FlightGuard {
    fn drop(&mut self) {
        let flight = self
            .flights
            .lock()
            .ok()
            .and_then(|mut flights| flights.remove(&self.key));
        if let Some(flight) = flight {
            let _ = flight.done.send(true);
        }
    }
}

pub enum FlightRole {
    Leader(FlightGuard),
    Follower(watch::Receiver<bool>),
}

impl SingleFlight {
    pub fn begin(&self, key: &CacheKey) -> FlightRole {
        let mut flights = self.flights.lock().expect("singleflight lock");
        if let Some(flight) = flights.get(key) {
            return FlightRole::Follower(flight.done.subscribe());
        }
        let (done, _) = watch::channel(false);
        flights.insert(key.clone(), Flight { done });
        FlightRole::Leader(FlightGuard {
            flights: Arc::clone(&self.flights),
            key: key.clone(),
        })
    }

    pub fn finish(&self, key: &CacheKey) {
        let flight = self
            .flights
            .lock()
            .ok()
            .and_then(|mut flights| flights.remove(key));
        if let Some(flight) = flight {
            let _ = flight.done.send(true);
        }
    }

    pub async fn wait(mut receiver: watch::Receiver<bool>) {
        if *receiver.borrow() {
            return;
        }
        while receiver.changed().await.is_ok() {
            if *receiver.borrow() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{blocked_response, parse_query, BlockMode};

    const QUERY: &[u8] = &[
        0xab, 0xcd, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x07, b'e', b'x',
        b'a', b'm', b'p', b'l', b'e', 0x03, b'c', b'o', b'm', 0x00, 0x00, 0x01, 0x00, 0x01,
    ];

    #[test]
    fn cache_hit_rewrites_ttl_and_expires_gracefully() {
        let parsed = parse_query(QUERY).unwrap();
        let key = CacheKey::new(&parsed.qname, parsed.qtype, parsed.qclass);
        let cache = ShardedCache::new(64, 600);
        let response = blocked_response(QUERY, BlockMode::ZeroAddress, 120).unwrap();
        cache.put(key.clone(), response);
        let hit = cache.get(&key).unwrap();
        assert!(hit.fresh);
        assert!(hit.ttl_secs <= 120);
        let expired = ShardedCache::new(64, 0);
        expired.put(
            key.clone(),
            blocked_response(QUERY, BlockMode::ZeroAddress, 1).unwrap(),
        );
        std::thread::sleep(Duration::from_millis(1100));
        let stale = expired.get(&key).unwrap();
        assert!(!stale.fresh);
    }

    #[tokio::test]
    async fn singleflight_coalesces_waiters() {
        let key = CacheKey::new("example.com", 1, 1);
        let flight = SingleFlight::default();
        let leader = flight.begin(&key);
        let follower = flight.begin(&key);
        assert!(matches!(leader, FlightRole::Leader(_)));
        assert!(matches!(follower, FlightRole::Follower(_)));
        flight.finish(&key);
        if let FlightRole::Follower(receiver) = follower {
            SingleFlight::wait(receiver).await;
        }
    }
}
