#!/usr/bin/env sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
OS=$(uname -s | tr '[:upper:]' '[:lower:]')
ARCH=$(uname -m)
case "$OS:$ARCH" in
  linux:x86_64|linux:amd64) TARGET=linux-amd64 ;;
  linux:aarch64|linux:arm64) TARGET=linux-arm64 ;;
  darwin:x86_64|darwin:amd64) TARGET=darwin-amd64 ;;
  darwin:arm64) TARGET=darwin-arm64 ;;
  *) echo "unsupported platform: $OS $ARCH" >&2; exit 1 ;;
esac

OUT="${1:-$ROOT/dist/$TARGET}"
mkdir -p "$OUT"
MIHOMO_DEST="$OUT/.mihomo"
MIHOMO_VERSION="${MIHOMO_VERSION:-latest}" "$ROOT/scripts/fetch-mihomo.sh" "$MIHOMO_DEST"
cargo build --release --manifest-path "$ROOT/Cargo.toml" -p clash-dash
install -m 0755 "$ROOT/target/release/clash-dash" "$OUT/clash-dash"
mv "$MIHOMO_DEST/mihomo" "$OUT/mihomo"
rmdir "$MIHOMO_DEST"
tar -czf "$OUT.tar.gz" -C "$OUT" clash-dash mihomo
sha256sum "$OUT.tar.gz" > "$OUT.tar.gz.sha256"
printf 'created %s.tar.gz\n' "$OUT"
