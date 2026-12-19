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
  mingw*:x86_64|msys*:x86_64|cygwin*:x86_64) TARGET=windows-amd64 ;;
  *) echo "unsupported platform: $OS $ARCH" >&2; exit 1 ;;
esac

OUT="${1:-$ROOT/dist/$TARGET}"
mkdir -p "$OUT"
MIHOMO_DEST="$OUT/.mihomo"
MIHOMO_VERSION="${MIHOMO_VERSION:-latest}" "$ROOT/scripts/fetch-mihomo.sh" "$MIHOMO_DEST"
cargo build --release --manifest-path "$ROOT/Cargo.toml" -p clash-dash
if [ "$TARGET" = windows-amd64 ]; then
  install -m 0755 "$ROOT/target/release/clash-dash.exe" "$OUT/clash-dash.exe"
else
  install -m 0755 "$ROOT/target/release/clash-dash" "$OUT/clash-dash"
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
