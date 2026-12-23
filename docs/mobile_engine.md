# Mobile engine status

## Android

The Android tunnel is implemented and phone-verified in
[`android_engine.md`](android_engine.md). It uses a source-built
`libbox.aar` v1.14.4 and the system TUN stack, a dedicated `:vpn` foreground
service, sealed plans, Always-On network-gated restore, Android Keystore secrets
and BYOS vault, DoH DNS, an ad-block SRS, hardware-proven per-app exclusions,
real exit/leak verification, screen-off telemetry pause, a QR importer, a
notification and a Quick Settings tile. The final APK is R8-shrunk and
release-signed. DNS Shield adds a pure-Rust split-route engine with DoQ/DoH/DoT
upstreams, a bundled 76,708-domain filter, SWR cache, racer and live query feed;
fresh DNS mode measured 47,023 KB PSS with libbox absent, while WARP VPN mode
measured 97,648 KB with the gvisor-capable libbox loaded.

Build:

```bash
bash app/tool/build_libbox_android.sh
pwsh app/tool/create_release_keystore.ps1
cd app
flutter build apk --release --target-platform android-arm64
adb install -r ../dist/Vesper-1.0.0-android-arm64.apk
```

Final Phase 5D APK: 34,742,633 bytes, SHA-256
`d5def95885a40cdc45c5c2c90cae1d9a8ef3c26f78faf1ee162ecf3f44d54858`.

The AAR is gitignored; its SHA-256 provenance is committed at
`app/android/app/libs/libbox.aar.sha256`.

## macOS

macOS remains a genuine platform gap, not a stubbed implementation:

- sing-box v1.14.4 does not publish a ready-made `Libbox.xcframework`;
- a Network Extension requires a paid Apple Developer account and an approved
  `packet-tunnel-provider` provisioning profile;
- the Xcode project, Network Extension target, App Group IPC and packet tunnel
  provider must be built on macOS.

See [`macos_signing.md`](macos_signing.md) for the exact Xcode, entitlement,
App Group and notarization steps.
