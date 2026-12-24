#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
VERSION="1.14.11"
ZIP_SHA="8cccfc8e6c8f1fe5c52095f62140b86c0b507a94b94010db4281b7dec7c27405"
EXE_SHA="221a7ecb4e3caa723f77976ed4e085d625f54d776d1425492aeef4a90cb814d6"
DEST="$ROOT/app/tool/vendor/windows-amd64"
mkdir -p "$DEST"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
curl -fsSL --retry 3 -o "$TMP/sing-box.zip" \
  "https://github.com/SagerNet/sing-box/releases/download/v${VERSION}/sing-box-${VERSION}-windows-amd64.zip"
echo "$ZIP_SHA  $TMP/sing-box.zip" | sha256sum -c -
unzip -q "$TMP/sing-box.zip" -d "$TMP/extracted"
EXE="$(find "$TMP/extracted" -name sing-box.exe | head -1)"
echo "$EXE_SHA  $EXE" | sha256sum -c -
cp -f "$EXE" "$DEST/sing-box.exe"
echo "Staged verified engine: $DEST/sing-box.exe"
