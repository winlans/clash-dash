#!/usr/bin/env bash
set -euo pipefail

REMOTE_HOST="${REMOTE_HOST:-raspi}"
REMOTE_DIR="${REMOTE_DIR:-\$HOME/clash-dash}"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

BOWEL_CONFIG="${BOWEL_CONFIG:-$HOME/.config/bowel/core/config.yaml}"
BOWEL_PROVIDERS="${BOWEL_PROVIDERS:-$HOME/.config/bowel/providers/index.json}"
TEMP_CONFIG="$(mktemp)"
trap 'rm -f "$TEMP_CONFIG"' EXIT

python3 - "$BOWEL_CONFIG" "$BOWEL_PROVIDERS" "$TEMP_CONFIG" <<'PY'
import json
import pathlib
import re
import sys

config_path, providers_path, output_path = map(pathlib.Path, sys.argv[1:])
config = config_path.read_text()
providers = json.loads(providers_path.read_text())
sources = [item.get("source") for item in providers if item.get("enabled") and item.get("source")]
if not sources:
    raise SystemExit("没有找到启用的 BOWel 订阅 URL")

config = config.replace(
    "/home/winlans/.config/bowel/core/mihomo.sock",
    "/home/raspi/.config/clash-dash/mihomo.sock",
)
updated, count = re.subn(
    r"path: /home/winlans/\.config/bowel/providers/[^\n]+",
    "url: " + sources[0],
    config,
    count=1,
)
if count != 1:
    raise SystemExit("BOWel 配置中没有找到订阅 Provider 路径")
output_path.write_text(updated)
PY

tar --exclude=target --exclude=data --exclude=.git -czf - -C "$ROOT_DIR" . \
  | ssh "$REMOTE_HOST" "mkdir -p $REMOTE_DIR && tar -xzf - -C $REMOTE_DIR"

ssh "$REMOTE_HOST" "bash -lc 'source \"\$HOME/.cargo/env\"; cd $REMOTE_DIR; cargo build --release -p clash-dash; mkdir -p \"\$HOME/.local/bin\"; install -m 0755 target/release/clash-dash \"\$HOME/.local/bin/clash-dash\"'"

ssh "$REMOTE_HOST" "bash -lc 'cd $REMOTE_DIR; scripts/fetch-mihomo.sh \"\$HOME/.local/bin\"'"

ssh "$REMOTE_HOST" "mkdir -p ~/.config/systemd/user ~/.local/share/clash-dash"
scp "$TEMP_CONFIG" "$REMOTE_HOST:/tmp/clash-dash-config.yaml"
ssh "$REMOTE_HOST" "if test -f ~/.config/clash-dash/config.yaml; then cp -a ~/.config/clash-dash/config.yaml ~/.config/clash-dash/config.yaml.backup; fi; install -m 0600 /tmp/clash-dash-config.yaml ~/.config/clash-dash/config.yaml"
scp "$ROOT_DIR/deploy/mihomo.service" "$ROOT_DIR/deploy/clash-dash.service" \
  "$REMOTE_HOST:/tmp/"
ssh "$REMOTE_HOST" "install -m 0644 /tmp/mihomo.service ~/.config/systemd/user/mihomo.service; install -m 0644 /tmp/clash-dash.service ~/.config/systemd/user/clash-dash.service; systemctl --user daemon-reload; systemctl --user enable mihomo.service clash-dash.service; systemctl --user restart mihomo.service; sleep 3; systemctl --user restart clash-dash.service"

echo "deployed clash-dash to $REMOTE_HOST:$REMOTE_DIR"
