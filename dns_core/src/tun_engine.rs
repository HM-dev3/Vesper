use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketKind {
    UdpDns {
        payload_offset: usize,
        payload_len: usize,
    },
    TcpDns53,
    TcpDns853,
    Ignored,
}

#[derive(Debug, Clone, Copy)]
struct UdpView {
    source: IpAddr,
    destination: IpAddr,
    source_port: u16,
    destination_port: u16,
    payload_offset: usize,
    payload_len: usize,
}

#[derive(Debug, Clone, Copy)]
struct TcpView {
    source: IpAddr,
    destination: IpAddr,
    source_port: u16,
    destination_port: u16,
    sequence: u32,
    acknowledgement: u32,
    flags: u8,
    #[cfg_attr(not(unix), allow(dead_code))]
    payload_offset: usize,
    payload_len: usize,
}

const DNS_V4: Ipv4Addr = Ipv4Addr::new(10, 0, 0, 2);
const DNS_V6: Ipv6Addr = Ipv6Addr::new(0xfd00, 0, 0, 0, 0, 0, 0, 2);

pub fn classify_packet(packet: &[u8]) -> PacketKind {
    if let Some(udp) = parse_udp(packet) {
        if is_dns_destination(udp.destination) && udp.destination_port == 53 {
            return PacketKind::UdpDns {
                payload_offset: udp.payload_offset,
                payload_len: udp.payload_len,
            };
        }
        return PacketKind::Ignored;
    }
    if let Some(tcp) = parse_tcp(packet) {
        if is_dns_destination(tcp.destination) {
            return match tcp.destination_port {
                53 => PacketKind::TcpDns53,
                853 => PacketKind::TcpDns853,
                _ => PacketKind::Ignored,
            };
        }
    }
    PacketKind::Ignored
}

pub fn build_udp_response(request: &[u8], payload: &[u8]) -> Option<Vec<u8>> {
    let udp = parse_udp(request)?;
    let response_len = payload.len().min(u16::MAX as usize);
    match (udp.source, udp.destination) {
        (IpAddr::V4(source), IpAddr::V4(destination)) => {
            let mut out = vec![0u8; 20 + 8 + response_len];
            out[0] = 0x45;
            out[2..4].copy_from_slice(&((28 + response_len) as u16).to_be_bytes());
            out[6..8].copy_from_slice(&0x4000u16.to_be_bytes());
            out[8] = 64;
            out[9] = 17;
            out[12..16].copy_from_slice(&destination.octets());
            out[16..20].copy_from_slice(&source.octets());
            let ip_checksum = finish_checksum(checksum(&out[..20]));
            out[10..12].copy_from_slice(&ip_checksum.to_be_bytes());
            out[20..22].copy_from_slice(&udp.destination_port.to_be_bytes());
            out[22..24].copy_from_slice(&udp.source_port.to_be_bytes());
            out[24..26].copy_from_slice(&((8 + response_len) as u16).to_be_bytes());
            out[28..28 + response_len].copy_from_slice(&payload[..response_len]);
            let checksum = udp_checksum_v4(destination, source, 17, &out[20..28 + response_len]);
            out[26..28].copy_from_slice(&checksum.to_be_bytes());
            Some(out)
        }
        (IpAddr::V6(source), IpAddr::V6(destination)) => {
            let mut out = vec![0u8; 40 + 8 + response_len];
            out[0] = 0x60;
            out[4..6].copy_from_slice(&((8 + response_len) as u16).to_be_bytes());
            out[6] = 17;
            out[7] = 64;
            out[8..24].copy_from_slice(&destination.octets());
            out[24..40].copy_from_slice(&source.octets());
            out[40..42].copy_from_slice(&udp.destination_port.to_be_bytes());
            out[42..44].copy_from_slice(&udp.source_port.to_be_bytes());
            out[44..46].copy_from_slice(&((8 + response_len) as u16).to_be_bytes());
            out[48..48 + response_len].copy_from_slice(&payload[..response_len]);
            let checksum = udp_checksum_v6(destination, source, 17, &out[40..48 + response_len]);
            out[46..48].copy_from_slice(&checksum.to_be_bytes());
            Some(out)
        }
        _ => None,
    }
}

pub fn build_tcp_response(
    request: &[u8],
    flags: u8,
    sequence: u32,
    acknowledgement: u32,
    payload: &[u8],
) -> Option<Vec<u8>> {
    let tcp = parse_tcp(request)?;
    let payload_len = payload.len();
    match (tcp.source, tcp.destination) {
        (IpAddr::V4(source), IpAddr::V4(destination)) => {
            let mut out = vec![0u8; 20 + 20 + payload_len];
            out[0] = 0x45;
            out[2..4].copy_from_slice(&((40 + payload_len) as u16).to_be_bytes());
            out[6..8].copy_from_slice(&0x4000u16.to_be_bytes());
            out[8] = 64;
            out[9] = 6;
            out[12..16].copy_from_slice(&destination.octets());
            out[16..20].copy_from_slice(&source.octets());
            let ip_sum = finish_checksum(checksum(&out[..20]));
            out[10..12].copy_from_slice(&ip_sum.to_be_bytes());
            write_tcp_header(
                &mut out[20..40],
                tcp.destination_port,
                tcp.source_port,
                sequence,
                acknowledgement,
                flags,
            );
            out[20 + 12] = 0x50;
            out[40..].copy_from_slice(payload);
            let tcp_sum = tcp_checksum_v4(destination, source, 6, &out[20..]);
            out[36..38].copy_from_slice(&tcp_sum.to_be_bytes());
            Some(out)
        }
        (IpAddr::V6(source), IpAddr::V6(destination)) => {
            let mut out = vec![0u8; 40 + 20 + payload_len];
            out[0] = 0x60;
            out[4..6].copy_from_slice(&((20 + payload_len) as u16).to_be_bytes());
            out[6] = 6;
            out[7] = 64;
            out[8..24].copy_from_slice(&destination.octets());
            out[24..40].copy_from_slice(&source.octets());
            write_tcp_header(
                &mut out[40..60],
                tcp.destination_port,
                tcp.source_port,
                sequence,
                acknowledgement,
                flags,
            );
            out[40 + 12] = 0x50;
            out[60..].copy_from_slice(payload);
            let tcp_sum = tcp_checksum_v6(destination, source, 6, &out[40..]);
            out[56..58].copy_from_slice(&tcp_sum.to_be_bytes());
            Some(out)
        }
        _ => None,
    }
}

pub fn build_tcp_reset(request: &[u8]) -> Option<Vec<u8>> {
    let tcp = parse_tcp(request)?;
    let ack = tcp
        .sequence
        .wrapping_add(tcp.payload_len as u32)
        .wrapping_add(u32::from(tcp.flags & 0x01 != 0))
        .wrapping_add(u32::from(tcp.flags & 0x02 != 0));
    let sequence = if tcp.flags & 0x10 != 0 {
        tcp.acknowledgement
    } else {
        0
    };
    match (tcp.source, tcp.destination) {
        (IpAddr::V4(source), IpAddr::V4(destination)) => {
            let mut out = vec![0u8; 20 + 20];
            out[0] = 0x45;
            out[2..4].copy_from_slice(&40u16.to_be_bytes());
            out[6..8].copy_from_slice(&0x4000u16.to_be_bytes());
            out[8] = 64;
            out[9] = 6;
            out[12..16].copy_from_slice(&destination.octets());
            out[16..20].copy_from_slice(&source.octets());
            let ip_sum = finish_checksum(checksum(&out[..20]));
            out[10..12].copy_from_slice(&ip_sum.to_be_bytes());
            write_tcp_header(
                &mut out[20..],
                tcp.destination_port,
                tcp.source_port,
                sequence,
                ack,
                0x14,
            );
            let tcp_sum = tcp_checksum_v4(destination, source, 6, &out[20..40]);
            out[36..38].copy_from_slice(&tcp_sum.to_be_bytes());
            Some(out)
        }
        (IpAddr::V6(source), IpAddr::V6(destination)) => {
            let mut out = vec![0u8; 40 + 20];
            out[0] = 0x60;
            out[4..6].copy_from_slice(&20u16.to_be_bytes());
            out[6] = 6;
            out[7] = 64;
            out[8..24].copy_from_slice(&destination.octets());
            out[24..40].copy_from_slice(&source.octets());
            write_tcp_header(
                &mut out[40..],
                tcp.destination_port,
                tcp.source_port,
                sequence,
                ack,
                0x14,
            );
            let tcp_sum = tcp_checksum_v6(destination, source, 6, &out[40..60]);
            out[56..58].copy_from_slice(&tcp_sum.to_be_bytes());
            Some(out)
        }
        _ => None,
    }
}

fn write_tcp_header(
    out: &mut [u8],
    source_port: u16,
    destination_port: u16,
    sequence: u32,
    acknowledgement: u32,
    flags: u8,
) {
    out[0..2].copy_from_slice(&source_port.to_be_bytes());
    out[2..4].copy_from_slice(&destination_port.to_be_bytes());
    out[4..8].copy_from_slice(&sequence.to_be_bytes());
    out[8..12].copy_from_slice(&acknowledgement.to_be_bytes());
    out[12] = 0x50;
    out[13] = flags;
    out[14..16].copy_from_slice(&65535u16.to_be_bytes());
}

fn parse_udp(packet: &[u8]) -> Option<UdpView> {
    let (_version, source, destination, offset) = parse_ip(packet, 17)?;
    if offset + 8 > packet.len() {
        return None;
    }
    let source_port = u16::from_be_bytes([packet[offset], packet[offset + 1]]);
    let destination_port = u16::from_be_bytes([packet[offset + 2], packet[offset + 3]]);
    let length = u16::from_be_bytes([packet[offset + 4], packet[offset + 5]]) as usize;
    if length < 8 || offset + length > packet.len() {
        return None;
    }
    Some(UdpView {
        source,
        destination,
        source_port,
        destination_port,
        payload_offset: offset + 8,
        payload_len: length - 8,
    })
}

fn parse_tcp(packet: &[u8]) -> Option<TcpView> {
    let (version, source, destination, offset) = parse_ip(packet, 6)?;
    let ip_end = match version {
        4 => u16::from_be_bytes([packet[2], packet[3]]) as usize,
        6 => 40 + u16::from_be_bytes([packet[4], packet[5]]) as usize,
        _ => return None,
    };
    if offset + 20 > ip_end || ip_end > packet.len() {
        return None;
    }
    let header_len = ((packet[offset + 12] >> 4) as usize) * 4;
    if header_len < 20 || offset + header_len > ip_end {
        return None;
    }
    let source_port = u16::from_be_bytes([packet[offset], packet[offset + 1]]);
    let destination_port = u16::from_be_bytes([packet[offset + 2], packet[offset + 3]]);
    let sequence = u32::from_be_bytes([
        packet[offset + 4],
        packet[offset + 5],
        packet[offset + 6],
        packet[offset + 7],
    ]);
    let acknowledgement = u32::from_be_bytes([
        packet[offset + 8],
        packet[offset + 9],
        packet[offset + 10],
        packet[offset + 11],
    ]);
    let flags = packet[offset + 13];
    let payload_offset = offset + header_len;
    let payload_len = ip_end - payload_offset;
    Some(TcpView {
        source,
        destination,
        source_port,
        destination_port,
        sequence,
        acknowledgement,
        flags,
        payload_offset,
        payload_len,
    })
}

fn parse_ip(packet: &[u8], protocol: u8) -> Option<(u8, IpAddr, IpAddr, usize)> {
    if packet.is_empty() {
        return None;
    }
    match packet[0] >> 4 {
        4 => {
            if packet.len() < 20 {
                return None;
            }
            let header_len = ((packet[0] & 0x0F) as usize) * 4;
            if header_len < 20 || header_len > packet.len() || packet[9] != protocol {
                return None;
            }
            let fragment = u16::from_be_bytes([packet[6], packet[7]]);
            if fragment & 0x1FFF != 0 {
                return None;
            }
            let total_len = u16::from_be_bytes([packet[2], packet[3]]) as usize;
            if total_len < header_len || total_len > packet.len() {
                return None;
            }
            let source = IpAddr::V4(Ipv4Addr::new(
                packet[12], packet[13], packet[14], packet[15],
            ));
            let destination = IpAddr::V4(Ipv4Addr::new(
                packet[16], packet[17], packet[18], packet[19],
            ));
            Some((4, source, destination, header_len))
        }
        6 => {
            if packet.len() < 40 || packet[6] != protocol {
                return None;
            }
            let payload_len = u16::from_be_bytes([packet[4], packet[5]]) as usize;
            if 40 + payload_len > packet.len() {
                return None;
            }
            let mut source = [0u8; 16];
            source.copy_from_slice(&packet[8..24]);
            let mut destination = [0u8; 16];
            destination.copy_from_slice(&packet[24..40]);
            Some((
                6,
                IpAddr::V6(Ipv6Addr::from(source)),
                IpAddr::V6(Ipv6Addr::from(destination)),
                40,
            ))
        }
        _ => None,
    }
}

fn is_dns_destination(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => address == DNS_V4,
        IpAddr::V6(address) => address == DNS_V6,
    }
}

fn udp_checksum_v4(source: Ipv4Addr, destination: Ipv4Addr, protocol: u8, udp: &[u8]) -> u16 {
    let mut pseudo = Vec::with_capacity(12 + udp.len());
    pseudo.extend_from_slice(&source.octets());
    pseudo.extend_from_slice(&destination.octets());
    pseudo.push(0);
    pseudo.push(protocol);
    pseudo.extend_from_slice(&(udp.len() as u16).to_be_bytes());
    pseudo.extend_from_slice(udp);
    finish_checksum(checksum(&pseudo))
}

fn udp_checksum_v6(source: Ipv6Addr, destination: Ipv6Addr, protocol: u8, udp: &[u8]) -> u16 {
    let mut pseudo = Vec::with_capacity(40 + udp.len());
    pseudo.extend_from_slice(&source.octets());
    pseudo.extend_from_slice(&destination.octets());
    pseudo.extend_from_slice(&(udp.len() as u32).to_be_bytes());
    pseudo.extend_from_slice(&[0, 0, 0, protocol]);
    pseudo.extend_from_slice(udp);
    finish_checksum(checksum(&pseudo))
}

fn tcp_checksum_v4(source: Ipv4Addr, destination: Ipv4Addr, protocol: u8, tcp: &[u8]) -> u16 {
    udp_checksum_v4(source, destination, protocol, tcp)
}

fn tcp_checksum_v6(source: Ipv6Addr, destination: Ipv6Addr, protocol: u8, tcp: &[u8]) -> u16 {
    udp_checksum_v6(source, destination, protocol, tcp)
}

fn checksum(bytes: &[u8]) -> u16 {
    let mut sum = 0u32;
    let mut chunks = bytes.chunks_exact(2);
    for chunk in &mut chunks {
        sum += u16::from_be_bytes([chunk[0], chunk[1]]) as u32;
    }
    if let Some(rest) = chunks.remainder().first() {
        sum += (*rest as u32) << 8;
    }
    while sum >> 16 != 0 {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    sum as u16
}

fn finish_checksum(value: u16) -> u16 {
    let value = !value;
    if value == 0 {
        0xFFFF
    } else {
        value
    }
}

#[cfg(unix)]
pub mod runtime {
    use std::collections::HashMap;
    use std::net::IpAddr;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use anyhow::{Context, Result};
    use tokio::io::unix::AsyncFd;
    use tokio::io::Interest;
    use tokio::sync::watch;

    use super::{
        build_tcp_reset, build_tcp_response, build_udp_response, classify_packet, parse_tcp,
        PacketKind,
    };
    use crate::engine::DnsEngine;
    use crate::wire;

    const TCP_SYN: u8 = 0x02;
    const TCP_ACK: u8 = 0x10;
    const TCP_PSH: u8 = 0x08;
    const TCP_FIN: u8 = 0x01;
    const TCP_MAX_FLOWS: usize = 16;
    const TCP_FLOW_IDLE: Duration = Duration::from_secs(3);

    pub(super) struct TcpFlow {
        client_seq: u32,
        server_seq: u32,
        buffer: Vec<u8>,
        last: Instant,
    }

    pub async fn run_tun(
        fd: i32,
        engine: Arc<DnsEngine>,
        mut stop: watch::Receiver<bool>,
    ) -> Result<()> {
        set_nonblocking(fd)?;
        let owned = unsafe { OwnedFd::from_raw_fd(fd) };
        let async_fd = unsafe {
            AsyncFd::register_with_interest(owned, Interest::READABLE | Interest::WRITABLE)
        }
        .context("registering the TUN fd")?;
        let mut buffer = vec![0u8; 65_535];
        let mut flows: HashMap<(IpAddr, u16), TcpFlow> = HashMap::new();
        let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(256);
        let inflight = Arc::new(tokio::sync::Semaphore::new(128));
        loop {
            tokio::select! {
                changed = stop.changed() => {
                    if changed.is_err() || *stop.borrow() {
                        break;
                    }
                }
                maybe_response = rx.recv() => {
                    if let Some(response) = maybe_response {
                        write_packet(&async_fd, &response).await?;
                    }
                }
                ready = async_fd.readable() => {
                    let mut guard = ready.context("waiting for TUN readability")?;
                    let size = match guard.try_io(|inner| read_fd(inner.get_ref().as_raw_fd(), &mut buffer)) {
                        Ok(Ok(size)) => size,
                        Ok(Err(error)) => return Err(error.into()),
                        Err(_would_block) => continue,
                    };
                    if size == 0 {
                        continue;
                    }
                    let packet = &buffer[..size];
                    flows.retain(|_, flow| flow.last.elapsed() < TCP_FLOW_IDLE);
                    let responses = match classify_packet(packet) {
                        PacketKind::UdpDns { payload_offset, payload_len } => {
                            let payload = &packet[payload_offset..payload_offset + payload_len];
                            if wire::is_tun_query(payload) {
                                if let Ok(permit) = inflight.clone().try_acquire_owned() {
                                    let request_packet = packet.to_vec();
                                    let query_payload = payload.to_vec();
                                    let engine_clone = engine.clone();
                                    let tx_clone = tx.clone();
                                    let mut stop_task = stop.clone();
                                    tokio::spawn(async move {
                                        let _permit = permit;
                                        let answer = tokio::select! {
                                            changed = stop_task.changed() => {
                                                if changed.is_err() || *stop_task.borrow() {
                                                    return;
                                                }
                                                Vec::new()
                                            }
                                            answer = engine_clone.handle_query(&query_payload) => answer,
                                        };
                                        if let Some(response) = build_udp_response(&request_packet, &answer) {
                                            let _ = tx_clone.send(response).await;
                                        }
                                    });
                                }
                            }
                            Vec::new()
                        }
                        PacketKind::TcpDns853 => build_tcp_reset(packet).into_iter().collect(),
                        PacketKind::TcpDns53 => {
                            handle_tcp53(packet, &engine, &mut flows).await
                        }
                        PacketKind::Ignored => Vec::new(),
                    };
                    for response in responses {
                        write_packet(&async_fd, &response).await?;
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) async fn handle_tcp53(
        packet: &[u8],
        engine: &Arc<DnsEngine>,
        flows: &mut HashMap<(IpAddr, u16), TcpFlow>,
    ) -> Vec<Vec<u8>> {
        let Some(tcp) = parse_tcp(packet) else {
            return Vec::new();
        };
        let key = (tcp.source, tcp.source_port);
        let is_syn = tcp.flags & TCP_SYN != 0 && tcp.flags & TCP_ACK == 0;
        if is_syn {
            if flows.len() >= TCP_MAX_FLOWS {
                if let Some(oldest) = flows
                    .iter()
                    .min_by_key(|(_, flow)| flow.last)
                    .map(|(key, _)| *key)
                {
                    flows.remove(&oldest);
                }
            }
            let server_seq = rand::random::<u32>();
            flows.insert(
                key,
                TcpFlow {
                    client_seq: tcp.sequence,
                    server_seq,
                    buffer: Vec::new(),
                    last: Instant::now(),
                },
            );
            return build_tcp_response(
                packet,
                TCP_SYN | TCP_ACK,
                server_seq,
                tcp.sequence.wrapping_add(1),
                &[],
            )
            .into_iter()
            .collect();
        }

        let Some(flow) = flows.get_mut(&key) else {
            return build_tcp_reset(packet).into_iter().collect();
        };
        flow.last = Instant::now();
        if tcp.flags & TCP_FIN != 0 {
            let response = build_tcp_response(
                packet,
                TCP_ACK,
                flow.server_seq.wrapping_add(1),
                tcp.sequence.wrapping_add(1),
                &[],
            );
            flows.remove(&key);
            return response.into_iter().collect();
        }
        if tcp.payload_len == 0 {
            return Vec::new();
        }
        if flow.buffer.len() + tcp.payload_len > 8192 {
            flows.remove(&key);
            return build_tcp_reset(packet).into_iter().collect();
        }
        flow.buffer
            .extend_from_slice(&packet[tcp.payload_offset..tcp.payload_offset + tcp.payload_len]);
        if flow.buffer.len() < 2 {
            return Vec::new();
        }
        let query_len = u16::from_be_bytes([flow.buffer[0], flow.buffer[1]]) as usize;
        if query_len == 0 || query_len > 4096 {
            flows.remove(&key);
            return build_tcp_reset(packet).into_iter().collect();
        }
        if flow.buffer.len() < 2 + query_len {
            return Vec::new();
        }
        let query = flow.buffer[2..2 + query_len].to_vec();
        if !wire::is_tun_query(&query) {
            flows.remove(&key);
            return build_tcp_reset(packet).into_iter().collect();
        }
        let answer = engine.handle_query(&query).await;
        if answer.len() > u16::MAX as usize {
            flows.remove(&key);
            return build_tcp_reset(packet).into_iter().collect();
        }
        let mut frame = Vec::with_capacity(answer.len() + 2);
        frame.extend_from_slice(&(answer.len() as u16).to_be_bytes());
        frame.extend_from_slice(&answer);
        let client_ack = flow
            .client_seq
            .wrapping_add(1)
            .wrapping_add((query_len + 2) as u32);
        let mut responses = Vec::new();
        let mut sent = 0usize;
        let mss = 1200usize;
        while sent < frame.len() {
            let end = (sent + mss).min(frame.len());
            let is_last = end == frame.len();
            let flags = if is_last { TCP_ACK | TCP_PSH } else { TCP_ACK };
            if let Some(chunk) = build_tcp_response(
                packet,
                flags,
                flow.server_seq.wrapping_add(1).wrapping_add(sent as u32),
                client_ack,
                &frame[sent..end],
            ) {
                responses.push(chunk);
            }
            sent = end;
        }
        if let Some(fin) = build_tcp_response(
            packet,
            TCP_FIN | TCP_ACK,
            flow.server_seq
                .wrapping_add(1)
                .wrapping_add(frame.len() as u32),
            client_ack,
            &[],
        ) {
            responses.push(fin);
        }
        flows.remove(&key);
        responses
    }

    fn set_nonblocking(fd: i32) -> Result<()> {
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        if flags < 0 {
            return Err(std::io::Error::last_os_error()).context("reading TUN fd flags");
        }
        let result = unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) };
        if result < 0 {
            return Err(std::io::Error::last_os_error()).context("setting TUN fd nonblocking");
        }
        Ok(())
    }

    fn read_fd(fd: i32, buffer: &mut [u8]) -> std::io::Result<usize> {
        let size =
            unsafe { libc::read(fd, buffer.as_mut_ptr() as *mut libc::c_void, buffer.len()) };
        if size < 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(size as usize)
        }
    }

    async fn write_packet(async_fd: &AsyncFd<OwnedFd>, packet: &[u8]) -> Result<()> {
        loop {
            let mut guard = async_fd
                .writable()
                .await
                .context("waiting for TUN writability")?;
            match guard.try_io(|inner| write_fd(inner.get_ref().as_raw_fd(), packet)) {
                Ok(Ok(_)) => return Ok(()),
                Ok(Err(error)) => return Err(error.into()),
                Err(_would_block) => continue,
            }
        }
    }

    fn write_fd(fd: i32, packet: &[u8]) -> std::io::Result<usize> {
        let size = unsafe { libc::write(fd, packet.as_ptr() as *const libc::c_void, packet.len()) };
        if size < 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(size as usize)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn udp_query_packet(payload: &[u8]) -> Vec<u8> {
        let mut packet = vec![0u8; 20 + 8 + payload.len()];
        packet[0] = 0x45;
        packet[2..4].copy_from_slice(&((28 + payload.len()) as u16).to_be_bytes());
        packet[6..8].copy_from_slice(&0x4000u16.to_be_bytes());
        packet[8] = 64;
        packet[9] = 17;
        packet[12..16].copy_from_slice(&[10, 0, 0, 1]);
        packet[16..20].copy_from_slice(&DNS_V4.octets());
        packet[20..22].copy_from_slice(&40_000u16.to_be_bytes());
        packet[22..24].copy_from_slice(&53u16.to_be_bytes());
        packet[24..26].copy_from_slice(&((8 + payload.len()) as u16).to_be_bytes());
        packet[28..].copy_from_slice(payload);
        let ip_sum = finish_checksum(checksum(&packet[..20]));
        packet[10..12].copy_from_slice(&ip_sum.to_be_bytes());
        let udp_sum = udp_checksum_v4(Ipv4Addr::new(10, 0, 0, 1), DNS_V4, 17, &packet[20..]);
        packet[26..28].copy_from_slice(&udp_sum.to_be_bytes());
        packet
    }

    #[test]
    fn classifies_only_split_dns_traffic() {
        let query = crate::upstream::probe_query("example.com");
        let packet = udp_query_packet(&query);
        assert!(matches!(
            classify_packet(&packet),
            PacketKind::UdpDns { .. }
        ));
        let mut other = packet.clone();
        other[16..20].copy_from_slice(&[10, 0, 0, 9]);
        assert_eq!(classify_packet(&other), PacketKind::Ignored);
    }

    #[test]
    fn builds_valid_ipv4_udp_response() {
        let query = crate::upstream::probe_query("example.com");
        let packet = udp_query_packet(&query);
        let response = build_udp_response(&packet, &query).unwrap();
        assert_eq!(response[0] >> 4, 4);
        assert_eq!(response[9], 17);
        assert_eq!(&response[16..20], &[10, 0, 0, 1]);
        assert_eq!(&response[12..16], &DNS_V4.octets());
        assert_eq!(checksum(&response[..20]), 0xFFFF);
        let udp = &response[20..];
        let pseudo = {
            let mut pseudo = Vec::new();
            pseudo.extend_from_slice(&DNS_V4.octets());
            pseudo.extend_from_slice(&[10, 0, 0, 1]);
            pseudo.extend_from_slice(&[0, 17]);
            pseudo.extend_from_slice(&(udp.len() as u16).to_be_bytes());
            pseudo.extend_from_slice(udp);
            pseudo
        };
        assert_eq!(checksum(&pseudo), 0xFFFF);
    }

    #[test]
    fn builds_tcp_reset_for_private_dns_probe() {
        let mut packet = vec![0u8; 20 + 20];
        packet[0] = 0x45;
        packet[2..4].copy_from_slice(&40u16.to_be_bytes());
        packet[6..8].copy_from_slice(&0x4000u16.to_be_bytes());
        packet[8] = 64;
        packet[9] = 6;
        packet[12..16].copy_from_slice(&[10, 0, 0, 1]);
        packet[16..20].copy_from_slice(&DNS_V4.octets());
        packet[20..22].copy_from_slice(&40_001u16.to_be_bytes());
        packet[22..24].copy_from_slice(&853u16.to_be_bytes());
        packet[24..28].copy_from_slice(&100u32.to_be_bytes());
        packet[32] = 0x50;
        packet[33] = 0x02;
        let ip_sum = finish_checksum(checksum(&packet[..20]));
        packet[10..12].copy_from_slice(&ip_sum.to_be_bytes());
        let reset = build_tcp_reset(&packet).unwrap();
        assert_eq!(reset[33] & 0x14, 0x14);
        assert_eq!(u16::from_be_bytes([reset[20], reset[21]]), 853);
        assert_eq!(u16::from_be_bytes([reset[22], reset[23]]), 40_001);
        assert_eq!(checksum(&reset[..20]), 0xFFFF);
    }
}

#[cfg(test)]
mod fuzz_packets {
    use super::*;

    #[test]
    fn fuzz_6000_tun_packets_are_bounded() {
        let payload = crate::upstream::probe_query("example.com");
        let mut state = 0xD1B54A32D192ED03u64;
        for index in 0..6000usize {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let size = (state as usize % 256).max(1);
            let mut packet = vec![0u8; size];
            for byte in packet.iter_mut() {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                *byte = (state >> 16) as u8;
            }
            if index % 4 == 0 {
                packet = build_sample_udp(&payload, state);
            }
            let _ = classify_packet(&packet);
            let _ = build_tcp_reset(&packet);
            let _ = build_tcp_response(&packet, 0x12, 1, 2, &payload);
            let _ = build_udp_response(&packet, &payload);
        }
    }

    fn build_sample_udp(payload: &[u8], seed: u64) -> Vec<u8> {
        let mut packet = vec![0u8; 28 + payload.len()];
        packet[0] = 0x45;
        packet[2..4].copy_from_slice(&((28 + payload.len()) as u16).to_be_bytes());
        packet[9] = 17;
        packet[12..16].copy_from_slice(&[10, 0, 0, (seed & 0xFF) as u8]);
        packet[16..20].copy_from_slice(&DNS_V4.octets());
        packet[20..22].copy_from_slice(&40_000u16.to_be_bytes());
        packet[22..24].copy_from_slice(&53u16.to_be_bytes());
        packet[24..26].copy_from_slice(&((8 + payload.len()) as u16).to_be_bytes());
        packet[28..].copy_from_slice(payload);
        packet
    }
}

#[cfg(test)]
mod tcp_tests {
    use super::*;

    fn syn_packet() -> Vec<u8> {
        let mut packet = vec![0u8; 40];
        packet[0] = 0x45;
        packet[2..4].copy_from_slice(&40u16.to_be_bytes());
        packet[6..8].copy_from_slice(&0x4000u16.to_be_bytes());
        packet[8] = 64;
        packet[9] = 6;
        packet[12..16].copy_from_slice(&[10, 0, 0, 1]);
        packet[16..20].copy_from_slice(&DNS_V4.octets());
        packet[20..22].copy_from_slice(&50_000u16.to_be_bytes());
        packet[22..24].copy_from_slice(&53u16.to_be_bytes());
        packet[24..28].copy_from_slice(&7u32.to_be_bytes());
        packet[32] = 0x50;
        packet[33] = 0x02;
        let sum = finish_checksum(checksum(&packet[..20]));
        packet[10..12].copy_from_slice(&sum.to_be_bytes());
        packet
    }

    #[test]
    fn builds_syn_ack_and_length_prefixed_data() {
        let syn = syn_packet();
        let syn_ack = build_tcp_response(&syn, 0x12, 1000, 8, &[]).unwrap();
        assert_eq!(syn_ack[33] & 0x12, 0x12);
        assert_eq!(u16::from_be_bytes([syn_ack[20], syn_ack[21]]), 53);
        assert_eq!(u16::from_be_bytes([syn_ack[22], syn_ack[23]]), 50_000);
        assert_eq!(checksum(&syn_ack[..20]), 0xFFFF);
        let mut payload = vec![0u8; 35];
        payload[0..2].copy_from_slice(&33u16.to_be_bytes());
        let data = build_tcp_response(&syn, 0x18, 1001, 8, &payload).unwrap();
        assert_eq!(&data[data.len() - 35..data.len() - 33], &[0, 33]);
        assert_eq!(data[33] & 0x18, 0x18);
        assert_eq!(checksum(&data[..20]), 0xFFFF);
    }
}

#[cfg(all(test, unix))]
mod tcp_flow_tests {
    use super::*;
    use crate::upstream::NoopProtector;
    use std::sync::Arc;

    fn ip_tcp(
        src: [u8; 4],
        dst: [u8; 4],
        sport: u16,
        dport: u16,
        seq: u32,
        ack: u32,
        flags: u8,
        payload: &[u8],
    ) -> Vec<u8> {
        let mut p = vec![0u8; 40 + payload.len()];
        p[0] = 0x45;
        p[2..4].copy_from_slice(&((40 + payload.len()) as u16).to_be_bytes());
        p[6..8].copy_from_slice(&0x4000u16.to_be_bytes());
        p[8] = 64;
        p[9] = 6;
        p[12..16].copy_from_slice(&src);
        p[16..20].copy_from_slice(&dst);
        p[20..22].copy_from_slice(&sport.to_be_bytes());
        p[22..24].copy_from_slice(&dport.to_be_bytes());
        p[24..28].copy_from_slice(&seq.to_be_bytes());
        p[28..32].copy_from_slice(&ack.to_be_bytes());
        p[32] = 0x50;
        p[33] = flags;
        p[40..].copy_from_slice(payload);
        p
    }

    #[tokio::test]
    async fn tcp53_handshake_and_answered_query() {
        let engine = crate::engine::DnsEngine::new(
            crate::engine::EngineConfig::default(),
            Arc::new(NoopProtector),
        )
        .unwrap();
        let mut flows = std::collections::HashMap::new();
        let syn = ip_tcp([10, 0, 0, 1], [10, 0, 0, 2], 50_000, 53, 7, 0, 0x02, &[]);
        let syn_ack = super::runtime::handle_tcp53(&syn, &engine, &mut flows).await;
        assert_eq!(syn_ack.len(), 1, "SYN must produce a SYN-ACK");
        let server_seq = u32::from_be_bytes([
            syn_ack[0][24],
            syn_ack[0][25],
            syn_ack[0][26],
            syn_ack[0][27],
        ]);
        let query = crate::upstream::probe_query("google-analytics.com");
        let mut frame = vec![0u8; 2 + query.len()];
        frame[0..2].copy_from_slice(&(query.len() as u16).to_be_bytes());
        frame[2..].copy_from_slice(&query);
        let data = ip_tcp(
            [10, 0, 0, 1],
            [10, 0, 0, 2],
            50_000,
            53,
            8,
            server_seq + 1,
            0x18,
            &frame,
        );
        let responses = super::runtime::handle_tcp53(&data, &engine, &mut flows).await;
        assert_eq!(
            responses.len(),
            2,
            "query must produce data and FIN, got {}",
            responses.len()
        );
        let response = &responses[0];
        assert_eq!(&response[12..16], &[10, 0, 0, 2]);
        assert_eq!(&response[16..20], &[10, 0, 0, 1]);
        let payload = &response[40..];
        let dns_len = u16::from_be_bytes([payload[0], payload[1]]) as usize;
        assert!(dns_len > 12);
        assert_eq!(payload.len(), 2 + dns_len);
        let message = &payload[2..];
        assert_eq!(&message[0..2], &query[0..2]);
        assert_eq!(message[2] & 0x80, 0x80);
        let ack = u32::from_be_bytes([response[28], response[29], response[30], response[31]]);
        assert_eq!(ack, 8 + 2 + query.len() as u32);
        assert_eq!(checksum(&response[..20]), 0xFFFF);
    }
}
