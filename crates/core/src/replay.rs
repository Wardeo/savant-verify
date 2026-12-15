//! Pure saved-run replay.
//!
//! The CLI, the browser and the VS Code extension all replay a saved run
//! through this module. It never touches the filesystem: callers read
//! `bundle.json`, `response.json` and `repair-<n>.json` and pass the parsed
//! values in.

use serde_json::Value;

use crate::bundle::Bundle;
use crate::repair::merge_round;
use crate::response::{parse_reply, RawReply};
use crate::sanitize::{sanitize, SanitizeOpts};
use crate::verify::{verify, Report, RunMeta};

/// Read the assistant content and finish reason from a Chat Completions reply.
pub fn completion_fields(value: &Value) -> Result<(String, Option<String>), String> {
    let choices = value
        .get("choices")
        .and_then(Value::as_array)
        .ok_or_else(|| "Savant response has no choices".to_string())?;
    let first = choices
        .first()
        .ok_or_else(|| "Savant response has no choices".to_string())?;
    let object = first
        .as_object()
        .ok_or_else(|| "Savant response choice is not an object".to_string())?;
    let content = object
        .get("message")
        .and_then(|message| message.get("content"))
        .and_then(Value::as_str)
        .ok_or_else(|| "Savant response choice has no message content".to_string())?;
    let finish_reason = object
        .get("finish_reason")
        .and_then(Value::as_str)
        .map(str::to_owned);

    Ok((content.to_string(), finish_reason))
}

/// Build the round-1 report from a saved `response.json`.
///
/// This handles `{"error": ...}`, the `meta` object and `skipped_notes`
/// exactly as the CLI did before replay moved into the core.
pub fn report_from_response(bundle: &Bundle, response: &Value) -> Report {
    let meta = response.get("meta").cloned().unwrap_or(Value::Null);
    let model = match meta.get("model").and_then(Value::as_str) {
        Some(model) => model.to_string(),
        None => "unknown".to_string(),
    };
    let skipped_note = meta
        .get("skipped_notes")
        .and_then(Value::as_str)
        .map(str::to_owned);

    let mut report = if let Some(error_value) = response.get("error") {
        let error_text = match error_value.as_str() {
            Some(text) => text.to_string(),
            None => error_value.to_string(),
        };
        let run_meta = RunMeta {
            model,
            finish_reason: None,
            usage: None,
            call_error: None,
        };
        Report::failed(
            bundle,
            &run_meta,
            format!("Savant call failed: {}", sanitize_reason(&error_text)),
        )
    } else {
        match completion_fields(response) {
            Ok((content, finish_reason)) => {
                let run_meta = RunMeta {
                    model,
                    finish_reason,
                    usage: response.get("usage").cloned(),
                    call_error: None,
                };
                match parse_reply(&content) {
                    Ok(reply) => verify(bundle, &reply, &run_meta),
                    Err(error) => Report::failed(
                        bundle,
                        &run_meta,
                        format!("could not parse Savant reply: {error}"),
                    ),
                }
            }
            Err(error) => {
                let run_meta = RunMeta {
                    model,
                    finish_reason: None,
                    usage: response.get("usage").cloned(),
                    call_error: None,
                };
                Report::failed(bundle, &run_meta, error)
            }
        }
    };

    if let Some(note) = skipped_note.as_deref().filter(|note| !note.is_empty()) {
        add_coverage_note(&mut report, note);
    }
    report
}

/// Merge one saved `repair-<n>.json` document into a report.
///
/// `fallback_round` is used when the document has no usable `round` field; the
/// CLI passes the number from the file name.
pub fn apply_repair_document(
    report: Report,
    bundle: &Bundle,
    document: &Value,
    fallback_round: u32,
) -> Report {
    let round = document
        .get("round")
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(fallback_round);
    let meta_value = document.get("meta").cloned().unwrap_or(Value::Null);
    let model = match meta_value.get("model").and_then(Value::as_str) {
        Some(model) => model.to_string(),
        None => "unknown".to_string(),
    };
    let response = document.get("response").cloned().unwrap_or(Value::Null);
    let (repair_reply, run_meta) = repair_reply_from_saved(&response, &meta_value, model);
    merge_round(report, round, repair_reply, &run_meta, bundle)
}

/// Replay `response.json` and every saved repair document, in round order.
pub fn replay_run(bundle: &Bundle, response: &Value, repairs: &[Value]) -> Report {
    let mut report = report_from_response(bundle, response);
    for (index, document) in repairs.iter().enumerate() {
        let fallback = u32::try_from(index.saturating_add(2)).unwrap_or(u32::MAX);
        report = apply_repair_document(report, bundle, document, fallback);
    }
    report
}

fn repair_reply_from_saved(
    response: &Value,
    meta: &Value,
    model: String,
) -> (Result<RawReply, String>, RunMeta) {
    let meta_usage = meta.get("usage").filter(|value| !value.is_null()).cloned();
    let mut run_meta = RunMeta {
        model,
        finish_reason: meta
            .get("finish_reason")
            .and_then(Value::as_str)
            .map(str::to_owned),
        usage: response.get("usage").cloned().or(meta_usage),
        call_error: None,
    };

    if let Some(error_value) = response.get("error") {
        let error_text = match error_value.as_str() {
            Some(text) => text.to_string(),
            None => error_value.to_string(),
        };
        return (Err(error_text), run_meta);
    }

    match completion_fields(response) {
        Ok((content, finish_reason)) => {
            if let Some(reason) = finish_reason {
                run_meta.finish_reason = Some(reason);
            }
            let parsed = parse_reply(&content)
                .map_err(|error| format!("could not parse Savant reply: {error}"));
            (parsed, run_meta)
        }
        Err(error) => (Err(error), run_meta),
    }
}

fn add_coverage_note(report: &mut Report, note: &str) {
    let existing = report.run_notes.coverage_notes.take();
    report.run_notes.coverage_notes = match existing {
        Some(existing) if !existing.is_empty() => Some(format!("{existing}\n{note}")),
        _ => Some(note.to_string()),
    };
}

fn sanitize_reason(text: &str) -> String {
    sanitize(
        text,
        SanitizeOpts {
            single_line: true,
            max_chars: 300,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bundle::Role;
    use crate::mode::Mode;
    use crate::verify::{RunStatus, Verdict};
    use serde_json::json;

    fn bundle() -> Bundle {
        Bundle::new(
            Mode::Transcript,
            "nonce".to_string(),
            vec![
                (
                    Role::Claims,
                    "claims.md".to_string(),
                    "agent says done\nAll 48 tests pass".to_string(),
                ),
                (
                    Role::Evidence,
                    "ci.log".to_string(),
                    "test result: FAILED. 46 passed; 2 failed\nbuild ok".to_string(),
                ),
            ],
        )
    }

    fn round_one_not_run() -> Value {
        json!({
            "model": "test-model",
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": json!({
                        "items": [{
                            "id": "C1",
                            "subject": "The agent says the tests pass",
                            "source": {"file": "F1", "line_start": 2, "line_end": 2, "quote": "All 48 tests pass"},
                            "verdict": "NOT_RUN",
                            "evidence": [{"file": "F2", "line_start": 1, "line_end": 1, "quote": "test result: FAILED. 46 passed; 2 failed"}],
                            "explanation": "Unsettled."
                        }]
                    }).to_string()
                },
                "finish_reason": "stop"
            }],
            "meta": {"model": "test-model", "finish_reason": "stop"}
        })
    }

    fn repair_document(round: Option<u32>) -> Value {
        let response = json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": json!({
                        "items": [{
                            "id": "C1",
                            "subject": "The agent says the tests pass",
                            "source": {"file": "F1", "line_start": 2, "line_end": 2, "quote": "All 48 tests pass"},
                            "verdict": "VERIFIED",
                            "evidence": [{"file": "F2", "line_start": 1, "line_end": 1, "quote": "test result: FAILED. 46 passed; 2 failed"}],
                            "explanation": "Checked again."
                        }]
                    }).to_string()
                },
                "finish_reason": "stop"
            }],
            "meta": {"model": "test-model", "finish_reason": "stop"}
        });
        let mut document = json!({
            "response": response,
            "meta": {"model": "test-model", "finish_reason": "stop"}
        });
        if let Some(round) = round {
            if let Some(object) = document.as_object_mut() {
                object.insert("round".to_string(), json!(round));
            }
        }
        document
    }

    #[test]
    fn completion_fields_reads_content_and_finish_reason() {
        let value = json!({
            "choices": [{
                "message": {"role": "assistant", "content": "hello"},
                "finish_reason": "stop"
            }]
        });
        let (content, finish_reason) = completion_fields(&value).expect("fields");
        assert_eq!(content, "hello");
        assert_eq!(finish_reason.as_deref(), Some("stop"));
    }

    #[test]
    fn error_response_is_incomplete_and_keeps_skipped_notes() {
        let response = json!({
            "error": "boom",
            "meta": {
                "model": "m",
                "skipped_notes": "Skipped inputs (1):\n  - [excluded] secret.txt"
            }
        });
        let report = report_from_response(&bundle(), &response);
        assert_eq!(report.status, RunStatus::Incomplete);
        assert!(report
            .incomplete_reasons
            .iter()
            .any(|reason| reason.contains("Savant call failed: boom")));
        assert_eq!(
            report.run_notes.coverage_notes.as_deref(),
            Some("Skipped inputs (1):\n  - [excluded] secret.txt")
        );
    }

    #[test]
    fn repair_document_updates_the_report() {
        let report = report_from_response(&bundle(), &round_one_not_run());
        assert_eq!(report.items[0].final_verdict, Verdict::NotRun);

        let merged = apply_repair_document(report, &bundle(), &repair_document(Some(2)), 9);
        assert_eq!(merged.items[0].final_verdict, Verdict::Verified);
        assert_eq!(merged.items[0].round, 2);
        assert_eq!(merged.totals.repaired, 1);
        assert_eq!(merged.rounds[0].round, 2);
    }

    #[test]
    fn repair_document_without_round_uses_fallback() {
        let report = report_from_response(&bundle(), &round_one_not_run());
        let merged = apply_repair_document(report, &bundle(), &repair_document(None), 7);
        assert_eq!(merged.rounds[0].round, 7);
    }

    #[test]
    fn replay_run_applies_saved_repairs() {
        let report = replay_run(&bundle(), &round_one_not_run(), &[repair_document(Some(2))]);
        assert_eq!(report.items[0].final_verdict, Verdict::Verified);
        assert_eq!(report.rounds.len(), 1);
        assert_eq!(report.rounds[0].round, 2);
    }
}
