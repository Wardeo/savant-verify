# Savant exchange 017: 017-vscode-quote-marks

- When (UTC): 2026-12-16T21:38:38+00:00
- Model: subq-savant-1.4
- HTTP: 200
- Seconds: 698.1
- finish_reason: stop
- Usage: `{"prompt_tokens": 73640, "completion_tokens": 53488, "total_tokens": 127128, "prompt_tokens_details": {"cached_tokens": 0}, "completion_tokens_details": {"reasoning_tokens": 25498}}`
- Timing: `{"first_reasoning_s": 429.4, "first_content_s": 429.4, "total_s": 698.1}`
- Files written from reply: vscode/quote-marks.js, vscode/package.json, vscode/README.md, vscode/extension.js

## Prompt

Bring the VS Code extension's report panel to parity with the browser app's citation view, link the absence panel's places to their lines, and give each verdict label its color. The extension (`vscode/extension.js`, `vscode/package.json`, `vscode/README.md`), its end-to-end test (`vscode/test/suite.js`), the browser app (`web/app.js`, whose "Cited lines and quote marking" section is the reference) and the core's citation check (`crates/core/src/verify.rs`) are attached.

Hold this to the same high bar for UX, UI and security as before: a contest judge opens a recorded demo, reads the panel for a minute, and decides. Everything they see must be correct, readable in light and dark themes, and safe.

## What a judge sees today (the problems)

- Q1. In the report panel (transcript, drift, story), each Source and Evidence citation shows Savant's quote as a plain block. Since PR #9 the browser shows the **cited lines from the file itself, with real line numbers, and marks the quoted words inside them** (`renderCitation`, `markRanges`, `renderCitedLines` in `web/app.js`), using the same normalization and token-boundary rule as `verify.rs`. The panel has none of that, so the reader cannot see the quote sitting in its real context.
- Q2. In the absence panel, every quoted place (`rg/FAQ.md:594 (F4)`) is plain text. Audit-mode locations became buttons in call 016; absence places were left as text because the core's view model gives places as strings only.
- Q3. The verdict line of each card ("Verdict: CONTRADICTED") renders in the plain foreground color; only the count tiles and the card's thin left border carry the verdict color. In the light theme it reads as plain black.

What already works and must keep working exactly as today: everything the attached `suite.js` checks (92 checks from earlier calls), the one reused panel, the location buttons and their `open` message validation, the R9 and R10 rules, the strict CSP, `visible()`, and absence mode's rule that the extension never writes a sentence of its own about a verdict.

## What to build

### Q1. Cited lines with the quote marked

**A pure module.** Add `vscode/quote-marks.js`: CommonJS, no `vscode` import, no dependencies, so the extension and its tests can both `require` it. Port the browser's functions faithfully (same rules, same results), with a comment pointing at `verify.rs` and `web/app.js`:
- `splitLines(text)`: Rust's `str::lines()`: split on `\n`, drop a trailing `\r` before a line feed, no empty last line for a final newline, `[]` for `""`; a lone `\r` not before `\n` stays in the line.
- `markRanges(rawText, quote)`: returns `[[start, end]]` (UTF-16 offsets into `rawText`, end exclusive) for the **first** token-boundary occurrence of the whitespace-normalized quote in the whitespace-normalized text, mapped back to raw offsets (so a match may span lines and skip the whitespace between them), or `[]` when not found or the quote is empty. Whitespace is Rust's `char::is_whitespace` (including U+0085, U+00A0, U+1680, U+2000–U+200A, U+2028, U+2029, U+202F, U+205F, U+3000); "word" characters for the boundary rule are `char::is_alphanumeric`, as `/[\p{Alphabetic}\p{N}]/u` in the browser. Matching is case-sensitive. Example: `markRanges("a  b\n  c", "b c")` is `[[3, 8]]`; `markRanges("contest", "test")` is `[]`; `markRanges("cargo test --all", "test")` has one range.
- `stripLineNumberPrefixes(quote)`: as in the browser (used when the check reports `stripped_line_numbers`).
- `citedBlock(fileText, lineStart, lineEnd, quote, strippedLineNumbers)`: returns `null` unless `lineStart` and `lineEnd` are integers with `1 <= lineStart <= lineEnd <= splitLines(fileText).length` and the range is at most 41 lines (the core refuses longer ranges). Otherwise it joins the cited lines with `\n`, strips line-number prefixes from the quote when `strippedLineNumbers` is true, runs `markRanges`, and returns
  `{ start_line, marked, lines: [ { number, segments: [ { text, marked } ] } ] }`
  with one entry per cited line (`number` is the real 1-based line number), each line split into its unmarked and marked segments in order (a line with no mark is one unmarked segment; empty segments are left out, so an empty line has `segments: []`), and `marked` true when a range was found. Segment text here is **raw** (no sanitizing); the module only splits. Split the file once per call; callers cache (below).
  Export exactly `splitLines`, `markRanges`, `stripLineNumberPrefixes`, `citedBlock`. Add `quote-marks.js` to `files` in `vscode/package.json`.

**In the extension.** The panel never receives whole files (the largest bundle is 6.9 MB). Instead, when a transcript, drift or story report is shown (replay, demo or live audit), the extension builds the cited blocks in the extension host and posts them with the report:
- The message becomes `{ type: "report", report, markdown, cited }`, where `cited` is an array **parallel to `report.items`**: `cited[i] = { source: Block|null, evidence: [Block|null, …] }`, one evidence entry per `report.items[i].evidence` entry. A Block is `citedBlock(...)` for that citation's file text (from the bundle: `bundle.files[].text` by `id`; for a live audit, `prepared.bundle.files`), or `null` when the file is unknown, the range is not sane, or the citation has no `check`.
- Before posting, pass **every segment's text** through `visible(text, 400, false)` with a per-line budget of 400 characters, exactly as the browser's `appendCitedSegment` does (split first, then sanitize each segment, so marks stay aligned). Never post raw text.
- Cache split lines per file id for the report being built; do not re-split a file per citation.
- Pass the bundle files to the panel code explicitly (for example `showReportPanel(context, reportJson, report, title, bundleFiles)`); keep `replayFolder` as the one replay path.

**In the webview.** In `citationBlock`, keep the location `<button class="loc">` from call 016, then:
- when the citation's Block exists, render a `<pre class="cited-lines">`: per line, a line-number `<span class="line-number" aria-hidden="true">` (right-aligned, `user-select: none`, `var(--vscode-editorLineNumber-foreground)`) and the segments as text nodes and `<mark>` elements created with `document.createElement` and `textContent`; lines separated by `"\n"` text nodes; the `<pre>` scrolls horizontally inside itself (`overflow-x: auto`) and never widens the panel;
- when the Block exists but `marked` is false and the check passed, add a muted note "(could not mark the quote here; the core's check passed)";
- keep Savant's quote block (`pre.quote`) only when there is no Block or nothing was marked, labelled "Savant's quote (not found in these lines):" when a Block exists, and as today when none does;
- style `<mark>` with theme colors that read in light and dark: `background: var(--vscode-editor-findMatchHighlightBackground)`, `color: var(--vscode-editor-foreground)`, plus `outline: 1px solid var(--vscode-editor-findMatchBorder, transparent)` and a 1 px underline so it survives themes with a transparent highlight; in `@media (forced-colors: active)` use `Mark`/`MarkText` and keep the underline.
- Absence mode is unchanged by Q1 (its quotes stay as they are).

### Q2. Absence places become location buttons

- When an absence report is shown, the extension builds `links`: an object **keyed by the exact place string the core's view uses** (`view.claims[].groups[].items[].place`), whose value is `{ file, line_start, line_end }` from the raw report's mention (`report.claims[].mentions[].mention`). Build each key the way the core does (`crates/core/src/absence_render.rs`, `fn location`): `${path}:${lines} (${file})` where `lines` is `line_start` when start equals end, else `${line_start}-${line_end}`, and `path` is the `file_index` path for that id. Only add a key when the line numbers are integers with `1 <= line_start <= line_end` and the id is in `file_index`; then **keep only keys that occur among the view's places** (if a path needed cleaning and the strings differ, that place simply stays text). Use `Object.create(null)` or a `Map` converted with `Object.fromEntries` so no key can collide with `Object.prototype`.
- Post it with the view: `{ type: "absence", view, markdown, totals, links }`, and store the absence report's `file_index` as the panel's current file index (today it is `[]`), so the existing `open` handler accepts these ids under exactly the same validation.
- In the webview, in `renderAbsenceClaim`, when `links` has the item's place (`Object.prototype.hasOwnProperty.call(links, place)`), render the place as the same `<button type="button" class="loc">` as audit locations, with the same visible text, posting `{ type: "open", file, line_start, line_end }`. Places in "Places not explained by a checked quote" and in reasons stay text.

### Q3. The verdict label carries its color, next to its words

- In audit cards, render the verdict line as `Verdict: ` followed by a chip `<span class="verdict-chip v-…">CONTRADICTED</span>` (the same chip as absence cards), and keep "(downgraded from …)" as plain text after it.
- Make the chip visibly colored in both themes **without lowering text contrast**: the chip's text stays `var(--vscode-foreground)` (bold), its border is 1px solid `var(--verdict-color)`, and it gets a solid 0.6em square swatch in `var(--verdict-color)` before the label (a `::before` pseudo-element with `background: var(--verdict-color)`, `display: inline-block`, margin-right 0.35em, `vertical-align: middle`). Do not color the label text itself with the warning color: VS Code's light-theme warning foreground is below 4.5:1 on white. Apply the same chip to absence cards (they already use `.verdict-chip`) and keep the count tiles as they are.
- In `@media (forced-colors: active)`, the swatch uses `CanvasText` and the chip border stays visible.

### README

In `vscode/README.md` "What you are looking at", add one bullet each for the cited lines with the quote marked (the same rule as the check; presentation only, never changes a verdict), the absence place buttons, and the colored verdict chip next to the written label. Keep the rest accurate.

## Rules

- Change only files under `vscode/`. Nothing under `crates/`, `demo/`, `web/`, `tools/` or `.github/`. The Rust core, its WebAssembly binding and every report stay byte-identical. The marks are presentation only: never change a verdict, a count, a check result or the Markdown report.
- `extension.js` and `quote-marks.js` stay plain CommonJS, no dependencies, no build step.
- The webview keeps the CSP exactly as it is; no inline event handlers, no `style` attributes, no `innerHTML`/`insertAdjacentHTML`/`outerHTML`/`document.write`; every outside string through `textContent` (segments arrive already sanitized; still use `textContent`).
- The `open` handler's validation is unchanged: an id from the current report's `file_index`, integer lines, never a path from the webview.
- The attached `vscode/test/suite.js` already contains the acceptance checks for this work (the `quoteMarkChecks` function, written before this call, plus everything before it). Do not change the test file; make the extension pass it. Read it closely: it requires `quote-marks.js` from the extension folder and calls `citedBlock` on all four audit demos' bundles, it wraps `vscode.window.createWebviewPanel` in a Proxy to capture what the extension posts (so create the panel through `vscode.window.createWebviewPanel` and post through `panel.webview.postMessage`), and it checks `cited` and `links` in the posted messages.

Return complete files for `vscode/extension.js`, `vscode/quote-marks.js`, `vscode/package.json` and `vscode/README.md`. After the file blocks, add a short note: anything a reviewer should look at, and any place where you had to choose between two readings of this prompt.


Context files sent: vscode/extension.js, vscode/package.json, vscode/README.md, vscode/test/suite.js, web/app.js, crates/core/src/verify.rs

## Reply

=== FILE: vscode/quote-marks.js ===
"use strict";

// Quote marking for the report panel.
//
// This is a faithful port of the presentation helpers in web/app.js, which
// mirror crates/core/src/verify.rs: normalize_whitespace,
// contains_on_token_boundary and strip_line_number_prefixes. It is
// presentation only: a mark never changes a verdict, a count or a check.

const WORD_CHAR = /[\p{Alphabetic}\p{N}]/u;

function isRustWhitespaceCode(code) {
  return (
    (code >= 0x09 && code <= 0x0d) ||
    code === 0x20 ||
    code === 0x85 ||
    code === 0xa0 ||
    code === 0x1680 ||
    (code >= 0x2000 && code <= 0x200a) ||
    code === 0x2028 ||
    code === 0x2029 ||
    code === 0x202f ||
    code === 0x205f ||
    code === 0x3000
  );
}

// Rust's str::lines(): split on \n, drop a trailing \r before a line feed, and
// do not add an empty last line for a final newline. A lone \r stays.
function splitLines(text) {
  const value = typeof text === "string" ? text : String(text === undefined || text === null ? "" : text);
  if (value === "") return [];
  const parts = value.split("\n");
  const endsWithNewline = value.endsWith("\n");
  if (endsWithNewline) parts.pop();
  return parts.map((line, index) => {
    const isLastWithoutNewline = !endsWithNewline && index === parts.length - 1;
    if (!isLastWithoutNewline && line.endsWith("\r")) return line.slice(0, -1);
    return line;
  });
}

function isWordChar(ch) {
  return typeof ch === "string" && ch !== "" && WORD_CHAR.test(ch);
}

function codePointBefore(text, index) {
  if (index <= 0) return "";
  const low = text.charCodeAt(index - 1);
  if (low >= 0xdc00 && low <= 0xdfff && index >= 2) {
    const high = text.charCodeAt(index - 2);
    if (high >= 0xd800 && high <= 0xdbff) return text.slice(index - 2, index);
  }
  return text.slice(index - 1, index);
}

function codePointAfter(text, index) {
  if (index >= text.length) return "";
  const first = text.charCodeAt(index);
  if (first >= 0xd800 && first <= 0xdbff && index + 1 < text.length) {
    const low = text.charCodeAt(index + 1);
    if (low >= 0xdc00 && low <= 0xdfff) return text.slice(index, index + 2);
  }
  return text.slice(index, index + 1);
}

// Rust's normalize_whitespace, keeping where each normalized code unit came
// from so a match can be mapped back to raw UTF-16 offsets.
function normalizeWithMap(input) {
  const text = typeof input === "string" ? input : String(input === undefined || input === null ? "" : input);
  let normalized = "";
  const starts = [];
  const ends = [];
  let pendingStart = -1;
  let pendingEnd = -1;
  let index = 0;

  for (const ch of text) {
    const code = ch.codePointAt(0);
    const length = ch.length;
    if (isRustWhitespaceCode(code)) {
      if (normalized.length > 0) {
        if (pendingStart < 0) pendingStart = index;
        pendingEnd = index + length;
      }
    } else {
      if (pendingStart >= 0) {
        normalized += " ";
        starts.push(pendingStart);
        ends.push(pendingEnd);
        pendingStart = -1;
        pendingEnd = -1;
      }
      const rawStart = index;
      normalized += ch;
      for (let offset = 0; offset < length; offset += 1) {
        starts.push(rawStart);
        ends.push(rawStart + length);
      }
    }
    index += length;
  }
  return { text: normalized, starts, ends };
}

function findBoundaryOccurrence(haystack, needle) {
  if (!needle) return -1;
  const chars = Array.from(needle);
  const firstIsWord = isWordChar(chars[0]);
  const lastIsWord = isWordChar(chars[chars.length - 1]);

  let from = 0;
  while (from <= haystack.length - needle.length) {
    const at = haystack.indexOf(needle, from);
    if (at < 0) return -1;
    const before = codePointBefore(haystack, at);
    const after = codePointAfter(haystack, at + needle.length);
    const beforeOk = !firstIsWord || !before || !isWordChar(before);
    const afterOk = !lastIsWord || !after || !isWordChar(after);
    if (beforeOk && afterOk) return at;
    from = at + 1;
  }
  return -1;
}

// [[start, end]] in UTF-16 offsets into rawText, end exclusive, for the first
// token-boundary occurrence of the whitespace-normalized quote.
function markRanges(rawText, quote) {
  const haystack = normalizeWithMap(rawText);
  const needle = normalizeWithMap(quote).text;
  if (!needle) return [];

  const at = findBoundaryOccurrence(haystack.text, needle);
  if (at < 0) return [];
  const last = at + needle.length - 1;
  const start = haystack.starts[at];
  const end = haystack.ends[last];
  if (!Number.isInteger(start) || !Number.isInteger(end) || end <= start) return [];
  return [[start, end]];
}

function stripLineNumberPrefixes(quote) {
  const lines = String(quote === undefined || quote === null ? "" : quote).split("\n");
  let stripped = false;
  const out = lines.map((line) => {
    const tab = line.indexOf("\t");
    if (tab > 0) {
      const prefix = line.slice(0, tab);
      if (/^[0-9]+$/.test(prefix)) {
        stripped = true;
        return line.slice(tab + 1);
      }
    }
    return line;
  });
  return { quote: out.join("\n"), stripped };
}

function citedBlock(fileText, lineStart, lineEnd, quote, strippedLineNumbers) {
  const lines = splitLines(fileText);
  if (!Number.isInteger(lineStart) || !Number.isInteger(lineEnd)) return null;
  if (!(lineStart >= 1 && lineStart <= lineEnd && lineEnd <= lines.length)) return null;
  // The core refuses a range wider than 40 lines past its start (41 in all).
  if (lineEnd - lineStart > 40) return null;

  const cited = lines.slice(lineStart - 1, lineEnd);
  let wanted = typeof quote === "string" ? quote : "";
  if (strippedLineNumbers) wanted = stripLineNumberPrefixes(wanted).quote;

  const rawText = cited.join("\n");
  const ranges = markRanges(rawText, wanted);

  let offset = 0;
  const outLines = cited.map((line, index) => {
    const lineStartOffset = offset;
    const lineEndOffset = offset + line.length;
    const local = [];
    for (const [rangeStart, rangeEnd] of ranges) {
      const from = Math.max(rangeStart, lineStartOffset);
      const to = Math.min(rangeEnd, lineEndOffset);
      if (to > from) local.push([from - lineStartOffset, to - lineStartOffset]);
    }

    const segments = [];
    if (line.length > 0) {
      let cursor = 0;
      for (const [start, end] of local) {
        if (start > cursor) segments.push({ text: line.slice(cursor, start), marked: false });
        if (end > start) segments.push({ text: line.slice(start, end), marked: true });
        cursor = Math.max(cursor, end);
      }
      if (cursor < line.length) segments.push({ text: line.slice(cursor), marked: false });
    }

    offset = lineEndOffset + 1;
    return { number: lineStart + index, segments };
  });

  return { start_line: lineStart, marked: ranges.length > 0, lines: outLines };
}

module.exports = {
  splitLines,
  markRanges,
  stripLineNumberPrefixes,
  citedBlock,
};

=== END FILE ===

=== FILE: vscode/package.json ===
{
  "name": "savant-verify",
  "displayName": "Savant Verify",
  "description": "Audit claims against evidence with Savant, then check every citation with deterministic code.",
  "version": "0.1.0",
  "publisher": "wardeo",
  "license": "Apache-2.0",
  "repository": {
    "type": "git",
    "url": "https://github.com/Wardeo/savant-verify"
  },
  "engines": {
    "vscode": "^1.90.0"
  },
  "categories": [
    "Other"
  ],
  "activationEvents": [
    "onStartupFinished",
    "onCommand:savantVerify.setKey",
    "onCommand:savantVerify.audit",
    "onCommand:savantVerify.demo",
    "onCommand:savantVerify.replay",
    "onCommand:savantVerify.clear"
  ],
  "main": "./extension.js",
  "files": [
    "extension.js",
    "quote-marks.js",
    "wasm/**",
    "demos/**",
    "walkthrough/**"
  ],
  "scripts": {
    "vscode:prepublish": "node scripts/bundle-demos.js"
  },
  "contributes": {
    "commands": [
      {
        "command": "savantVerify.setKey",
        "title": "Savant Verify: Set SubQ API Key"
      },
      {
        "command": "savantVerify.audit",
        "title": "Savant Verify: Audit\u2026"
      },
      {
        "command": "savantVerify.demo",
        "title": "Savant Verify: Open a Recorded Demo (no key needed)"
      },
      {
        "command": "savantVerify.replay",
        "title": "Savant Verify: Open Saved Run\u2026"
      },
      {
        "command": "savantVerify.clear",
        "title": "Savant Verify: Clear Findings"
      },
      {
        "command": "savantVerify.menu",
        "title": "Savant Verify: Menu"
      }
    ],
    "walkthroughs": [
      {
        "id": "savantVerify.start",
        "title": "Get started with Savant Verify",
        "description": "See a recorded demo, read a finding, then audit your own files.",
        "steps": [
          {
            "id": "demo",
            "title": "See a recorded demo",
            "description": "A recorded demo is a saved run: Savant's audit and the checked report, replayed with no network call. It needs no API key.\n[Open a recorded demo](command:savantVerify.demo)",
            "media": {
              "markdown": "walkthrough/demo.md"
            }
          },
          {
            "id": "finding",
            "title": "Read a finding",
            "description": "Red is CONTRADICTED (or FOUND), yellow is NOT RUN (or CONTESTED), blue is VERIFIED (or PROVEN ABSENT). Hover a squiggle or open the Problems panel. NOT RUN is never a pass.",
            "media": {
              "markdown": "walkthrough/finding.md"
            }
          },
          {
            "id": "audit",
            "title": "Audit your own files",
            "description": "Set a SubQ API key, then run an audit on your claims and evidence.\n[Set a key](command:savantVerify.setKey)\n[Run an audit](command:savantVerify.audit)",
            "media": {
              "markdown": "walkthrough/audit.md"
            }
          }
        ]
      }
    ],
    "configuration": {
      "title": "Savant Verify",
      "properties": {
        "savantVerify.model": {
          "type": "string",
          "default": "subq-savant-1.4",
          "description": "Model name sent to the SubQ API."
        },
        "savantVerify.effort": {
          "type": "string",
          "enum": [
            "low",
            "high",
            "max"
          ],
          "default": "high",
          "description": "Reasoning effort for the audit call."
        },
        "savantVerify.maxInputTokens": {
          "type": "number",
          "default": 3600000,
          "description": "Input token budget. The estimate is deliberately pessimistic: ceil(chars / 2)."
        },
        "savantVerify.repairRounds": {
          "type": "number",
          "default": 1,
          "minimum": 0,
          "maximum": 3,
          "description": "Repair rounds after the first audit (0 disables)."
        },
        "savantVerify.maxOccurrences": {
          "type": "number",
          "default": 300,
          "minimum": 1,
          "description": "Absence mode: the most places one claim's terms may occur before the claim is NOT RUN. Every occurrence is still listed in the JSON report."
        },
        "savantVerify.baseUrl": {
          "type": "string",
          "default": "https://api.subq.ai/v1",
          "description": "Base URL of the OpenAI-compatible API."
        }
      }
    }
  },
  "capabilities": {
    "untrustedWorkspaces": {
      "supported": true
    },
    "virtualWorkspaces": false
  }
}

=== END FILE ===

=== FILE: vscode/README.md ===
# Savant Verify

Audit claims against evidence with Savant, then let deterministic code check every citation. The trust rules come from `savant-verify-core`, compiled to WebAssembly; nothing is reimplemented in JavaScript.

## Try it in a minute (no key)

1. Install the packaged extension: `code --install-extension savant-verify.vsix`. Or open the Extensions view, choose `…` → **Install from VSIX…**, and pick the file.
2. Click **Savant Verify** in the status bar, then **Open a Recorded Demo…**, and pick one of the five demos. You can also run **Savant Verify: Open a Recorded Demo (no key needed)** from the Command Palette, or follow the **Get started with Savant Verify** walkthrough.
3. Read the report panel, then hover a squiggle or open the Problems panel.

A recorded demo is a saved run: the bundle Savant audited and the reply it gave, replayed and re-checked by the same code. It needs no API key and makes no network call.

## What you are looking at

- **Red** is CONTRADICTED (or FOUND in absence mode). **Yellow** is NOT RUN (or CONTESTED). **Blue** is VERIFIED (or PROVEN ABSENT). Every verdict also has its label in words, so color is never the only signal.
- **NOT RUN is never a pass.** It means the citation could not be checked, so the claim is still open.
- Hover a squiggle to see the finding and links to its evidence lines. The Problems panel lists the same findings.
- In the report panel, a Source or Evidence location is a button: click it, or press Enter or Space, to open that line. Count tiles summarize the verdicts; the counts line and run status below them are the precise record.
- Each Source and Evidence citation also shows the cited lines from the file itself, with real line numbers, and marks the quoted words inside them. The mark follows the same normalization and token-boundary rule as the citation check; it is presentation only and never changes a verdict.
- In an absence report, a quoted place is a button too when the report can place it: click it to open those lines. Places not explained by a checked quote, and places in reasons, stay plain text.
- The verdict label on a card sits in a chip: its border and square swatch carry the verdict color, while the label text stays the normal readable foreground color in light and dark themes.
- A finding goes on your workspace file only when its text is exactly what Savant read. Otherwise it goes on a read-only copy of the bundled text.

## Commands

- **Savant Verify: Open a Recorded Demo (no key needed)** (`savantVerify.demo`) — replay one of the five recorded runs that ship with the extension. With no argument it shows a picker.
- **Savant Verify: Set SubQ API Key** (`savantVerify.setKey`) — stores the key in VS Code Secret Storage (never in settings).
- **Savant Verify: Audit…** (`savantVerify.audit`) — pick a mode, claims files or folders, evidence files or folders, then run the audit.
- **Savant Verify: Open Saved Run…** (`savantVerify.replay`) — replay a saved `bundle.json` + `response.json` (and any `repair-N.json`) with no network call.
- **Savant Verify: Clear Findings** (`savantVerify.clear`) — clears the published diagnostics.
- **Savant Verify: Menu** (`savantVerify.menu`) — the status-bar menu with all of the above.

## Modes

- **transcript** — the agent transcript against git log, PR records and CI logs.
- **drift** — design docs, ADRs and README against the source code.
- **story** — the Definition of Done against PR diffs, reviews and CI logs.
- **absence** — negative claims over a whole record, such as "no document still calls ADR-0022 proposed".

## Absence mode

Audit… with **absence** asks for exactly one claims file, then for the evidence files or folders. A claims file is Markdown:

```
## A1 No document still calls ADR-0022 proposed
terms: ADR-0022 | Neo4j pivot
```

Each claim needs a `terms:` line right under its heading. Problems in the claims file are marked on their lines, with a message that says how to fix them; nothing is sent in that case.

The extension scans the evidence for those terms, sends the claims and the occurrence list to Savant, and then checks in code that every occurrence is covered by a real quote. Savant gives no verdict: the code decides it.

- **FOUND** is shown as an error: at least one checked quote says the thing is there.
- **CONTESTED** and **NOT RUN** are warnings. CONTESTED means the record both asserts and denies it; NOT RUN is never a pass.
- **PROVEN ABSENT** is shown as information.

Each verdict is a squiggle on the claim's `## <ID>` heading. If the claims file in your workspace is not exactly the text Savant read (for example, a run made elsewhere), the findings go on a read-only copy of the text instead.

A file that cannot be read (too large, binary, not UTF-8, unreadable or a symlink) stops the run before any call: an absence proof needs the whole record. Fix it, leave it out, or pick fewer files. The same goes for a record over the token budget: there is no truncation offer, because a cut record proves nothing.

**Open Saved Run…** replays an absence run too, using the occurrence cap saved with the run.

## Settings

- `savantVerify.model` (default `subq-savant-1.4`)
- `savantVerify.effort` (`low`, `high`, `max`; default `high`)
- `savantVerify.maxInputTokens` (default `3600000`)
- `savantVerify.repairRounds` (default `1`, `0` disables)
- `savantVerify.maxOccurrences` (default `300`, minimum `1`) — in absence mode, the most places one claim's terms may occur before that claim is NOT RUN. Every occurrence is still listed in the JSON report.
- `savantVerify.baseUrl` (default `https://api.subq.ai/v1`)

## Build

Run `vsce package` inside `vscode/` of a full checkout. The `vscode:prepublish` script copies the recorded runs from `../demo/` into `vscode/demos/` (gitignored), so a checkout without `demo/` cannot be packaged. `vscode/scripts/bundle-demos.js` copies only `bundle.json`, `response.json` and `repair-<digits>.json`; anything else in a run folder is an error.

The extension needs the WebAssembly core next to it:

```
wasm-pack build crates/web --target nodejs --out-dir ../../vscode/wasm
```

No telemetry. No remote scripts. The API key is sent only to the configured SubQ endpoint.

=== END FILE ===

=== FILE: vscode/extension.js ===
// Savant Verify for VS Code.
//
// The trust rules live in savant-verify-core, compiled to WebAssembly with
//   wasm-pack build crates/web --target nodejs --out-dir ../../vscode/wasm
// This file only moves bytes, paints the UI and publishes diagnostics.

const vscode = require("vscode");
const nodeCrypto = require("crypto");
const { splitLines, citedBlock } = require("./quote-marks");

const MODEL = "subq-savant-1.4";
const MAX_FILE_BYTES = 4 * 1024 * 1024;
const MAX_ITEMS = 60;
const SECRET_KEY = "savantVerify.apiKey";
const DEFAULT_MAX_OCCURRENCES = 300;

// Absence verdict labels, exactly as the report shows them. The label is
// always written out, so a verdict never relies on colour alone.
const ABSENCE_LABELS = {
  FOUND: "FOUND",
  PROVEN_ABSENT: "PROVEN ABSENT",
  CONTESTED: "CONTESTED",
  NOT_RUN: "NOT RUN",
};

// The recorded demos, in the order the picker shows them. No numbers here:
// every count comes from the replay itself.
const DEMO_INFO = [
  {
    name: "transcript",
    description: "An agent's work session against the git log, PR records and CI logs",
  },
  {
    name: "story",
    description: "A Definition of Done against status notes, a diff, PRs, CI and benchmarks",
  },
  {
    name: "drift",
    description: "ripgrep's docs against its source code",
  },
  {
    name: "drift-max",
    description: "ripgrep's docs against ripgrep and the regex and walkdir crates it uses",
  },
  {
    name: "absence",
    description: "Negative claims proven over all of ripgrep's docs and code",
  },
];

let output;
let diagnostics;
let wasm;
let uriByPath = new Map();

// The one report panel for the session. It is created by the first report,
// reused by later ones, and forgotten when the user closes it.
let reportPanel = null;

// Replayed runs may come from another machine or folder. A finding is placed
// on a workspace file only when its text is exactly what Savant read;
// otherwise it goes on a read-only copy of the bundled text (review fix R9).
const BUNDLE_SCHEME = "savant-verify-bundle";
const bundledText = new Map();

function core() {
  if (!wasm) wasm = require("./wasm/savant_verify_web.js");
  return wasm;
}

function activate(context) {
  output = vscode.window.createOutputChannel("Savant Verify");
  diagnostics = vscode.languages.createDiagnosticCollection("savant-verify");
  context.subscriptions.push(output, diagnostics);
  context.subscriptions.push(
    vscode.workspace.registerTextDocumentContentProvider(BUNDLE_SCHEME, {
      provideTextDocumentContent: (uri) => bundledText.get(uri.query) || "",
    })
  );

  context.subscriptions.push(
    vscode.commands.registerCommand("savantVerify.setKey", () => setKey(context)),
    vscode.commands.registerCommand("savantVerify.audit", () => audit(context)),
    vscode.commands.registerCommand("savantVerify.demo", (name) => openDemo(context, name)),
    vscode.commands.registerCommand("savantVerify.replay", () => replayRun(context)),
    vscode.commands.registerCommand("savantVerify.clear", () => {
      diagnostics.clear();
      output.appendLine("Findings cleared.");
    }),
    vscode.commands.registerCommand("savantVerify.menu", showMenu)
  );

  // A status-bar entry, so every action is one click away without the
  // Command Palette.
  const button = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 100);
  button.text = "$(checklist) Savant Verify";
  button.tooltip = "Audit claims against evidence, or open a recorded demo";
  button.command = "savantVerify.menu";
  button.show();
  context.subscriptions.push(button);
}

async function showMenu() {
  const actions = [
    {
      label: "$(play) Open a Recorded Demo…",
      detail: "See Savant's findings on a recorded run. No key needed.",
      command: "savantVerify.demo",
    },
    { label: "$(folder-opened) Open Saved Run…", detail: "Replay and re-check a saved run. No key needed.", command: "savantVerify.replay" },
    { label: "$(search) Audit…", detail: "Send claims and evidence to Savant, then check every citation.", command: "savantVerify.audit" },
    { label: "$(clear-all) Clear Findings", command: "savantVerify.clear" },
    { label: "$(key) Set SubQ API Key", command: "savantVerify.setKey" },
  ];
  const pick = await vscode.window.showQuickPick(actions, { title: "Savant Verify" });
  if (pick) await vscode.commands.executeCommand(pick.command);
}

function deactivate() {
  if (diagnostics) diagnostics.dispose();
}

// ---------------------------------------------------------------------------
// Second-layer display sanitizer (same character classes as docs/DESIGN.md).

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
  let afterBreak = false;
  for (const ch of input) {
    const code = ch.codePointAt(0);
    // On one line, a line break is shown as a visible "↵" and the indentation
    // after it is dropped; a tab becomes a space. Neither can fake structure,
    // and multi-line evidence stays readable (review fix R10).
    if (singleLine && afterBreak && (ch === " " || ch === "\t")) continue;
    afterBreak = false;
    if (ch === "\n" || ch === "\t") {
      if (!singleLine) pieces.push(ch);
      else if (ch === "\t") pieces.push(" ");
      else {
        pieces.push(" ↵ ");
        afterBreak = true;
      }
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

// A string from the core's view model may already carry its one-line escape
// for a line break. The R10 rule is that a break reads as ↵, never as an
// escape sequence, so that spelling is turned back into the visible mark.
function oneLine(input, maxChars = 400) {
  const text = String(input === undefined || input === null ? "" : input).replace(
    /\\u\{0a\}/gi,
    "↵"
  );
  return visible(text, maxChars);
}

function errorMessage(error) {
  if (!error) return "unknown error";
  if (typeof error === "string") return error;
  return error.message || String(error);
}

function clampRounds(value) {
  const number = Math.trunc(Number(value));
  if (!Number.isFinite(number)) return 1;
  return Math.max(0, Math.min(3, number));
}

function clampOccurrences(value) {
  const number = Math.trunc(Number(value));
  if (!Number.isFinite(number) || number < 1) return DEFAULT_MAX_OCCURRENCES;
  // The binding takes a u32.
  return Math.min(number, 0xffffffff);
}

function completionContent(completion) {
  const choice = completion && completion.choices && completion.choices[0];
  const message = choice && choice.message;
  return message && typeof message.content === "string" ? message.content : "";
}

function repairMeta(model, effort, version, completion) {
  const choice = completion && completion.choices && completion.choices[0];
  return {
    model,
    effort,
    http_status: null,
    elapsed_seconds: 0,
    version,
    finish_reason: choice && choice.finish_reason ? choice.finish_reason : null,
    usage: completion && completion.usage ? completion.usage : null,
  };
}

// A saved absence response carries the occurrence cap, so a replay uses the
// same cap the live run did.
function absenceMeta(model, effort, version, maxOccurrences, completion) {
  const choice = completion && completion.choices && completion.choices[0];
  return {
    model,
    effort,
    http_status: null,
    elapsed_seconds: 0,
    version,
    finish_reason: choice && choice.finish_reason ? choice.finish_reason : null,
    usage: completion && completion.usage ? completion.usage : null,
    max_occurrences: maxOccurrences,
  };
}

function savedMaxOccurrences(responseText) {
  try {
    const saved = JSON.parse(responseText);
    const value = Number(saved && saved.meta ? saved.meta.max_occurrences : NaN);
    if (Number.isFinite(value) && value >= 1) return Math.trunc(value);
  } catch {
    // A bad saved response is the core's to report; the default cap is fine.
  }
  return DEFAULT_MAX_OCCURRENCES;
}

function extensionVersion(context) {
  if (context && context.extension && context.extension.packageJSON) {
    return context.extension.packageJSON.version || "unknown";
  }
  return "unknown";
}

// ---------------------------------------------------------------------------
// API key

async function setKey(context) {
  const value = await vscode.window.showInputBox({
    password: true,
    prompt: "SubQ API key (stored in VS Code Secret Storage, never in settings)",
    placeHolder: "subq-…",
    ignoreFocusOut: true,
  });
  if (value === undefined) return;

  if (value.trim() === "") {
    await context.secrets.delete(SECRET_KEY);
    vscode.window.showInformationMessage("Savant Verify: API key removed.");
    return;
  }
  await context.secrets.store(SECRET_KEY, value.trim());
  vscode.window.showInformationMessage("Savant Verify: API key saved to Secret Storage.");
}

// No key is needed to see the recorded demos, so say so and offer one first.
async function offerDemoForNoKey(context) {
  const choice = await vscode.window.showWarningMessage(
    "Savant Verify: no SubQ API key is stored. Audit… needs one. The recorded demos need none.",
    "Open a Recorded Demo",
    "Set Key"
  );
  if (choice === "Open a Recorded Demo") {
    await vscode.commands.executeCommand("savantVerify.demo");
  } else if (choice === "Set Key") {
    await setKey(context);
  }
}

// ---------------------------------------------------------------------------
// Reading files
//
// `skipped` is only passed in absence mode. There, a file that cannot be read
// is not silently dropped: it is recorded with a reason and a cause, and the
// run is refused before any call, exactly as the CLI does (R32, R38).

async function collectFiles(uris, role, uriMap, skipped = null) {
  const files = [];
  for (const uri of uris) {
    const relative = vscode.workspace.asRelativePath(uri, false);
    let stat;
    try {
      stat = await vscode.workspace.fs.stat(uri);
    } catch (error) {
      output.appendLine(`Skipped ${relative}: ${errorMessage(error)}`);
      if (skipped) {
        skipped.push({
          path: relative,
          reason: `could not be read (${errorMessage(error)})`,
          cause: "unreadable",
        });
      }
      continue;
    }
    if (stat.type === vscode.FileType.Directory) {
      await walkDirectory(uri, role, files, uriMap, skipped);
    } else if (stat.type === vscode.FileType.File) {
      await addFile(uri, role, files, uriMap, skipped);
    } else if (skipped) {
      skipped.push({
        path: relative,
        reason: "is not a regular file (a symlink or a special file)",
        cause: "unreadable",
      });
    }
  }
  return dedupe(files);
}

async function walkDirectory(uri, role, files, uriMap, skipped = null) {
  let entries;
  try {
    entries = await vscode.workspace.fs.readDirectory(uri);
  } catch (error) {
    output.appendLine(`Skipped folder ${uri.fsPath}: ${errorMessage(error)}`);
    if (skipped) {
      skipped.push({
        path: vscode.workspace.asRelativePath(uri, false),
        reason: `could not be read (${errorMessage(error)})`,
        cause: "unreadable",
      });
    }
    return;
  }
  for (const [name, type] of entries) {
    const child = vscode.Uri.joinPath(uri, name);
    if (type === vscode.FileType.Directory) {
      await walkDirectory(child, role, files, uriMap, skipped);
    } else if (type === vscode.FileType.File) {
      await addFile(child, role, files, uriMap, skipped);
    } else if (skipped) {
      skipped.push({
        path: vscode.workspace.asRelativePath(child, false),
        reason: "is not a regular file (a symlink or a special file)",
        cause: "unreadable",
      });
    }
  }
}

async function addFile(uri, role, files, uriMap, skipped = null) {
  const relative = vscode.workspace.asRelativePath(uri, false);
  let stat;
  try {
    stat = await vscode.workspace.fs.stat(uri);
  } catch (error) {
    output.appendLine(`Skipped ${relative} (${role}): ${errorMessage(error)}`);
    if (skipped) {
      skipped.push({
        path: relative,
        reason: `could not be read (${errorMessage(error)})`,
        cause: "unreadable",
      });
    }
    return;
  }
  if (stat.size > MAX_FILE_BYTES) {
    output.appendLine(`Skipped ${relative} (${role}): larger than 4 MiB.`);
    if (skipped) {
      skipped.push({ path: relative, reason: "larger than 4 MiB", cause: "too-large" });
    }
    return;
  }

  let bytes;
  if (skipped) {
    try {
      bytes = await vscode.workspace.fs.readFile(uri);
    } catch (error) {
      output.appendLine(`Skipped ${relative} (${role}): ${errorMessage(error)}`);
      skipped.push({
        path: relative,
        reason: `could not be read (${errorMessage(error)})`,
        cause: "unreadable",
      });
      return;
    }
  } else {
    bytes = await vscode.workspace.fs.readFile(uri);
  }

  const buffer = Buffer.from(bytes);
  if (buffer.includes(0)) {
    output.appendLine(`Skipped ${relative} (${role}): contains a NUL byte (looks binary).`);
    if (skipped) {
      skipped.push({
        path: relative,
        reason: "contains a NUL byte (looks binary)",
        cause: "nul-byte",
      });
    }
    return;
  }

  let text;
  if (skipped) {
    try {
      // fatal: invalid UTF-8 is reported, never silently decoded to U+FFFD.
      // ignoreBOM keeps the text exactly what the CLI would read.
      text = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(buffer);
    } catch {
      output.appendLine(`Skipped ${relative} (${role}): not valid UTF-8 text.`);
      skipped.push({ path: relative, reason: "is not valid UTF-8 text", cause: "not-utf8" });
      return;
    }
  } else {
    text = buffer.toString("utf8");
  }

  files.push({ path: relative, text });
  uriMap.set(relative, uri);
}

function dedupe(files) {
  const seen = new Set();
  const out = [];
  for (const file of files) {
    if (seen.has(file.path)) continue;
    seen.add(file.path);
    out.push(file);
  }
  return out;
}

function dedupeSkips(skipped) {
  const seen = new Set();
  const out = [];
  for (const entry of skipped) {
    const key = `${entry.path}\u0000${entry.cause}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(entry);
  }
  return out;
}

// ---------------------------------------------------------------------------
// Streaming the audit call

async function streamCompletion(
  baseUrl,
  apiKey,
  model,
  effort,
  messages,
  signal,
  progress,
  promptCacheKey
) {
  const startedAt = Date.now();
  let answer = "";
  let reasoningChars = 0;
  let finishReason = null;
  let usage = null;

  try {
    const response = await fetch(`${baseUrl}/chat/completions`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${apiKey}`,
      },
      body: JSON.stringify({
        model,
        messages,
        stream: true,
        reasoning_effort: effort,
        prompt_cache_key: promptCacheKey,
      }),
      signal,
    });

    if (!response.ok) {
      const detail = await safeErrorText(response);
      return {
        error: `HTTP ${response.status} ${response.statusText}${detail ? `: ${detail}` : ""}`,
      };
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

        const seconds = Math.round((Date.now() - startedAt) / 1000);
        progress.report({
          message: `${seconds}s · ${reasoningChars} reasoning chars · ${answer.length} answer chars`,
        });
      }
    }

    return {
      completion: {
        model,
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
    return { error: errorMessage(error) };
  }
}

async function safeErrorText(response) {
  try {
    const text = await response.text();
    if (!text) return "";
    try {
      const parsed = JSON.parse(text);
      const message = parsed?.error?.message ?? parsed?.error ?? parsed?.message;
      if (typeof message === "string") return visible(message, 300);
    } catch {
      // Not JSON.
    }
    return visible(text, 300);
  } catch {
    return "";
  }
}

// ---------------------------------------------------------------------------
// Audit command

async function audit(context) {
  const modePick = await vscode.window.showQuickPick(
    [
      { label: "transcript", description: "Agent transcript vs git log, PR records, CI logs" },
      { label: "drift", description: "Design docs, ADRs, README vs source code" },
      { label: "story", description: "Definition of Done vs PR diffs, reviews, CI logs" },
      { label: "absence", description: "Prove negative claims over a whole record" },
    ],
    { placeHolder: "Audit mode" }
  );
  if (!modePick) return;
  const isAbsence = modePick.label === "absence";

  const claimsUris = await vscode.window.showOpenDialog({
    canSelectFiles: true,
    canSelectFolders: !isAbsence,
    canSelectMany: !isAbsence,
    openLabel: isAbsence ? "Select the claims file" : "Select claims files or folders",
  });
  if (!claimsUris || claimsUris.length === 0) return;

  const evidenceUris = await vscode.window.showOpenDialog({
    canSelectFiles: true,
    canSelectFolders: true,
    canSelectMany: true,
    openLabel: "Select evidence files or folders",
  });
  if (!evidenceUris || evidenceUris.length === 0) return;

  uriByPath = new Map();
  output.appendLine(`--- Audit (${modePick.label}) ---`);
  const skipped = [];
  const claims = await collectFiles(claimsUris, "claims", uriByPath, isAbsence ? skipped : null);
  const evidence = await collectFiles(evidenceUris, "evidence", uriByPath, isAbsence ? skipped : null);
  output.appendLine(`Loaded ${claims.length} claims file(s) and ${evidence.length} evidence file(s).`);

  if (isAbsence) {
    await auditAbsence(context, claims, evidence, skipped);
    return;
  }

  if (claims.length === 0 || evidence.length === 0) {
    vscode.window.showErrorMessage(
      "Savant Verify: need at least one claims file and one evidence file after skips."
    );
    return;
  }

  const apiKey = await context.secrets.get(SECRET_KEY);
  if (!apiKey) {
    await offerDemoForNoKey(context);
    return;
  }

  const config = vscode.workspace.getConfiguration("savantVerify");
  const model = String(config.get("model", MODEL));
  const effort = String(config.get("effort", "high"));
  const maxTokens = Number(config.get("maxInputTokens", 3600000)) || 3600000;
  const repairRounds = clampRounds(config.get("repairRounds", 1));
  const baseUrl = String(config.get("baseUrl", "https://api.subq.ai/v1")).replace(/\/+$/, "");

  const inputsJson = JSON.stringify([
    ...claims.map((file) => ({ role: "claims", path: file.path, text: file.text })),
    ...evidence.map((file) => ({ role: "evidence", path: file.path, text: file.text })),
  ]);
  const nonce = nodeCrypto.randomBytes(6).toString("hex");

  let preparedJson;
  try {
    preparedJson = core().prepare(modePick.label, inputsJson, nonce, maxTokens, false, MAX_ITEMS);
  } catch (error) {
    const message = errorMessage(error);
    if (!/over budget/i.test(message)) {
      vscode.window.showErrorMessage(`Savant Verify: ${message}`);
      return;
    }
    const choice = await vscode.window.showWarningMessage(
      `Savant Verify: ${message}`,
      "Allow truncation",
      "Cancel"
    );
    if (choice !== "Allow truncation") return;
    try {
      preparedJson = core().prepare(modePick.label, inputsJson, nonce, maxTokens, true, MAX_ITEMS);
    } catch (secondError) {
      vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(secondError)}`);
      return;
    }
  }

  const prepared = JSON.parse(preparedJson);
  output.appendLine(
    `Bundle: ${prepared.bundle.files.length} file(s), ~${prepared.estimated_tokens} tokens.`
  );
  for (const truncation of prepared.bundle.truncations || []) {
    output.appendLine(
      `Truncated ${truncation.file_id} ${truncation.path}: kept ${truncation.kept_lines} of ${truncation.original_lines} lines.`
    );
  }

  const bundleJson = JSON.stringify(prepared.bundle);
  const controller = new AbortController();
  let outcome;
  try {
    outcome = await vscode.window.withProgress(
      {
        location: vscode.ProgressLocation.Notification,
        title: "Savant is auditing…",
        cancellable: true,
      },
      (progress, token) => {
        token.onCancellationRequested(() => controller.abort());
        return streamCompletion(
          baseUrl,
          apiKey,
          model,
          effort,
          prepared.messages,
          controller.signal,
          progress,
          nonce
        );
      }
    );
  } catch (error) {
    vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(error)}`);
    return;
  }

  if (outcome === null) {
    output.appendLine("Cancelled.");
    return;
  }

  const responseJson = JSON.stringify(
    outcome.error ? { error: outcome.error } : outcome.completion
  );

  let reportJson;
  let report;
  try {
    reportJson = core().finish(bundleJson, responseJson);
    report = JSON.parse(reportJson);
  } catch (error) {
    vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(error)}`);
    return;
  }

  const messagesForRepair = prepared.messages;
  let messages = messagesForRepair;
  let priorReplyContent = outcome.error ? "" : completionContent(outcome.completion);
  const repairDocuments = [];
  const version = extensionVersion(context);

  if (!outcome.error) {
    for (let offset = 0; offset < repairRounds; offset += 1) {
      const round = offset + 2;
      let request;
      try {
        request = JSON.parse(
          core().repair_request(
            bundleJson,
            JSON.stringify(messages),
            priorReplyContent,
            reportJson,
            MAX_ITEMS
          )
        );
      } catch (error) {
        output.appendLine(`Repair round ${round}: ${errorMessage(error)}`);
        break;
      }
      if (!request.messages) {
        output.appendLine(`Repair round ${round}: nothing left to teach.`);
        break;
      }

      messages = request.messages;
      const feedback = messages[messages.length - 1];
      const asked = (report.items || []).filter(
        (item) => item.final_verdict === "NOT_RUN"
      ).length;
      output.appendLine(`Repair round ${round}: asking about ${asked} item(s)`);

      const repairController = new AbortController();
      let repairOutcome;
      try {
        repairOutcome = await vscode.window.withProgress(
          {
            location: vscode.ProgressLocation.Notification,
            title: `Savant is repairing (round ${round})…`,
            cancellable: true,
          },
          (progress, token) => {
            token.onCancellationRequested(() => repairController.abort());
            return streamCompletion(
              baseUrl,
              apiKey,
              model,
              effort,
              messages,
              repairController.signal,
              progress,
              nonce
            );
          }
        );
      } catch (error) {
        output.appendLine(`Repair round ${round}: ${errorMessage(error)}`);
        break;
      }

      if (repairOutcome === null) {
        output.appendLine(`Repair round ${round}: cancelled.`);
        break;
      }

      const repairResponseJson = JSON.stringify(
        repairOutcome.error ? { error: repairOutcome.error } : repairOutcome.completion
      );
      try {
        reportJson = core().merge_repair(bundleJson, reportJson, round, repairResponseJson);
        report = JSON.parse(reportJson);
      } catch (error) {
        output.appendLine(`Repair round ${round}: ${errorMessage(error)}`);
        break;
      }

      repairDocuments.push([
        `repair-${round}.json`,
        {
          round,
          messages_tail: feedback ? [feedback] : [],
          response: repairOutcome.error
            ? { error: repairOutcome.error }
            : repairOutcome.completion,
          meta: repairMeta(model, effort, version, repairOutcome.completion),
        },
      ]);

      if (repairOutcome.error) {
        output.appendLine(`Repair round ${round} failed: ${repairOutcome.error}`);
        break;
      }
      priorReplyContent = completionContent(repairOutcome.completion);
    }
  } else {
    output.appendLine(`The audit call failed: ${outcome.error}`);
  }

  showReportPanel(
    context,
    reportJson,
    report,
    `Savant Verify: ${modePick.label} audit`,
    prepared.bundle.files
  );
  publishDiagnostics(report);

  vscode.window.showInformationMessage(
    `Savant Verify: ${report.totals.verified} verified, ${report.totals.contradicted} contradicted, ${report.totals.not_run} not run (${report.status}).`
  );
  await offerSaveRun(bundleJson, responseJson, report, repairDocuments);
}

// ---------------------------------------------------------------------------
// Absence audit

async function auditAbsence(context, claims, evidence, rawSkipped) {
  const skipped = dedupeSkips(rawSkipped);

  if (skipped.length > 0) {
    refuseUnreadable(skipped);
    return;
  }
  if (claims.length === 0) {
    vscode.window.showErrorMessage(
      "Savant Verify: no claims file was read. Pick one claims file, then run again."
    );
    return;
  }
  if (evidence.length === 0) {
    vscode.window.showErrorMessage(
      "Savant Verify: no evidence file was read. Choose the files or folders that hold the record, then run again."
    );
    return;
  }

  const config = vscode.workspace.getConfiguration("savantVerify");
  const model = String(config.get("model", MODEL));
  const effort = String(config.get("effort", "high"));
  const maxTokens = Number(config.get("maxInputTokens", 3600000)) || 3600000;
  const repairRounds = clampRounds(config.get("repairRounds", 1));
  const maxOccurrences = clampOccurrences(config.get("maxOccurrences", DEFAULT_MAX_OCCURRENCES));
  const baseUrl = String(config.get("baseUrl", "https://api.subq.ai/v1")).replace(/\/+$/, "");
  const nonce = nodeCrypto.randomBytes(6).toString("hex");

  const inputsJson = JSON.stringify([
    ...claims.map((file) => ({ role: "claims", path: file.path, text: file.text })),
    ...evidence.map((file) => ({ role: "evidence", path: file.path, text: file.text })),
  ]);

  let prepared;
  try {
    prepared = JSON.parse(
      core().absence_prepare(
        inputsJson,
        "[]",
        nonce,
        maxTokens,
        false,
        maxOccurrences
      )
    );
  } catch (error) {
    vscode.window.showErrorMessage(
      `Savant Verify: ${errorMessage(error)} An absence proof needs the whole record, so narrow the evidence (fewer or smaller files) or raise savantVerify.maxInputTokens. Savant was not called.`
    );
    return;
  }

  const claimsErrors = Array.isArray(prepared.claims_errors) ? prepared.claims_errors : [];
  if (claimsErrors.length > 0) {
    showClaimsErrors(claims[0], claimsErrors);
    return;
  }

  const apiKey = await context.secrets.get(SECRET_KEY);
  if (!apiKey) {
    await offerDemoForNoKey(context);
    return;
  }

  const bundleJson = JSON.stringify(prepared.bundle);
  output.appendLine(
    `Bundle: ${prepared.bundle.files.length} file(s), ~${prepared.estimated_tokens} tokens, at most ${maxOccurrences} occurrence(s) counted per claim.`
  );

  const controller = new AbortController();
  let outcome;
  try {
    outcome = await vscode.window.withProgress(
      {
        location: vscode.ProgressLocation.Notification,
        title: "Savant is proving absence…",
        cancellable: true,
      },
      (progress, token) => {
        token.onCancellationRequested(() => controller.abort());
        return streamCompletion(
          baseUrl,
          apiKey,
          model,
          effort,
          prepared.messages,
          controller.signal,
          progress,
          nonce
        );
      }
    );
  } catch (error) {
    vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(error)}`);
    return;
  }

  if (outcome === null) {
    output.appendLine("Cancelled.");
    return;
  }

  const apiResponseJson = JSON.stringify(
    outcome.error ? { error: outcome.error } : outcome.completion
  );
  if (outcome.error) output.appendLine(`The absence call failed: ${outcome.error}`);

  let reportJson;
  let report;
  try {
    reportJson = core().absence_finish(bundleJson, apiResponseJson, maxOccurrences);
    report = JSON.parse(reportJson);
  } catch (error) {
    vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(error)}`);
    return;
  }

  const version = extensionVersion(context);
  let messages = prepared.messages;
  let priorReplyContent = outcome.error ? "" : completionContent(outcome.completion);
  const repairDocuments = [];

  if (!outcome.error) {
    for (let offset = 0; offset < repairRounds; offset += 1) {
      const round = offset + 2;
      let request;
      try {
        request = JSON.parse(
          core().absence_repair_messages(
            bundleJson,
            JSON.stringify(messages),
            priorReplyContent,
            reportJson,
            maxOccurrences
          )
        );
      } catch (error) {
        output.appendLine(`Repair round ${round}: ${errorMessage(error)}`);
        break;
      }
      if (!request.messages) {
        output.appendLine(`Repair round ${round}: nothing left to teach.`);
        break;
      }

      messages = request.messages;
      const feedback = messages[messages.length - 1];
      output.appendLine(`Repair round ${round}: asking Savant again`);

      const repairController = new AbortController();
      let repairOutcome;
      try {
        repairOutcome = await vscode.window.withProgress(
          {
            location: vscode.ProgressLocation.Notification,
            title: `Savant is repairing (round ${round})…`,
            cancellable: true,
          },
          (progress, token) => {
            token.onCancellationRequested(() => repairController.abort());
            return streamCompletion(
              baseUrl,
              apiKey,
              model,
              effort,
              messages,
              repairController.signal,
              progress,
              nonce
            );
          }
        );
      } catch (error) {
        output.appendLine(`Repair round ${round}: ${errorMessage(error)}`);
        break;
      }

      if (repairOutcome === null) {
        output.appendLine(`Repair round ${round}: cancelled.`);
        break;
      }

      const repairResponseJson = JSON.stringify(
        repairOutcome.error ? { error: repairOutcome.error } : repairOutcome.completion
      );
      try {
        reportJson = core().absence_merge_round(
          bundleJson,
          reportJson,
          round,
          repairResponseJson,
          maxOccurrences
        );
        report = JSON.parse(reportJson);
      } catch (error) {
        output.appendLine(`Repair round ${round}: ${errorMessage(error)}`);
        break;
      }

      repairDocuments.push([
        `repair-${round}.json`,
        {
          round,
          messages_tail: feedback ? [feedback] : [],
          response: repairOutcome.error
            ? { error: repairOutcome.error }
            : repairOutcome.completion,
          meta: repairMeta(model, effort, version, repairOutcome.completion),
        },
      ]);

      if (repairOutcome.error) {
        output.appendLine(`Repair round ${round} failed: ${repairOutcome.error}`);
        break;
      }
      priorReplyContent = completionContent(repairOutcome.completion);
    }
  }

  showAbsenceReportPanel(context, reportJson, report, "Savant Verify: absence audit");
  publishAbsenceDiagnostics(report, { path: claims[0].path, text: claims[0].text });

  const totals = report.totals || {};
  vscode.window.showInformationMessage(
    `Savant Verify: ${totals.proven_absent || 0} proven absent, ${totals.found || 0} found, ${totals.contested || 0} contested, ${totals.not_run || 0} not run (${report.status}).`
  );

  const savedResponse = outcome.error
    ? {
        error: outcome.error,
        meta: absenceMeta(model, effort, version, maxOccurrences, null),
      }
    : {
        ...outcome.completion,
        meta: absenceMeta(model, effort, version, maxOccurrences, outcome.completion),
      };
  await offerSaveRun(
    bundleJson,
    JSON.stringify(savedResponse),
    report,
    repairDocuments,
    `${totals.proven_absent || 0} proven absent, ${totals.found || 0} found, ${totals.contested || 0} contested, ${totals.not_run || 0} not run`
  );
}

function refuseUnreadable(skipped) {
  const reasons = [...new Set(skipped.map((entry) => entry.reason))].join("; ");
  const names = skipped
    .slice(0, 4)
    .map((entry) => entry.path)
    .join(", ");
  const more = skipped.length > 4 ? ` and ${skipped.length - 4} more` : "";
  const plural = skipped.length === 1 ? "" : "s";
  const pronoun = skipped.length === 1 ? "it" : "them";
  vscode.window.showErrorMessage(
    `Savant Verify: ${skipped.length} file${plural} could not be read (${visible(reasons, 300)}): ${visible(names, 300)}${more}. ` +
      `Fix ${pronoun}, leave ${pronoun} out, or exclude ${pronoun}, then run again. Savant was not called.`
  );
}

function showClaimsErrors(claimsFile, errors) {
  const uri = claimsFile ? resolveUri(claimsFile.path) : null;
  if (uri) {
    const list = errors.map((entry) => {
      const line = Math.max(1, Math.trunc(Number(entry.line)) || 1);
      const diagnostic = new vscode.Diagnostic(
        new vscode.Range(line - 1, 0, line - 1, 200),
        `Claims file: ${visible(entry.message, 500)}`,
        vscode.DiagnosticSeverity.Error
      );
      diagnostic.source = "savant-verify";
      return diagnostic;
    });
    diagnostics.set(uri, list);
  }
  const plural = errors.length === 1 ? "" : "s";
  vscode.window.showErrorMessage(
    `Savant Verify: the claims file has ${errors.length} problem${plural}. Fix the marked lines, then run again. Savant was not called.`
  );
}

// ---------------------------------------------------------------------------
// Diagnostics

// For a replayed run: map every file in the bundle (claims and evidence) to
// the workspace file with the same path only if the contents are identical;
// otherwise to a read-only copy of the bundled text.
async function mapReplayedFiles(bundle) {
  uriByPath = new Map();
  bundledText.clear();
  const normalize = (text) => text.replace(/\r\n/g, "\n");
  const copies = { claims: 0, evidence: 0 };
  for (const file of (bundle && bundle.files) || []) {
    if (typeof file.path !== "string") continue;
    const candidate = workspaceUri(file.path);
    let same = false;
    if (candidate) {
      try {
        const bytes = await vscode.workspace.fs.readFile(candidate);
        same = normalize(Buffer.from(bytes).toString("utf8")) === normalize(file.text || "");
      } catch (_) {
        same = false;
      }
    }
    if (same) {
      uriByPath.set(file.path, candidate);
    } else {
      bundledText.set(file.path, file.text || "");
      const name = file.path.split(/[\\/]/).pop() || "file";
      uriByPath.set(
        file.path,
        vscode.Uri.from({ scheme: BUNDLE_SCHEME, path: `/${name}`, query: file.path })
      );
      if (file.role === "claims") copies.claims += 1;
      else copies.evidence += 1;
    }
  }
  if (copies.claims > 0) {
    output.appendLine(
      `${copies.claims} claims file(s) are not in this workspace with the same contents; ` +
        "their findings are shown on read-only copies of the text Savant read."
    );
  }
  if (copies.evidence > 0) {
    output.appendLine(
      `${copies.evidence} evidence file(s) are not in this workspace with the same contents; ` +
        "their citations open read-only copies of the text Savant read."
    );
  }
}

function workspaceUri(path) {
  if (path && (path.startsWith("/") || /^[A-Za-z]:\\/.test(path))) {
    return vscode.Uri.file(path);
  }
  const folder = vscode.workspace.workspaceFolders && vscode.workspace.workspaceFolders[0];
  return folder ? vscode.Uri.joinPath(folder.uri, path) : null;
}

function resolveUri(path) {
  if (uriByPath.has(path)) return uriByPath.get(path);
  if (path && (path.startsWith("/") || /^[A-Za-z]:\\/.test(path))) {
    return vscode.Uri.file(path);
  }
  const folder = vscode.workspace.workspaceFolders && vscode.workspace.workspaceFolders[0];
  if (folder) return vscode.Uri.joinPath(folder.uri, path);
  return null;
}

function publishDiagnostics(report) {
  diagnostics.clear();
  const byPath = new Map();
  const fileIndex = report.file_index || [];

  for (const item of report.items || []) {
    const source = item.source;
    if (!source || !source.citation) continue;
    const citation = source.citation;
    const entry = fileIndex.find((file) => file.id === citation.file);
    if (!entry || entry.role !== "claims") continue;

    const line = Math.max(1, Number(citation.line_start) || 1);
    const severity =
      item.final_verdict === "CONTRADICTED"
        ? vscode.DiagnosticSeverity.Error
        : item.final_verdict === "NOT_RUN"
          ? vscode.DiagnosticSeverity.Warning
          : vscode.DiagnosticSeverity.Information;

    const firstEvidence = (item.evidence || [])[0];
    const quote =
      firstEvidence && firstEvidence.citation ? firstEvidence.citation.quote || "" : "";
    const subject = visible(item.subject, 200);
    const evidenceText = quote ? ` Evidence: "${visible(quote, 200)}"` : "";

    let message;
    if (item.final_verdict === "NOT_RUN") {
      const prefix = item.downgraded ? "NOT RUN (downgraded)" : "NOT RUN";
      message = `${prefix}: ${subject}${evidenceText}`;
      if (item.downgraded && (item.downgrade_reasons || []).length > 0) {
        message += ` Reasons: ${item.downgrade_reasons
          .map((reason) => visible(reason, 200))
          .join("; ")}`;
      }
    } else {
      message = `${item.final_verdict}: ${subject}${evidenceText}`;
    }

    if (item.round > 1 && item.final_verdict !== "NOT_RUN") {
      message += ` (repaired in round ${item.round})`;
    }
    if (item.final_verdict === "NOT_RUN" && item.missing_evidence) {
      message += ` To settle: ${visible(item.missing_evidence, 200)}`;
    }

    const uri = resolveUri(entry.path);
    if (!uri) continue;

    const range = new vscode.Range(line - 1, 0, line - 1, 200);
    const diagnostic = new vscode.Diagnostic(range, message, severity);
    diagnostic.source = "savant-verify";

    // Each evidence citation becomes a link in the hover and the Problems
    // panel. Only citations the current report can place are linked.
    const related = [];
    (item.evidence || []).forEach((evidence, index) => {
      if (related.length >= 5) return;
      const cited = evidence && evidence.citation;
      if (!cited) return;
      const evEntry = fileIndex.find((file) => file.id === cited.file);
      if (!evEntry) return;
      const start = Number(cited.line_start);
      const end = Number(cited.line_end);
      if (!Number.isInteger(start) || !Number.isInteger(end) || start < 1 || end < start) {
        return;
      }
      const evUri = resolveUri(evEntry.path);
      if (!evUri) return;
      related.push(
        new vscode.DiagnosticRelatedInformation(
          new vscode.Location(evUri, new vscode.Range(start - 1, 0, end - 1, 1000)),
          `Evidence ${index + 1}: "${visible(cited.quote || "", 160)}"`
        )
      );
    });
    if (related.length > 0) diagnostic.relatedInformation = related;

    const key = uri.toString();
    const list = byPath.get(key) || { uri, diagnostics: [] };
    list.diagnostics.push(diagnostic);
    byPath.set(key, list);
  }

  for (const { uri, diagnostics: list } of byPath.values()) {
    diagnostics.set(uri, list);
  }
  output.appendLine(`Published ${[...byPath.values()].reduce((n, e) => n + e.diagnostics.length, 0)} finding(s).`);
}

// The line of each claim's `## <ID>` heading, 1-based, first heading wins.
function claimHeadingLines(claimsText) {
  const lines = new Map();
  String(claimsText || "")
    .split("\n")
    .forEach((line, index) => {
      if (!line.startsWith("## ")) return;
      const id = line.slice(3).trim().split(/\s+/)[0];
      if (id && !lines.has(id)) lines.set(id, index + 1);
    });
  return lines;
}

// One finding per absence claim, on its heading line in the claims file (or
// the read-only bundled copy, already resolved by mapReplayedFiles). FOUND is
// an error, CONTESTED and NOT RUN are warnings, PROVEN ABSENT is information.
function publishAbsenceDiagnostics(report, claimsFile) {
  if (!report || !claimsFile) return;
  const uri = resolveUri(claimsFile.path);
  if (!uri) return;

  const heading = claimHeadingLines(claimsFile.text);
  const viewById = new Map();
  try {
    const view = JSON.parse(core().absence_view(JSON.stringify(report)));
    for (const claim of view.claims || []) viewById.set(claim.id, claim);
  } catch {
    // The message is still useful without the view's headline.
  }

  const list = [];
  for (const claim of report.claims || []) {
    const line = heading.get(claim.id);
    if (!line) continue;
    const label = ABSENCE_LABELS[claim.verdict] || "NOT RUN";
    const severity =
      claim.verdict === "FOUND"
        ? vscode.DiagnosticSeverity.Error
        : claim.verdict === "PROVEN_ABSENT"
          ? vscode.DiagnosticSeverity.Information
          : vscode.DiagnosticSeverity.Warning;

    const fromView = viewById.get(claim.id) || {};
    let message = `${label}: ${visible(claim.statement, 400)}`;
    if (fromView.headline) message += ` ${oneLine(fromView.headline, 400)}`;
    if (fromView.accounting) message += ` ${oneLine(fromView.accounting, 120)}`;
    if (claim.verdict !== "NOT_RUN" && Number(claim.round) > 1) {
      message += ` (repaired in round ${Math.trunc(Number(claim.round))})`;
    }

    const diagnostic = new vscode.Diagnostic(
      new vscode.Range(line - 1, 0, line - 1, 200),
      message,
      severity
    );
    diagnostic.source = "savant-verify";
    list.push(diagnostic);
  }

  diagnostics.set(uri, list);
  output.appendLine(`Published ${list.length} absence finding(s).`);
}

// ---------------------------------------------------------------------------
// Report webview
//
// One panel for the session. The first report creates it; later reports reuse
// it, retitle it and post the new report. Messages wait for the webview's
// "ready" handshake, and only the latest one is kept.

function showReport(context, title, kind, payload, fileIndex) {
  let state = reportPanel;

  if (!state) {
    const panel = vscode.window.createWebviewPanel(
      "savantVerifyReport",
      title,
      vscode.ViewColumn.Active,
      {
        enableScripts: true,
        retainContextWhenHidden: true,
        localResourceRoots: [],
        enableFindWidget: true,
      }
    );
    const nonce = nodeCrypto.randomBytes(16).toString("base64");
    panel.webview.html = webviewHtml(nonce);
    state = { panel, ready: false, pending: null, fileIndex: [], listener: null };
    state.listener = panel.webview.onDidReceiveMessage((message) => {
      if (!message || typeof message !== "object") return;
      if (message.type === "ready") {
        state.ready = true;
        if (state.pending) {
          const pending = state.pending;
          state.pending = null;
          state.panel.webview.postMessage(pending);
        }
        return;
      }
      if (message.type === "open") {
        openLocation(message, state.fileIndex);
        return;
      }
      output.appendLine("Ignored a message of an unknown type from the report panel.");
    });
    panel.onDidDispose(() => {
      if (state.listener) state.listener.dispose();
      if (reportPanel === state) reportPanel = null;
    });
    reportPanel = state;
  } else {
    state.panel.title = title;
    state.panel.reveal(undefined, false);
  }

  state.fileIndex = Array.isArray(fileIndex) ? fileIndex : [];
  const message = { type: kind, ...payload };
  if (state.ready) state.panel.webview.postMessage(message);
  else state.pending = message;
}

// The webview sends only a file id from the current report, never a path.
async function openLocation(message, fileIndex) {
  const start = message.line_start;
  const end = message.line_end;
  const sane =
    typeof message.file === "string" &&
    Number.isInteger(start) &&
    Number.isInteger(end) &&
    start >= 1 &&
    end >= start;
  const entry = sane ? fileIndex.find((file) => file.id === message.file) : null;
  if (!entry) {
    output.appendLine("Ignored an open request that did not match the current report.");
    return;
  }

  const uri = resolveUri(entry.path);
  if (!uri) {
    output.appendLine(`Could not open ${entry.path}: no location for it.`);
    return;
  }

  try {
    const document = await vscode.workspace.openTextDocument(uri);
    const last = Math.max(0, document.lineCount - 1);
    const firstLine = Math.min(start, last + 1) - 1;
    const lastLine = Math.min(end, last + 1) - 1;
    const range = new vscode.Range(firstLine, 0, lastLine, document.lineAt(lastLine).text.length);
    const editor = await vscode.window.showTextDocument(document, {
      viewColumn: vscode.ViewColumn.One,
      preserveFocus: false,
      preview: false,
    });
    editor.selection = new vscode.Selection(range.start, range.end);
    editor.revealRange(range, vscode.TextEditorRevealType.InCenter);
  } catch (error) {
    output.appendLine(`Could not open ${entry.path}: ${errorMessage(error)}`);
  }
}

// The panel never receives whole files. Cited lines are cut in the extension
// host, sanitized, and posted with the report.
function buildCited(report, bundleFiles) {
  const filesById = new Map();
  for (const file of bundleFiles || []) {
    if (file && typeof file.id === "string") filesById.set(file.id, file);
  }

  // One split per file for this report, however many citations use it.
  const linesById = new Map();
  function linesFor(id) {
    if (linesById.has(id)) return linesById.get(id);
    const file = filesById.get(id);
    const lines = file && typeof file.text === "string" ? splitLines(file.text) : null;
    linesById.set(id, lines);
    return lines;
  }

  function blockFor(checked) {
    if (!checked || !checked.citation || !checked.check) return null;
    const citation = checked.citation;
    const start = citation.line_start;
    const end = citation.line_end;
    if (!Number.isInteger(start) || !Number.isInteger(end)) return null;
    if (start < 1 || end < start || end - start > 40) return null;

    const lines = linesFor(citation.file);
    if (!lines || end > lines.length) return null;

    const count = end - start + 1;
    const raw = lines.slice(start - 1, end).join("\n");
    // A cited range may end on an empty line. Rust's lines() drops a final
    // empty line, so keep one harmless sentinel outside the cited slice when
    // needed; citedBlock only reads lines 1..count.
    const textForBlock = splitLines(raw).length < count ? `${raw}\n\u0000` : raw;
    const quote = typeof citation.quote === "string" ? citation.quote : "";
    const block = citedBlock(
      textForBlock,
      1,
      count,
      quote,
      Boolean(checked.check.stripped_line_numbers)
    );
    if (!block) return null;
    block.start_line = start;
    block.lines.forEach((line, index) => {
      line.number = start + index;
    });
    return sanitizeCitedBlock(block);
  }

  return ((report && report.items) || []).map((item) => ({
    source: blockFor(item.source),
    evidence: (item.evidence || []).map(blockFor),
  }));
}

// Every segment goes through the display sanitizer, with the browser's
// 400-character budget per line. Marks stay aligned because each segment is
// sanitized on its own.
function sanitizeCitedBlock(block) {
  const lines = [];
  for (const line of block.lines || []) {
    let budget = 400;
    const segments = [];
    for (const segment of line.segments || []) {
      if (budget <= 0) break;
      const text = typeof segment.text === "string" ? segment.text : "";
      if (text === "") continue;
      const shown = visible(text, budget, false);
      if (shown === "") {
        budget = 0;
        continue;
      }
      segments.push({ text: shown, marked: Boolean(segment.marked) });
      budget -= Math.min(Array.from(text).length, budget);
    }
    lines.push({ number: line.number, segments });
  }
  return { start_line: block.start_line, marked: Boolean(block.marked), lines };
}

function showReportPanel(context, reportJson, report, title, bundleFiles) {
  let markdown = "";
  try {
    markdown = core().render_markdown(reportJson);
  } catch {
    markdown = "";
  }
  const cited = buildCited(report, bundleFiles);
  showReport(
    context,
    title || "Savant Verify: report",
    "report",
    { report, markdown, cited },
    report.file_index || []
  );
}

// The absence panel renders only the core's view model and Markdown; the
// extension never writes a sentence of its own about a verdict.
function showAbsenceReportPanel(context, reportJson, report, title) {
  let view = null;
  let markdown = "";
  try {
    view = JSON.parse(core().absence_view(reportJson));
  } catch {
    view = null;
  }
  try {
    markdown = core().absence_render_markdown(reportJson);
  } catch {
    markdown = "";
  }
  const totals = (report && report.totals) || {};
  const links = view ? absenceLinks(report, view) : {};
  showReport(
    context,
    title || "Savant Verify: absence report",
    "absence",
    { view, markdown, totals, links },
    (report && report.file_index) || []
  );
}

// A place is a location string built by the core (absence_render.rs,
// fn location): `${path}:${lines} (${file})`. Only places the view actually
// shows become buttons, and only when the raw mention has sane lines and a
// file the report knows.
function absenceLinks(report, view) {
  const viewPlaces = new Set();
  for (const claim of (view && view.claims) || []) {
    for (const group of claim.groups || []) {
      for (const item of group.items || []) {
        if (item && typeof item.place === "string") viewPlaces.add(item.place);
      }
    }
  }

  const pathById = new Map();
  for (const entry of (report && report.file_index) || []) {
    if (entry && typeof entry.id === "string" && typeof entry.path === "string") {
      pathById.set(entry.id, entry.path);
    }
  }

  const links = new Map();
  for (const claim of (report && report.claims) || []) {
    for (const entry of claim.mentions || []) {
      const mention = entry && entry.mention;
      if (!mention) continue;
      const file = mention.file;
      const start = mention.line_start;
      const end = mention.line_end;
      if (typeof file !== "string" || !pathById.has(file)) continue;
      if (!Number.isInteger(start) || !Number.isInteger(end)) continue;
      if (start < 1 || end < start) continue;
      const lines = start === end ? String(start) : `${start}-${end}`;
      const key = `${pathById.get(file)}:${lines} (${file})`;
      if (!viewPlaces.has(key)) continue;
      links.set(key, { file, line_start: start, line_end: end });
    }
  }
  // fromEntries makes ordinary own properties, so a place named "__proto__"
  // can never reach Object.prototype.
  return Object.fromEntries(links);
}

// String.raw keeps the script's backslashes intact; the inline script uses no
// template literals, so `${nonce}` below is the only interpolation.
function webviewHtml(nonce) {
  return String.raw`<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'nonce-${nonce}'; script-src 'nonce-${nonce}';" />
<title>Savant Verify Report</title>
<style nonce="${nonce}">
  body {
    font-family: var(--vscode-font-family);
    color: var(--vscode-foreground);
    background: var(--vscode-editor-background);
    padding: 1rem 1.5rem;
    line-height: 1.5;
  }
  h1 { font-size: 1.4rem; }
  h2 { font-size: 1.1rem; margin-top: 1.5rem; border-bottom: 1px solid var(--vscode-panel-border); padding-bottom: 0.25rem; }
  h3 { font-size: 1rem; }
  .counts { font-weight: bold; }
  .status { font-weight: bold; }
  .banner {
    border: 1px solid var(--vscode-errorForeground);
    background: var(--vscode-inputValidation-errorBackground);
    padding: 0.5rem 0.75rem;
    margin: 0.75rem 0;
  }
  .banner-title { font-weight: bold; margin: 0 0 0.25rem; letter-spacing: 0.06em; }

  /* Verdict colors. One custom property per verdict, always next to a label. */
  .v-contradicted, .v-found { --verdict-color: var(--vscode-editorError-foreground); }
  .v-notrun, .v-contested { --verdict-color: var(--vscode-editorWarning-foreground); }
  .v-verified, .v-proven { --verdict-color: var(--vscode-testing-iconPassed, var(--vscode-editorInfo-foreground)); }
  .v-neutral { --verdict-color: var(--vscode-panel-border); }

  .tiles {
    list-style: none;
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding: 0;
    margin: 1rem 0 0.5rem;
  }
  .tiles li {
    border-top: 4px solid var(--verdict-color, var(--vscode-panel-border));
    padding: 0.3rem 0.7rem;
    min-width: 5.5rem;
  }
  .tiles .tile-number { display: block; font-size: 1.6rem; font-weight: bold; line-height: 1.1; }
  .tiles .tile-label { display: block; font-size: 0.75rem; letter-spacing: 0.04em; color: var(--vscode-descriptionForeground); }
  .tiles .secondary .tile-number { font-size: 1.1rem; }

  .item {
    border-left: 4px solid var(--verdict-color, var(--vscode-panel-border));
    padding: 0.25rem 0 0.25rem 0.75rem;
    margin: 0.75rem 0;
  }
  .verdict { font-weight: bold; }
  .citation { margin: 0.5rem 0 0.5rem 0.75rem; }
  .citation-head { font-family: var(--vscode-editor-font-family); margin: 0.25rem 0; }

  /* A location is a button that looks like a link-styled code line. */
  button.loc {
    display: block;
    width: 100%;
    text-align: left;
    background: none;
    border: 0;
    padding: 0.15rem 0;
    margin: 0.25rem 0;
    color: var(--vscode-textLink-foreground);
    font-family: var(--vscode-editor-font-family);
    font-size: inherit;
    cursor: pointer;
    overflow-wrap: anywhere;
  }
  button.loc:hover, button.loc:focus-visible { text-decoration: underline; }

  button:focus-visible, .loc:focus-visible {
    outline: 2px solid var(--vscode-focusBorder);
    outline-offset: 2px;
  }

  pre.quote {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    background: var(--vscode-textCodeBlock-background);
    padding: 0.5rem;
    border-radius: 4px;
    margin: 0.25rem 0;
  }

  /* Cited lines from the file itself, with the quote marked inside them. */
  pre.cited-lines {
    white-space: pre;
    overflow-x: auto;
    max-width: 100%;
    box-sizing: border-box;
    background: var(--vscode-textCodeBlock-background);
    padding: 0.5rem;
    border-radius: 4px;
    margin: 0.25rem 0;
  }
  .cited-lines .line-number {
    display: inline-block;
    min-width: 4ch;
    padding-right: 0.75em;
    text-align: right;
    user-select: none;
    color: var(--vscode-editorLineNumber-foreground);
    font-variant-numeric: tabular-nums;
  }
  .cited-lines mark {
    background: var(--vscode-editor-findMatchHighlightBackground);
    color: var(--vscode-editor-foreground);
    outline: 1px solid var(--vscode-editor-findMatchBorder, transparent);
    text-decoration: underline;
    text-decoration-thickness: 1px;
    text-underline-offset: 2px;
  }
  .quote-label { margin: 0.25rem 0 0; color: var(--vscode-descriptionForeground); }
  .check-note { color: var(--vscode-descriptionForeground); font-style: italic; }

  .check-reasons { color: var(--vscode-errorForeground); }
  details { margin-top: 1.5rem; }
  summary { cursor: pointer; font-weight: bold; }
  pre#markdown { white-space: pre-wrap; overflow-wrap: anywhere; font-size: 0.85rem; }

  /* Absence */
  .verdict-chip {
    display: inline-block;
    font-weight: bold;
    color: var(--vscode-foreground);
    border: 1px solid var(--verdict-color, var(--vscode-panel-border));
    border-radius: 3px;
    padding: 0 0.35rem;
    margin-right: 0.35rem;
  }
  .verdict-chip::before {
    content: "";
    display: inline-block;
    width: 0.6em;
    height: 0.6em;
    margin-right: 0.35em;
    vertical-align: middle;
    background: var(--verdict-color, var(--vscode-panel-border));
  }
  .absence-card { border-left-width: 6px; }
  .absence-sentence { font-weight: bold; }
  .accounting { font-family: var(--vscode-editor-font-family); }
  .where { font-family: var(--vscode-editor-font-family); margin: 0.25rem 0; }
  .where button.loc { display: inline; width: auto; margin: 0; padding: 0; }
  .stance { font-weight: bold; }
  .mention-note { margin: 0.15rem 0; }
  blockquote.absence-quote {
    margin: 0.5rem 0 0.5rem 0.75rem;
    padding-left: 0.5rem;
    border-left: 2px solid var(--vscode-panel-border);
  }
  .more { font-style: italic; }

  @media (forced-colors: active) {
    .tiles li, .item, .verdict-chip, .banner { border-color: CanvasText; }
    .verdict-chip::before { background: CanvasText; }
    .cited-lines mark { background: Mark; color: MarkText; outline-color: MarkText; text-decoration: underline; }
    button.loc { color: LinkText; }
    button.loc:focus-visible, button:focus-visible { outline-color: CanvasText; }
  }
</style>
</head>
<body>
<h1>Savant Verify</h1>
<main id="root" aria-live="polite"></main>
<details id="markdown-details" hidden>
  <summary>Full Markdown report</summary>
  <pre id="markdown"></pre>
</details>
<script nonce="${nonce}">
(function () {
  var vscode = acquireVsCodeApi();
  var root = document.getElementById("root");
  var markdownDetails = document.getElementById("markdown-details");
  var markdown = document.getElementById("markdown");
  var REASON_CAP = 200;
  var QUOTE_CAP = 50;
  var UNACCOUNTED_CAP = 50;

  function el(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = text;
    return node;
  }

  // Everything from the previous report goes before the new one is drawn.
  function reset() {
    root.textContent = "";
    markdownDetails.hidden = true;
    markdownDetails.open = false;
    markdown.textContent = "";
  }

  function isBidi(code) {
    return code === 0x061c || code === 0x200e || code === 0x200f ||
      (code >= 0x202a && code <= 0x202e) || (code >= 0x2066 && code <= 0x2069);
  }
  function isZeroWidth(code) {
    return (code >= 0x200b && code <= 0x200d) || code === 0x2060 || code === 0xfeff;
  }

  function visible(input, maxChars, singleLine) {
    if (typeof input !== "string") return "";
    if (maxChars === undefined) maxChars = 400;
    if (singleLine === undefined) singleLine = true;
    var pieces = [];
    for (var ch of input) {
      var code = ch.codePointAt(0);
      if (ch === "\n" || ch === "\t") {
        pieces.push(singleLine ? "\\u{" + code.toString(16).toUpperCase().padStart(2, "0") + "}" : ch);
        continue;
      }
      if (code <= 0x1f || (code >= 0x7f && code <= 0x9f)) {
        pieces.push("\\u{" + code.toString(16).toUpperCase().padStart(2, "0") + "}");
      } else if (isBidi(code) || isZeroWidth(code) || (code >= 0xe0000 && code <= 0xe007f) || (code >= 0xfe00 && code <= 0xfe0f)) {
        pieces.push("\\u{" + code.toString(16).toUpperCase().padStart(code <= 0xffff ? 4 : 1, "0") + "}");
      } else {
        pieces.push(ch);
      }
    }
    var total = 0;
    pieces.forEach(function (piece) { total += Array.from(piece).length; });
    if (total <= maxChars) return pieces.join("");
    var kept = "";
    var keptChars = 0;
    for (var i = 0; i < pieces.length; i++) {
      var length = Array.from(pieces[i]).length;
      if (keptChars + length > maxChars) break;
      kept += pieces[i];
      keptChars += length;
    }
    return kept + "…[+" + (total - keptChars) + " chars]";
  }

  function verdictLabel(verdict) {
    return verdict === "NOT_RUN" ? "NOT RUN" : String(verdict || "NOT RUN");
  }

  function tiles(entries) {
    var list = el("ul", "tiles");
    list.setAttribute("aria-label", "Verdict counts");
    entries.forEach(function (entry) {
      var item = el("li", entry.kind + (entry.secondary ? " secondary" : ""));
      item.appendChild(el("span", "tile-number", String(entry.count)));
      item.appendChild(el("span", "tile-label", entry.label));
      list.appendChild(item);
    });
    return list;
  }

  function renderCitedBlock(block) {
    var pre = el("pre", "cited-lines");
    var lines = block && Array.isArray(block.lines) ? block.lines : [];
    lines.forEach(function (line, index) {
      var number = el("span", "line-number", String(line.number));
      number.setAttribute("aria-hidden", "true");
      pre.appendChild(number);
      (line.segments || []).forEach(function (segment) {
        if (segment.marked) {
          var mark = document.createElement("mark");
          mark.textContent = segment.text;
          pre.appendChild(mark);
        } else {
          pre.appendChild(document.createTextNode(segment.text));
        }
      });
      if (index < lines.length - 1) pre.appendChild(document.createTextNode("\n"));
    });
    return pre;
  }

  function citationBlock(label, checked, fileIndex, block) {
    var wrap = el("div", "citation");
    var citation = checked.citation || {};
    var entry = (fileIndex || []).find(function (file) { return file.id === citation.file; });
    var path = entry ? entry.path : (citation.file || "?");
    var lineStart = Math.trunc(Number(citation.line_start) || 0);
    var lineEnd = Math.trunc(Number(citation.line_end) || 0);
    if (lineEnd < lineStart) lineEnd = lineStart;
    var headText = label + ": " + visible(path, 120) + ":" + lineStart + "-" + lineEnd;
    var sane = entry && typeof citation.file === "string" && lineStart >= 1 && lineEnd >= lineStart;
    if (sane) {
      var button = el("button", "loc", headText);
      button.type = "button";
      button.addEventListener("click", function () {
        vscode.postMessage({
          type: "open",
          file: citation.file,
          line_start: lineStart,
          line_end: lineEnd
        });
      });
      wrap.appendChild(button);
    } else {
      wrap.appendChild(el("p", "citation-head", headText));
    }

    var check = checked.check;
    if (block) {
      wrap.appendChild(renderCitedBlock(block));
      if (!block.marked && check && check.ok) {
        wrap.appendChild(
          el("p", "check-note", "(could not mark the quote here; the core's check passed)")
        );
      }
    }
    if (citation.quote && (!block || !block.marked)) {
      if (block) wrap.appendChild(el("p", "quote-label", "Savant's quote (not found in these lines):"));
      wrap.appendChild(el("pre", "quote", visible(citation.quote, 400, false)));
    }

    if (check && !check.ok) {
      var list = el("ul", "check-reasons");
      (check.reasons || []).forEach(function (reason) {
        list.appendChild(el("li", null, visible(reason, 300)));
      });
      wrap.appendChild(list);
    }
    return wrap;
  }

  function renderItem(item, fileIndex, citedEntry) {
    var verdictClass = "v-" + String(item.final_verdict || "NOT_RUN").toLowerCase().replace(/_/g, "");
    var article = el("article", "item " + verdictClass);
    article.appendChild(el("h3", null, "[" + visible(item.id, 80) + "] " + visible(item.subject, 200)));
    var verdictLine = el("p", "verdict");
    verdictLine.appendChild(document.createTextNode("Verdict: "));
    verdictLine.appendChild(
      el("span", "verdict-chip " + verdictClass, visible(verdictLabel(item.final_verdict), 80))
    );
    if (item.downgraded) {
      verdictLine.appendChild(
        document.createTextNode(
          " (downgraded from " + visible(item.original_verdict || "(missing)", 80) + ")"
        )
      );
    }
    article.appendChild(verdictLine);
    if (item.downgraded) {
      article.appendChild(el("p", null, "Savant said " + visible(item.original_verdict || "(missing)", 80) + "; citation check failed:"));
      var reasons = el("ul");
      (item.downgrade_reasons || []).forEach(function (reason) {
        reasons.appendChild(el("li", null, visible(reason, 300)));
      });
      article.appendChild(reasons);
    }
    if (item.source) {
      article.appendChild(
        citationBlock("Source", item.source, fileIndex, citedEntry && citedEntry.source)
      );
    }
    (item.evidence || []).forEach(function (checked, index) {
      var evidenceBlock =
        citedEntry && Array.isArray(citedEntry.evidence) ? citedEntry.evidence[index] : null;
      article.appendChild(citationBlock("Evidence " + (index + 1), checked, fileIndex, evidenceBlock));
    });
    if (item.explanation) {
      article.appendChild(el("p", null, "Explanation: " + visible(item.explanation, 400)));
    }
    return article;
  }

  function render(report, markdownText, cited) {
    reset();
    var totals = report.totals || {};
    root.appendChild(tiles([
      { label: "VERIFIED", count: totals.verified || 0, kind: "v-verified" },
      { label: "CONTRADICTED", count: totals.contradicted || 0, kind: "v-contradicted" },
      { label: "NOT RUN", count: totals.not_run || 0, kind: "v-notrun" },
      { label: "DOWNGRADED", count: totals.downgraded || 0, kind: "v-neutral", secondary: true },
      { label: "REPAIRED", count: totals.repaired || 0, kind: "v-neutral", secondary: true }
    ]));
    root.appendChild(el("p", "counts",
      (totals.verified || 0) + " verified · " + (totals.contradicted || 0) + " contradicted · " +
      (totals.not_run || 0) + " not run · " + (totals.downgraded || 0) + " downgraded · " +
      (totals.repaired || 0) + " repaired"));
    root.appendChild(el("p", "status", "Run status: " + (report.status === "COMPLETE" ? "COMPLETE" : "INCOMPLETE")));
    if (report.status !== "COMPLETE") {
      var banner = el("div", "banner");
      banner.setAttribute("role", "alert");
      banner.appendChild(el("p", "banner-title", "INCOMPLETE"));
      var list = el("ul");
      (report.incomplete_reasons || []).forEach(function (reason) {
        list.appendChild(el("li", null, visible(reason, 300)));
      });
      banner.appendChild(list);
      root.appendChild(banner);
    }

    var citedList = Array.isArray(cited) ? cited : [];
    var citedByItem = new Map();
    (report.items || []).forEach(function (item, index) {
      citedByItem.set(item, citedList[index] || null);
    });

    [["CONTRADICTED", "CONTRADICTED"], ["NOT_RUN", "NOT RUN"], ["VERIFIED", "VERIFIED"]].forEach(function (group) {
      var items = (report.items || []).filter(function (item) { return item.final_verdict === group[0]; });
      if (items.length === 0) return;
      var section = el("section");
      section.appendChild(el("h2", null, group[1] + " (" + items.length + ")"));
      items.forEach(function (item) {
        section.appendChild(renderItem(item, report.file_index || [], citedByItem.get(item)));
      });
      root.appendChild(section);
    });
    if (markdownText) {
      markdownDetails.hidden = false;
      markdown.textContent = markdownText;
    }
  }

  // Absence: every sentence comes from the core's view model. This only lays
  // it out, with textContent, capped lists and a DocumentFragment.
  function listOf(value) {
    return Array.isArray(value) ? value : [];
  }

  function absenceLabel(claim) {
    return claim && claim.verdict_label ? claim.verdict_label : "NOT RUN";
  }

  function absenceKind(label) {
    if (label === "PROVEN ABSENT") return "v-proven";
    if (label === "FOUND") return "v-found";
    if (label === "CONTESTED") return "v-contested";
    return "v-notrun";
  }

  function seeAll(view) {
    return view && view.see_all ? view.see_all : "see the JSON for all";
  }

  function appendCapped(parent, tag, items, cap, maxChars, view) {
    var frag = document.createDocumentFragment();
    items.slice(0, cap).forEach(function (entry) {
      frag.appendChild(el(tag, null, visible(entry, maxChars)));
    });
    parent.appendChild(frag);
    if (items.length > cap) {
      parent.appendChild(el(tag, "more", "and " + (items.length - cap) + " more (" + visible(seeAll(view), 200) + ")"));
    }
  }

  function renderAbsenceClaim(claim, view, links) {
    var label = absenceLabel(claim);
    var kind = absenceKind(label);
    var card = el("section", "item absence-card " + kind);
    var heading = el("h3", "absence-heading");
    heading.appendChild(el("span", "verdict-chip " + kind, visible(label, 20)));
    heading.appendChild(document.createTextNode(" [" + visible(claim.id, 80) + "] " + visible(claim.statement, 300)));
    card.appendChild(heading);

    if (claim.headline) card.appendChild(el("p", "absence-sentence", visible(claim.headline, 2000)));
    if (claim.warning) card.appendChild(el("p", "warning", visible(claim.warning, 300)));
    if (claim.accounting) card.appendChild(el("p", "accounting", visible(claim.accounting, 120)));

    var terms = listOf(claim.terms);
    if (terms.length > 0) {
      var termsLine = el("p", "terms");
      termsLine.appendChild(el("strong", null, "Terms: "));
      terms.forEach(function (term, index) {
        if (index > 0) termsLine.appendChild(document.createTextNode(", "));
        termsLine.appendChild(el("code", null, visible(term, 80)));
      });
      card.appendChild(termsLine);
    }

    var reasons = listOf(claim.reasons);
    if (reasons.length > 0) {
      card.appendChild(el("h4", null, "Why it is NOT RUN"));
      var reasonsList = el("ul", "absence-reasons");
      appendCapped(reasonsList, "li", reasons, REASON_CAP, 2000, view);
      card.appendChild(reasonsList);
    }

    listOf(claim.groups).forEach(function (group) {
      var items = listOf(group.items);
      if (items.length === 0) return;
      card.appendChild(el("h4", null, visible(group.title, 80) + " (" + items.length + ")"));
      var frag = document.createDocumentFragment();
      items.slice(0, QUOTE_CAP).forEach(function (item) {
        var quote = el("blockquote", "absence-quote");
        var where = el("p", "where");
        if (item.stance) where.appendChild(el("span", "stance", visible(item.stance, 40) + " "));
        var link = links && Object.prototype.hasOwnProperty.call(links, item.place) ? links[item.place] : null;
        if (link) {
          var button = el("button", "loc", visible(item.place, 240));
          button.type = "button";
          button.addEventListener("click", function () {
            vscode.postMessage({
              type: "open",
              file: link.file,
              line_start: link.line_start,
              line_end: link.line_end
            });
          });
          where.appendChild(button);
        } else {
          where.appendChild(document.createTextNode(visible(item.place, 240)));
        }
        quote.appendChild(where);
        if (item.note) quote.appendChild(el("p", "mention-note", visible(item.note, 400)));
        if (item.quote) quote.appendChild(el("pre", "quote", visible(item.quote, 600, false)));
        var problems = listOf(item.problems);
        if (problems.length > 0) {
          var problemList = el("ul", "check-reasons");
          appendCapped(problemList, "li", problems, REASON_CAP, 600, view);
          quote.appendChild(problemList);
        }
        frag.appendChild(quote);
      });
      card.appendChild(frag);
      if (items.length > QUOTE_CAP) {
        card.appendChild(el("p", "more", "and " + (items.length - QUOTE_CAP) + " more (" + visible(seeAll(view), 200) + ")"));
      }
    });

    var unaccounted = listOf(claim.unaccounted);
    if (unaccounted.length > 0) {
      card.appendChild(el("h4", null, "Places not explained by a checked quote (" + unaccounted.length + ")"));
      var unaccountedList = el("ul");
      appendCapped(unaccountedList, "li", unaccounted, UNACCOUNTED_CAP, 240, view);
      card.appendChild(unaccountedList);
    }

    if (claim.searched_for) card.appendChild(el("p", null, visible(claim.searched_for, 500)));
    if (claim.explanation) card.appendChild(el("p", null, visible(claim.explanation, 500)));

    var history = listOf(claim.history);
    if (history.length > 0) {
      var historyDetails = el("details");
      historyDetails.appendChild(el("summary", null, "History (" + history.length + " rounds)"));
      var historyList = el("ul");
      appendCapped(historyList, "li", history, REASON_CAP, 600, view);
      historyDetails.appendChild(historyList);
      card.appendChild(historyDetails);
    }

    if (claim.caveat) card.appendChild(el("p", "caveat", visible(claim.caveat, 200)));
    return card;
  }

  function renderAbsence(view, markdownText, totals, links) {
    reset();
    totals = totals || {};
    root.appendChild(tiles([
      { label: "PROVEN ABSENT", count: totals.proven_absent || 0, kind: "v-proven" },
      { label: "FOUND", count: totals.found || 0, kind: "v-found" },
      { label: "CONTESTED", count: totals.contested || 0, kind: "v-contested" },
      { label: "NOT RUN", count: totals.not_run || 0, kind: "v-notrun" },
      { label: "REPAIRED", count: totals.repaired || 0, kind: "v-neutral", secondary: true }
    ]));
    if (!view || typeof view !== "object") {
      root.appendChild(el("p", null, "This report could not be shown here. The Markdown below has it."));
    } else {
      root.appendChild(el("p", "counts", visible(view.summary, 400)));
      root.appendChild(el("p", "status", "Run status: " + visible(view.status, 20)));
      if (!view.complete) {
        var banner = el("div", "banner");
        banner.setAttribute("role", "alert");
        banner.appendChild(el("p", "banner-title", "INCOMPLETE"));
        var incomplete = listOf(view.incomplete_reasons);
        if (incomplete.length > 0) {
          var incompleteList = el("ul");
          appendCapped(incompleteList, "li", incomplete, REASON_CAP, 500, view);
          banner.appendChild(incompleteList);
        }
        root.appendChild(banner);
      }
      if (view.scope) root.appendChild(el("p", null, visible(view.scope, 600)));
      if (view.beyond_terms) root.appendChild(el("p", null, visible(view.beyond_terms, 300)));

      var claims = listOf(view.claims);
      root.appendChild(el("h2", null, "Claims (" + claims.length + ")"));
      var claimFrag = document.createDocumentFragment();
      claims.forEach(function (claim) { claimFrag.appendChild(renderAbsenceClaim(claim, view, links)); });
      root.appendChild(claimFrag);

      var passes = listOf(view.passes);
      if (passes.length > 0) {
        root.appendChild(el("h2", null, "Repair passes"));
        var passList = el("ul");
        appendCapped(passList, "li", passes, REASON_CAP, 600, view);
        root.appendChild(passList);
      }

      if (view.coverage_notes) root.appendChild(el("p", null, visible(view.coverage_notes, 500)));

      var runNotes = listOf(view.run_notes);
      if (runNotes.length > 0) {
        root.appendChild(el("h2", null, "Run notes"));
        var notesList = el("ul");
        appendCapped(notesList, "li", runNotes, REASON_CAP, 500, view);
        root.appendChild(notesList);
      }

      var skipped = listOf(view.skipped);
      if (skipped.length > 0) {
        root.appendChild(el("h2", null, "Skipped paths (" + skipped.length + ")"));
        var skippedList = el("ul");
        appendCapped(skippedList, "li", skipped, REASON_CAP, 400, view);
        root.appendChild(skippedList);
      }

      if (view.what_this_proves) {
        root.appendChild(el("h2", null, "What this proves"));
        root.appendChild(el("p", null, visible(view.what_this_proves, 1000)));
      }
    }
    if (markdownText) {
      markdownDetails.hidden = false;
      markdown.textContent = markdownText;
    }
  }

  window.addEventListener("message", function (event) {
    var message = event.data;
    if (!message) return;
    if (message.type === "report") render(message.report, message.markdown, message.cited);
    if (message.type === "absence") renderAbsence(message.view, message.markdown, message.totals, message.links);
  });

  vscode.postMessage({ type: "ready" });
})();
</script>
</body>
</html>`;
}

// ---------------------------------------------------------------------------
// Saving and replaying runs

async function offerSaveRun(bundleJson, responseJson, report, repairDocuments = [], summary = null) {
  const totals = report.totals || {};
  const line =
    summary ||
    `${totals.verified} verified, ${totals.contradicted} contradicted, ${totals.not_run} not run`;
  const choice = await vscode.window.showInformationMessage(
    `Savant Verify: ${line}. Save this run?`,
    "Save run",
    "Not now"
  );
  if (choice !== "Save run") return;

  const folders = await vscode.window.showOpenDialog({
    canSelectFiles: false,
    canSelectFolders: true,
    canSelectMany: false,
    openLabel: "Save the run into this folder",
  });
  if (!folders || !folders[0]) return;

  await vscode.workspace.fs.writeFile(
    vscode.Uri.joinPath(folders[0], "bundle.json"),
    Buffer.from(bundleJson, "utf8")
  );
  await vscode.workspace.fs.writeFile(
    vscode.Uri.joinPath(folders[0], "response.json"),
    Buffer.from(responseJson, "utf8")
  );
  for (const [name, document] of repairDocuments) {
    await vscode.workspace.fs.writeFile(
      vscode.Uri.joinPath(folders[0], name),
      Buffer.from(JSON.stringify(document, null, 2), "utf8")
    );
  }
  vscode.window.showInformationMessage(`Savant Verify: saved the run to ${folders[0].fsPath}.`);
}

// A saved run folder holds bundle.json and response.json. Anything else is
// named plainly, before any file is read.
async function missingRunFile(folder) {
  for (const name of ["bundle.json", "response.json"]) {
    try {
      const stat = await vscode.workspace.fs.stat(vscode.Uri.joinPath(folder, name));
      if (stat.type !== vscode.FileType.File) return name;
    } catch {
      return name;
    }
  }
  return null;
}

function showInvalidJson(name) {
  vscode.window.showErrorMessage(
    `Savant Verify: ${name} is not valid JSON, so this saved run cannot be replayed.`
  );
}

function savedRunTitle(folder) {
  const base = folder.path.split(/[\\/]/).filter(Boolean).pop() || "saved run";
  return `Savant Verify: ${visible(base, 60)}`;
}

// The one replay path: Open Saved Run… and the recorded demos both use it.
async function replayFolder(context, folder, title) {
  const missing = await missingRunFile(folder);
  if (missing) {
    const choice = await vscode.window.showErrorMessage(
      `Savant Verify: that folder is not a saved run, because it has no ${missing}. ` +
        "A saved run folder holds bundle.json and response.json; the repository's are in demo/<name>/run. " +
        "To see one without picking a folder, use Open a Recorded Demo.",
      "Open a Recorded Demo"
    );
    if (choice === "Open a Recorded Demo") {
      await vscode.commands.executeCommand("savantVerify.demo");
    }
    return false;
  }

  let bundleText;
  let responseText;
  try {
    bundleText = Buffer.from(
      await vscode.workspace.fs.readFile(vscode.Uri.joinPath(folder, "bundle.json"))
    ).toString("utf8");
    responseText = Buffer.from(
      await vscode.workspace.fs.readFile(vscode.Uri.joinPath(folder, "response.json"))
    ).toString("utf8");
  } catch (error) {
    output.appendLine(`Could not read the saved run in ${folder.fsPath}: ${errorMessage(error)}`);
    vscode.window.showErrorMessage(
      "Savant Verify: this saved run could not be read. The folder holds the files, but their contents are not readable."
    );
    return false;
  }

  let bundle;
  try {
    bundle = JSON.parse(bundleText);
  } catch {
    showInvalidJson("bundle.json");
    return false;
  }
  try {
    JSON.parse(responseText);
  } catch {
    showInvalidJson("response.json");
    return false;
  }
  const bundleObject = bundle && typeof bundle === "object" ? bundle : {};

  const repairFiles = [];
  try {
    const entries = await vscode.workspace.fs.readDirectory(folder);
    for (const [name, type] of entries) {
      const match = /^repair-(\d+)\.json$/.exec(name);
      if (!match || type !== vscode.FileType.File) continue;
      repairFiles.push({ number: Number(match[1]), name });
    }
  } catch (error) {
    output.appendLine(`Could not list the saved run in ${folder.fsPath}: ${errorMessage(error)}`);
    vscode.window.showErrorMessage(
      "Savant Verify: this saved run could not be listed. Try a different folder."
    );
    return false;
  }
  repairFiles.sort((left, right) => left.number - right.number);

  const repairs = [];
  for (const entry of repairFiles) {
    let text;
    try {
      text = Buffer.from(
        await vscode.workspace.fs.readFile(vscode.Uri.joinPath(folder, entry.name))
      ).toString("utf8");
    } catch (error) {
      output.appendLine(`Could not read ${entry.name}: ${errorMessage(error)}`);
      vscode.window.showErrorMessage(
        `Savant Verify: ${entry.name} could not be read, so this saved run cannot be replayed.`
      );
      return false;
    }
    try {
      repairs.push(JSON.parse(text));
    } catch {
      showInvalidJson(entry.name);
      return false;
    }
  }

  try {
    // An absence run has its own reply shape, so the general replay refuses
    // it (review fix R41). Its saved occurrence cap is in response.json.
    if (bundleObject.mode === "absence") {
      const maxOccurrences = savedMaxOccurrences(responseText);
      const reportJson = core().absence_replay_run(
        bundleText,
        responseText,
        JSON.stringify(repairs),
        maxOccurrences
      );
      const report = JSON.parse(reportJson);
      await mapReplayedFiles(bundleObject);
      const claimsFile = (bundleObject.files || []).find((file) => file.role === "claims");
      showAbsenceReportPanel(context, reportJson, report, title);
      if (claimsFile) {
        publishAbsenceDiagnostics(report, {
          path: claimsFile.path,
          text: claimsFile.text || "",
        });
      }
    } else {
      const reportJson = core().replay_run(bundleText, responseText, JSON.stringify(repairs));
      const report = JSON.parse(reportJson);
      await mapReplayedFiles(bundleObject);
      showReportPanel(context, reportJson, report, title, bundleObject.files);
      publishDiagnostics(report);
    }
  } catch (error) {
    output.appendLine(`Could not replay ${folder.fsPath}: ${errorMessage(error)}`);
    vscode.window.showErrorMessage(
      "Savant Verify: this saved run could not be replayed, because its contents are incomplete or do not match. Nothing was sent anywhere."
    );
    return false;
  }

  return true;
}

async function replayRun(context) {
  const folders = await vscode.window.showOpenDialog({
    canSelectFiles: false,
    canSelectFolders: true,
    canSelectMany: false,
    openLabel: "Open a saved run folder",
    defaultUri: vscode.workspace.workspaceFolders && vscode.workspace.workspaceFolders[0].uri,
  });
  if (!folders || !folders[0]) return;
  await replayFolder(context, folders[0], savedRunTitle(folders[0]));
}

// One click, no key, no folder dialog.
async function openDemo(context, name) {
  let demo = typeof name === "string" && name.trim() !== "" ? name.trim() : null;

  if (!demo) {
    const pick = await vscode.window.showQuickPick(
      DEMO_INFO.map((entry) => ({ label: entry.name, description: entry.description })),
      { title: "Open a Recorded Demo", placeHolder: "Pick a recorded run to replay" }
    );
    if (!pick) return;
    demo = pick.label;
  } else if (!DEMO_INFO.some((entry) => entry.name === demo)) {
    vscode.window.showErrorMessage(
      `Savant Verify: there is no recorded demo called ${visible(demo, 80)}. ` +
        `The recorded demos are ${DEMO_INFO.map((entry) => entry.name).join(", ")}.`
    );
    return;
  }

  const folder = vscode.Uri.joinPath(context.extensionUri, "demos", demo);
  const replayed = await replayFolder(context, folder, `Savant Verify: ${demo} demo`);
  if (replayed) {
    vscode.window.showInformationMessage(
      `Savant Verify: replayed the recorded ${demo} demo. No API call was made.`
    );
  }
}

module.exports = { activate, deactivate };

=== END FILE ===

Note for the reviewer: the extension caches one `splitLines` result per file id while building a report's cited blocks, and calls `citedBlock` on the cited slice (with a sentinel only when the slice ends on an empty line) so a file is never re-split per citation. `absenceLinks` builds a `Map` and returns `Object.fromEntries`, so place strings such as `__proto__` are ordinary own properties. The only judgement call was keeping the absence place button inline inside its `where` paragraph while reusing the same `loc` button class and `open` message shape.
