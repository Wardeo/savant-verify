#!/usr/bin/env bash
# Replay every committed demo run with no API key and no network, and check
# that the result matches the committed report byte for byte.
#
# A replay exiting 1 is expected (the demos contain CONTRADICTED and NOT RUN
# items by design). Exit 2 means an incomplete run, which fails this check.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
cargo build --release -p savant-verify --locked -q || exit 1
BIN=target/release/savant-verify
status=0
for m in transcript story drift drift-max absence; do
  run="demo/$m/run"
  if [ ! -f "$run/bundle.json" ]; then
    echo "NOT-RUN  $m (no recorded run at $run)"; status=1; continue
  fi
  tmp="$(mktemp)"
  "$BIN" replay "$run" --json "$tmp" >/dev/null
  code=$?
  if [ "$code" -eq 2 ]; then
    echo "FAIL     $m replay is INCOMPLETE (exit 2)"; status=1
  elif ! cmp -s "$tmp" "demo/$m/report.json"; then
    echo "FAIL     $m replay differs from demo/$m/report.json"; status=1
  else
    echo "PASS     $m replay matches committed report (exit $code)"
  fi
  rm -f "$tmp"
done
exit $status
