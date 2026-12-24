use std::net::IpAddr;
use std::time::Duration;

use crate::manifest::{EndpointNode, ProtocolKind};

pub const RESOLVE_TIMEOUT: Duration = Duration::from_millis(600);

pub async fn resolve_nodes(nodes: &[EndpointNode]) -> Vec<EndpointNode> {
    if nodes.is_empty() {
        return Vec::new();
    }
    let mut joined = tokio::task::JoinSet::new();
    for (index, node) in nodes.iter().cloned().enumerate() {
        joined.spawn(async move { (index, resolve_node(&node).await) });
    }
    let mut slots: Vec<Option<EndpointNode>> = vec![None; nodes.len()];
    while let Some(result) = joined.join_next().await {
        if let Ok((index, node)) = result {
            slots[index] = Some(node);
        }
    }
    slots
        .into_iter()
        .enumerate()
        .map(|(index, slot)| slot.unwrap_or_else(|| nodes[index].clone()))
        .collect()
}

pub async fn resolve_node(node: &EndpointNode) -> EndpointNode {
    if node.host.parse::<IpAddr>().is_ok() {
        return node.clone();
    }
    let resolved = tokio::time::timeout(
        RESOLVE_TIMEOUT,
        tokio::net::lookup_host((node.host.as_str(), node.port)),
    )
    .await
    .ok()
    .and_then(Result::ok)
    .and_then(|mut addresses| {
        let mut fallback = None;
        for address in addresses.by_ref() {
            if address.is_ipv4() {
                return Some(address.ip());
            }
            fallback.get_or_insert(address.ip());
        }
        fallback
    });
    let Some(address) = resolved else {
        return node.clone();
    };
    let mut clone = node.clone();
    let original_host = clone.host.clone();
    clone.host = address.to_string();
    if clone.config.sni.as_deref().unwrap_or("").is_empty()
        && matches!(
            clone.protocol,
            ProtocolKind::VlessReality
                | ProtocolKind::Hysteria2
                | ProtocolKind::Tuic
                | ProtocolKind::Trojan
                | ProtocolKind::Masque
        )
    {
        clone.config.sni = Some(original_host);
    }
    clone
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::NodeConfig;

    fn node(host: &str, protocol: ProtocolKind) -> EndpointNode {
        EndpointNode {
            id: "n1".into(),
            host: host.into(),
            port: 443,
            protocol,
            display_name: "Test · City · Proto".into(),
            credential_hash: "a".repeat(64),
            latency_ms: 50,
            ci_latency_ms: 50,
            median_rtt_ms: 50,
            jitter_ms: 4,
            uptime_ratio: 1.0,
            packet_stability: 1.0,
            quality_score: 0.9,
            throughput_kbps: 1_200,
            stealth_capable: true,
            exit_ip: "203.0.113.1".into(),
            verified_at: 0,
            config: NodeConfig::default(),
            transport: String::new(),
            asn_group: String::new(),
            tspu_throttled_asn: false,
        }
    }

    #[tokio::test]
    async fn ip_literals_pass_through_and_domains_preserve_sni() {
        let literal = node("203.0.113.9", ProtocolKind::VlessReality);
        let resolved = resolve_node(&literal).await;
        assert_eq!(resolved.host, "203.0.113.9");
        assert!(resolved.config.sni.is_none());

        let local = node("localhost", ProtocolKind::VlessReality);
        let resolved_local = resolve_node(&local).await;
        if resolved_local.host != "localhost" {
            assert!(resolved_local.host.parse::<IpAddr>().is_ok());
            assert_eq!(resolved_local.config.sni.as_deref(), Some("localhost"));
        }
    }
}
