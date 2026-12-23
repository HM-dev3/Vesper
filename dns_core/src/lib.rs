pub mod cache;
pub mod catalog;
pub mod engine;
pub mod filter;
pub mod gaming;
pub mod lists;
pub mod presets;
pub mod racer;
pub mod store;
pub mod telemetry;
pub mod tun_engine;
pub mod udp_win;
pub mod upstream;
pub mod wire;

pub const HEALTHCHECK_DOMAIN: &str = "vsp-healthcheck.invalid";

pub use engine::{DnsEngine, EngineConfig, FilterReload};
pub use filter::{DomainFilter, FilterDecision};
pub use lists::{update_filter, UpdateProgress, UpdateSummary};
pub use presets::{ResolverPreset, PRESETS};
pub use racer::{race, RaceOptions, RaceResult};
pub use store::{CustomResolverRow, FilterListMeta, FilterSettings, OverrideStore, StoredOverride};
pub use telemetry::{EngineSnapshot, QueryEvent};
pub use upstream::{CustomResolver, NoopProtector, SocketProtector, Target, UpstreamClient};
pub use wire::BlockMode;

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}
