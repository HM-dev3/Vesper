pub mod asn;
pub mod config;
pub mod emit;
pub mod geo;
pub mod ingest;
pub mod parse;
pub mod rank;
pub mod report;
pub mod run;
pub mod schedule;
pub mod sign;
pub mod uptime;
pub mod verify;

pub const PIPELINE_VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_secs())
        .unwrap_or(0)
}
