#!/usr/bin/env bash
# Build the Rust kyu core as a static library for the Xcode platform that is
# currently building and copy it to ios/Libs/<platform>/libkyulang.a.
#
# Used by the "Build Rust core" build phase of KyuDoom.xcodeproj, and can be
# run by hand from a Mac (from the repository root):
#   bash ios/build_rust.sh                         # simulator (arm64 + x86_64)
#   PLATFORM_NAME=iphoneos bash ios/build_rust.sh  # device (arm64)
set -euo pipefail

if [ -z "${SRCROOT:-}" ]; then
  SRCROOT="$(cd "$(dirname "$0")" && pwd)"
fi
ROOT="$(cd "$SRCROOT/.." && pwd)"
cd "$ROOT"

# Prefer the rustup proxies: rustup-init installs them into ~/.cargo/bin and
# Homebrew's rustup keeps them in opt/rustup/bin. Plain /usr/local/bin may hold
# a non-rustup Homebrew `rust` without the iOS std crates, so keep it last.
export PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:/usr/local/opt/rustup/bin:$PATH"
export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin"
# The Xcode project links against ios/Libs/<platform>/libkyulang.a, so keep
# cargo's output inside this repository even if the user set CARGO_TARGET_DIR.
export CARGO_TARGET_DIR="$ROOT/target"

if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo not found. Install Rust (https://rustup.rs) and run:" >&2
  echo "  rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios" >&2
  exit 1
fi

PLATFORM="${PLATFORM_NAME:-iphonesimulator}"

case "$PLATFORM" in
  iphoneos)
    TARGETS=("aarch64-apple-ios")
    ;;
  iphonesimulator)
    TARGETS=("aarch64-apple-ios-sim" "x86_64-apple-ios")
    ;;
  *)
    echo "error: unsupported platform '$PLATFORM'" >&2
    exit 1
    ;;
esac

for TARGET in "${TARGETS[@]}"; do
  if ! rustup target list --installed 2>/dev/null | grep -qx "$TARGET"; then
    echo "error: Rust target $TARGET is not installed. Run:" >&2
    echo "  rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios" >&2
    exit 1
  fi
  echo "note: building kyu for $TARGET (release)"
  cargo build --lib --release --no-default-features --features mobile --target "$TARGET"
done

OUT_DIR="$ROOT/ios/Libs/$PLATFORM"
mkdir -p "$OUT_DIR"
OUT="$OUT_DIR/libkyulang.a"

if [ "${#TARGETS[@]}" -eq 1 ]; then
  cp "${ROOT}/target/${TARGETS[0]}/release/libkyulang.a" "$OUT"
else
  INPUTS=()
  for TARGET in "${TARGETS[@]}"; do
    INPUTS+=("${ROOT}/target/${TARGET}/release/libkyulang.a")
  done
  lipo -create "${INPUTS[@]}" -output "$OUT"
fi

echo "note: wrote $OUT"
