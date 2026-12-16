Bring the **absence** mode to the VS Code extension. The mode's full specification is the attached `prompts/008-absence.md`; its **Security** and **User experience** sections apply here too. The bar is very high: contest judges and security engineers will install this extension.

The core, the CLI, the WebAssembly bindings (`crates/web/src/lib.rs`) and the browser app (`web/app.js`) are done, reviewed and tested; they are attached. Use the bindings as they are. **Change only `vscode/extension.js`, `vscode/package.json` and `vscode/README.md`.** Do not change any Rust, any file under `web/` or `demo/`, or `vscode/test/suite.js`.

`vscode/test/suite.js` is the acceptance test. It runs the packaged extension in a real VS Code. Its existing 52 checks must keep passing, and its `absenceChecks` and `absenceAuditChecks` functions (14 checks) describe exactly what this work must do. Read them first.

## The bindings you will call

All take and return JSON strings; errors are thrown as `Error` with a plain message.

- `absence_prepare(inputs_json, skipped_json, nonce, max_input_tokens, allow_truncate, max_occurrences)` returns `{ bundle, messages, estimated_tokens, claims, scans, claims_errors }`. `inputs_json` is the same shape as for `prepare` (one file has role `claims`, the rest `evidence`). `skipped_json` is a JSON array of `{ path, role, reason }` for files the extension could not read. Claims errors are returned as `[{ line, message }]` (1-based lines), not thrown. Only a record over the token budget throws.
- `absence_finish(bundle_json, api_response_json, max_occurrences)` returns the report.
- `absence_repair_messages(bundle_json, prior_messages_json, prior_reply_content, report_json, max_occurrences)` returns `{ messages }`, where `messages` is `null` when no repair round is needed.
- `absence_merge_round(bundle_json, report_json, round, api_response_json, max_occurrences)` returns the merged report.
- `absence_replay_run(bundle_json, response_json, repairs_json, max_occurrences)` replays a saved run offline. `replay_run` refuses absence bundles (review row R41).
- `absence_view(report_json, json_path)` returns the display model the CLI and browser render: summary, status, complete, incomplete_reasons, scope, skipped, beyond_terms, coverage_notes, run_notes, passes, see_all, what_this_proves, and `claims[]` with id, verdict, verdict_label, statement, headline, reasons, accounting, terms, groups (each with title and items of place, stance, note, quote), unaccounted, searched_for, explanation, history, caveat and warning.
- `absence_render_markdown(report_json)` returns the Markdown report.

An absence bundle has `mode: "absence"`. The report's claims have `id`, `verdict` (`PROVEN_ABSENT`, `FOUND`, `CONTESTED`, `NOT_RUN`), `statement` and `round`; `report.totals.repaired` counts claims whose verdict is not `NOT_RUN` and whose round is above 1. A saved run's `response.json` carries `meta.max_occurrences` (default 300), and replay must use that value. Claims in the claims file are `## <ID> <statement>` headings, the ID being the first whitespace-separated token after `## `, each followed by a `terms:` line.

## What to build

1. **Audit…**: add `absence` to the existing mode quick-pick. It asks for exactly one claims file, then for the evidence files or folders.
   - Read files with the extension's existing collection code. A file that is too large, contains a NUL byte, cannot be read or is not valid UTF-8 is not silently decoded: it is listed in `skipped_json` and, as in the CLI (R32, R38) and the browser (R40), **the run is refused before any call**. Show one error saying how many files could not be read, naming the reasons, ending with "Savant was not called", and saying what to do next.
   - Claims errors become diagnostics on the claims file at their lines, each message starting `Claims file: `, plus one error message saying Savant was not called. No truncation offer: an absence proof needs the whole record, so over budget is an error that says so.
   - Then the same API-key check, streaming, progress, cancel and `prompt_cache_key` = nonce as the other modes, then `absence_finish`, then the repair rounds (`savantVerify.repairRounds`) with `absence_repair_messages` and `absence_merge_round`. Offer to save the run in the same folder layout as the other modes (`bundle.json`, `response.json` with `meta.max_occurrences`, `repair-N.json` from round 2 upward), so Open Saved Run… can replay it.
   - Add a `savantVerify.maxOccurrences` setting (number, default 300, minimum 1).
2. **Open Saved Run…**: if `bundle.mode === "absence"`, replay with `absence_replay_run` and the saved cap.
3. **Findings**: one diagnostic per claim, on its `## <ID>` heading line in the claims file. FOUND is an Error, PROVEN ABSENT is Information, CONTESTED and NOT RUN are Warnings. The message starts `<verdict label>: <statement>`, where the labels are `FOUND`, `PROVEN ABSENT`, `CONTESTED` and `NOT RUN`, then the headline and the accounting, and ends with `(repaired in round N)` when a claim's verdict came from a repair round.
   - **R9 applies**: findings go on the workspace claims file only if its text is identical to what Savant read; otherwise on the extension's existing read-only bundled copy (scheme `savant-verify-bundle`).
   - **R10 applies**: every one-line message passes through the existing sanitizer, so line breaks show as `↵` and control or bidi characters never appear raw.
4. **Report panel**: open the existing webview panel with an absence view built only from `absence_view`, one card per claim, verdict first, with the same content the browser shows (verdict chip with a text label, statement, headline, accounting, the groups of places with quotes, unaccounted places capped at 50 with the `see_all` note, warnings, caveat, and every NOT RUN reason), plus the Markdown from `absence_render_markdown`. The extension never decides a verdict.
5. **`vscode/README.md`**: document absence Audit…, Open Saved Run… for absence runs, and the new setting.

## Security (non-negotiable)

- In the webview, every outside string goes in with `textContent` or `createTextNode` after the webview's existing `visible()` sanitizer: never `innerHTML`, `insertAdjacentHTML`, `outerHTML` or `document.write`. Do not loosen the webview's Content-Security-Policy; no new network origins, no inline scripts, no eval, no third-party code.
- The API key stays in VS Code's secret storage and memory only: never logged, shown, written to a saved run, or sent anywhere but `api.subq.ai`.
- Hostile input must not hang the editor: cap long lists with "N more", and build them with a `DocumentFragment`.

## User experience (non-negotiable)

- Plain words. Every error says what to do next.
- The webview is keyboard reachable, headings are in order, and verdicts never rely on color alone.
- The transcript, drift and story modes behave exactly as before.

Return complete files for everything you change. Keep `extension.js` plain modern JavaScript with no build step and no new dependencies.
