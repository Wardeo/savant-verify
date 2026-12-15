Write the WebAssembly binding crate, the browser app and the VS Code extension for `savant-verify`. The attached files are docs/DESIGN.md and the reviewed `savant-verify-core` crate; use its public API exactly as it is. The core must not be duplicated or reimplemented in JavaScript: all bundling, prompting, parsing, verification, sanitizing and rendering goes through the WebAssembly exports.

## 1. `crates/web` (package `savant-verify-web`, `crate-type = ["cdylib", "rlib"]`)

Dependencies: the core, serde, serde_json, and `wasm-bindgen = "0.2"`. Nothing else. Export these functions with `#[wasm_bindgen]`, every one returning `Result<String, JsError>` and taking and returning JSON strings:

- `prepare(mode, inputs_json, nonce, max_input_tokens: f64, allow_truncate: bool, max_items: u32)`. `inputs_json` is `[{"role":"claims"|"evidence","path":"...","text":"..."}]`. It builds the Bundle, enforces the budget and builds the messages, then returns `{"bundle": <Bundle>, "messages": [...], "estimated_tokens": n}`. If over budget without `allow_truncate`, return an `Err` with a clear message.
- `finish(bundle_json, api_response_json)`. The second argument is a Chat Completions response object, or `{"error": "..."}`. It extracts content and finish_reason, parses, verifies, and returns the Report JSON. On any failure it returns a `Report::failed` JSON; it never returns `Err` for a bad model reply.
- `replay(bundle_json, response_json)`: the same as `finish`, accepting the CLI's saved-run `response.json` shape (which adds a `meta` object).
- `render_markdown(report_json)`, `render_text(report_json)`, `exit_code(report_json) -> i32` (that one returns a `Result<i32, JsError>`).
- `version()`.

Include a few `#[cfg(test)]` native tests of the JSON plumbing: a bad citation is downgraded through `finish`, and `{"error":...}` gives an incomplete report.

## 2. `web/` (static site, no bundler, no npm dependencies)

The site loads `./pkg/savant_verify_web.js`, built by `wasm-pack build crates/web --target web --out-dir ../../web/pkg`. Write:

- `web/index.html`: semantic and accessible (labels, focus order, `aria-live` for progress), with a strict CSP meta tag: `default-src 'self'; connect-src 'self' https://api.subq.ai; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' data:`.
- `web/app.js`: an ES module with these features:
  - Mode picker, with short help text per mode about which files are claims and which are evidence.
  - Claims and evidence file inputs. Each accepts multiple files and offers a folder option (`webkitdirectory`). Read files with `File.text()`, skip files over 4 MiB or containing NUL, and list every skip on screen.
  - A SubQ API key field (`type=password`, `autocomplete=off`). The key is held in a JS variable only: never stored, never logged, and sent only to `https://api.subq.ai/v1/chat/completions` in the Authorization header. Say this in plain words next to the field.
  - The nonce comes from `crypto.getRandomValues` (12 hex chars).
  - Show the token estimate before calling, with an "Allow truncation" checkbox.
  - Call with `stream: true` and parse SSE, showing live progress (elapsed seconds and reasoning and answer chars) plus a Cancel button using AbortController. Assemble the stream into a completion-shaped object, then call `finish`.
  - Render the report from the Report JSON using DOM APIs and `textContent` only, with no `innerHTML` anywhere. Sections: a summary bar (counts by verdict, run status, a loud INCOMPLETE banner), then items grouped CONTRADICTED, NOT RUN (downgraded ones show "Savant said X; citation check failed:" plus the reasons), then VERIFIED. Each item shows its subject, the cited quote(s) with file path and lines, and the explanation. All strings shown must already be sanitized: before display, pass outside strings through the report's own sanitized renderers, or put the Markdown from `render_markdown` into a `<pre>` via textContent. Don't trust raw report fields for display; add a tiny JS `visible()` helper that escapes the same character classes as the design as a second layer.
  - "Download report" buttons for `.md` and `.json`.
  - A "Try a recorded demo (no key needed)" select that fetches `./demo/<name>/bundle.json` and `./demo/<name>/response.json`, then calls `replay`, for names `transcript`, `story` and `drift`.
- `web/style.css`: clean and readable, light and dark via `prefers-color-scheme`, with verdict colors that also carry a text label (never color alone).

## 3. `vscode/` (VS Code extension, plain JavaScript, no bundler)

It uses the core built with `wasm-pack build crates/web --target nodejs --out-dir ../../vscode/wasm`.

- `vscode/package.json`: name `savant-verify`, displayName "Savant Verify", publisher `wardeo`, engines `vscode ^1.90.0`, main `./extension.js`, activation on its commands. Commands:
  - `savantVerify.setKey` ("Savant Verify: Set SubQ API Key")
  - `savantVerify.audit` ("Savant Verify: Audit…")
  - `savantVerify.replay` ("Savant Verify: Open Saved Run…")
  - `savantVerify.clear` ("Savant Verify: Clear Findings")

  Configuration: `savantVerify.model` (default `subq-savant-1.4`), `savantVerify.effort` (low/high/max, default high), `savantVerify.maxInputTokens` (default 3600000) and `savantVerify.baseUrl` (default `https://api.subq.ai/v1`). Also a `files` list, a `repository` field and the Apache-2.0 license.
- `vscode/extension.js`:
  - `setKey` uses `showInputBox({password: true})` and `context.secrets.store`. The key never goes to settings, logs or output.
  - `audit`: QuickPick for the mode, then `showOpenDialog` (files or folders, multi-select) for claims, then for evidence. Read files through `vscode.workspace.fs`, with the same skip rules as the web app, reported in the output channel.
    - Then `prepare` → streaming fetch (Node 18+ global fetch) with `withProgress` (cancellable via AbortController) → `finish`.
    - Show the report in a webview panel built with a strict CSP and a nonce'd script, rendering with textContent only.
    - Also publish `vscode.Diagnostic`s on the claims files at each item's source line: CONTRADICTED = Error, NOT_RUN = Warning (message starts "NOT RUN" or "NOT RUN (downgraded)"), VERIFIED = Information. Each message carries the subject and the first evidence quote, sanitized.
    - Offer to save the run (`bundle.json` + `response.json`).
  - `replay` picks a saved-run folder and does the same rendering with no network call.
- `vscode/README.md` (short) and `vscode/.vscodeignore`.

Constraints: no `eval`, no `innerHTML`, no remote scripts, no telemetry, and the key is handled only as described. Only write the files listed.
