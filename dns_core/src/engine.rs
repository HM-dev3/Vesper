use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result};
use arc_swap::{ArcSwap, ArcSwapOption};
use tokio::sync::{watch, Semaphore};

use crate::cache::{CacheKey, FlightRole, ShardedCache, SingleFlight};
use crate::filter::{DomainFilter, FilterDecision};
use crate::gaming::{GamingStatus, PREWARM_DOMAINS};
use crate::store::OverrideStore;
use crate::telemetry::{epoch_ms, qtype_label, QueryEvent, Telemetry};
use crate::upstream::{CustomResolver, SocketProtector, Target, UpstreamClient};
use crate::wire::{self, BlockMode};

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub resolver_id: String,
    pub custom: Option<CustomResolver>,
    pub block_mode: BlockMode,
    pub allow: Vec<String>,
    pub block: Vec<String>,
    pub cache_capacity: usize,
    pub stale_grace_secs: u64,
    pub data_dir: Option<PathBuf>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            resolver_id: "adguard-unfiltered".into(),
            custom: None,
            block_mode: BlockMode::ZeroAddress,
            allow: Vec::new(),
            block: Vec::new(),
            cache_capacity: 4096,
            stale_grace_secs: 600,
            data_dir: None,
        }
    }
}

pub struct DnsEngine {
    target: ArcSwap<Target>,
    filter: ArcSwap<DomainFilter>,
    cache: ShardedCache,
    flight: SingleFlight,
    upstream: ArcSwap<Arc<UpstreamClient>>,
    gaming_backup: ArcSwapOption<Arc<UpstreamClient>>,
    protector: Arc<dyn SocketProtector>,
    telemetry: Arc<Telemetry>,
    block_mode: BlockMode,
    store: Option<std::sync::Mutex<OverrideStore>>,
    upstream_limit: Arc<Semaphore>,
    gaming: std::sync::Mutex<GamingRuntime>,
}

#[derive(Default)]
struct GamingRuntime {
    enabled: bool,
    pinned_resolver: String,
    jitter_ms: f64,
    prewarmed_domains: u32,
    cache_hit_us: u64,
    screen_on: bool,
    saved_target: Option<Target>,
    saved_filter: Option<Arc<DomainFilter>>,
    stop_refresh: Option<watch::Sender<bool>>,
}

impl DnsEngine {
    pub fn new(config: EngineConfig, protector: Arc<dyn SocketProtector>) -> Result<Arc<Self>> {
        let target = Target::from_id(&config.resolver_id, config.custom.as_ref())
            .with_context(|| format!("unknown DNS resolver {}", config.resolver_id))?;
        let active_filter = config
            .data_dir
            .as_ref()
            .map(|directory| directory.join("filters").join("filter_active.vft"))
            .filter(|path| path.is_file())
            .and_then(|path| DomainFilter::load_vft(&path).ok());
        let mut filter = match active_filter {
            Some(filter) => filter,
            None => DomainFilter::bundled().context("loading the bundled DNS filter")?,
        };
        let mut allow = config.allow.clone();
        let mut block = config.block.clone();
        let store = if let Some(directory) = config.data_dir.as_ref() {
            let store = OverrideStore::open(directory).context("opening DNS override store")?;
            let (stored_allow, stored_block) = store.load_filter_data()?;
            allow.extend(stored_allow);
            block.extend(stored_block);
            Some(std::sync::Mutex::new(store))
        } else {
            None
        };
        filter.set_overrides(allow, block);
        let telemetry = Arc::new(Telemetry::new());
        telemetry.set_meta(
            "connected",
            &target.id,
            &target.label,
            target.doq.as_ref().map(|_| "DoQ").unwrap_or("DoH"),
            &target.label,
        );
        let upstream = Arc::new(UpstreamClient::new(target.clone(), protector.clone()));
        let engine = Arc::new(Self {
            target: ArcSwap::from_pointee(target),
            filter: ArcSwap::from_pointee(filter),
            cache: ShardedCache::new(config.cache_capacity, config.stale_grace_secs),
            flight: SingleFlight::default(),
            upstream: ArcSwap::from_pointee(upstream),
            gaming_backup: ArcSwapOption::empty(),
            protector,
            telemetry,
            block_mode: config.block_mode,
            store,
            upstream_limit: Arc::new(Semaphore::new(64)),
            gaming: std::sync::Mutex::new(GamingRuntime {
                screen_on: true,
                ..Default::default()
            }),
        });
        Ok(engine)
    }

    pub fn telemetry(&self) -> &Arc<Telemetry> {
        &self.telemetry
    }

    pub fn resolver_id(&self) -> String {
        self.target.load().id.clone()
    }

    pub fn resolver_label(&self) -> String {
        self.target.load().label.clone()
    }

    pub fn resolver(&self) -> Target {
        (*self.target.load_full()).clone()
    }

    pub fn filter_snapshot(&self) -> Arc<DomainFilter> {
        self.filter.load_full()
    }

    pub fn swap_filter(&self, filter: Arc<DomainFilter>) {
        self.filter.store(filter);
    }

    pub fn set_resolver(&self, target: Target) -> Result<()> {
        let client = Arc::new(UpstreamClient::new(target.clone(), self.protector.clone()));
        self.upstream.store(Arc::new(client));
        self.target.store(Arc::new(target.clone()));
        self.telemetry.set_meta(
            "connected",
            &target.id,
            &target.label,
            target.doq.as_ref().map(|_| "DoQ").unwrap_or("DoH"),
            &target.label,
        );
        Ok(())
    }

    pub fn apply_override(&self, domain: &str, allow: bool) -> Result<()> {
        self.filter.rcu(|current| {
            let mut next = (**current).clone();
            next.set_override(domain, allow);
            Arc::new(next)
        });
        if let Some(store) = self.store.as_ref() {
            store
                .lock()
                .map_err(|_| anyhow::anyhow!("DNS override store lock poisoned"))?
                .set(domain, allow, crate::now_secs())?;
        }
        Ok(())
    }

    pub fn remove_override(&self, domain: &str) -> Result<()> {
        self.filter.rcu(|current| {
            let mut next = (**current).clone();
            next.remove_override(domain);
            Arc::new(next)
        });
        if let Some(store) = self.store.as_ref() {
            store
                .lock()
                .map_err(|_| anyhow::anyhow!("DNS override store lock poisoned"))?
                .remove(domain)?;
        }
        Ok(())
    }

    pub fn clear_overrides(&self) -> Result<()> {
        self.filter.rcu(|current| {
            let mut next = (**current).clone();
            next.clear_overrides();
            Arc::new(next)
        });
        if let Some(store) = self.store.as_ref() {
            store
                .lock()
                .map_err(|_| anyhow::anyhow!("DNS override store lock poisoned"))?
                .clear()?;
        }
        Ok(())
    }

    pub fn reload_filter(&self, path: &Path) -> Result<FilterReload> {
        let started = Instant::now();
        let mut filter = DomainFilter::load_vft(path)?;
        if let Some(store) = self.store.as_ref() {
            let (allow, block) = store
                .lock()
                .map_err(|_| anyhow::anyhow!("DNS override store lock poisoned"))?
                .load_filter_data()?;
            filter.set_overrides(allow, block);
        }
        let stats = filter.stats();
        let bytes = filter.approximate_bytes() as u64;
        let filter = Arc::new(filter);
        let gaming_enabled = self
            .gaming
            .lock()
            .map(|gaming| gaming.enabled)
            .unwrap_or(false);
        if gaming_enabled {
            if let Ok(mut gaming) = self.gaming.lock() {
                gaming.saved_filter = Some(filter.clone());
            }
            self.filter.store(Arc::new(filter.without_base_rules()));
        } else {
            self.filter.store(filter);
        }
        Ok(FilterReload {
            rules: stats.rules,
            nodes: stats.nodes,
            edges: stats.edges,
            bytes,
            load_ms: started.elapsed().as_millis() as u64,
            file_bytes: std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0),
        })
    }

    pub async fn handle_query(self: &Arc<Self>, query: &[u8]) -> Vec<u8> {
        let started = Instant::now();
        let parsed = match wire::parse_query(query) {
            Ok(parsed) => parsed,
            Err(_) => return self.servfail(query),
        };
        self.telemetry
            .counters
            .queries
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if parsed.qname.eq_ignore_ascii_case(crate::HEALTHCHECK_DOMAIN) {
            let response =
                wire::canary_response(query, parsed.qtype).unwrap_or_else(|_| self.servfail(query));
            self.record(&parsed, "canary", started, "loopback", "Vsp healthcheck");
            return response;
        }
        let key = CacheKey::new(&parsed.qname, parsed.qtype, parsed.qclass);
        let upstream_query = wire::clamp_edns(query, 1232).unwrap_or_else(|_| query.to_vec());
        let filter_decision = self.filter.load().classify(&parsed.qname);
        if filter_decision == FilterDecision::Blocked {
            self.telemetry
                .counters
                .blocked
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let response = wire::blocked_response(query, self.block_mode, 60)
                .unwrap_or_else(|_| self.servfail(query));
            self.record(&parsed, "blocked", started, "filter", "Bundled filter");
            return response;
        }
        let allowed_override = filter_decision == FilterDecision::Allowed;
        if allowed_override {
            self.telemetry
                .counters
                .allowed_overrides
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }

        if let Some(hit) = self.cache.get(&key) {
            let latency_us = started.elapsed().as_micros() as u64;
            self.telemetry.counters.record_cached(latency_us);
            if !hit.fresh {
                self.spawn_refresh(key, upstream_query.clone());
            }
            let response = wire::rewrite_id(&hit.wire, parsed.id).unwrap_or_else(|_| hit.wire);
            self.record(
                &parsed,
                if allowed_override {
                    "allowed_override"
                } else {
                    "cached"
                },
                started,
                "cache",
                "SWR cache",
            );
            return response;
        }

        let role = self.flight.begin(&key);
        match role {
            FlightRole::Leader(guard) => {
                let _permit = self.upstream_limit.clone().acquire_owned().await.ok();
                let result = self.resolve_upstream(&upstream_query).await;
                match result {
                    Ok(outcome) => {
                        if is_cacheable_response(&outcome.wire) {
                            self.cache.put(key.clone(), outcome.wire.clone());
                        }
                        self.telemetry.counters.record_forwarded();
                        let target = self.target.load();
                        self.telemetry.set_meta(
                            "connected",
                            &target.id,
                            &target.label,
                            &outcome.protocol,
                            &outcome.upstream_name,
                        );
                        let response =
                            wire::rewrite_id(&outcome.wire, parsed.id).unwrap_or(outcome.wire);
                        self.record(
                            &parsed,
                            if allowed_override {
                                "allowed_override"
                            } else {
                                "forwarded"
                            },
                            started,
                            &outcome.protocol,
                            &outcome.upstream_name,
                        );
                        guard.finish();
                        response
                    }
                    Err(error) => {
                        self.telemetry.counters.record_error();
                        self.record(&parsed, "error", started, "upstream", &error.to_string());
                        guard.finish();
                        self.servfail(query)
                    }
                }
            }
            FlightRole::Follower(receiver) => {
                SingleFlight::wait(receiver).await;
                if let Some(hit) = self.cache.get(&key) {
                    let latency_us = started.elapsed().as_micros() as u64;
                    self.telemetry.counters.record_cached(latency_us);
                    let response =
                        wire::rewrite_id(&hit.wire, parsed.id).unwrap_or_else(|_| hit.wire);
                    self.record(
                        &parsed,
                        if allowed_override {
                            "allowed_override"
                        } else {
                            "cached"
                        },
                        started,
                        "cache",
                        "SWR coalesced",
                    );
                    return response;
                }
                let _permit = self.upstream_limit.clone().acquire_owned().await.ok();
                match self.resolve_upstream(&upstream_query).await {
                    Ok(outcome) => {
                        if is_cacheable_response(&outcome.wire) {
                            self.cache.put(key, outcome.wire.clone());
                        }
                        self.telemetry.counters.record_forwarded();
                        let response =
                            wire::rewrite_id(&outcome.wire, parsed.id).unwrap_or(outcome.wire);
                        self.record(
                            &parsed,
                            if allowed_override {
                                "allowed_override"
                            } else {
                                "forwarded"
                            },
                            started,
                            &outcome.protocol,
                            &outcome.upstream_name,
                        );
                        response
                    }
                    Err(error) => {
                        self.telemetry.counters.record_error();
                        self.record(&parsed, "error", started, "upstream", &error.to_string());
                        self.servfail(query)
                    }
                }
            }
        }
    }

    pub fn gaming_status(&self) -> GamingStatus {
        self.gaming
            .lock()
            .map(|gaming| GamingStatus {
                enabled: gaming.enabled,
                pinned_resolver: gaming.pinned_resolver.clone(),
                jitter_ms: gaming.jitter_ms,
                prewarmed_domains: gaming.prewarmed_domains,
                cache_hit_us: gaming.cache_hit_us,
            })
            .unwrap_or_default()
    }

    async fn resolve_upstream(&self, query: &[u8]) -> Result<crate::upstream::ResolveOutcome> {
        let primary = self.upstream.load_full();
        let Some(backup) = self.gaming_backup.load_full() else {
            return primary.resolve(query).await;
        };
        let timeout = std::time::Duration::from_millis(1200);
        let primary_fut = primary.resolve_with_timeout(query, timeout);
        tokio::pin!(primary_fut);
        tokio::select! {
            result = &mut primary_fut => {
                match result {
                    Ok(outcome) => Ok(outcome),
                    Err(_) => backup.resolve_with_timeout(query, timeout).await,
                }
            }
            _ = tokio::time::sleep(std::time::Duration::from_millis(180)) => {
                let backup_fut = backup.resolve_with_timeout(query, timeout);
                tokio::pin!(backup_fut);
                tokio::select! {
                    result = &mut primary_fut => {
                        match result {
                            Ok(outcome) => Ok(outcome),
                            Err(_) => backup_fut.await,
                        }
                    }
                    result = &mut backup_fut => {
                        match result {
                            Ok(outcome) => Ok(outcome),
                            Err(_) => primary_fut.await,
                        }
                    }
                }
            }
        }
    }

    fn arm_gaming_backup(&self, primary_id: &str) {
        if let Some(backup_target) = select_gaming_backup(primary_id) {
            let backup_client =
                Arc::new(UpstreamClient::new(backup_target, self.protector.clone()));
            self.gaming_backup
                .store(Some(Arc::new(backup_client.clone())));
            if tokio::runtime::Handle::try_current().is_ok() {
                let primary = self.upstream.load_full();
                tokio::spawn(async move {
                    tokio::join!(primary.warm_up(), backup_client.warm_up());
                });
            }
        } else {
            self.gaming_backup.store(None);
        }
    }

    fn begin_gaming(&self, target: Target, jitter_ms: f64) -> Result<bool> {
        let already = self
            .gaming
            .lock()
            .map(|gaming| gaming.enabled)
            .unwrap_or(false);
        if already {
            return Ok(false);
        }
        let previous_target = self.resolver();
        let previous_filter = self.filter_snapshot();
        let suspended = Arc::new(previous_filter.without_base_rules());
        self.set_resolver(target.clone())?;
        self.arm_gaming_backup(&target.id);
        self.filter.store(suspended);
        let mut gaming = self
            .gaming
            .lock()
            .map_err(|_| anyhow::anyhow!("gaming lock poisoned"))?;
        gaming.enabled = true;
        gaming.pinned_resolver = target.label.clone();
        gaming.jitter_ms = jitter_ms;
        gaming.prewarmed_domains = 0;
        gaming.cache_hit_us = 0;
        gaming.saved_target = Some(previous_target);
        gaming.saved_filter = Some(previous_filter);
        Ok(true)
    }

    async fn prewarm_gaming_domains(self: &Arc<Self>) {
        let concurrency = Arc::new(Semaphore::new(8));
        let mut tasks = tokio::task::JoinSet::new();
        for domain in PREWARM_DOMAINS {
            let engine = self.clone();
            let limit = concurrency.clone();
            tasks.spawn(async move {
                let Ok(_permit) = limit.acquire_owned().await else {
                    return false;
                };
                engine.prewarm_domain_quiet(domain).await
            });
        }
        let mut prewarmed = 0u32;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(15);
        loop {
            match tokio::time::timeout_at(deadline, tasks.join_next()).await {
                Ok(Some(Ok(true))) => prewarmed += 1,
                Ok(Some(Ok(false))) => {}
                Ok(Some(Err(_))) => {}
                Ok(None) | Err(_) => {
                    tasks.abort_all();
                    break;
                }
            }
        }
        if let Ok(mut gaming) = self.gaming.lock() {
            if gaming.enabled {
                gaming.prewarmed_domains = prewarmed;
            }
        }
        self.arm_gaming_refresh();
    }

    pub async fn enable_gaming(
        self: &Arc<Self>,
        target: Target,
        jitter_ms: f64,
    ) -> Result<GamingStatus> {
        if self.begin_gaming(target, jitter_ms)? {
            self.prewarm_gaming_domains().await;
        }
        Ok(self.gaming_status())
    }

    pub async fn enable_gaming_fast(
        self: &Arc<Self>,
        target: Target,
        jitter_ms: f64,
    ) -> Result<GamingStatus> {
        if self.begin_gaming(target.clone(), jitter_ms)? {
            let engine = self.clone();
            tokio::spawn(async move { engine.prewarm_gaming_domains().await });
        } else {
            self.retarget_gaming(target, jitter_ms)?;
        }
        Ok(self.gaming_status())
    }

    pub fn retarget_gaming(&self, target: Target, jitter_ms: f64) -> Result<GamingStatus> {
        let enabled = self
            .gaming
            .lock()
            .map(|gaming| gaming.enabled)
            .unwrap_or(false);
        if !enabled {
            return Ok(self.gaming_status());
        }
        self.set_resolver(target.clone())?;
        self.arm_gaming_backup(&target.id);
        if let Ok(mut gaming) = self.gaming.lock() {
            gaming.pinned_resolver = target.label.clone();
            gaming.jitter_ms = jitter_ms;
        }
        Ok(self.gaming_status())
    }

    pub fn disable_gaming(&self) -> Result<GamingStatus> {
        let (saved_filter, saved_target) = {
            let mut gaming = self
                .gaming
                .lock()
                .map_err(|_| anyhow::anyhow!("gaming lock poisoned"))?;
            if !gaming.enabled {
                drop(gaming);
                return Ok(self.gaming_status());
            }
            if let Some(stop) = gaming.stop_refresh.take() {
                let _ = stop.send(true);
            }
            gaming.enabled = false;
            gaming.prewarmed_domains = 0;
            gaming.cache_hit_us = 0;
            gaming.pinned_resolver.clear();
            (gaming.saved_filter.take(), gaming.saved_target.take())
        };
        self.gaming_backup.store(None);
        let current_overrides = self.filter_snapshot();
        if let Some(saved) = saved_filter {
            let mut restored = (*saved).clone();
            restored.set_overrides(
                current_overrides.allow_overrides(),
                current_overrides.block_overrides(),
            );
            self.filter.store(Arc::new(restored));
        }
        if let Some(target) = saved_target {
            self.set_resolver(target)?;
        }
        Ok(self.gaming_status())
    }

    pub fn set_gaming_screen(self: &Arc<Self>, screen_on: bool) {
        let enabled = {
            let mut gaming = match self.gaming.lock() {
                Ok(gaming) => gaming,
                Err(_) => return,
            };
            gaming.screen_on = screen_on;
            if let Some(stop) = gaming.stop_refresh.take() {
                let _ = stop.send(true);
            }
            gaming.enabled
        };
        if enabled && screen_on {
            self.arm_gaming_refresh();
        }
    }

    fn arm_gaming_refresh(self: &Arc<Self>) {
        let (stop_tx, mut stop_rx) = watch::channel(false);
        let engine = self.clone();
        {
            let mut gaming = match self.gaming.lock() {
                Ok(gaming) => gaming,
                Err(_) => return,
            };
            if !gaming.enabled || !gaming.screen_on {
                return;
            }
            if let Some(previous) = gaming.stop_refresh.replace(stop_tx) {
                let _ = previous.send(true);
            }
        }
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    changed = stop_rx.changed() => {
                        if changed.is_err() || *stop_rx.borrow() {
                            break;
                        }
                    }
                    _ = tokio::time::sleep(std::time::Duration::from_secs(35)) => {
                        let (enabled, screen_on) = engine
                            .gaming
                            .lock()
                            .map(|gaming| (gaming.enabled, gaming.screen_on))
                            .unwrap_or((false, false));
                        if !enabled || !screen_on {
                            break;
                        }
                        let concurrency = Arc::new(Semaphore::new(8));
                        let mut tasks = tokio::task::JoinSet::new();
                        for domain in PREWARM_DOMAINS {
                            let refresh = engine.clone();
                            let limit = concurrency.clone();
                            tasks.spawn(async move {
                                let Ok(_permit) = limit.acquire_owned().await else {
                                    return;
                                };
                                let _ = refresh.prewarm_domain_quiet(domain).await;
                            });
                        }
                        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(12);
                        loop {
                            match tokio::time::timeout_at(deadline, tasks.join_next()).await {
                                Ok(Some(_)) => {}
                                Ok(None) | Err(_) => {
                                    tasks.abort_all();
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        });
    }

    async fn prewarm_domain_quiet(self: &Arc<Self>, domain: &str) -> bool {
        let query = crate::upstream::probe_query(domain);
        let Ok(parsed) = wire::parse_query(&query) else {
            return false;
        };
        let key = CacheKey::new(&parsed.qname, parsed.qtype, parsed.qclass);
        if let Some(hit) = self.cache.get(&key) {
            if hit.fresh {
                return true;
            }
        }
        let upstream_query = wire::clamp_edns(&query, 1232).unwrap_or_else(|_| query.clone());
        match self.flight.begin(&key) {
            FlightRole::Leader(guard) => {
                let _permit = self.upstream_limit.clone().acquire_owned().await.ok();
                if let Ok(outcome) = self.resolve_upstream(&upstream_query).await {
                    if is_cacheable_response(&outcome.wire) {
                        self.cache.put(key.clone(), outcome.wire);
                    }
                }
                guard.finish();
            }
            FlightRole::Follower(receiver) => {
                SingleFlight::wait(receiver).await;
            }
        }
        let started = Instant::now();
        let hit = self.cache.get(&key).is_some();
        if hit {
            let elapsed = started.elapsed().as_micros() as u64;
            if let Ok(mut gaming) = self.gaming.lock() {
                if gaming.enabled && (gaming.cache_hit_us == 0 || elapsed < gaming.cache_hit_us) {
                    gaming.cache_hit_us = elapsed;
                }
            }
        }
        hit
    }

    fn spawn_refresh(self: &Arc<Self>, key: CacheKey, query: Vec<u8>) {
        match self.flight.begin(&key) {
            FlightRole::Leader(guard) => {
                let engine = self.clone();
                tokio::spawn(async move {
                    let _guard = guard;
                    let Ok(_permit) = engine.upstream_limit.clone().try_acquire_owned() else {
                        return;
                    };
                    if let Ok(outcome) = engine.resolve_upstream(&query).await {
                        if is_cacheable_response(&outcome.wire) {
                            engine.cache.put(key, outcome.wire);
                        }
                        engine
                            .telemetry
                            .counters
                            .forwarded
                            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                });
            }
            FlightRole::Follower(_) => {}
        }
    }

    fn record(
        &self,
        query: &wire::ParsedQuery,
        decision: &str,
        started: Instant,
        protocol: &str,
        upstream_name: &str,
    ) {
        let event = QueryEvent {
            seq: 0,
            dns_id: query.id,
            timestamp_ms: epoch_ms(),
            domain: query.qname.clone(),
            qtype: qtype_label(query.qtype),
            decision: decision.into(),
            latency_us: started.elapsed().as_micros() as u64,
            protocol: protocol.into(),
            upstream_name: upstream_name.into(),
        };
        self.telemetry.ring.push(event);
    }

    fn servfail(&self, query: &[u8]) -> Vec<u8> {
        wire::error_response(query, 2).unwrap_or_default()
    }
}

fn select_gaming_backup(primary_id: &str) -> Option<Target> {
    let backup_id = match primary_id {
        "google-ecs" | "quad9-ecs" => "cloudflare-fast",
        "cloudflare-fast" => "google-ecs",
        _ => "cloudflare-fast",
    };
    if backup_id == primary_id {
        return None;
    }
    Target::from_id(backup_id, None)
}

fn is_cacheable_response(wire: &[u8]) -> bool {
    if wire.len() < 12 {
        return false;
    }
    let flags = u16::from_be_bytes([wire[2], wire[3]]);
    let tc = (flags & 0x0200) != 0;
    let rcode = flags & 0x000F;
    !tc && (rcode == 0 || rcode == 3)
}

#[cfg(test)]
mod cacheability_tests {
    use super::*;

    #[test]
    fn non_cacheable_rcodes_and_truncated_are_rejected() {
        let query = crate::upstream::probe_query("example.com");
        let servfail = wire::error_response(&query, 2).unwrap();
        assert!(!is_cacheable_response(&servfail));
        let refused = wire::error_response(&query, 5).unwrap();
        assert!(!is_cacheable_response(&refused));
        let mut tc = wire::error_response(&query, 0).unwrap();
        tc[2] |= 0x02;
        assert!(!is_cacheable_response(&tc));
        let ok = wire::error_response(&query, 0).unwrap();
        assert!(is_cacheable_response(&ok));
        let nx = wire::error_response(&query, 3).unwrap();
        assert!(is_cacheable_response(&nx));
    }
}

#[derive(Debug, Clone)]
pub struct FilterReload {
    pub rules: u32,
    pub nodes: u32,
    pub edges: u32,
    pub bytes: u64,
    pub load_ms: u64,
    pub file_bytes: u64,
}

pub fn snapshot_json(engine: &Arc<DnsEngine>, since_seq: u64, limit: usize) -> String {
    serde_json::to_string(&engine.telemetry.snapshot(since_seq, limit))
        .unwrap_or_else(|_| "{}".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::upstream::NoopProtector;

    fn query(name: &str) -> Vec<u8> {
        crate::upstream::probe_query(name)
    }

    #[tokio::test]
    async fn filter_and_cache_paths_are_real() {
        let engine = DnsEngine::new(EngineConfig::default(), Arc::new(NoopProtector)).unwrap();
        let blocked_query = query("ad.ae.doubleclick.net");
        let blocked = engine.handle_query(&blocked_query).await;
        let parsed = wire::parse_query(&blocked_query).unwrap();
        assert_eq!(&blocked[..2], &parsed.id.to_be_bytes());
        assert_eq!(u16::from_be_bytes([blocked[6], blocked[7]]), 1);
        let first = engine.handle_query(&query("example.com")).await;
        let second = engine.handle_query(&query("example.com")).await;
        assert_eq!(first.len(), second.len());
        let snapshot = engine.telemetry.snapshot(0, 10);
        assert!(snapshot.queries >= 3);
    }

    #[tokio::test]
    async fn override_turns_blocked_into_cache_or_forward() {
        let engine = DnsEngine::new(EngineConfig::default(), Arc::new(NoopProtector)).unwrap();
        engine
            .apply_override("ad.ae.doubleclick.net", true)
            .unwrap();
        let response = engine.handle_query(&query("ad.ae.doubleclick.net")).await;
        let snapshot = engine.telemetry.snapshot(0, 10);
        assert!(!response.is_empty());
        assert!(snapshot.allowed_overrides >= 1);
    }
}

#[cfg(test)]
mod gaming_tests {
    use super::*;
    use crate::upstream::NoopProtector;

    #[tokio::test]
    async fn gaming_suspends_filter_and_reverts() {
        let engine = DnsEngine::new(EngineConfig::default(), Arc::new(NoopProtector)).unwrap();
        let blocked =
            wire::parse_query(&crate::upstream::probe_query("google-analytics.com")).unwrap();
        assert_eq!(
            engine.filter_snapshot().classify(&blocked.qname),
            FilterDecision::Blocked
        );
        let mut target =
            Target::from_preset(crate::presets::find("cloudflare-fast").expect("preset"));
        target.doq = None;
        target.doh = None;
        target.dot = None;
        target.udp = Some("127.0.0.1:9".into());
        let status = engine
            .clone()
            .enable_gaming(target, 1.5)
            .await
            .expect("gaming enable");
        assert!(status.enabled);
        engine.set_gaming_screen(false);
        assert_eq!(
            engine.filter_snapshot().classify(&blocked.qname),
            FilterDecision::None
        );
        let disabled = engine.disable_gaming().expect("gaming disable");
        assert!(!disabled.enabled);
        assert_eq!(
            engine.filter_snapshot().classify(&blocked.qname),
            FilterDecision::Blocked
        );
    }

    fn dummy_dns_response(query: &[u8]) -> Vec<u8> {
        wire::canary_response(query, 1).unwrap()
    }

    async fn spawn_mock_udp_dns() -> (std::net::SocketAddr, tokio::task::JoinHandle<()>) {
        let socket = tokio::net::UdpSocket::bind(("127.0.0.1", 0)).await.unwrap();
        let addr = socket.local_addr().unwrap();
        let task = tokio::spawn(async move {
            let mut buf = [0u8; 512];
            for _ in 0..8 {
                let Ok((len, peer)) = socket.recv_from(&mut buf).await else {
                    break;
                };
                let resp = dummy_dns_response(&buf[..len]);
                let _ = socket.send_to(&resp, peer).await;
            }
        });
        (addr, task)
    }

    fn udp_only_target(id: &str, addr: std::net::SocketAddr) -> Target {
        Target {
            id: id.into(),
            provider: "Mock".into(),
            label: id.into(),
            hostname: "127.0.0.1".into(),
            bootstrap_v4: vec!["127.0.0.1".into()],
            bootstrap_v6: Vec::new(),
            doq: None,
            doh: None,
            dot: None,
            udp: Some(addr.to_string()),
        }
    }

    #[tokio::test]
    async fn hedged_backup_fails_over_when_primary_errors() {
        let (addr, server) = spawn_mock_udp_dns().await;
        let engine = DnsEngine::new(EngineConfig::default(), Arc::new(NoopProtector)).unwrap();
        engine
            .set_resolver(udp_only_target(
                "custom-primary",
                "127.0.0.1:9".parse().unwrap(),
            ))
            .unwrap();
        let backup = Arc::new(UpstreamClient::new(
            udp_only_target("mock-backup", addr),
            Arc::new(NoopProtector),
        ));
        engine.gaming_backup.store(Some(Arc::new(backup)));
        let response = engine
            .handle_query(&crate::upstream::probe_query("example.org"))
            .await;
        assert!(response.len() > 12);
        assert_eq!(response[3] & 0x0F, 0);
        server.abort();
    }

    #[tokio::test]
    async fn quiet_prewarm_populates_cache_without_polluting_telemetry() {
        let (addr, server) = spawn_mock_udp_dns().await;
        let engine = DnsEngine::new(EngineConfig::default(), Arc::new(NoopProtector)).unwrap();
        engine.set_resolver(udp_only_target("mock", addr)).unwrap();
        assert!(engine.prewarm_domain_quiet("example.net").await);
        assert_eq!(engine.telemetry.snapshot(0, 20).queries, 0);
        let cached = engine
            .handle_query(&crate::upstream::probe_query("example.net"))
            .await;
        assert_eq!(cached[3] & 0x0F, 0);
        let snap = engine.telemetry.snapshot(0, 20);
        assert_eq!(snap.queries, 1);
        assert_eq!(snap.cache_hits, 1);
        server.abort();
    }

    #[test]
    fn disable_gaming_is_idempotent_when_already_disabled() {
        let engine = DnsEngine::new(EngineConfig::default(), Arc::new(NoopProtector)).unwrap();
        let first = engine.disable_gaming().expect("first disable");
        assert!(!first.enabled);
        let second = engine.disable_gaming().expect("second disable");
        assert!(!second.enabled);
    }
}
