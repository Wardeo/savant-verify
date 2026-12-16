Fix the browser app's recorded-demo loader so it never asks the server for a file that is not there. The page, the Pages workflow, the review log (`docs/REVIEW-LOG.md`) and the replay check (`tools/replay-demos.sh`) are attached.

## The problem

`loadDemo()` in `web/app.js` finds a demo's repair rounds by fetching `repair-2.json`, `repair-3.json`, … until one returns 404. The replay it produces is correct, but every demo load leaves a red "404 Not Found" in the browser console, which is the first thing a judge with the developer tools open will see. The round count must **not** be guessed or hard-coded: review row R7 records the silent wrong replay that guessing caused (the page showed round-1 numbers with no error). The fix is a manifest that lists the repair files, written when the site is staged and required by the page.

Each recorded run lives in `demo/<mode>/run/` for the modes `transcript story drift drift-max absence`. Today each holds `bundle.json`, `response.json` and `repair-2.json`; `absence` also has `repair-3.json`. Round 1 is the original audit (`response.json`); saved repair rounds are numbered from 2, as the CLI writes them.

## What to build

1. **New `tools/stage-web.sh [dir]`** (bash, `set -euo pipefail`, default `dir` is `web`, run from any working directory, quote every variable). It stages the site the way GitHub Pages serves it:
   - If `dir` is not `web`, first copy the contents of `web/` into `dir` (creating it), so `tools/stage-web.sh /some/scratch/dir` gives a complete local preview, including `web/pkg/` when it has been built.
   - For each mode `transcript story drift drift-max absence`: create `dir/demo/<mode>/` and remove any `repair-*.json` and `repairs.json` already there, so a re-run never serves stale rounds. Copy `demo/<mode>/run/bundle.json` and `response.json` (a missing one is an error naming the file), then every `demo/<mode>/run/repair-*.json`.
   - Refuse, with a plain message naming the file and saying what to rename it to, any `repair-*` file whose name is not `repair-<digits>.json`, has a leading zero, or names a round below 2. Nothing is staged for that mode if one is refused, and the script exits non-zero.
   - Write `dir/demo/<mode>/repairs.json`: a JSON array of the copied repair file names, sorted by round number (so `repair-10.json` comes after `repair-9.json`), `[]` when there are none, one line, ending in a newline.
   - Print one line per mode, such as `absence: 2 repair rounds (repair-2.json, repair-3.json)`. No network access, no new dependencies beyond bash and coreutils (it runs on GitHub's ubuntu-24.04 runner and in Debian bookworm).
2. **`.github/workflows/pages.yml`**: replace only the inline `for m in …; do … done` copy loop with `tools/stage-web.sh web`. Keep the `wasm-pack build` line, the `rm -f web/pkg/.gitignore` line, every pinned action SHA and everything else exactly as it is.
3. **`web/app.js`**, in `loadDemo()` only:
   - Fetch `${base}/repairs.json` with `fetchText`, alongside `bundle.json` and `response.json`. It is required: a missing manifest is an error.
   - Validate it before fetching anything it names: it must parse as JSON, be an array of at most 16 entries, each a string matching `^repair-[1-9][0-9]*\.json$`, with round numbers of at least 2 and strictly increasing. Anything else is an error that says the demo's `repairs.json` is malformed and to re-stage the site with `tools/stage-web.sh`.
   - Fetch each listed file with `fetchText` in the listed order (a missing file is an error, never skipped) and push its parsed JSON into `repairs`. No fallback probing of any kind.
   - Keep the R7 note that round 1 is the original audit (`response.json`) and repair rounds start at 2, and add a short note that the list comes from `repairs.json` written by `tools/stage-web.sh` so the page never probes for files that are not there.
   - Remove `fetchOptionalText` if nothing else uses it.
   - Errors reach the existing `catch` in `loadDemo()` and are shown the way it already shows them. Make each message plain English that says what went wrong and what to do next.

## Rules

- Change nothing under `demo/`, `crates/` or `vscode/`, and no other part of `web/app.js`. Do not touch `web/index.html`; the Content-Security-Policy must not change.
- Every outside string reaches the page through the existing paths (`textContent` after the `visible()` sanitizer); no `innerHTML`, no eval, no new network origins. Nothing about the API key changes.
- The five recorded demos must replay exactly as before: the same files, in the same order, reach `replay_run` / `absence_replay_run`.
- Keep `app.js` plain modern JavaScript with no build step.

Return complete files for `tools/stage-web.sh`, `.github/workflows/pages.yml` and `web/app.js`.
