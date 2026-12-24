pub mod crypto;
pub mod directory_registry;
pub mod diversity;
pub mod integrity_registry;
pub mod manifest;
pub mod uri;

#[cfg(feature = "ffi")]
pub mod android_plan;
#[cfg(feature = "ffi")]
pub mod api;
#[cfg(feature = "ffi")]
pub mod clash;
#[cfg(feature = "ffi")]
pub mod config_builder;
#[cfg(feature = "ffi")]
pub mod diagnostics;
#[cfg(feature = "ffi")]
pub mod dns_shield;
#[cfg(feature = "ffi")]
pub mod engine;
#[cfg(feature = "ffi")]
pub mod fastest_race;
#[cfg(feature = "ffi")]
mod frb_generated;
#[cfg(feature = "ffi")]
pub mod integrity;
#[cfg(all(feature = "ffi", target_os = "android"))]
pub mod integrity_android;
#[cfg(all(feature = "ffi", target_os = "windows"))]
pub mod integrity_windows;
#[cfg(feature = "ffi")]
pub mod loader;
#[cfg(feature = "ffi")]
pub mod local_hint;
#[cfg(feature = "ffi")]
pub mod models;
#[cfg(feature = "ffi")]
pub mod net_fingerprint;
#[cfg(feature = "ffi")]
pub mod preresolve;
#[cfg(feature = "ffi")]
pub mod private_vault;
#[cfg(feature = "ffi")]
pub mod prober;
#[cfg(feature = "ffi")]
pub mod qa_proofs;
#[cfg(feature = "ffi")]
mod runtime;
#[cfg(feature = "ffi")]
pub mod secrets;
#[cfg(feature = "ffi")]
pub mod store;
#[cfg(feature = "ffi")]
pub mod supervisor;
#[cfg(feature = "ffi")]
pub mod version_feed;
#[cfg(feature = "ffi")]
pub mod warp;
#[cfg(feature = "ffi")]
pub mod watchdog;
#[cfg(feature = "ffi")]
mod windows_proxy;

#[cfg(all(feature = "ffi", target_os = "windows"))]
pub mod windows_apps;
#[cfg(all(feature = "ffi", target_os = "windows"))]
pub mod windows_dns;
#[cfg(all(feature = "ffi", target_os = "windows"))]
pub mod windows_dns_server;
#[cfg(all(feature = "ffi", target_os = "windows"))]
pub mod windows_firewall;
#[cfg(all(feature = "ffi", target_os = "windows"))]
pub mod windows_killswitch;
#[cfg(all(feature = "ffi", target_os = "windows"))]
pub mod windows_platform;
#[cfg(all(feature = "ffi", target_os = "windows"))]
pub mod windows_recovery;
#[cfg(all(feature = "ffi", target_os = "windows"))]
pub mod windows_shell;
#[cfg(all(feature = "ffi", target_os = "windows"))]
pub mod windows_wlan;

#[cfg(all(feature = "ffi", target_os = "android"))]
mod dns_android;

#[cfg(all(feature = "ffi", target_os = "windows"))]
mod api_windows;
#[cfg(all(feature = "ffi", target_os = "windows"))]
pub(crate) use api_windows as platform_api;
#[cfg(all(feature = "ffi", not(target_os = "windows")))]
mod api_stub;
#[cfg(all(feature = "ffi", not(target_os = "windows")))]
pub(crate) use api_stub as platform_api;

pub use manifest::{
    node_stealth_capable, signing_key_id, signing_key_id_hex, verify_signed_manifest,
    verify_signed_manifest_with_key, EndpointNode, LocationBucket, LocationTier, Manifest,
    ManifestError, NodeConfig, ProtocolKind, MANIFEST_SCHEMA_VERSION, MAX_NODES_PER_LOCATION,
    SIGNING_PUBLIC_KEY_HEX,
};

pub use directory_registry::{default_manifest_url, directory_mirrors};

pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_secs())
        .unwrap_or(0)
}
