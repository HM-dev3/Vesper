#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TOOLS="$ROOT/.tools"
GO_VERSION="1.26.10"
GOMOBILE_VERSION="v0.1.12"
SING_BOX_TAG="v1.14.11"
ANDROID_API="24"
TAGS="with_gvisor,with_quic,with_wireguard,with_utls,with_clash_api,badlinkname,tfogo_checklinkname0"
LDFLAGS="-X github.com/sagernet/sing-box/constant.Version=1.14.11 -X runtime.godebugDefault=multipathtcp=0,tlssha1=1,tlsunsafeekm=1 -s -w -buildid= -checklinkname=0"
OUTPUT="$ROOT/app/android/app/libs/libbox.aar"
SOURCE="$TOOLS/sing-box-src"

case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) HOST_OS=windows ;;
  Darwin) HOST_OS=darwin ;;
  Linux) HOST_OS=linux ;;
  *) echo "unsupported host: $(uname -s)" >&2; exit 1 ;;
esac
case "$(uname -m)" in
  x86_64|amd64) HOST_ARCH=amd64 ;;
  aarch64|arm64) HOST_ARCH=arm64 ;;
  *) echo "unsupported architecture: $(uname -m)" >&2; exit 1 ;;
esac

mkdir -p "$TOOLS/gopath/bin" "$ROOT/app/android/app/libs"
export GOROOT="$TOOLS/go/go"
export GOPATH="$TOOLS/gopath"
export GOBIN="$TOOLS/gopath/bin"
export PATH="$GOROOT/bin:$GOBIN:$PATH"
export GOFLAGS=-mod=mod

if [ ! -x "$GOROOT/bin/go" ] && [ ! -x "$GOROOT/bin/go.exe" ]; then
  ARCHIVE="go${GO_VERSION}.${HOST_OS}-${HOST_ARCH}.zip"
  URL="https://go.dev/dl/${ARCHIVE}"
  echo "Downloading portable Go ${GO_VERSION}"
  curl -fsSL "$URL" -o "$TOOLS/$ARCHIVE"
  EXPECTED="$(curl -fsSL 'https://go.dev/dl/?mode=json&include=all' | python -c "import json,sys; d=json.load(sys.stdin); v=[x for x in d if x['version']=='go${GO_VERSION}'][0]; print([f['sha256'] for f in v['files'] if f['filename']=='${ARCHIVE}'][0])")"
  ACTUAL="$(python -c "import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],'rb').read()).hexdigest())" "$TOOLS/$ARCHIVE")"
  [ "$EXPECTED" = "$ACTUAL" ] || { echo "Go archive checksum mismatch" >&2; exit 1; }
  rm -rf "$TOOLS/go"
  mkdir -p "$TOOLS/go"
  python - "$TOOLS/$ARCHIVE" "$TOOLS/go" <<'PY'
import sys, zipfile
zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])
PY
fi

GO="$GOROOT/bin/go"
[ -x "$GO" ] || GO="$GOROOT/bin/go.exe"
"$GO" version

if ! "$GOBIN/gomobile$([ "$HOST_OS" = windows ] && echo .exe)" version >/dev/null 2>&1; then
  "$GO" install "github.com/sagernet/gomobile/cmd/gomobile@${GOMOBILE_VERSION}"
  "$GO" install "github.com/sagernet/gomobile/cmd/gobind@${GOMOBILE_VERSION}"
fi
GOMOBILE="$GOBIN/gomobile"
[ -x "$GOMOBILE" ] || GOMOBILE="$GOBIN/gomobile.exe"

SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
if [ -z "$SDK" ] && [ -f "$ROOT/app/android/local.properties" ]; then
  SDK="$(sed -n 's/^sdk.dir=//p' "$ROOT/app/android/local.properties" | sed 's#\\\\#/#g; s#\\:#:#g')"
fi
[ -n "$SDK" ] || { echo "ANDROID_HOME/ANDROID_SDK_ROOT is required" >&2; exit 1; }
export ANDROID_HOME="$SDK"

NDK="${ANDROID_NDK_HOME:-}"
if [ -z "$NDK" ]; then
  NDK="$(find "$SDK/ndk" -maxdepth 1 -mindepth 1 -type d 2>/dev/null | sort -V | tail -1)"
fi
[ -n "$NDK" ] && [ -d "$NDK" ] || { echo "Android NDK is required" >&2; exit 1; }
export ANDROID_NDK_HOME="$NDK"

"$GO" version | grep -q "go${GO_VERSION}" || { echo "portable Go ${GO_VERSION} is required" >&2; exit 1; }
"$GOMOBILE" init

if [ ! -d "$SOURCE/.git" ]; then
  git clone --depth 1 --branch "$SING_BOX_TAG" https://github.com/SagerNet/sing-box.git "$SOURCE"
else
  git -C "$SOURCE" fetch --depth 1 origin "refs/tags/$SING_BOX_TAG"
  git -C "$SOURCE" checkout --detach FETCH_HEAD
fi
COMMIT="$(git -C "$SOURCE" rev-parse HEAD)"
PROVENANCE="$OUTPUT.sha256"

REUSABLE=0
if [ -f "$OUTPUT" ] && [ -f "$PROVENANCE" ]; then
  if grep -qx "tags=$TAGS" "$PROVENANCE" && grep -qx "source_commit=$COMMIT" "$PROVENANCE"; then
    REUSABLE=1
  fi
fi
if [ "$REUSABLE" = "1" ] && [ "${FORCE_LIBBOX_BUILD:-0}" != "1" ]; then
  echo "Reusing existing $OUTPUT (set FORCE_LIBBOX_BUILD=1 to rebuild)"
else
  rm -f "$OUTPUT"
  PAGE16_LDFLAGS="$LDFLAGS -extldflags=-Wl,-z,max-page-size=16384"
  bind_abi() {
    local name="$1"
    local target="$2"
    local ld="$3"
    local part="$TOOLS/libbox_${name}.aar"
    rm -f "$part"
    (
      cd "$SOURCE"
      "$GOMOBILE" bind -v -trimpath -buildvcs=false \
        -o "$part" \
        -target "$target" \
        -androidapi "$ANDROID_API" \
        -javapkg=io.vesper \
        -ldflags "$ld" \
        -tags "$TAGS" \
        ./experimental/libbox
    )
  }
  bind_abi "arm64" "android/arm64" "$PAGE16_LDFLAGS"
  bind_abi "arm" "android/arm" "$LDFLAGS"
  bind_abi "amd64" "android/amd64" "$PAGE16_LDFLAGS"
  python "$ROOT/app/tool/merge_libbox_aar.py" "$OUTPUT" "$TOOLS/libbox_arm64.aar" "$TOOLS/libbox_arm.aar" "$TOOLS/libbox_amd64.aar" "$PROVENANCE"
fi

python - "$OUTPUT" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1]) as archive:
    names = archive.namelist()
    assert "jni/arm64-v8a/libgojni.so" in names, names
    assert "jni/armeabi-v7a/libgojni.so" in names, names
    assert "jni/x86_64/libgojni.so" in names, names
    assert "classes.jar" in names, names
PY

HASH="$(python -c "import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],'rb').read()).hexdigest())" "$OUTPUT")"
SIZE="$(python -c "import os,sys; print(os.path.getsize(sys.argv[1]))" "$OUTPUT")"
{
  echo "$HASH  libbox.aar"
  echo "size=$SIZE"
  echo "sing_box=$SING_BOX_TAG"
  echo "source_commit=$COMMIT"
  echo "go=go${GO_VERSION}"
  echo "gomobile=${GOMOBILE_VERSION}"
  echo "target=android/arm64,android/arm,android/amd64"
  echo "android_api=${ANDROID_API}"
  echo "tags=$TAGS"
  echo "built_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
} > "$PROVENANCE"
echo "libbox.aar sha256=$HASH size=$SIZE"
cat "$PROVENANCE"
