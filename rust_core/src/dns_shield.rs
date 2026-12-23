use std::sync::{Mutex, OnceLock};

use anyhow::{bail, Result};
use sha2::{Digest, Sha256};

use crate::models::{
    DnsConnectOptions, DnsCustomResolver, DnsFilterSettings, DnsFilterUpdateStatus,
    DnsFilterUpdateSummary, DnsOverride, DnsPreset, DnsRaceOptions, DnsRaceResult, DnsSettings,
    DnsTunnelBundle,
};
use crate::runtime;

const SETTINGS_KEY: &str = "dns_shield_settings";

static FILTER_STATUS: OnceLock<Mutex<DnsFilterUpdateStatus>> = OnceLock::new();
static FILTER_RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

fn filter_status_cell() -> &'static Mutex<DnsFilterUpdateStatus> {
    FILTER_STATUS.get_or_init(|| Mutex::new(DnsFilterUpdateStatus::default()))
}

fn filter_runtime() -> &'static tokio::runtime::Runtime {
    FILTER_RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("building the filter updater runtime")
    })
}

pub fn presets() -> Vec<DnsPreset> {
    dns_core::PRESETS
        .iter()
        .map(presets_bridge::to_model)
        .collect()
}

pub fn settings() -> Result<DnsSettings> {
    let store = runtime::store()?;
    match store.kv_get(SETTINGS_KEY)? {
        Some(value) => Ok(serde_json::from_str(&value).unwrap_or_default()),
        None => Ok(DnsSettings::default()),
    }
}

pub fn save_settings(settings: DnsSettings) -> Result<DnsSettings> {
    let settings = normalize_settings(settings)?;
    let store = runtime::store()?;
    store.kv_set(SETTINGS_KEY, &serde_json::to_string(&settings)?)?;
    Ok(settings)
}

pub fn filter_settings() -> Result<DnsFilterSettings> {
    let store = dns_core::OverrideStore::open(&runtime::data_dir()?)?;
    let settings = store.filter_settings()?;
    Ok(DnsFilterSettings {
        base_tier: settings.base_tier,
        tif_tier: settings.tif_tier,
        active_vft: settings.active_vft,
        compiled_count: settings.compiled_count,
        vft_bytes: settings.vft_bytes,
        updated_at: settings.updated_at,
        load_ms: settings.load_ms,
    })
}

pub fn filter_update_status() -> DnsFilterUpdateStatus {
    filter_status_cell()
        .lock()
        .map(|status| status.clone())
        .unwrap_or_default()
}

pub fn start_filter_update(base_tier: String, tif_tier: String) -> Result<DnsFilterUpdateStatus> {
    if !dns_core::catalog::validate_base(&base_tier) {
        bail!("unknown HaGeZi base tier {base_tier}");
    }
    if !dns_core::catalog::validate_tif(&tif_tier) {
        bail!("unknown HaGeZi TIF tier {tif_tier}");
    }
    {
        let mut status = filter_status_cell()
            .lock()
            .map_err(|_| anyhow::anyhow!("filter status lock poisoned"))?;
        if status.running {
            return Ok(status.clone());
        }
        *status = DnsFilterUpdateStatus {
            running: true,
            phase: "starting".into(),
            message: "Preparing the HaGeZi download".into(),
            base_tier: base_tier.clone(),
            tif_tier: tif_tier.clone(),
            ..Default::default()
        };
    }
    let initial = filter_update_status();
    let directory = runtime::data_dir()?;
    filter_runtime().spawn(async move {
        let progress_cell = filter_status_cell();
        let result = dns_core::update_filter(&directory, &base_tier, &tif_tier, |progress| {
            if let Ok(mut status) = progress_cell.lock() {
                status.phase = progress.phase;
                status.message = progress.message;
                status.downloaded_bytes = progress.downloaded_bytes;
                status.processed_domains = progress.processed_domains;
                status.base_domains = progress.base_domains;
                status.tif_domains = progress.tif_domains;
            }
        })
        .await;
        if let Ok(mut status) = progress_cell.lock() {
            status.running = false;
            match result {
                Ok(summary) => {
                    status.phase = "ready".into();
                    status.message = format!(
                        "{} domains · {} KB VFT · {} ms load",
                        summary.compiled_domains,
                        summary.vft_bytes / 1024,
                        summary.load_ms
                    );
                    status.base_domains = summary.base_domains;
                    status.tif_domains = summary.tif_domains;
                    status.downloaded_bytes = summary.downloaded_bytes;
                    status.result = Some(DnsFilterUpdateSummary {
                        base_tier: summary.base_tier,
                        tif_tier: summary.tif_tier,
                        base_domains: summary.base_domains,
                        tif_domains: summary.tif_domains,
                        compiled_domains: summary.compiled_domains,
                        duplicates_removed: summary.duplicates_removed,
                        downloaded_bytes: summary.downloaded_bytes,
                        not_modified: summary.not_modified,
                        vft_bytes: summary.vft_bytes,
                        load_ms: summary.load_ms,
                        filter_ram_bytes: summary.filter_ram_bytes,
                        active_vft: summary.active_vft,
                        updated_at: summary.updated_at,
                    });
                    status.error = None;
                }
                Err(error) => {
                    status.phase = "error".into();
                    status.message = error.to_string();
                    status.error = Some(format!("{error:#}"));
                }
            }
        }
    });
    Ok(initial)
}

pub fn clear_overrides() -> Result<Vec<DnsOverride>> {
    let directory = runtime::data_dir()?;
    let store = dns_core::OverrideStore::open(&directory)?;
    store.clear()?;
    Ok(Vec::new())
}

pub fn custom_resolvers() -> Result<Vec<DnsCustomResolver>> {
    let store = dns_core::OverrideStore::open(&runtime::data_dir()?)?;
    Ok(store
        .custom_resolvers()?
        .into_iter()
        .map(|resolver| DnsCustomResolver {
            id: resolver.id,
            name: resolver.name,
            protocol: resolver.protocol,
            endpoint: resolver.endpoint,
            hostname: resolver.hostname,
            bootstrap_v4: resolver.bootstrap_v4,
            bootstrap_v6: resolver.bootstrap_v6,
            updated_at: resolver.updated_at,
        })
        .collect())
}

pub fn save_custom_resolver(
    id: Option<String>,
    name: String,
    protocol: String,
    endpoint: String,
    hostname: String,
    bootstrap_v4: Vec<String>,
    bootstrap_v6: Vec<String>,
) -> Result<DnsCustomResolver> {
    let name = name.trim();
    let protocol = protocol.trim().to_ascii_lowercase();
    let endpoint = endpoint.trim();
    let hostname = hostname.trim();
    if name.is_empty() || endpoint.is_empty() {
        bail!("a resolver name and endpoint are required");
    }
    if !matches!(protocol.as_str(), "doq" | "doh" | "dot" | "udp") {
        bail!("resolver protocol must be doq, doh, dot or udp");
    }
    if bootstrap_v4
        .iter()
        .chain(bootstrap_v6.iter())
        .all(|value| value.trim().is_empty())
    {
        bail!("at least one bootstrap IP is required");
    }
    let now = crate::unix_now();
    let id = id.unwrap_or_else(|| {
        let mut hasher = Sha256::new();
        hasher.update(name.as_bytes());
        hasher.update(endpoint.as_bytes());
        hasher.update(now.to_be_bytes());
        format!("{:x}", hasher.finalize())[..16].to_string()
    });
    let resolver = dns_core::CustomResolverRow {
        id,
        name: name.into(),
        protocol,
        endpoint: endpoint.into(),
        hostname: hostname.into(),
        bootstrap_v4: bootstrap_v4
            .into_iter()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .collect(),
        bootstrap_v6: bootstrap_v6
            .into_iter()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .collect(),
        updated_at: now,
    };
    let store = dns_core::OverrideStore::open(&runtime::data_dir()?)?;
    store.save_custom_resolver(&resolver)?;
    Ok(DnsCustomResolver {
        id: resolver.id,
        name: resolver.name,
        protocol: resolver.protocol,
        endpoint: resolver.endpoint,
        hostname: resolver.hostname,
        bootstrap_v4: resolver.bootstrap_v4,
        bootstrap_v6: resolver.bootstrap_v6,
        updated_at: resolver.updated_at,
    })
}

pub fn delete_custom_resolver(id: String) -> Result<()> {
    let store = dns_core::OverrideStore::open(&runtime::data_dir()?)?;
    store.delete_custom_resolver(&id)
}

pub fn overrides() -> Result<Vec<DnsOverride>> {
    let directory = runtime::data_dir()?;
    let store = dns_core::OverrideStore::open(&directory)?;
    Ok(store
        .list()?
        .into_iter()
        .map(|entry| DnsOverride {
            domain: entry.domain,
            action: entry.action,
            updated_at: entry.updated_at,
        })
        .collect())
}

pub fn set_override(domain: String, allow: bool) -> Result<Vec<DnsOverride>> {
    let directory = runtime::data_dir()?;
    let store = dns_core::OverrideStore::open(&directory)?;
    store.set(&domain, allow, crate::unix_now())?;
    drop(store);
    overrides()
}

pub fn remove_override(domain: String) -> Result<Vec<DnsOverride>> {
    let directory = runtime::data_dir()?;
    let store = dns_core::OverrideStore::open(&directory)?;
    store.remove(&domain)?;
    drop(store);
    #[cfg(target_os = "windows")]
    let _ = crate::windows_dns_server::remove_override(&domain);
    overrides()
}

pub fn prepare(options: DnsConnectOptions) -> Result<DnsTunnelBundle> {
    crate::integrity::engine_guard("dns")?;
    let preset = dns_core::presets::find(&options.resolver_id);
    let custom = if preset.is_none() {
        let store = dns_core::OverrideStore::open(&runtime::data_dir()?)?;
        store
            .custom_resolvers()?
            .into_iter()
            .find(|resolver| resolver.id == options.resolver_id)
    } else {
        None
    };
    let (resolver_id, resolver_label) = match (preset, custom.as_ref()) {
        (Some(preset), _) => (preset.id.to_string(), preset.label.to_string()),
        (None, Some(custom)) => ("custom".to_string(), custom.name.clone()),
        _ => bail!("unknown DNS resolver {}", options.resolver_id),
    };
    let preferences = runtime::store()?.preferences()?;
    let blocked_packages: Vec<String> = options
        .blocked_packages
        .iter()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect();
    let excluded: Vec<String> = if preferences.split_tunneling {
        preferences
            .excluded_packages
            .clone()
            .into_iter()
            .filter(|package| !blocked_packages.contains(package))
            .collect()
    } else {
        Vec::new()
    };
    let block_mode = if options.block_mode.eq_ignore_ascii_case("nxdomain") {
        "nxdomain"
    } else {
        "zero"
    };
    if !blocked_packages.is_empty() {
        let directory = runtime::data_dir()?;
        let adblock = preferences
            .ad_block_dns
            .then(|| directory.join("shield").join("adblock.srs"))
            .filter(|path| path.is_file())
            .map(|path| path.display().to_string());
        let (clash_port, secret) = passthrough_ports()?;
        let config = passthrough_config(&blocked_packages, adblock.as_deref(), clash_port, &secret);
        let bundle = serde_json::json!({
            "engine": "vpn",
            "excludedPackages": [],
            "plans": [{
                "label": "App Firewall · DNS Shield",
                "mode": "firewall_direct",
                "protocol": "DIRECT",
                "location": resolver_label,
                "expectedExitIp": "",
                "expectsWarp": false,
                "clashPort": clash_port,
                "clashSecret": secret,
                "config": config,
                "dnsPassthrough": true
            }]
        });
        save_settings(DnsSettings {
            resolver_id: options.resolver_id.clone(),
            block_mode: block_mode.into(),
        })?;
        return Ok(DnsTunnelBundle {
            json: bundle.to_string(),
            resolver_id,
            resolver_label,
            excluded_packages: excluded,
        });
    }
    let directory = runtime::data_dir()?;
    let store = dns_core::OverrideStore::open(&directory)?;
    let (allow, block) = store.load_filter_data()?;
    let custom_json = custom.as_ref().map(|resolver| {
        serde_json::json!({
            "protocol": resolver.protocol,
            "hostname": resolver.hostname,
            "endpoint": resolver.endpoint,
            "bootstrapV4": resolver.bootstrap_v4,
            "bootstrapV6": resolver.bootstrap_v6
        })
    });
    let json = serde_json::json!({
        "engine": "dns",
        "excludedPackages": excluded,
        "dns": {
            "resolverId": resolver_id,
            "custom": custom_json,
            "blockMode": block_mode,
            "allow": allow,
            "block": block,
            "cacheCapacity": 4096,
            "staleGraceSecs": 600
        }
    })
    .to_string();
    save_settings(DnsSettings {
        resolver_id: options.resolver_id.clone(),
        block_mode: block_mode.into(),
    })?;
    Ok(DnsTunnelBundle {
        json,
        resolver_id,
        resolver_label,
        excluded_packages: excluded,
    })
}

fn passthrough_ports() -> Result<(u16, String)> {
    use rand::rngs::OsRng;
    use rand::RngCore;
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    drop(listener);
    let mut buffer = vec![0u8; 32];
    OsRng.fill_bytes(&mut buffer);
    Ok((
        port,
        buffer.iter().map(|byte| format!("{byte:02x}")).collect(),
    ))
}

pub fn passthrough_config(
    blocked: &[String],
    adblock: Option<&str>,
    clash_port: u16,
    secret: &str,
) -> serde_json::Value {
    let mut dns_rules = vec![serde_json::json!({
        "package_name": blocked,
        "action": "reject"
    })];
    let mut route_rules = vec![
        serde_json::json!({ "package_name": blocked, "action": "reject" }),
        serde_json::json!({
            "action": "sniff",
            "sniffer": ["tls", "http", "quic"],
            "timeout": "300ms"
        }),
        serde_json::json!({ "protocol": "dns", "action": "hijack-dns" }),
        serde_json::json!({
            "ip_is_private": true,
            "action": "route",
            "outbound": "direct"
        }),
    ];
    let mut route = serde_json::json!({
        "auto_detect_interface": true,
        "final": "direct"
    });
    if let Some(path) = adblock {
        dns_rules.push(serde_json::json!({
            "rule_set": ["vsp-adblock"],
            "action": "reject"
        }));
        route_rules.push(serde_json::json!({
            "rule_set": ["vsp-adblock"],
            "action": "reject"
        }));
        route["rule_set"] = serde_json::json!([{
            "tag": "vsp-adblock",
            "type": "local",
            "format": "binary",
            "path": path
        }]);
    }
    route["rules"] = serde_json::json!(route_rules);
    serde_json::json!({
        "log": { "level": "warn", "timestamp": true },
        "dns": {
            "servers": [
                {
                    "type": "https",
                    "tag": "doh",
                    "server": "1.1.1.1",
                    "path": "/dns-query",
                    "domain_resolver": "bootstrap",
                    "detour": "direct",
                    "connect_timeout": "3s",
                    "tls": { "enabled": true, "server_name": "cloudflare-dns.com" }
                },
                {
                    "type": "udp",
                    "tag": "bootstrap",
                    "server": "1.1.1.1",
                    "detour": "direct"
                }
            ],
            "final": "doh",
            "strategy": "ipv4_only",
            "timeout": "6s",
            "rules": dns_rules
        },
        "inbounds": [{
            "type": "tun",
            "tag": "tun-in",
            "address": ["172.19.0.1/30"],
            "auto_route": true,
            "strict_route": true,
            "mtu": 1280,
            "stack": "system"
        }],
        "outbounds": [{
            "type": "direct",
            "tag": "direct",
            "domain_resolver": "bootstrap",
            "connect_timeout": "2s",
            "tcp_fast_open": false
        }],
        "route": route,
        "experimental": {
            "clash_api": {
                "external_controller": format!("127.0.0.1:{clash_port}"),
                "secret": secret,
                "default_mode": "rule"
            }
        }
    })
}

pub fn engine_config(
    options: &DnsConnectOptions,
) -> Result<(dns_core::EngineConfig, String, String)> {
    let preset = dns_core::presets::find(&options.resolver_id);
    let custom = if preset.is_none() {
        let store = dns_core::OverrideStore::open(&runtime::data_dir()?)?;
        store
            .custom_resolvers()?
            .into_iter()
            .find(|resolver| resolver.id == options.resolver_id)
    } else {
        None
    };
    let (resolver_id, resolver_label) = match (preset, custom.as_ref()) {
        (Some(preset), _) => (preset.id.to_string(), preset.label.to_string()),
        (None, Some(custom)) => ("custom".to_string(), custom.name.clone()),
        _ => bail!("unknown DNS resolver {}", options.resolver_id),
    };
    let directory = runtime::data_dir()?;
    let store = dns_core::OverrideStore::open(&directory)?;
    let (allow, block) = store.load_filter_data()?;
    let block_mode = if options.block_mode.eq_ignore_ascii_case("nxdomain") {
        dns_core::BlockMode::NxDomain
    } else {
        dns_core::BlockMode::ZeroAddress
    };
    let custom_model = custom.map(|resolver| dns_core::CustomResolver {
        id: resolver.id,
        name: resolver.name,
        protocol: resolver.protocol,
        endpoint: resolver.endpoint,
        hostname: resolver.hostname,
        bootstrap_v4: resolver.bootstrap_v4,
        bootstrap_v6: resolver.bootstrap_v6,
    });
    let config = dns_core::EngineConfig {
        resolver_id,
        custom: custom_model,
        block_mode,
        allow,
        block,
        cache_capacity: 4096,
        stale_grace_secs: 600,
        data_dir: Some(directory),
    };
    Ok((config, options.resolver_id.clone(), resolver_label))
}

pub async fn race(options: DnsRaceOptions) -> Result<Vec<DnsRaceResult>> {
    let results = dns_core::race(dns_core::RaceOptions {
        preset_ids: options.preset_ids,
        direct_resolver: options.direct_resolver,
        samples: options.samples.clamp(3, 10) as usize,
    })
    .await?;
    Ok(results
        .into_iter()
        .map(|result| DnsRaceResult {
            preset_id: result.preset_id,
            provider: result.provider,
            label: result.label,
            protocol: result.protocol,
            fallback: result.fallback,
            median_ms: result.median_ms,
            p95_ms: result.p95_ms,
            jitter_ms: result.jitter_ms,
            loss_pct: result.loss_pct,
            attempts: result.attempts,
            successes: result.successes,
            last_error: result.last_error,
        })
        .collect())
}

fn normalize_settings(settings: DnsSettings) -> Result<DnsSettings> {
    if settings.resolver_id.trim().is_empty() {
        bail!("DNS resolver id is required");
    }
    let block_mode = if settings.block_mode.eq_ignore_ascii_case("nxdomain") {
        "nxdomain"
    } else {
        "zero"
    };
    Ok(DnsSettings {
        resolver_id: settings.resolver_id,
        block_mode: block_mode.into(),
    })
}

pub mod presets_bridge {
    use super::DnsPreset;

    pub fn to_model(preset: &dns_core::ResolverPreset) -> DnsPreset {
        DnsPreset {
            id: preset.id.into(),
            provider: preset.provider.into(),
            label: preset.label.into(),
            filter: preset.filter.into(),
            hostname: preset.hostname.into(),
            bootstrap_v4: preset
                .bootstrap_v4
                .iter()
                .map(|value| value.to_string())
                .collect(),
            bootstrap_v6: preset
                .bootstrap_v6
                .iter()
                .map(|value| value.to_string())
                .collect(),
            doq: preset.doq.map(str::to_string),
            doh: preset.doh.map(str::to_string),
            dot: preset.dot.map(str::to_string),
            udp: preset.udp.map(str::to_string),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passthrough_config_rejects_blocked_packages_and_passes_real_check() {
        let srs = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../app/assets/shield/adblock.srs");
        let config = passthrough_config(
            &["com.example.chat".to_string()],
            Some(srs.to_string_lossy().as_ref()),
            2099,
            &"a".repeat(64),
        );
        assert_eq!(config["route"]["final"], "direct");
        assert_eq!(
            config["route"]["rules"][0]["package_name"][0],
            "com.example.chat"
        );
        assert_eq!(config["route"]["rules"][0]["action"], "reject");
        assert_eq!(
            config["dns"]["rules"][0]["package_name"][0],
            "com.example.chat"
        );
        assert_eq!(config["dns"]["rules"][0]["action"], "reject");
        let engine = std::env::var("VESPER_SING_BOX_BIN")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| {
                if !cfg!(windows) {
                    return None;
                }
                let candidate = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../app/tool/vendor/windows-amd64/sing-box.exe");
                candidate.is_file().then_some(candidate)
            });
        let Some(engine) = engine else {
            eprintln!("skipping sing-box check: engine binary not available");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(&path, serde_json::to_vec_pretty(&config).unwrap()).unwrap();
        let output = std::process::Command::new(engine)
            .arg("check")
            .arg("-c")
            .arg(&path)
            .output()
            .expect("run sing-box check");
        assert!(
            output.status.success(),
            "sing-box check failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn passthrough_config_without_adblock_is_valid_json_shape() {
        let config = passthrough_config(
            &["com.a".to_string(), "com.b".to_string()],
            None,
            2099,
            &"b".repeat(64),
        );
        assert!(config["route"].get("rule_set").is_none());
        assert_eq!(config["route"]["rules"].as_array().unwrap().len(), 4);
        assert_eq!(config["dns"]["rules"].as_array().unwrap().len(), 1);
    }
}
