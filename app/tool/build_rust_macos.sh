#!/usr/bin/env bash
# Builds the Rust core for the current macOS build configuration and stages the
# dylib inside Contents/Frameworks of the app bundle. Invoked by the
# "Build vpn_core (Rust)" Xcode shell phase.
set -euo pipefail

if [[ -z "${SRCROOT:-}" || -z "${BUILT_PRODUCTS_DIR:-}" || -z "${FRAMEWORKS_FOLDER_PATH:-}" ]]; then
  echo "error: build_rust_macos.sh must run inside an Xcode build phase" >&2
  exit 1
fi

APP_ROOT="$(cd "$SRCROOT/.." && pwd)"
CRATE_DIR="$(cd "$APP_ROOT/../rust_core" && pwd)"
TARGET_DIR="$(cd "$APP_ROOT/.." && pwd)/target"

CARGO_BIN="${CARGO:-}"
if [[ -z "$CARGO_BIN" ]]; then
  CARGO_BIN="$(command -v cargo || true)"
fi
if [[ -z "$CARGO_BIN" ]]; then
  for candidate in "$HOME/.cargo/bin/cargo" "/opt/homebrew/bin/cargo" "/usr/local/bin/cargo"; do
    if [[ -x "$candidate" ]]; then
      CARGO_BIN="$candidate"
      break
    fi
  done
fi
if [[ -z "$CARGO_BIN" ]]; then
  echo "error: cargo not found; install Rust with rustup" >&2
  exit 1
fi

CONFIGURATION="${CONFIGURATION:-Debug}"
if [[ "$CONFIGURATION" == "Debug" ]]; then
  PROFILE="debug"
  CARGO_ARGS=()
else
  PROFILE="release"
  CARGO_ARGS=(--release)
fi

build_for() {
  local triple="$1"
  if [[ -n "$triple" ]]; then
    "$CARGO_BIN" build \
      --manifest-path "$CRATE_DIR/Cargo.toml" \
      --package vpn_core \
      --features ffi \
      "${CARGO_ARGS[@]}" \
      --target "$triple" \
      --target-dir "$TARGET_DIR"
  else
    "$CARGO_BIN" build \
      --manifest-path "$CRATE_DIR/Cargo.toml" \
      --package vpn_core \
      --features ffi \
      "${CARGO_ARGS[@]}" \
      --target-dir "$TARGET_DIR"
  fi
}

DEST_DIR="$BUILT_PRODUCTS_DIR/$FRAMEWORKS_FOLDER_PATH"
mkdir -p "$DEST_DIR"
DEST="$DEST_DIR/libvpn_core.dylib"

if [[ "${MACOS_UNIVERSAL:-0}" == "1" ]]; then
  build_for "aarch64-apple-darwin"
  build_for "x86_64-apple-darwin"
  lipo -create \
    "$TARGET_DIR/aarch64-apple-darwin/$PROFILE/libvpn_core.dylib" \
    "$TARGET_DIR/x86_64-apple-darwin/$PROFILE/libvpn_core.dylib" \
    -output "$DEST"
else
  build_for ""
  cp -f "$TARGET_DIR/$PROFILE/libvpn_core.dylib" "$DEST"
fi

if [[ "${CODE_SIGNING_ALLOWED:-YES}" != "NO" && -n "${EXPANDED_CODE_SIGN_IDENTITY:-}" ]]; then
  /usr/bin/codesign --force --sign "${EXPANDED_CODE_SIGN_IDENTITY}" "$DEST" || true
fi

echo "vpn_core staged at $DEST"
