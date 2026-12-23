# macOS Network Extension signing and App Group setup

> Status: architecture and signing requirements only. The Network Extension
> target is not part of this build because `Libbox.xcframework` is not published
> upstream and the host is Windows. No unsigned or mock extension is shipped.

## Prerequisites

- macOS + Xcode 16+, Apple Developer Program membership.
- A built `Libbox.xcframework` from sing-box v1.14.4 source (gomobile).
- Two bundle identifiers, for example:
  - Host: `com.vesper.vpn`
  - Extension: `com.vesper.vpn.tunnel`
- One App Group: `group.com.vesper.vpn.shared`.

## Capabilities and entitlements

Host app (`Runner.entitlements`):

```xml
<key>com.apple.security.app-sandbox</key><true/>
<key>com.apple.security.application-groups</key>
<array><string>group.com.vesper.vpn.shared</string></array>
<key>com.apple.security.network.client</key><true/>
```

Tunnel extension (`VesperTunnel.entitlements`):

```xml
<key>com.apple.security.app-sandbox</key><true/>
<key>com.apple.security.application-groups</key>
<array><string>group.com.vesper.vpn.shared</string></array>
<key>com.apple.developer.networking.networkextension</key>
<array><string>packet-tunnel-provider</string></array>
<key>com.apple.security.network.client</key><true/>
```

- Enable **Network Extensions** capability for both targets and select
  `Packet Tunnel`.
- Enable **App Groups** for both targets and register the same group in the
  Apple developer portal.
- Create separate provisioning profiles; the extension cannot reuse the host
  profile.
- Add the extension as an embedded app extension with "Embed & Sign".

## Info.plist keys for the extension

```xml
<key>NSExtension</key>
<dict>
  <key>NSExtensionPointIdentifier</key>
  <string>com.apple.networkextension.packet-tunnel</string>
  <key>NSExtensionPrincipalClass</key>
  <string>$(PRODUCT_MODULE_NAME).VesperTunnelProvider</string>
</dict>
```

## Runtime architecture

- The host uses `NETunnelProviderManager` to save/load the configuration and
  calls `startVPNTunnel()`.
- `VesperTunnelProvider` calls into Libbox with the utun file descriptor
  (`NEPacketTunnelFlow`/`NEPacketTunnelProvider.packetFlow`) and the signed
  sing-box JSON produced by `vpn_core`'s config compiler.
- Host and extension exchange commands and telemetry via App Group files or a
  mach service; never place WARP private keys in shared plaintext. Use Keychain
  access groups with the same team identifier.
- The extension owns exit verification and telemetry; the host only renders
  values received over IPC.

## Signing and notarization

```bash
codesign --force --options runtime --timestamp \
  --sign "Developer ID Application: <Team Name> (<TEAMID>)" \
  "Vesper.app/Contents/PlugIns/VesperTunnel.appex"
codesign --force --options runtime --timestamp \
  --sign "Developer ID Application: <Team Name> (<TEAMID>)" "Vesper.app"
xcrun notarytool submit Vesper.zip --keychain-profile vesper-notary --wait
xcrun stapler staple "Vesper.app"
```

The host and extension must share the same team, and the embedded extension must
be signed before the host app.

## Unsandboxed developer fallback

For local-only development (not distribution), a CLI `sing-box` TUN process can
be run by root and controlled by the app. This bypasses the Network Extension
sandbox and is not suitable for shipping; signing the CLI engine and adding a
privileged helper are required.
