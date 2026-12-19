#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="${VERSION:-$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$ROOT_DIR/Cargo.toml" | head -1)}"
ARCH="$(uname -m)"
OUT_DIR="${1:-$ROOT_DIR/dist/clash-dash-linux-$ARCH}"
mkdir -p "$OUT_DIR"

"$ROOT_DIR/scripts/fetch-mihomo.sh" "$OUT_DIR"
cargo build --release --manifest-path "$ROOT_DIR/Cargo.toml" -p clash-dash
install -m 0755 "$ROOT_DIR/target/release/clash-dash" "$OUT_DIR/clash-dash"
install -Dm0644 "$ROOT_DIR/LICENSE" "$OUT_DIR/LICENSE" 2>/dev/null || true
cat > "$OUT_DIR/README.txt" <<TXT
Clash Dash ${VERSION}

This package contains the Clash Dash TUI and the Mihomo core.
Run ./clash-dash after installing a configuration at ~/.config/clash-dash/config.yaml.
Mihomo is distributed as a separate process under GPL-3.0.
Mihomo source and license: https://github.com/MetaCubeX/mihomo
TXT
printf 'package created at %s\n' "$OUT_DIR"
