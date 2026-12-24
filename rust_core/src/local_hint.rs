pub const ENV_HINT: &str = "VESPER_COUNTRY_HINT";

pub fn country_from_locale(locale: &str) -> Option<&'static str> {
    let normalized = locale.trim().to_ascii_lowercase().replace('_', "-");
    if normalized.is_empty() {
        return None;
    }
    let mut parts = normalized.split('-');
    let _language = parts.next()?;
    let region = parts.next()?;
    match region {
        "ru" => Some("ru"),
        "ir" => Some("ir"),
        _ => None,
    }
}

pub fn country_from_timezone(zone: &str) -> Option<&'static str> {
    let lower = zone.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    const RU_ZONE_HINTS: [&str; 18] = [
        "russian",
        "moscow",
        "kaliningrad",
        "samara",
        "yekaterinburg",
        "vladivostok",
        "novosibirsk",
        "irkutsk",
        "krasnoyarsk",
        "omsk",
        "volgograd",
        "saratov",
        "magadan",
        "kamchatka",
        "chita",
        "sakhalin",
        "astrakhan",
        "ulyanovsk",
    ];
    if RU_ZONE_HINTS.iter().any(|hint| lower.contains(hint)) {
        return Some("ru");
    }
    if lower.contains("iran") || lower.contains("tehran") {
        return Some("ir");
    }
    None
}

pub fn hint_from_value(raw: &str) -> Option<&'static str> {
    let lower = raw.trim().to_ascii_lowercase().replace('_', "-");
    if lower.is_empty() || lower == "none" || lower == "off" || lower == "unknown" {
        return None;
    }
    if lower == "ru" || lower == "russia" || lower.starts_with("ru-") || lower.ends_with("-ru") {
        return Some("ru");
    }
    if lower == "ir" || lower == "iran" || lower.starts_with("ir-") || lower.ends_with("-ir") {
        return Some("ir");
    }
    country_from_locale(&lower).or_else(|| country_from_timezone(&lower))
}

pub fn detect_domestic_country() -> Option<&'static str> {
    if let Ok(raw) = std::env::var(ENV_HINT) {
        return hint_from_value(&raw);
    }
    #[cfg(all(windows, feature = "ffi"))]
    {
        if let Some(found) = windows_hint() {
            return Some(found);
        }
    }
    for key in ["LC_ALL", "LANG", "LANGUAGE"] {
        if let Ok(raw) = std::env::var(key) {
            if let Some(found) = hint_from_value(&raw) {
                return Some(found);
            }
        }
    }
    None
}

#[cfg(all(windows, feature = "ffi"))]
fn windows_hint() -> Option<&'static str> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey("Control Panel\\International") {
        if let Ok(locale) = key.get_value::<String, _>("LocaleName") {
            if let Some(found) = country_from_locale(&locale) {
                return Some(found);
            }
        }
    }
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    if let Ok(key) = hklm.open_subkey("SYSTEM\\CurrentControlSet\\Control\\TimeZoneInformation") {
        if let Ok(zone) = key.get_value::<String, _>("TimeZoneKeyName") {
            if let Some(found) = country_from_timezone(&zone) {
                return Some(found);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_and_timezone_hints_map_only_known_domestic_regions() {
        assert_eq!(country_from_locale("ru-RU"), Some("ru"));
        assert_eq!(country_from_locale("fa_IR"), Some("ir"));
        assert_eq!(country_from_locale("en-US"), None);
        assert_eq!(country_from_timezone("Russian Standard Time"), Some("ru"));
        assert_eq!(country_from_timezone("Iran Standard Time"), Some("ir"));
        assert_eq!(country_from_timezone("UTC"), None);
        assert_eq!(hint_from_value("ru-RU"), Some("ru"));
        assert_eq!(hint_from_value("none"), None);
        assert_eq!(hint_from_value("auto"), None);
    }
}
