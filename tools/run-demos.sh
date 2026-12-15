#!/usr/bin/env bash
# Re-run the recorded demos against Savant (needs SUBQ_API_KEY in the env).
# Runs inside the rust container; nothing compiles or runs on the host.
#
#   tools/run-demos.sh [transcript|story|drift|drift-max ...]   (default: all)
#
# drift and drift-max need scratch/ripgrep (demo/drift/fetch-ripgrep.sh) and
# drift-max also needs scratch/deps (demo/drift/fetch-deps.sh).
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
: "${SUBQ_API_KEY:?SUBQ_API_KEY is not set; no Savant call was made}"
MODES=("$@"); [ ${#MODES[@]} -eq 0 ] && MODES=(transcript story drift drift-max)
REPAIR="${REPAIR_ROUNDS:-1}"

run() {  # run <mode-dir> <workdir-in-container> <savant-verify args...>
  local name="$1" wd="$2"; shift 2
  rm -rf "$ROOT/demo/$name/run"
  docker run --rm -e SUBQ_API_KEY \
    -v "$ROOT":/work -v "$ROOT/scratch/ripgrep":/ripgrep:ro -v "$ROOT/scratch/deps":/deps:ro \
    -v savant-verify-target:/work/target -w "$wd" rust:1.91-bookworm \
    /work/target/release/savant-verify "$@" --repair-rounds "$REPAIR" \
      --save-run "/work/demo/$name/run" --out "/work/demo/$name/report.md" --json "/work/demo/$name/report.json" \
    > "$ROOT/scratch/run-$name.log" 2>&1
  echo "$name exit=$?" | tee -a "$ROOT/scratch/run-$name.log"
}

T=demo/transcript/inputs; S=demo/story/inputs
for m in "${MODES[@]}"; do
  case "$m" in
    transcript) run transcript /work transcript --claims $T/session.md --evidence $T/git-log.txt \
                  --evidence $T/pull-requests.json --evidence $T/ci-run-1187.log --evidence $T/ci-run-1102.log & ;;
    story)      run story /work story --dod $S/definition-of-done.md --notes $S/status-notes.md \
                  --evidence $S/pr-42.diff --evidence $S/pull-requests.json --evidence $S/ci-run-1187.log \
                  --evidence $S/bench-throughput.txt & ;;
    drift)      run drift /ripgrep drift --docs README.md --docs GUIDE.md --docs FAQ.md \
                  --code crates --code build.rs --ext rs & ;;
    drift-max)  run drift-max /ripgrep drift --docs README.md --docs GUIDE.md --docs FAQ.md --docs CHANGELOG.md \
                  $(cd "$ROOT/scratch/ripgrep" && for f in crates/*/README.md; do printf -- '--docs %s ' "$f"; done) \
                  --docs /deps/regex/README.md --code crates --code tests --code build.rs \
                  --code /deps/regex/src --code /deps/regex-automata/src --code /deps/regex-syntax/src \
                  --code /deps/walkdir/src --ext rs --max-items 80 & ;;
    *) echo "unknown mode $m" >&2 ;;
  esac
  sleep 2
done
wait
