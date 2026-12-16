# Savant Verify

Audit claims against evidence with Savant, then let deterministic code check every citation. The trust rules come from `savant-verify-core`, compiled to WebAssembly; nothing is reimplemented in JavaScript.

## Commands

- **Savant Verify: Set SubQ API Key** — stores the key in VS Code Secret Storage (never in settings).
- **Savant Verify: Audit…** — pick a mode, claims files or folders, evidence files or folders, then run the audit.
  In **absence** mode, pick one claims file (`## A1 <statement>` headings, each with a `terms:` line) and the whole record. Problems in the claims file are marked on their lines, and a record with unreadable files is refused before any call, because it could only give NOT RUN.
- **Savant Verify: Open Saved Run…** — replay a saved `bundle.json` + `response.json` (and any `repair-N.json`) with no network call. Absence runs are recognized from the bundle.
- **Savant Verify: Clear Findings** — clears the published diagnostics.

## Settings

- `savantVerify.model` (default `subq-savant-1.4`)
- `savantVerify.effort` (`low`, `high`, `max`; default `high`)
- `savantVerify.maxInputTokens` (default `3600000`)
- `savantVerify.repairRounds` (0–3; default `1`)
- `savantVerify.maxOccurrences` (absence mode; default `300`)
- `savantVerify.baseUrl` (default `https://api.subq.ai/v1`)

## Build

The extension needs the WebAssembly core next to it:

```
wasm-pack build crates/web --target nodejs --out-dir ../../vscode/wasm
```

No telemetry. No remote scripts. The API key is sent only to the configured SubQ endpoint.
