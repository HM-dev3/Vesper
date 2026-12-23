use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogKind {
    Base,
    Tif,
}

#[derive(Debug, Clone)]
pub struct CatalogEntry {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: CatalogKind,
    pub primary: &'static str,
    pub mirrors: &'static [&'static str],
}

pub const BASE_OFF: &str = "off";
pub const TIF_OFF: &str = "off";

pub const CATALOG: &[CatalogEntry] = &[
    CatalogEntry {
        id: "light",
        label: "Light",
        kind: CatalogKind::Base,
        primary: "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/light.txt",
        mirrors: &[
            "https://gitlab.com/hagezi/dns-blocklists/-/raw/main/adblock/light.txt",
            "https://codeberg.org/hagezi/dns-blocklists/raw/branch/main/adblock/light.txt",
        ],
    },
    CatalogEntry {
        id: "normal",
        label: "Normal",
        kind: CatalogKind::Base,
        primary: "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/multi.txt",
        mirrors: &[
            "https://gitlab.com/hagezi/dns-blocklists/-/raw/main/adblock/multi.txt",
            "https://codeberg.org/hagezi/dns-blocklists/raw/branch/main/adblock/multi.txt",
        ],
    },
    CatalogEntry {
        id: "pro_mini",
        label: "Pro Mini",
        kind: CatalogKind::Base,
        primary: "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/pro.mini.txt",
        mirrors: &[
            "https://gitlab.com/hagezi/dns-blocklists/-/raw/main/adblock/pro.mini.txt",
            "https://codeberg.org/hagezi/dns-blocklists/raw/branch/main/adblock/pro.mini.txt",
        ],
    },
    CatalogEntry {
        id: "pro",
        label: "Pro",
        kind: CatalogKind::Base,
        primary: "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/pro.txt",
        mirrors: &[
            "https://gitlab.com/hagezi/dns-blocklists/-/raw/main/adblock/pro.txt",
            "https://codeberg.org/hagezi/dns-blocklists/raw/branch/main/adblock/pro.txt",
        ],
    },
    CatalogEntry {
        id: "tif_mini",
        label: "TIF Mini",
        kind: CatalogKind::Tif,
        primary: "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/tif.mini.txt",
        mirrors: &[
            "https://gitlab.com/hagezi/dns-blocklists/-/raw/main/adblock/tif.mini.txt",
            "https://codeberg.org/hagezi/dns-blocklists/raw/branch/main/adblock/tif.mini.txt",
        ],
    },
    CatalogEntry {
        id: "tif_full",
        label: "TIF Full",
        kind: CatalogKind::Tif,
        primary: "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/tif.txt",
        mirrors: &[
            "https://gitlab.com/hagezi/dns-blocklists/-/raw/main/adblock/tif.txt",
            "https://codeberg.org/hagezi/dns-blocklists/raw/branch/main/adblock/tif.txt",
        ],
    },
];

pub fn find(id: &str) -> Option<&'static CatalogEntry> {
    CATALOG.iter().find(|entry| entry.id == id)
}

pub fn base_entries() -> impl Iterator<Item = &'static CatalogEntry> {
    CATALOG
        .iter()
        .filter(|entry| entry.kind == CatalogKind::Base)
}

pub fn tif_entries() -> impl Iterator<Item = &'static CatalogEntry> {
    CATALOG
        .iter()
        .filter(|entry| entry.kind == CatalogKind::Tif)
}

pub fn validate_base(id: &str) -> bool {
    id == BASE_OFF || base_entries().any(|entry| entry.id == id)
}

pub fn validate_tif(id: &str) -> bool {
    id == TIF_OFF || tif_entries().any(|entry| entry.id == id)
}

impl fmt::Display for CatalogKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Base => write!(f, "base"),
            Self::Tif => write!(f, "tif"),
        }
    }
}
