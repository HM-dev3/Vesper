use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

use anyhow::{bail, Context, Result};
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};

const BUNDLED_RULES: &[u8] = include_bytes!("../data/blocklist.txt.gz");
const MAGIC: &[u8; 8] = b"VESPERVF";
const FORMAT_VERSION: u16 = 1;
const HEADER_LEN: usize = 64;
const NODE_SIZE: usize = 12;
const EDGE_SIZE: usize = 12;
const RULE_BLOCK: u8 = 1;
const RULE_ALLOW: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterDecision {
    None,
    Blocked,
    Allowed,
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
struct Node {
    first_edge: u32,
    edge_count: u32,
    flags: u8,
    _reserved: [u8; 3],
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct Edge {
    label_offset: u32,
    label_len: u16,
    _reserved: u16,
    child: u32,
}

#[derive(Debug, Clone)]
pub struct DomainFilter {
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    labels: Vec<u8>,
    base_rules: u32,
    allow: HashSet<String>,
    block: HashSet<String>,
}

pub struct FilterStats {
    pub rules: u32,
    pub nodes: u32,
    pub edges: u32,
    pub label_bytes: u32,
}

impl DomainFilter {
    pub fn new() -> Self {
        Self::empty_with_rules(0)
    }

    fn empty_with_rules(base_rules: u32) -> Self {
        Self {
            nodes: vec![Node::default()],
            edges: Vec::new(),
            labels: Vec::new(),
            base_rules,
            allow: HashSet::new(),
            block: HashSet::new(),
        }
    }

    pub fn from_domains(domains: impl IntoIterator<Item = String>) -> Self {
        Self::from_parsed_rules(domains.into_iter().map(|domain| (domain, false)))
    }

    pub fn from_parsed_rules(rules: impl IntoIterator<Item = (String, bool)>) -> Self {
        let mut blocks = HashSet::new();
        let mut allows = HashSet::new();
        for (domain, allow) in rules {
            if let Some(domain) = normalize_domain(&domain) {
                if allow {
                    allows.insert(domain);
                } else {
                    blocks.insert(domain);
                }
            }
        }
        for domain in allows.iter() {
            blocks.remove(domain);
        }
        let blocks = dedupe_suffixes(blocks);
        let allows = dedupe_suffixes(allows);
        Self::build(blocks, allows)
    }

    fn build(blocks: HashSet<String>, allows: HashSet<String>) -> Self {
        let mut children: Vec<HashMap<Box<str>, u32>> = vec![HashMap::new()];
        let mut flags: Vec<u8> = vec![0];
        let mut base_rules = 0u32;
        for (domains, rule) in [(&blocks, RULE_BLOCK), (&allows, RULE_ALLOW)] {
            for domain in domains {
                let mut node = 0usize;
                for label in domain.rsplit('.') {
                    let next = if let Some(child) = children[node].get(label) {
                        *child as usize
                    } else {
                        let child = children.len();
                        children.push(HashMap::new());
                        flags.push(0);
                        children[node].insert(label.into(), child as u32);
                        child
                    };
                    node = next;
                }
                if flags[node] & rule == 0 {
                    flags[node] |= rule;
                    base_rules += 1;
                }
            }
        }

        let mut nodes = Vec::with_capacity(children.len());
        let mut edges = Vec::new();
        let mut labels = Vec::new();
        let mut interned: HashMap<Box<str>, (u32, u16)> = HashMap::new();
        for (index, child_map) in children.iter_mut().enumerate() {
            let mut pairs: Vec<(Box<str>, u32)> = std::mem::take(child_map).into_iter().collect();
            pairs.sort_unstable_by(|left, right| left.0.cmp(&right.0));
            let first_edge = edges.len() as u32;
            for (label, child) in pairs {
                let (offset, size) = if let Some(existing) = interned.get(label.as_ref()) {
                    *existing
                } else {
                    let offset = labels.len() as u32;
                    let bytes = label.as_bytes();
                    labels.extend_from_slice(bytes);
                    let entry = (offset, bytes.len() as u16);
                    interned.insert(label.clone(), entry);
                    entry
                };
                edges.push(Edge {
                    label_offset: offset,
                    label_len: size,
                    _reserved: 0,
                    child,
                });
            }
            nodes.push(Node {
                first_edge,
                edge_count: edges.len() as u32 - first_edge,
                flags: flags[index],
                _reserved: [0; 3],
            });
        }
        Self {
            nodes,
            edges,
            labels,
            base_rules,
            allow: HashSet::new(),
            block: HashSet::new(),
        }
    }

    pub fn bundled() -> std::io::Result<Self> {
        let mut decoder = GzDecoder::new(BUNDLED_RULES);
        let mut text = String::new();
        decoder.read_to_string(&mut text)?;
        Ok(Self::from_parsed_rules(text.lines().filter_map(parse_rule)))
    }

    pub fn set_overrides(
        &mut self,
        allow: impl IntoIterator<Item = String>,
        block: impl IntoIterator<Item = String>,
    ) {
        self.allow = allow
            .into_iter()
            .filter_map(|domain| normalize_domain(&domain))
            .collect();
        self.block = block
            .into_iter()
            .filter_map(|domain| normalize_domain(&domain))
            .collect();
    }

    pub fn set_override(&mut self, domain: &str, allow: bool) {
        let Some(domain) = normalize_domain(domain) else {
            return;
        };
        if allow {
            self.block.remove(&domain);
            self.allow.insert(domain);
        } else {
            self.allow.remove(&domain);
            self.block.insert(domain);
        }
    }

    pub fn remove_override(&mut self, domain: &str) {
        if let Some(domain) = normalize_domain(domain) {
            self.allow.remove(&domain);
            self.block.remove(&domain);
        }
    }

    pub fn clear_overrides(&mut self) {
        self.allow.clear();
        self.block.clear();
    }

    pub fn allow_overrides(&self) -> Vec<String> {
        self.allow.iter().cloned().collect()
    }

    pub fn block_overrides(&self) -> Vec<String> {
        self.block.iter().cloned().collect()
    }

    pub fn rules(&self) -> u32 {
        self.base_rules
    }

    pub fn stats(&self) -> FilterStats {
        FilterStats {
            rules: self.base_rules,
            nodes: self.nodes.len() as u32,
            edges: self.edges.len() as u32,
            label_bytes: self.labels.len() as u32,
        }
    }

    pub fn approximate_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.nodes.capacity() * std::mem::size_of::<Node>()
            + self.edges.capacity() * std::mem::size_of::<Edge>()
            + self.labels.capacity()
            + self
                .allow
                .iter()
                .chain(self.block.iter())
                .map(|entry| entry.len() + 24)
                .sum::<usize>()
    }

    pub fn without_base_rules(&self) -> Self {
        let mut filter = Self::empty_with_rules(0);
        filter.allow = self.allow.clone();
        filter.block = self.block.clone();
        filter
    }

    pub fn classify(&self, domain: &str) -> FilterDecision {
        let Some(domain) = normalize_domain(domain) else {
            return FilterDecision::None;
        };
        for suffix in suffixes(&domain) {
            if self.allow.contains(suffix) {
                return FilterDecision::Allowed;
            }
        }
        if self
            .block
            .iter()
            .any(|entry| suffix_matches(&domain, entry))
        {
            return FilterDecision::Blocked;
        }
        let mut node = 0u32;
        let mut blocked = false;
        for label in domain.rsplit('.') {
            let Some(child) = self.find_child(node, label.as_bytes()) else {
                return if blocked {
                    FilterDecision::Blocked
                } else {
                    FilterDecision::None
                };
            };
            node = child;
            let flags = self.nodes[node as usize].flags;
            if flags & RULE_ALLOW != 0 {
                return FilterDecision::Allowed;
            }
            if flags & RULE_BLOCK != 0 {
                blocked = true;
            }
        }
        if blocked {
            FilterDecision::Blocked
        } else {
            FilterDecision::None
        }
    }

    pub fn save_vft(&self, path: &Path) -> Result<u64> {
        let payload = self.encode_payload();
        let hash = Sha256::digest(&payload);
        let mut header = vec![0u8; HEADER_LEN];
        header[0..8].copy_from_slice(MAGIC);
        header[8..10].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
        header[10..12].copy_from_slice(&0u16.to_le_bytes());
        header[12..16].copy_from_slice(&self.base_rules.to_le_bytes());
        header[16..20].copy_from_slice(&(self.nodes.len() as u32).to_le_bytes());
        header[20..24].copy_from_slice(&(self.edges.len() as u32).to_le_bytes());
        header[24..28].copy_from_slice(&(self.labels.len() as u32).to_le_bytes());
        header[32..64].copy_from_slice(&hash);

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        }
        let temporary = path.with_extension("vft.tmp");
        {
            let mut file = fs::File::create(&temporary)
                .with_context(|| format!("creating {}", temporary.display()))?;
            file.write_all(&header)?;
            file.write_all(&payload)?;
            file.sync_all()?;
        }
        if fs::rename(&temporary, path).is_err() {
            let _ = fs::remove_file(path);
            fs::rename(&temporary, path)
                .with_context(|| format!("activating {}", path.display()))?;
        }
        Ok(header.len() as u64 + payload.len() as u64)
    }

    pub fn load_vft(path: &Path) -> Result<Self> {
        let bytes = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        if bytes.len() < HEADER_LEN || &bytes[0..8] != MAGIC {
            bail!("filter file has an invalid magic header");
        }
        let version = u16::from_le_bytes([bytes[8], bytes[9]]);
        if version != FORMAT_VERSION {
            bail!("unsupported filter format version {version}");
        }
        let base_rules = u32::from_le_bytes(bytes[12..16].try_into().unwrap());
        let node_count = u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
        let edge_count = u32::from_le_bytes(bytes[20..24].try_into().unwrap()) as usize;
        let label_len = u32::from_le_bytes(bytes[24..28].try_into().unwrap()) as usize;
        if node_count == 0 {
            bail!("filter must contain a root node");
        }
        let expected = HEADER_LEN
            .checked_add(
                node_count
                    .checked_mul(NODE_SIZE)
                    .context("filter nodes overflow")?,
            )
            .and_then(|value| value.checked_add(edge_count.checked_mul(EDGE_SIZE)?))
            .and_then(|value| value.checked_add(label_len))
            .context("filter sizes overflow")?;
        if bytes.len() != expected {
            bail!("filter file length does not match its header");
        }
        let hash = Sha256::digest(&bytes[HEADER_LEN..]);
        if hash[..] != bytes[32..64] {
            bail!("filter file checksum mismatch");
        }
        let mut nodes = Vec::with_capacity(node_count);
        let mut offset = HEADER_LEN;
        for _ in 0..node_count {
            let first_edge = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
            let edge_count = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
            let flags = bytes[offset + 8];
            nodes.push(Node {
                first_edge,
                edge_count,
                flags,
                _reserved: [0; 3],
            });
            offset += NODE_SIZE;
        }
        let mut edges = Vec::with_capacity(edge_count);
        for _ in 0..edge_count {
            let label_offset = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
            let size = u16::from_le_bytes(bytes[offset + 4..offset + 6].try_into().unwrap());
            let child = u32::from_le_bytes(bytes[offset + 8..offset + 12].try_into().unwrap());
            edges.push(Edge {
                label_offset,
                label_len: size,
                _reserved: 0,
                child,
            });
            offset += EDGE_SIZE;
        }
        let labels = bytes[offset..offset + label_len].to_vec();
        for node in &nodes {
            let end = node.first_edge as usize + node.edge_count as usize;
            if end > edges.len() {
                bail!("filter node edge range is invalid");
            }
        }
        for edge in &edges {
            let end = edge.label_offset as usize + edge.label_len as usize;
            if end > labels.len() || edge.child as usize >= nodes.len() {
                bail!("filter edge references invalid data");
            }
        }
        Ok(Self {
            nodes,
            edges,
            labels,
            base_rules,
            allow: HashSet::new(),
            block: HashSet::new(),
        })
    }

    fn encode_payload(&self) -> Vec<u8> {
        let mut payload = Vec::with_capacity(
            self.nodes.len() * NODE_SIZE + self.edges.len() * EDGE_SIZE + self.labels.len(),
        );
        for node in &self.nodes {
            payload.extend_from_slice(&node.first_edge.to_le_bytes());
            payload.extend_from_slice(&node.edge_count.to_le_bytes());
            payload.push(node.flags);
            payload.extend_from_slice(&[0, 0, 0]);
        }
        for edge in &self.edges {
            payload.extend_from_slice(&edge.label_offset.to_le_bytes());
            payload.extend_from_slice(&edge.label_len.to_le_bytes());
            payload.extend_from_slice(&0u16.to_le_bytes());
            payload.extend_from_slice(&edge.child.to_le_bytes());
        }
        payload.extend_from_slice(&self.labels);
        payload
    }

    fn find_child(&self, node: u32, label: &[u8]) -> Option<u32> {
        let current = &self.nodes[node as usize];
        let start = current.first_edge as usize;
        let end = start + current.edge_count as usize;
        let slice = &self.edges[start..end];
        slice
            .binary_search_by(|edge| {
                let offset = edge.label_offset as usize;
                let end = offset + edge.label_len as usize;
                self.labels[offset..end].cmp(label)
            })
            .ok()
            .map(|index| slice[index].child)
    }
}

impl Default for DomainFilter {
    fn default() -> Self {
        Self::new()
    }
}

fn suffixes(domain: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(domain), |current| {
        current.find('.').map(|index| &current[index + 1..])
    })
}

fn suffix_matches(domain: &str, entry: &str) -> bool {
    domain == entry
        || (domain.len() > entry.len()
            && domain.ends_with(entry)
            && domain.as_bytes()[domain.len() - entry.len() - 1] == b'.')
}

fn dedupe_suffixes(domains: HashSet<String>) -> HashSet<String> {
    let mut sorted: Vec<String> = domains.into_iter().collect();
    sorted.sort_by(|left, right| {
        left.matches('.')
            .count()
            .cmp(&right.matches('.').count())
            .then_with(|| left.cmp(right))
    });
    let mut kept: HashSet<String> = HashSet::new();
    for domain in sorted {
        let covered = suffixes(&domain)
            .skip(1)
            .any(|parent| kept.contains(parent));
        if !covered {
            kept.insert(domain);
        }
    }
    kept
}

pub fn parse_rule(line: &str) -> Option<(String, bool)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('!') || line.starts_with('#') || line.starts_with('[') {
        return None;
    }
    if line.starts_with("@@") {
        let domain = normalize_rule(&line[2..])?;
        return Some((domain, true));
    }
    if line.starts_with("||") {
        let domain = normalize_rule(line)?;
        return Some((domain, false));
    }
    if line.contains('/') || line.contains('*') || line.contains('$') {
        return None;
    }
    let domain = normalize_rule(line)?;
    Some((domain, false))
}

fn normalize_rule(line: &str) -> Option<String> {
    let domain = line
        .trim_start_matches("||")
        .trim_start_matches("@@")
        .trim_start_matches('.')
        .trim_end_matches('^')
        .trim_end_matches('.');
    normalize_domain(domain)
}

pub fn normalize_domain(domain: &str) -> Option<String> {
    let domain = domain
        .trim()
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if domain.is_empty() || domain.len() > 253 {
        return None;
    }
    if !domain.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && label
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    }) {
        return None;
    }
    Some(domain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suffix_matching_and_priority() {
        let mut filter = DomainFilter::new();
        filter.set_overrides(Vec::new(), vec!["example.com".into()]);
        assert_eq!(filter.classify("example.com"), FilterDecision::Blocked);
        assert_eq!(filter.classify("ads.example.com"), FilterDecision::Blocked);
        assert_eq!(filter.classify("example.org"), FilterDecision::None);
        filter.set_override("ads.example.com", true);
        assert_eq!(filter.classify("ads.example.com"), FilterDecision::Allowed);
        assert_eq!(
            filter.classify("x.ads.example.com"),
            FilterDecision::Allowed
        );
        assert_eq!(filter.classify("example.com"), FilterDecision::Blocked);
    }

    #[test]
    fn base_trie_exceptions_and_parent_dedupe() {
        let filter = DomainFilter::from_parsed_rules(vec![
            ("example.com".into(), false),
            ("ads.example.com".into(), false),
            ("safe.example.com".into(), true),
        ]);
        assert_eq!(filter.rules(), 2);
        assert_eq!(filter.classify("ads.example.com"), FilterDecision::Blocked);
        assert_eq!(filter.classify("safe.example.com"), FilterDecision::Allowed);
        assert_eq!(
            filter.classify("x.safe.example.com"),
            FilterDecision::Allowed
        );
    }

    #[test]
    fn binary_round_trip_is_checksummed() {
        let filter = DomainFilter::from_parsed_rules(vec![
            ("google-analytics.com".into(), false),
            ("safe.example.com".into(), true),
        ]);
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("filter_active.vft");
        let size = filter.save_vft(&path).unwrap();
        assert!(size > HEADER_LEN as u64);
        let loaded = DomainFilter::load_vft(&path).unwrap();
        assert_eq!(loaded.rules(), filter.rules());
        assert_eq!(
            loaded.classify("google-analytics.com"),
            FilterDecision::Blocked
        );
        assert_eq!(loaded.classify("safe.example.com"), FilterDecision::Allowed);
        let mut bytes = fs::read(&path).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0xFF;
        let bad = directory.path().join("bad.vft");
        fs::write(&bad, bytes).unwrap();
        assert!(DomainFilter::load_vft(&bad).is_err());
    }

    #[test]
    fn bundled_seed_loads_and_matches() {
        let filter = DomainFilter::bundled().unwrap();
        assert!(filter.rules() > 10_000);
        assert_eq!(
            filter.classify("google-analytics.com"),
            FilterDecision::Blocked
        );
        assert_eq!(
            filter.classify("not-a-blocked-domain.example"),
            FilterDecision::None
        );
        eprintln!(
            "dns filter: {} rules, {} nodes, {} edges, ~{} bytes",
            filter.rules(),
            filter.nodes.len(),
            filter.edges.len(),
            filter.approximate_bytes()
        );
    }

    #[test]
    fn parses_adblock_shapes() {
        assert_eq!(
            parse_rule("||ads.example.com^").unwrap(),
            ("ads.example.com".into(), false)
        );
        assert_eq!(
            parse_rule("@@||safe.example.com^").unwrap(),
            ("safe.example.com".into(), true)
        );
        assert_eq!(parse_rule("! comment"), None);
        assert_eq!(parse_rule("||ads.example.com^$third-party"), None);
    }
}

#[cfg(test)]
mod compact_tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn compact_100k_filter_is_under_15_mb() {
        let mut rules = Vec::with_capacity(100_000);
        for index in 0..100_000 {
            rules.push((format!("host{index}.zone{}.example", index % 500), false));
        }
        let filter = DomainFilter::from_parsed_rules(rules);
        assert!(filter.rules() >= 99_000);
        let bytes = filter.approximate_bytes();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("filter.vft");
        filter.save_vft(&path).unwrap();
        let started = Instant::now();
        let loaded = DomainFilter::load_vft(&path).unwrap();
        let load_ms = started.elapsed().as_millis();
        eprintln!(
            "100k filter: {} rules, {} bytes RAM, {} bytes file, {} ms load",
            loaded.rules(),
            bytes,
            std::fs::metadata(&path).unwrap().len(),
            load_ms
        );
        assert!(bytes < 15 * 1024 * 1024);
        assert_eq!(
            loaded.classify("host99999.zone499.example"),
            FilterDecision::Blocked
        );
    }
}
