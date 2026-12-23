use std::collections::HashSet;
use std::fs;
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;
use vpn_core::LocationTier;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Auto,
    Base64,
    UriList,
    ClashYaml,
    VpngateCsv,
}

impl SourceKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            SourceKind::Auto => "auto",
            SourceKind::Base64 => "base64",
            SourceKind::UriList => "uri_list",
            SourceKind::ClashYaml => "clash_yaml",
            SourceKind::VpngateCsv => "vpngate_csv",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SourceSpec {
    pub id: String,
    pub kind: SourceKind,
    pub url: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub allow_http: bool,
    #[serde(default = "default_max_bytes")]
    pub max_bytes: usize,
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
    #[serde(default)]
    pub include_protocols: Vec<String>,
}

impl SourceSpec {
    pub fn protocol_filter(&self) -> anyhow::Result<Option<HashSet<vpn_core::ProtocolKind>>> {
        if self.include_protocols.is_empty() {
            return Ok(None);
        }
        let mut allowed = HashSet::new();
        for name in &self.include_protocols {
            let protocol = name
                .parse::<vpn_core::ProtocolKind>()
                .map_err(|_| anyhow::anyhow!("source {}: unknown protocol {name}", self.id))?;
            allowed.insert(protocol);
        }
        Ok(Some(allowed))
    }
}

fn default_true() -> bool {
    true
}

fn default_max_bytes() -> usize {
    8 * 1024 * 1024
}

fn default_timeout_secs() -> u64 {
    45
}

#[derive(Debug, Clone, Deserialize)]
struct SourcesFile {
    #[serde(default)]
    source: Vec<SourceSpec>,
}

pub fn load_sources(path: &Path) -> Result<Vec<SourceSpec>> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("reading source registry {}", path.display()))?;
    let file: SourcesFile =
        toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    let sources: Vec<SourceSpec> = file
        .source
        .into_iter()
        .filter(|source| source.enabled)
        .collect();
    if sources.is_empty() {
        bail!("{} contains no enabled sources", path.display());
    }

    let mut ids = HashSet::new();
    for source in &sources {
        if source.id.trim().is_empty() {
            bail!("source id must not be empty");
        }
        if !ids.insert(source.id.as_str()) {
            bail!("duplicate source id: {}", source.id);
        }
        if !(source.url.starts_with("https://")
            || (source.allow_http && source.url.starts_with("http://")))
        {
            bail!(
                "source {} must use HTTPS (plain HTTP requires allow_http = true)",
                source.id
            );
        }
        if source.max_bytes < 1024 || source.max_bytes > 64 * 1024 * 1024 {
            bail!("source {} max_bytes is outside 1 KiB..64 MiB", source.id);
        }
        if !(10..=300).contains(&source.timeout_secs) {
            bail!("source {} timeout_secs is outside 10..=300", source.id);
        }
        source
            .protocol_filter()
            .with_context(|| format!("source {} protocol filter", source.id))?;
    }
    Ok(sources)
}

#[derive(Debug, Clone, Deserialize)]
pub struct CitySpec {
    pub country: String,
    pub city: String,
    #[serde(default)]
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct TiersFile {
    #[serde(default)]
    tier1: Vec<CitySpec>,
    #[serde(default)]
    tier2: Vec<CitySpec>,
    #[serde(default)]
    tier3: Vec<CitySpec>,
    #[serde(default)]
    tier4: Vec<CitySpec>,
}

#[derive(Debug, Clone)]
struct TierEntry {
    tier: LocationTier,
    country: String,
    cities: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Tiers {
    entries: Vec<TierEntry>,
    targets: [usize; 4],
}

impl Tiers {
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("reading tier map {}", path.display()))?;
        let file: TiersFile =
            toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        let groups = [
            (LocationTier::Tier1, file.tier1),
            (LocationTier::Tier2, file.tier2),
            (LocationTier::Tier3, file.tier3),
            (LocationTier::Tier4, file.tier4),
        ];

        let mut entries = Vec::new();
        let mut targets = [0usize; 4];
        let mut seen = HashSet::new();
        for (tier, cities) in groups {
            for spec in cities {
                let country = spec.country.trim().to_ascii_uppercase();
                if country.len() != 2 || !country.bytes().all(|byte| byte.is_ascii_uppercase()) {
                    bail!("invalid tier country code {:?}", spec.country);
                }
                let city = spec.city.trim();
                if city.is_empty() {
                    bail!("tier city for {country} must not be empty");
                }
                if !seen.insert((country.clone(), city_key(city))) {
                    bail!("duplicate tier bucket {country}/{}", spec.city);
                }
                let mut cities = Vec::with_capacity(spec.aliases.len() + 1);
                cities.push(city_key(city));
                for alias in spec.aliases {
                    let key = city_key(&alias);
                    if !key.is_empty() && !cities.contains(&key) {
                        cities.push(key);
                    }
                }
                entries.push(TierEntry {
                    tier,
                    country,
                    cities,
                });
                targets[tier.as_u8() as usize - 1] += 1;
            }
        }
        if entries.len() < 150 {
            bail!(
                "tier map defines only {} target buckets; the product requires at least 150",
                entries.len()
            );
        }
        Ok(Self { entries, targets })
    }

    pub fn classify(&self, country_code: &str, city: &str) -> LocationTier {
        let country = country_code.trim().to_ascii_uppercase();
        let key = city_key(city);
        self.entries
            .iter()
            .filter(|entry| entry.country == country && entry.cities.iter().any(|c| c == &key))
            .map(|entry| entry.tier)
            .min()
            .unwrap_or(LocationTier::Tier4)
    }

    pub const fn latency_cap_ms(&self, tier: LocationTier) -> u32 {
        match tier {
            LocationTier::Tier1 => 350,
            LocationTier::Tier2 => 500,
            LocationTier::Tier3 => 650,
            LocationTier::Tier4 => 650,
        }
    }

    pub const fn target_count(&self) -> usize {
        self.targets[0] + self.targets[1] + self.targets[2] + self.targets[3]
    }

    pub const fn target_counts(&self) -> [usize; 4] {
        self.targets
    }
}

pub fn city_key(input: &str) -> String {
    input
        .nfd()
        .filter(|character| !is_combining_mark(*character))
        .collect::<String>()
        .to_ascii_lowercase()
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn shipped_tiers() -> Tiers {
        Tiers::load(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tiers.toml"
        )))
        .unwrap()
    }

    #[test]
    fn shipped_tier_map_meets_the_150_bucket_target() {
        let tiers = shipped_tiers();
        assert!(tiers.target_count() >= 150);
        assert_eq!(tiers.target_counts()[0], 15);
        assert_eq!(
            tiers.target_count(),
            tiers.target_counts().iter().sum::<usize>()
        );
    }

    #[test]
    fn tier_classification_handles_aliases_and_diacritics() {
        let tiers = shipped_tiers();
        assert_eq!(tiers.classify("US", "New York City"), LocationTier::Tier1);
        assert_eq!(
            tiers.classify("de", "Frankfurt am Main"),
            LocationTier::Tier1
        );
        assert_eq!(tiers.classify("DE", "Frankfurt"), LocationTier::Tier1);
        assert_eq!(tiers.classify("BR", "São Paulo"), LocationTier::Tier2);
        assert_eq!(tiers.classify("IN", "Bengaluru"), LocationTier::Tier3);
        assert_eq!(tiers.classify("NZ", "Christchurch"), LocationTier::Tier4);
        assert_eq!(tiers.classify("ZZ", "Nowhere"), LocationTier::Tier4);
    }

    #[test]
    fn tier_latency_caps_match_the_contract() {
        let tiers = shipped_tiers();
        assert_eq!(tiers.latency_cap_ms(LocationTier::Tier1), 350);
        assert_eq!(tiers.latency_cap_ms(LocationTier::Tier2), 500);
        assert_eq!(tiers.latency_cap_ms(LocationTier::Tier3), 650);
        assert_eq!(tiers.latency_cap_ms(LocationTier::Tier4), 650);
    }

    #[test]
    fn city_key_normalizes_case_accents_and_punctuation() {
        assert_eq!(city_key("Frankfurt am Main"), "frankfurtammain");
        assert_eq!(city_key("São Paulo"), "saopaulo");
        assert_eq!(city_key("Washington, D.C."), "washingtondc");
    }

    #[test]
    fn source_registry_validation_rejects_plain_http_and_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sources.toml");
        let mut file = fs::File::create(&path).unwrap();
        writeln!(
            file,
            r#"
[[source]]
id = "a"
kind = "auto"
url = "http://example.com/feed"
enabled = true
"#
        )
        .unwrap();
        assert!(load_sources(&path).is_err());

        let path = dir.path().join("sources2.toml");
        fs::write(
            &path,
            r#"
[[source]]
id = "a"
kind = "auto"
url = "https://example.com/feed"
[[source]]
id = "a"
kind = "auto"
url = "https://example.com/other"
"#,
        )
        .unwrap();
        assert!(load_sources(&path).is_err());
    }

    #[test]
    fn shipped_source_registry_is_protocol_diverse_and_drops_openvpn() {
        let sources = load_sources(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/sources.toml"
        )))
        .unwrap();
        assert!(sources.len() >= 20);
        assert!(!sources.iter().any(|source| source.id == "vpngate"));
        assert!(sources.iter().any(|source| source.id == "ermaozi-v2ray"));
        assert!(sources
            .iter()
            .any(|source| source.id == "radikal-hysteria2"));
        assert!(sources.iter().any(|source| source.id == "radikal-tuic"));
        assert!(sources.iter().any(|source| source
            .include_protocols
            .iter()
            .any(|name| name == "vless_reality")));
    }
}
