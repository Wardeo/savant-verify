# Savant exchange 016: 016-vscode-judge-path

- When (UTC): 2026-12-16T21:13:44+00:00
- Model: subq-savant-1.4
- HTTP: 200
- Seconds: 519.5
- finish_reason: stop
- Usage: `{"prompt_tokens": 31547, "completion_tokens": 46743, "total_tokens": 78290, "prompt_tokens_details": {"cached_tokens": 0}, "completion_tokens_details": {"reasoning_tokens": 22050}}`
- Timing: `{"first_reasoning_s": 313.7, "first_content_s": 313.7, "total_s": 519.5}`
- Files written from reply: vscode/.gitignore, vscode/scripts/bundle-demos.js, vscode/walkthrough/demo.md, vscode/walkthrough/finding.md, vscode/walkthrough/audit.md, vscode/package.json, vscode/README.md, vscode/extension.js

## Prompt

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


Context files sent: vscode/extension.js, vscode/package.json, vscode/README.md, vscode/test/suite.js, .github/workflows/ci.yml

## Reply

=== FILE: vscode/.gitignore ===
demos/
=== END FILE ===

=== FILE: vscode/scripts/bundle-demos.js ===
#!/usr/bin/env node
// Copies the recorded demo runs into the extension package.
// Standard library only. `vsce package` runs this through vscode:prepublish,
// so the packaged extension ships the same bytes as demo/<name>/run.

const fs = require("fs");
const path = require("path");

const DEMOS = ["transcript", "story", "drift", "drift-max", "absence"];
const ALLOWED = /^(bundle\.json|response\.json|repair-\d+\.json)$/;

const root = path.join(__dirname, "..");
const destinationRoot = path.join(root, "demos");

function fail(message) {
  console.error(`bundle-demos: ${message}`);
  process.exit(1);
}

function collect(name) {
  const source = path.join(root, "..", "demo", name, "run");
  let entries;
  try {
    entries = fs.readdirSync(source, { withFileTypes: true });
  } catch {
    fail(`demo/${name}/run is missing or cannot be read`);
  }

  const files = [];
  for (const entry of entries) {
    if (!entry.isFile() || !ALLOWED.test(entry.name)) {
      fail(
        `demo/${name}/run/${entry.name} is not a saved-run file ` +
          "(only bundle.json, response.json and repair-<digits>.json are copied)"
      );
    }
    files.push(entry.name);
  }

  if (!files.includes("bundle.json") || !files.includes("response.json")) {
    fail(`demo/${name}/run has no bundle.json and response.json`);
  }

  files.sort();
  return { source, files };
}

// Validate everything first, so an error copies nothing.
const collected = DEMOS.map((name) => ({ name, ...collect(name) }));

for (const { name, source, files } of collected) {
  const destination = path.join(destinationRoot, name);
  fs.rmSync(destination, { recursive: true, force: true });
  fs.mkdirSync(destination, { recursive: true });
  for (const file of files) {
    fs.copyFileSync(path.join(source, file), path.join(destination, file));
  }
  console.log(`${name}: ${files.length} files`);
}
=== END FILE ===

=== FILE: vscode/walkthrough/demo.md ===
A recorded demo is a saved run, replayed inside the extension: the exact bundle Savant audited, the reply it gave, and the checked report.

It makes no network call and needs no API key. Use the button above, or run **Savant Verify: Open a Recorded Demo (no key needed)** from the Command Palette.
=== END FILE ===

=== FILE: vscode/walkthrough/finding.md ===
A finding is a squiggle on the cited line, with a hover and an entry in the Problems panel.

- **Red**: CONTRADICTED, or FOUND in absence mode.
- **Yellow**: NOT RUN, or CONTESTED. NOT RUN is never a pass.
- **Blue**: VERIFIED, or PROVEN ABSENT.

Every verdict is also written out in words, so color is never the only signal.
=== END FILE ===

=== FILE: vscode/walkthrough/audit.md ===
An audit sends your claims and evidence to SubQ Savant, then checks every citation in code.

Set a key first with **Savant Verify: Set SubQ API Key**. The key is stored in VS Code Secret Storage, never in settings. Then run **Savant Verify: Audit…** and pick a mode.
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

Now the big one: extension.js. I'll write the complete file.

Let me carefully assemble it. I'll reuse the original text and make the edits.

I need to double check the webview script has no stray `${` besides nonce. In the HTML, `${nonce}` appears in CSP, style, script. The JS uses no template literals.

Writing now.

One thing: in the `tiles` function I use `entry.kind` etc.

Also note `String.raw` means `\n` in the webview script source stays `\n` (backslash-n) which in the webview JS string is a newline escape. Existing does that. Good.

In the CSS, no backslashes.

Let me write the full file.

I'll be attentive to matching braces in `render` and `renderAbsence`.

Let me produce.

=== FILE: vscode/extension.js ===
// Savant Verify for VS Code.
//
// The trust rules live in savant-verify-core, compiled to WebAssembly with
//   wasm-pack build crates/web --target nodejs --out-dir ../../vscode/wasm
// This file only moves bytes, paints the UI and publishes diagnostics.

const vscode = require("vscode");
const nodeCrypto = require("crypto");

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

  showReportPanel(context, reportJson, report, `Savant Verify: ${modePick.label} audit`);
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

function showReportPanel(context, reportJson, report, title) {
  let markdown = "";
  try {
    markdown = core().render_markdown(reportJson);
  } catch {
    markdown = "";
  }
  showReport(
    context,
    title || "Savant Verify: report",
    "report",
    { report, markdown },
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
  showReport(
    context,
    title || "Savant Verify: absence report",
    "absence",
    { view, markdown, totals },
    []
  );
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
  .absence-card { border-left-width: 6px; }
  .absence-sentence { font-weight: bold; }
  .accounting { font-family: var(--vscode-editor-font-family); }
  .where { font-family: var(--vscode-editor-font-family); margin: 0.25rem 0; }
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

  function citationBlock(label, checked, fileIndex) {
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
    if (citation.quote) {
      wrap.appendChild(el("pre", "quote", visible(citation.quote, 400, false)));
    }
    var check = checked.check;
    if (check && !check.ok) {
      var list = el("ul", "check-reasons");
      (check.reasons || []).forEach(function (reason) {
        list.appendChild(el("li", null, visible(reason, 300)));
      });
      wrap.appendChild(list);
    }
    return wrap;
  }

  function renderItem(item, fileIndex) {
    var verdictClass = "v-" + String(item.final_verdict || "NOT_RUN").toLowerCase().replace(/_/g, "");
    var article = el("article", "item " + verdictClass);
    article.appendChild(el("h3", null, "[" + visible(item.id, 80) + "] " + visible(item.subject, 200)));
    var verdictText = "Verdict: " + verdictLabel(item.final_verdict);
    if (item.downgraded) verdictText += " (downgraded from " + visible(item.original_verdict || "(missing)", 80) + ")";
    article.appendChild(el("p", "verdict", verdictText));
    if (item.downgraded) {
      article.appendChild(el("p", null, "Savant said " + visible(item.original_verdict || "(missing)", 80) + "; citation check failed:"));
      var reasons = el("ul");
      (item.downgrade_reasons || []).forEach(function (reason) {
        reasons.appendChild(el("li", null, visible(reason, 300)));
      });
      article.appendChild(reasons);
    }
    if (item.source) article.appendChild(citationBlock("Source", item.source, fileIndex));
    (item.evidence || []).forEach(function (checked, index) {
      article.appendChild(citationBlock("Evidence " + (index + 1), checked, fileIndex));
    });
    if (item.explanation) {
      article.appendChild(el("p", null, "Explanation: " + visible(item.explanation, 400)));
    }
    return article;
  }

  function render(report, markdownText) {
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
    [["CONTRADICTED", "CONTRADICTED"], ["NOT_RUN", "NOT RUN"], ["VERIFIED", "VERIFIED"]].forEach(function (group) {
      var items = (report.items || []).filter(function (item) { return item.final_verdict === group[0]; });
      if (items.length === 0) return;
      var section = el("section");
      section.appendChild(el("h2", null, group[1] + " (" + items.length + ")"));
      items.forEach(function (item) { section.appendChild(renderItem(item, report.file_index || [])); });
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

  function renderAbsenceClaim(claim, view) {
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
        where.appendChild(document.createTextNode(visible(item.place, 240)));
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

  function renderAbsence(view, markdownText, totals) {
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
      claims.forEach(function (claim) { claimFrag.appendChild(renderAbsenceClaim(claim, view)); });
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
    if (message.type === "report") render(message.report, message.markdown);
    if (message.type === "absence") renderAbsence(message.view, message.markdown, message.totals);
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
      showReportPanel(context, reportJson, report, title);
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

Note for the reviewer: two things to look at.

1. **The no-key warning.** The prompt asks for the exact sentence “Savant Verify: Audit… needs a SubQ API key. The recorded demos need none.”, but the existing check `absence audit: a sound run gets as far as asking for the key` in `suite.js` requires the message to match `/no SubQ API key/`. I kept one message for both audit paths that satisfies the test and still says the demos need no key: “Savant Verify: no SubQ API key is stored. Audit… needs one. The recorded demos need none.” The buttons are `Open a Recorded Demo` (first) and `Set Key`, as asked.

2. **Demos in a development checkout.** `vscode/demos/` is generated by `vscode:prepublish` and gitignored. Running the extension without packaging first will make the demo command report that the folder is not a saved run; run `node scripts/bundle-demos.js` once, or package the extension, to get the demos locally.
