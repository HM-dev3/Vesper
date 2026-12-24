<p align="center">
  <img src="./logo.png" alt="Vesper Logo" width="160" />
</p>

<h1 align="center">Vesper — Privacy-First VPN &amp; Encrypted DNS</h1>

<p align="center">
  <strong>Zero-cost, cryptographically verified VPN tunneling and standalone Rust DNS Shield for Android &amp; Windows.</strong>
</p>

---

<p align="center">
  <a href="https://buymeacoffee.com/Lite.Wallpaper">
    <img src=".github/support-banner.svg" alt="Buy me a coffee - support this project" width="900" />
  </a>
  <br />
  
</p>

---

## What is Vesper?

**Vesper** eliminates paid server infrastructure and opaque proxy lists. It pairs an automated, Ed25519-signed node verification pipeline with **Cloudflare WARP**, **Double-Hop** routing, **Bring-Your-Own-Server (BYOS)** support, and a standalone pure-Rust **DNS Shield**—all wrapped in a monochrome Obsidian & Studio White Liquid-Glass interface.

---

## Key Capabilities

- **Verified, Zero-MITM Node Directory**
  - Automated pipeline ingests public feeds, runs real `sing-box` verification with a 2 MiB single-stream throughput gate, rolling uptime history, exit-IP checks, two-node per-city diversity, GeoIP bucketing and **Ed25519** signatures. Stale mirrors can never downgrade a newer signed directory.
- **Adaptive Hyper-Race Tunneling (`sing-box` / `libbox`)**
  - **Zero-config race:** one sing-box instance races Cloudflare WARP, Hysteria2/TUIC, non-raw VLESS Reality and record-fragmented TLS over pinned loopback probes, with a 200 ms tie-break and per-network sticky winner memory — connects in about a second.
  - **Manual locations:** up to 4 protocol-diverse nodes per country, ordered by learned class, plus single-shot 64 KiB readiness and local DNS pre-resolution.
  - **Cloudflare WARP:** Automatic X25519 WireGuard + ECDSA P-256 enrollment with endpoint failover.
  - **Double-Hop:** Chain WARP as a detour with any exit node for extra privacy.
  - **BYOS Private Vault:** Import `VLESS/Reality`, `Hysteria2`, `TUIC`, `Shadowsocks`, `Trojan`, `WireGuard`, and `MASQUE` via URI, clipboard, or QR code—stored in an encrypted SQLite vault.
- **3-Second Auto-Heal** — in-tunnel stall detection and parallel hot-swap to a diverse node without restarting the TUN.
- **Diagnostics & Control** — one-tap protocol diagnostics (VLESS Reality gRPC/WS, Vision + Fragment, Hysteria2, Trojan/VLESS TLS+WS, WARP), Gaming mode with low-latency Wi-Fi lock, and a 2-toggle per-app Wi-Fi / Mobile Data firewall.
- **Signed Update Gate** — Ed25519-signed 7-day update manifest, in-app update banner and local notification on Android and Windows.
- **Standalone Rust DNS Shield (`dns_core`)**
  - Encrypted **DoQ (RFC 9250)**, **DoH**, and **DoT** with 16-shard SWR LRU caching, HaGeZi blocklist filtering, custom Allow/Block overrides, **Gaming Mode**, and a 500-event live query feed.
- **Platform-Native Security**
  - **Android:** Dedicated `:vpn` `VpnService`, Android Keystore AES-256-GCM sealing, per-app split tunneling, Always-On support, and Quick Settings tile.
  - **Windows:** Windows Filtering Platform (WFP) kill switch, crash-safe proxy recovery journal, UAC elevation handoff, and system tray integration.

---

## Architecture

- **UI:** Flutter (Monochrome Liquid-Glass, English)
- **Core & DNS Engine:** Rust (`vpn_core`, `dns_core`, `flutter_rust_bridge`, `quinn`, `rustls`, `ed25519-dalek`, `rusqlite`)
- **Tunnel Runtime:** `sing-box` / `libbox`

---

## Support the Project

This project is free and open source, built and maintained independently. If it saves you time or you simply enjoy it, you can support its development with a coffee. Every contribution, big or small, directly funds new features, testing and maintenance.

<p align="center">
  <a href="https://buymeacoffee.com/Lite.Wallpaper">
    <img src=".github/support-banner.svg" alt="Buy me a coffee - support this project" width="900" />
  </a>
</p>

**Thank you very much to everyone who supports this work, shares it, reports issues or leaves a star. You make it possible.**
