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
    <img src="https://img.shields.io/badge/Buy%20Me%20a%20Coffee-Support%20this%20project-FFDD00?style=for-the-badge&logo=buymeacoffee&logoColor=black&labelColor=0b0b0b" alt="Buy Me a Coffee" height="48" />
  </a>
  <br />
  <sub>Free and open source. If this project helps you, a coffee keeps it growing. Thank you!</sub>
</p>

---

## What is Vesper?

**Vesper** eliminates paid server infrastructure and opaque proxy lists. It pairs an automated, Ed25519-signed node verification pipeline with **Cloudflare WARP**, **Double-Hop** routing, **Bring-Your-Own-Server (BYOS)** support, and a standalone pure-Rust **DNS Shield**—all wrapped in a monochrome Obsidian & Studio White Liquid-Glass interface.

---

## Key Capabilities

- **Verified, Ed25519-Signed Node Directory**
  - Automated pipeline ingests 21+ public feeds, runs real `sing-box` tunnel verification (`204` + exit-IP trace), GeoIP-buckets nodes by city, scores uptime/latency/jitter, and signs every manifest with **Ed25519**.
- **Multi-Mode VPN Tunneling (`sing-box` / `libbox`)**
  - **Cloudflare WARP:** Automatic X25519 WireGuard + ECDSA P-256 enrollment with endpoint failover.
  - **Fastest Race:** 12-worker live Rust latency & jitter racer to pick the best exit automatically.
  - **Double-Hop:** Chain WARP as a detour with any exit node for extra privacy.
  - **BYOS Private Vault:** Import `VLESS/Reality`, `Hysteria2`, `TUIC`, `Shadowsocks`, `Trojan`, `WireGuard`, and `MASQUE` via URI, clipboard, or QR code—stored in an encrypted SQLite vault.
- **Standalone Rust DNS Shield (`dns_core`)**
  - Encrypted **DoQ (RFC 9250)**, **DoH**, and **DoT** with 16-shard SWR LRU caching, HaGeZi blocklist filtering, custom Allow/Block overrides, **Gaming Mode**, and a 500-event live query feed.
- **Platform-Native Security**
  - **Android:** Dedicated `:vpn` `VpnService`, Android Keystore AES-256-GCM sealing, per-app split tunneling, Always-On support, and Quick Settings tile.
  - **Windows:** Windows Filtering Platform (WFP) kill switch, crash-safe proxy recovery journal, UAC elevation handoff, and system tray integration.

---

## Architecture

- **UI:** Flutter (Monochrome Liquid-Glass, English & Afghan Dari RTL)
- **Core & DNS Engine:** Rust (`vpn_core`, `dns_core`, `flutter_rust_bridge`, `quinn`, `rustls`, `ed25519-dalek`, `rusqlite`)
- **Tunnel Runtime:** `sing-box` / `libbox`

---

## Support the Project

This project is free and open source, built and maintained independently. If it saves you time or you simply enjoy it, you can support its development with a coffee. Every contribution, big or small, directly funds new features, testing and maintenance.

<p align="center">
  <a href="https://buymeacoffee.com/Lite.Wallpaper">
    <img src="https://img.shields.io/badge/Buy%20Me%20a%20Coffee-Support%20this%20project-FFDD00?style=for-the-badge&logo=buymeacoffee&logoColor=black&labelColor=0b0b0b" alt="Buy Me a Coffee" height="52" />
  </a>
</p>

**Thank you very much to everyone who supports this work, shares it, reports issues or leaves a star. You make it possible.**
