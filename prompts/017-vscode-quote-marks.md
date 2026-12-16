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
