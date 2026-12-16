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

