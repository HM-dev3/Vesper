use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine as _;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::integrity_registry as registry;
use crate::models::{GateReport, IntegrityStatus, SocialLinkEntry};

pub const ERR_UPDATE_REQUIRED: &str = "ERR_UPDATE_REQUIRED";
pub const ERR_INTEGRITY_FAILED: &str = "ERR_INTEGRITY_FAILED";

const MIN_TRUSTED_UTC_MS: i64 = 1_700_000_000_000;
const MAX_MANIFEST_BYTES: usize = 131_072;
const STATE_FILE: &str = "update_gate.json";
const DAY_MS: i64 = 86_400_000;

static INTEGRITY_COMPROMISED: AtomicBool = AtomicBool::new(false);
static PLATFORM_CACHE: Mutex<Option<(Instant, PlatformCheck)>> = Mutex::new(None);

#[derive(Debug, Clone)]
pub struct PlatformCheck {
    pub ok: bool,
    pub reason: String,
}

impl PlatformCheck {
    pub fn pass() -> Self {
        Self {
            ok: true,
            reason: String::new(),
        }
    }

    pub fn fail(reason: impl Into<String>) -> Self {
        Self {
            ok: false,
            reason: reason.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum GateStatus {
    Verified,
    UpdateAvailable,
    Locked7DayExpired,
    OfflineUnverified,
    TamperDetected,
}

impl GateStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            GateStatus::Verified => "verified",
            GateStatus::UpdateAvailable => "update_available",
            GateStatus::Locked7DayExpired => "locked",
            GateStatus::OfflineUnverified => "offline_unverified",
            GateStatus::TamperDetected => "tamper_detected",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ClockSnapshot {
    pub utc_ms: i64,
    pub monotonic_ms: u64,
    pub boot_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct PersistedGate {
    #[serde(default)]
    schema: u32,
    #[serde(default)]
    app_version: String,
    #[serde(default)]
    app_build: u32,
    #[serde(default)]
    last_verified_utc_ms: i64,
    #[serde(default)]
    anchor_monotonic_ms: u64,
    #[serde(default)]
    anchor_boot_id: String,
    #[serde(default)]
    latest_version: String,
    #[serde(default)]
    latest_build: u32,
    #[serde(default)]
    release_utc_ms: i64,
    #[serde(default)]
    deadline_utc_ms: i64,
    #[serde(default)]
    release_page_url: String,
    #[serde(default)]
    android_download_url: String,
    #[serde(default)]
    windows_download_url: String,
    #[serde(default)]
    notes_en: String,
    #[serde(default)]
    notes_fa_af: String,
    #[serde(default)]
    locked: bool,
}

#[derive(Debug, Deserialize)]
struct VersionManifest {
    latest_version: String,
    #[serde(default)]
    latest_build: Option<u32>,
    #[serde(default)]
    release_utc: Option<String>,
    #[serde(default)]
    deadline_utc: Option<String>,
    #[serde(default)]
    release_page_url: Option<String>,
    #[serde(default)]
    android_download_url: Option<String>,
    #[serde(default)]
    windows_download_url: Option<String>,
    #[serde(default)]
    notes_en: Option<String>,
    #[serde(default)]
    notes_fa_af: Option<String>,
}

enum SignedError {
    Signature,
    Manifest(String),
}

pub fn current_manifest_url() -> String {
    registry::manifest_url()
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn verify_release_signature(bytes: &[u8], signature_b64: &str) -> bool {
    verify_signature(bytes, signature_b64, &registry::version_public_key_hex()).is_ok()
}

pub fn socials_entries() -> Vec<SocialLinkEntry> {
    registry::socials()
        .into_iter()
        .map(|entry| SocialLinkEntry {
            platform: entry.platform,
            name: entry.name,
            handle: entry.handle,
            url: entry.url,
        })
        .collect()
}

pub fn socials_digest() -> String {
    registry::socials_digest()
}

pub fn authorize_socials(digest_hex: &str) -> bool {
    let expected = registry::socials_digest();
    let seal_ok = expected.eq_ignore_ascii_case(registry::compiled_socials_seal());
    if seal_ok && digest_hex.trim().eq_ignore_ascii_case(&expected) {
        true
    } else {
        INTEGRITY_COMPROMISED.store(true, Ordering::SeqCst);
        false
    }
}

pub fn compromised() -> bool {
    INTEGRITY_COMPROMISED.load(Ordering::SeqCst)
}

pub fn integrity_status() -> IntegrityStatus {
    let platform = platform_check();
    IntegrityStatus {
        platform_ok: platform.ok,
        platform_reason: if platform.ok {
            None
        } else {
            Some(platform.reason.clone())
        },
        socials_digest: registry::socials_digest(),
        compromised: compromised(),
    }
}

pub fn initialize() {
    let _ = platform_check();
}

#[cfg(target_os = "android")]
fn raw_platform_check() -> PlatformCheck {
    crate::integrity_android::check()
}

#[cfg(target_os = "windows")]
fn raw_platform_check() -> PlatformCheck {
    crate::integrity_windows::check()
}

#[cfg(not(any(target_os = "android", target_os = "windows")))]
fn raw_platform_check() -> PlatformCheck {
    PlatformCheck::pass()
}

fn utc_ms_now() -> Option<i64> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    i64::try_from(now.as_millis()).ok()
}

#[cfg(windows)]
fn raw_clock() -> Option<(u64, Option<String>)> {
    let tick = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() };
    if tick == 0 {
        return None;
    }
    Some((tick, windows_boot_id()))
}

#[cfg(windows)]
fn windows_boot_id() -> Option<String> {
    let tick =
        i64::try_from(unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() })
            .ok()?;
    let now = utc_ms_now()?;
    Some(format!("win-{}", now - tick))
}

#[cfg(all(unix, target_os = "android"))]
fn raw_clock() -> Option<(u64, Option<String>)> {
    monotonic_unix(libc::CLOCK_BOOTTIME).map(|monotonic| {
        let boot_id = std::fs::read_to_string("/proc/sys/kernel/random/boot_id")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        (monotonic, boot_id)
    })
}

#[cfg(all(unix, not(target_os = "android")))]
fn raw_clock() -> Option<(u64, Option<String>)> {
    monotonic_unix(libc::CLOCK_MONOTONIC).map(|monotonic| (monotonic, None))
}

#[cfg(any(target_os = "android", all(unix, not(target_os = "android"))))]
fn monotonic_unix(clock_id: libc::clockid_t) -> Option<u64> {
    let mut timespec = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    let rc = unsafe { libc::clock_gettime(clock_id, &mut timespec) };
    if rc != 0 {
        return None;
    }
    let seconds = u64::try_from(timespec.tv_sec).ok()?;
    Some(seconds.saturating_mul(1000) + (timespec.tv_nsec as u64) / 1_000_000)
}

#[cfg(not(any(windows, unix)))]
fn raw_clock() -> Option<(u64, Option<String>)> {
    None
}

pub fn clock_snapshot() -> Option<ClockSnapshot> {
    let (monotonic_ms, boot_id) = raw_clock()?;
    Some(ClockSnapshot {
        utc_ms: utc_ms_now()?,
        monotonic_ms,
        boot_id,
    })
}

#[derive(Debug, Serialize, Deserialize)]
struct AuthenticatedGate {
    v: u32,
    data: String,
    tag: String,
}

fn gate_mac_key() -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(registry::version_public_key_hex().as_bytes());
    hasher.update(registry::compiled_socials_seal().as_bytes());
    hasher.update(b"vesper-gate-hmac-v1");
    hasher.finalize().into()
}

fn hmac_sha256_hex(key: &[u8; 32], message: &[u8]) -> String {
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for index in 0..32 {
        ipad[index] ^= key[index];
        opad[index] ^= key[index];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(message);
    let inner_digest = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_digest);
    hex::encode(outer.finalize())
}

fn constant_time_hex_eq(left: &str, right: &str) -> bool {
    let left_bytes = left.as_bytes();
    let right_bytes = right.as_bytes();
    if left_bytes.len() != right_bytes.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left_bytes.iter().zip(right_bytes.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

fn platform_check() -> PlatformCheck {
    if let Ok(cache) = PLATFORM_CACHE.lock() {
        if let Some((checked_at, check)) = cache.as_ref() {
            if checked_at.elapsed() < Duration::from_secs(10) {
                return check.clone();
            }
        }
    }
    let check = raw_platform_check();
    if let Ok(mut cache) = PLATFORM_CACHE.lock() {
        *cache = Some((Instant::now(), check.clone()));
    }
    check
}

fn state_path() -> Option<PathBuf> {
    crate::runtime::data_dir()
        .ok()
        .map(|directory| directory.join(STATE_FILE))
}

fn load_state_from(path: &Path) -> Option<PersistedGate> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() > 65_536 {
        return None;
    }
    let envelope: AuthenticatedGate = serde_json::from_slice(&bytes).ok()?;
    if envelope.v != 1 || envelope.tag.len() != 64 {
        return None;
    }
    let expected = hmac_sha256_hex(&gate_mac_key(), envelope.data.as_bytes());
    if !constant_time_hex_eq(&envelope.tag.to_ascii_lowercase(), &expected) {
        return None;
    }
    let raw = base64::engine::general_purpose::STANDARD
        .decode(envelope.data.as_bytes())
        .ok()?;
    let state: PersistedGate = serde_json::from_slice(&raw).ok()?;
    if state.last_verified_utc_ms <= 0 || state.latest_version.is_empty() {
        return None;
    }
    Some(state)
}

fn save_state_to(path: &Path, state: &PersistedGate) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let raw = serde_json::to_vec(state)?;
    let data = base64::engine::general_purpose::STANDARD.encode(&raw);
    let tag = hmac_sha256_hex(&gate_mac_key(), data.as_bytes());
    let payload = serde_json::to_vec(&AuthenticatedGate { v: 1, data, tag })?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, payload)?;
    std::fs::rename(&temporary, path)?;
    Ok(())
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim();
    let core = trimmed.split('+').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn parse_utc_ms(raw: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(raw.trim())
        .ok()
        .map(|value| value.timestamp_millis())
}

fn is_https_url(raw: &str) -> bool {
    url::Url::parse(raw.trim())
        .map(|parsed| parsed.scheme() == "https" && parsed.host_str().is_some())
        .unwrap_or(false)
}

fn outdated(
    current_version: &str,
    current_build: Option<u32>,
    latest_version: &str,
    latest_build: Option<u32>,
) -> bool {
    let current = parse_semver(current_version).unwrap_or((0, 0, 0));
    let Some(latest) = parse_semver(latest_version) else {
        return true;
    };
    if current != latest {
        return current < latest;
    }
    match (current_build, latest_build) {
        (Some(current_build), Some(latest_build)) => current_build < latest_build,
        _ => false,
    }
}

fn classify(
    latest_version: &str,
    latest_build: Option<u32>,
    _deadline_utc_ms: i64,
    _locked: bool,
    current_version: &str,
    current_build: Option<u32>,
    _trusted_utc_ms: i64,
) -> (GateStatus, i64) {
    if !outdated(current_version, current_build, latest_version, latest_build) {
        return (GateStatus::Verified, 0);
    }
    (GateStatus::UpdateAvailable, 0)
}

fn verify_signature(
    bytes: &[u8],
    signature_b64: &str,
    public_key_hex: &str,
) -> Result<(), SignedError> {
    if bytes.is_empty() || bytes.len() > MAX_MANIFEST_BYTES {
        return Err(SignedError::Manifest("manifest_size".into()));
    }
    let raw_key = hex::decode(public_key_hex.trim()).map_err(|_| SignedError::Signature)?;
    let key_bytes: [u8; 32] = raw_key.try_into().map_err(|_| SignedError::Signature)?;
    let key = VerifyingKey::from_bytes(&key_bytes).map_err(|_| SignedError::Signature)?;
    let raw_signature = base64::engine::general_purpose::STANDARD
        .decode(signature_b64.trim().as_bytes())
        .map_err(|_| SignedError::Signature)?;
    let signature = Signature::from_slice(&raw_signature).map_err(|_| SignedError::Signature)?;
    key.verify_strict(bytes, &signature)
        .map_err(|_| SignedError::Signature)
}

fn parse_signed_with_key(
    bytes: &[u8],
    signature_b64: &str,
    public_key_hex: &str,
    trusted_utc_ms: i64,
    current_version: &str,
    current_build: Option<u32>,
) -> Result<(PersistedGate, GateStatus, i64), SignedError> {
    verify_signature(bytes, signature_b64, public_key_hex)?;
    let manifest: VersionManifest =
        serde_json::from_slice(bytes).map_err(|_| SignedError::Manifest("manifest_json".into()))?;
    let latest_version = manifest.latest_version.trim().to_string();
    if parse_semver(&latest_version).is_none() {
        return Err(SignedError::Manifest("invalid_version".into()));
    }
    let release_utc_ms = manifest
        .release_utc
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(parse_utc_ms)
        .filter(|value| {
            (MIN_TRUSTED_UTC_MS..MIN_TRUSTED_UTC_MS + 60 * 365 * DAY_MS).contains(value)
        })
        .unwrap_or(0);
    let _ = &manifest.deadline_utc;
    let deadline_utc_ms = 0;
    if trusted_utc_ms < MIN_TRUSTED_UTC_MS {
        return Err(SignedError::Manifest("invalid_server_date".into()));
    }
    let optional_url = |value: Option<&str>, field: &str| -> Result<String, SignedError> {
        match value.map(str::trim).filter(|raw| !raw.is_empty()) {
            None => Ok(String::new()),
            Some(raw) if is_https_url(raw) => Ok(raw.to_string()),
            Some(_) => Err(SignedError::Manifest(format!("invalid_{field}"))),
        }
    };
    let release_page_url = optional_url(manifest.release_page_url.as_deref(), "release_page")?;
    let android_download_url =
        optional_url(manifest.android_download_url.as_deref(), "android_download")?;
    let windows_download_url =
        optional_url(manifest.windows_download_url.as_deref(), "windows_download")?;
    let (status, _remaining) = classify(
        &latest_version,
        manifest.latest_build,
        deadline_utc_ms,
        false,
        current_version,
        current_build,
        trusted_utc_ms,
    );
    let state = PersistedGate {
        schema: 1,
        app_version: current_version.to_string(),
        app_build: current_build.unwrap_or(0),
        last_verified_utc_ms: trusted_utc_ms,
        anchor_monotonic_ms: 0,
        anchor_boot_id: String::new(),
        latest_version,
        latest_build: manifest.latest_build.unwrap_or(0),
        release_utc_ms,
        deadline_utc_ms,
        release_page_url,
        android_download_url,
        windows_download_url,
        notes_en: manifest.notes_en.unwrap_or_default(),
        notes_fa_af: manifest.notes_fa_af.unwrap_or_default(),
        locked: false,
    };
    Ok((state, status, _remaining))
}

fn build_report(
    state: Option<&PersistedGate>,
    status: GateStatus,
    failure: Option<String>,
    trusted_utc_ms: Option<i64>,
    _remaining_ms: i64,
    prefer_windows: bool,
    platform: &PlatformCheck,
) -> GateReport {
    let mut download_url = None;
    let mut release_page_url = None;
    let mut notes_en = None;
    let mut notes_fa_af = None;
    if let Some(state) = state {
        release_page_url = if state.release_page_url.is_empty() {
            None
        } else {
            Some(state.release_page_url.clone())
        };
        let preferred = if prefer_windows {
            if !state.windows_download_url.is_empty() {
                Some(state.windows_download_url.clone())
            } else {
                release_page_url.clone()
            }
        } else if !state.android_download_url.is_empty() {
            Some(state.android_download_url.clone())
        } else {
            release_page_url.clone().or_else(|| {
                if state.windows_download_url.is_empty() {
                    None
                } else {
                    Some(state.windows_download_url.clone())
                }
            })
        };
        download_url = preferred;
        if !state.notes_en.is_empty() {
            notes_en = Some(state.notes_en.clone());
        }
        if !state.notes_fa_af.is_empty() {
            notes_fa_af = Some(state.notes_fa_af.clone());
        }
    }
    if download_url.is_none() {
        download_url = Some(registry::release_page_url());
    }
    if release_page_url.is_none() {
        release_page_url = Some(registry::release_page_url());
    }
    GateReport {
        status: status.as_str().to_string(),
        failure,
        latest_version: state.map(|value| value.latest_version.clone()),
        latest_build: state
            .and_then(|value| (value.latest_build > 0).then_some(value.latest_build)),
        release_utc_ms: state.map(|value| value.release_utc_ms),
        deadline_utc_ms: None,
        trusted_utc_ms,
        remaining_ms: None,
        days_left: None,
        download_url,
        release_page_url,
        notes_en,
        notes_fa_af,
        platform_ok: platform.ok,
        platform_reason: if platform.ok {
            None
        } else {
            Some(platform.reason.clone())
        },
        socials_digest: registry::socials_digest(),
    }
}

pub fn verify_manifest(
    manifest_bytes: &[u8],
    signature_b64: &str,
    http_date_utc_ms: i64,
    source_url: &str,
    current_version: &str,
    current_build: Option<u32>,
    prefer_windows: bool,
    allow_dev_origin: bool,
) -> GateReport {
    let platform = platform_check();
    if compromised() {
        return build_report(
            None,
            GateStatus::TamperDetected,
            Some("socials_tampered".into()),
            None,
            0,
            prefer_windows,
            &platform,
        );
    }
    let effective_dev = allow_dev_origin && (cfg!(test) || registry::dev_origin_allowed());
    let official_mirror = source_url.trim() == registry::manifest_url()
        || registry::version_mirrors()
            .iter()
            .any(|m| m == source_url.trim());
    if !effective_dev && !official_mirror {
        return build_report(
            None,
            GateStatus::TamperDetected,
            Some("origin_mismatch".into()),
            None,
            0,
            prefer_windows,
            &platform,
        );
    }
    if effective_dev
        && !(source_url.trim().starts_with("https://")
            || source_url.trim().starts_with("http://127.0.0.1")
            || source_url.trim().starts_with("http://localhost"))
    {
        return build_report(
            None,
            GateStatus::TamperDetected,
            Some("origin_mismatch".into()),
            None,
            0,
            prefer_windows,
            &platform,
        );
    }
    let Some(clock) = clock_snapshot() else {
        return build_report(
            None,
            GateStatus::OfflineUnverified,
            Some("clock_unavailable".into()),
            None,
            0,
            prefer_windows,
            &platform,
        );
    };
    let key_hex = registry::version_public_key_hex();
    match parse_signed_with_key(
        manifest_bytes,
        signature_b64,
        &key_hex,
        http_date_utc_ms,
        current_version,
        current_build,
    ) {
        Err(SignedError::Signature) => build_report(
            None,
            GateStatus::TamperDetected,
            Some("bad_signature".into()),
            None,
            0,
            prefer_windows,
            &platform,
        ),
        Err(SignedError::Manifest(reason)) => build_report(
            None,
            GateStatus::OfflineUnverified,
            Some(reason),
            None,
            0,
            prefer_windows,
            &platform,
        ),
        Ok((mut state, status, remaining_ms)) => {
            state.anchor_monotonic_ms = clock.monotonic_ms;
            state.anchor_boot_id = clock.boot_id.clone().unwrap_or_default();
            state.locked = false;
            if let Some(path) = state_path() {
                if !effective_dev {
                    if let Some(prev) = load_state_from(&path) {
                        let date_rollback = http_date_utc_ms + 60_000 < prev.last_verified_utc_ms;
                        let version_rollback = match (
                            parse_semver(&state.latest_version),
                            parse_semver(&prev.latest_version),
                        ) {
                            (Some(new_v), Some(old_v)) => {
                                new_v < old_v
                                    || (new_v == old_v
                                        && state.latest_build > 0
                                        && prev.latest_build > 0
                                        && state.latest_build < prev.latest_build)
                            }
                            _ => false,
                        };
                        if date_rollback || version_rollback {
                            return build_report(
                                Some(&prev),
                                GateStatus::TamperDetected,
                                Some("rollback_detected".into()),
                                None,
                                0,
                                prefer_windows,
                                &platform,
                            );
                        }
                    }
                }
                let _ = save_state_to(&path, &state);
            }
            let status = if platform.ok {
                status
            } else {
                GateStatus::TamperDetected
            };
            build_report(
                Some(&state),
                status,
                if platform.ok {
                    None
                } else {
                    Some(platform.reason.clone())
                },
                Some(http_date_utc_ms),
                remaining_ms,
                prefer_windows,
                &platform,
            )
        }
    }
}

struct OfflineOutcome {
    status: GateStatus,
    failure: Option<String>,
    trusted_utc_ms: Option<i64>,
    remaining_ms: i64,
}

fn offline_eval(
    state: &PersistedGate,
    clock: Option<&ClockSnapshot>,
    current_version: &str,
    current_build: Option<u32>,
) -> OfflineOutcome {
    let trusted_utc_ms = clock
        .map(|snapshot| snapshot.utc_ms)
        .or_else(|| (state.last_verified_utc_ms > 0).then_some(state.last_verified_utc_ms));
    let (status, _) = classify(
        &state.latest_version,
        (state.latest_build > 0).then_some(state.latest_build),
        0,
        false,
        current_version,
        current_build,
        trusted_utc_ms.unwrap_or(0),
    );
    OfflineOutcome {
        status,
        failure: None,
        trusted_utc_ms,
        remaining_ms: 0,
    }
}

pub fn offline_report(
    current_version: &str,
    current_build: Option<u32>,
    prefer_windows: bool,
) -> GateReport {
    let platform = platform_check();
    if compromised() {
        return build_report(
            None,
            GateStatus::TamperDetected,
            Some("socials_tampered".into()),
            None,
            0,
            prefer_windows,
            &platform,
        );
    }
    if !platform.ok {
        return build_report(
            None,
            GateStatus::TamperDetected,
            Some(platform.reason.clone()),
            None,
            0,
            prefer_windows,
            &platform,
        );
    }
    let Some(path) = state_path() else {
        return build_report(
            None,
            GateStatus::Verified,
            None,
            None,
            0,
            prefer_windows,
            &platform,
        );
    };
    let Some(state) = load_state_from(&path) else {
        return build_report(
            None,
            GateStatus::Verified,
            None,
            None,
            0,
            prefer_windows,
            &platform,
        );
    };
    let clock = clock_snapshot();
    let outcome = offline_eval(&state, clock.as_ref(), current_version, current_build);
    build_report(
        Some(&state),
        outcome.status,
        outcome.failure,
        outcome.trusted_utc_ms,
        outcome.remaining_ms,
        prefer_windows,
        &platform,
    )
}

pub fn engine_guard(engine: &str) -> anyhow::Result<()> {
    #[cfg(test)]
    if crate::runtime::store().is_err() {
        return Ok(());
    }
    let platform = platform_check();
    if !platform.ok {
        anyhow::bail!(
            "{ERR_INTEGRITY_FAILED}: {}; {engine} engine refused",
            platform.reason
        );
    }
    if compromised() {
        anyhow::bail!("{ERR_INTEGRITY_FAILED}: socials registry mismatch; {engine} engine refused");
    }
    Ok(())
}

pub fn gate_engine_check(
    _app_data_dir: &str,
    _current_version: &str,
    _current_build: Option<u32>,
) -> anyhow::Result<()> {
    let platform = platform_check();
    if !platform.ok {
        anyhow::bail!(
            "{ERR_INTEGRITY_FAILED}: {}; engine refused",
            platform.reason
        );
    }
    if compromised() {
        anyhow::bail!("{ERR_INTEGRITY_FAILED}: socials registry mismatch; engine refused");
    }
    Ok(())
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn gate_dir_check(_app_data_dir: &str, engine: &str) -> anyhow::Result<()> {
    let platform = platform_check();
    if !platform.ok {
        anyhow::bail!(
            "{ERR_INTEGRITY_FAILED}: {}; {engine} engine refused",
            platform.reason
        );
    }
    if compromised() {
        anyhow::bail!("{ERR_INTEGRITY_FAILED}: socials registry mismatch; {engine} engine refused");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    const TEST_SEED: [u8; 32] = [3u8; 32];

    fn test_key_hex() -> String {
        hex::encode(
            SigningKey::from_bytes(&TEST_SEED)
                .verifying_key()
                .to_bytes(),
        )
    }

    fn signed_manifest(release_utc: &str, deadline_utc: Option<&str>) -> (Vec<u8>, String) {
        let mut value = serde_json::json!({
            "latest_version": "1.1.0",
            "latest_build": 2,
            "release_utc": release_utc,
            "release_page_url": "https://github.com/HM-dev3/Vesper/releases/latest",
            "android_download_url": "https://github.com/HM-dev3/Vesper/releases/download/v1.1.0/vesper.apk",
            "windows_download_url": "https://github.com/HM-dev3/Vesper/releases/download/v1.1.0/Vesper-Setup.exe",
            "notes_en": "notes",
            "notes_fa_af": "یادداشت"
        });
        if let Some(deadline) = deadline_utc {
            value["deadline_utc"] = serde_json::Value::String(deadline.to_string());
        }
        let bytes = serde_json::to_vec(&value).unwrap();
        let signature = base64::engine::general_purpose::STANDARD
            .encode(SigningKey::from_bytes(&TEST_SEED).sign(&bytes).to_bytes());
        (bytes, signature)
    }

    fn trusted_ms() -> i64 {
        1_800_000_000_000
    }

    fn sample_state(trusted: i64, deadline: i64) -> PersistedGate {
        PersistedGate {
            schema: 1,
            app_version: "1.0.0".into(),
            app_build: 1,
            last_verified_utc_ms: trusted,
            anchor_monotonic_ms: 10_000,
            anchor_boot_id: "boot-a".into(),
            latest_version: "1.1.0".into(),
            latest_build: 2,
            release_utc_ms: trusted,
            deadline_utc_ms: deadline,
            release_page_url: "https://github.com/HM-dev3/Vesper/releases/latest".into(),
            android_download_url: String::new(),
            windows_download_url: String::new(),
            notes_en: String::new(),
            notes_fa_af: String::new(),
            locked: false,
        }
    }

    fn clock(monotonic: u64, boot: &str) -> ClockSnapshot {
        ClockSnapshot {
            utc_ms: trusted_ms(),
            monotonic_ms: monotonic,
            boot_id: Some(boot.into()),
        }
    }

    #[test]
    fn signed_manifest_round_trips_and_classifies_without_timer() {
        let release = chrono::DateTime::from_timestamp_millis(trusted_ms())
            .unwrap()
            .to_rfc3339();
        let (bytes, signature) = signed_manifest(&release, None);
        let (state, status, remaining) = parse_signed_with_key(
            &bytes,
            &signature,
            &test_key_hex(),
            trusted_ms(),
            "1.0.0",
            Some(1),
        )
        .map_err(|_| panic!("expected valid manifest"))
        .unwrap();
        assert_eq!(status, GateStatus::UpdateAvailable);
        assert_eq!(state.deadline_utc_ms, 0);
        assert_eq!(remaining, 0);
        assert!(!state.locked);

        let report = build_report(
            Some(&state),
            status,
            None,
            Some(trusted_ms()),
            remaining,
            false,
            &PlatformCheck::pass(),
        );
        assert_eq!(report.deadline_utc_ms, None);
        assert_eq!(report.remaining_ms, None);
        assert_eq!(report.days_left, None);
    }

    #[test]
    fn tampered_manifest_is_rejected() {
        let release = chrono::DateTime::from_timestamp_millis(trusted_ms())
            .unwrap()
            .to_rfc3339();
        let (mut bytes, signature) = signed_manifest(&release, None);
        let last = bytes.len() - 1;
        bytes[last] ^= 0x01;
        assert!(matches!(
            parse_signed_with_key(
                &bytes,
                &signature,
                &test_key_hex(),
                trusted_ms(),
                "1.0.0",
                Some(1)
            ),
            Err(SignedError::Signature)
        ));
    }

    #[test]
    fn manifest_without_release_utc_or_with_past_deadline_still_verifies() {
        let release = chrono::DateTime::from_timestamp_millis(trusted_ms())
            .unwrap()
            .to_rfc3339();
        let (bytes, signature) = signed_manifest(&release, Some("2020-01-01T00:00:00Z"));
        let (state, status, remaining) = parse_signed_with_key(
            &bytes,
            &signature,
            &test_key_hex(),
            trusted_ms(),
            "1.0.0",
            Some(1),
        )
        .map_err(|_| panic!("expected valid manifest"))
        .unwrap();
        assert_eq!(status, GateStatus::UpdateAvailable);
        assert!(!state.locked);
        assert_eq!(remaining, 0);

        let minimal = serde_json::json!({
            "latest_version": "1.1.0",
            "latest_build": 2
        });
        let raw = serde_json::to_vec(&minimal).unwrap();
        let sig = base64::engine::general_purpose::STANDARD
            .encode(SigningKey::from_bytes(&TEST_SEED).sign(&raw).to_bytes());
        let (state_min, status_min, _) =
            parse_signed_with_key(&raw, &sig, &test_key_hex(), trusted_ms(), "1.0.0", Some(1))
                .map_err(|_| panic!("expected minimal manifest to verify"))
                .unwrap();
        assert_eq!(status_min, GateStatus::UpdateAvailable);
        assert!(!state_min.locked);
    }

    #[test]
    fn past_deadline_never_locks_engine_state() {
        let release_ms = trusted_ms() - 8 * DAY_MS;
        let release = chrono::DateTime::from_timestamp_millis(release_ms)
            .unwrap()
            .to_rfc3339();
        let (bytes, signature) = signed_manifest(&release, None);
        let (mut state, status, _) = parse_signed_with_key(
            &bytes,
            &signature,
            &test_key_hex(),
            trusted_ms(),
            "1.0.0",
            Some(1),
        )
        .map_err(|_| panic!("expected valid manifest"))
        .unwrap();
        assert_eq!(status, GateStatus::UpdateAvailable);
        assert!(!state.locked);
        state.anchor_monotonic_ms = 10_000;
        state.anchor_boot_id = "boot-a".into();
        let clock = clock(10_000, "boot-a");
        let outcome = offline_eval(&state, Some(&clock), "1.0.0", Some(1));
        assert_eq!(outcome.status, GateStatus::UpdateAvailable);
    }

    #[test]
    fn offline_checks_stay_non_blocking_across_reboots_and_clock_shifts() {
        let mut state = sample_state(trusted_ms(), 0);
        state.locked = true;
        let fresh = clock(10_000 + 60_000, "boot-a");
        let outcome = offline_eval(&state, Some(&fresh), "1.0.0", Some(1));
        assert_eq!(outcome.status, GateStatus::UpdateAvailable);

        let rebooted = clock(11_000, "boot-b");
        assert_eq!(
            offline_eval(&state, Some(&rebooted), "1.0.0", Some(1)).status,
            GateStatus::UpdateAvailable
        );

        let reset = clock(9_000, "boot-a");
        assert_eq!(
            offline_eval(&state, Some(&reset), "1.0.0", Some(1)).status,
            GateStatus::UpdateAvailable
        );

        let stale = clock(10_000 + 30 * DAY_MS as u64, "boot-a");
        assert_eq!(
            offline_eval(&state, Some(&stale), "1.0.0", Some(1)).status,
            GateStatus::UpdateAvailable
        );
        assert_eq!(
            offline_eval(&state, None, "1.0.0", Some(1)).status,
            GateStatus::UpdateAvailable
        );

        let upgraded = clock(10_000 + 60_000, "boot-a");
        assert_eq!(
            offline_eval(&state, Some(&upgraded), "1.1.0", Some(2)).status,
            GateStatus::Verified
        );
    }

    #[test]
    fn socials_digest_is_sealed() {
        assert!(authorize_socials(&registry::socials_digest()));
        assert!(!authorize_socials("00"));
        assert!(compromised());
        INTEGRITY_COMPROMISED.store(false, Ordering::SeqCst);
    }

    #[cfg(windows)]
    #[test]
    fn windows_clock_reports_a_stable_boot_identity() {
        let first = clock_snapshot().expect("windows clock");
        let second = clock_snapshot().expect("windows clock");
        assert!(first.monotonic_ms > 0);
        assert!(first.boot_id.is_some());
        assert!(second.boot_id.is_some());
    }

    #[test]
    fn persisted_gate_is_hmac_authenticated_and_rejects_tamper() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(STATE_FILE);
        let state = sample_state(trusted_ms(), 0);
        save_state_to(&path, &state).unwrap();
        assert!(load_state_from(&path).is_some());

        let raw = std::fs::read_to_string(&path).unwrap();
        let mut v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let data = v["data"].as_str().unwrap().to_string();
        let mut flipped = data.into_bytes();
        flipped[2] = if flipped[2] == b'A' { b'B' } else { b'A' };
        v["data"] = serde_json::Value::String(String::from_utf8(flipped).unwrap());
        std::fs::write(&path, serde_json::to_vec(&v).unwrap()).unwrap();
        assert!(load_state_from(&path).is_none());

        std::fs::write(&path, serde_json::to_vec(&state).unwrap()).unwrap();
        assert!(load_state_from(&path).is_none());
    }

    #[test]
    fn gate_engine_check_allows_stale_locked_or_missing_state_unless_tampered() {
        let empty_dir = tempfile::tempdir().unwrap();
        assert!(gate_engine_check(&empty_dir.path().to_string_lossy(), "1.0.0", Some(1)).is_ok());

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(STATE_FILE);
        let snap = clock_snapshot().unwrap();
        let mut state = sample_state(snap.utc_ms, snap.utc_ms - 1_000);
        state.anchor_monotonic_ms = snap.monotonic_ms;
        state.anchor_boot_id = snap.boot_id.unwrap_or_default();
        state.locked = true;
        save_state_to(&path, &state).unwrap();

        let dir_str = dir.path().to_string_lossy().to_string();
        assert!(gate_engine_check(&dir_str, "1.0.0", Some(1)).is_ok());
        assert!(gate_engine_check(&dir_str, "1.1.0", Some(2)).is_ok());

        INTEGRITY_COMPROMISED.store(true, Ordering::SeqCst);
        assert!(gate_engine_check(&dir_str, "1.1.0", Some(2)).is_err());
        INTEGRITY_COMPROMISED.store(false, Ordering::SeqCst);
    }
}
