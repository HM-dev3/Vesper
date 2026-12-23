# Vesper — Flutter application

Android, Windows and macOS client for the signed Vesper directory.

```bash
flutter pub get
flutter analyze
flutter test
flutter run -d windows --dart-define=MANIFEST_URL=https://<your-pages>/manifest.json
```

Native Rust core (no Flutter plugins required):

- Windows: `windows/runner/CMakeLists.txt` POST_BUILD compiles `vpn_core` and stages `vpn_core.dll` beside the runner; `windows/build_rust.cmake`.
- macOS: the `Build vpn_core (Rust)` Xcode phase runs `tool/build_rust_macos.sh` (supports `MACOS_UNIVERSAL=1`).
- Android: `android/app/build.gradle.kts` runs `cargo ndk` into `jniLibs`. Requires `cargo install cargo-ndk`, the three Android Rust targets and an NDK.

Design system: `lib/theme/`; screens: `lib/features/`; FRB bindings: `lib/src/rust/`
(regenerate with `flutter_rust_bridge_codegen generate --config-file ../flutter_rust_bridge.yaml`).
Windows tunnel enforcement is live: WARP WireGuard, Global Location, Double-Hop,
WinINet proxy save/restore, crash recovery and foreground Clash telemetry.
Android is phone-verified with a real libbox VpnService plus the pure-Rust DNS
Shield split-route engine (`dns_core`), sealed Always-On plans, BYOS vault and
DNS query feed. Windows TUN/UAC, system tray and the macOS Network Extension are
not delivered; see `../docs/android_engine.md`, `../docs/mobile_engine.md` and
`../docs/macos_signing.md`. Windows kill-switch/TUN policies remain stored-only.

Full contract and deployment guide: `../README.md` and `../docs/architecture.md`.
