#!/usr/bin/env bash
set -euo pipefail

REMOTE_HOST="${REMOTE_HOST:-raspi}"
REMOTE_DIR="${REMOTE_DIR:-\$HOME/clash-dash}"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

tar --exclude=target --exclude=data --exclude=.git -czf - -C "$ROOT_DIR" . \
  | ssh "$REMOTE_HOST" "mkdir -p $REMOTE_DIR && tar -xzf - -C $REMOTE_DIR"

ssh "$REMOTE_HOST" "bash -lc 'source \"\$HOME/.cargo/env\"; cd $REMOTE_DIR; cargo build --release -p clash-dash; mkdir -p \"\$HOME/.local/bin\"; install -m 0755 target/release/clash-dash \"\$HOME/.local/bin/clash-dash\"'"

ssh "$REMOTE_HOST" "bash -lc 'cd $REMOTE_DIR; scripts/fetch-mihomo.sh \"\$HOME/.local/bin\"'"

ssh "$REMOTE_HOST" "mkdir -p ~/.config/systemd/user ~/.local/share/clash-dash"
scp "$ROOT_DIR/deploy/mihomo.service" "$ROOT_DIR/deploy/clash-dash.service" \
  "$REMOTE_HOST:/tmp/"
ssh "$REMOTE_HOST" "install -m 0644 /tmp/mihomo.service ~/.config/systemd/user/mihomo.service; install -m 0644 /tmp/clash-dash.service ~/.config/systemd/user/clash-dash.service; systemctl --user daemon-reload; systemctl --user enable mihomo.service clash-dash.service; systemctl --user restart mihomo.service; sleep 3; systemctl --user restart clash-dash.service"

echo "deployed clash-dash to $REMOTE_HOST:$REMOTE_DIR"
