#!/usr/bin/env bash
# Build everything this Mac can build, all at once.
#
# Cargo takes a lock on a target directory, so parallel builds that share
# ./target serialize. Each concurrent build below gets its own target dir
# (target/parallel/<name>); after the builds finish the universal client app
# and server binaries are assembled into the paths local-macos-sync.sh expects.
#
# Usage: target/local-build-all.sh [--no-android]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

BUILD_ANDROID=1
for arg in "$@"; do
  case "$arg" in
    --no-android) BUILD_ANDROID=0 ;;
    *) echo "unknown argument: $arg" >&2; exit 2 ;;
  esac
done

JOBS="${CARGO_BUILD_JOBS:-8}"
STAMP="$(date +%Y%m%d-%H%M%S)"
LOGDIR="$ROOT/target/build-logs/par-$STAMP"
mkdir -p "$LOGDIR"
cd "$ROOT"

echo "== Frontend build =="
START=$(date +%s)
if ! ( cd "$ROOT/apps/client" && npm run build ) > "$LOGDIR/frontend.log" 2>&1; then
  echo "frontend build failed; see $LOGDIR/frontend.log" >&2
  tail -20 "$LOGDIR/frontend.log" >&2
  exit 1
fi
echo "frontend done in $(( $(date +%s) - START ))s"
echo "== Launching parallel builds (CARGO_BUILD_JOBS=$JOBS each) =="

PIDS=()
NAMES=()

start_bg() {
  local name="$1"; shift
  "$@" > "$LOGDIR/$name.log" 2>&1 &
  PIDS+=("$!")
  NAMES+=("$name")
}

client_build() {
  local triple="$1" label="$2"
  cd "$ROOT/apps/client"
  exec env CI=true \
    CARGO_TARGET_DIR="$ROOT/target/parallel/client-$label" \
    CARGO_BUILD_JOBS="$JOBS" \
    npx tauri build --target "$triple" --bundles app \
      --config '{"build":{"beforeBuildCommand":""}}'
}

server_build() {
  local triple="$1" label="$2"
  exec env \
    CARGO_TARGET_DIR="$ROOT/target/parallel/server-$label" \
    CARGO_BUILD_JOBS="$JOBS" \
    cargo build --release --target "$triple" -p streamdeck-server-app -p streamdeck-server
}

android_build() {
  cd "$ROOT/apps/client"
  exec env CARGO_BUILD_JOBS="$JOBS" \
    npx tauri android build --apk --target aarch64 \
      --config '{"build":{"beforeBuildCommand":""}}'
}

LAUNCH=$START
start_bg "client-aarch64" client_build aarch64-apple-darwin aarch64
start_bg "client-x86_64" client_build x86_64-apple-darwin x86_64
start_bg "server-aarch64" server_build aarch64-apple-darwin aarch64
start_bg "server-x86_64" server_build x86_64-apple-darwin x86_64
if [[ "$BUILD_ANDROID" == 1 ]]; then
  start_bg "android" android_build
fi

FAILED=0
for i in "${!PIDS[@]}"; do
  if ! wait "${PIDS[$i]}"; then
    echo "FAILED: ${NAMES[$i]} (see $LOGDIR/${NAMES[$i]}.log)" >&2
    FAILED=1
  fi
done
END=$(date +%s)
echo "== Parallel build wall time: $((END-LAUNCH))s (logs: $LOGDIR) =="
if [[ "$FAILED" != 0 ]]; then
  exit 1
fi

echo "== Combining universal client app =="
CLIENT_ARM_APP="$ROOT/target/parallel/client-aarch64/aarch64-apple-darwin/release/bundle/macos/StreamDeck.app"
CLIENT_X64_APP="$ROOT/target/parallel/client-x86_64/x86_64-apple-darwin/release/bundle/macos/StreamDeck.app"
UNIV_APP="$ROOT/target/universal-apple-darwin/release/bundle/macos/StreamDeck.app"
rm -rf "$UNIV_APP"
mkdir -p "$(dirname "$UNIV_APP")"
cp -R "$CLIENT_ARM_APP" "$UNIV_APP"
EXE=$(plutil -extract CFBundleExecutable raw -o - "$UNIV_APP/Contents/Info.plist")
lipo -create \
  "$CLIENT_ARM_APP/Contents/MacOS/$EXE" \
  "$CLIENT_X64_APP/Contents/MacOS/$EXE" \
  -output "$UNIV_APP/Contents/MacOS/$EXE"
chmod +x "$UNIV_APP/Contents/MacOS/$EXE"
echo "client archs: $(lipo -archs "$UNIV_APP/Contents/MacOS/$EXE")"

echo "== Staging server binaries into target/<triple>/release =="
for triple in aarch64-apple-darwin x86_64-apple-darwin; do
  label="${triple%%-*}"
  SRC="$ROOT/target/parallel/server-$label/$triple/release"
  DEST="$ROOT/target/$triple/release"
  mkdir -p "$DEST"
  cp "$SRC/streamdeck-server-app" "$SRC/streamdeck-server" "$DEST/"
  echo "server $triple: $(lipo -archs "$DEST/streamdeck-server-app")"
done

if [[ "$BUILD_ANDROID" == 1 ]]; then
  APK="$ROOT/apps/client/src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release-unsigned.apk"
  ls -lh "$APK" 2>/dev/null || true
fi

echo "== Local build complete in $(( $(date +%s) - START ))s =="
ls -ld "$UNIV_APP"
