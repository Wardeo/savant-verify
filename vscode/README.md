# Savant Verify

Audit claims against evidence with Savant, then let deterministic code check every citation. The trust rules come from `savant-verify-core`, compiled to WebAssembly; nothing is reimplemented in JavaScript.

## Commands

- **Savant Verify: Set SubQ API Key** — stores the key in VS Code Secret Storage (never in settings).
- **Savant Verify: Audit…** — pick a mode, claims files or folders, evidence files or folders, then run the audit.
- **Savant Verify: Open Saved Run…** — replay a saved `bundle.json` + `response.json` (and any `repair-N.json`) with no network call.
- **Savant Verify: Clear Findings** — clears the published diagnostics.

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

The extension needs the WebAssembly core next to it:

```
wasm-pack build crates/web --target nodejs --out-dir ../../vscode/wasm
```

No telemetry. No remote scripts. The API key is sent only to the configured SubQ endpoint.

