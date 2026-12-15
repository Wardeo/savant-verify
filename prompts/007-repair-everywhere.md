Bring the repair loop to the browser and VS Code, and make all three surfaces replay saved runs with **one** shared implementation. The attached files are the current core (including `repair.rs`), the CLI `lib.rs`, the wasm crate, `web/app.js`, `web/index.html`, `vscode/extension.js`, `vscode/package.json` and the review log. Everything in the review log is deliberate. Preserve it, including R6 in `repair.rs`.

## 1. Move saved-run replay into the core

Create `crates/core/src/replay.rs` (pure, no I/O) holding the logic now in the CLI's `replay_from_dir`, `apply_saved_repairs`, `repair_reply_from_saved` and `completion_fields`. It works on `serde_json::Value`s:

- `pub fn completion_fields(response: &Value) -> Result<(String, Option<String>), String>`
- `pub fn report_from_response(bundle: &Bundle, response: &Value) -> Report`: round 1, handling `{"error": ...}`, the `meta` object and `skipped_notes` exactly as the CLI does today.
- `pub fn apply_repair_document(report: Report, bundle: &Bundle, document: &Value, fallback_round: u32) -> Report`: one saved `repair-<n>.json` document.
- `pub fn replay_run(bundle: &Bundle, response: &Value, repairs: &[Value]) -> Report`, with repairs in round order.

The CLI keeps only the file reading (sorting `repair-<n>.json` by number) and calls these. CLI behavior and output must stay byte-identical. The existing CLI tests must pass unchanged.

## 2. WebAssembly exports (`crates/web/src/lib.rs`)

Keep every existing export. Add:

- `replay_run(bundle_json, response_json, repairs_json)`: `repairs_json` is a JSON array of repair documents; returns Report JSON.
- `repair_request(bundle_json, prior_messages_json, prior_reply_content, report_json, max_items: u32)`: returns `{"messages": [...]}` for the next repair call, or `{"messages": null}` when nothing is teachable.
- `merge_repair(bundle_json, report_json, round: u32, api_response_json)`: takes a Chat Completions response or `{"error": ...}` and returns the merged Report JSON. It never returns `Err` for a bad model reply.

Add native tests for each new export.

## 3. Browser (`web/app.js`, `web/index.html`)

- A "Repair rounds" number input (0 to 3, default 1) with one line of help: "NOT RUN items go back to Savant with the reasons; answers are re-checked by the same rules."
- Live audit: after round 1, loop `repair_request` → streaming call (same SSE code path, same progress UI showing "repair round N") → `merge_repair`, until there's nothing teachable or rounds run out. Send `prompt_cache_key` = the bundle nonce on every call. Cancel works in every round.
- Recorded demos: fetch `bundle.json` and `response.json`, then `repair-1.json`, `repair-2.json`… until a 404, then call `replay_run`.
- Rendering: show "repaired in round N" with the one-line history, show "To settle this, provide: …" for `missing_evidence`, add "N repaired" to the summary bar, and add a small "Repair rounds" table (round, asked, changed, error). Use textContent only, as before; no innerHTML.

## 4. VS Code (`vscode/extension.js`, `vscode/package.json`)

- Setting `savantVerify.repairRounds` (default 1, min 0, max 3).
- The same live loop as the browser, through `repair_request` and `merge_repair`, with `withProgress` messages per round.
- `replay` reads `repair-<n>.json` files in numeric order and calls `replay_run`. Saving a run also writes `repair-<n>.json` in the CLI's exact shape: `{round, messages_tail, response, meta}`.
- Diagnostics: repaired items get "(repaired in round N)" in the message. NOT_RUN items with `missing_evidence` add "To settle: …".

Write complete files for everything you change: `crates/core/src/{lib,replay}.rs`, `crates/cli/src/lib.rs`, `crates/web/src/lib.rs`, `web/app.js`, `web/index.html`, `vscode/extension.js` and `vscode/package.json`. Code must pass `cargo fmt --check` and `cargo clippy -D warnings` on Rust 1.91. No new dependencies, no `unsafe`, no `unwrap()` or `expect()` outside tests, and no innerHTML or eval.
