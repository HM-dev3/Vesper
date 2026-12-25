#!/usr/bin/env bash
# Stage the pinned, checksum-verified sing-box engine for Linux x86_64.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
VERSION="1.14.10"
ARCHIVE_SHA="735c69efe07748af75f29ab5cb6c75b233980cc8591cb8439b037e2d1d1d00ef"
EXE_SHA="ad30edb02d7341fdadc7ec9d84e4a31206a001c6a6f99347bac3c3d1a18de39a"
DEST="$ROOT/app/tool/vendor/linux-amd64"
mkdir -p "$DEST"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
curl -fsSL --retry 3 -o "$TMP/sing-box.tar.gz" \
  "https://github.com/SagerNet/sing-box/releases/download/v${VERSION}/sing-box-${VERSION}-linux-amd64.tar.gz"
echo "$ARCHIVE_SHA  $TMP/sing-box.tar.gz" | sha256sum -c -
tar -xzf "$TMP/sing-box.tar.gz" -C "$TMP"
EXE="$(find "$TMP" -type f -name sing-box | head -1)"
if [ -z "$EXE" ]; then
  echo "sing-box binary not found in release archive" >&2
  exit 1
fi
echo "$EXE_SHA  $EXE" | sha256sum -c -
cp -f "$EXE" "$DEST/sing-box"
chmod 0755 "$DEST/sing-box"
echo "Staged verified engine: $DEST/sing-box"
"$DEST/sing-box" version | head -2
