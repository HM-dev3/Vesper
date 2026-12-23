use thiserror::Error;

const HEADER_LEN: usize = 12;
const TYPE_A: u16 = 1;
const TYPE_AAAA: u16 = 28;
const TYPE_OPT: u16 = 41;
const CLASS_IN: u16 = 1;
const MAX_NAME_HOPS: usize = 16;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum WireError {
    #[error("DNS packet is too short")]
    TooShort,
    #[error("DNS name is malformed")]
    BadName,
    #[error("DNS query has no question")]
    NoQuestion,
    #[error("DNS packet is a response, not a query")]
    NotAQuery,
    #[error("DNS query must have exactly one question")]
    MultipleQuestions,
    #[error("DNS packet is too large")]
    TooLargePacket,
    #[error("DNS record is malformed")]
    BadRecord,
    #[error("DNS response exceeds the supported wire size")]
    TooLarge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedQuery {
    pub id: u16,
    pub qname: String,
    pub qtype: u16,
    pub qclass: u16,
    pub question_end: usize,
    pub rd: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockMode {
    ZeroAddress,
    NxDomain,
}

impl BlockMode {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "nxdomain" | "nx" | "refused" => Self::NxDomain,
            _ => Self::ZeroAddress,
        }
    }
}

pub fn parse_query(bytes: &[u8]) -> Result<ParsedQuery, WireError> {
    if bytes.len() < HEADER_LEN {
        return Err(WireError::TooShort);
    }
    let flags = read_u16(bytes, 2)?;
    if flags & 0x8000 != 0 {
        return Err(WireError::NotAQuery);
    }
    let qdcount = read_u16(bytes, 4)?;
    if qdcount == 0 {
        return Err(WireError::NoQuestion);
    }
    if qdcount != 1 {
        return Err(WireError::MultipleQuestions);
    }
    let (qname, mut pos, _) = read_name(bytes, HEADER_LEN)?;
    if pos + 4 > bytes.len() {
        return Err(WireError::TooShort);
    }
    let qtype = read_u16(bytes, pos)?;
    let qclass = read_u16(bytes, pos + 2)?;
    pos += 4;
    Ok(ParsedQuery {
        id: read_u16(bytes, 0)?,
        qname: normalize_name(&qname),
        qtype,
        qclass,
        question_end: pos,
        rd: flags & 0x0100 != 0,
    })
}

pub fn normalize_name(name: &str) -> String {
    name.trim_end_matches('.').to_ascii_lowercase()
}

pub fn canary_response(packet: &[u8], qtype: u16) -> Result<Vec<u8>, WireError> {
    let parsed = parse_query(packet)?;
    let answered = qtype == TYPE_A || qtype == TYPE_AAAA;
    let mut out = Vec::with_capacity(parsed.question_end + 32);
    out.extend_from_slice(&parsed.id.to_be_bytes());
    out.extend_from_slice(&0x8180u16.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&(if answered { 1u16 } else { 0u16 }).to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&packet[HEADER_LEN..parsed.question_end]);
    if answered {
        out.extend_from_slice(&[0xc0, 0x0c]);
        out.extend_from_slice(&qtype.to_be_bytes());
        out.extend_from_slice(&1u16.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes());
        if qtype == TYPE_A {
            out.extend_from_slice(&4u16.to_be_bytes());
            out.extend_from_slice(&[127, 0, 0, 1]);
        } else {
            out.extend_from_slice(&16u16.to_be_bytes());
            let mut address = [0u8; 16];
            address[15] = 1;
            out.extend_from_slice(&address);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod canary_tests {
    use super::*;

    fn query(name: &str, qtype: u16) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&0x1234u16.to_be_bytes());
        bytes.extend_from_slice(&0x0100u16.to_be_bytes());
        bytes.extend_from_slice(&1u16.to_be_bytes());
        bytes.extend_from_slice(&[0u8; 6]);
        for label in name.split('.') {
            bytes.push(label.len() as u8);
            bytes.extend_from_slice(label.as_bytes());
        }
        bytes.push(0);
        bytes.extend_from_slice(&qtype.to_be_bytes());
        bytes.extend_from_slice(&1u16.to_be_bytes());
        bytes
    }

    #[test]
    fn canary_answers_a_with_loopback_address() {
        let response = canary_response(&query(crate::HEALTHCHECK_DOMAIN, TYPE_A), TYPE_A).unwrap();
        assert_eq!(
            u16::from_be_bytes([response[2], response[3]]) & 0x8000,
            0x8000
        );
        assert_eq!(u16::from_be_bytes([response[6], response[7]]), 1);
        assert_eq!(&response[response.len() - 4..], &[127, 0, 0, 1]);
    }

    #[test]
    fn canary_answers_aaaa_and_empty_for_other_types() {
        let aaaa =
            canary_response(&query(crate::HEALTHCHECK_DOMAIN, TYPE_AAAA), TYPE_AAAA).unwrap();
        assert_eq!(&aaaa[aaaa.len() - 16 + 15..], &[1u8]);
        let txt = canary_response(&query(crate::HEALTHCHECK_DOMAIN, 16), 16).unwrap();
        assert_eq!(u16::from_be_bytes([txt[6], txt[7]]), 0);
    }
}

pub fn min_ttl(response: &[u8]) -> usize {
    match collect_ttls(response) {
        Ok(ttls) => ttls.into_iter().min().unwrap_or(30).max(1) as usize,
        Err(_) => 30,
    }
}

pub fn age_ttls(response: &[u8], elapsed_secs: u64) -> Result<Vec<u8>, WireError> {
    let mut bytes = response.to_vec();
    let qd = read_u16(&bytes, 4)? as usize;
    let an = read_u16(&bytes, 6)? as usize;
    let ns = read_u16(&bytes, 8)? as usize;
    let ar = read_u16(&bytes, 10)? as usize;
    let mut pos = HEADER_LEN;
    for _ in 0..qd {
        let (_, next, _) = read_name(&bytes, pos)?;
        pos = next + 4;
        if pos > bytes.len() {
            return Err(WireError::TooShort);
        }
    }
    for _ in 0..(an + ns + ar) {
        let (_, next, _) = read_name(&bytes, pos)?;
        pos = next;
        if pos + 10 > bytes.len() {
            return Err(WireError::TooShort);
        }
        let rtype = read_u16(&bytes, pos)?;
        let ttl_offset = pos + 4;
        let rdlen = read_u16(&bytes, pos + 8)? as usize;
        if rtype != TYPE_OPT {
            let ttl = read_u32(&bytes, ttl_offset)?;
            let aged = ttl.saturating_sub(elapsed_secs.min(u32::MAX as u64) as u32);
            bytes[ttl_offset..ttl_offset + 4].copy_from_slice(&aged.to_be_bytes());
        }
        pos = pos + 10 + rdlen;
        if pos > bytes.len() {
            return Err(WireError::TooShort);
        }
    }
    Ok(bytes)
}

pub fn is_tun_query(packet: &[u8]) -> bool {
    parse_query(packet).is_ok()
}

pub fn clamp_edns(packet: &[u8], max_payload: u16) -> Result<Vec<u8>, WireError> {
    parse_query(packet)?;
    let mut out = packet.to_vec();
    let qd = read_u16(&out, 4)? as usize;
    let an = read_u16(&out, 6)? as usize;
    let ns = read_u16(&out, 8)? as usize;
    let ar = read_u16(&out, 10)? as usize;
    let mut pos = HEADER_LEN;
    for _ in 0..qd {
        let (_, next, _) = read_name(&out, pos)?;
        pos = next + 4;
    }
    for _ in 0..(an + ns + ar) {
        let (_, next, _) = read_name(&out, pos)?;
        pos = next;
        if pos + 10 > out.len() {
            return Err(WireError::TooShort);
        }
        let rtype = read_u16(&out, pos)?;
        let class_offset = pos + 2;
        let rdlen = read_u16(&out, pos + 8)? as usize;
        if rtype == TYPE_OPT {
            let advertised = read_u16(&out, class_offset)?;
            if advertised > max_payload {
                out[class_offset..class_offset + 2].copy_from_slice(&max_payload.to_be_bytes());
            }
        }
        pos = pos + 10 + rdlen;
        if pos > out.len() {
            return Err(WireError::TooShort);
        }
    }
    Ok(out)
}

pub fn blocked_response(query: &[u8], mode: BlockMode, ttl: u32) -> Result<Vec<u8>, WireError> {
    let parsed = parse_query(query)?;
    let zero_answer = mode == BlockMode::ZeroAddress
        && matches!(parsed.qtype, TYPE_A | TYPE_AAAA)
        && parsed.qclass == CLASS_IN;
    let rcode = if mode == BlockMode::NxDomain {
        3u16
    } else {
        0u16
    };
    let mut flags = 0x8000 | 0x0080 | rcode;
    if parsed.rd {
        flags |= 0x0100;
    }
    let mut out = Vec::with_capacity(parsed.question_end + 32);
    out.extend_from_slice(&parsed.id.to_be_bytes());
    out.extend_from_slice(&flags.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&(if zero_answer { 1u16 } else { 0u16 }).to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&query[HEADER_LEN..parsed.question_end]);
    if zero_answer {
        out.extend_from_slice(&[0xC0, 0x0C]);
        out.extend_from_slice(&parsed.qtype.to_be_bytes());
        out.extend_from_slice(&CLASS_IN.to_be_bytes());
        out.extend_from_slice(&ttl.to_be_bytes());
        let rdata_len: u16 = if parsed.qtype == TYPE_A { 4 } else { 16 };
        out.extend_from_slice(&rdata_len.to_be_bytes());
        out.extend(std::iter::repeat(0u8).take(rdata_len as usize));
    }
    if out.len() > 65_535 {
        return Err(WireError::TooLarge);
    }
    Ok(out)
}

pub fn error_response(query: &[u8], rcode: u16) -> Result<Vec<u8>, WireError> {
    let parsed = parse_query(query)?;
    let mut flags = 0x8000 | 0x0080 | (rcode & 0x000F);
    if parsed.rd {
        flags |= 0x0100;
    }
    let mut out = Vec::with_capacity(parsed.question_end);
    out.extend_from_slice(&parsed.id.to_be_bytes());
    out.extend_from_slice(&flags.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&query[HEADER_LEN..parsed.question_end]);
    Ok(out)
}

pub fn rewrite_id(response: &[u8], id: u16) -> Result<Vec<u8>, WireError> {
    if response.len() < 2 {
        return Err(WireError::TooShort);
    }
    let mut out = response.to_vec();
    out[..2].copy_from_slice(&id.to_be_bytes());
    Ok(out)
}

fn collect_ttls(response: &[u8]) -> Result<Vec<u32>, WireError> {
    let qd = read_u16(response, 4)? as usize;
    let an = read_u16(response, 6)? as usize;
    let ns = read_u16(response, 8)? as usize;
    let ar = read_u16(response, 10)? as usize;
    let mut pos = HEADER_LEN;
    for _ in 0..qd {
        let (_, next, _) = read_name(response, pos)?;
        pos = next + 4;
    }
    let mut ttls = Vec::new();
    for index in 0..(an + ns + ar) {
        let (_, next, _) = read_name(response, pos)?;
        pos = next;
        if pos + 10 > response.len() {
            return Err(WireError::TooShort);
        }
        let rtype = read_u16(response, pos)?;
        let ttl = read_u32(response, pos + 4)?;
        let rdlen = read_u16(response, pos + 8)? as usize;
        if index < an && rtype != TYPE_OPT && ttl > 0 {
            ttls.push(ttl);
        }
        pos = pos + 10 + rdlen;
    }
    Ok(ttls)
}

fn read_name(bytes: &[u8], start: usize) -> Result<(String, usize, bool), WireError> {
    let mut labels = Vec::new();
    let mut pos = start;
    let mut end = None;
    let mut hops = 0usize;
    loop {
        if pos >= bytes.len() {
            return Err(WireError::BadName);
        }
        let length = bytes[pos];
        if length == 0 {
            pos += 1;
            if end.is_none() {
                end = Some(pos);
            }
            break;
        }
        if length & 0xC0 == 0xC0 {
            if pos + 1 >= bytes.len() {
                return Err(WireError::BadName);
            }
            let pointer = (((length as usize & 0x3F) << 8) | bytes[pos + 1] as usize) as usize;
            if end.is_none() {
                end = Some(pos + 2);
            }
            hops += 1;
            if hops > MAX_NAME_HOPS || pointer >= bytes.len() || pointer >= pos {
                return Err(WireError::BadName);
            }
            pos = pointer;
            continue;
        }
        let length = length as usize;
        if length > 63 || pos + 1 + length > bytes.len() {
            return Err(WireError::BadName);
        }
        let label = std::str::from_utf8(&bytes[pos + 1..pos + 1 + length])
            .map_err(|_| WireError::BadName)?;
        labels.push(label.to_string());
        pos += 1 + length;
    }
    if labels.is_empty() {
        labels.push(".".into());
    }
    Ok((labels.join("."), end.unwrap_or(pos), hops > 0))
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, WireError> {
    let slice = bytes.get(offset..offset + 2).ok_or(WireError::TooShort)?;
    Ok(u16::from_be_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, WireError> {
    let slice = bytes.get(offset..offset + 4).ok_or(WireError::TooShort)?;
    Ok(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUERY_A: &[u8] = &[
        0x12, 0x34, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x07, b'e', b'x',
        b'a', b'm', b'p', b'l', b'e', 0x03, b'c', b'o', b'm', 0x00, 0x00, 0x01, 0x00, 0x01,
    ];

    #[test]
    fn parses_question() {
        let parsed = parse_query(QUERY_A).unwrap();
        assert_eq!(parsed.id, 0x1234);
        assert_eq!(parsed.qname, "example.com");
        assert_eq!(parsed.qtype, 1);
        assert_eq!(parsed.question_end, QUERY_A.len());
        assert!(parsed.rd);
    }

    #[test]
    fn builds_zero_address_block_answer() {
        let response = blocked_response(QUERY_A, BlockMode::ZeroAddress, 60).unwrap();
        assert_eq!(&response[..2], &[0x12, 0x34]);
        assert_eq!(read_u16(&response, 6).unwrap(), 1);
        let ttl_offset = QUERY_A.len() + 6;
        assert_eq!(read_u32(&response, ttl_offset).unwrap(), 60);
        assert_eq!(&response[response.len() - 4..], &[0, 0, 0, 0]);
    }

    #[test]
    fn builds_nxdomain_block_answer() {
        let response = blocked_response(QUERY_A, BlockMode::NxDomain, 60).unwrap();
        assert_eq!(read_u16(&response, 6).unwrap(), 0);
        assert_eq!(read_u16(&response, 2).unwrap() & 0x000F, 3);
    }

    #[test]
    fn rejects_reflection_and_multi_question() {
        let mut response = QUERY_A.to_vec();
        response[2] |= 0x80;
        assert_eq!(parse_query(&response), Err(WireError::NotAQuery));
        let mut multi = QUERY_A.to_vec();
        multi[5] = 2;
        assert_eq!(parse_query(&multi), Err(WireError::MultipleQuestions));
    }

    #[test]
    fn clamps_edns_payload() {
        let mut query = QUERY_A.to_vec();
        query[11] = 1;
        query.push(0);
        query.extend_from_slice(&41u16.to_be_bytes());
        query.extend_from_slice(&4096u16.to_be_bytes());
        query.extend_from_slice(&0u32.to_be_bytes());
        query.extend_from_slice(&0u16.to_be_bytes());
        let clamped = clamp_edns(&query, 1232).unwrap();
        let opt_class = clamped.len() - 8;
        assert_eq!(read_u16(&clamped, opt_class).unwrap(), 1232);
    }

    #[test]
    fn circular_pointer_is_rejected() {
        let mut packet = vec![
            0x12, 0x34, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x0C,
            0x00, 0x01, 0x00, 0x01,
        ];
        assert!(parse_query(&packet).is_err());
        packet[12] = 0xC0;
        packet[13] = 0x0E;
        assert!(parse_query(&packet).is_err());
    }

    #[test]
    fn ages_answer_ttls() {
        let mut response = blocked_response(QUERY_A, BlockMode::ZeroAddress, 60).unwrap();
        response[3] |= 0x80;
        let aged = age_ttls(&response, 15).unwrap();
        assert_eq!(min_ttl(&response), 60);
        assert_eq!(min_ttl(&aged), 45);
    }
}

#[cfg(test)]
mod fuzz_tests {
    use super::*;

    #[test]
    fn fuzz_12000_mutated_dns_packets_do_not_panic() {
        let query_a: &[u8] = &[
            0x12, 0x34, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x07, b'e',
            b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'c', b'o', b'm', 0x00, 0x00, 0x01, 0x00,
            0x01,
        ];
        let seeds: [&[u8]; 3] = [
            query_a,
            &[
                0x00, 0x01, 0x01, 0x20, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00,
                0x29, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            ],
            &[
                0xFF, 0xFF, 0x80, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            ],
        ];
        let mut state = 0x9E3779B97F4A7C15u64;
        for index in 0..12_000usize {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let seed = seeds[index % seeds.len()];
            let mut packet = seed.to_vec();
            let mutations = (state as usize % 8) + 1;
            for _ in 0..mutations {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                if packet.is_empty() {
                    packet.push(state as u8);
                } else {
                    let offset = state as usize % packet.len();
                    packet[offset] ^= (state >> 8) as u8;
                }
            }
            if index % 3 == 0 {
                let _ = parse_query(&packet);
                let _ = clamp_edns(&packet, 1232);
            }
            if index % 3 == 1 {
                let _ = min_ttl(&packet);
                let _ = age_ttls(&packet, 60);
            }
            if index % 3 == 2 {
                let _ = blocked_response(&packet, BlockMode::ZeroAddress, 60);
                let _ = error_response(&packet, 2);
            }
        }
    }
}
