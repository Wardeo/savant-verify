Make the VS Code extension's first minute work for a contest judge who installs it with **no SubQ key**. The extension (`vscode/extension.js`, `vscode/package.json`, `vscode/README.md`), its end-to-end test (`vscode/test/suite.js`) and the CI workflow (`.github/workflows/ci.yml`) are attached.

Hold this to a high bar for UX, UI and security. A judge installs the packaged `.vsix`, gives it about a minute, and decides. Everything they see must be correct, plainly worded and calm; nothing may be faked, hard-coded twice, or unsafe.

## What a judge sees today (found by running the packaged extension in a real VS Code, dark and light themes)

- V1. **No demo inside the extension.** The vsix ships only `extension.js` and `wasm/`. A judge who installs just the vsix has nothing to replay. With the repository open, "Open Saved Run…" shows a bare folder dialog at the repo root with no hint that the runs live in `demo/<name>/run`. A no-key judge does not reach a demo in under a minute.
- V2. Picking the wrong folder (`demo/transcript` instead of `demo/transcript/run`) shows a raw `Savant Verify: Error: ENOENT: no such file or directory, open '/work/demo/transcript/bundle.json'`.
- V3. No first-run guidance: no Getting Started walkthrough. "Audit…" with no key warns `no SubQ API key stored.` with only a "Set key" button and never says the demos need no key.
- V4. Every replay opens another tab, all titled "Savant Verify Report" (five tabs after five demos). The judge cannot tell which run a tab shows.
- V5. In the report panel, Source and Evidence locations (`path:start-end`) are plain text: no mouse or keyboard way from a finding to its line. Tab reaches only the `<details>` toggles.
- V6. The panel's verdicts carry no color in either theme: every card's left border is the same gray, and the counts are one bold line. Hard to scan.
- V7. Hovers and the Problems panel quote the evidence but do not link to it. For drift runs the evidence exists only inside the bundle.
- V8. `vscode/README.md` starts with commands; it does not say how to install the vsix or how to see a demo without a key.
- V9. The webview sets no `localResourceRoots` (the default allows the workspace and extension folders). The CSP already blocks loads; tighten it anyway.

What already works and must keep working exactly as today: all five demos replay (squiggles, hovers, absence mode, the tamper check), the absence Audit… flow, the R9 rule (findings go on a workspace file only when its text is exactly what Savant read, otherwise on a read-only `savant-verify-bundle:` copy), the display sanitizer `visible()`, and the strict CSP. Every existing check in `vscode/test/suite.js` must still pass.

## What to build

### V1. Recorded demos inside the extension, one click, no key

- **Packaging.** Add `vscode/scripts/bundle-demos.js` (Node standard library only, no dependencies). It copies every file in `../demo/<name>/run/` (relative to `vscode/`) into `vscode/demos/<name>/` for the five demos `transcript`, `story`, `drift`, `drift-max`, `absence`, byte for byte, after removing any stale `vscode/demos/<name>/`. It copies only regular files named `bundle.json`, `response.json` or `repair-<digits>.json`; anything else in the folder is an error naming the file. A missing demo folder, or one without `bundle.json` and `response.json`, is an error naming it; on any error it exits non-zero having printed one plain line, and copies nothing more. It prints one line per demo (`transcript: 3 files`). Wire it as `"vscode:prepublish": "node scripts/bundle-demos.js"` in `vscode/package.json` (`vsce package` runs it), add `demos/**` to `files` (and not `scripts/`), and add `vscode/.gitignore` with `demos/` so the copies are never committed. The repository's `demo/` stays the one source of truth.
- **Command** `savantVerify.demo`, titled `Savant Verify: Open a Recorded Demo (no key needed)`, added to `contributes.commands` and `activationEvents`.
  - Called with a demo name string (`executeCommand("savantVerify.demo", "drift-max")`), it replays that demo directly. An unknown name gets a plain error listing the five names. This form is what the walkthrough links and the tests use.
  - Called with no argument, it shows a QuickPick of the five demos in the order above. Each item's `label` contains the demo's name, and its `description` or `detail` is one plain line saying what was audited against what. Write those five lines as one constant table in `extension.js`, with **no numbers in them** (counts come from the replay itself). Suggested wording: transcript "An agent's work session against the git log, PR records and CI logs"; story "A Definition of Done against status notes, a diff, PRs, CI and benchmarks"; drift "ripgrep's docs against its source code"; drift-max "ripgrep's docs against ripgrep and the regex and walkdir crates it uses"; absence "Negative claims proven over all of ripgrep's docs and code". Check each against the attached test and the demo names; keep them accurate and short.
  - It reads the run from `vscode.Uri.joinPath(context.extensionUri, "demos", name)` and replays it through **the same code path as Open Saved Run…** (factor the folder-reading part of `replayRun` into one function that takes a folder Uri and a display name, and call it from both). No folder dialog, no key, no network.
  - Afterwards, show one information message: `Savant Verify: replayed the recorded <name> demo. No API call was made.` (no modal).
- **Menu.** In `showMenu`, make the first item `$(play) Open a Recorded Demo…` with detail `See Savant's findings on a recorded run. No key needed.` and `command: "savantVerify.demo"`. Keep the other four after it.

### V2. A plain message for a folder that is not a saved run

In the shared replay function, before reading anything, check (with `vscode.workspace.fs.stat`) that the folder holds `bundle.json` and `response.json`. If either is missing, show one error and stop: `Savant Verify: that folder is not a saved run, because it has no bundle.json. A saved run folder holds bundle.json and response.json; the repository's are in demo/<name>/run. To see one without picking a folder, use Open a Recorded Demo.` (say `response.json` when that is the missing one), with a button `Open a Recorded Demo` that runs the demo command. If `bundle.json`, `response.json` or a repair file is not valid JSON, say which file and that it is not valid JSON. No message may contain a raw exception, `ENOENT`, `EntryNotFound`, `FileSystemError`, `Error:` or an absolute path; for anything unexpected, write a short plain sentence and put the technical detail (passed through `visible()`) in the output channel only.

### V3. First-run guidance

- **Walkthrough.** Add `contributes.walkthroughs` with one walkthrough, id `savantVerify.start`, title `Get started with Savant Verify`, a one-line description, and three steps:
  1. `See a recorded demo`: what a demo is, that it needs no key, and a button link `[Open a recorded demo](command:savantVerify.demo)`.
  2. `Read a finding`: red is CONTRADICTED (or FOUND), yellow is NOT RUN (or CONTESTED), blue is VERIFIED (or PROVEN ABSENT); hover a squiggle or open the Problems panel; NOT RUN is never a pass.
  3. `Audit your own files`: set a key (`command:savantVerify.setKey`), then `command:savantVerify.audit`.
  Each step's `media` is `{ "markdown": "walkthrough/<step>.md" }` with a short Markdown file under `vscode/walkthrough/` (text only, no images, no HTML, no links to the web). Add `walkthrough/**` to `files`.
- **No key.** Where Audit… (both the audit modes and absence) finds no stored key, the warning becomes `Savant Verify: Audit… needs a SubQ API key. The recorded demos need none.` with the buttons `Open a Recorded Demo` (first) and `Set Key`. Choosing the first runs the demo command with no argument.

### V4. One report panel, titled for its run

Keep one panel for the whole session. The first report creates it; later reports reuse it (`reveal` it in its column without stealing focus from nothing: `panel.reveal(undefined, false)`), set `panel.title`, and post the new report. Handle the ready handshake once: queue the latest message until the webview says `ready`, then post it; after that, post directly. When the user closes the panel, forget it so the next report makes a new one. Titles:
- a demo: `Savant Verify: <name> demo` (e.g. `Savant Verify: drift-max demo`);
- a saved run: `Savant Verify: <folder name>` (the basename, through `visible()`, capped at 60 characters);
- a live audit: `Savant Verify: <mode> audit`.
The webview must clear everything from the previous report before rendering the new one (it already resets `root`; also reset the Markdown `<details>` to hidden and collapsed).

### V5. Locations in the panel are buttons that open the line

For transcript, drift and story reports, render each citation's head line (`Source: path:start-end`, `Evidence N: path:start-end`) as a real `<button type="button" class="loc">` whose text is that same line. Activating it (click, Enter or Space) posts `{ type: "open", file, line_start, line_end }` with the citation's file **id** (not a path) and its lines. In the extension:
- accept only `type: "open"` messages whose `file` is a string id present in **the current report's** `file_index`, and whose lines are integers with `1 <= line_start <= line_end`; silently ignore anything else (write one line to the output channel). Never open a path the webview sends.
- resolve the id to its path through `file_index`, then to a Uri with the same R9 mapping used for diagnostics (`resolveUri`, which after this change covers evidence files too, see V7), open it in `ViewColumn.One` (so the panel stays visible beside it is fine too; pick one and be consistent), select `line_start..line_end` and reveal it in the center. A line beyond the document's end is clamped, never thrown.
Absence panel: leave its places as text (its view model gives places as strings only and the core must not change).

### V6. Color and a summary the eye can scan, never color alone

- In the audit panel, above the existing counts line, show **count tiles** as a `<ul aria-label="Verdict counts">`: VERIFIED, CONTRADICTED, NOT RUN with large numbers and text labels, then DOWNGRADED and REPAIRED as smaller secondary tiles. Keep the existing counts line and run status below (they are the precise record).
- In the absence panel, the same tiles from the report's totals: PROVEN ABSENT, FOUND, CONTESTED, NOT RUN, then REPAIRED. The extension must still never write a sentence of its own about a verdict: tiles are numbers with the core's labels, and the summary sentence stays the core's `view.summary`.
- Give each verdict one theme color, used for its tile's top or left border, its card's 4 px left border (`.item`) and its absence verdict chip border, always next to the written label:
  - CONTRADICTED and FOUND: `var(--vscode-editorError-foreground)`;
  - NOT RUN and CONTESTED: `var(--vscode-editorWarning-foreground)`;
  - VERIFIED and PROVEN ABSENT: `var(--vscode-testing-iconPassed, var(--vscode-editorInfo-foreground))`;
  - DOWNGRADED and REPAIRED tiles: `var(--vscode-panel-border)`.
  Text stays `var(--vscode-foreground)` (or `descriptionForeground` for secondary text), so contrast follows the user's theme. Add a `@media (forced-colors: active)` block that keeps every border visible with system colors (`CanvasText`) and keeps the buttons' outlines.
- **Keyboard and focus**: buttons get `:focus-visible { outline: 2px solid var(--vscode-focusBorder); outline-offset: 2px; }`; a `.loc` button looks like a link-styled code line (`var(--vscode-textLink-foreground)`, `var(--vscode-editor-font-family)`, no background, left-aligned, wraps with `overflow-wrap: anywhere`), with an underline on hover and focus. The tab order follows the visual order. No positive `tabindex`.

### V7. Evidence links in hovers and the Problems panel

- In `publishDiagnostics`, give each diagnostic `relatedInformation`: one `vscode.DiagnosticRelatedInformation` per evidence citation of the item (at most 5), located at the evidence file's `line_start-1 .. line_end-1` (whole lines), with the message `Evidence N: "<quote>"` where the quote goes through `visible(quote, 160)`. Skip a citation whose file id is not in `file_index` or whose lines are not sane integers.
- So that those links (and V5's buttons) work for every run, `mapReplayedFiles` must map **every** file in the bundle (claims and evidence), with the same rule as today: the workspace file if its text is exactly what Savant read (CRLF-normalized, as now), otherwise a read-only `savant-verify-bundle:` copy holding the bundled text. Keep the output-channel note, counting claims and evidence copies separately. A live audit already maps every file it read; keep that.
- Absence diagnostics: unchanged.

### V8. README

Rewrite the top of `vscode/README.md` so the first section is **Try it in a minute (no key)**: install the vsix (`code --install-extension savant-verify.vsix`, or Extensions view → `…` → Install from VSIX…), then click **Savant Verify** in the status bar → **Open a Recorded Demo…**, or run the command from the Command Palette, or follow the Getting Started walkthrough. Then a short "What you are looking at" (colors and labels, hover, Problems panel, the report panel's location buttons, NOT RUN is never a pass). Keep the existing Commands (add the new one), Modes, Absence mode and Settings sections accurate. Update **Build**: `vsce package` must run inside `vscode/` of a full checkout, because `vscode:prepublish` copies the recorded runs from `../demo/`. Plain American English, short sentences.

### V9. Webview hardening

- `createWebviewPanel` options: `enableScripts: true`, `retainContextWhenHidden: true`, `localResourceRoots: []`, `enableFindWidget: true` (useful for long reports). Keep the CSP exactly as it is (`default-src 'none'; style-src 'nonce-…'; script-src 'nonce-…'`). No inline event handlers, no `style` attributes, no `innerHTML`/`insertAdjacentHTML`/`outerHTML`/`document.write` anywhere; every outside string through `textContent` after `visible()`.
- The webview's message listener accepts only `{type: "report"}` and `{type: "absence"}` from the extension, as now. The extension's `onDidReceiveMessage` handles only `ready` and `open` (validated as in V5).

## Rules

- Change only files under `vscode/` (new files there are fine). Nothing under `crates/`, `demo/`, `web/`, `tools/` or `.github/`. The Rust core, its WebAssembly binding and every report it produces stay byte-identical; the extension still only moves bytes, paints the UI and publishes diagnostics.
- `extension.js` stays plain CommonJS, no dependencies, no build step. `vscode/scripts/bundle-demos.js` uses only Node's standard library.
- No telemetry, no network calls other than the existing SubQ endpoint during a live audit, no new settings.
- Keep the R9 rule, the R10 line-break rule (`↵` on one line, never `\u{0A}`), and the second-layer sanitizer exactly as they behave now.
- The attached `vscode/test/suite.js` already contains the acceptance checks for this work (the `judgeChecks` function, written before this call). Do not change the test file; make the extension pass it. Read it closely: it stubs `showQuickPick`, `showOpenDialog`, `showErrorMessage` and `showWarningMessage` and inspects what the extension passes them, reads `extension.extensionPath + "/demos"`, checks `relatedInformation`, and counts webview tabs.

Return complete files for `vscode/extension.js`, `vscode/package.json`, `vscode/README.md`, `vscode/.gitignore`, `vscode/scripts/bundle-demos.js` and the three `vscode/walkthrough/*.md` files. After the file blocks, add a short note: anything a reviewer should look at, and any place where you had to choose between two readings of this prompt.
