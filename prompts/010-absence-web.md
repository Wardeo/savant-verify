Bring the **absence** mode to the browser app. The mode's full specification is the attached `prompts/008-absence.md`; its **Security** and **User experience** sections apply to the browser too, and the bar is very high: this page is what contest judges and security engineers will see first.

The core (`crates/core/src/absence.rs`, `absence_render.rs`) and the CLI (`crates/cli/src/absence.rs`) are done, reviewed and tested; they are attached. Use their public API as it is and **do not change any file under `crates/core` or `crates/cli`**. One review fix to know about (R9): a mention covers only the lines its quote actually occupies, not its whole cited range.

## What to build

1. **`crates/web/src/lib.rs`**: new `#[wasm_bindgen]` functions, keeping every existing one unchanged:
   - `absence_prepare(inputs_json, nonce, max_input_tokens, allow_truncate, max_occurrences) -> JSON` returning `{ bundle, messages, estimated_tokens, claims, scans, claims_errors }`. A claims error is not an exception: return the list (line + message) so the page can show every one inline. Exactly one claims file is allowed; more is a claims error that says so.
   - `absence_finish(bundle_json, api_response_json, max_occurrences) -> report JSON`, `absence_repair_messages(...)`, `absence_merge_round(...)`, `absence_replay_run(bundle_json, response_json, repairs_json, max_occurrences) -> report JSON`, and `absence_render_markdown(report_json) -> String`.
   - The same pure core does all checking; JavaScript never decides a verdict.
2. **`web/index.html`, `web/app.js`, `web/style.css`**: add `absence` to the mode picker. When it is chosen:
   - The claims panel explains the format in one short example and accepts exactly one claims file (or text pasted into a textarea, which the page treats as `claims.md`).
   - **Before any key is entered**, the page shows the dry-run view live: each claim, its terms, how many places they occur and in which files (top 10, then "N more"), with the same warnings as the CLI (terms never appear; over the cap). Claims errors appear inline with their line numbers and how to fix them. The Run button stays disabled while there are claims errors, with the reason next to it.
   - The run streams progress exactly like the other modes, uses `prompt_cache_key` = nonce, supports cancel and the repair rounds setting.
   - **Report view**, one card per claim, verdict first:
     - a verdict chip with a text label and an icon-free shape difference so it never relies on color alone (PROVEN ABSENT, FOUND, CONTESTED, NOT RUN);
     - the statement, then the one plain sentence the text report gives;
     - an **accounting bar**: "14 of 14 places accounted for" as a labelled `<progress>` or `meter`, with an accessible name;
     - asserting and denying quotes as blockquotes with `path:line`, then "Found beyond the search terms" (highlight these: they are what a keyword search cannot find), then unrelated mentions in a collapsed `<details>` with their count in the summary, then unaccounted places as a list (cap at 50 with "N more; download the JSON for all");
     - the `terms_never_appear` warning when set, and "Quotes are checked by code; stances are Savant's reading." under PROVEN ABSENT and CONTESTED cards;
     - NOT RUN cards list every reason.
   - Summary line at the top matching the CLI ("Absence: 1 proven absent · 1 contested · 1 not run"), and the Markdown/JSON downloads, using `absence_render_markdown` for the Markdown.
   - The recorded-demo picker gains "absence (ripgrep 14.1.1)", loading `demo/absence/run/bundle.json`, `response.json` and `repair-N.json` from round 2 upward (round 1 is the original call; see REVIEW-LOG R7) and replaying with no key.
3. **`vscode/extension.js`, `vscode/package.json`**: only if it is small: an `absence` option in the existing mode quick-pick that runs the same wasm functions and shows the Markdown report in a preview. If it would take more than about 150 lines, leave VS Code unchanged and say so in your notes.

## Security (non-negotiable)

- Every outside string (paths, statements, terms, quotes, notes, reasons, explanations, coverage notes) is inserted with `textContent` or `createTextNode`, never `innerHTML`, `insertAdjacentHTML`, `outerHTML` or `document.write`, and passes through the page's existing `visible()` sanitizer before display.
- The Content-Security-Policy in `index.html` must not be loosened. No new network origins, no inline scripts or styles, no eval, no third-party code.
- The API key stays in memory only: never stored, logged, put in a URL or sent anywhere but `api.subq.ai`.
- Hostile input must never break the page: a claims file of 10 MB, a reply with 100,000 mentions, or quotes with bidi controls must render (with caps and "N more") without freezing the tab for more than a moment. Build long lists with a `DocumentFragment`.

## User experience (non-negotiable)

- Keyboard reachable in a sensible order, visible focus, `aria-live` for progress and for the live claims check, headings in order, labels on every control. Meets WCAG 2.1 AA contrast in the existing palette; the verdict chips must pass too.
- Works on a 375-pixel-wide phone: cards stack, quotes wrap, nothing scrolls sideways except preformatted quotes, which scroll inside their own box.
- Plain words. Every error says what to do next.
- The other three modes look and behave exactly as before.

Return complete files for everything you change. The Rust must pass `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` on Rust 1.91 and build for `wasm32-unknown-unknown`. No new dependencies of any kind. Keep `app.js` plain modern JavaScript with no build step, as it is today.
