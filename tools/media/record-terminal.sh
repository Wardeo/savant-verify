#!/usr/bin/env bash
# Record terminal-scene.sh in an xterm on a virtual display.
#   tools/media/record-terminal.sh OUT_DIR
# Needs scratch/bin/savant-verify (a Linux build) and the savant-verify-e2e image.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT="$(mkdir -p "$1" && cd "$1" && pwd)"
exec docker run --rm -v "$ROOT":/work:ro -v "$OUT":/out savant-verify-e2e bash -c '
  Xvfb :99 -screen 0 1920x1080x24 -nolisten tcp >/dev/null 2>&1 &
  export DISPLAY=:99; sleep 1
  ffmpeg -loglevel error -y -f x11grab -framerate 30 -video_size 1920x1080 -i :99 \
    -c:v libx264 -preset veryfast -pix_fmt yuv420p /out/terminal-forge.mp4 </dev/null &
  rec=$!
  xterm -geometry 158x46+0+0 -fa "DejaVu Sans Mono" -fs 17 -bg "#1e1e1e" -fg "#d4d4d4" \
    -bc -b 24 -T terminal -e bash /work/tools/media/terminal-scene.sh
  kill -INT $rec; wait $rec || true
  ffmpeg -loglevel error -y -ss 18 -i /out/terminal-forge.mp4 -frames:v 1 /out/terminal-forge.png
'
