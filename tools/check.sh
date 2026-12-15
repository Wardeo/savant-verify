#!/usr/bin/env bash
# Format, lint and test the workspace. Each step reports PASS, FAIL or NOT-RUN;
# a NOT-RUN step is never counted as a pass.
#
#   tools/check.sh          run inside a container or CI (needs cargo)
#   tools/check.sh docker   run the same thing in a throwaway rust container
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

if [ "${1:-}" = "docker" ]; then
  exec docker run --rm \
    -v "$ROOT":/work -w /work \
    -v savant-verify-cargo:/usr/local/cargo/registry \
    -v savant-verify-target:/work/target \
    rust:1.91-bookworm bash -c 'rustup component add rustfmt clippy >/dev/null 2>&1; tools/check.sh'
fi

cd "$ROOT"
declare -a RESULTS
step() {
  local name="$1"; shift
  echo "::: $name: $*"
  if "$@"; then RESULTS+=("PASS     $name"); else RESULTS+=("FAIL     $name"); fi
}

step fmt     cargo fmt --all -- --check
step clippy  cargo clippy --workspace --all-targets --locked -- -D warnings
step test    cargo test --workspace --locked
if rustup target list --installed 2>/dev/null | grep -q wasm32-unknown-unknown; then
  step wasm  cargo build -p savant-verify-core -p savant-verify-web --target wasm32-unknown-unknown --locked
else
  RESULTS+=("NOT-RUN  wasm (wasm32-unknown-unknown target not installed)")
fi

echo
echo "=== summary ==="
printf '%s\n' "${RESULTS[@]}"
for r in "${RESULTS[@]}"; do case "$r" in PASS*) ;; *) exit 1 ;; esac; done
