#!/usr/bin/env bash
# Run the packaged VS Code extension in a real VS Code (Linux, virtual display)
# and check its findings against every demo's committed report.json.
#
#   tools/vscode-e2e.sh path/to/savant-verify.vsix [shots-dir]
#
# With a shots dir, it also saves screenshots and a screen recording.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VSIX="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
SHOTS="${2:-}"

docker image inspect savant-verify-e2e >/dev/null 2>&1 \
  || docker build -q -t savant-verify-e2e -f "$ROOT/tools/Dockerfile.e2e" "$ROOT/tools" >/dev/null

args=(-v "$ROOT":/work:ro -v "$VSIX":/in/ext.vsix:ro -v savant-verify-e2e-cache:/cache)
if [ -n "$SHOTS" ]; then
  mkdir -p "$SHOTS"
  args+=(-v "$(cd "$SHOTS" && pwd)":/shots -e SHOT_DIR=/shots)
fi

exec docker run --rm --shm-size=1g "${args[@]}" savant-verify-e2e bash -c '
  set -euo pipefail
  unzip -q /in/ext.vsix -d /tmp/vsix
  mkdir -p /cache/e2e && cp /work/vscode/test/{package.json,run.js,suite.js} /cache/e2e/
  cd /cache/e2e && npm install --silent --no-audit --no-fund >/dev/null
  Xvfb :99 -screen 0 1920x1080x24 -nolisten tcp >/dev/null 2>&1 &
  export DISPLAY=:99
  sleep 1
  EXT_DIR=/tmp/vsix/extension WORKSPACE=/work node run.js 2>&1 \
    | grep -vE "^\[(main|renderer)|Gtk-|dbus|libva|Fontconfig|ERROR:.*(gpu|viz|bus)|^$|Xlib|update#"
'
