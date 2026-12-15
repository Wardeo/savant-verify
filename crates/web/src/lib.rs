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
}
