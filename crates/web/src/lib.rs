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
use savant_verify_core::absence_render::{
    absence_view as core_absence_view, render_absence_json, render_absence_markdown,
    AbsenceRenderOptions,
};
use savant_verify_core::bundle::{Bundle, Role, SkipCause, SkippedPath};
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

/// A file the page could not read, as the JavaScript callers send it.
#[derive(Debug, Clone, Deserialize)]
struct InputSkip {
    path: String,
    reason: String,
    cause: SkipCause,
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
    general_replay_allowed(&bundle).map_err(js_error)?;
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

/// Review fix R41: an absence run has its own reply shape and rules. Through
/// the general replay it would read as an empty audit with no error, so it is
/// refused with a pointer to the surfaces that show it.
fn general_replay_allowed(bundle: &Bundle) -> Result<(), String> {
    if bundle.mode == Mode::Absence {
        return Err("This is an absence run. Open it in the browser app or with `savant-verify replay`; this view does not show absence runs yet.".to_string());
    }
    Ok(())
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
/// `inputs_json` is the same array as [`prepare`] takes. `skipped_json` is
/// `[{"path","reason","cause"}]` for the files the page could not read
/// (`cause`: `too-large`, `nul-byte`, `not-utf8` or `unreadable`); they go
/// into the bundle, so the run is INCOMPLETE exactly as in the CLI, and a
/// replay of the saved bundle agrees. Returns
/// `{ bundle, messages, estimated_tokens, claims, scans, claims_errors }`;
/// each scan carries `term_stats` (near-misses) for the live preview.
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
    skipped_json: &str,
    nonce: &str,
    max_input_tokens: f64,
    allow_truncate: bool,
    max_occurrences: u32,
) -> Result<String, JsError> {
    // The cap also limits how many occurrences per claim the prompt lists
    // (review fix R17), and is applied again when a reply is checked.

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
    let skipped: Vec<InputSkip> = if skipped_json.trim().is_empty() {
        Vec::new()
    } else {
        serde_json::from_str(skipped_json).map_err(|error| {
            js_error(format!(
                "skipped_json must be a JSON array of {{path, reason, cause}}: {error}"
            ))
        })?
    };

    let mut bundle = Bundle::new(
        Mode::Absence,
        nonce.to_string(),
        inputs
            .into_iter()
            .map(|input| (input.role, input.path, input.text))
            .collect(),
    );
    bundle.skipped = skipped
        .into_iter()
        .map(|skip| SkippedPath {
            path: skip.path,
            reason: skip.reason,
            kind: skip.cause.kind(),
            cause: skip.cause,
        })
        .collect();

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
    let messages =
        build_absence_messages(&bundle, &claims, &scans, absence_options(max_occurrences));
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
    max_occurrences: u32,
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
        absence_options(max_occurrences),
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

/// The view model of an absence report: every human-facing string, already
/// sanitized and with places as `path:line (F3)`, built by the same core code
/// as the text and Markdown reports. `json_path` names where the full JSON
/// can be found, for capped lists. Returns JSON.
#[wasm_bindgen]
pub fn absence_view(report_json: &str, json_path: Option<String>) -> Result<String, JsError> {
    let report: AbsenceReport = serde_json::from_str(report_json)
        .map_err(|error| js_error(format!("report_json must be an AbsenceReport: {error}")))?;
    let view = core_absence_view(
        &report,
        &AbsenceRenderOptions {
            json_path: json_path.filter(|path| !path.trim().is_empty()),
        },
    );
    serde_json::to_string(&view)
        .map_err(|error| js_error(format!("could not serialize the view: {error}")))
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

    #[test]
    fn the_general_replay_refuses_an_absence_run() {
        // Review fix R41.
        let absence = Bundle::new(Mode::Absence, "n".to_string(), Vec::new());
        let error = general_replay_allowed(&absence).expect_err("refused");
        assert!(error.contains("This is an absence run."), "{error}");
        let drift = Bundle::new(Mode::Drift, "n".to_string(), Vec::new());
        assert!(general_replay_allowed(&drift).is_ok());
    }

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
            "[]",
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
            "[]",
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
        assert!(prepared["messages"].as_array().is_some_and(Vec::is_empty));
    }

    #[test]
    fn absence_prepare_reports_two_claims_files_as_a_claims_error() {
        let inputs = json!([
            {"role": "claims", "path": "a.md", "text": "## A1 one\nterms: abc\n"},
            {"role": "claims", "path": "b.md", "text": "## B1 two\nterms: def\n"},
            {"role": "evidence", "path": "e.log", "text": "abc def"}
        ])
        .to_string();

        let output = absence_prepare(&inputs, "[]", "nonce", 1_000_000.0, false, 300)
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

    #[test]
    fn absence_view_gives_the_browser_paths_and_labelled_savant_prose() {
        // Review fix R37: the page renders the core's sentences, never its own.
        let prepared = absence_bundle(
            "## A1 Nothing binds the daemon\nterms: daemon\n",
            "the daemon binds 0.0.0.0\nnothing else\n",
        );
        let bundle_json = prepared["bundle"].to_string();
        let reply = json!({"claims": [{"id": "A1", "mentions": [
            {"file": "F2", "line_start": 1, "line_end": 1, "quote": "the daemon binds 0.0.0.0", "stance": "asserts", "note": "binds all"}
        ], "searched_for": "", "explanation": "Every occurrence is accounted for"}]});
        let report_json = absence_finish(&bundle_json, &absence_response(reply).to_string(), 300)
            .expect("finish");

        let view: Value =
            serde_json::from_str(&absence_view(&report_json, None).expect("view")).expect("JSON");
        let claim = &view["claims"][0];
        assert_eq!(claim["verdict"], "FOUND");
        assert_eq!(
            claim["headline"],
            "The claim is false: 1 place asserts it (e/daemon.conf:1 (F2))."
        );
        assert_eq!(
            claim["groups"][0]["items"][0]["place"],
            "e/daemon.conf:1 (F2)"
        );
        assert_eq!(
            claim["groups"][0]["items"][0]["note"],
            "Savant's note: binds all"
        );
        assert_eq!(
            claim["explanation"],
            "Savant's explanation: Every occurrence is accounted for"
        );
        assert!(view["summary"]
            .as_str()
            .is_some_and(|line| line.starts_with("Absence: 1 found · 0 contested")));

        let with_path: Value = serde_json::from_str(
            &absence_view(&report_json, Some("the JSON download".to_string())).expect("view"),
        )
        .expect("JSON");
        assert_eq!(with_path["see_all"], "see the JSON download for all");
    }

    #[test]
    fn files_the_page_could_not_read_make_the_absence_run_incomplete() {
        let skipped =
            json!([{"path": "e/big.log", "reason": "larger than 4 MiB", "cause": "too-large"}]);
        let output = absence_prepare(
            &absence_inputs(
                "## A1 Nothing binds the daemon\nterms: daemon\n",
                "nothing\n",
            ),
            &skipped.to_string(),
            "nonce",
            1_000_000.0,
            false,
            300,
        )
        .expect("prepare");
        let prepared: Value = serde_json::from_str(&output).expect("JSON");
        assert_eq!(prepared["bundle"]["skipped"][0]["kind"], "involuntary");

        let reply = json!({"claims": [{"id": "A1", "mentions": []}]});
        let report_json = absence_finish(
            &prepared["bundle"].to_string(),
            &absence_response(reply).to_string(),
            300,
        )
        .expect("finish");
        let report: Value = serde_json::from_str(&report_json).expect("JSON");
        assert_eq!(report["status"], "INCOMPLETE");
        assert_eq!(report["claims"][0]["verdict"], "NOT_RUN");
    }

    #[test]
    fn absence_prepare_scans_carry_near_misses() {
        let prepared = absence_bundle(
            "## A3 Nothing follows symbolic links\nterms: symbolic link\n",
            "Symbolic links are not followed.\n",
        );
        let stats = &prepared["scans"][0]["term_stats"][0];
        assert_eq!(stats["whole_word"], 0);
        assert_eq!(stats["inside_words"], 1);
        assert_eq!(stats["examples"][0], "symbolic links");
    }
}
