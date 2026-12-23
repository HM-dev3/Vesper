#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
VERSION="1.14.10"
ZIP_SHA="d7511909646e200c4e37ca518755d9c111d890eb41db7314e88c92c5f8005a77"
EXE_SHA="60b7336156e510111d69ebe58a82d3cef4f96450ee1c4aa65927bd2c4bf4f663"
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
