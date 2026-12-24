use std::sync::Once;

static INIT: Once = Once::new();

pub fn ensure_provider() {
    INIT.call_once(|| {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    });
}

pub fn provider_name() -> &'static str {
    ensure_provider();
    "aws-lc-rs"
}

#[cfg(all(test, feature = "ffi"))]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn aws_lc_provider_is_installed_and_client_hello_is_not_ring() {
        ensure_provider();
        let provider = rustls::crypto::CryptoProvider::get_default()
            .expect("default crypto provider installed");
        assert_eq!(
            provider.kx_groups[0].name(),
            rustls::NamedGroup::X25519MLKEM768
        );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let capture = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 8192];
            let n = tokio::time::timeout(
                Duration::from_secs(5),
                tokio::io::AsyncReadExt::read(&mut stream, &mut buf),
            )
            .await
            .unwrap()
            .unwrap_or(0);
            buf.truncate(n);
            buf
        });

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(2))
            .no_proxy()
            .build()
            .unwrap();
        let _ = client
            .get(format!("https://127.0.0.1:{port}/version.json"))
            .send()
            .await;
        let hello = capture.await.unwrap();
        assert!(
            hello.len() > 64,
            "ClientHello captured: {} bytes",
            hello.len()
        );
        assert_eq!(hello[0], 0x16, "TLS handshake record");

        let hs = &hello[5..];
        assert_eq!(hs[0], 0x01, "ClientHello handshake type");
        let body = &hs[4..];
        let session_len = body[34] as usize;
        let cipher_len_off = 35 + session_len;
        let cipher_len =
            u16::from_be_bytes([body[cipher_len_off], body[cipher_len_off + 1]]) as usize;
        let first_cipher = u16::from_be_bytes([body[cipher_len_off + 2], body[cipher_len_off + 3]]);
        assert_eq!(
            first_cipher, 0x1302,
            "aws-lc-rs leads with TLS_AES_256_GCM_SHA384, not ring 0x1301"
        );
        assert_eq!(cipher_len % 2, 0);

        let comp_off = cipher_len_off + 2 + cipher_len;
        let comp_len = body[comp_off] as usize;
        let ext_len_off = comp_off + 1 + comp_len;
        let ext_len = u16::from_be_bytes([body[ext_len_off], body[ext_len_off + 1]]) as usize;
        let mut cursor = ext_len_off + 2;
        let end = cursor + ext_len;
        let mut groups = Vec::new();
        while cursor + 4 <= end {
            let ext_type = u16::from_be_bytes([body[cursor], body[cursor + 1]]);
            let ext_size = u16::from_be_bytes([body[cursor + 2], body[cursor + 3]]) as usize;
            if ext_type == 10 && ext_size >= 4 {
                let list_len = u16::from_be_bytes([body[cursor + 4], body[cursor + 5]]) as usize;
                for chunk in body[cursor + 6..cursor + 6 + list_len].chunks_exact(2) {
                    groups.push(u16::from_be_bytes([chunk[0], chunk[1]]));
                }
            }
            cursor += 4 + ext_size;
        }
        assert_eq!(
            groups.first().copied(),
            Some(0x11ec),
            "first supported group is X25519MLKEM768 (hybrid PQ)"
        );
    }
}
