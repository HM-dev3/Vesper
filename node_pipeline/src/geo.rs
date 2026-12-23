use std::net::IpAddr;
use std::path::Path;

use anyhow::{Context, Result};
use maxminddb::geoip2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeoLocation {
    pub country_code: String,
    pub country_name: String,
    pub city: String,
}

#[derive(Debug, thiserror::Error)]
pub enum GeoError {
    #[error("exit IP {0} is not a valid address")]
    InvalidIp(String),
    #[error("no city available for exit IP {0}")]
    MissingCity(String),
    #[error("GeoIP lookup failed for {0}: {1}")]
    Lookup(String, String),
}

pub struct GeoResolver {
    reader: maxminddb::Reader<Vec<u8>>,
}

pub fn canonical_city(raw: &str) -> String {
    let without_district = raw
        .trim()
        .split_once(" (")
        .map(|(city, _)| city)
        .unwrap_or(raw);
    without_district
        .trim()
        .trim_end_matches(',')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

impl GeoResolver {
    pub fn open(path: &Path) -> Result<Self> {
        let reader = maxminddb::Reader::open_readfile(path)
            .with_context(|| format!("opening GeoIP database {}", path.display()))?;
        Ok(Self { reader })
    }

    pub fn lookup_lenient(&self, ip_text: &str) -> Option<GeoLocation> {
        let address: IpAddr = ip_text.parse().ok()?;
        let city: geoip2::City = self.reader.lookup(address).ok()??;
        let country_code = city
            .country
            .as_ref()
            .and_then(|country| country.iso_code)
            .map(str::to_ascii_uppercase)
            .filter(|code| code.len() == 2)?;
        let country_name = city
            .country
            .as_ref()
            .and_then(|country| country.names.as_ref())
            .and_then(|names| names.get("en"))
            .map(|name| (*name).to_string())
            .unwrap_or_else(|| country_code.clone());
        let city_name = city
            .city
            .as_ref()
            .and_then(|entry| entry.names.as_ref())
            .and_then(|names| names.get("en"))
            .map(|name| canonical_city(name))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Unknown".to_string());
        Some(GeoLocation {
            country_code,
            country_name,
            city: city_name,
        })
    }

    pub fn lookup(&self, exit_ip: &str) -> Result<GeoLocation, GeoError> {
        let address: IpAddr = exit_ip
            .parse()
            .map_err(|_| GeoError::InvalidIp(exit_ip.to_string()))?;
        let city: geoip2::City = self
            .reader
            .lookup(address)
            .map_err(|error| GeoError::Lookup(exit_ip.to_string(), error.to_string()))?
            .ok_or_else(|| GeoError::Lookup(exit_ip.to_string(), "no GeoIP record".to_string()))?;
        let country_code = city
            .country
            .as_ref()
            .and_then(|country| country.iso_code)
            .map(str::to_ascii_uppercase)
            .filter(|code| code.len() == 2)
            .ok_or_else(|| GeoError::MissingCity(exit_ip.to_string()))?;
        let country_name = city
            .country
            .as_ref()
            .and_then(|country| country.names.as_ref())
            .and_then(|names| names.get("en"))
            .map(|name| (*name).to_string())
            .unwrap_or_else(|| country_code.clone());
        let city_name = city
            .city
            .as_ref()
            .and_then(|entry| entry.names.as_ref())
            .and_then(|names| names.get("en"))
            .map(|name| canonical_city(name))
            .filter(|name| !name.is_empty())
            .ok_or_else(|| GeoError::MissingCity(exit_ip.to_string()))?;

        Ok(GeoLocation {
            country_code,
            country_name,
            city: city_name,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn district_qualifiers_are_removed_from_city_buckets() {
        assert_eq!(canonical_city("Berlin (Lichtenberg)"), "Berlin");
        assert_eq!(
            canonical_city("Frankfurt am Main (Innenstadt I)"),
            "Frankfurt am Main"
        );
        assert_eq!(canonical_city("Amsterdam (Noord)"), "Amsterdam");
        assert_eq!(canonical_city("  St Petersburg "), "St Petersburg");
        assert_eq!(canonical_city("New York"), "New York");
    }
}
