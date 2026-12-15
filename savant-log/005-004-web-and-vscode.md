# Savant exchange 005: 004-web-and-vscode

- When (UTC): 2026-12-15T18:57:43+00:00
- Model: subq-savant-1.4
- HTTP: 200
- Seconds: 1101.5
- finish_reason: stop
- Usage: `{"prompt_tokens": 21466, "completion_tokens": 67598, "total_tokens": 89064, "prompt_tokens_details": {"cached_tokens": 0}, "completion_tokens_details": {"reasoning_tokens": 45211}}`
- Timing: `{"first_reasoning_s": 754.86, "first_content_s": 754.86, "total_s": 1101.5}`
- Files written from reply: crates/web/Cargo.toml, crates/web/src/lib.rs, web/index.html, web/app.js, web/style.css, vscode/package.json, vscode/extension.js, vscode/README.md, vscode/.vscodeignore

## Prompt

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


Context files sent: docs/DESIGN.md, Cargo.toml, crates/core/Cargo.toml, crates/core/src/lib.rs, crates/core/src/mode.rs, crates/core/src/bundle.rs, crates/core/src/prompt.rs, crates/core/src/response.rs, crates/core/src/verify.rs, crates/core/src/sanitize.rs, crates/core/src/render.rs

## Reply

I'll implement the three surfaces. The core API is used exactly as provided; all trust decisions stay in Rust.

=== FILE: crates/web/Cargo.toml ===
[package]
name = "savant-verify-web"
version.workspace = true
edition.workspace = true
license.workspace = true
repository.workspace = true

[lib]
crate-type = ["cdylib", "rlib"]

[dependencies]
savant-verify-core = { path = "../core" }
serde.workspace = true
serde_json.workspace = true
wasm-bindgen = "0.2"
=== END FILE ===

=== FILE: crates/web/src/lib.rs ===
//! WebAssembly bindings for `savant-verify-core`.
//!
//! Every export takes and returns JSON strings, so the same module serves the
//! browser page (`--target web`) and the VS Code extension (`--target nodejs`).
//! All bundling, prompting, parsing, verification, sanitizing and rendering is
//! done by the core crate; this crate only adapts JSON to its API.

use serde::Deserialize;
use serde_json::{json, Value};
use wasm_bindgen::prelude::*;

use savant_verify_core::bundle::{Bundle, Role};
use savant_verify_core::mode::Mode;
use savant_verify_core::prompt::{build_messages, PromptOptions};
use savant_verify_core::render;
use savant_verify_core::response::parse_reply;
use savant_verify_core::verify::{verify, Report, RunMeta};

fn js_error(message: impl std::fmt::Display) -> JsError {
    JsError::new(&message.to_string())
}

/// One input file as the JavaScript callers send it.
#[derive(Debug, Clone, Deserialize)]
struct InputFile {
    role: Role,
    #[serde(default)]
    path: String,
    #[serde(default)]
    text: String,
}

/// Build the bundle, enforce the budget, build the messages.
///
/// `inputs_json` is `[{"role":"claims"|"evidence","path":"...","text":"..."}]`.
/// Returns `{"bundle": <Bundle>, "messages": [...], "estimated_tokens": n}`.
#[wasm_bindgen]
pub fn prepare(
    mode: &str,
    inputs_json: &str,
    nonce: &str,
    max_input_tokens: f64,
    allow_truncate: bool,
    max_items: u32,
) -> Result<String, JsError> {
    let mode: Mode = mode.trim().parse().map_err(js_error)?;

    let inputs: Vec<InputFile> = serde_json::from_str(inputs_json)
        .map_err(|error| js_error(format!("inputs_json must be a JSON array of files: {error}")))?;

    if nonce.trim().is_empty() {
        return Err(js_error("nonce must not be empty"));
    }
    if !max_input_tokens.is_finite() || max_input_tokens < 0.0 {
        return Err(js_error(
            "max_input_tokens must be a finite, non-negative number",
        ));
    }
    let max_tokens = max_input_tokens as usize;

    let mut bundle = Bundle::new(
        mode,
        nonce.to_string(),
        inputs
            .into_iter()
            .map(|input| (input.role, input.path, input.text))
            .collect(),
    );

    bundle
        .enforce_budget(max_tokens, allow_truncate)
        .map_err(js_error)?;

    let estimated_tokens = bundle.estimated_tokens();
    let messages = build_messages(
        &bundle,
        PromptOptions {
            max_items: max_items as usize,
        },
    );

    serde_json::to_string(&json!({
        "bundle": bundle,
        "messages": messages,
        "estimated_tokens": estimated_tokens,
    }))
    .map_err(|error| js_error(format!("could not serialize the prepared run: {error}")))
}

/// Turn a Chat Completions response (or `{"error": "..."}`) into a Report.
///
/// This never returns `Err` for a bad model reply: the report itself is
/// INCOMPLETE in that case. Only a malformed `bundle_json` is an error.
#[wasm_bindgen]
pub fn finish(bundle_json: &str, api_response_json: &str) -> Result<String, JsError> {
    finish_impl(bundle_json, api_response_json)
}

/// Same as [`finish`], for the CLI's saved-run `response.json` (which adds a
/// `meta` object).
#[wasm_bindgen]
pub fn replay(bundle_json: &str, response_json: &str) -> Result<String, JsError> {
    finish_impl(bundle_json, response_json)
}

/// Markdown rendering of a Report JSON.
#[wasm_bindgen]
pub fn render_markdown(report_json: &str) -> Result<String, JsError> {
    Ok(render::render_markdown(&parse_report(report_json)?))
}

/// Plain terminal rendering of a Report JSON.
#[wasm_bindgen]
pub fn render_text(report_json: &str) -> Result<String, JsError> {
    Ok(render::render_text(&parse_report(report_json)?))
}

/// CLI-style exit code for a Report JSON.
#[wasm_bindgen]
pub fn exit_code(report_json: &str) -> Result<i32, JsError> {
    Ok(parse_report(report_json)?.exit_code())
}

/// Version of the WebAssembly binding crate.
#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

fn finish_impl(bundle_json: &str, response_json: &str) -> Result<String, JsError> {
    let bundle = parse_bundle(bundle_json)?;

    let response: Value = match serde_json::from_str(response_json) {
        Ok(value) => value,
        Err(error) => {
            let run_meta = RunMeta {
                call_error: Some(format!("the response is not valid JSON: {error}")),
                ..RunMeta::default()
            };
            let report = Report::failed(&bundle, &run_meta, "could not read the API response");
            return Ok(render::render_json(&report));
        }
    };

    Ok(render::render_json(&report_from_response(&bundle, &response)))
}

fn parse_bundle(bundle_json: &str) -> Result<Bundle, JsError> {
    serde_json::from_str(bundle_json)
        .map_err(|error| js_error(format!("bundle_json must be a Bundle: {error}")))
}

fn parse_report(report_json: &str) -> Result<Report, JsError> {
    serde_json::from_str(report_json)
        .map_err(|error| js_error(format!("report_json must be a Report: {error}")))
}

fn report_from_response(bundle: &Bundle, response: &Value) -> Report {
    let meta = response.get("meta").filter(|value| value.is_object());

    let call_error = response.get("error").and_then(error_message);
    let run_meta = RunMeta {
        model: extract_model(response, meta),
        finish_reason: extract_finish_reason(response, meta),
        usage: response
            .get("usage")
            .cloned()
            .or_else(|| meta.and_then(|meta| meta.get("usage")).cloned()),
        call_error,
    };

    if let Some(error) = &run_meta.call_error {
        return Report::failed(bundle, &run_meta, format!("the API returned an error: {error}"));
    }

    let Some(content) = extract_content(response) else {
        return Report::failed(bundle, &run_meta, "the API response had no message content");
    };

    match parse_reply(&content) {
        Ok(reply) => verify(bundle, &reply, &run_meta),
        Err(error) => Report::failed(
            bundle,
            &run_meta,
            format!("could not parse the model reply: {error}"),
        ),
    }
}

/// The API error can be a string or an OpenAI-style `{"message": ...}` object.
fn error_message(error: &Value) -> Option<String> {
    error
        .as_str()
        .map(str::to_owned)
        .or_else(|| error.get("message").and_then(Value::as_str).map(str::to_owned))
}

fn extract_content(response: &Value) -> Option<String> {
    [
        response.pointer("/choices/0/message/content"),
        response.pointer("/message/content"),
        response.get("content"),
    ]
    .into_iter()
    .flatten()
    .find_map(Value::as_str)
    .map(str::to_owned)
}

fn extract_model(response: &Value, meta: Option<&Value>) -> String {
    response
        .get("model")
        .and_then(Value::as_str)
        .or_else(|| meta.and_then(|meta| meta.get("model")).and_then(Value::as_str))
        .unwrap_or_default()
        .to_string()
}

fn extract_finish_reason(response: &Value, meta: Option<&Value>) -> Option<String> {
    response
        .pointer("/choices/0/finish_reason")
        .and_then(Value::as_str)
        .or_else(|| response.get("finish_reason").and_then(Value::as_str))
        .or_else(|| {
            meta.and_then(|meta| meta.get("finish_reason"))
                .and_then(Value::as_str)
        })
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prepared() -> Value {
        let inputs = json!([
            {
                "role": "claims",
                "path": "claims.md",
                "text": "agent says done\nAll 48 tests pass"
            },
            {
                "role": "evidence",
                "path": "ci.log",
                "text": "test result: FAILED. 46 passed; 2 failed\nbuild ok"
            }
        ])
        .to_string();

        let output = prepare("transcript", &inputs, "abcdef123456", 1_000_000.0, false, 10)
            .expect("prepare should succeed");
        serde_json::from_str(&output).expect("prepare output is JSON")
    }

    #[test]
    fn bad_citation_is_downgraded_through_finish() {
        let bundle_json = prepared()["bundle"].to_string();

        let reply = json!({
            "items": [{
                "id": "C1",
                "subject": "Agent says all tests pass",
                "source": {"file": "F1", "line_start": 2, "line_end": 2, "quote": "All 48 tests pass"},
                "verdict": "VERIFIED",
                "evidence": [{"file": "F2", "line_start": 2, "line_end": 2, "quote": "nothing like this appears anywhere"}],
                "explanation": "The CI log contradicts the claim."
            }],
            "coverage_notes": ""
        });
        let api_response = json!({
            "model": "subq-savant-1.4",
            "choices": [{
                "message": {"role": "assistant", "content": reply.to_string()},
                "finish_reason": "stop"
            }]
        });

        let report_json = finish(&bundle_json, &api_response.to_string())
            .expect("finish always returns a report for a model reply");
        let report: Value = serde_json::from_str(&report_json).expect("report is JSON");

        assert_eq!(report["items"][0]["final_verdict"], "NOT_RUN");
        assert_eq!(report["items"][0]["downgraded"], true);
        assert_eq!(exit_code(&report_json).expect("exit code"), 1);
    }

    #[test]
    fn error_response_gives_an_incomplete_report() {
        let bundle_json = prepared()["bundle"].to_string();

        let report_json = finish(&bundle_json, r#"{"error":"invalid api key"}"#)
            .expect("an API error is reported, not thrown");
        let report: Value = serde_json::from_str(&report_json).expect("report is JSON");

        assert_eq!(report["status"], "INCOMPLETE");
        assert_eq!(report["totals"]["verified"], 0);
        assert_eq!(report["totals"]["not_run"], 0);
        assert!(report["incomplete_reasons"]
            .as_array()
            .expect("reasons are an array")
            .iter()
            .any(|reason| reason.as_str().unwrap_or("").contains("invalid api key")));
        assert_eq!(exit_code(&report_json).expect("exit code"), 2);
    }

    #[test]
    fn replay_accepts_a_saved_run_response_with_meta() {
        let bundle_json = prepared()["bundle"].to_string();

        let reply = json!({
            "items": [{
                "id": "C1",
                "subject": "Agent says all tests pass",
                "source": {"file": "F1", "line_start": 2, "line_end": 2, "quote": "All 48 tests pass"},
                "verdict": "CONTRADICTED",
                "evidence": [{"file": "F2", "line_start": 1, "line_end": 1, "quote": "test result: FAILED. 46 passed; 2 failed"}],
                "explanation": "The CI log contradicts the claim."
            }]
        });
        let saved_response = json!({
            "meta": {"model": "subq-savant-1.4", "finish_reason": "stop"},
            "content": reply.to_string()
        });

        let report_json =
            replay(&bundle_json, &saved_response.to_string()).expect("replay should succeed");
        let report: Value = serde_json::from_str(&report_json).expect("report is JSON");

        assert_eq!(report["status"], "COMPLETE");
        assert_eq!(report["items"][0]["final_verdict"], "CONTRADICTED");
    }
}
=== END FILE ===

=== FILE: web/index.html ===
<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <meta
      http-equiv="Content-Security-Policy"
      content="default-src 'self'; connect-src 'self' https://api.subq.ai; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' data:"
    />
    <meta
      name="description"
      content="Audit claims against evidence with Savant, then let deterministic code check every citation."
    />
    <title>Savant Verify</title>
    <link rel="stylesheet" href="./style.css" />
  </head>
  <body>
    <header class="site-header">
      <h1>Savant Verify</h1>
      <p class="tagline">
        Trust, but verify. Savant audits your claims, then deterministic code checks every
        citation against the input.
      </p>
      <p class="version">WebAssembly core <span id="version">…</span></p>
    </header>

    <main>
      <section class="panel" aria-labelledby="mode-heading">
        <h2 id="mode-heading">1. Pick a mode</h2>
        <div class="field">
          <label for="mode">Audit mode</label>
          <select id="mode">
            <option value="transcript">transcript</option>
            <option value="drift">drift</option>
            <option value="story">story</option>
          </select>
        </div>
        <p id="mode-help" class="help" aria-live="polite"></p>
      </section>

      <section class="panel" aria-labelledby="files-heading">
        <h2 id="files-heading">2. Add files</h2>

        <fieldset class="file-group">
          <legend>Claims files</legend>
          <p class="help">
            The things to audit: the agent transcript, design docs and ADRs, or the Definition
            of Done and agents' status notes.
          </p>
          <div class="field">
            <label for="claims-files">Choose claims files</label>
            <input id="claims-files" type="file" multiple />
          </div>
          <div class="field">
            <label for="claims-folder">…or choose a claims folder</label>
            <input id="claims-folder" type="file" multiple webkitdirectory />
          </div>
          <p class="file-count" id="claims-count">No claims files loaded.</p>
          <ul id="claims-skipped" class="skip-list" aria-live="polite"></ul>
        </fieldset>

        <fieldset class="file-group">
          <legend>Evidence files</legend>
          <p class="help">
            What can prove or disprove the claims: git log, PR records, CI logs, or the
            repository's source code.
          </p>
          <div class="field">
            <label for="evidence-files">Choose evidence files</label>
            <input id="evidence-files" type="file" multiple />
          </div>
          <div class="field">
            <label for="evidence-folder">…or choose an evidence folder</label>
            <input id="evidence-folder" type="file" multiple webkitdirectory />
          </div>
          <p class="file-count" id="evidence-count">No evidence files loaded.</p>
          <ul id="evidence-skipped" class="skip-list" aria-live="polite"></ul>
        </fieldset>

        <p class="help">
          Files larger than 4 MiB, or containing a NUL byte, are skipped and listed above.
        </p>
      </section>

      <section class="panel" aria-labelledby="key-heading">
        <h2 id="key-heading">3. SubQ API key</h2>
        <div class="field">
          <label for="api-key">API key</label>
          <input
            id="api-key"
            type="password"
            autocomplete="off"
            spellcheck="false"
            aria-describedby="key-note"
          />
        </div>
        <p id="key-note" class="help">
          The key is kept in this page's memory only. It is never stored, never logged, and is
          sent only to <code>https://api.subq.ai/v1/chat/completions</code> in the
          Authorization header.
        </p>
      </section>

      <section class="panel" aria-labelledby="budget-heading">
        <h2 id="budget-heading">4. Check the budget</h2>
        <p id="estimate" class="estimate" aria-live="polite">Load files to see the token estimate.</p>
        <p class="help">
          Input budget: <span id="budget-max">3,600,000</span> tokens. The estimate is
          deliberately pessimistic: <code>ceil(chars / 3)</code>.
        </p>
        <div class="field checkbox">
          <input id="allow-truncate" type="checkbox" />
          <label for="allow-truncate">
            Allow truncation of the largest evidence files if over budget (every cut is
            recorded in the report)
          </label>
        </div>
      </section>

      <section class="panel" aria-labelledby="run-heading">
        <h2 id="run-heading">5. Run</h2>
        <div class="buttons">
          <button id="run" type="button">Audit with Savant</button>
          <button id="cancel" type="button" disabled>Cancel</button>
        </div>
        <p id="progress" class="progress" aria-live="polite" role="status"></p>
      </section>

      <section class="panel" aria-labelledby="report-heading">
        <h2 id="report-heading">6. Report</h2>
        <div id="report-summary"></div>
        <div id="report-groups"></div>
        <div id="report-notes"></div>
        <div class="buttons">
          <button id="download-md" type="button" disabled>Download report (.md)</button>
          <button id="download-json" type="button" disabled>Download report (.json)</button>
        </div>
        <details id="markdown-details" hidden>
          <summary>Markdown report (sanitized by the core)</summary>
          <pre id="markdown-output"></pre>
        </details>
      </section>

      <section class="panel" aria-labelledby="demo-heading">
        <h2 id="demo-heading">7. Try a recorded demo (no key needed)</h2>
        <div class="field">
          <label for="demo">Demo run</label>
          <select id="demo">
            <option value="">Choose a demo…</option>
            <option value="transcript">transcript</option>
            <option value="story">story</option>
            <option value="drift">drift</option>
          </select>
        </div>
        <p class="help">
          Replays the committed bundle and response through the same verifier, with no API
          call.
        </p>
      </section>
    </main>

    <footer>
      <p>
        No telemetry. No remote scripts. The trust rules live in
        <code>savant-verify-core</code>, compiled to WebAssembly.
      </p>
    </footer>

    <script type="module" src="./app.js"></script>
  </body>
</html>
=== END FILE ===

=== FILE: web/app.js ===
// Browser front end for savant-verify.
//
// Every trust decision lives in the WebAssembly core: bundling, budgeting,
// prompting, parsing, citation checks, sanitizing and rendering. This file only
// moves bytes, talks to the SubQ API, and paints the DOM with textContent.

import init, {
  prepare,
  finish,
  replay,
  render_markdown,
  exit_code,
  version,
} from "./pkg/savant_verify_web.js";

const API_URL = "https://api.subq.ai/v1/chat/completions";
const MODEL = "subq-savant-1.4";
const MAX_INPUT_TOKENS = 3_600_000;
const MAX_ITEMS = 60;
const MAX_FILE_BYTES = 4 * 1024 * 1024;

const MODE_HELP = {
  transcript: "Claims: the agent session transcript. Evidence: git log, PR records, CI logs.",
  drift: "Claims: design docs, ADRs, README. Evidence: the repository's source code.",
  story:
    "Claims: Definition of Done rungs and agents' status notes. Evidence: PR diffs, review comments, CI logs.",
};

const $ = (id) => document.getElementById(id);

const ui = {
  version: $("version"),
  mode: $("mode"),
  modeHelp: $("mode-help"),
  claimsFiles: $("claims-files"),
  claimsFolder: $("claims-folder"),
  evidenceFiles: $("evidence-files"),
  evidenceFolder: $("evidence-folder"),
  claimsCount: $("claims-count"),
  evidenceCount: $("evidence-count"),
  claimsSkipped: $("claims-skipped"),
  evidenceSkipped: $("evidence-skipped"),
  apiKey: $("api-key"),
  estimate: $("estimate"),
  allowTruncate: $("allow-truncate"),
  run: $("run"),
  cancel: $("cancel"),
  progress: $("progress"),
  summary: $("report-summary"),
  groups: $("report-groups"),
  notes: $("report-notes"),
  downloadMd: $("download-md"),
  downloadJson: $("download-json"),
  markdownDetails: $("markdown-details"),
  markdownOutput: $("markdown-output"),
  demo: $("demo"),
};

const state = {
  mode: "transcript",
  claims: [],
  evidence: [],
  apiKey: "",
  nonce: "",
  report: null,
  reportJson: "",
  markdown: "",
  controller: null,
  running: false,
};

const skippedLog = { claims: [], evidence: [] };

let coreReady = false;
let estimateTimer = null;

// ---------------------------------------------------------------------------
// Second-layer display sanitizer.
//
// The core already sanitizes everything it renders. The Report JSON fields are
// raw, so every string painted from them goes through `visible`, which escapes
// the same character classes as docs/DESIGN.md (controls, bidi controls,
// zero-width characters, tag characters, variation selectors) and caps length.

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
  for (const ch of input) {
    const code = ch.codePointAt(0);
    if (ch === "\n" || ch === "\t") {
      pieces.push(
        singleLine ? `\\u{${code.toString(16).toUpperCase().padStart(2, "0")}}` : ch
      );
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

// ---------------------------------------------------------------------------
// Small helpers

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = text;
  return node;
}

function setProgress(message) {
  ui.progress.textContent = message;
}

function formatBytes(bytes) {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
  return `${bytes} B`;
}

function formatNumber(value) {
  return Number(value || 0).toLocaleString("en-US");
}

function safeLine(value) {
  const number = Number(value);
  return Number.isFinite(number) ? Math.trunc(number) : 0;
}

function verdictLabel(verdict) {
  return verdict === "NOT_RUN" ? "NOT RUN" : String(verdict || "NOT RUN");
}

function verdictClass(verdict) {
  return String(verdict || "not_run")
    .toLowerCase()
    .replace(/[^a-z_]/g, "");
}

function randomHex(bytes) {
  const buffer = new Uint8Array(bytes);
  crypto.getRandomValues(buffer);
  return Array.from(buffer, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

function ensureNonce() {
  if (!state.nonce) state.nonce = randomHex(6);
  return state.nonce;
}

function regenerateNonce() {
  state.nonce = randomHex(6);
}

// ---------------------------------------------------------------------------
// Files

async function readFiles(fileList) {
  const kept = [];
  const skipped = [];
  for (const file of Array.from(fileList)) {
    const path = file.webkitRelativePath || file.name;
    if (file.size > MAX_FILE_BYTES) {
      skipped.push({ path, reason: `larger than 4 MiB (${formatBytes(file.size)})` });
      continue;
    }
    let text;
    try {
      text = await file.text();
    } catch (error) {
      skipped.push({ path, reason: `could not be read (${error.message})` });
      continue;
    }
    if (text.includes("\u0000")) {
      skipped.push({ path, reason: "contains a NUL byte (looks binary)" });
      continue;
    }
    kept.push({ path, text });
  }
  return { kept, skipped };
}

async function importFiles(role, input) {
  if (!input.files || input.files.length === 0) return;
  const { kept, skipped } = await readFiles(input.files);
  const existing = new Set(state[role].map((file) => file.path));
  for (const file of kept) {
    if (existing.has(file.path)) continue;
    existing.add(file.path);
    state[role].push(file);
  }
  renderSkipped(role, skipped);
  renderFileCounts();
  regenerateNonce();
  refreshEstimate();
}

function renderSkipped(role, entries) {
  const log = skippedLog[role];
  for (const entry of entries) {
    if (log.some((old) => old.path === entry.path && old.reason === entry.reason)) continue;
    log.push(entry);
  }
  const list = role === "claims" ? ui.claimsSkipped : ui.evidenceSkipped;
  list.textContent = "";
  for (const entry of log) {
    list.append(el("li", null, `${visible(entry.path, 120)} - ${visible(entry.reason, 160)}`));
  }
}

function renderFileCounts() {
  ui.claimsCount.textContent =
    state.claims.length === 0
      ? "No claims files loaded."
      : `${state.claims.length} claims file(s) loaded.`;
  ui.evidenceCount.textContent =
    state.evidence.length === 0
      ? "No evidence files loaded."
      : `${state.evidence.length} evidence file(s) loaded.`;
}

function inputsJson() {
  return JSON.stringify([
    ...state.claims.map((file) => ({ role: "claims", path: file.path, text: file.text })),
    ...state.evidence.map((file) => ({ role: "evidence", path: file.path, text: file.text })),
  ]);
}

// ---------------------------------------------------------------------------
// Budget estimate

function refreshEstimate() {
  if (estimateTimer) clearTimeout(estimateTimer);
  estimateTimer = setTimeout(computeEstimate, 150);
}

function computeEstimate() {
  if (!coreReady) return;
  if (state.claims.length === 0 && state.evidence.length === 0) {
    ui.estimate.textContent = "Load files to see the token estimate.";
    return;
  }
  try {
    const raw = prepare(
      state.mode,
      inputsJson(),
      ensureNonce(),
      MAX_INPUT_TOKENS,
      ui.allowTruncate.checked,
      MAX_ITEMS
    );
    const prepared = JSON.parse(raw);
    const cuts = (prepared.bundle.truncations || []).length;
    const suffix = cuts > 0 ? ` ${cuts} evidence file(s) would be truncated.` : "";
    ui.estimate.textContent = `Estimated input: ${formatNumber(
      prepared.estimated_tokens
    )} tokens of ${formatNumber(MAX_INPUT_TOKENS)}.${suffix}`;
  } catch (error) {
    ui.estimate.textContent = `Cannot prepare this run: ${error.message}`;
  }
}

// ---------------------------------------------------------------------------
// Calling Savant

async function safeErrorText(response) {
  try {
    const text = await response.text();
    if (!text) return "";
    try {
      const parsed = JSON.parse(text);
      const message = parsed?.error?.message ?? parsed?.error ?? parsed?.message;
      if (typeof message === "string") return visible(message, 300);
    } catch {
      // Not JSON; fall through to the sanitized raw text.
    }
    return visible(text, 300);
  } catch {
    return "";
  }
}

async function streamCompletion(messages, signal) {
  const startedAt = Date.now();
  let answer = "";
  let reasoningChars = 0;
  let finishReason = null;
  let usage = null;

  const tick = () => {
    const seconds = Math.round((Date.now() - startedAt) / 1000);
    setProgress(
      `Streaming… ${seconds}s elapsed · ${reasoningChars} reasoning chars · ${answer.length} answer chars`
    );
  };
  const timer = setInterval(tick, 500);

  try {
    const response = await fetch(API_URL, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${state.apiKey}`,
      },
      body: JSON.stringify({ model: MODEL, messages, stream: true }),
      signal,
    });

    if (!response.ok) {
      const detail = await safeErrorText(response);
      return {
        error: `HTTP ${response.status} ${response.statusText}${detail ? `: ${detail}` : ""}`,
      };
    }
    if (!response.body) {
      return { error: "This browser did not expose a streaming response body." };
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
        tick();
      }
    }

    tick();
    return {
      completion: {
        model: MODEL,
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
    return { error: error.message || String(error) };
  } finally {
    clearInterval(timer);
  }
}

function setRunning(running) {
  state.running = running;
  ui.run.disabled = running;
  ui.cancel.disabled = !running;
}

function cancelRun() {
  if (state.controller) state.controller.abort();
}

async function runAudit() {
  if (!coreReady || state.running) return;
  if (!state.apiKey) {
    setProgress("Enter your SubQ API key first.");
    ui.apiKey.focus();
    return;
  }
  if (state.claims.length === 0) {
    setProgress("Add at least one claims file.");
    return;
  }
  if (state.evidence.length === 0) {
    setProgress("Add at least one evidence file.");
    return;
  }

  let prepared;
  try {
    prepared = JSON.parse(
      prepare(
        state.mode,
        inputsJson(),
        ensureNonce(),
        MAX_INPUT_TOKENS,
        ui.allowTruncate.checked,
        MAX_ITEMS
      )
    );
  } catch (error) {
    setProgress(`Cannot prepare this run: ${error.message}`);
    return;
  }

  const bundleJson = JSON.stringify(prepared.bundle);
  state.controller = new AbortController();
  setRunning(true);
  setProgress("Calling Savant…");

  let outcome;
  try {
    outcome = await streamCompletion(prepared.messages, state.controller.signal);
  } finally {
    setRunning(false);
    state.controller = null;
  }

  if (outcome === null) {
    setProgress("Cancelled. No report was produced.");
    return;
  }

  const apiResponse = outcome.error ? { error: outcome.error } : outcome.completion;
  let reportJson;
  try {
    reportJson = finish(bundleJson, JSON.stringify(apiResponse));
  } catch (error) {
    setProgress(`Could not build the report: ${error.message}`);
    return;
  }

  showReport(reportJson);
  setProgress(outcome.error ? `The call failed: ${outcome.error}` : "Done.");
  regenerateNonce();
  refreshEstimate();
}

// ---------------------------------------------------------------------------
// Report rendering (DOM APIs and textContent only)

function showReport(reportJson) {
  let report;
  try {
    report = JSON.parse(reportJson);
  } catch (error) {
    setProgress(`The report was not valid JSON: ${error.message}`);
    return;
  }

  state.report = report;
  state.reportJson = reportJson;
  try {
    state.markdown = render_markdown(reportJson);
  } catch {
    state.markdown = "";
  }

  renderSummary(report, reportJson);
  renderGroups(report);
  renderNotes(report);

  ui.downloadMd.disabled = state.markdown === "";
  ui.downloadJson.disabled = false;
  if (state.markdown) {
    ui.markdownOutput.textContent = state.markdown;
    ui.markdownDetails.hidden = false;
  }
}

function renderSummary(report, reportJson) {
  ui.summary.textContent = "";
  const bar = el("div", "summary");
  const totals = report.totals || {};

  bar.append(
    el(
      "p",
      "counts",
      `${totals.verified || 0} verified · ${totals.contradicted || 0} contradicted · ` +
        `${totals.not_run || 0} not run · ${totals.downgraded || 0} downgraded`
    )
  );

  const complete = report.status === "COMPLETE";
  bar.append(
    el(
      "p",
      `status status-${complete ? "complete" : "incomplete"}`,
      `Run status: ${complete ? "COMPLETE" : "INCOMPLETE"}`
    )
  );

  try {
    bar.append(el("p", "exit-code", `Exit code: ${exit_code(reportJson)}`));
  } catch {
    // A malformed report simply has no exit code line.
  }

  if (!complete) {
    const banner = el("div", "banner");
    banner.setAttribute("role", "alert");
    banner.append(el("p", "banner-title", "INCOMPLETE"));
    const list = el("ul");
    for (const reason of report.incomplete_reasons || []) {
      list.append(el("li", null, visible(reason, 300)));
    }
    banner.append(list);
    bar.append(banner);
  }

  ui.summary.append(bar);
}

const GROUP_ORDER = ["CONTRADICTED", "NOT_RUN", "VERIFIED"];
const GROUP_LABELS = { CONTRADICTED: "CONTRADICTED", NOT_RUN: "NOT RUN", VERIFIED: "VERIFIED" };

function renderGroups(report) {
  ui.groups.textContent = "";
  const fileIndex = report.file_index || [];

  for (const verdict of GROUP_ORDER) {
    const items = (report.items || []).filter((item) => item.final_verdict === verdict);
    if (items.length === 0) continue;

    const section = el("section", `group group-${verdictClass(verdict)}`);
    section.append(el("h3", "group-heading", `${GROUP_LABELS[verdict]} (${items.length})`));
    for (const item of items) section.append(renderItem(item, fileIndex));
    ui.groups.append(section);
  }

  if (!ui.groups.hasChildNodes()) {
    ui.groups.append(el("p", "help", "No items in this report."));
  }
}

function renderItem(item, fileIndex) {
  const article = el("article", `item item-${verdictClass(item.final_verdict)}`);
  article.append(el("h4", null, `[${visible(item.id, 80)}] ${visible(item.subject, 200)}`));

  let verdictText = `Verdict: ${verdictLabel(item.final_verdict)}`;
  if (item.downgraded) {
    verdictText += ` (downgraded from ${visible(item.original_verdict || "(missing)", 80)})`;
  }
  article.append(el("p", "verdict-line", verdictText));

  if (item.downgraded) {
    const box = el("div", "downgrade");
    box.append(
      el(
        "p",
        "downgrade-title",
        `Savant said ${visible(item.original_verdict || "(missing)", 80)}; citation check failed:`
      )
    );
    const list = el("ul");
    for (const reason of item.downgrade_reasons || []) {
      list.append(el("li", null, visible(reason, 300)));
    }
    box.append(list);
    article.append(box);
  } else if ((item.downgrade_reasons || []).length > 0) {
    const list = el("ul", "downgrade");
    for (const reason of item.downgrade_reasons) list.append(el("li", null, visible(reason, 300)));
    article.append(list);
  }

  if (item.source) {
    article.append(renderCitation("Source", item.source, fileIndex));
  } else {
    article.append(el("p", "citation-head", "Source: (missing)"));
  }

  if ((item.evidence || []).length === 0) {
    article.append(el("p", "citation-head", "Evidence: (none)"));
  } else {
    item.evidence.forEach((checked, index) =>
      article.append(renderCitation(`Evidence ${index + 1}`, checked, fileIndex))
    );
  }

  if (item.explanation) {
    article.append(el("p", "explanation", `Explanation: ${visible(item.explanation, 400)}`));
  }
  return article;
}

function renderCitation(label, checked, fileIndex) {
  const wrap = el("div", "citation");
  const citation = checked.citation || {};
  const entry = (fileIndex || []).find((file) => file.id === citation.file);
  const path = entry ? entry.path : citation.file || "?";

  wrap.append(
    el(
      "p",
      "citation-head",
      `${label}: ${visible(path, 120)}:${safeLine(citation.line_start)}-${safeLine(
        citation.line_end
      )}`
    )
  );

  if (citation.quote) {
    const quote = el("pre", "quote");
    quote.textContent = visible(citation.quote, 400, false);
    wrap.append(quote);
  }

  const check = checked.check;
  if (check && check.ok) {
    wrap.append(el("p", "check-ok", "Citation check: OK"));
  } else if (check) {
    const list = el("ul", "check-reasons");
    for (const reason of check.reasons || []) list.append(el("li", null, visible(reason, 300)));
    wrap.append(list);
  }
  if (check && check.stripped_line_numbers) {
    wrap.append(
      el("p", "check-note", "Note: a line-number prefix was stripped from the quote.")
    );
  }
  return wrap;
}

function renderNotes(report) {
  ui.notes.textContent = "";
  const notes = report.run_notes || {};
  const box = el("div", "notes");

  if ((notes.truncations || []).length > 0) {
    box.append(el("h3", null, "Truncations"));
    const list = el("ul");
    for (const truncation of notes.truncations) {
      const text =
        `${truncation.file_id} ${truncation.path}: kept ${truncation.kept_lines} of ` +
        `${truncation.original_lines} lines`;
      list.append(el("li", null, visible(text, 300)));
    }
    box.append(list);
  }

  if ((notes.duplicate_ids || []).length > 0) {
    box.append(el("h3", null, "Duplicate item ids"));
    const list = el("ul");
    for (const id of notes.duplicate_ids) list.append(el("li", null, visible(id, 80)));
    box.append(list);
  }

  if (notes.coverage_notes) {
    box.append(el("h3", null, "Coverage notes"));
    box.append(el("p", null, visible(notes.coverage_notes, 400)));
  }

  if (box.hasChildNodes()) ui.notes.append(box);
}

// ---------------------------------------------------------------------------
// Downloads and demos

function download(text, filename, type) {
  if (!text) return;
  const blob = new Blob([text], { type: `${type};charset=utf-8` });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = filename;
  document.body.append(anchor);
  anchor.click();
  anchor.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

async function fetchText(url) {
  const response = await fetch(url, { cache: "no-cache" });
  if (!response.ok) throw new Error(`${url} returned HTTP ${response.status}`);
  return response.text();
}

async function loadDemo() {
  const name = ui.demo.value;
  if (!name) return;
  setProgress(`Loading the ${name} demo…`);
  try {
    const [bundleText, responseText] = await Promise.all([
      fetchText(`./demo/${name}/bundle.json`),
      fetchText(`./demo/${name}/response.json`),
    ]);
    showReport(replay(bundleText, responseText));
    setProgress(`Demo "${name}" replayed. No API call was made.`);
  } catch (error) {
    setProgress(`Could not load the ${name} demo: ${error.message}`);
  }
}

// ---------------------------------------------------------------------------
// Wiring

function updateModeHelp() {
  ui.modeHelp.textContent = MODE_HELP[state.mode] || "";
}

function wireEvents() {
  ui.mode.addEventListener("change", () => {
    state.mode = ui.mode.value;
    updateModeHelp();
    regenerateNonce();
    refreshEstimate();
  });

  ui.claimsFiles.addEventListener("change", () => importFiles("claims", ui.claimsFiles));
  ui.claimsFolder.addEventListener("change", () => importFiles("claims", ui.claimsFolder));
  ui.evidenceFiles.addEventListener("change", () => importFiles("evidence", ui.evidenceFiles));
  ui.evidenceFolder.addEventListener("change", () => importFiles("evidence", ui.evidenceFolder));

  ui.apiKey.addEventListener("input", () => {
    state.apiKey = ui.apiKey.value.trim();
  });

  ui.allowTruncate.addEventListener("change", refreshEstimate);
  ui.run.addEventListener("click", runAudit);
  ui.cancel.addEventListener("click", cancelRun);

  ui.downloadMd.addEventListener("click", () =>
    download(state.markdown, "savant-verify-report.md", "text/markdown")
  );
  ui.downloadJson.addEventListener("click", () =>
    download(state.reportJson, "savant-verify-report.json", "application/json")
  );

  ui.demo.addEventListener("change", loadDemo);
}

async function main() {
  wireEvents();
  updateModeHelp();
  renderFileCounts();

  try {
    await init();
    coreReady = true;
    ui.version.textContent = `v${version()}`;
    refreshEstimate();
  } catch (error) {
    setProgress(
      `Could not load the WebAssembly core: ${error.message}. ` +
        "Build it with: wasm-pack build crates/web --target web --out-dir ../../web/pkg"
    );
  }
}

main();
=== END FILE ===

=== FILE: web/style.css ===
:root {
  color-scheme: light dark;
  --bg: #faf9f7;
  --fg: #1d1d1f;
  --muted: #5d6167;
  --line: #d9d7d2;
  --panel: #ffffff;
  --accent: #0b5cad;
  --accent-fg: #ffffff;
  --verified: #1a7f37;
  --contradicted: #b42318;
  --notrun: #8a6100;
  --banner-bg: #fff0ee;
  --banner-fg: #8a1c12;
  --code-bg: #f0efec;
  --radius: 10px;
  --shadow: 0 1px 2px rgba(0, 0, 0, 0.06);
}

@media (prefers-color-scheme: dark) {
  :root {
    --bg: #121316;
    --fg: #e9e9ea;
    --muted: #a3a7ad;
    --line: #34363b;
    --panel: #1b1d21;
    --accent: #79b4f5;
    --accent-fg: #0b1a2a;
    --verified: #5fd08a;
    --contradicted: #ff8f85;
    --notrun: #e6c05c;
    --banner-bg: #3a1714;
    --banner-fg: #ffb4ab;
    --code-bg: #23252a;
    --shadow: none;
  }
}

* {
  box-sizing: border-box;
}

html {
  font-family: system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", sans-serif;
  line-height: 1.55;
}

body {
  margin: 0;
  background: var(--bg);
  color: var(--fg);
}

.site-header,
main,
footer {
  max-width: 62rem;
  margin: 0 auto;
  padding: 0 1.25rem;
}

.site-header {
  padding-top: 2rem;
  padding-bottom: 1rem;
}

.site-header h1 {
  margin: 0;
  font-size: 1.9rem;
  letter-spacing: -0.01em;
}

.tagline {
  margin: 0.35rem 0 0.25rem;
  color: var(--muted);
  max-width: 46rem;
}

.version {
  margin: 0;
  color: var(--muted);
  font-size: 0.85rem;
}

.panel {
  background: var(--panel);
  border: 1px solid var(--line);
  border-radius: var(--radius);
  box-shadow: var(--shadow);
  padding: 1rem 1.25rem 1.25rem;
  margin: 1rem 0;
}

.panel h2 {
  font-size: 1.15rem;
  margin: 0 0 0.75rem;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 0.3rem;
  margin: 0.6rem 0;
}

.field.checkbox {
  flex-direction: row;
  align-items: flex-start;
  gap: 0.5rem;
}

.field.checkbox input {
  margin-top: 0.35rem;
}

label {
  font-weight: 600;
}

input[type="file"],
input[type="password"],
select {
  font: inherit;
  padding: 0.4rem 0.5rem;
  border: 1px solid var(--line);
  border-radius: 6px;
  background: var(--bg);
  color: var(--fg);
  max-width: 100%;
}

input[type="file"] {
  padding: 0.35rem;
}

input:focus-visible,
select:focus-visible,
button:focus-visible,
summary:focus-visible {
  outline: 3px solid var(--accent);
  outline-offset: 2px;
}

.help {
  color: var(--muted);
  font-size: 0.92rem;
  margin: 0.35rem 0;
}

.estimate {
  font-weight: 600;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  margin: 0.25rem 0;
}

.file-group {
  border: 1px dashed var(--line);
  border-radius: 8px;
  padding: 0.75rem 1rem;
  margin: 0.75rem 0;
}

.file-group legend {
  font-weight: 700;
  padding: 0 0.35rem;
}

.file-count {
  margin: 0.5rem 0 0;
  font-size: 0.92rem;
  color: var(--muted);
}

.skip-list {
  margin: 0.4rem 0 0;
  padding-left: 1.2rem;
  color: var(--contradicted);
  font-size: 0.9rem;
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  gap: 0.6rem;
  margin-top: 0.5rem;
}

button {
  font: inherit;
  font-weight: 600;
  padding: 0.5rem 0.9rem;
  border-radius: 6px;
  border: 1px solid var(--accent);
  background: var(--accent);
  color: var(--accent-fg);
  cursor: pointer;
}

button:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

#cancel {
  background: transparent;
  color: var(--accent);
}

.progress {
  min-height: 1.5em;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.9rem;
  color: var(--muted);
}

.summary {
  border: 1px solid var(--line);
  border-radius: 8px;
  padding: 0.75rem 1rem;
  margin-bottom: 1rem;
}

.summary .counts {
  font-weight: 700;
  margin: 0 0 0.25rem;
}

.summary .status {
  margin: 0.15rem 0;
}

.status-complete {
  color: var(--verified);
}

.status-incomplete {
  color: var(--contradicted);
}

.exit-code {
  color: var(--muted);
  margin: 0.15rem 0 0;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
}

.banner {
  margin-top: 0.75rem;
  border: 2px solid var(--contradicted);
  background: var(--banner-bg);
  color: var(--banner-fg);
  border-radius: 8px;
  padding: 0.6rem 0.9rem;
}

.banner-title {
  margin: 0 0 0.3rem;
  font-weight: 800;
  letter-spacing: 0.08em;
}

.banner ul {
  margin: 0;
  padding-left: 1.2rem;
}

.group {
  margin: 1.5rem 0;
}

.group-heading {
  font-size: 1.1rem;
  margin: 0 0 0.75rem;
  padding-bottom: 0.25rem;
  border-bottom: 2px solid var(--line);
}

.group-contradicted .group-heading {
  color: var(--contradicted);
}

.group-not_run .group-heading {
  color: var(--notrun);
}

.group-verified .group-heading {
  color: var(--verified);
}

.item {
  border-left: 5px solid var(--line);
  padding: 0.25rem 0 0.5rem 0.9rem;
  margin: 1rem 0;
}

.item-contradicted {
  border-left-color: var(--contradicted);
}

.item-not_run {
  border-left-color: var(--notrun);
}

.item-verified {
  border-left-color: var(--verified);
}

.item h4 {
  margin: 0.1rem 0 0.35rem;
  font-size: 1rem;
}

.verdict-line {
  font-weight: 600;
  margin: 0.15rem 0 0.4rem;
}

.item-contradicted .verdict-line {
  color: var(--contradicted);
}

.item-not_run .verdict-line {
  color: var(--notrun);
}

.item-verified .verdict-line {
  color: var(--verified);
}

.downgrade {
  border: 1px solid var(--notrun);
  border-radius: 6px;
  padding: 0.4rem 0.7rem;
  margin: 0.5rem 0;
}

.downgrade-title {
  margin: 0 0 0.25rem;
  font-weight: 600;
}

.downgrade ul {
  margin: 0;
  padding-left: 1.2rem;
}

.citation {
  margin: 0.6rem 0 0.6rem 0.25rem;
}

.citation-head {
  margin: 0.2rem 0;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.9rem;
}

.quote {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  background: var(--code-bg);
  border-radius: 6px;
  padding: 0.5rem 0.7rem;
  margin: 0.3rem 0;
  font-size: 0.88rem;
}

.check-ok {
  color: var(--verified);
  font-size: 0.88rem;
  margin: 0.2rem 0;
}

.check-reasons {
  color: var(--contradicted);
  font-size: 0.88rem;
  margin: 0.2rem 0;
  padding-left: 1.2rem;
}

.check-note {
  color: var(--muted);
  font-size: 0.88rem;
  margin: 0.2rem 0;
}

.explanation {
  margin: 0.6rem 0 0.2rem;
}

.notes {
  border-top: 1px solid var(--line);
  margin-top: 1.5rem;
  padding-top: 0.75rem;
}

.notes h3 {
  font-size: 1rem;
  margin: 0.75rem 0 0.3rem;
}

details {
  margin-top: 1rem;
}

summary {
  cursor: pointer;
  font-weight: 600;
}

#markdown-output {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  background: var(--code-bg);
  padding: 0.75rem;
  border-radius: 6px;
  font-size: 0.85rem;
}

footer {
  color: var(--muted);
  padding-bottom: 2.5rem;
  font-size: 0.88rem;
}

code {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  background: var(--code-bg);
  padding: 0.05rem 0.3rem;
  border-radius: 4px;
}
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
    "onCommand:savantVerify.setKey",
    "onCommand:savantVerify.audit",
    "onCommand:savantVerify.replay",
    "onCommand:savantVerify.clear"
  ],
  "main": "./extension.js",
  "files": [
    "extension.js",
    "wasm/**",
    "README.md"
  ],
  "contributes": {
    "commands": [
      {
        "command": "savantVerify.setKey",
        "title": "Savant Verify: Set SubQ API Key"
      },
      {
        "command": "savantVerify.audit",
        "title": "Savant Verify: Audit…"
      },
      {
        "command": "savantVerify.replay",
        "title": "Savant Verify: Open Saved Run…"
      },
      {
        "command": "savantVerify.clear",
        "title": "Savant Verify: Clear Findings"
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
          "description": "Input token budget. The estimate is deliberately pessimistic: ceil(chars / 3)."
        },
        "savantVerify.baseUrl": {
          "type": "string",
          "default": "https://api.subq.ai/v1",
          "description": "Base URL of the OpenAI-compatible API."
        }
      }
    }
  }
}
=== END FILE ===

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

let output;
let diagnostics;
let wasm;
let uriByPath = new Map();

function core() {
  if (!wasm) wasm = require("./wasm/savant_verify_web.js");
  return wasm;
}

function activate(context) {
  output = vscode.window.createOutputChannel("Savant Verify");
  diagnostics = vscode.languages.createDiagnosticCollection("savant-verify");
  context.subscriptions.push(output, diagnostics);

  context.subscriptions.push(
    vscode.commands.registerCommand("savantVerify.setKey", () => setKey(context)),
    vscode.commands.registerCommand("savantVerify.audit", () => audit(context)),
    vscode.commands.registerCommand("savantVerify.replay", () => replayRun(context)),
    vscode.commands.registerCommand("savantVerify.clear", () => {
      diagnostics.clear();
      output.appendLine("Findings cleared.");
    })
  );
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
  for (const ch of input) {
    const code = ch.codePointAt(0);
    if (ch === "\n" || ch === "\t") {
      pieces.push(
        singleLine ? `\\u{${code.toString(16).toUpperCase().padStart(2, "0")}}` : ch
      );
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

function errorMessage(error) {
  if (!error) return "unknown error";
  if (typeof error === "string") return error;
  return error.message || String(error);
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

// ---------------------------------------------------------------------------
// Reading files

async function collectFiles(uris, role, uriMap) {
  const files = [];
  for (const uri of uris) {
    let stat;
    try {
      stat = await vscode.workspace.fs.stat(uri);
    } catch (error) {
      output.appendLine(`Skipped ${uri.fsPath}: ${errorMessage(error)}`);
      continue;
    }
    if (stat.type === vscode.FileType.Directory) {
      await walkDirectory(uri, role, files, uriMap);
    } else if (stat.type === vscode.FileType.File) {
      await addFile(uri, role, files, uriMap);
    }
  }
  return dedupe(files);
}

async function walkDirectory(uri, role, files, uriMap) {
  let entries;
  try {
    entries = await vscode.workspace.fs.readDirectory(uri);
  } catch (error) {
    output.appendLine(`Skipped folder ${uri.fsPath}: ${errorMessage(error)}`);
    return;
  }
  for (const [name, type] of entries) {
    const child = vscode.Uri.joinPath(uri, name);
    if (type === vscode.FileType.Directory) {
      await walkDirectory(child, role, files, uriMap);
    } else if (type === vscode.FileType.File) {
      await addFile(child, role, files, uriMap);
    }
  }
}

async function addFile(uri, role, files, uriMap) {
  const relative = vscode.workspace.asRelativePath(uri, false);
  let stat;
  try {
    stat = await vscode.workspace.fs.stat(uri);
  } catch (error) {
    output.appendLine(`Skipped ${relative} (${role}): ${errorMessage(error)}`);
    return;
  }
  if (stat.size > MAX_FILE_BYTES) {
    output.appendLine(`Skipped ${relative} (${role}): larger than 4 MiB.`);
    return;
  }

  const bytes = await vscode.workspace.fs.readFile(uri);
  if (bytes.includes(0)) {
    output.appendLine(`Skipped ${relative} (${role}): contains a NUL byte (looks binary).`);
    return;
  }

  files.push({ path: relative, text: Buffer.from(bytes).toString("utf8") });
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

// ---------------------------------------------------------------------------
// Streaming the audit call

async function streamCompletion(baseUrl, apiKey, model, effort, messages, signal, progress) {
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
    ],
    { placeHolder: "Audit mode" }
  );
  if (!modePick) return;

  const claimsUris = await vscode.window.showOpenDialog({
    canSelectFiles: true,
    canSelectFolders: true,
    canSelectMany: true,
    openLabel: "Select claims files or folders",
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
  const claims = await collectFiles(claimsUris, "claims", uriByPath);
  const evidence = await collectFiles(evidenceUris, "evidence", uriByPath);
  output.appendLine(`Loaded ${claims.length} claims file(s) and ${evidence.length} evidence file(s).`);

  if (claims.length === 0 || evidence.length === 0) {
    vscode.window.showErrorMessage(
      "Savant Verify: need at least one claims file and one evidence file after skips."
    );
    return;
  }

  const apiKey = await context.secrets.get(SECRET_KEY);
  if (!apiKey) {
    const choice = await vscode.window.showWarningMessage(
      "Savant Verify: no SubQ API key stored.",
      "Set key"
    );
    if (choice === "Set key") await setKey(context);
    return;
  }

  const config = vscode.workspace.getConfiguration("savantVerify");
  const model = String(config.get("model", MODEL));
  const effort = String(config.get("effort", "high"));
  const maxTokens = Number(config.get("maxInputTokens", 3600000)) || 3600000;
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
          progress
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

  const bundleJson = JSON.stringify(prepared.bundle);
  const responseJson = JSON.stringify(
    outcome.error ? { error: outcome.error } : outcome.completion
  );

  let reportJson;
  try {
    reportJson = core().finish(bundleJson, responseJson);
  } catch (error) {
    vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(error)}`);
    return;
  }

  const report = JSON.parse(reportJson);
  showReportPanel(context, reportJson, report);
  publishDiagnostics(report);

  vscode.window.showInformationMessage(
    `Savant Verify: ${report.totals.verified} verified, ${report.totals.contradicted} contradicted, ${report.totals.not_run} not run (${report.status}).`
  );
  await offerSaveRun(bundleJson, responseJson, report);
}

// ---------------------------------------------------------------------------
// Diagnostics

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

  for (const item of report.items || []) {
    const source = item.source;
    if (!source || !source.citation) continue;
    const citation = source.citation;
    const entry = (report.file_index || []).find((file) => file.id === citation.file);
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

    const uri = resolveUri(entry.path);
    if (!uri) continue;

    const range = new vscode.Range(line - 1, 0, line - 1, 200);
    const diagnostic = new vscode.Diagnostic(range, message, severity);
    diagnostic.source = "savant-verify";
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

// ---------------------------------------------------------------------------
// Report webview

function showReportPanel(context, reportJson, report) {
  const panel = vscode.window.createWebviewPanel(
    "savantVerifyReport",
    "Savant Verify Report",
    vscode.ViewColumn.Active,
    { enableScripts: true, retainContextWhenHidden: true }
  );
  context.subscriptions.push(panel);

  const nonce = nodeCrypto.randomBytes(16).toString("base64");
  panel.webview.html = webviewHtml(nonce);

  let markdown = "";
  try {
    markdown = core().render_markdown(reportJson);
  } catch {
    markdown = "";
  }

  const listener = panel.webview.onDidReceiveMessage((message) => {
    if (message && message.type === "ready") {
      panel.webview.postMessage({ type: "report", report, markdown });
    }
  });
  panel.onDidDispose(() => listener.dispose());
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
  .item { border-left: 4px solid var(--vscode-panel-border); padding: 0.25rem 0 0.25rem 0.75rem; margin: 0.75rem 0; }
  .verdict { font-weight: bold; }
  .citation { margin: 0.5rem 0 0.5rem 0.75rem; }
  .citation-head { font-family: var(--vscode-editor-font-family); margin: 0.25rem 0; }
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

  function el(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = text;
    return node;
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

  function citationBlock(label, checked, fileIndex) {
    var wrap = el("div", "citation");
    var citation = checked.citation || {};
    var entry = (fileIndex || []).find(function (file) { return file.id === citation.file; });
    var path = entry ? entry.path : (citation.file || "?");
    var lineStart = Number(citation.line_start) || 0;
    var lineEnd = Number(citation.line_end) || 0;
    wrap.appendChild(el("p", "citation-head", label + ": " + visible(path, 120) + ":" + lineStart + "-" + lineEnd));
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
    var article = el("article", "item");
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
    root.textContent = "";
    var totals = report.totals || {};
    root.appendChild(el("p", "counts",
      (totals.verified || 0) + " verified · " + (totals.contradicted || 0) + " contradicted · " +
      (totals.not_run || 0) + " not run · " + (totals.downgraded || 0) + " downgraded"));
    root.appendChild(el("p", "status", "Run status: " + (report.status === "COMPLETE" ? "COMPLETE" : "INCOMPLETE")));
    if (report.status !== "COMPLETE") {
      var banner = el("div", "banner");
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

  window.addEventListener("message", function (event) {
    var message = event.data;
    if (!message || message.type !== "report") return;
    render(message.report, message.markdown);
  });

  vscode.postMessage({ type: "ready" });
})();
</script>
</body>
</html>`;
}

// ---------------------------------------------------------------------------
// Saving and replaying runs

async function offerSaveRun(bundleJson, responseJson, report) {
  const choice = await vscode.window.showInformationMessage(
    `Savant Verify: ${report.totals.verified} verified, ${report.totals.contradicted} contradicted, ` +
      `${report.totals.not_run} not run. Save this run?`,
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
  vscode.window.showInformationMessage(`Savant Verify: saved the run to ${folders[0].fsPath}.`);
}

async function replayRun(context) {
  const folders = await vscode.window.showOpenDialog({
    canSelectFiles: false,
    canSelectFolders: true,
    canSelectMany: false,
    openLabel: "Open a saved run folder",
  });
  if (!folders || !folders[0]) return;

  try {
    const bundleText = Buffer.from(
      await vscode.workspace.fs.readFile(vscode.Uri.joinPath(folders[0], "bundle.json"))
    ).toString("utf8");
    const responseText = Buffer.from(
      await vscode.workspace.fs.readFile(vscode.Uri.joinPath(folders[0], "response.json"))
    ).toString("utf8");

    const reportJson = core().replay(bundleText, responseText);
    const report = JSON.parse(reportJson);
    showReportPanel(context, reportJson, report);
    publishDiagnostics(report);
  } catch (error) {
    vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(error)}`);
  }
}

module.exports = { activate, deactivate };
=== END FILE ===

=== FILE: vscode/README.md ===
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
=== END FILE ===

=== FILE: vscode/.vscodeignore ===
.vscode/**
node_modules/**
**/*.ts
**/*.map
package-lock.json
=== END FILE ===
