#!/usr/bin/env sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
OS=$(uname -s | tr '[:upper:]' '[:lower:]')
ARCH=$(uname -m)
if [ -n "${CLASH_DASH_TARGET:-}" ]; then
  TARGET="$CLASH_DASH_TARGET"
else
  case "$OS:$ARCH" in
    linux:x86_64|linux:amd64) TARGET=linux-amd64 ;;
    linux:aarch64|linux:arm64) TARGET=linux-arm64 ;;
    linux:armv7l|linux:armv7) TARGET=linux-armv7 ;;
    darwin:x86_64|darwin:amd64) TARGET=darwin-amd64 ;;
    darwin:arm64) TARGET=darwin-arm64 ;;
    mingw*:x86_64|msys*:x86_64|cygwin*:x86_64) TARGET=windows-amd64 ;;
    *) echo "unsupported platform: $OS $ARCH" >&2; exit 1 ;;
  esac
fi

case "$TARGET" in
  linux-amd64) RUST_TARGET=x86_64-unknown-linux-gnu ;;
  linux-arm64) RUST_TARGET=aarch64-unknown-linux-gnu ;;
  linux-armv7) RUST_TARGET=armv7-unknown-linux-gnueabihf ;;
  darwin-amd64) RUST_TARGET=x86_64-apple-darwin ;;
  darwin-arm64) RUST_TARGET=aarch64-apple-darwin ;;
  windows-amd64) RUST_TARGET=x86_64-pc-windows-gnu ;;
  *) echo "unsupported target: $TARGET" >&2; exit 1 ;;
esac

case "$OS:$ARCH" in
  linux:x86_64|linux:amd64) HOST_TARGET=linux-amd64 ;;
  linux:aarch64|linux:arm64) HOST_TARGET=linux-arm64 ;;
  linux:armv7l|linux:armv7) HOST_TARGET=linux-armv7 ;;
  darwin:x86_64|darwin:amd64) HOST_TARGET=darwin-amd64 ;;
  darwin:arm64) HOST_TARGET=darwin-arm64 ;;
  mingw*:x86_64|msys*:x86_64|cygwin*:x86_64) HOST_TARGET=windows-amd64 ;;
  *) HOST_TARGET=unknown ;;
esac

OUT="${1:-$ROOT/dist/$TARGET}"
mkdir -p "$OUT"
MIHOMO_DEST="$OUT/.mihomo"
MIHOMO_PLATFORM="$TARGET" MIHOMO_VERSION="${MIHOMO_VERSION:-latest}" "$ROOT/scripts/fetch-mihomo.sh" "$MIHOMO_DEST"
if [ "$TARGET" = "$HOST_TARGET" ]; then
  cargo build --release --manifest-path "$ROOT/Cargo.toml" -p clash-dash
  BINARY="$ROOT/target/release/clash-dash"
else
  rustup target add "$RUST_TARGET"
  cargo build --release --target "$RUST_TARGET" --manifest-path "$ROOT/Cargo.toml" -p clash-dash
  BINARY="$ROOT/target/$RUST_TARGET/release/clash-dash"
fi
if [ "$TARGET" = windows-amd64 ]; then
  install -m 0755 "${BINARY}.exe" "$OUT/clash-dash.exe"
else
  install -m 0755 "$BINARY" "$OUT/clash-dash"
fi
if [ "$TARGET" = windows-amd64 ]; then
  mv "$MIHOMO_DEST/mihomo.exe" "$OUT/mihomo.exe"
else
  mv "$MIHOMO_DEST/mihomo" "$OUT/mihomo"
fi
rmdir "$MIHOMO_DEST"
if [ "$TARGET" = windows-amd64 ]; then
  tar -czf "$OUT.tar.gz" -C "$OUT" clash-dash.exe mihomo.exe
else
  tar -czf "$OUT.tar.gz" -C "$OUT" clash-dash mihomo
fi
if command -v sha256sum >/dev/null 2>&1; then
  sha256sum "$OUT.tar.gz" > "$OUT.tar.gz.sha256"
else
  shasum -a 256 "$OUT.tar.gz" > "$OUT.tar.gz.sha256"
fi
printf 'created %s.tar.gz\n' "$OUT"
