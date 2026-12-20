#!/usr/bin/env bash
set -euo pipefail

VERSION="${MIHOMO_VERSION:-latest}"
DESTINATION="${1:-resources/mihomo}"
mkdir -p "$DESTINATION"

if [[ -n "${MIHOMO_PLATFORM:-}" ]]; then
  PLATFORM="$MIHOMO_PLATFORM"
else
  case "$(uname -s):$(uname -m)" in
    Linux:aarch64|Linux:arm64) PLATFORM=linux-arm64 ;;
    Linux:armv7l|Linux:armv7) PLATFORM=linux-armv7 ;;
    Linux:x86_64|Linux:amd64) PLATFORM=linux-amd64 ;;
    Darwin:arm64) PLATFORM=darwin-arm64 ;;
    Darwin:x86_64) PLATFORM=darwin-amd64 ;;
    MINGW*:x86_64|MSYS*:x86_64|CYGWIN*:x86_64) PLATFORM=windows-amd64 ;;
    *) echo "unsupported platform: $(uname -s) $(uname -m)" >&2; exit 1 ;;
  esac
fi

if [[ "$VERSION" == latest ]]; then
  VERSION="$(curl -fsSL https://api.github.com/repos/MetaCubeX/mihomo/releases/latest | python3 -c 'import json,sys; print(json.load(sys.stdin)["tag_name"])')"
fi

case "$PLATFORM" in
  windows-*) EXT=zip ;;
  *) EXT=gz ;;
esac
ASSET="mihomo-${PLATFORM}-${VERSION}.${EXT}"
URL="https://github.com/MetaCubeX/mihomo/releases/download/${VERSION}/${ASSET}"
TEMP="$(mktemp)"
trap 'rm -f "$TEMP"' EXIT
curl -fL --retry 3 "$URL" -o "$TEMP"
if [ "$EXT" = zip ]; then
  unzip -p "$TEMP" mihomo.exe > "$DESTINATION/mihomo.exe"
  chmod 0755 "$DESTINATION/mihomo.exe"
else
  gzip -dc "$TEMP" > "$DESTINATION/mihomo"
  chmod 0755 "$DESTINATION/mihomo"
fi
printf 'fetched Mihomo %s for %s at %s\n' "$VERSION" "$PLATFORM" "$DESTINATION/mihomo"
