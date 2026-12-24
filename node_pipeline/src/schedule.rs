use std::collections::{BTreeMap, VecDeque};

use vpn_core::LocationTier;

use crate::config::Tiers;
use crate::geo::GeoLocation;
use crate::parse::NodeDraft;

fn draft_priority(node: &NodeDraft) -> f32 {
    if node.protocol == vpn_core::ProtocolKind::Shadowsocks
        && node
            .config
            .method
            .as_deref()
            .is_some_and(|m| m.starts_with("2022-"))
    {
        return 1.02;
    }
    if node.protocol == vpn_core::ProtocolKind::VlessReality
        && matches!(
            node.config.network.as_deref(),
            Some("grpc" | "ws" | "httpupgrade")
        )
    {
        return 1.01;
    }
    node.protocol.stealth_weight()
}

trait DraftSchedulePriority {
    fn schedule_priority(&self) -> f32;
}

impl DraftSchedulePriority for NodeDraft {
    fn schedule_priority(&self) -> f32 {
        draft_priority(self)
    }
}

pub fn schedule(
    candidates: Vec<(NodeDraft, Option<GeoLocation>)>,
    tiers: &Tiers,
    limit: usize,
) -> Vec<NodeDraft> {
    let mut buckets: BTreeMap<(u8, String, String), Vec<NodeDraft>> = BTreeMap::new();
    for (node, hint) in candidates {
        let (tier, country, city) = match hint {
            Some(location) => {
                let tier = tiers.classify(&location.country_code, &location.city);
                (tier, location.country_code, location.city)
            }
            None => (LocationTier::Tier4, "ZZ".to_string(), "Unknown".to_string()),
        };
        buckets
            .entry((tier.as_u8(), country, city))
            .or_default()
            .push(node);
    }

    let mut queues: Vec<VecDeque<NodeDraft>> = buckets
        .into_values()
        .map(|mut nodes| {
            nodes.sort_by(|left, right| {
                right
                    .schedule_priority()
                    .partial_cmp(&left.schedule_priority())
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| left.host.cmp(&right.host))
                    .then_with(|| left.port.cmp(&right.port))
            });
            nodes.into()
        })
        .collect();

    let mut ordered = Vec::new();
    let cap = if limit == 0 { usize::MAX } else { limit };
    for _pass in 0..2 {
        for queue in &mut queues {
            if ordered.len() >= cap {
                return ordered;
            }
            if let Some(node) = queue.pop_front() {
                ordered.push(node);
            }
        }
    }
    loop {
        let mut progressed = false;
        for queue in &mut queues {
            if ordered.len() >= cap {
                return ordered;
            }
            if let Some(node) = queue.pop_front() {
                ordered.push(node);
                progressed = true;
            }
        }
        if !progressed {
            break;
        }
    }
    ordered
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Tiers;
    use std::path::Path;
    use vpn_core::{NodeConfig, ProtocolKind};

    fn tiers() -> Tiers {
        Tiers::load(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tiers.toml"
        )))
        .unwrap()
    }

    fn node(host: &str, protocol: ProtocolKind) -> NodeDraft {
        let config = match protocol {
            ProtocolKind::Trojan => NodeConfig {
                password: Some("pw".into()),
                ..NodeConfig::default()
            },
            ProtocolKind::Hysteria2 => NodeConfig {
                password: Some("pw".into()),
                ..NodeConfig::default()
            },
            ProtocolKind::Shadowsocks => NodeConfig {
                method: Some("aes-256-gcm".into()),
                password: Some("pw".into()),
                ..NodeConfig::default()
            },
            _ => NodeConfig {
                uuid: Some("7f0f0c2e-9d40-4f3e-9a9a-0c5d6b7a8b90".into()),
                ..NodeConfig::default()
            },
        };
        NodeDraft::new("test", 0, host, 443, protocol, None, config).unwrap()
    }

    fn location(country: &str, city: &str) -> GeoLocation {
        GeoLocation {
            country_code: country.into(),
            country_name: country.into(),
            city: city.into(),
        }
    }

    fn candidates() -> Vec<(NodeDraft, Option<GeoLocation>)> {
        let mut items = Vec::new();
        for index in 0..8 {
            items.push((
                node(&format!("a{index}.example.com"), ProtocolKind::Shadowsocks),
                Some(location("AA", "Alpha")),
            ));
        }
        for index in 0..2 {
            items.push((
                node(&format!("b{index}.example.com"), ProtocolKind::Trojan),
                Some(location("BB", "Beta")),
            ));
        }
        items.push((
            node("c.example.com", ProtocolKind::Hysteria2),
            Some(location("CC", "Gamma")),
        ));
        items.push((node("d.example.com", ProtocolKind::VlessReality), None));
        items
    }

    #[test]
    fn first_two_passes_cover_every_bucket_before_extras() {
        let ordered = schedule(candidates(), &tiers(), 0);
        assert_eq!(ordered.len(), 12);
        let first_four: Vec<&str> = ordered[..4].iter().map(|node| node.host.as_str()).collect();
        let mut first_four_buckets = std::collections::HashSet::new();
        for host in &first_four {
            first_four_buckets.insert(host.chars().next().expect("host prefix"));
        }
        assert_eq!(first_four_buckets.len(), 4);

        let first_three: Vec<char> = ordered[..3]
            .iter()
            .map(|node| node.host.chars().next().unwrap())
            .collect();
        assert_eq!(
            first_three
                .iter()
                .copied()
                .collect::<std::collections::HashSet<_>>()
                .len(),
            3
        );
        assert!(ordered[8..].iter().all(|node| node.host.starts_with('a')));
    }

    #[test]
    fn limit_and_determinism_hold() {
        let first = schedule(candidates(), &tiers(), 5);
        let second = schedule(candidates(), &tiers(), 5);
        assert_eq!(first.len(), 5);
        assert_eq!(
            first
                .iter()
                .map(|node| node.host.clone())
                .collect::<Vec<_>>(),
            second
                .iter()
                .map(|node| node.host.clone())
                .collect::<Vec<_>>()
        );
        let unique: std::collections::HashSet<_> = first
            .iter()
            .map(|node| node.host.chars().next().unwrap())
            .collect();
        assert_eq!(unique.len(), 4);
    }

    #[test]
    fn unknown_geo_candidates_are_not_dropped() {
        let ordered = schedule(candidates(), &tiers(), 0);
        assert!(ordered.iter().any(|node| node.host == "d.example.com"));
    }
}
