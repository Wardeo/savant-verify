# Savant exchange 010: 010-absence-web

- When (UTC): 2026-12-15T22:49:57+00:00
- Model: subq-savant-1.4
- HTTP: 200
- Seconds: 1331.8
- finish_reason: stop
- Usage: `{"prompt_tokens": 68712, "completion_tokens": 80993, "total_tokens": 149705, "prompt_tokens_details": {"cached_tokens": 0}, "completion_tokens_details": {"reasoning_tokens": 49188}}`
- Timing: `{"first_reasoning_s": 797.73, "first_content_s": 797.73, "total_s": 1331.8}`
- Files written from reply: none

## Prompt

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


Context files sent: prompts/008-absence.md, docs/ABSENCE.md, docs/REVIEW-LOG.md, crates/core/src/absence.rs, crates/core/src/absence_render.rs, crates/core/src/replay.rs, crates/cli/src/absence.rs, crates/web/Cargo.toml, crates/web/src/lib.rs, web/index.html, web/app.js, web/style.css, vscode/extension.js, vscode/package.json

## Reply

Worked through the absence mode end to end. Below are the four files I changed. VS Code is unchanged: wiring absence there (claims quick-pick, single-claims rule, replay of saved absence runs, a Markdown preview path) would be well over the ~150-line limit, and the browser page is the surface the spec holds to the high bar.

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

use savant_verify_core::absence::{
    build_absence_messages, build_absence_repair_messages, claims_from_bundle, merge_absence_round,
    parse_absence_claims, parse_absence_reply, replay_absence_run, scan_bundle, verify_absence,
    AbsenceClaim, AbsenceOptions, AbsenceReply, AbsenceReport, ClaimScan, ClaimsError,
};
use savant_verify_core::absence_render::{render_absence_json, render_absence_markdown};
use savant_verify_core::bundle::{Bundle, Role};
use savant_verify_core::mode::Mode;
use savant_verify_core::prompt::{build_messages, ChatMessage, PromptOptions};
use savant_verify_core::render;
use savant_verify_core::repair::{build_repair_messages, merge_round, RepairOptions};
use savant_verify_core::replay as core_replay;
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

    let inputs: Vec<InputFile> = serde_json::from_str(inputs_json).map_err(|error| {
        js_error(format!(
            "inputs_json must be a JSON array of files: {error}"
        ))
    })?;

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

/// Replay a saved run and its saved repair documents.
///
/// `repairs_json` is a JSON array of `repair-<n>.json` documents, in round
/// order.
#[wasm_bindgen]
pub fn replay_run(
    bundle_json: &str,
    response_json: &str,
    repairs_json: &str,
) -> Result<String, JsError> {
    let bundle = parse_bundle(bundle_json)?;
    let response: Value = serde_json::from_str(response_json)
        .map_err(|error| js_error(format!("response_json must be JSON: {error}")))?;
    let repairs: Vec<Value> = serde_json::from_str(repairs_json).map_err(|error| {
        js_error(format!(
            "repairs_json must be a JSON array of repair documents: {error}"
        ))
    })?;

    let report = core_replay::replay_run(&bundle, &response, &repairs);
    Ok(render::render_json(&report))
}

/// Build the next repair turn.
///
/// Returns `{"messages": [...]}` or `{"messages": null}` when nothing is
/// teachable.
#[wasm_bindgen]
pub fn repair_request(
    bundle_json: &str,
    prior_messages_json: &str,
    prior_reply_content: &str,
    report_json: &str,
    max_items: u32,
) -> Result<String, JsError> {
    let bundle = parse_bundle(bundle_json)?;
    let prior: Vec<ChatMessage> = serde_json::from_str(prior_messages_json).map_err(|error| {
        js_error(format!(
            "prior_messages_json must be an array of messages: {error}"
        ))
    })?;
    let report = parse_report(report_json)?;

    // The repair prompt lists every teachable item; `max_items` bounds the
    // original audit request, not this turn.
    let _ = max_items;

    let messages = build_repair_messages(
        &bundle,
        &prior,
        prior_reply_content,
        &report,
        RepairOptions::default(),
    );
    Ok(json!({ "messages": messages }).to_string())
}

/// Merge one repair reply into a report.
///
/// `api_response_json` is a Chat Completions response or `{"error": ...}`. A
/// bad model reply is recorded in the report, never returned as `Err`.
#[wasm_bindgen]
pub fn merge_repair(
    bundle_json: &str,
    report_json: &str,
    round: u32,
    api_response_json: &str,
) -> Result<String, JsError> {
    let bundle = parse_bundle(bundle_json)?;
    let report = parse_report(report_json)?;
    let response: Value = match serde_json::from_str(api_response_json) {
        Ok(value) => value,
        Err(error) => json!({"error": format!("the response is not valid JSON: {error}")}),
    };

    let mut run_meta = RunMeta {
        model: report.model.clone(),
        usage: response.get("usage").cloned(),
        ..RunMeta::default()
    };
    let repair_reply = if let Some(error_value) = response.get("error") {
        Err(match error_value.as_str() {
            Some(text) => text.to_string(),
            None => error_value.to_string(),
        })
    } else {
        match core_replay::completion_fields(&response) {
            Ok((content, finish_reason)) => {
                run_meta.finish_reason = finish_reason;
                parse_reply(&content)
                    .map_err(|error| format!("could not parse Savant reply: {error}"))
            }
            Err(error) => Err(error),
        }
    };

    let merged = merge_round(report, round, repair_reply, &run_meta, &bundle);
    Ok(render::render_json(&merged))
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

/// Prepare an absence run: parse the claims, scan the evidence, build the
/// round-1 messages.
///
/// `inputs_json` is the same array as [`prepare`] takes. Returns
/// `{ bundle, messages, estimated_tokens, claims, scans, claims_errors }`.
///
/// A claims problem is not an exception: it comes back in `claims_errors` as
/// `{ line, message }`, where `line` is 1-based and `0` means the problem is
/// about the claims file as a whole (none, or more than one). That lets the
/// page show every problem inline, with its line and how to fix it. Exactly
/// one claims file is accepted.
///
/// Only a bundle that is over budget without truncation is an error, exactly
/// as in [`prepare`].
#[wasm_bindgen]
pub fn absence_prepare(
    inputs_json: &str,
    nonce: &str,
    max_input_tokens: f64,
    allow_truncate: bool,
    max_occurrences: u32,
) -> Result<String, JsError> {
    // The cap is applied when a reply is checked (absence_finish,
    // absence_merge_round); the page uses it to warn in its preview.
    let _ = max_occurrences;

    let inputs: Vec<InputFile> = serde_json::from_str(inputs_json).map_err(|error| {
        js_error(format!(
            "inputs_json must be a JSON array of files: {error}"
        ))
    })?;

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
        Mode::Absence,
        nonce.to_string(),
        inputs
            .into_iter()
            .map(|input| (input.role, input.path, input.text))
            .collect(),
    );

    let claims_files = bundle
        .files
        .iter()
        .filter(|file| file.role == Role::Claims)
        .count();
    let mut claims_errors: Vec<ClaimsError> = Vec::new();
    let mut claims: Vec<AbsenceClaim> = Vec::new();

    match claims_files {
        1 => {
            let text = bundle
                .files
                .iter()
                .find(|file| file.role == Role::Claims)
                .map(|file| file.text.as_str())
                .unwrap_or("");
            match parse_absence_claims(text) {
                Ok(parsed) => claims = parsed,
                Err(errors) => claims_errors = errors,
            }
        }
        0 => claims_errors.push(ClaimsError {
            line: 0,
            message: "absence mode needs one claims file. Choose one claims file or paste claims text."
                .to_string(),
        }),
        count => claims_errors.push(ClaimsError {
            line: 0,
            message: format!(
                "absence mode accepts exactly one claims file, but {count} were given. Remove all but one: deselect the extra claims files or clear the pasted text."
            ),
        }),
    }

    if !claims_errors.is_empty() {
        let estimated_tokens = bundle.estimated_tokens();
        return serde_json::to_string(&json!({
            "bundle": bundle,
            "messages": Vec::<ChatMessage>::new(),
            "estimated_tokens": estimated_tokens,
            "claims": claims,
            "scans": Vec::<ClaimScan>::new(),
            "claims_errors": claims_errors,
        }))
        .map_err(|error| js_error(format!("could not serialize the claims check: {error}")));
    }

    bundle
        .enforce_budget(max_tokens, allow_truncate)
        .map_err(js_error)?;

    let scans = scan_bundle(&claims, &bundle);
    let messages = build_absence_messages(&bundle, &claims, &scans);
    let estimated_tokens = bundle.estimated_tokens();

    serde_json::to_string(&json!({
        "bundle": bundle,
        "messages": messages,
        "estimated_tokens": estimated_tokens,
        "claims": claims,
        "scans": scans,
        "claims_errors": Vec::<ClaimsError>::new(),
    }))
    .map_err(|error| js_error(format!("could not serialize the prepared run: {error}")))
}

/// Turn a Chat Completions response into an absence report.
///
/// A bad model reply is recorded in the report (NOT RUN), never returned as
/// `Err`. Only a malformed bundle or claims file is an error.
#[wasm_bindgen]
pub fn absence_finish(
    bundle_json: &str,
    api_response_json: &str,
    max_occurrences: u32,
) -> Result<String, JsError> {
    let bundle = parse_bundle(bundle_json)?;
    let claims = claims_from_bundle(&bundle).map_err(js_error)?;
    let scans = scan_bundle(&claims, &bundle);
    let report = absence_report_from_response(
        &bundle,
        &claims,
        &scans,
        api_response_json,
        absence_options(max_occurrences),
    );
    Ok(render_absence_json(&report))
}

/// Build the next absence repair turn.
///
/// Returns `{"messages": [...]}` or `{"messages": null}` when nothing is
/// teachable.
#[wasm_bindgen]
pub fn absence_repair_messages(
    bundle_json: &str,
    prior_messages_json: &str,
    prior_reply_content: &str,
    report_json: &str,
) -> Result<String, JsError> {
    let bundle = parse_bundle(bundle_json)?;
    let prior: Vec<ChatMessage> = serde_json::from_str(prior_messages_json).map_err(|error| {
        js_error(format!(
            "prior_messages_json must be an array of messages: {error}"
        ))
    })?;
    let report: AbsenceReport = serde_json::from_str(report_json)
        .map_err(|error| js_error(format!("report_json must be an AbsenceReport: {error}")))?;

    let messages = build_absence_repair_messages(
        &bundle,
        &prior,
        prior_reply_content,
        &report,
        RepairOptions::default(),
    );
    Ok(json!({ "messages": messages }).to_string())
}

/// Merge one absence repair reply into a report.
///
/// `api_response_json` is a Chat Completions response or `{"error": ...}`. A
/// bad model reply is recorded in the report, never returned as `Err`.
#[wasm_bindgen]
pub fn absence_merge_round(
    bundle_json: &str,
    report_json: &str,
    round: u32,
    api_response_json: &str,
    max_occurrences: u32,
) -> Result<String, JsError> {
    let bundle = parse_bundle(bundle_json)?;
    let report: AbsenceReport = serde_json::from_str(report_json)
        .map_err(|error| js_error(format!("report_json must be an AbsenceReport: {error}")))?;
    let claims = claims_from_bundle(&bundle).map_err(js_error)?;
    let scans = scan_bundle(&claims, &bundle);
    let response: Value = match serde_json::from_str(api_response_json) {
        Ok(value) => value,
        Err(error) => json!({"error": format!("the response is not valid JSON: {error}")}),
    };
    let (repair_reply, run_meta) = absence_repair_parts(&response);

    let merged = merge_absence_round(
        report,
        round,
        repair_reply,
        &run_meta,
        &bundle,
        &claims,
        &scans,
        absence_options(max_occurrences),
    );
    Ok(render_absence_json(&merged))
}

/// Replay a saved absence run and its saved repair documents.
///
/// `repairs_json` is a JSON array of `repair-<n>.json` documents, in round
/// order (round 1 is `response.json`).
#[wasm_bindgen]
pub fn absence_replay_run(
    bundle_json: &str,
    response_json: &str,
    repairs_json: &str,
    max_occurrences: u32,
) -> Result<String, JsError> {
    let bundle = parse_bundle(bundle_json)?;
    let response: Value = serde_json::from_str(response_json)
        .map_err(|error| js_error(format!("response_json must be JSON: {error}")))?;
    let repairs: Vec<Value> = serde_json::from_str(repairs_json).map_err(|error| {
        js_error(format!(
            "repairs_json must be a JSON array of repair documents: {error}"
        ))
    })?;

    let report = replay_absence_run(
        &bundle,
        &response,
        &repairs,
        absence_options(max_occurrences).max_occurrences,
    )
    .map_err(js_error)?;
    Ok(render_absence_json(&report))
}

/// Markdown rendering of an absence report JSON.
#[wasm_bindgen]
pub fn absence_render_markdown(report_json: &str) -> Result<String, JsError> {
    let report: AbsenceReport = serde_json::from_str(report_json)
        .map_err(|error| js_error(format!("report_json must be an AbsenceReport: {error}")))?;
    Ok(render_absence_markdown(&report))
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

    Ok(render::render_json(&report_from_response(
        &bundle, &response,
    )))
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
        return Report::failed(
            bundle,
            &run_meta,
            format!("the API returned an error: {error}"),
        );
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

fn absence_options(max_occurrences: u32) -> AbsenceOptions {
    AbsenceOptions {
        max_occurrences: usize::try_from(max_occurrences).unwrap_or(usize::MAX),
    }
}

fn absence_report_from_response(
    bundle: &Bundle,
    claims: &[AbsenceClaim],
    scans: &[ClaimScan],
    response_json: &str,
    options: AbsenceOptions,
) -> AbsenceReport {
    let response: Value = match serde_json::from_str(response_json) {
        Ok(value) => value,
        Err(error) => {
            let run_meta = RunMeta {
                call_error: Some(format!("the response is not valid JSON: {error}")),
                ..RunMeta::default()
            };
            return AbsenceReport::failed(
                bundle,
                claims,
                scans,
                &run_meta,
                "could not read the API response",
                options,
            );
        }
    };

    let meta = response.get("meta").filter(|value| value.is_object());
    let model = extract_model(&response, meta);
    let usage = response
        .get("usage")
        .cloned()
        .or_else(|| meta.and_then(|meta| meta.get("usage")).cloned());

    if let Some(error) = response.get("error").and_then(error_message) {
        let run_meta = RunMeta {
            model,
            finish_reason: None,
            usage,
            call_error: None,
        };
        return AbsenceReport::failed(
            bundle,
            claims,
            scans,
            &run_meta,
            format!("Savant call failed: {error}"),
            options,
        );
    }

    let run_meta = RunMeta {
        model,
        finish_reason: extract_finish_reason(&response, meta),
        usage,
        call_error: None,
    };

    let Some(content) = extract_content(&response) else {
        return AbsenceReport::failed(
            bundle,
            claims,
            scans,
            &run_meta,
            "the API response had no message content",
            options,
        );
    };

    match parse_absence_reply(&content) {
        Ok(reply) => verify_absence(bundle, claims, scans, &reply, &run_meta, options),
        Err(error) => AbsenceReport::failed(
            bundle,
            claims,
            scans,
            &run_meta,
            format!("could not parse the model reply: {error}"),
            options,
        ),
    }
}

fn absence_repair_parts(response: &Value) -> (Result<AbsenceReply, String>, RunMeta) {
    let meta = response.get("meta").filter(|value| value.is_object());
    let run_meta = RunMeta {
        model: extract_model(response, meta),
        finish_reason: extract_finish_reason(response, meta),
        usage: response
            .get("usage")
            .cloned()
            .or_else(|| meta.and_then(|meta| meta.get("usage")).cloned()),
        call_error: None,
    };

    if let Some(error) = response.get("error").and_then(error_message) {
        return (Err(error), run_meta);
    }

    match core_replay::completion_fields(response) {
        Ok((content, _finish_reason)) => {
            let parsed = parse_absence_reply(&content)
                .map_err(|error| format!("could not parse Savant reply: {error}"));
            (parsed, run_meta)
        }
        Err(error) => (Err(error), run_meta),
    }
}

/// The API error can be a string or an OpenAI-style `{"message": ...}` object.
fn error_message(error: &Value) -> Option<String> {
    error.as_str().map(str::to_owned).or_else(|| {
        error
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_owned)
    })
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
        .or_else(|| {
            meta.and_then(|meta| meta.get("model"))
                .and_then(Value::as_str)
        })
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

        let output = prepare(
            "transcript",
            &inputs,
            "abcdef123456",
            1_000_000.0,
            false,
            10,
        )
        .expect("prepare should succeed");
        serde_json::from_str(&output).expect("prepare output is JSON")
    }

    fn saved_response(content: Value, finish_reason: &str) -> Value {
        json!({
            "model": "subq-savant-1.4",
            "choices": [{
                "message": {"role": "assistant", "content": content.to_string()},
                "finish_reason": finish_reason
            }],
            "meta": {"model": "subq-savant-1.4", "finish_reason": finish_reason}
        })
    }

    fn not_run_item() -> Value {
        json!({
            "id": "C1",
            "subject": "Agent says all tests pass",
            "source": {"file": "F1", "line_start": 2, "line_end": 2, "quote": "All 48 tests pass"},
            "verdict": "NOT_RUN",
            "evidence": [{"file": "F2", "line_start": 1, "line_end": 1, "quote": "test result: FAILED. 46 passed; 2 failed"}],
            "explanation": "Unsettled."
        })
    }

    fn verified_item() -> Value {
        json!({
            "id": "C1",
            "subject": "Agent says all tests pass",
            "source": {"file": "F1", "line_start": 2, "line_end": 2, "quote": "All 48 tests pass"},
            "verdict": "VERIFIED",
            "evidence": [{"file": "F2", "line_start": 1, "line_end": 1, "quote": "test result: FAILED. 46 passed; 2 failed"}],
            "explanation": "Checked again."
        })
    }

    fn absence_inputs(claims: &str, evidence: &str) -> String {
        json!([
            {"role": "claims", "path": "claims.md", "text": claims},
            {"role": "evidence", "path": "e/daemon.conf", "text": evidence}
        ])
        .to_string()
    }

    fn absence_bundle(claims: &str, evidence: &str) -> Value {
        let output = absence_prepare(
            &absence_inputs(claims, evidence),
            "nonce",
            1_000_000.0,
            false,
            300,
        )
        .expect("absence prepare should succeed");
        serde_json::from_str(&output).expect("absence prepare output is JSON")
    }

    fn absence_response(reply: Value) -> Value {
        json!({
            "model": "subq-savant-1.4",
            "choices": [{
                "message": {"role": "assistant", "content": reply.to_string()},
                "finish_reason": "stop"
            }],
            "meta": {"model": "subq-savant-1.4", "finish_reason": "stop"}
        })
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

    #[test]
    fn replay_run_applies_saved_repairs() {
        let bundle_json = prepared()["bundle"].to_string();
        let round_one = saved_response(json!({"items": [not_run_item()]}), "stop");
        let repair = json!({
            "round": 2,
            "messages_tail": [],
            "response": saved_response(json!({"items": [verified_item()]}), "stop"),
            "meta": {"model": "subq-savant-1.4", "finish_reason": "stop"}
        });

        let report_json = replay_run(
            &bundle_json,
            &round_one.to_string(),
            &json!([repair]).to_string(),
        )
        .expect("replay_run should succeed");
        let report: Value = serde_json::from_str(&report_json).expect("report is JSON");

        assert_eq!(report["items"][0]["final_verdict"], "VERIFIED");
        assert_eq!(report["items"][0]["round"], 2);
        assert_eq!(report["totals"]["repaired"], 1);
        assert_eq!(report["rounds"][0]["round"], 2);
    }

    #[test]
    fn repair_request_returns_messages_or_null() {
        let prepared = prepared();
        let bundle_json = prepared["bundle"].to_string();
        let prior = prepared["messages"].to_string();

        let unsettled_json = finish(
            &bundle_json,
            &saved_response(json!({"items": [not_run_item()]}), "stop").to_string(),
        )
        .expect("finish should succeed");
        let request_json =
            repair_request(&bundle_json, &prior, "{\"items\":[]}", &unsettled_json, 10)
                .expect("repair_request should succeed");
        let request: Value = serde_json::from_str(&request_json).expect("request is JSON");
        let messages = request["messages"].as_array().expect("messages array");
        assert!(messages.len() > 2);
        assert!(messages.last().expect("last message")["content"]
            .as_str()
            .unwrap_or("")
            .contains("Repair these"));

        let settled_json = finish(
            &bundle_json,
            &saved_response(json!({"items": [verified_item()]}), "stop").to_string(),
        )
        .expect("finish should succeed");
        let none_json = repair_request(&bundle_json, &prior, "{}", &settled_json, 10)
            .expect("repair_request should succeed");
        let none: Value = serde_json::from_str(&none_json).expect("request is JSON");
        assert!(none["messages"].is_null());
    }

    #[test]
    fn merge_repair_never_throws_for_a_bad_reply() {
        let bundle_json = prepared()["bundle"].to_string();
        let report_json = finish(
            &bundle_json,
            &saved_response(json!({"items": [not_run_item()]}), "stop").to_string(),
        )
        .expect("finish should succeed");

        let merged_json = merge_repair(&bundle_json, &report_json, 2, r#"{"error":"boom"}"#)
            .expect("merge_repair returns a report");
        let merged: Value = serde_json::from_str(&merged_json).expect("report is JSON");
        assert_eq!(merged["items"][0]["final_verdict"], "NOT_RUN");
        assert!(merged["rounds"][0]["error"]
            .as_str()
            .unwrap_or("")
            .contains("boom"));

        let repaired_json = merge_repair(
            &bundle_json,
            &report_json,
            2,
            &saved_response(json!({"items": [verified_item()]}), "stop").to_string(),
        )
        .expect("merge_repair returns a report");
        let repaired: Value = serde_json::from_str(&repaired_json).expect("report is JSON");
        assert_eq!(repaired["items"][0]["final_verdict"], "VERIFIED");
        assert_eq!(repaired["totals"]["repaired"], 1);
    }

    #[test]
    fn absence_prepare_returns_claims_and_scans() {
        let prepared = absence_bundle(
            "## A1 Nothing binds the daemon\nterms: daemon\n",
            "the daemon binds 0.0.0.0\nnothing else\n",
        );

        assert_eq!(prepared["claims"][0]["id"], "A1");
        assert_eq!(prepared["scans"][0]["occurrences"][0]["line"], 1);
        assert_eq!(prepared["claims_errors"], json!([]));
        assert!(prepared["messages"]
            .as_array()
            .is_some_and(|messages| !messages.is_empty()));
    }

    #[test]
    fn absence_prepare_reports_claims_errors_instead_of_throwing() {
        let output = absence_prepare(
            &absence_inputs("## A1 no terms line\n", "nothing"),
            "nonce",
            1_000_000.0,
            false,
            300,
        )
        .expect("claims errors are returned as a value");
        let prepared: Value = serde_json::from_str(&output).expect("JSON");

        assert!(!prepared["claims_errors"]
            .as_array()
            .expect("claims_errors is an array")
            .is_empty());
        assert!(prepared["messages"]
            .as_array()
            .is_some_and(Vec::is_empty));
    }

    #[test]
    fn absence_prepare_reports_two_claims_files_as_a_claims_error() {
        let inputs = json!([
            {"role": "claims", "path": "a.md", "text": "## A1 one\nterms: abc\n"},
            {"role": "claims", "path": "b.md", "text": "## B1 two\nterms: def\n"},
            {"role": "evidence", "path": "e.log", "text": "abc def"}
        ])
        .to_string();

        let output = absence_prepare(&inputs, "nonce", 1_000_000.0, false, 300)
            .expect("a claims error is a value, not a throw");
        let prepared: Value = serde_json::from_str(&output).expect("JSON");
        let errors = prepared["claims_errors"].as_array().expect("array");

        assert_eq!(errors.len(), 1);
        assert!(errors[0]["message"]
            .as_str()
            .unwrap_or("")
            .contains("exactly one"));
    }

    #[test]
    fn absence_finish_marks_an_uncovered_occurrence_not_run() {
        let prepared = absence_bundle(
            "## A1 Nothing binds the daemon\nterms: daemon\n",
            "the daemon binds here\n",
        );
        let bundle_json = prepared["bundle"].to_string();
        let reply = json!({"claims": [{"id": "A1", "mentions": [], "searched_for": "", "explanation": ""}]});

        let report_json = absence_finish(&bundle_json, &absence_response(reply).to_string(), 300)
            .expect("finish should succeed");
        let report: Value = serde_json::from_str(&report_json).expect("JSON");

        assert_eq!(report["claims"][0]["verdict"], "NOT_RUN");
        assert_eq!(report["claims"][0]["unaccounted"], 1);
    }

    #[test]
    fn absence_finish_proves_absence_when_every_occurrence_is_covered() {
        let prepared = absence_bundle(
            "## A1 Nothing binds the daemon\nterms: daemon\n",
            "the daemon is local only\n",
        );
        let bundle_json = prepared["bundle"].to_string();
        let reply = json!({
            "claims": [{
                "id": "A1",
                "mentions": [{
                    "file": "F2",
                    "line_start": 1,
                    "line_end": 1,
                    "quote": "the daemon is local only",
                    "stance": "unrelated",
                    "note": ""
                }],
                "searched_for": "",
                "explanation": ""
            }]
        });

        let report_json = absence_finish(&bundle_json, &absence_response(reply).to_string(), 300)
            .expect("finish should succeed");
        let report: Value = serde_json::from_str(&report_json).expect("JSON");

        assert_eq!(report["claims"][0]["verdict"], "PROVEN_ABSENT");
        assert_eq!(report["claims"][0]["accounted"], 1);
    }

    #[test]
    fn absence_replay_run_reads_the_saved_documents() {
        let prepared = absence_bundle(
            "## A1 Nothing binds the daemon\nterms: daemon\n",
            "the daemon binds here\n",
        );
        let bundle_json = prepared["bundle"].to_string();
        let reply = json!({"claims": [{"id": "A1", "mentions": [], "searched_for": "", "explanation": ""}]});
        let response = absence_response(reply);

        let report_json =
            absence_replay_run(&bundle_json, &response.to_string(), "[]", 300).expect("replay");
        let report: Value = serde_json::from_str(&report_json).expect("JSON");

        assert_eq!(report["claims"][0]["verdict"], "NOT_RUN");
        assert!(absence_render_markdown(&report_json)
            .expect("markdown")
            .contains("What this proves"));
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
            <option value="absence">absence</option>
          </select>
        </div>
        <p id="mode-help" class="help" aria-live="polite"></p>
      </section>

      <section class="panel" aria-labelledby="files-heading">
        <h2 id="files-heading">2. Add files</h2>

        <fieldset class="file-group">
          <legend>Claims files</legend>
          <p id="claims-help" class="help">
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

          <div id="absence-claims-panel" class="absence-claims" hidden>
            <p class="help">
              Absence claims are Markdown: a heading per claim, then a <code>terms:</code> line.
              Terms are literal text, separated by <code>|</code>.
            </p>
            <pre class="example">## A1 No document still calls ADR-0022 proposed
terms: ADR-0022 | Neo4j pivot

## A2 Nothing binds the daemon to 0.0.0.0 in production
terms: 0.0.0.0 | bind address | listen address</pre>
            <div class="field">
              <label for="claims-text">…or paste claims text (used as <code>claims.md</code>)</label>
              <textarea id="claims-text" rows="6" spellcheck="false"></textarea>
            </div>
            <p class="help">
              Absence mode accepts exactly one claims file. If you paste text and also load a
              claims file, remove one.
            </p>
          </div>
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
          deliberately pessimistic: <code>ceil(chars / 2)</code>.
        </p>
        <div class="field checkbox">
          <input id="allow-truncate" type="checkbox" />
          <label for="allow-truncate">
            Allow truncation of the largest evidence files if over budget (every cut is
            recorded in the report)
          </label>
        </div>
        <div id="absence-preview" class="absence-preview" aria-live="polite" hidden></div>
      </section>

      <section class="panel" aria-labelledby="run-heading">
        <h2 id="run-heading">5. Run</h2>
        <div id="absence-run-options" class="field" hidden>
          <label for="max-occurrences">Max occurrences per claim</label>
          <input id="max-occurrences" type="number" min="1" step="1" value="300" />
          <p class="help">
            A claim whose terms occur on more lines than this is NOT RUN. Use narrower terms,
            or raise this cap.
          </p>
        </div>
        <div class="field">
          <label for="repair-rounds">Repair rounds</label>
          <input id="repair-rounds" type="number" min="0" max="3" step="1" value="1" />
          <p class="help">
            NOT RUN items go back to Savant with the reasons; answers are re-checked by the
            same rules.
          </p>
        </div>
        <div class="buttons">
          <button id="run" type="button">Audit with Savant</button>
          <button id="cancel" type="button" disabled>Cancel</button>
        </div>
        <p id="run-reason" class="run-reason" role="status"></p>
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
            <option value="transcript">transcript: 43k-line agent session vs git, PR and CI records (870k tokens)</option>
            <option value="story">story: Definition of Done vs PR, review, CI and bench records</option>
            <option value="drift">drift: ripgrep docs vs ripgrep code (510k tokens)</option>
            <option value="drift-max">drift-max: ripgrep docs vs ripgrep + its regex engine (2.2M tokens)</option>
            <option value="absence">absence: ripgrep 14.1.1, negative claims over the whole record</option>
          </select>
        </div>
        <p class="help">
          Replays the committed bundle, response and repair rounds through the same verifier,
          with no API call.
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
  replay_run,
  repair_request,
  merge_repair,
  render_markdown,
  exit_code,
  version,
  absence_prepare,
  absence_finish,
  absence_repair_messages,
  absence_merge_round,
  absence_replay_run,
  absence_render_markdown,
} from "./pkg/savant_verify_web.js";

const API_URL = "https://api.subq.ai/v1/chat/completions";
const MODEL = "subq-savant-1.4";
const MAX_INPUT_TOKENS = 3_600_000;
const MAX_ITEMS = 60;
const MAX_FILE_BYTES = 4 * 1024 * 1024;
const DEFAULT_MAX_OCCURRENCES = 300;

// Lists are capped so a hostile or huge report never freezes the tab. Every
// cap says how many were left out; the JSON download has them all.
const QUOTE_CAP = 50;
const UNRELATED_CAP = 100;
const UNACCOUNTED_CAP = 50;
const REASON_CAP = 100;

const MODE_HELP = {
  transcript: "Claims: the agent session transcript. Evidence: git log, PR records, CI logs.",
  drift: "Claims: design docs, ADRs, README. Evidence: the repository's source code.",
  story:
    "Claims: Definition of Done rungs and agents' status notes. Evidence: PR diffs, review comments, CI logs.",
  absence:
    "Claims: one claims file (or pasted claims text). Evidence: the whole record to prove the claims absent from.",
};

const GENERIC_CLAIMS_HELP =
  "The things to audit: the agent transcript, design docs and ADRs, or the Definition of Done and agents' status notes.";

const ABSENCE_CLAIMS_HELP =
  "One claims file (or pasted claims text): the negative claims to prove, each with the terms that would appear if it were false.";

const DEMO_BASE = {
  transcript: "./demo/transcript",
  story: "./demo/story",
  drift: "./demo/drift",
  "drift-max": "./demo/drift-max",
  absence: "./demo/absence/run",
};

const $ = (id) => document.getElementById(id);

const ui = {
  version: $("version"),
  mode: $("mode"),
  modeHelp: $("mode-help"),
  claimsHelp: $("claims-help"),
  claimsFiles: $("claims-files"),
  claimsFolder: $("claims-folder"),
  claimsText: $("claims-text"),
  absenceClaimsPanel: $("absence-claims-panel"),
  evidenceFiles: $("evidence-files"),
  evidenceFolder: $("evidence-folder"),
  claimsCount: $("claims-count"),
  evidenceCount: $("evidence-count"),
  claimsSkipped: $("claims-skipped"),
  evidenceSkipped: $("evidence-skipped"),
  apiKey: $("api-key"),
  estimate: $("estimate"),
  allowTruncate: $("allow-truncate"),
  absencePreview: $("absence-preview"),
  absenceRunOptions: $("absence-run-options"),
  maxOccurrences: $("max-occurrences"),
  repairRounds: $("repair-rounds"),
  run: $("run"),
  cancel: $("cancel"),
  runReason: $("run-reason"),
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
  claimsBlocked: false,
  // [{id, path}] from the bundle of the current run or demo, for path:line.
  fileIndex: [],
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

// Bound the work before `visible` walks a string: a model can return a
// multi-megabyte quote, and only its head is ever shown.
function head(input, maxCodeUnits) {
  if (typeof input !== "string") return "";
  if (input.length <= maxCodeUnits) return input;
  let cut = input.slice(0, maxCodeUnits);
  const last = cut.charCodeAt(cut.length - 1);
  if (last >= 0xd800 && last <= 0xdbff) cut = cut.slice(0, -1);
  return cut;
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

function errorReason(error) {
  if (!error) return "unknown error";
  if (typeof error === "string") return error;
  return error.message || String(error);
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

function repairRoundsValue() {
  const number = Math.trunc(Number(ui.repairRounds.value));
  if (!Number.isFinite(number)) return 1;
  return Math.max(0, Math.min(3, number));
}

function maxOccurrencesValue() {
  const number = Math.trunc(Number(ui.maxOccurrences.value));
  if (!Number.isFinite(number) || number < 1) return DEFAULT_MAX_OCCURRENCES;
  return Math.min(number, 1_000_000);
}

function completionContent(completion) {
  const choice = completion && completion.choices && completion.choices[0];
  const message = choice && choice.message;
  return message && typeof message.content === "string" ? message.content : "";
}

function historyLine(entry) {
  const original = entry.original_verdict || "(missing)";
  let text = `round ${entry.round}: Savant said ${original}`;
  if (
    entry.final_verdict === "NOT_RUN" &&
    String(original).trim().toUpperCase() !== "NOT_RUN"
  ) {
    text += "; citation failed";
  }
  if (entry.final_verdict !== "NOT_RUN") text += `; final ${entry.final_verdict}`;
  if ((entry.downgrade_reasons || []).length > 0) {
    text += `: ${entry.downgrade_reasons.join("; ")}`;
  }
  return visible(text, 400);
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
  const claims = [...state.claims];
  if (state.mode === "absence") {
    const pasted = ui.claimsText.value;
    if (pasted.trim() !== "") claims.push({ path: "claims.md", text: pasted });
  }
  return JSON.stringify([
    ...claims.map((file) => ({ role: "claims", path: file.path, text: file.text })),
    ...state.evidence.map((file) => ({ role: "evidence", path: file.path, text: file.text })),
  ]);
}

// ---------------------------------------------------------------------------
// Budget estimate and the live absence check

function refreshEstimate() {
  if (estimateTimer) clearTimeout(estimateTimer);
  estimateTimer = setTimeout(computeEstimate, 200);
}

function computeEstimate() {
  if (!coreReady) return;
  if (state.mode === "absence") {
    computeAbsencePreview();
    return;
  }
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
    ui.estimate.textContent = `Cannot prepare this run: ${errorReason(error)}`;
  }
}

function computeAbsencePreview() {
  const box = ui.absencePreview;
  box.textContent = "";
  if (state.claims.length === 0 && ui.claimsText.value.trim() === "") {
    box.append(
      el(
        "p",
        "help",
        "Add one claims file or paste claims text to see the claims check. No API key is needed."
      )
    );
    setClaimsBlocked(false, "");
    return;
  }

  const maxOccurrences = maxOccurrencesValue();
  let prepared;
  let budgetError = "";
  try {
    prepared = JSON.parse(
      absence_prepare(
        inputsJson(),
        ensureNonce(),
        MAX_INPUT_TOKENS,
        ui.allowTruncate.checked,
        maxOccurrences
      )
    );
  } catch (error) {
    // Over budget: the claims check is still worth showing, so retry without
    // a budget and keep the budget problem beside it.
    try {
      prepared = JSON.parse(
        absence_prepare(inputsJson(), ensureNonce(), Number.MAX_SAFE_INTEGER, false, maxOccurrences)
      );
    } catch (secondError) {
      box.append(el("p", "warning", `Cannot check these claims: ${visible(errorReason(secondError), 300)}`));
      setClaimsBlocked(true, "Fix the problem above before running.");
      return;
    }
    budgetError = errorReason(error);
  }
  renderAbsencePreview(prepared, maxOccurrences, budgetError);
}

function renderAbsencePreview(prepared, maxOccurrences, budgetError) {
  const box = ui.absencePreview;
  box.textContent = "";
  const frag = document.createDocumentFragment();
  const errors = Array.isArray(prepared.claims_errors) ? prepared.claims_errors : [];

  frag.append(
    el(
      "p",
      "estimate",
      `Estimated input: ${formatNumber(prepared.estimated_tokens)} tokens of ${formatNumber(
        MAX_INPUT_TOKENS
      )}.`
    )
  );

  if (budgetError) {
    frag.append(
      el(
        "p",
        "warning",
        `Over the input budget: ${visible(budgetError, 300)} Check "Allow truncation" or load fewer or smaller files.`
      )
    );
  }

  const truncations = (prepared.bundle && prepared.bundle.truncations) || [];
  if (truncations.length > 0) {
    frag.append(
      el(
        "p",
        "warning",
        `${truncations.length} evidence file(s) would be truncated. Every claim would be NOT RUN, because an absence proof needs the whole record.`
      )
    );
  }

  if (errors.length > 0) {
    frag.append(
      el(
        "p",
        "claims-errors-title",
        errors.length === 1 ? "1 claims error" : `${errors.length} claims errors`
      )
    );
    const list = el("ul", "claims-errors");
    for (const error of errors) {
      const line = safeLine(error.line);
      const prefix = line > 0 ? `line ${line}: ` : "";
      list.append(el("li", null, `${prefix}${visible(error.message, 400)}`));
    }
    frag.append(list);
  }

  const claims = Array.isArray(prepared.claims) ? prepared.claims : [];
  const scans = Array.isArray(prepared.scans) ? prepared.scans : [];
  const bundleFiles = (prepared.bundle && prepared.bundle.files) || [];
  const pathById = new Map(bundleFiles.map((file) => [file.id, file.path]));

  if (errors.length === 0 && claims.length > 0) {
    if (state.evidence.length === 0) {
      frag.append(
        el(
          "p",
          "warning",
          "No evidence files loaded. With none, every claim would be PROVEN ABSENT on the weakest grounds."
        )
      );
    }
    for (const claim of claims) {
      frag.append(renderAbsencePreviewClaim(claim, scans, pathById, maxOccurrences));
    }
  }

  box.append(frag);

  if (errors.length > 0) {
    setClaimsBlocked(
      true,
      `Fix the ${errors.length === 1 ? "claims error" : `${errors.length} claims errors`} above before running.`
    );
  } else if (budgetError && !ui.allowTruncate.checked) {
    setClaimsBlocked(true, "Over the input budget: allow truncation or load fewer files.");
  } else {
    setClaimsBlocked(false, "");
  }
}

function renderAbsencePreviewClaim(claim, scans, pathById, maxOccurrences) {
  const wrap = el("div", "absence-preview-claim");

  const heading = el("p", "claim-heading");
  heading.append(el("span", "claim-id", visible(claim.id, 80)));
  heading.append(document.createTextNode(` ${visible(claim.statement, 300)}`));
  wrap.append(heading);

  const terms = el("p", "terms");
  terms.append(el("strong", null, "Terms: "));
  (claim.terms || []).forEach((term, index) => {
    if (index > 0) terms.append(document.createTextNode(", "));
    terms.append(el("code", null, visible(term, 80)));
  });
  wrap.append(terms);

  const scan = scans.find((entry) => entry.claim_id === claim.id);
  const occurrences = scan && Array.isArray(scan.occurrences) ? scan.occurrences : [];
  const perFile = new Map();
  for (const occurrence of occurrences) {
    perFile.set(occurrence.file, (perFile.get(occurrence.file) || 0) + 1);
  }
  const entries = [...perFile.entries()].sort(
    (left, right) => right[1] - left[1] || left[0].localeCompare(right[0])
  );

  wrap.append(
    el(
      "p",
      "occurrence-count",
      `${occurrences.length} ${occurrences.length === 1 ? "occurrence" : "occurrences"} in ${
        entries.length
      } ${entries.length === 1 ? "file" : "files"}.`
    )
  );

  if (entries.length > 0) {
    const list = el("ul", "file-counts");
    for (const [id, count] of entries.slice(0, 10)) {
      list.append(el("li", null, `${visible(pathById.get(id) || id, 160)}: ${count}`));
    }
    if (entries.length > 10) {
      list.append(el("li", "more", `… and ${entries.length - 10} more files`));
    }
    wrap.append(list);
  }

  if (occurrences.length === 0) {
    wrap.append(
      el(
        "p",
        "warning",
        "its terms appear nowhere in the evidence. If Savant finds no paraphrase either, it will be PROVEN ABSENT on the weakest grounds. Consider adding terms."
      )
    );
  }
  if (occurrences.length > maxOccurrences) {
    wrap.append(
      el(
        "p",
        "warning",
        `${occurrences.length} occurrences, more than the cap of ${maxOccurrences}. It will be NOT RUN. Use narrower terms.`
      )
    );
  }
  return wrap;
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

async function streamCompletion(messages, signal, label = "") {
  const startedAt = Date.now();
  let answer = "";
  let reasoningChars = 0;
  let finishReason = null;
  let usage = null;

  const tick = () => {
    const seconds = Math.round((Date.now() - startedAt) / 1000);
    const prefix = label ? `${label}: ` : "";
    setProgress(
      `${prefix}Streaming… ${seconds}s elapsed · ${reasoningChars} reasoning chars · ${answer.length} answer chars`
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
      body: JSON.stringify({
        model: MODEL,
        messages,
        stream: true,
        prompt_cache_key: state.nonce,
      }),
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
    return { error: errorReason(error) };
  } finally {
    clearInterval(timer);
  }
}

function updateRunButton() {
  ui.run.disabled = state.running || state.claimsBlocked;
  ui.cancel.disabled = !state.running;
}

function setRunning(running) {
  state.running = running;
  updateRunButton();
}

function setClaimsBlocked(blocked, reason) {
  state.claimsBlocked = blocked;
  ui.runReason.textContent = reason || "";
  updateRunButton();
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

  const isAbsence = state.mode === "absence";
  const hasClaims =
    state.claims.length > 0 || (isAbsence && ui.claimsText.value.trim() !== "");
  if (!hasClaims) {
    setProgress(isAbsence ? "Add one claims file or paste claims text." : "Add at least one claims file.");
    return;
  }
  if (state.evidence.length === 0) {
    setProgress("Add at least one evidence file.");
    return;
  }

  const maxOccurrences = maxOccurrencesValue();
  let prepared;
  try {
    prepared = isAbsence
      ? JSON.parse(
          absence_prepare(
            inputsJson(),
            ensureNonce(),
            MAX_INPUT_TOKENS,
            ui.allowTruncate.checked,
            maxOccurrences
          )
        )
      : JSON.parse(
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
    setProgress(`Cannot prepare this run: ${errorReason(error)}`);
    return;
  }

  if (isAbsence && (prepared.claims_errors || []).length > 0) {
    setProgress("Fix the claims errors first.");
    computeAbsencePreview();
    return;
  }

  state.fileIndex = (prepared.bundle && prepared.bundle.files) || [];
  const bundleJson = JSON.stringify(prepared.bundle);
  const kind = isAbsence ? "absence" : "audit";
  state.controller = new AbortController();
  setRunning(true);
  setProgress("Calling Savant…");

  let messages = prepared.messages;
  let priorReplyContent = "";
  let reportJson = "";
  let cancelled = false;
  let endedEarly = false;

  const finishReport = (apiResponse) =>
    isAbsence
      ? absence_finish(bundleJson, JSON.stringify(apiResponse), maxOccurrences)
      : finish(bundleJson, JSON.stringify(apiResponse));

  const repairMessages = (prior, report) =>
    isAbsence
      ? absence_repair_messages(bundleJson, JSON.stringify(prior), priorReplyContent, report)
      : repair_request(bundleJson, JSON.stringify(prior), priorReplyContent, report, MAX_ITEMS);

  const mergeRound = (report, round, apiResponse) =>
    isAbsence
      ? absence_merge_round(
          bundleJson,
          report,
          round,
          JSON.stringify(apiResponse),
          maxOccurrences
        )
      : merge_repair(bundleJson, report, round, JSON.stringify(apiResponse));

  try {
    const outcome = await streamCompletion(messages, state.controller.signal);
    if (outcome === null) {
      cancelled = true;
    } else {
      const apiResponse = outcome.error ? { error: outcome.error } : outcome.completion;
      try {
        reportJson = finishReport(apiResponse);
      } catch (error) {
        setProgress(`Could not build the report: ${errorReason(error)}`);
        endedEarly = true;
      }

      if (reportJson) {
        showReport(reportJson, kind);
        if (outcome.error) {
          setProgress(`The call failed: ${outcome.error}`);
          endedEarly = true;
        } else {
          priorReplyContent = completionContent(outcome.completion);
          const rounds = repairRoundsValue();
          for (let offset = 0; offset < rounds; offset += 1) {
            const round = offset + 2;
            let request;
            try {
              request = JSON.parse(repairMessages(messages, reportJson));
            } catch (error) {
              setProgress(`Repair round ${round}: ${errorReason(error)}`);
              endedEarly = true;
              break;
            }
            if (!request.messages) break;

            messages = request.messages;
            setProgress(`Repair round ${round}: calling Savant…`);
            const repairOutcome = await streamCompletion(
              messages,
              state.controller.signal,
              `repair round ${round}`
            );
            if (repairOutcome === null) {
              cancelled = true;
              break;
            }

            const repairApiResponse = repairOutcome.error
              ? { error: repairOutcome.error }
              : repairOutcome.completion;
            try {
              reportJson = mergeRound(reportJson, round, repairApiResponse);
            } catch (error) {
              setProgress(`Repair round ${round}: ${errorReason(error)}`);
              endedEarly = true;
              break;
            }
            showReport(reportJson, kind);

            if (repairOutcome.error) {
              setProgress(`Repair round ${round} failed: ${repairOutcome.error}`);
              endedEarly = true;
              break;
            }
            priorReplyContent = completionContent(repairOutcome.completion);
          }
        }
      }
    }
  } finally {
    setRunning(false);
    state.controller = null;
  }

  if (cancelled) {
    setProgress("Cancelled. The latest report is kept.");
  } else if (!endedEarly && reportJson) {
    setProgress("Done.");
  }
  regenerateNonce();
  refreshEstimate();
}

// ---------------------------------------------------------------------------
// Report rendering (DOM APIs and textContent only)

function showReport(reportJson, kind = "audit") {
  let report;
  try {
    report = JSON.parse(reportJson);
  } catch (error) {
    setProgress(`The report was not valid JSON: ${errorReason(error)}`);
    return;
  }

  state.report = report;
  state.reportJson = reportJson;
  state.markdown = "";
  try {
    state.markdown =
      kind === "absence" ? absence_render_markdown(reportJson) : render_markdown(reportJson);
  } catch {
    state.markdown = "";
  }

  if (kind === "absence") {
    renderAbsenceSummary(report);
    renderAbsenceClaims(report);
    renderAbsenceNotes(report);
  } else {
    renderSummary(report, reportJson);
    renderGroups(report);
    renderNotes(report);
  }

  ui.downloadMd.disabled = state.markdown === "";
  ui.downloadJson.disabled = false;
  if (state.markdown) {
    ui.markdownOutput.textContent = state.markdown;
    ui.markdownDetails.hidden = false;
  } else if (kind === "absence") {
    ui.markdownOutput.textContent = "";
    ui.markdownDetails.hidden = true;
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
        `${totals.not_run || 0} not run · ${totals.downgraded || 0} downgraded · ` +
        `${totals.repaired || 0} repaired`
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

  if (item.round > 1 && item.final_verdict !== "NOT_RUN") {
    article.append(el("p", "repaired", `Repaired in round ${item.round}.`));
  }
  if ((item.history || []).length > 0) {
    article.append(
      el("p", "history", `History: ${item.history.map(historyLine).join(" | ")}`)
    );
  }
  if (item.final_verdict === "NOT_RUN" && item.missing_evidence) {
    article.append(
      el(
        "p",
        "missing-evidence",
        `To settle this, provide: ${visible(item.missing_evidence, 400)}`
      )
    );
  }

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

function renderRoundsTable(box, rounds) {
  if (!rounds || rounds.length === 0) return;
  box.append(el("h3", null, "Repair rounds"));
  const table = el("table", "rounds");
  const head = el("thead");
  const headRow = el("tr");
  for (const label of ["Round", "Asked", "Changed", "Error"]) {
    headRow.append(el("th", null, label));
  }
  head.append(headRow);
  table.append(head);

  const body = el("tbody");
  for (const round of rounds) {
    const row = el("tr");
    row.append(el("td", null, String(round.round ?? "")));
    row.append(el("td", null, String(round.asked ?? 0)));
    row.append(el("td", null, String(round.changed ?? 0)));
    row.append(el("td", null, round.error ? visible(round.error, 300) : ""));
    body.append(row);
  }
  table.append(body);
  box.append(table);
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

  renderRoundsTable(box, report.rounds || []);

  if (notes.coverage_notes) {
    box.append(el("h3", null, "Coverage notes"));
    box.append(el("p", null, visible(notes.coverage_notes, 400)));
  }

  if (box.hasChildNodes()) ui.notes.append(box);
}

// ---------------------------------------------------------------------------
// Absence report rendering
//
// The verdicts come from the core. This section only lays them out: every
// outside string goes through `visible`, long lists are capped, and long
// strings are cut with `head` before `visible` walks them.

function absenceSummaryLine(report) {
  const totals = report.totals || {};
  const parts = [`${totals.proven_absent || 0} proven absent`];
  if ((totals.found || 0) > 0) parts.push(`${totals.found} found`);
  parts.push(`${totals.contested || 0} contested`);
  parts.push(`${totals.not_run || 0} not run`);
  return `Absence: ${parts.join(" · ")} (${(report.claims || []).length} claims, ${
    report.evidence_files || 0
  } evidence files)`;
}

function renderAbsenceSummary(report) {
  ui.summary.textContent = "";
  const bar = el("div", "summary absence-summary");
  bar.append(el("p", "counts", absenceSummaryLine(report)));

  const complete = report.status === "COMPLETE";
  bar.append(
    el(
      "p",
      `status status-${complete ? "complete" : "incomplete"}`,
      `Run status: ${complete ? "COMPLETE" : "INCOMPLETE"}`
    )
  );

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

  const totals = report.totals || {};
  if ((totals.beyond_terms || 0) > 0) {
    bar.append(
      el(
        "p",
        "help",
        `${totals.beyond_terms} mention(s) were found beyond the search terms: a keyword search could not have found them.`
      )
    );
  }

  ui.summary.append(bar);
}

function renderAbsenceClaims(report) {
  ui.groups.textContent = "";
  const claims = Array.isArray(report.claims) ? report.claims : [];
  if (claims.length === 0) {
    ui.groups.append(el("p", "help", "No claims in this report."));
    return;
  }
  const frag = document.createDocumentFragment();
  claims.forEach((claim, index) => frag.append(renderAbsenceClaim(claim, index)));
  ui.groups.append(frag);
}

function absenceVerdictClass(verdict) {
  return String(verdict || "NOT_RUN")
    .toLowerCase()
    .replace(/_/g, "-");
}

function verdictChip(verdict) {
  const label = String(verdict || "NOT_RUN").replace(/_/g, " ");
  return el("span", `verdict-chip chip-${absenceVerdictClass(verdict)}`, label);
}

function pathFor(fileId) {
  if (!fileId) return "?";
  const entry = (state.fileIndex || []).find((file) => file.id === fileId);
  return visible(entry ? entry.path : fileId, 160);
}

function stanceOf(mention) {
  const raw =
    mention && typeof mention.stance === "string" ? mention.stance.trim().toLowerCase() : "";
  return raw === "asserts" || raw === "denies" || raw === "unrelated" ? raw : "";
}

function countPassingStance(claim, stance) {
  return (claim.mentions || []).filter(
    (mention) => mention.check && mention.check.ok && stanceOf(mention) === stance
  ).length;
}

// Mirrors the one-sentence reason of the text report (absence_render.rs).
function absenceSentence(claim) {
  const verdict = String(claim.verdict || "NOT_RUN");
  if (verdict === "NOT_RUN") return notRunSentence(claim);
  if (verdict === "FOUND") {
    const count = countPassingStance(claim, "asserts");
    return `${count} ${count === 1 ? "place asserts" : "places assert"} it.`;
  }
  if (verdict === "CONTESTED") {
    const asserts = countPassingStance(claim, "asserts");
    const denies = countPassingStance(claim, "denies");
    return `${asserts} ${asserts === 1 ? "place asserts" : "places assert"} it and ${denies} ${
      denies === 1 ? "denies" : "deny"
    } it.`;
  }
  if (claim.terms_never_appear) {
    return "its terms never appear; Savant found no paraphrase either. This is the weakest form of proof.";
  }
  const occurrences = Array.isArray(claim.occurrences) ? claim.occurrences : [];
  if (occurrences.length > 0) {
    const files = new Set(occurrences.map((occurrence) => occurrence.file));
    return `All ${occurrences.length} places its terms occur, in ${files.size} ${
      files.size === 1 ? "file" : "files"
    }, were read and accounted for. None asserts it.`;
  }
  return "No place its terms occur, and Savant found no mention that asserts it.";
}

function notRunSentence(claim) {
  const unaccounted = Array.isArray(claim.unaccounted_occurrences)
    ? claim.unaccounted_occurrences
    : [];
  if (unaccounted.length > 0) {
    const total = Array.isArray(claim.occurrences) ? claim.occurrences.length : 0;
    const shown = unaccounted.slice(0, 20);
    const labels = shown
      .map((item) => `${pathFor(item.file)}:${safeLine(item.line)}`)
      .join(", ");
    const omitted = unaccounted.length - shown.length;
    const places = total === 1 ? "place" : "places";
    const verb = safeLine(claim.unaccounted) === 1 ? "was" : "were";
    return `${safeLine(claim.unaccounted)} of ${total} ${places} where its terms occur ${verb} not accounted for: ${labels}${
      omitted > 0 ? ` and ${omitted} more; see report.json` : ""
    }.`;
  }
  const reasons = Array.isArray(claim.reasons) ? claim.reasons : [];
  if (reasons.length === 0) return "It could not be checked.";
  let text = visible(reasons[0], 300);
  if (reasons.length > 1) text += ` (${reasons.length - 1} more reasons; see report.json)`;
  return text;
}

function renderAbsenceClaim(claim, index) {
  const verdict = String(claim.verdict || "NOT_RUN");
  const card = el("article", `item absence-card verdict-${absenceVerdictClass(verdict)}`);

  const heading = el("h3", "absence-heading");
  heading.append(verdictChip(verdict));
  if (claim.id) {
    heading.append(el("span", "claim-id", ` [${visible(claim.id, 80)}]`));
  }
  heading.append(document.createTextNode(` ${visible(claim.statement, 300)}`));
  card.append(heading);

  card.append(el("p", "absence-sentence", absenceSentence(claim)));

  card.append(renderAccounting(claim, index));

  const terms = el("p", "terms");
  terms.append(el("strong", null, "Terms: "));
  (claim.terms || []).forEach((term, termIndex) => {
    if (termIndex > 0) terms.append(document.createTextNode(", "));
    terms.append(el("code", null, visible(term, 80)));
  });
  card.append(terms);

  card.append(renderStanceQuotes("Asserting quotes", claim, "asserts"));
  card.append(renderStanceQuotes("Denying quotes", claim, "denies"));
  card.append(renderBeyondTerms(claim));
  card.append(renderUnrelatedMentions(claim));
  card.append(renderUnaccountedPlaces(claim));

  if (claim.terms_never_appear) {
    card.append(
      el(
        "p",
        "warning weakest",
        "Its terms never appear; Savant found no paraphrase either. This is the weakest form of proof."
      )
    );
  }

  if (claim.searched_for) {
    card.append(
      el("p", "searched-for", `Also searched for: ${visible(head(claim.searched_for, 2000), 400)}`)
    );
  }
  if (claim.explanation) {
    card.append(
      el("p", "explanation", `Explanation: ${visible(head(claim.explanation, 2000), 400)}`)
    );
  }

  if (verdict === "NOT_RUN") card.append(renderNotRunReasons(claim));

  if (verdict === "PROVEN_ABSENT" || verdict === "CONTESTED") {
    card.append(el("p", "caveat", "Quotes are checked by code; stances are Savant's reading."));
  }
  return card;
}

function renderAccounting(claim, index) {
  const total = Array.isArray(claim.occurrences) ? claim.occurrences.length : 0;
  const accounted = Math.max(0, Math.min(safeLine(claim.accounted), total));
  const wrap = el("div", "accounting");
  const id = `accounting-${index}`;
  const label = el(
    "label",
    "accounting-label",
    `${accounted} of ${total} ${total === 1 ? "place" : "places"} accounted for`
  );
  label.setAttribute("for", id);
  const bar = el("progress");
  bar.id = id;
  bar.max = Math.max(total, 1);
  bar.value = accounted;
  bar.textContent = `${accounted} of ${total}`;
  wrap.append(label, bar);
  return wrap;
}

function renderMentionQuote(mention, extraClass = "") {
  const quote = el("blockquote", `absence-quote${extraClass ? ` ${extraClass}` : ""}`);
  const start = safeLine(mention.line_start);
  const end = safeLine(mention.line_end);
  const where = start === end ? `${pathFor(mention.file)}:${start}` : `${pathFor(mention.file)}:${start}-${end}`;
  quote.append(el("p", "where", where));

  if (mention.note) {
    quote.append(el("p", "mention-note", visible(head(mention.note, 2000), 300)));
  }
  if (mention.quote) {
    const pre = el("pre", "quote");
    pre.textContent = visible(head(mention.quote, 4000), 400, false);
    quote.append(pre);
  }

  const check = mention.check;
  if (check && !check.ok) {
    quote.append(el("p", "not-counted", "Not counted: the quote did not check out."));
    const list = el("ul", "check-reasons");
    for (const reason of check.reasons || []) {
      list.append(el("li", null, visible(reason, 300)));
    }
    quote.append(list);
  }
  return quote;
}

function renderStanceQuotes(title, claim, stance) {
  const mentions = (claim.mentions || []).filter((mention) => stanceOf(mention) === stance);
  if (mentions.length === 0) return document.createDocumentFragment();

  const section = el("section", "absence-quotes");
  section.append(el("h4", null, `${title} (${mentions.length})`));
  for (const mention of mentions.slice(0, QUOTE_CAP)) {
    section.append(renderMentionQuote(mention));
  }
  if (mentions.length > QUOTE_CAP) {
    section.append(
      el("p", "more", `… and ${mentions.length - QUOTE_CAP} more; download the JSON for all.`)
    );
  }
  return section;
}

function renderBeyondTerms(claim) {
  const mentions = (claim.mentions || []).filter(
    (mention) => mention.beyond_terms && mention.check && mention.check.ok
  );
  if (mentions.length === 0) return document.createDocumentFragment();

  const section = el("section", "absence-beyond");
  section.append(el("h4", null, `Found beyond the search terms (${mentions.length})`));
  section.append(el("p", "help", "These are what a keyword search cannot find."));
  for (const mention of mentions.slice(0, QUOTE_CAP)) {
    section.append(renderMentionQuote(mention, "beyond"));
  }
  if (mentions.length > QUOTE_CAP) {
    section.append(
      el("p", "more", `… and ${mentions.length - QUOTE_CAP} more; download the JSON for all.`)
    );
  }
  return section;
}

function renderUnrelatedMentions(claim) {
  const mentions = (claim.mentions || []).filter((mention) => stanceOf(mention) === "unrelated");
  if (mentions.length === 0) return document.createDocumentFragment();

  const details = el("details", "absence-unrelated");
  details.append(el("summary", null, `Unrelated mentions (${mentions.length})`));
  const frag = document.createDocumentFragment();
  for (const mention of mentions.slice(0, UNRELATED_CAP)) {
    frag.append(renderMentionQuote(mention));
  }
  if (mentions.length > UNRELATED_CAP) {
    frag.append(
      el(
        "p",
        "more",
        `… and ${mentions.length - UNRELATED_CAP} more; download the JSON for all.`
      )
    );
  }
  details.append(frag);
  return details;
}

function renderUnaccountedPlaces(claim) {
  const items = Array.isArray(claim.unaccounted_occurrences)
    ? claim.unaccounted_occurrences
    : [];
  if (items.length === 0) return document.createDocumentFragment();

  const section = el("section", "absence-unaccounted");
  section.append(el("h4", null, `Unaccounted places (${items.length})`));
  const list = el("ul");
  for (const item of items.slice(0, UNACCOUNTED_CAP)) {
    list.append(el("li", null, `${pathFor(item.file)}:${safeLine(item.line)}`));
  }
  if (items.length > UNACCOUNTED_CAP) {
    list.append(
      el("li", "more", `${items.length - UNACCOUNTED_CAP} more; download the JSON for all.`)
    );
  }
  section.append(list);
  return section;
}

function renderNotRunReasons(claim) {
  const reasons = Array.isArray(claim.reasons) ? claim.reasons : [];
  const box = el("section", "absence-reasons-box");
  box.append(el("h4", null, "Why it is NOT RUN"));
  if (reasons.length === 0) {
    box.append(el("p", null, "It could not be checked."));
    return box;
  }
  const list = el("ul", "absence-reasons");
  for (const reason of reasons.slice(0, REASON_CAP)) {
    list.append(el("li", null, visible(reason, 500)));
  }
  if (reasons.length > REASON_CAP) {
    list.append(
      el("li", "more", `… and ${reasons.length - REASON_CAP} more; download the JSON for all.`)
    );
  }
  box.append(list);
  return box;
}

function renderAbsenceNotes(report) {
  ui.notes.textContent = "";
  const box = el("div", "notes absence-notes");

  if (report.coverage_notes) {
    box.append(el("h3", null, "Coverage notes"));
    box.append(el("p", null, visible(head(report.coverage_notes, 4000), 400)));
  }

  const runNotes = Array.isArray(report.run_notes) ? report.run_notes : [];
  if (runNotes.length > 0) {
    box.append(el("h3", null, "Run notes"));
    const list = el("ul");
    for (const note of runNotes.slice(0, UNRELATED_CAP)) {
      list.append(el("li", null, visible(note, 400)));
    }
    if (runNotes.length > UNRELATED_CAP) {
      list.append(el("li", "more", `… and ${runNotes.length - UNRELATED_CAP} more.`));
    }
    box.append(list);
  }

  renderRoundsTable(box, report.rounds || []);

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

async function fetchOptionalText(url) {
  const response = await fetch(url, { cache: "no-cache" });
  if (response.status === 404) return null;
  if (!response.ok) throw new Error(`${url} returned HTTP ${response.status}`);
  return response.text();
}

async function loadDemo() {
  const name = ui.demo.value;
  if (!name) return;
  setProgress(`Loading the ${name} demo…`);
  try {
    const base = DEMO_BASE[name] || `./demo/${name}`;
    const [bundleText, responseText] = await Promise.all([
      fetchText(`${base}/bundle.json`),
      fetchText(`${base}/response.json`),
    ]);
    const repairs = [];
    // Round 1 is the original audit (response.json); saved repair rounds are
    // numbered from 2, as the CLI writes them. Review fix R7: starting at 1
    // hit a 404 and silently replayed without any repair round.
    for (let number = 2; ; number += 1) {
      const text = await fetchOptionalText(`${base}/repair-${number}.json`);
      if (text === null) break;
      repairs.push(JSON.parse(text));
    }

    if (name === "absence") {
      try {
        const bundle = JSON.parse(bundleText);
        state.fileIndex = Array.isArray(bundle.files) ? bundle.files : [];
      } catch {
        state.fileIndex = [];
      }
      let maxOccurrences = DEFAULT_MAX_OCCURRENCES;
      try {
        const saved = JSON.parse(responseText);
        const value = saved && saved.meta ? saved.meta.max_occurrences : undefined;
        if (Number.isFinite(Number(value)) && Number(value) >= 1) {
          maxOccurrences = Math.trunc(Number(value));
        }
      } catch {
        // The core reports a bad saved response; the default cap is fine.
      }
      showReport(
        absence_replay_run(bundleText, responseText, JSON.stringify(repairs), maxOccurrences),
        "absence"
      );
    } else {
      showReport(replay_run(bundleText, responseText, JSON.stringify(repairs)), "audit");
    }
    setProgress(`Demo "${name}" replayed. No API call was made.`);
  } catch (error) {
    setProgress(`Could not load the ${name} demo: ${errorReason(error)}`);
  }
}

// ---------------------------------------------------------------------------
// Wiring

function updateModeHelp() {
  ui.modeHelp.textContent = MODE_HELP[state.mode] || "";
}

function applyModeUi() {
  const isAbsence = state.mode === "absence";
  ui.absenceClaimsPanel.hidden = !isAbsence;
  ui.absencePreview.hidden = !isAbsence;
  ui.absenceRunOptions.hidden = !isAbsence;
  ui.estimate.hidden = isAbsence;
  ui.claimsHelp.textContent = isAbsence ? ABSENCE_CLAIMS_HELP : GENERIC_CLAIMS_HELP;
  ui.run.textContent = isAbsence ? "Prove absence with Savant" : "Audit with Savant";
  if (!isAbsence) {
    ui.absencePreview.textContent = "";
    setClaimsBlocked(false, "");
  }
  updateModeHelp();
}

function wireEvents() {
  ui.mode.addEventListener("change", () => {
    state.mode = ui.mode.value;
    applyModeUi();
    regenerateNonce();
    refreshEstimate();
  });

  ui.claimsFiles.addEventListener("change", () => importFiles("claims", ui.claimsFiles));
  ui.claimsFolder.addEventListener("change", () => importFiles("claims", ui.claimsFolder));
  ui.evidenceFiles.addEventListener("change", () => importFiles("evidence", ui.evidenceFiles));
  ui.evidenceFolder.addEventListener("change", () => importFiles("evidence", ui.evidenceFolder));
  ui.claimsText.addEventListener("input", refreshEstimate);

  ui.apiKey.addEventListener("input", () => {
    state.apiKey = ui.apiKey.value.trim();
  });

  ui.allowTruncate.addEventListener("change", refreshEstimate);
  ui.maxOccurrences.addEventListener("change", refreshEstimate);
  ui.maxOccurrences.addEventListener("input", refreshEstimate);
  ui.repairRounds.addEventListener("change", () => {
    ui.repairRounds.value = String(repairRoundsValue());
  });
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
  applyModeUi();
  renderFileCounts();

  try {
    await init();
    coreReady = true;
    ui.version.textContent = `v${version()}`;
    refreshEstimate();
  } catch (error) {
    setProgress(
      `Could not load the WebAssembly core: ${errorReason(error)}. ` +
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
input[type="number"],
select,
textarea {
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

textarea {
  resize: vertical;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.9rem;
}

input:focus-visible,
select:focus-visible,
textarea:focus-visible,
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

.run-reason {
  min-height: 1.2em;
  margin: 0.35rem 0 0;
  font-size: 0.92rem;
  font-weight: 600;
  color: var(--notrun);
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

/* ------------------------------------------------------------------ */
/* Absence mode                                                        */
/* ------------------------------------------------------------------ */

.absence-claims {
  border-top: 1px dashed var(--line);
  margin-top: 0.75rem;
  padding-top: 0.5rem;
}

.example {
  background: var(--code-bg);
  border-radius: 6px;
  padding: 0.6rem 0.8rem;
  font-size: 0.85rem;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  margin: 0.5rem 0;
}

.absence-preview {
  border-top: 2px solid var(--line);
  margin-top: 1rem;
  padding-top: 0.75rem;
  overflow-wrap: anywhere;
}

.absence-preview-claim {
  border: 1px solid var(--line);
  border-radius: 8px;
  padding: 0.5rem 0.8rem;
  margin: 0.6rem 0;
}

.claim-heading {
  margin: 0.1rem 0 0.3rem;
  font-weight: 600;
  overflow-wrap: anywhere;
}

.claim-id {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-weight: 700;
  white-space: nowrap;
}

.terms {
  margin: 0.3rem 0;
  font-size: 0.92rem;
  overflow-wrap: anywhere;
}

.occurrence-count {
  margin: 0.3rem 0;
  font-weight: 600;
}

.file-counts {
  margin: 0.2rem 0 0.4rem;
  padding-left: 1.2rem;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.85rem;
  overflow-wrap: anywhere;
}

.file-counts .more,
.more {
  list-style: none;
  color: var(--muted);
  font-style: italic;
}

.warning {
  color: var(--notrun);
  font-weight: 600;
  margin: 0.35rem 0;
}

.claims-errors-title {
  color: var(--contradicted);
  font-weight: 700;
  margin: 0.6rem 0 0.2rem;
}

.claims-errors {
  color: var(--contradicted);
  margin: 0.2rem 0 0.5rem;
  padding-left: 1.2rem;
  overflow-wrap: anywhere;
}

.absence-card {
  border-left: 5px solid var(--line);
  padding: 0.25rem 0 0.6rem 0.9rem;
  margin: 1.4rem 0;
  overflow-wrap: anywhere;
}

.absence-card.verdict-proven-absent {
  border-left-color: var(--verified);
}

.absence-card.verdict-found {
  border-left-color: var(--contradicted);
}

.absence-card.verdict-contested {
  border-left-color: var(--notrun);
}

.absence-card.verdict-not-run {
  border-left-color: var(--muted);
}

.absence-heading {
  margin: 0.1rem 0 0.4rem;
  font-size: 1.02rem;
  line-height: 1.45;
}

.absence-sentence {
  font-weight: 600;
  margin: 0.25rem 0 0.5rem;
}

.absence-card h4 {
  margin: 0.9rem 0 0.35rem;
  font-size: 0.98rem;
}

/* Verdict chips: each verdict also differs in shape, never color alone. */
.verdict-chip {
  display: inline-block;
  font-size: 0.78rem;
  font-weight: 800;
  letter-spacing: 0.06em;
  padding: 0.05rem 0.5rem;
  vertical-align: 0.1em;
  border: 2px solid currentColor;
}

.chip-proven-absent {
  color: var(--verified);
  border-radius: 999px;
}

.chip-found {
  color: var(--contradicted);
  border-radius: 2px;
  border-width: 4px;
}

.chip-contested {
  color: var(--notrun);
  border-radius: 2px;
  border-style: double;
  border-width: 4px;
}

.chip-not-run {
  color: var(--muted);
  border-radius: 2px;
  border-style: dashed;
}

.accounting {
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
  margin: 0.5rem 0 0.75rem;
  max-width: 34rem;
}

.accounting-label {
  font-weight: 600;
  font-size: 0.9rem;
}

.accounting progress {
  width: 100%;
  height: 1rem;
  accent-color: var(--verified);
}

.verdict-found progress,
.verdict-contested progress,
.verdict-not-run progress {
  accent-color: var(--notrun);
}

.absence-quotes {
  margin: 0.5rem 0;
}

.absence-quote {
  margin: 0.5rem 0;
  padding: 0.4rem 0.7rem;
  border-left: 4px solid var(--line);
  background: var(--code-bg);
  border-radius: 0 6px 6px 0;
  max-width: 100%;
}

.absence-quote .where {
  margin: 0;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.85rem;
  color: var(--muted);
  overflow-wrap: anywhere;
}

.absence-quote pre.quote {
  margin: 0.3rem 0;
  padding: 0;
  background: transparent;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  overflow-x: auto;
  max-width: 100%;
  font-size: 0.85rem;
}

.mention-note {
  margin: 0.2rem 0;
  font-size: 0.9rem;
}

.not-counted {
  color: var(--contradicted);
  font-weight: 600;
  font-size: 0.9rem;
  margin: 0.2rem 0;
}

.absence-beyond {
  border: 2px solid var(--accent);
  border-radius: 8px;
  padding: 0.5rem 0.8rem;
  margin: 0.9rem 0;
}

.absence-beyond h4 {
  margin-top: 0.2rem;
  color: var(--accent);
}

.absence-beyond .absence-quote {
  border-left-color: var(--accent);
}

.absence-unrelated summary {
  padding: 0.2rem 0;
}

.absence-unaccounted ul {
  padding-left: 1.2rem;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.88rem;
  overflow-wrap: anywhere;
}

.absence-reasons {
  padding-left: 1.2rem;
  overflow-wrap: anywhere;
}

.caveat {
  color: var(--muted);
  font-size: 0.9rem;
  font-style: italic;
  margin: 0.75rem 0 0.2rem;
}

.searched-for {
  margin: 0.4rem 0 0.2rem;
  font-size: 0.92rem;
}

.weakest {
  border: 1px dashed var(--notrun);
  border-radius: 6px;
  padding: 0.4rem 0.7rem;
}

.absence-notes h3 {
  font-size: 1rem;
}

@media (max-width: 480px) {
  .site-header,
  main,
  footer {
    padding: 0 0.7rem;
  }

  .panel {
    padding: 0.75rem 0.8rem 1rem;
  }

  .absence-card {
    padding-left: 0.6rem;
  }

  .verdict-chip {
    font-size: 0.72rem;
  }
}
=== END FILE ===

Notes:

- The absence exports all live in `crates/web/src/lib.rs`: `absence_prepare` returns claims problems as data (`{line, message}`, line `0` for a whole-file problem such as two claims files), `absence_finish`/`absence_merge_round` re-check with the same core rules, and `absence_replay_run` replays saved rounds through `replay_absence_run`. The cap is applied on the Rust side; the page only warns from the scan.
- The page never decides a verdict: it renders `AbsenceReport` JSON. The one-sentence reason and the summary line are display formatting that mirrors `absence_render.rs`, since the core does not export those helpers; the Markdown download comes from `absence_render_markdown`.
- Hostile input: every outside string goes through `visible()`, long strings are cut with a bounded `head()` first, and every long list is capped with "N more; download the JSON for all" and built in a `DocumentFragment`.
- The CSP is unchanged, no inline scripts or styles were added, and the API key still lives only in memory.
- VS Code is unchanged on purpose: the absence flow there (claims quick-pick, one-claims rule, replay, Markdown preview) would exceed the ~150-line limit.
