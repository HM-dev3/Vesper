# Release publishing (signed version manifest and Windows binary seal)

Vesper trusts two independent Ed25519 roots:

- `keys/manifest_signing_key.hex` signs the node directory (`manifest.json` / `manifest.sig`).
- `keys/version_signing_key.hex` signs the release manifest (`version.json` / `version.sig`) and the Windows binary seal (`integrity.json` / `integrity.sig`).

The private seeds are gitignored and must be backed up offline. Only the derived public keys are embedded in the app (`rust_core/src/integrity_registry.rs`).

## Publish a new version manifest (one command)

```powershell
pwsh app/tool/sign_version_manifest.ps1 `
  -Version 1.1.3 -LatestBuild 5 `
  -AndroidUrl https://github.com/HM-dev3/Vesper/releases/download/v1.1.3/vesper-v1.1.3-arm64-v8a.apk `
  -WindowsUrl https://github.com/HM-dev3/Vesper/releases/download/v1.1.3/Vesper-Setup-1.1.3-x64.exe `
  -NotesEn "Security and performance update." `
  -NotesFaAf "به‌روزرسانی امنیتی و عملکردی."
```

The helper writes `release_utc = now (UTC)` and `deadline_utc = now + 7 days (UTC)`, emits `public/vesper/version.json` plus `public/vesper/version.sig`, and verifies the signature against the embedded public key before exiting.

## Manifest contract

```json
{
  "latest_version": "1.1.3",
  "latest_build": 5,
  "release_utc": "2026-12-02T18:00:00Z",
  "deadline_utc": "2026-12-09T18:00:00Z",
  "release_page_url": "https://github.com/HM-dev3/Vesper/releases/latest",
  "android_download_url": "https://github.com/HM-dev3/Vesper/releases/download/v1.1.3/vesper-v1.1.3-arm64-v8a.apk",
  "windows_download_url": "https://github.com/HM-dev3/Vesper/releases/download/v1.1.3/Vesper-Setup-1.1.3-x64.exe",
  "notes_en": "…",
  "notes_fa_af": "…"
}
```

- `version.sig` is a detached Ed25519 signature (base64) over the exact bytes of `version.json`. Any edit invalidates it.
- Grace is strictly **7 days** from `release_utc`. A `deadline_utc` earlier than that is honored for emergency fixes; a later value is clamped back to `release_utc + 7 days`.
- Time trust anchors are the HTTP `Date` header plus the native monotonic clock and boot identity (`CLOCK_BOOTTIME` + `/proc/sys/kernel/random/boot_id` on Android, `GetTickCount64` + boot epoch on Windows). Offline evaluation fails closed after 24 hours, after a reboot while offline, or if anchors are missing.
- Once the effective deadline passes for an outdated build, `rust_core` refuses to compile VPN configs or start DNS/Gaming engines (`ERR_UPDATE_REQUIRED`). A tampered manifest, APK certificate, or Windows seal yields `ERR_INTEGRITY_FAILED`.

## Android versionCode contract

Android reports `versionCode` as `PackageInfo.buildNumber`, and the update gate compares it with `latest_build` when the installed version equals `latest_version`. Every APK asset on a release must therefore carry the **same** `versionCode` (`build × 10000`), never Flutter's per-ABI offsets:

- `app/android/app/build.gradle.kts` sets `versionCode = flutter.versionCode * 10000` (build 4 → 40000).
- `app/android/gradle.properties` sets `force-version-code-ignoring-abi=true` so `--split-per-abi` outputs skip the +1000 (armeabi-v7a) / +2000 (arm64-v8a) / +4000 (x86_64) offsets Flutter normally applies.

Why: Flutter's ABI offsets are Play-Store bookkeeping. On GitHub releases they make the universal APK (`versionCode = build`, e.g. 4) look older than every split APK (`build + 1000…4000`, e.g. v1.1.1 arm64-v8a = 2003), so a user who previously installed a split APK and now downloads the universal APK hits `INSTALL_FAILED_VERSION_DOWNGRADE` ("App not installed"). Scaling by 10000 keeps every release above all previous variants (v1.1.1 max 4003 → v1.1.2 = 40000 → v1.1.3 = 50000) and makes the universal and per-ABI APKs interchangeable.

## Hosting on hasibm.com

The app fetches `https://hasibm.com/vesper/version.json` and `https://hasibm.com/vesper/version.sig`:

- Upload both files together; never publish one without the other.
- Keep them uncached or revalidated (`public/_headers` contains the rules for Cloudflare Pages).
- The origin is pinned in native code (XOR-obfuscated). Changing hosts requires rebuilding the Rust core and shipping a new release.

Local verification:

```powershell
cargo run -p node_aggregator --bin vesper-sign-release -- verify public/vesper/version.json public/vesper/version.sig
```

## Windows binary integrity seal

After `flutter build windows --release`, from the repository root:

```powershell
cargo run -p node_aggregator --bin vesper-sign-release -- integrity app/build/windows/x64/runner/Release
```

This writes `integrity.json` (SHA-256 of `vesper.exe`, `vpn_core.dll`, `sing-box.exe`, `wintun.dll`, `data/app.so`, plus `vesper-helper.exe` when present) and `integrity.sig` into the release directory. Both files are packaged beside `vesper.exe`; release builds verify the seal before any tunnel, DNS, or Gaming engine starts, and refuse on mismatch, missing files, or an attached debugger.

## Key rotation

1. `cargo run -p node_aggregator --bin vesper-sign-release -- keygen --out-dir keys-new`
2. Back up `keys-new/version_signing_key.hex` offline.
3. Replace the XOR-obfuscated public key in `rust_core/src/integrity_registry.rs` and rebuild both platforms.
4. Re-sign `version.json` with the new key; old builds will fail closed on signature mismatch.
