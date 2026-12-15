# Savant Verify

Audit claims against evidence with Savant, then let deterministic code check every citation. The trust rules come from `savant-verify-core`, compiled to WebAssembly; nothing is reimplemented in JavaScript.

## Commands

- **Savant Verify: Set SubQ API Key** — stores the key in VS Code Secret Storage (never in settings).
- **Savant Verify: Audit…** — pick a mode, claims files or folders, evidence files or folders, then run the audit.
- **Savant Verify: Open Saved Run…** — replay a saved `bundle.json` + `response.json` with no network call.
- **Savant Verify: Clear Findings** — clears the published diagnostics.

## Settings

- `savantVerify.model` (default `subq-savant-1.4`)
- `savantVerify.effort` (`low`, `high`, `max`; default `high`)
- `savantVerify.maxInputTokens` (default `3600000`)
- `savantVerify.baseUrl` (default `https://api.subq.ai/v1`)

## Build

The extension needs the WebAssembly core next to it:

```
wasm-pack build crates/web --target nodejs --out-dir ../../vscode/wasm
```

No telemetry. No remote scripts. The API key is sent only to the configured SubQ endpoint.
