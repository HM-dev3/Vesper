#[cfg(windows)]
pub fn harden_udp(socket: &tokio::net::UdpSocket) {
    use std::os::windows::io::AsRawSocket;
    harden_raw_socket(socket.as_raw_socket() as usize);
}

#[cfg(not(windows))]
pub fn harden_udp(_socket: &tokio::net::UdpSocket) {}

#[cfg(windows)]
pub fn harden_std_udp(socket: &std::net::UdpSocket) {
    use std::os::windows::io::AsRawSocket;
    harden_raw_socket(socket.as_raw_socket() as usize);
}

#[cfg(not(windows))]
pub fn harden_std_udp(_socket: &std::net::UdpSocket) {}

#[cfg(windows)]
fn harden_raw_socket(handle: usize) {
    use windows_sys::Win32::Networking::WinSock::{
        setsockopt, WSAIoctl, SIO_UDP_CONNRESET, SOL_SOCKET, SO_RCVBUF, SO_SNDBUF,
    };
    let disabled: u32 = 0;
    let mut returned: u32 = 0;
    let buffer_bytes: i32 = 262_144;
    unsafe {
        WSAIoctl(
            handle,
            SIO_UDP_CONNRESET,
            &disabled as *const u32 as *const std::ffi::c_void,
            4,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
            None,
        );
        setsockopt(
            handle,
            SOL_SOCKET,
            SO_RCVBUF,
            (&buffer_bytes as *const i32).cast::<u8>(),
            std::mem::size_of::<i32>() as i32,
        );
        setsockopt(
            handle,
            SOL_SOCKET,
            SO_SNDBUF,
            (&buffer_bytes as *const i32).cast::<u8>(),
            std::mem::size_of::<i32>() as i32,
        );
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn harden_udp_is_safe_on_a_bound_socket() {
        let socket = tokio::net::UdpSocket::bind(("127.0.0.1", 0)).await.unwrap();
        harden_udp(&socket);
        let peer = socket.local_addr().unwrap();
        socket.send_to(&[1u8, 2, 3], peer).await.unwrap();
        let mut buffer = [0u8; 8];
        let (size, _) = socket.recv_from(&mut buffer).await.unwrap();
        assert_eq!(size, 3);
    }

    #[tokio::test]
    async fn hardened_socket_does_not_fail_on_icmp_reset() {
        let target = tokio::net::UdpSocket::bind(("127.0.0.1", 0)).await.unwrap();
        let port = target.local_addr().unwrap().port();
        drop(target);
        let sender = tokio::net::UdpSocket::bind(("127.0.0.1", 0)).await.unwrap();
        harden_udp(&sender);
        for _ in 0..3 {
            let _ = sender.send_to(b"x", ("127.0.0.1", port)).await;
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let mut buffer = [0u8; 8];
        let result = tokio::time::timeout(
            std::time::Duration::from_millis(400),
            sender.recv_from(&mut buffer),
        )
        .await;
        if let Ok(outcome) = result {
            assert!(
                outcome.is_ok(),
                "hardened socket returned an error: {:?}",
                outcome.err()
            );
        }
    }
}
