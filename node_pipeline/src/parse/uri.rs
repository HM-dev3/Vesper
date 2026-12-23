use vpn_core::uri::{parse_uri as parse_shared, UriError};

use super::{LineError, NodeDraft};

pub fn parse_uri(line: &str, source_id: &str, source_rank: usize) -> Result<NodeDraft, LineError> {
    let parsed = parse_shared(line).map_err(|error| match error {
        UriError::Unsupported => LineError::Unsupported,
        UriError::Invalid(message) => LineError::Invalid(message),
    })?;
    NodeDraft::new(
        source_id,
        source_rank,
        &parsed.host,
        parsed.port,
        parsed.protocol,
        parsed.name,
        parsed.config,
    )
    .map_err(|error| LineError::Invalid(error.to_string()))
}
