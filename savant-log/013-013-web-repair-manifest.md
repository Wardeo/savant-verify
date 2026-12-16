# Savant exchange 013: 013-web-repair-manifest

- When (UTC): 2026-12-16T18:29:33+00:00
- Model: subq-savant-1.4
- HTTP: 200
- Seconds: 352.8
- finish_reason: stop
- Usage: `{"prompt_tokens": 24316, "completion_tokens": 27483, "total_tokens": 51799, "prompt_tokens_details": {"cached_tokens": 0}, "completion_tokens_details": {"reasoning_tokens": 10484}}`
- Timing: `{"first_reasoning_s": 179.91, "first_content_s": 179.91, "total_s": 352.8}`
- Files written from reply: tools/stage-web.sh, .github/workflows/pages.yml, web/app.js

## Prompt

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


Context files sent: web/app.js, .github/workflows/pages.yml, docs/REVIEW-LOG.md, tools/replay-demos.sh

## Reply

=== FILE: tools/stage-web.sh ===
#!/usr/bin/env bash
# Stage the browser app the way GitHub Pages serves it.
#
# Usage: tools/stage-web.sh [dir]
#
# dir defaults to web. Any other dir first receives a copy of web/, so
#   tools/stage-web.sh /tmp/preview
# gives a complete local preview (including web/pkg/ when it was built).
# For every demo mode this copies bundle.json, response.json and the saved
# repair rounds from demo/<mode>/run/ into <dir>/demo/<mode>/, and writes
# repairs.json: the manifest the page reads so it never probes for a file
# that is not there.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
dir="${1:-web}"

# Absolute form of dir, whether or not it exists yet.
if [ -d "$dir" ]; then
  target="$(cd "$dir" && pwd)"
else
  case "$dir" in
    /*) target="$dir" ;;
    *) target="$PWD/$dir" ;;
  esac
fi

web="$root/web"
web_abs="$(cd "$web" && pwd)"

if [ "$target" != "$web_abs" ]; then
  mkdir -p "$target"
  cp -R "$web/." "$target/"
fi

for mode in transcript story drift drift-max absence; do
  run="$root/demo/$mode/run"
  dest="$target/demo/$mode"

  # Check the whole mode before touching dest: a refused mode stages nothing.
  for required in bundle.json response.json; do
    if [ ! -f "$run/$required" ]; then
      echo "stage-web: missing $run/$required (the recorded run is incomplete)" >&2
      exit 1
    fi
  done

  repairs=()
  for file in "$run"/repair-*.json; do
    [ -e "$file" ] || continue
    name="$(basename "$file")"
    round="${name#repair-}"
    round="${round%.json}"
    case "$round" in
      ''|*[!0-9]*)
        echo "stage-web: $run/$name is not named repair-<digits>.json; rename it to repair-<round>.json (round 2 or later)" >&2
        exit 1
        ;;
    esac
    normalized="$round"
    while [ "${#normalized}" -gt 1 ] && [ "${normalized#0}" != "$normalized" ]; do
      normalized="${normalized#0}"
    done
    if [ "$normalized" != "$round" ]; then
      echo "stage-web: $run/$name has a leading zero; rename it to repair-$normalized.json (round 2 or later)" >&2
      exit 1
    fi
    if [ "${#normalized}" -eq 1 ] && [ "$normalized" -lt 2 ]; then
      echo "stage-web: $run/$name names round $normalized, but round 1 is the original audit (response.json); repairs start at round 2, so rename it to repair-2.json or later" >&2
      exit 1
    fi
    repairs+=("$name")
  done

  # Numeric order: repair-10.json comes after repair-9.json.
  if [ "${#repairs[@]}" -gt 1 ]; then
    mapfile -t repairs < <(printf '%s\n' "${repairs[@]}" | sort -t- -k2,2n)
  fi

  mkdir -p "$dest"
  rm -f "$dest"/repair-*.json "$dest"/repairs.json
  cp "$run/bundle.json" "$run/response.json" "$dest/"
  for name in "${repairs[@]}"; do
    cp "$run/$name" "$dest/"
  done

  json="["
  separator=""
  for name in "${repairs[@]}"; do
    json+="$separator\"$name\""
    separator=","
  done
  json+="]"
  printf '%s\n' "$json" > "$dest/repairs.json"

  count="${#repairs[@]}"
  if [ "$count" -eq 0 ]; then
    echo "$mode: no repair rounds"
  elif [ "$count" -eq 1 ]; then
    echo "$mode: 1 repair round (${repairs[0]})"
  else
    list="$(printf '%s, ' "${repairs[@]}")"
    echo "$mode: $count repair rounds (${list%, })"
  fi
done
=== END FILE ===

=== FILE: .github/workflows/pages.yml ===
name: pages
on:
  push:
    branches: [main]
  workflow_dispatch:
permissions:
  contents: read
  pages: write
  id-token: write
concurrency:
  group: pages
  cancel-in-progress: true
jobs:
  build:
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@11d5960a326750d5838078e36cf38b85af677262 # v4
      - uses: dtolnay/rust-toolchain@e3de266d830a87de7ef0d2a8fd0427848d6e58f1 # stable
        with:
          targets: wasm32-unknown-unknown
      - name: Install wasm-pack
        run: cargo install wasm-pack --locked --version 0.13.1
      - name: Build the browser app
        run: |
          wasm-pack build crates/web --release --target web --out-dir ../../web/pkg
          rm -f web/pkg/.gitignore
          tools/stage-web.sh web
      - uses: actions/configure-pages@983d7736d9b0ae728b81ab479565c72886d7745b # v5
      - uses: actions/upload-pages-artifact@56afc609e74202658d3ffba0e8f6dda462b719fa # v3
        with:
          path: web
  deploy:
    needs: build
    runs-on: ubuntu-24.04
    environment:
      name: github-pages
      url: ${{ steps.deployment.outputs.page_url }}
    steps:
      - id: deployment
        uses: actions/deploy-pages@d6db90164ac5ed86f2b6aed7e0febac5b3c0c03e # v4
=== END FILE ===

=== FILE: web/app.js ===
// Browser front end for savant-verify.
//
// Every trust decision lives in the WebAssembly core: bundling, budgeting,
// prompting, parsing, citation checks, sanitizing and rendering. This file only
// moves bytes, talks to the SubQ API, and paints the DOM with textContent.

import init, {
  prepare,
  finish,
  replay_run,
  repair_request,
  merge_repair,
  render_markdown,
  exit_code,
  version,
  absence_prepare,
  absence_finish,
  absence_repair_messages,
  absence_merge_round,
  absence_replay_run,
  absence_render_markdown,
  absence_view,
} from "./pkg/savant_verify_web.js";

const API_URL = "https://api.subq.ai/v1/chat/completions";
const MODEL = "subq-savant-1.4";
const MAX_INPUT_TOKENS = 3_600_000;
const MAX_ITEMS = 60;
const MAX_FILE_BYTES = 4 * 1024 * 1024;
const DEFAULT_MAX_OCCURRENCES = 300;

// Lists are capped so a hostile or huge report never freezes the tab. Every
// cap says how many were left out; the JSON download has them all.
const QUOTE_CAP = 50;
const UNRELATED_CAP = 100;
const UNACCOUNTED_CAP = 50;
const REASON_CAP = 100;

const MODE_HELP = {
  transcript: "Claims: the agent session transcript. Evidence: git log, PR records, CI logs.",
  drift: "Claims: design docs, ADRs, README. Evidence: the repository's source code.",
  story:
    "Claims: Definition of Done rungs and agents' status notes. Evidence: PR diffs, review comments, CI logs.",
  absence:
    "Claims: one claims file (or pasted claims text). Evidence: the whole record to prove the claims absent from.",
};

const GENERIC_CLAIMS_HELP =
  "The things to audit: the agent transcript, design docs and ADRs, or the Definition of Done and agents' status notes.";

const ABSENCE_CLAIMS_HELP =
  "One claims file (or pasted claims text): the negative claims to prove, each with the terms that would appear if it were false.";

const DEMO_BASE = {
  transcript: "./demo/transcript",
  story: "./demo/story",
  drift: "./demo/drift",
  "drift-max": "./demo/drift-max",
  absence: "./demo/absence",
};

const $ = (id) => document.getElementById(id);

const ui = {
  version: $("version"),
  mode: $("mode"),
  modeHelp: $("mode-help"),
  claimsHelp: $("claims-help"),
  claimsFiles: $("claims-files"),
  claimsFolder: $("claims-folder"),
  claimsText: $("claims-text"),
  absenceClaimsPanel: $("absence-claims-panel"),
  evidenceFiles: $("evidence-files"),
  evidenceFolder: $("evidence-folder"),
  claimsCount: $("claims-count"),
  evidenceCount: $("evidence-count"),
  claimsSkipped: $("claims-skipped"),
  evidenceSkipped: $("evidence-skipped"),
  apiKey: $("api-key"),
  estimate: $("estimate"),
  allowTruncate: $("allow-truncate"),
  absencePreview: $("absence-preview"),
  absenceRunOptions: $("absence-run-options"),
  maxOccurrences: $("max-occurrences"),
  repairRounds: $("repair-rounds"),
  run: $("run"),
  cancel: $("cancel"),
  runReason: $("run-reason"),
  progress: $("progress"),
  summary: $("report-summary"),
  groups: $("report-groups"),
  notes: $("report-notes"),
  downloadMd: $("download-md"),
  downloadJson: $("download-json"),
  markdownDetails: $("markdown-details"),
  markdownOutput: $("markdown-output"),
  demo: $("demo"),
};

const state = {
  mode: "transcript",
  claims: [],
  evidence: [],
  apiKey: "",
  nonce: "",
  report: null,
  reportJson: "",
  markdown: "",
  controller: null,
  running: false,
  claimsBlocked: false,
  // [{id, path}] from the bundle of the current run or demo, for path:line.
  fileIndex: [],
};

const skippedLog = { claims: [], evidence: [] };

let coreReady = false;
let estimateTimer = null;

// ---------------------------------------------------------------------------
// Second-layer display sanitizer.
//
// The core already sanitizes everything it renders. The Report JSON fields are
// raw, so every string painted from them goes through `visible`, which escapes
// the same character classes as docs/DESIGN.md (controls, bidi controls,
// zero-width characters, tag characters, variation selectors) and caps length.

function isBidi(code) {
  return (
    code === 0x061c ||
    code === 0x200e ||
    code === 0x200f ||
    (code >= 0x202a && code <= 0x202e) ||
    (code >= 0x2066 && code <= 0x2069)
  );
}

function isZeroWidth(code) {
  return (code >= 0x200b && code <= 0x200d) || code === 0x2060 || code === 0xfeff;
}

function visible(input, maxChars = 400, singleLine = true) {
  if (typeof input !== "string") return "";
  const pieces = [];
  for (const ch of input) {
    const code = ch.codePointAt(0);
    if (ch === "\n" || ch === "\t") {
      pieces.push(
        singleLine ? `\\u{${code.toString(16).toUpperCase().padStart(2, "0")}}` : ch
      );
      continue;
    }
    if (code <= 0x1f || (code >= 0x7f && code <= 0x9f)) {
      pieces.push(`\\u{${code.toString(16).toUpperCase().padStart(2, "0")}}`);
    } else if (
      isBidi(code) ||
      isZeroWidth(code) ||
      (code >= 0xe0000 && code <= 0xe007f) ||
      (code >= 0xfe00 && code <= 0xfe0f)
    ) {
      pieces.push(
        `\\u{${code.toString(16).toUpperCase().padStart(code <= 0xffff ? 4 : 1, "0")}}`
      );
    } else {
      pieces.push(ch);
    }
  }
  const total = pieces.reduce((sum, piece) => sum + Array.from(piece).length, 0);
  if (total <= maxChars) return pieces.join("");
  let kept = "";
  let keptChars = 0;
  for (const piece of pieces) {
    const length = Array.from(piece).length;
    if (keptChars + length > maxChars) break;
    kept += piece;
    keptChars += length;
  }
  return `${kept}…[+${total - keptChars} chars]`;
}

// Bound the work before `visible` walks a string: a model can return a
// multi-megabyte quote, and only its head is ever shown.
function head(input, maxCodeUnits) {
  if (typeof input !== "string") return "";
  if (input.length <= maxCodeUnits) return input;
  let cut = input.slice(0, maxCodeUnits);
  const last = cut.charCodeAt(cut.length - 1);
  if (last >= 0xd800 && last <= 0xdbff) cut = cut.slice(0, -1);
  return cut;
}

// ---------------------------------------------------------------------------
// Small helpers

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = text;
  return node;
}

function setProgress(message) {
  ui.progress.textContent = message;
}

function errorReason(error) {
  if (!error) return "unknown error";
  if (typeof error === "string") return error;
  return error.message || String(error);
}

function formatBytes(bytes) {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
  return `${bytes} B`;
}

function formatNumber(value) {
  return Number(value || 0).toLocaleString("en-US");
}

// "1 file", "2 files": no "file(s)" anywhere on the page.
function countOf(count, one, many) {
  const number = Number(count) || 0;
  return `${formatNumber(number)} ${number === 1 ? one : many}`;
}

function safeLine(value) {
  const number = Number(value);
  return Number.isFinite(number) ? Math.trunc(number) : 0;
}

function verdictLabel(verdict) {
  return verdict === "NOT_RUN" ? "NOT RUN" : String(verdict || "NOT RUN");
}

function verdictClass(verdict) {
  return String(verdict || "not_run")
    .toLowerCase()
    .replace(/[^a-z_]/g, "");
}

function randomHex(bytes) {
  const buffer = new Uint8Array(bytes);
  crypto.getRandomValues(buffer);
  return Array.from(buffer, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

function ensureNonce() {
  if (!state.nonce) state.nonce = randomHex(6);
  return state.nonce;
}

function regenerateNonce() {
  state.nonce = randomHex(6);
}

function repairRoundsValue() {
  const number = Math.trunc(Number(ui.repairRounds.value));
  if (!Number.isFinite(number)) return 1;
  return Math.max(0, Math.min(3, number));
}

function maxOccurrencesValue() {
  const number = Math.trunc(Number(ui.maxOccurrences.value));
  if (!Number.isFinite(number) || number < 1) return DEFAULT_MAX_OCCURRENCES;
  return Math.min(number, 1_000_000);
}

function completionContent(completion) {
  const choice = completion && completion.choices && completion.choices[0];
  const message = choice && choice.message;
  return message && typeof message.content === "string" ? message.content : "";
}

function historyLine(entry) {
  const original = entry.original_verdict || "(missing)";
  let text = `round ${entry.round}: Savant said ${original}`;
  if (
    entry.final_verdict === "NOT_RUN" &&
    String(original).trim().toUpperCase() !== "NOT_RUN"
  ) {
    text += "; citation failed";
  }
  if (entry.final_verdict !== "NOT_RUN") text += `; final ${entry.final_verdict}`;
  if ((entry.downgrade_reasons || []).length > 0) {
    text += `: ${entry.downgrade_reasons.join("; ")}`;
  }
  return visible(text, 400);
}

// ---------------------------------------------------------------------------
// Files

async function readFiles(fileList) {
  const kept = [];
  const skipped = [];
  for (const file of Array.from(fileList)) {
    const path = file.webkitRelativePath || file.name;
    if (file.size > MAX_FILE_BYTES) {
      skipped.push({
        path,
        reason: `larger than 4 MiB (${formatBytes(file.size)})`,
        cause: "too-large",
      });
      continue;
    }
    let text;
    try {
      text = await file.text();
    } catch (error) {
      skipped.push({ path, reason: `could not be read (${error.message})`, cause: "unreadable" });
      continue;
    }
    if (text.includes("\u0000")) {
      skipped.push({ path, reason: "contains a NUL byte (looks binary)", cause: "nul-byte" });
      continue;
    }
    kept.push({ path, text });
  }
  return { kept, skipped };
}

async function importFiles(role, input) {
  if (!input.files || input.files.length === 0) return;
  const { kept, skipped } = await readFiles(input.files);
  const existing = new Set(state[role].map((file) => file.path));
  for (const file of kept) {
    if (existing.has(file.path)) continue;
    existing.add(file.path);
    state[role].push(file);
  }
  renderSkipped(role, skipped);
  renderFileCounts();
  regenerateNonce();
  refreshEstimate();
}

function renderSkipped(role, entries) {
  const log = skippedLog[role];
  for (const entry of entries) {
    if (log.some((old) => old.path === entry.path && old.reason === entry.reason)) continue;
    log.push(entry);
  }
  const list = role === "claims" ? ui.claimsSkipped : ui.evidenceSkipped;
  list.textContent = "";
  for (const entry of log) {
    list.append(el("li", null, `${visible(entry.path, 120)} - ${visible(entry.reason, 160)}`));
  }
}

function renderFileCounts() {
  ui.claimsCount.textContent =
    state.claims.length === 0
      ? "No claims files loaded."
      : `${countOf(state.claims.length, "claims file", "claims files")} loaded.`;
  ui.evidenceCount.textContent =
    state.evidence.length === 0
      ? "No evidence files loaded."
      : `${countOf(state.evidence.length, "evidence file", "evidence files")} loaded.`;
}

function inputsJson() {
  const claims = [...state.claims];
  if (state.mode === "absence") {
    const pasted = ui.claimsText.value;
    if (pasted.trim() !== "") claims.push({ path: "claims.md", text: pasted });
  }
  return JSON.stringify([
    ...claims.map((file) => ({ role: "claims", path: file.path, text: file.text })),
    ...state.evidence.map((file) => ({ role: "evidence", path: file.path, text: file.text })),
  ]);
}

// Files the page could not read. In absence mode they go into the bundle, so
// the run is INCOMPLETE exactly as in the CLI (review fix H1/R12).
function skippedJson() {
  return JSON.stringify(
    [...skippedLog.claims, ...skippedLog.evidence].map((entry) => ({
      path: entry.path,
      reason: entry.reason,
      cause: entry.cause || "unreadable",
    }))
  );
}

// ---------------------------------------------------------------------------
// Budget estimate and the live absence check

function refreshEstimate() {
  if (estimateTimer) clearTimeout(estimateTimer);
  estimateTimer = setTimeout(computeEstimate, 200);
}

function computeEstimate() {
  if (!coreReady) return;
  if (state.mode === "absence") {
    computeAbsencePreview();
    return;
  }
  if (state.claims.length === 0 && state.evidence.length === 0) {
    ui.estimate.textContent = "Load files to see the token estimate.";
    return;
  }
  try {
    const raw = prepare(
      state.mode,
      inputsJson(),
      ensureNonce(),
      MAX_INPUT_TOKENS,
      ui.allowTruncate.checked,
      MAX_ITEMS
    );
    const prepared = JSON.parse(raw);
    const cuts = (prepared.bundle.truncations || []).length;
    const suffix =
      cuts > 0
        ? ` ${countOf(cuts, "evidence file", "evidence files")} would be truncated.`
        : "";
    ui.estimate.textContent = `Estimated input: ${formatNumber(
      prepared.estimated_tokens
    )} tokens of ${formatNumber(MAX_INPUT_TOKENS)}.${suffix}`;
  } catch (error) {
    ui.estimate.textContent = `Cannot prepare this run: ${errorReason(error)}`;
  }
}

function computeAbsencePreview() {
  const box = ui.absencePreview;
  box.textContent = "";
  if (state.claims.length === 0 && ui.claimsText.value.trim() === "") {
    box.append(
      el(
        "p",
        "help",
        "Add one claims file or paste claims text to see the claims check. No API key is needed."
      )
    );
    setClaimsBlocked(false, "");
    return;
  }

  const maxOccurrences = maxOccurrencesValue();
  let prepared;
  let budgetError = "";
  try {
    prepared = JSON.parse(
      absence_prepare(
        inputsJson(),
        skippedJson(),
        ensureNonce(),
        MAX_INPUT_TOKENS,
        ui.allowTruncate.checked,
        maxOccurrences
      )
    );
  } catch (error) {
    // Over budget: the claims check is still worth showing, so retry without
    // a budget and keep the budget problem beside it.
    try {
      prepared = JSON.parse(
        absence_prepare(
          inputsJson(),
          skippedJson(),
          ensureNonce(),
          Number.MAX_SAFE_INTEGER,
          false,
          maxOccurrences
        )
      );
    } catch (secondError) {
      box.append(el("p", "warning", `Cannot check these claims: ${visible(errorReason(secondError), 300)}`));
      setClaimsBlocked(true, "Fix the problem above before running.");
      return;
    }
    budgetError = errorReason(error);
  }
  renderAbsencePreview(prepared, maxOccurrences, budgetError);
}

function renderAbsencePreview(prepared, maxOccurrences, budgetError) {
  const box = ui.absencePreview;
  box.textContent = "";
  const frag = document.createDocumentFragment();
  const errors = Array.isArray(prepared.claims_errors) ? prepared.claims_errors : [];

  frag.append(
    el(
      "p",
      "estimate",
      `Estimated input: ${formatNumber(prepared.estimated_tokens)} tokens of ${formatNumber(
        MAX_INPUT_TOKENS
      )}.`
    )
  );

  if (budgetError) {
    frag.append(
      el(
        "p",
        "warning",
        `Over the input budget: ${visible(budgetError, 300)} An absence proof needs the whole record, so load fewer or smaller files.`
      )
    );
  }

  const truncations = (prepared.bundle && prepared.bundle.truncations) || [];
  if (truncations.length > 0) {
    frag.append(
      el(
        "p",
        "warning",
        `${countOf(
          truncations.length,
          "evidence file",
          "evidence files"
        )} would be truncated. Every claim would be NOT RUN, because an absence proof needs the whole record.`
      )
    );
  }

  const notRead = ((prepared.bundle && prepared.bundle.skipped) || []).filter(
    (skip) => skip.kind === "involuntary"
  );
  if (notRead.length > 0) {
    frag.append(
      el(
        "p",
        "warning",
        `${countOf(
          notRead.length,
          "path",
          "paths"
        )} could not be read, so the whole record was not read and every claim would be NOT RUN. To prove absence over the rest, reload the page and leave ${
          notRead.length === 1 ? "it" : "them"
        } out:`
      )
    );
    const list = el("ul", "skipped-list");
    for (const skip of notRead) {
      list.append(el("li", null, `${visible(skip.path, 160)} (${visible(skip.reason, 160)})`));
    }
    frag.append(list);
  }

  if (errors.length > 0) {
    frag.append(
      el(
        "p",
        "claims-errors-title",
        errors.length === 1 ? "1 claims error" : `${errors.length} claims errors`
      )
    );
    const list = el("ul", "claims-errors");
    for (const error of errors) {
      const line = safeLine(error.line);
      const prefix = line > 0 ? `line ${line}: ` : "";
      list.append(el("li", null, `${prefix}${visible(error.message, 400)}`));
    }
    frag.append(list);
  }

  const claims = Array.isArray(prepared.claims) ? prepared.claims : [];
  const scans = Array.isArray(prepared.scans) ? prepared.scans : [];
  const bundleFiles = (prepared.bundle && prepared.bundle.files) || [];
  const pathById = new Map(bundleFiles.map((file) => [file.id, file.path]));

  if (errors.length === 0 && claims.length > 0) {
    if (state.evidence.length === 0) {
      frag.append(
        el(
          "p",
          "warning",
          "No evidence files loaded. With none, every claim would be PROVEN ABSENT on the weakest grounds."
        )
      );
    }
    for (const claim of claims) {
      frag.append(renderAbsencePreviewClaim(claim, scans, pathById, maxOccurrences));
    }
  }

  box.append(frag);

  if (errors.length > 0) {
    setClaimsBlocked(
      true,
      `Fix the ${errors.length === 1 ? "claims error" : `${errors.length} claims errors`} above before running.`
    );
  } else if (budgetError || truncations.length > 0) {
    // Review fix R40: as in the CLI (R32), a cut record can only give NOT
    // RUN, so the page does not spend a call on it.
    setClaimsBlocked(true, "Over the input budget. Savant was not called: load fewer or smaller files.");
  } else if (notRead.length > 0) {
    // Review fix R40: as in the CLI (R38), unreadable files make every
    // claim NOT RUN, so the page does not spend a call on them.
    setClaimsBlocked(
      true,
      `${countOf(notRead.length, "file", "files")} could not be read. Savant was not called: reload the page and leave ${notRead.length === 1 ? "it" : "them"} out.`
    );
  } else {
    setClaimsBlocked(false, "");
  }
}

function renderAbsencePreviewClaim(claim, scans, pathById, maxOccurrences) {
  const wrap = el("div", "absence-preview-claim");

  const heading = el("p", "claim-heading");
  heading.append(el("span", "claim-id", visible(claim.id, 80)));
  heading.append(document.createTextNode(` ${visible(claim.statement, 300)}`));
  wrap.append(heading);

  const terms = el("p", "terms");
  terms.append(el("strong", null, "Terms: "));
  (claim.terms || []).forEach((term, index) => {
    if (index > 0) terms.append(document.createTextNode(", "));
    terms.append(el("code", null, visible(term, 80)));
  });
  wrap.append(terms);

  const scan = scans.find((entry) => entry.claim_id === claim.id);
  const occurrences = scan && Array.isArray(scan.occurrences) ? scan.occurrences : [];
  const perFile = new Map();
  for (const occurrence of occurrences) {
    perFile.set(occurrence.file, (perFile.get(occurrence.file) || 0) + 1);
  }
  const entries = [...perFile.entries()].sort(
    (left, right) => right[1] - left[1] || left[0].localeCompare(right[0])
  );

  wrap.append(
    el(
      "p",
      "occurrence-count",
      `${occurrences.length} ${occurrences.length === 1 ? "occurrence" : "occurrences"} in ${
        entries.length
      } ${entries.length === 1 ? "file" : "files"}.`
    )
  );

  if (entries.length > 0) {
    const list = el("ul", "file-counts");
    for (const [id, count] of entries.slice(0, 10)) {
      list.append(el("li", null, `${visible(pathById.get(id) || id, 160)}: ${count}`));
    }
    if (entries.length > 10) {
      list.append(el("li", "more", `… and ${entries.length - 10} more files`));
    }
    wrap.append(list);
  }

  if (occurrences.length === 0) {
    wrap.append(
      el(
        "p",
        "warning",
        "Its terms appear nowhere in the evidence. If Savant finds no paraphrase either, it will be PROVEN ABSENT on the weakest grounds. Consider adding terms."
      )
    );
  }
  // Near-misses: a term inside a longer word. They never change a verdict;
  // the same line as the CLI dry run.
  const stats = scan && Array.isArray(scan.term_stats) ? scan.term_stats : [];
  for (const stat of stats) {
    const inside = safeLine(stat.inside_words);
    if (inside === 0) continue;
    const forms = (Array.isArray(stat.examples) ? stat.examples : [])
      .slice(0, 3)
      .map((form) => `"${visible(form, 80)}"`)
      .join(", ");
    wrap.append(
      el(
        "p",
        "warning near-miss",
        `${visible(claim.id, 80)} term "${visible(stat.term, 80)}": ${countOf(
          safeLine(stat.whole_word),
          "whole-word match",
          "whole-word matches"
        )}; ${formatNumber(inside)} more inside longer words (${forms}). Add those forms as terms if they should count.`
      )
    );
  }
  if (occurrences.length > maxOccurrences) {
    wrap.append(
      el(
        "p",
        "warning",
        `${countOf(occurrences.length, "occurrence", "occurrences")}, more than the cap of ${formatNumber(
          maxOccurrences
        )}. It will be NOT RUN. Use narrower terms.`
      )
    );
  }
  return wrap;
}

// ---------------------------------------------------------------------------
// Calling Savant

async function safeErrorText(response) {
  try {
    const text = await response.text();
    if (!text) return "";
    try {
      const parsed = JSON.parse(text);
      const message = parsed?.error?.message ?? parsed?.error ?? parsed?.message;
      if (typeof message === "string") return visible(message, 300);
    } catch {
      // Not JSON; fall through to the sanitized raw text.
    }
    return visible(text, 300);
  } catch {
    return "";
  }
}

async function streamCompletion(messages, signal, label = "") {
  const startedAt = Date.now();
  let answer = "";
  let reasoningChars = 0;
  let finishReason = null;
  let usage = null;

  const tick = () => {
    const seconds = Math.round((Date.now() - startedAt) / 1000);
    const prefix = label ? `${label}: ` : "";
    setProgress(
      `${prefix}Streaming… ${seconds}s elapsed · ${reasoningChars} reasoning chars · ${answer.length} answer chars`
    );
  };
  const timer = setInterval(tick, 500);

  try {
    const response = await fetch(API_URL, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${state.apiKey}`,
      },
      body: JSON.stringify({
        model: MODEL,
        messages,
        stream: true,
        prompt_cache_key: state.nonce,
      }),
      signal,
    });

    if (!response.ok) {
      const detail = await safeErrorText(response);
      return {
        error: `HTTP ${response.status} ${response.statusText}${detail ? `: ${detail}` : ""}`,
      };
    }
    if (!response.body) {
      return { error: "This browser did not expose a streaming response body." };
    }

    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let buffer = "";

    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true });

      for (;;) {
        const separator = buffer.match(/\r?\n\r?\n/);
        if (!separator) break;
        const event = buffer.slice(0, separator.index);
        buffer = buffer.slice(separator.index + separator[0].length);

        const data = event
          .split(/\r?\n/)
          .filter((line) => line.startsWith("data:"))
          .map((line) => line.slice(5).trim())
          .join("\n");
        if (!data || data === "[DONE]") continue;

        let chunk;
        try {
          chunk = JSON.parse(data);
        } catch {
          continue;
        }

        const choice = chunk.choices && chunk.choices[0];
        if (choice) {
          const delta = choice.delta || {};
          if (typeof delta.content === "string") answer += delta.content;
          if (typeof delta.reasoning_content === "string") {
            reasoningChars += delta.reasoning_content.length;
          } else if (typeof delta.reasoning === "string") {
            reasoningChars += delta.reasoning.length;
          }
          if (choice.finish_reason) finishReason = choice.finish_reason;
        }
        if (chunk.usage) usage = chunk.usage;
        tick();
      }
    }

    tick();
    return {
      completion: {
        model: MODEL,
        choices: [
          {
            message: { role: "assistant", content: answer },
            finish_reason: finishReason,
          },
        ],
        usage,
      },
    };
  } catch (error) {
    if (error && error.name === "AbortError") return null;
    return { error: errorReason(error) };
  } finally {
    clearInterval(timer);
  }
}

function updateRunButton() {
  ui.run.disabled = state.running || state.claimsBlocked;
  ui.cancel.disabled = !state.running;
}

function setRunning(running) {
  state.running = running;
  updateRunButton();
}

function setClaimsBlocked(blocked, reason) {
  state.claimsBlocked = blocked;
  ui.runReason.textContent = reason || "";
  updateRunButton();
}

function cancelRun() {
  if (state.controller) state.controller.abort();
}

async function runAudit() {
  if (!coreReady || state.running) return;
  if (!state.apiKey) {
    setProgress("Enter your SubQ API key first.");
    ui.apiKey.focus();
    return;
  }

  const isAbsence = state.mode === "absence";
  const hasClaims =
    state.claims.length > 0 || (isAbsence && ui.claimsText.value.trim() !== "");
  if (!hasClaims) {
    setProgress(isAbsence ? "Add one claims file or paste claims text." : "Add at least one claims file.");
    return;
  }
  if (state.evidence.length === 0) {
    setProgress("Add at least one evidence file.");
    return;
  }

  const maxOccurrences = maxOccurrencesValue();
  let prepared;
  try {
    prepared = isAbsence
      ? JSON.parse(
          absence_prepare(
            inputsJson(),
            skippedJson(),
            ensureNonce(),
            MAX_INPUT_TOKENS,
            ui.allowTruncate.checked,
            maxOccurrences
          )
        )
      : JSON.parse(
          prepare(
            state.mode,
            inputsJson(),
            ensureNonce(),
            MAX_INPUT_TOKENS,
            ui.allowTruncate.checked,
            MAX_ITEMS
          )
        );
  } catch (error) {
    setProgress(`Cannot prepare this run: ${errorReason(error)}`);
    return;
  }

  if (isAbsence && (prepared.claims_errors || []).length > 0) {
    setProgress("Fix the claims errors first.");
    computeAbsencePreview();
    return;
  }

  state.fileIndex = (prepared.bundle && prepared.bundle.files) || [];
  const bundleJson = JSON.stringify(prepared.bundle);
  const kind = isAbsence ? "absence" : "audit";
  state.controller = new AbortController();
  setRunning(true);
  setProgress("Calling Savant…");

  let messages = prepared.messages;
  let priorReplyContent = "";
  let reportJson = "";
  let cancelled = false;
  let endedEarly = false;

  const finishReport = (apiResponse) =>
    isAbsence
      ? absence_finish(bundleJson, JSON.stringify(apiResponse), maxOccurrences)
      : finish(bundleJson, JSON.stringify(apiResponse));

  const repairMessages = (prior, report) =>
    isAbsence
      ? absence_repair_messages(
          bundleJson,
          JSON.stringify(prior),
          priorReplyContent,
          report,
          maxOccurrences,
        )
      : repair_request(bundleJson, JSON.stringify(prior), priorReplyContent, report, MAX_ITEMS);

  const mergeRound = (report, round, apiResponse) =>
    isAbsence
      ? absence_merge_round(
          bundleJson,
          report,
          round,
          JSON.stringify(apiResponse),
          maxOccurrences
        )
      : merge_repair(bundleJson, report, round, JSON.stringify(apiResponse));

  try {
    const outcome = await streamCompletion(messages, state.controller.signal);
    if (outcome === null) {
      cancelled = true;
    } else {
      const apiResponse = outcome.error ? { error: outcome.error } : outcome.completion;
      try {
        reportJson = finishReport(apiResponse);
      } catch (error) {
        setProgress(`Could not build the report: ${errorReason(error)}`);
        endedEarly = true;
      }

      if (reportJson) {
        showReport(reportJson, kind);
        if (outcome.error) {
          setProgress(`The call failed: ${outcome.error}`);
          endedEarly = true;
        } else {
          priorReplyContent = completionContent(outcome.completion);
          const rounds = repairRoundsValue();
          for (let offset = 0; offset < rounds; offset += 1) {
            const round = offset + 2;
            let request;
            try {
              request = JSON.parse(repairMessages(messages, reportJson));
            } catch (error) {
              setProgress(`Repair round ${round}: ${errorReason(error)}`);
              endedEarly = true;
              break;
            }
            if (!request.messages) break;

            messages = request.messages;
            setProgress(`Repair round ${round}: calling Savant…`);
            const repairOutcome = await streamCompletion(
              messages,
              state.controller.signal,
              `repair round ${round}`
            );
            if (repairOutcome === null) {
              cancelled = true;
              break;
            }

            const repairApiResponse = repairOutcome.error
              ? { error: repairOutcome.error }
              : repairOutcome.completion;
            try {
              reportJson = mergeRound(reportJson, round, repairApiResponse);
            } catch (error) {
              setProgress(`Repair round ${round}: ${errorReason(error)}`);
              endedEarly = true;
              break;
            }
            showReport(reportJson, kind);

            if (repairOutcome.error) {
              setProgress(`Repair round ${round} failed: ${repairOutcome.error}`);
              endedEarly = true;
              break;
            }
            priorReplyContent = completionContent(repairOutcome.completion);
          }
        }
      }
    }
  } finally {
    setRunning(false);
    state.controller = null;
  }

  if (cancelled) {
    setProgress("Cancelled. The latest report is kept.");
  } else if (!endedEarly && reportJson) {
    setProgress("Done.");
  }
  regenerateNonce();
  refreshEstimate();
}

// ---------------------------------------------------------------------------
// Report rendering (DOM APIs and textContent only)

function showReport(reportJson, kind = "audit") {
  let report;
  try {
    report = JSON.parse(reportJson);
  } catch (error) {
    setProgress(`The report was not valid JSON: ${errorReason(error)}`);
    return;
  }

  state.report = report;
  state.reportJson = reportJson;
  state.markdown = "";
  try {
    state.markdown =
      kind === "absence" ? absence_render_markdown(reportJson) : render_markdown(reportJson);
  } catch {
    state.markdown = "";
  }

  if (kind === "absence") {
    let view;
    try {
      view = JSON.parse(absence_view(reportJson, "the JSON download"));
    } catch (error) {
      setProgress(`Could not render the absence report: ${errorReason(error)}`);
      return;
    }
    renderAbsenceSummary(view);
    renderAbsenceClaims(view);
    renderAbsenceNotes(view);
  } else {
    renderSummary(report, reportJson);
    renderGroups(report);
    renderNotes(report);
  }

  ui.downloadMd.disabled = state.markdown === "";
  ui.downloadJson.disabled = false;
  if (state.markdown) {
    ui.markdownOutput.textContent = state.markdown;
    ui.markdownDetails.hidden = false;
  } else if (kind === "absence") {
    ui.markdownOutput.textContent = "";
    ui.markdownDetails.hidden = true;
  }
}

function renderSummary(report, reportJson) {
  ui.summary.textContent = "";
  const bar = el("div", "summary");
  const totals = report.totals || {};

  bar.append(
    el(
      "p",
      "counts",
      `${totals.verified || 0} verified · ${totals.contradicted || 0} contradicted · ` +
        `${totals.not_run || 0} not run · ${totals.downgraded || 0} downgraded · ` +
        `${totals.repaired || 0} repaired`
    )
  );

  const complete = report.status === "COMPLETE";
  bar.append(
    el(
      "p",
      `status status-${complete ? "complete" : "incomplete"}`,
      `Run status: ${complete ? "COMPLETE" : "INCOMPLETE"}`
    )
  );

  try {
    bar.append(el("p", "exit-code", `Exit code: ${exit_code(reportJson)}`));
  } catch {
    // A malformed report simply has no exit code line.
  }

  if (!complete) {
    const banner = el("div", "banner");
    banner.setAttribute("role", "alert");
    banner.append(el("p", "banner-title", "INCOMPLETE"));
    const list = el("ul");
    for (const reason of report.incomplete_reasons || []) {
      list.append(el("li", null, visible(reason, 300)));
    }
    banner.append(list);
    bar.append(banner);
  }

  ui.summary.append(bar);
}

const GROUP_ORDER = ["CONTRADICTED", "NOT_RUN", "VERIFIED"];
const GROUP_LABELS = { CONTRADICTED: "CONTRADICTED", NOT_RUN: "NOT RUN", VERIFIED: "VERIFIED" };

function renderGroups(report) {
  ui.groups.textContent = "";
  const fileIndex = report.file_index || [];

  for (const verdict of GROUP_ORDER) {
    const items = (report.items || []).filter((item) => item.final_verdict === verdict);
    if (items.length === 0) continue;

    const section = el("section", `group group-${verdictClass(verdict)}`);
    section.append(el("h3", "group-heading", `${GROUP_LABELS[verdict]} (${items.length})`));
    for (const item of items) section.append(renderItem(item, fileIndex));
    ui.groups.append(section);
  }

  if (!ui.groups.hasChildNodes()) {
    ui.groups.append(el("p", "help", "No items in this report."));
  }
}

function renderItem(item, fileIndex) {
  const article = el("article", `item item-${verdictClass(item.final_verdict)}`);
  article.append(el("h4", null, `[${visible(item.id, 80)}] ${visible(item.subject, 200)}`));

  let verdictText = `Verdict: ${verdictLabel(item.final_verdict)}`;
  if (item.downgraded) {
    verdictText += ` (downgraded from ${visible(item.original_verdict || "(missing)", 80)})`;
  }
  article.append(el("p", "verdict-line", verdictText));

  if (item.round > 1 && item.final_verdict !== "NOT_RUN") {
    article.append(el("p", "repaired", `Repaired in round ${item.round}.`));
  }
  if ((item.history || []).length > 0) {
    article.append(
      el("p", "history", `History: ${item.history.map(historyLine).join(" | ")}`)
    );
  }
  if (item.final_verdict === "NOT_RUN" && item.missing_evidence) {
    article.append(
      el(
        "p",
        "missing-evidence",
        `To settle this, provide: ${visible(item.missing_evidence, 400)}`
      )
    );
  }

  if (item.downgraded) {
    const box = el("div", "downgrade");
    box.append(
      el(
        "p",
        "downgrade-title",
        `Savant said ${visible(item.original_verdict || "(missing)", 80)}; citation check failed:`
      )
    );
    const list = el("ul");
    for (const reason of item.downgrade_reasons || []) {
      list.append(el("li", null, visible(reason, 300)));
    }
    box.append(list);
    article.append(box);
  } else if ((item.downgrade_reasons || []).length > 0) {
    const list = el("ul", "downgrade");
    for (const reason of item.downgrade_reasons) list.append(el("li", null, visible(reason, 300)));
    article.append(list);
  }

  if (item.source) {
    article.append(renderCitation("Source", item.source, fileIndex));
  } else {
    article.append(el("p", "citation-head", "Source: (missing)"));
  }

  if ((item.evidence || []).length === 0) {
    article.append(el("p", "citation-head", "Evidence: (none)"));
  } else {
    item.evidence.forEach((checked, index) =>
      article.append(renderCitation(`Evidence ${index + 1}`, checked, fileIndex))
    );
  }

  if (item.explanation) {
    article.append(el("p", "explanation", `Explanation: ${visible(item.explanation, 400)}`));
  }
  return article;
}

function renderCitation(label, checked, fileIndex) {
  const wrap = el("div", "citation");
  const citation = checked.citation || {};
  const entry = (fileIndex || []).find((file) => file.id === citation.file);
  const path = entry ? entry.path : citation.file || "?";

  wrap.append(
    el(
      "p",
      "citation-head",
      `${label}: ${visible(path, 120)}:${safeLine(citation.line_start)}-${safeLine(
        citation.line_end
      )}`
    )
  );

  if (citation.quote) {
    const quote = el("pre", "quote");
    quote.textContent = visible(citation.quote, 400, false);
    wrap.append(quote);
  }

  const check = checked.check;
  if (check && check.ok) {
    wrap.append(el("p", "check-ok", "Citation check: OK"));
  } else if (check) {
    const list = el("ul", "check-reasons");
    for (const reason of check.reasons || []) list.append(el("li", null, visible(reason, 300)));
    wrap.append(list);
  }
  if (check && check.stripped_line_numbers) {
    wrap.append(
      el("p", "check-note", "Note: a line-number prefix was stripped from the quote.")
    );
  }
  return wrap;
}

function renderRoundsTable(box, rounds) {
  if (!rounds || rounds.length === 0) return;
  box.append(el("h3", null, "Repair rounds"));
  const table = el("table", "rounds");
  const head = el("thead");
  const headRow = el("tr");
  for (const label of ["Round", "Asked", "Changed", "Error"]) {
    headRow.append(el("th", null, label));
  }
  head.append(headRow);
  table.append(head);

  const body = el("tbody");
  for (const round of rounds) {
    const row = el("tr");
    row.append(el("td", null, String(round.round ?? "")));
    row.append(el("td", null, String(round.asked ?? 0)));
    row.append(el("td", null, String(round.changed ?? 0)));
    row.append(el("td", null, round.error ? visible(round.error, 300) : ""));
    body.append(row);
  }
  table.append(body);
  box.append(table);
}

function renderNotes(report) {
  ui.notes.textContent = "";
  const notes = report.run_notes || {};
  const box = el("div", "notes");

  if ((notes.truncations || []).length > 0) {
    box.append(el("h3", null, "Truncations"));
    const list = el("ul");
    for (const truncation of notes.truncations) {
      const text =
        `${truncation.file_id} ${truncation.path}: kept ${truncation.kept_lines} of ` +
        `${truncation.original_lines} lines`;
      list.append(el("li", null, visible(text, 300)));
    }
    box.append(list);
  }

  if ((notes.duplicate_ids || []).length > 0) {
    box.append(el("h3", null, "Duplicate item ids"));
    const list = el("ul");
    for (const id of notes.duplicate_ids) list.append(el("li", null, visible(id, 80)));
    box.append(list);
  }

  renderRoundsTable(box, report.rounds || []);

  if (notes.coverage_notes) {
    box.append(el("h3", null, "Coverage notes"));
    box.append(el("p", null, visible(notes.coverage_notes, 400)));
  }

  if (box.hasChildNodes()) ui.notes.append(box);
}

// ---------------------------------------------------------------------------
// Absence report rendering
//
// Every sentence comes from the core's view model (`absence_view`), built by
// the same Rust code as the text and Markdown reports, so the page cannot
// disagree with them. This section only lays the view out: every string is
// inserted with textContent and passed through `visible` as a second layer,
// and long lists are capped.

function viewText(value, maxChars = 600, singleLine = true) {
  return visible(head(typeof value === "string" ? value : "", maxChars * 4), maxChars, singleLine);
}

function viewList(value) {
  return Array.isArray(value) ? value : [];
}

function renderAbsenceSummary(view) {
  ui.summary.textContent = "";
  const bar = el("div", "summary absence-summary");
  bar.append(el("p", "counts", viewText(view.summary, 400)));

  const complete = view.complete === true;
  bar.append(
    el(
      "p",
      `status status-${complete ? "complete" : "incomplete"}`,
      `Run status: ${viewText(view.status, 20)}`
    )
  );

  if (!complete) {
    const banner = el("div", "banner");
    banner.setAttribute("role", "alert");
    banner.append(el("p", "banner-title", "INCOMPLETE"));
    const list = el("ul");
    for (const reason of viewList(view.incomplete_reasons).slice(0, REASON_CAP)) {
      list.append(el("li", null, viewText(reason, 500)));
    }
    appendMore(list, "li", viewList(view.incomplete_reasons).length, REASON_CAP, view);
    banner.append(list);
    bar.append(banner);
  }

  if (view.scope) bar.append(el("p", "help", viewText(view.scope, 600)));
  if (view.beyond_terms) bar.append(el("p", "help", viewText(view.beyond_terms, 300)));

  ui.summary.append(bar);
}

// "… and 12 more (see the JSON download for all)".
function appendMore(parent, tag, total, cap, view) {
  if (total <= cap) return;
  parent.append(
    el(tag, "more", `… and ${formatNumber(total - cap)} more (${viewText(view.see_all, 200)})`)
  );
}

function renderAbsenceClaims(view) {
  ui.groups.textContent = "";
  const claims = viewList(view.claims);
  if (claims.length === 0) {
    ui.groups.append(el("p", "help", "No claims in this report."));
    return;
  }
  const frag = document.createDocumentFragment();
  claims.forEach((claim, index) => frag.append(renderAbsenceClaim(claim, index, view)));
  ui.groups.append(frag);
}

const VERDICT_CLASSES = {
  PROVEN_ABSENT: "proven-absent",
  FOUND: "found",
  CONTESTED: "contested",
  NOT_RUN: "not-run",
};

function absenceVerdictClass(verdict) {
  return VERDICT_CLASSES[verdict] || "not-run";
}

function verdictChip(claim) {
  return el(
    "span",
    `verdict-chip chip-${absenceVerdictClass(claim.verdict)}`,
    viewText(claim.verdict_label, 20)
  );
}

function renderAbsenceClaim(claim, index, view) {
  const card = el("article", `item absence-card verdict-${absenceVerdictClass(claim.verdict)}`);

  const heading = el("h3", "absence-heading");
  heading.append(verdictChip(claim));
  if (claim.id) heading.append(el("span", "claim-id", ` [${viewText(claim.id, 80)}]`));
  heading.append(document.createTextNode(` ${viewText(claim.statement, 300)}`));
  card.append(heading);

  card.append(el("p", "absence-sentence", viewText(claim.headline, 2000)));
  if (claim.warning) card.append(el("p", "warning weakest", viewText(claim.warning, 300)));

  card.append(renderAccounting(claim, index));

  const terms = el("p", "terms");
  terms.append(el("strong", null, "Terms: "));
  viewList(claim.terms).forEach((term, termIndex) => {
    if (termIndex > 0) terms.append(document.createTextNode(", "));
    terms.append(el("code", null, viewText(term, 80)));
  });
  card.append(terms);

  const reasons = viewList(claim.reasons);
  if (reasons.length > 0) {
    const box = el("section", "absence-reasons-box");
    box.append(el("h4", null, "Why it is NOT RUN"));
    const list = el("ul", "absence-reasons");
    for (const reason of reasons.slice(0, REASON_CAP)) {
      list.append(el("li", null, viewText(reason, 2000)));
    }
    appendMore(list, "li", reasons.length, REASON_CAP, view);
    box.append(list);
    card.append(box);
  }

  for (const group of viewList(claim.groups)) {
    card.append(renderQuoteGroup(group, view));
  }
  card.append(renderUnaccountedPlaces(claim, view));

  if (claim.searched_for) card.append(el("p", "searched-for", viewText(claim.searched_for, 500)));
  if (claim.explanation) card.append(el("p", "explanation", viewText(claim.explanation, 500)));

  const history = viewList(claim.history);
  if (history.length > 0) {
    const details = el("details", "absence-history");
    details.append(el("summary", null, `History (${countOf(history.length, "round", "rounds")})`));
    const list = el("ul");
    for (const line of history.slice(0, REASON_CAP)) list.append(el("li", null, viewText(line, 600)));
    details.append(list);
    card.append(details);
  }

  if (claim.caveat) card.append(el("p", "caveat", viewText(claim.caveat, 200)));
  return card;
}

function renderAccounting(claim, index) {
  const total = Math.max(0, safeLine(claim.occurrences));
  const accounted = Math.max(0, Math.min(safeLine(claim.accounted), total));
  const wrap = el("div", "accounting");
  const id = `accounting-${index}`;
  const label = el("label", "accounting-label", viewText(claim.accounting, 120));
  label.setAttribute("for", id);
  const bar = el("progress");
  bar.id = id;
  bar.max = Math.max(total, 1);
  bar.value = accounted;
  bar.textContent = `${accounted} of ${total}`;
  wrap.append(label, bar);
  return wrap;
}

function renderQuote(item, extraClass, showStance) {
  const quote = el("blockquote", `absence-quote${extraClass ? ` ${extraClass}` : ""}`);
  const where =
    showStance && item.stance
      ? `${viewText(item.stance, 40)} ${viewText(item.place, 240)}`
      : viewText(item.place, 240);
  quote.append(el("p", "where", where));
  if (item.note) quote.append(el("p", "mention-note", viewText(item.note, 400)));
  if (item.quote) {
    const pre = el("pre", "quote");
    pre.textContent = viewText(item.quote, 600, false);
    quote.append(pre);
  }
  const problems = viewList(item.problems);
  if (problems.length > 0) {
    const list = el("ul", "check-reasons");
    for (const problem of problems) list.append(el("li", null, viewText(problem, 600)));
    quote.append(list);
  }
  return quote;
}

const GROUP_CLASSES = {
  asserting: { section: "absence-quotes", quote: "" },
  denying: { section: "absence-quotes", quote: "" },
  beyond_terms: { section: "absence-beyond", quote: "beyond" },
  unrelated: { section: "absence-unrelated", quote: "" },
  did_not_check_out: { section: "absence-quotes absence-failed", quote: "not-counted-quote" },
};

function renderQuoteGroup(group, view) {
  const items = viewList(group.items);
  if (items.length === 0) return document.createDocumentFragment();
  const classes = GROUP_CLASSES[group.key] || { section: "absence-quotes", quote: "" };
  const title = `${viewText(group.title, 80)} (${formatNumber(items.length)})`;
  const cap = group.key === "unrelated" ? UNRELATED_CAP : QUOTE_CAP;

  const frag = document.createDocumentFragment();
  const showStance = group.key === "beyond_terms" || group.key === "did_not_check_out";
  for (const item of items.slice(0, cap)) frag.append(renderQuote(item, classes.quote, showStance));
  appendMore(frag, "p", items.length, cap, view);

  if (group.key === "unrelated") {
    const details = el("details", classes.section);
    details.append(el("summary", null, title));
    details.append(frag);
    return details;
  }
  const section = el("section", classes.section);
  section.append(el("h4", null, title));
  if (group.key === "beyond_terms") {
    section.append(el("p", "help", "These are what a keyword search cannot find."));
  }
  section.append(frag);
  return section;
}

function renderUnaccountedPlaces(claim, view) {
  const items = viewList(claim.unaccounted);
  if (items.length === 0) return document.createDocumentFragment();

  const section = el("section", "absence-unaccounted");
  section.append(
    el("h4", null, `Places not explained by a checked quote (${formatNumber(items.length)})`)
  );
  const list = el("ul");
  const frag = document.createDocumentFragment();
  for (const item of items.slice(0, UNACCOUNTED_CAP)) frag.append(el("li", null, viewText(item, 240)));
  appendMore(frag, "li", items.length, UNACCOUNTED_CAP, view);
  list.append(frag);
  section.append(list);
  return section;
}

function renderAbsenceNotes(view) {
  ui.notes.textContent = "";
  const box = el("div", "notes absence-notes");

  const passes = viewList(view.passes);
  if (passes.length > 0) {
    box.append(el("h3", null, "Repair passes"));
    const list = el("ul");
    for (const line of passes) list.append(el("li", null, viewText(line, 600)));
    box.append(list);
  }

  if (view.coverage_notes) box.append(el("p", "coverage-notes", viewText(view.coverage_notes, 500)));

  const runNotes = viewList(view.run_notes);
  if (runNotes.length > 0) {
    box.append(el("h3", null, "Run notes"));
    const list = el("ul");
    for (const note of runNotes.slice(0, UNRELATED_CAP)) list.append(el("li", null, viewText(note, 500)));
    appendMore(list, "li", runNotes.length, UNRELATED_CAP, view);
    box.append(list);
  }

  const skipped = viewList(view.skipped);
  if (skipped.length > 0) {
    const details = el("details", "absence-skipped");
    details.append(el("summary", null, `Skipped paths (${formatNumber(skipped.length)})`));
    const list = el("ul");
    const frag = document.createDocumentFragment();
    for (const line of skipped.slice(0, UNRELATED_CAP)) frag.append(el("li", null, viewText(line, 400)));
    appendMore(frag, "li", skipped.length, UNRELATED_CAP, view);
    list.append(frag);
    details.append(list);
    box.append(details);
  }

  if (view.what_this_proves) {
    box.append(el("h3", null, "What this proves"));
    box.append(el("p", null, viewText(view.what_this_proves, 1000)));
  }

  ui.notes.append(box);
}

// ---------------------------------------------------------------------------
// Downloads and demos

function download(text, filename, type) {
  if (!text) return;
  const blob = new Blob([text], { type: `${type};charset=utf-8` });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = filename;
  document.body.append(anchor);
  anchor.click();
  anchor.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

async function fetchText(url) {
  const response = await fetch(url, { cache: "no-cache" });
  if (!response.ok) throw new Error(`${url} returned HTTP ${response.status}`);
  return response.text();
}

const MAX_DEMO_REPAIRS = 16;
const REPAIR_NAME = /^repair-([1-9][0-9]*)\.json$/;

// Round numbers as digit strings, compared without losing precision on very
// long ones.
function compareRounds(left, right) {
  if (left.length !== right.length) return left.length < right.length ? -1 : 1;
  if (left === right) return 0;
  return left < right ? -1 : 1;
}

// The repair rounds of a demo, from the manifest tools/stage-web.sh writes.
// The page never probes for repair-N.json: a wrong guess used to replay a
// demo silently without its repair rounds (review fix R7).
function repairNamesFromManifest(text, name) {
  const malformed = (why) =>
    new Error(
      `The ${name} demo's repairs.json is malformed: ${why}. ` +
        "Re-stage the site with tools/stage-web.sh."
    );
  let list;
  try {
    list = JSON.parse(text);
  } catch {
    throw malformed("it is not valid JSON");
  }
  if (!Array.isArray(list)) throw malformed("it is not a JSON array");
  if (list.length > MAX_DEMO_REPAIRS) {
    throw malformed(`it lists ${list.length} files, more than the ${MAX_DEMO_REPAIRS} allowed`);
  }
  const names = [];
  let previous = "";
  for (const entry of list) {
    if (typeof entry !== "string") {
      throw malformed(`entry ${names.length + 1} is not a string`);
    }
    const match = REPAIR_NAME.exec(entry);
    if (!match) {
      throw malformed(`"${visible(entry, 80)}" is not a repair file name like repair-2.json`);
    }
    const round = match[1];
    if (round === "1") {
      throw malformed(`${visible(entry, 80)} names round 1, but round 1 is response.json`);
    }
    if (previous !== "" && compareRounds(round, previous) <= 0) {
      throw malformed(`${visible(entry, 80)} is out of order; rounds must strictly increase`);
    }
    previous = round;
    names.push(entry);
  }
  return names;
}

async function loadDemo() {
  const name = ui.demo.value;
  if (!name) return;
  setProgress(`Loading the ${name} demo…`);
  try {
    const base = DEMO_BASE[name] || `./demo/${name}`;
    const manifest = fetchText(`${base}/repairs.json`).catch((error) => {
      throw new Error(
        `The ${name} demo has no usable repairs.json (${errorReason(error)}). ` +
          "Re-stage the site with tools/stage-web.sh."
      );
    });
    const [bundleText, responseText, manifestText] = await Promise.all([
      fetchText(`${base}/bundle.json`),
      fetchText(`${base}/response.json`),
      manifest,
    ]);

    const repairs = [];
    // Round 1 is the original audit (response.json); saved repair rounds are
    // numbered from 2, as the CLI writes them. Review fix R7: starting at 1
    // hit a 404 and silently replayed without any repair round. The list comes
    // from repairs.json, written by tools/stage-web.sh, so the page never
    // probes for files that are not there.
    for (const repairName of repairNamesFromManifest(manifestText, name)) {
      let text;
      try {
        text = await fetchText(`${base}/${repairName}`);
      } catch (error) {
        throw new Error(
          `${repairName} is listed in repairs.json but could not be loaded ` +
            `(${errorReason(error)}). Re-stage the site with tools/stage-web.sh.`
        );
      }
      try {
        repairs.push(JSON.parse(text));
      } catch {
        throw new Error(
          `${repairName} is not valid JSON. Re-stage the site with tools/stage-web.sh.`
        );
      }
    }

    if (name === "absence") {
      try {
        const bundle = JSON.parse(bundleText);
        state.fileIndex = Array.isArray(bundle.files) ? bundle.files : [];
      } catch {
        state.fileIndex = [];
      }
      let maxOccurrences = DEFAULT_MAX_OCCURRENCES;
      try {
        const saved = JSON.parse(responseText);
        const value = saved && saved.meta ? saved.meta.max_occurrences : undefined;
        if (Number.isFinite(Number(value)) && Number(value) >= 1) {
          maxOccurrences = Math.trunc(Number(value));
        }
      } catch {
        // The core reports a bad saved response; the default cap is fine.
      }
      showReport(
        absence_replay_run(bundleText, responseText, JSON.stringify(repairs), maxOccurrences),
        "absence"
      );
    } else {
      showReport(replay_run(bundleText, responseText, JSON.stringify(repairs)), "audit");
    }
    setProgress(`Demo "${name}" replayed. No API call was made.`);
  } catch (error) {
    setProgress(`Could not load the ${name} demo: ${errorReason(error)}`);
  }
}

// ---------------------------------------------------------------------------
// Wiring

function updateModeHelp() {
  ui.modeHelp.textContent = MODE_HELP[state.mode] || "";
}

function applyModeUi() {
  const isAbsence = state.mode === "absence";
  ui.absenceClaimsPanel.hidden = !isAbsence;
  ui.absencePreview.hidden = !isAbsence;
  ui.absenceRunOptions.hidden = !isAbsence;
  // Review fix R40: absence never truncates, so it offers no such option.
  ui.allowTruncate.closest(".field").hidden = isAbsence;
  if (isAbsence) ui.allowTruncate.checked = false;
  ui.estimate.hidden = isAbsence;
  ui.claimsHelp.textContent = isAbsence ? ABSENCE_CLAIMS_HELP : GENERIC_CLAIMS_HELP;
  ui.run.textContent = isAbsence ? "Prove absence with Savant" : "Audit with Savant";
  if (!isAbsence) {
    ui.absencePreview.textContent = "";
    setClaimsBlocked(false, "");
  }
  updateModeHelp();
}

function wireEvents() {
  ui.mode.addEventListener("change", () => {
    state.mode = ui.mode.value;
    applyModeUi();
    regenerateNonce();
    refreshEstimate();
  });

  ui.claimsFiles.addEventListener("change", () => importFiles("claims", ui.claimsFiles));
  ui.claimsFolder.addEventListener("change", () => importFiles("claims", ui.claimsFolder));
  ui.evidenceFiles.addEventListener("change", () => importFiles("evidence", ui.evidenceFiles));
  ui.evidenceFolder.addEventListener("change", () => importFiles("evidence", ui.evidenceFolder));
  ui.claimsText.addEventListener("input", refreshEstimate);

  ui.apiKey.addEventListener("input", () => {
    state.apiKey = ui.apiKey.value.trim();
  });

  ui.allowTruncate.addEventListener("change", refreshEstimate);
  ui.maxOccurrences.addEventListener("change", refreshEstimate);
  ui.maxOccurrences.addEventListener("input", refreshEstimate);
  ui.repairRounds.addEventListener("change", () => {
    ui.repairRounds.value = String(repairRoundsValue());
  });
  ui.run.addEventListener("click", runAudit);
  ui.cancel.addEventListener("click", cancelRun);

  ui.downloadMd.addEventListener("click", () =>
    download(state.markdown, "savant-verify-report.md", "text/markdown")
  );
  ui.downloadJson.addEventListener("click", () =>
    download(state.reportJson, "savant-verify-report.json", "application/json")
  );

  ui.demo.addEventListener("change", loadDemo);
}

async function main() {
  wireEvents();
  applyModeUi();
  renderFileCounts();

  try {
    await init();
    coreReady = true;
    ui.version.textContent = `v${version()}`;
    refreshEstimate();
  } catch (error) {
    setProgress(
      `Could not load the WebAssembly core: ${errorReason(error)}. ` +
        "Build it with: wasm-pack build crates/web --target web --out-dir ../../web/pkg"
    );
  }
}

main();
=== END FILE ===

Notes: `tools/stage-web.sh` validates a whole mode before touching its staged directory (missing `bundle.json`/`response.json`, bad repair names), writes `repairs.json` in numeric round order, and prints a per-mode summary. The workflow change is limited to the copy loop, replaced by `tools/stage-web.sh web`. In `web/app.js` only the demo loader changed: the manifest is fetched with the bundle and response, validated before any repair file is requested, and each listed file is fetched in order; `fetchOptionalText` is gone since nothing else used it.
