#!/usr/bin/env sh
set -eu

# Install Clash Dash and the matching Mihomo core from a GitHub Release.
# Usage: curl -fsSL https://raw.githubusercontent.com/winlans/clash-dash/main/install.sh | sh

REPO="${CLASH_DASH_REPO:-winlans/clash-dash}"
VERSION="${CLASH_DASH_VERSION:-latest}"
PREFIX="${CLASH_DASH_PREFIX:-$HOME/.local}"
SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" 2>/dev/null && pwd || true)

fail() { printf 'clash-dash install: %s\n' "$*" >&2; exit 1; }
command -v curl >/dev/null 2>&1 || fail 'curl is required'
command -v tar >/dev/null 2>&1 || fail 'tar is required'
command -v install >/dev/null 2>&1 || fail 'install is required'

OS=$(uname -s | tr '[:upper:]' '[:lower:]')
ARCH=$(uname -m)
case "$OS:$ARCH" in
  linux:x86_64|linux:amd64) TARGET=linux-amd64 ;;
  linux:aarch64|linux:arm64) TARGET=linux-arm64 ;;
  linux:armv7l|linux:armv7) TARGET=linux-armv7 ;;
  darwin:x86_64|darwin:amd64) TARGET=darwin-amd64 ;;
  darwin:arm64) TARGET=darwin-arm64 ;;
  mingw*:x86_64|msys*:x86_64|cygwin*:x86_64) TARGET=windows-amd64 ;;
  *) fail "unsupported platform: $OS $ARCH" ;;
esac

LOCAL_BUILD=0
# When run from a source checkout, build locally and still install the bundled
# Mihomo core. This keeps `sh install.sh` useful without a release server.
if [ -n "$SCRIPT_DIR" ] && [ -f "$SCRIPT_DIR/Cargo.toml" ] && command -v cargo >/dev/null 2>&1; then
  LOCAL_BUILD=1
  "$SCRIPT_DIR/scripts/fetch-mihomo.sh" "$SCRIPT_DIR/.install-mihomo"
  cargo build --release --manifest-path "$SCRIPT_DIR/Cargo.toml" -p clash-dash
fi

if [ "$LOCAL_BUILD" = 0 ]; then
API="https://api.github.com/repos/$REPO/releases"
if [ "$VERSION" = latest ]; then
  VERSION=$(curl -fsSL "$API/latest" | sed -n 's/.*"tag_name": "\([^"]*\)".*/\1/p' | head -1)
fi
[ -n "$VERSION" ] || fail 'could not determine release version'
BASE="https://github.com/$REPO/releases/download/$VERSION"
ASSET="clash-dash-$TARGET.tar.gz"
TMP=$(mktemp -d 2>/dev/null || mktemp -d -t clash-dash)
trap 'rm -rf "$TMP"' EXIT INT TERM
curl -fL --retry 3 "$BASE/$ASSET" -o "$TMP/$ASSET" || fail "release asset not found: $ASSET"

if curl -fLsS "$BASE/checksums.txt" -o "$TMP/checksums.txt"; then
  if command -v sha256sum >/dev/null 2>&1; then
    (cd "$TMP" && grep "  $ASSET$" checksums.txt | sha256sum -c -) || fail 'checksum verification failed'
  elif command -v shasum >/dev/null 2>&1; then
    EXPECTED=$(grep "  $ASSET$" "$TMP/checksums.txt" | awk '{print $1}')
    ACTUAL=$(shasum -a 256 "$TMP/$ASSET" | awk '{print $1}')
    [ "$EXPECTED" = "$ACTUAL" ] || fail 'checksum verification failed'
  fi
fi
fi

mkdir -p "$PREFIX/bin" "$PREFIX/lib/clash-dash" "$HOME/.config/clash-dash" "$HOME/.local/share/clash-dash"
if [ "$LOCAL_BUILD" = 1 ]; then
  if [ "$TARGET" = windows-amd64 ]; then
    install -m 0755 "$SCRIPT_DIR/target/release/clash-dash.exe" "$PREFIX/bin/clash-dash.exe"
    install -m 0755 "$SCRIPT_DIR/.install-mihomo/mihomo.exe" "$PREFIX/lib/clash-dash/mihomo.exe"
  else
    install -m 0755 "$SCRIPT_DIR/target/release/clash-dash" "$PREFIX/bin/clash-dash"
    install -m 0755 "$SCRIPT_DIR/.install-mihomo/mihomo" "$PREFIX/lib/clash-dash/mihomo"
  fi
  rm -rf "$SCRIPT_DIR/.install-mihomo"
else
  tar -xzf "$TMP/$ASSET" -C "$TMP"
  if [ "$TARGET" = windows-amd64 ]; then
    install -m 0755 "$TMP/clash-dash.exe" "$PREFIX/bin/clash-dash.exe"
  else
    install -m 0755 "$TMP/clash-dash" "$PREFIX/bin/clash-dash"
  fi
if [ "$TARGET" = windows-amd64 ]; then
  install -m 0755 "$TMP/mihomo.exe" "$PREFIX/lib/clash-dash/mihomo.exe"
else
  install -m 0755 "$TMP/mihomo" "$PREFIX/lib/clash-dash/mihomo"
fi
fi

if [ ! -f "$HOME/.config/clash-dash/config.yaml" ]; then
  if [ "$TARGET" = windows-amd64 ]; then
    CONTROLLER_LINE='external-controller: 127.0.0.1:9090'
  else
    CONTROLLER_LINE="external-controller-unix: $HOME/.config/clash-dash/mihomo.sock"
  fi
  cat > "$HOME/.config/clash-dash/config.yaml" <<EOF
mixed-port: 7890
mode: rule
allow-lan: false
$CONTROLLER_LINE
log-level: info
EOF
fi

if [ "$OS" = linux ] && command -v systemctl >/dev/null 2>&1 && systemctl --user show-environment >/dev/null 2>&1; then
  mkdir -p "$HOME/.config/systemd/user"
  cat > "$HOME/.config/systemd/user/mihomo.service" <<EOF
[Unit]
Description=Mihomo proxy core for Clash Dash
After=network-online.target
Wants=network-online.target
[Service]
ExecStart=$PREFIX/lib/clash-dash/mihomo -d $HOME/.config/clash-dash -f $HOME/.config/clash-dash/config.yaml
Restart=on-failure
RestartSec=3
[Install]
WantedBy=default.target
EOF
  if command -v script >/dev/null 2>&1; then
    DASH_EXEC="/usr/bin/script -qefc $PREFIX/bin/clash-dash $HOME/.local/share/clash-dash/tui.log"
  else
    DASH_EXEC="$PREFIX/bin/clash-dash"
  fi
  cat > "$HOME/.config/systemd/user/clash-dash.service" <<EOF
[Unit]
Description=Clash Dash TUI
Requires=mihomo.service
After=mihomo.service
[Service]
Environment=CLASH_DASH_CONTROLLER_UNIX=$HOME/.config/clash-dash/mihomo.sock
Environment=CLASH_DASH_DATA_DIR=$HOME/.local/share/clash-dash
ExecStart=$DASH_EXEC
Restart=on-failure
RestartSec=5
[Install]
WantedBy=default.target
EOF
  systemctl --user daemon-reload
  systemctl --user enable --now mihomo.service clash-dash.service
fi

printf 'Clash Dash %s installed for %s\n' "$VERSION" "$TARGET"
printf 'Run: %s\n' "$PREFIX/bin/clash-dash"
