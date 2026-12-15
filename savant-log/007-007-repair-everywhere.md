# Savant exchange 007: 007-repair-everywhere

- When (UTC): 2026-12-15T19:44:56+00:00
- Model: subq-savant-1.4
- HTTP: 200
- Seconds: 886.9
- finish_reason: stop
- Usage: `{"prompt_tokens": 55696, "completion_tokens": 66058, "total_tokens": 121754, "prompt_tokens_details": {"cached_tokens": 0}, "completion_tokens_details": {"reasoning_tokens": 28909}}`
- Timing: `{"first_reasoning_s": 391.23, "first_content_s": 391.23, "total_s": 886.9}`
- Files written from reply: crates/core/src/lib.rs, crates/core/src/replay.rs, crates/cli/src/lib.rs, crates/web/src/lib.rs, web/app.js, web/index.html, vscode/extension.js, vscode/package.json

## Prompt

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


Context files sent: docs/REVIEW-LOG.md, crates/web/Cargo.toml, crates/core/src/lib.rs, crates/core/src/bundle.rs, crates/core/src/prompt.rs, crates/core/src/response.rs, crates/core/src/verify.rs, crates/core/src/repair.rs, crates/core/src/render.rs, crates/cli/src/lib.rs, crates/web/src/lib.rs, web/app.js, web/index.html, vscode/extension.js, vscode/package.json

## Reply

=== FILE: crates/core/src/lib.rs ===
//! Deterministic core for `savant-verify`.
//!
//! This crate is deliberately pure: no filesystem, network, threads, clocks or
//! randomness. The same code runs in the native CLI and in WebAssembly.

pub mod bundle;
pub mod mode;
pub mod prompt;
pub mod render;
pub mod repair;
pub mod replay;
pub mod response;
pub mod sanitize;
pub mod verify;
=== END FILE ===

=== FILE: crates/core/src/replay.rs ===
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
        let report = replay_run(
            &bundle(),
            &round_one_not_run(),
            &[repair_document(Some(2))],
        );
        assert_eq!(report.items[0].final_verdict, Verdict::Verified);
        assert_eq!(report.rounds.len(), 1);
        assert_eq!(report.rounds[0].round, 2);
    }
}
=== END FILE ===

=== FILE: crates/cli/src/lib.rs ===
//! CLI engine for `savant-verify`.
//!
//! The library holds everything except argument parsing and process exit, so
//! replay and report handling can be tested without a network or a terminal.

use std::env;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use clap::{Args, Parser, Subcommand, ValueEnum};
use savant_verify_core::bundle::{Bundle, Role};
use savant_verify_core::mode::Mode;
use savant_verify_core::prompt::{build_messages, ChatMessage, PromptOptions};
use savant_verify_core::render::{render_json, render_markdown, render_text};
use savant_verify_core::repair::{build_repair_messages, merge_round, teachable, RepairOptions};
use savant_verify_core::replay::{completion_fields, replay_run};
use savant_verify_core::response::parse_reply;
use savant_verify_core::sanitize::{sanitize, SanitizeOpts};
use savant_verify_core::verify::{verify, Report, RunMeta};
use serde_json::{json, Value};

const DEFAULT_MODEL: &str = "subq-savant-1.4";
const DEFAULT_BASE_URL: &str = "https://api.subq.ai/v1";
const BODY_CAP: usize = 64 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
const NUL_CHECK_BYTES: u64 = 8 * 1024;

/// Top-level command line.
#[derive(Debug, Parser)]
#[command(
    name = "savant-verify",
    version,
    about = "Verify claims against evidence with Savant"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

/// The available subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Audit an agent session transcript against records.
    Transcript(TranscriptArgs),
    /// Audit design docs against the source code.
    Drift(DriftArgs),
    /// Audit Definition of Done rungs and status notes.
    Story(StoryArgs),
    /// Re-run a saved run without any network call.
    Replay(ReplayArgs),
}

/// Claims and evidence paths for transcript mode.
#[derive(Debug, Args)]
pub struct TranscriptArgs {
    #[command(flatten)]
    pub inputs: DirectInputs,
    #[command(flatten)]
    pub common: CommonRunArgs,
}

/// Claims and evidence paths for drift mode.
#[derive(Debug, Args)]
pub struct DriftArgs {
    #[command(flatten)]
    pub inputs: DriftInputs,
    #[command(flatten)]
    pub common: CommonRunArgs,
}

/// Claims and evidence paths for story mode.
#[derive(Debug, Args)]
pub struct StoryArgs {
    #[command(flatten)]
    pub inputs: StoryInputs,
    #[command(flatten)]
    pub common: CommonRunArgs,
}

/// Replay arguments.
#[derive(Debug, Args)]
pub struct ReplayArgs {
    /// Directory written by `--save-run`.
    #[arg(value_name = "DIR")]
    pub dir: PathBuf,
    /// Also write the Markdown report here.
    #[arg(long, value_name = "FILE.md")]
    pub out: Option<PathBuf>,
    /// Also write the JSON report here.
    #[arg(long, value_name = "FILE.json")]
    pub json: Option<PathBuf>,
}

/// Plain claims/evidence inputs.
#[derive(Debug, Args)]
pub struct DirectInputs {
    #[arg(long, value_name = "PATH")]
    pub claims: Vec<PathBuf>,
    #[arg(long, value_name = "PATH")]
    pub evidence: Vec<PathBuf>,
}

/// Drift inputs, including the `--docs` and `--code` aliases.
#[derive(Debug, Args)]
pub struct DriftInputs {
    #[arg(long, value_name = "PATH")]
    pub claims: Vec<PathBuf>,
    #[arg(long, value_name = "PATH")]
    pub evidence: Vec<PathBuf>,
    /// Alias for `--claims`.
    #[arg(long, value_name = "PATH")]
    pub docs: Vec<PathBuf>,
    /// Alias for `--evidence`.
    #[arg(long, value_name = "PATH")]
    pub code: Vec<PathBuf>,
}

/// Story inputs, including the `--dod` and `--notes` aliases.
#[derive(Debug, Args)]
pub struct StoryInputs {
    #[arg(long, value_name = "PATH")]
    pub claims: Vec<PathBuf>,
    #[arg(long, value_name = "PATH")]
    pub evidence: Vec<PathBuf>,
    /// Alias for `--claims`.
    #[arg(long, value_name = "PATH")]
    pub dod: Vec<PathBuf>,
    /// Alias for `--claims`.
    #[arg(long, value_name = "PATH")]
    pub notes: Vec<PathBuf>,
}

/// Options shared by the three audit subcommands.
#[derive(Debug, Args)]
pub struct CommonRunArgs {
    /// Only take files with these extensions from directories.
    #[arg(long, value_delimiter = ',', value_name = "EXT")]
    pub ext: Vec<String>,
    /// Skip paths containing this substring while walking directories.
    #[arg(long, value_name = "SUBSTR")]
    pub exclude: Vec<String>,
    /// Model name sent to the API.
    #[arg(long, default_value = DEFAULT_MODEL)]
    pub model: String,
    /// Reasoning effort sent to the API.
    #[arg(long, value_enum, default_value = "high")]
    pub effort: Effort,
    /// Maximum estimated input tokens.
    #[arg(long, default_value_t = 3_600_000)]
    pub max_input_tokens: usize,
    /// Allow cutting evidence files to fit the budget.
    #[arg(long)]
    pub allow_truncate: bool,
    /// Maximum number of audit items requested.
    #[arg(long, default_value_t = 60)]
    pub max_items: usize,
    /// Extra repair rounds after the first audit (0 disables).
    #[arg(long, default_value_t = 1)]
    pub repair_rounds: usize,
    /// Write the Markdown report here.
    #[arg(long, value_name = "FILE.md")]
    pub out: Option<PathBuf>,
    /// Write the JSON report here.
    #[arg(long, value_name = "FILE.json")]
    pub json: Option<PathBuf>,
    /// Save `bundle.json`, `response.json` and `repair-<n>.json` here.
    #[arg(long, value_name = "DIR")]
    pub save_run: Option<PathBuf>,
    /// Print the index, token estimate and budget decision, then stop.
    #[arg(long)]
    pub dry_run: bool,
}

/// Reasoning effort values accepted by the API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Effort {
    Low,
    High,
    Max,
}

impl Effort {
    fn as_str(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::High => "high",
            Effort::Max => "max",
        }
    }
}

/// Run one parsed command. Returns the process exit code.
pub fn run_cli(cli: Cli) -> Result<i32, String> {
    match cli.command {
        Command::Transcript(args) => run_mode(
            Mode::Transcript,
            args.inputs.claims,
            args.inputs.evidence,
            args.common,
        ),
        Command::Drift(args) => {
            let mut claims = args.inputs.claims;
            claims.extend(args.inputs.docs);
            let mut evidence = args.inputs.evidence;
            evidence.extend(args.inputs.code);
            run_mode(Mode::Drift, claims, evidence, args.common)
        }
        Command::Story(args) => {
            let mut claims = args.inputs.claims;
            claims.extend(args.inputs.dod);
            claims.extend(args.inputs.notes);
            run_mode(Mode::Story, claims, args.inputs.evidence, args.common)
        }
        Command::Replay(args) => {
            let outcome = replay_from_dir(&args.dir)?;
            let report = outcome.report;
            if let Some(path) = args.out.as_deref() {
                write_text_file(path, &render_markdown(&report))?;
            }
            if let Some(path) = args.json.as_deref() {
                write_text_file(path, &render_json(&report))?;
            }
            print!("{}", render_text(&report));
            Ok(report.exit_code())
        }
    }
}

fn run_mode(
    mode: Mode,
    claims: Vec<PathBuf>,
    evidence: Vec<PathBuf>,
    common: CommonRunArgs,
) -> Result<i32, String> {
    if claims.is_empty() {
        return Err(format!(
            "no claims paths given; pass {}.",
            claims_hint(mode)
        ));
    }
    if evidence.is_empty() {
        return Err(format!(
            "no evidence paths given; pass {}.",
            evidence_hint(mode)
        ));
    }

    let nonce = generate_nonce()?;

    let (inputs, skips) = {
        let extensions = normalize_extensions(&common.ext);
        let options = CollectOptions {
            extensions: &extensions,
            excludes: &common.exclude,
        };
        let mut skips = Vec::new();
        let mut inputs = collect_role(&claims, Role::Claims, &options, &mut skips)?;
        let evidence_inputs = collect_role(&evidence, Role::Evidence, &options, &mut skips)?;
        inputs.extend(evidence_inputs);
        (inputs, skips)
    };

    let claims_count = inputs
        .iter()
        .filter(|(role, _, _)| *role == Role::Claims)
        .count();
    let evidence_count = inputs
        .iter()
        .filter(|(role, _, _)| *role == Role::Evidence)
        .count();

    if claims_count == 0 {
        return Err(
            "no claims files found after filtering; check the paths, --ext and --exclude."
                .to_string(),
        );
    }
    if evidence_count == 0 {
        return Err(
            "no evidence files found after filtering; check the paths, --ext and --exclude."
                .to_string(),
        );
    }

    let skipped_note = build_skipped_note(&skips);
    let mut bundle = Bundle::new(mode, nonce, inputs);
    let estimated = bundle.estimated_tokens();

    if common.dry_run {
        print_bundle_index(&bundle);
        println!("estimated tokens: {estimated}");

        match budget_decision(&mut bundle, common.max_input_tokens, common.allow_truncate) {
            Ok(decision) => println!("budget: {decision}"),
            Err(error) => {
                println!("budget: refused: {error}");
                if let Some(note) = &skipped_note {
                    println!("{note}");
                }
                return Ok(2);
            }
        }

        print_truncations(&bundle);
        if let Some(note) = &skipped_note {
            println!("{note}");
        }
        if common.out.is_some() || common.json.is_some() || common.save_run.is_some() {
            println!("dry run: no output files written");
        }
        return Ok(0);
    }

    eprintln!("files: {}", bundle.files.len());
    eprintln!("estimated tokens: {estimated}");

    let decision = budget_decision(&mut bundle, common.max_input_tokens, common.allow_truncate)?;
    eprintln!("budget: {decision}");
    if !bundle.truncations.is_empty() {
        eprintln!("truncated {} evidence file(s)", bundle.truncations.len());
    }

    let api_key = match env::var("SUBQ_API_KEY") {
        Ok(value) if !value.trim().is_empty() => value.trim().to_string(),
        _ => return Err("SUBQ_API_KEY is not set; no Savant call was made.".to_string()),
    };

    let configured_base =
        env::var("SUBQ_BASE_URL").unwrap_or_else(|_| DEFAULT_BASE_URL.to_string());
    let base_url = if configured_base.trim().is_empty() {
        DEFAULT_BASE_URL.to_string()
    } else {
        configured_base
    };

    let messages = build_messages(
        &bundle,
        PromptOptions {
            max_items: common.max_items,
        },
    );
    eprintln!("calling Savant…");
    let call = call_savant_messages(
        &messages,
        &common.model,
        common.effort,
        &api_key,
        &base_url,
        &bundle.nonce,
    );
    eprintln!("elapsed: {:.1}s", call.elapsed_secs);
    if let Some(usage) = &call.usage {
        eprintln!("usage: {}", usage_line(usage));
    }

    let run_meta = RunMeta {
        model: common.model.clone(),
        finish_reason: call.finish_reason.clone(),
        usage: call.usage.clone(),
        call_error: None,
    };

    let mut report = match (&call.error, &call.content) {
        (Some(error), _) => Report::failed(&bundle, &run_meta, error.clone()),
        (None, Some(content)) => match parse_reply(content) {
            Ok(reply) => verify(&bundle, &reply, &run_meta),
            Err(error) => Report::failed(
                &bundle,
                &run_meta,
                format!("could not parse Savant reply: {error}"),
            ),
        },
        (None, None) => Report::failed(&bundle, &run_meta, "Savant call produced no content"),
    };

    if let Some(note) = &skipped_note {
        add_coverage_note(&mut report, note);
    }

    let meta = run_meta_json(
        &common.model,
        common.effort,
        call.http_status,
        call.elapsed_secs,
        skipped_note.as_deref(),
    );
    let response_document = response_document(&call, meta);
    let mut repair_documents: Vec<(String, Value)> = Vec::new();

    if common.repair_rounds > 0 {
        let mut conversation = messages;
        let mut prior_reply_content = call.content.clone().unwrap_or_default();

        for offset in 0..common.repair_rounds {
            let round = u32::try_from(offset.saturating_add(2)).unwrap_or(u32::MAX);
            let asked_count = teachable(&report).len();
            if asked_count == 0 {
                break;
            }

            let Some(repair_messages) = build_repair_messages(
                &bundle,
                &conversation,
                &prior_reply_content,
                &report,
                RepairOptions::default(),
            ) else {
                break;
            };
            let feedback = repair_messages.last().cloned();

            eprintln!("repair round {round}: asking about {asked_count} item(s)");
            let repair_call = call_savant_messages(
                &repair_messages,
                &common.model,
                common.effort,
                &api_key,
                &base_url,
                &bundle.nonce,
            );
            eprintln!(
                "repair round {round}: elapsed {:.1}s",
                repair_call.elapsed_secs
            );
            if let Some(usage) = &repair_call.usage {
                eprintln!("repair round {round}: usage: {}", usage_line(usage));
            }

            let repair_meta = RunMeta {
                model: common.model.clone(),
                finish_reason: repair_call.finish_reason.clone(),
                usage: repair_call.usage.clone(),
                call_error: None,
            };
            let repair_result = match (&repair_call.error, &repair_call.content) {
                (Some(error), _) => Err(error.clone()),
                (None, Some(content)) => parse_reply(content)
                    .map_err(|error| format!("could not parse Savant reply: {error}")),
                (None, None) => Err("Savant call produced no content".to_string()),
            };
            let succeeded = repair_call.error.is_none()
                && repair_call.finish_reason.as_deref() == Some("stop")
                && repair_result.is_ok();

            let repair_meta_value = run_meta_json(
                &common.model,
                common.effort,
                repair_call.http_status,
                repair_call.elapsed_secs,
                None,
            );
            repair_documents.push((
                format!("repair-{round}.json"),
                repair_document(round, feedback.as_ref(), &repair_call, repair_meta_value),
            ));

            report = merge_round(report, round, repair_result, &repair_meta, &bundle);

            if succeeded {
                conversation = repair_messages;
                prior_reply_content = repair_call.content.clone().unwrap_or_default();
            } else {
                break;
            }
        }
    }

    write_requested_outputs(
        &report,
        &bundle,
        &response_document,
        &common,
        &repair_documents,
    )?;

    print!("{}", render_text(&report));
    Ok(report.exit_code())
}

fn claims_hint(mode: Mode) -> &'static str {
    match mode {
        Mode::Drift => "--claims or --docs",
        Mode::Story => "--claims, --dod or --notes",
        Mode::Transcript => "--claims",
    }
}

fn evidence_hint(mode: Mode) -> &'static str {
    match mode {
        Mode::Drift => "--evidence or --code",
        Mode::Story | Mode::Transcript => "--evidence",
    }
}

/// Generate a 12-character hex nonce.
pub fn generate_nonce() -> Result<String, String> {
    let mut bytes = [0u8; 6];
    getrandom::getrandom(&mut bytes)
        .map_err(|error| format!("could not generate nonce: {error}"))?;
    let mut out = String::with_capacity(12);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    Ok(out)
}

/// Replay result.
pub struct ReplayOutcome {
    pub report: Report,
}

/// Load `bundle.json` and `response.json` from `dir`, then parse, verify and
/// render with no network call. Saved repair rounds are applied in order.
pub fn replay_from_dir(dir: &Path) -> Result<ReplayOutcome, String> {
    let bundle_path = dir.join("bundle.json");
    let response_path = dir.join("response.json");

    let bundle_text = fs::read_to_string(&bundle_path)
        .map_err(|error| format!("cannot read '{}': {error}", bundle_path.display()))?;
    let bundle: Bundle = serde_json::from_str(&bundle_text)
        .map_err(|error| format!("cannot parse '{}': {error}", bundle_path.display()))?;

    let response_text = fs::read_to_string(&response_path)
        .map_err(|error| format!("cannot read '{}': {error}", response_path.display()))?;
    let response: Value = serde_json::from_str(&response_text)
        .map_err(|error| format!("cannot parse '{}': {error}", response_path.display()))?;

    let mut repairs = Vec::new();
    for (file_round, path) in repair_paths(dir)? {
        let text = fs::read_to_string(&path)
            .map_err(|error| format!("cannot read '{}': {error}", path.display()))?;
        let mut document: Value = serde_json::from_str(&text)
            .map_err(|error| format!("cannot parse '{}': {error}", path.display()))?;
        let has_round = document
            .get("round")
            .and_then(Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .is_some();
        if !has_round {
            match document.as_object_mut() {
                Some(object) => {
                    object.insert("round".to_string(), json!(file_round));
                }
                None => document = json!({ "round": file_round }),
            }
        }
        repairs.push(document);
    }

    Ok(ReplayOutcome {
        report: replay_run(&bundle, &response, &repairs),
    })
}

fn repair_paths(dir: &Path) -> Result<Vec<(u32, PathBuf)>, String> {
    let entries =
        fs::read_dir(dir).map_err(|error| format!("cannot read '{}': {error}", dir.display()))?;
    let mut repairs = Vec::new();

    for entry in entries {
        let entry = entry.map_err(|error| {
            format!(
                "cannot read directory entry in '{}': {error}",
                dir.display()
            )
        })?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Some(number) = name
            .strip_prefix("repair-")
            .and_then(|rest| rest.strip_suffix(".json"))
            .and_then(|digits| digits.parse::<u32>().ok())
        else {
            continue;
        };
        repairs.push((number, path));
    }

    repairs.sort_by_key(|(number, _)| *number);
    Ok(repairs)
}

fn add_coverage_note(report: &mut Report, note: &str) {
    let existing = report.run_notes.coverage_notes.take();
    report.run_notes.coverage_notes = match existing {
        Some(existing) if !existing.is_empty() => Some(format!("{existing}\n{note}")),
        _ => Some(note.to_string()),
    };
}

fn normalize_extensions(values: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for value in values {
        for part in value.split(',') {
            let normalized = part.trim().trim_start_matches('.').to_ascii_lowercase();
            if !normalized.is_empty() && !out.contains(&normalized) {
                out.push(normalized);
            }
        }
    }
    out
}

fn extension_allowed(path: &Path, extensions: &[String]) -> bool {
    if extensions.is_empty() {
        return true;
    }
    match path.extension().and_then(|value| value.to_str()) {
        Some(extension) => {
            let extension = extension.to_ascii_lowercase();
            extensions.iter().any(|allowed| allowed == &extension)
        }
        None => false,
    }
}

struct CollectOptions<'a> {
    extensions: &'a [String],
    excludes: &'a [String],
}

struct Skip {
    path: String,
    reason: String,
}

fn collect_role(
    paths: &[PathBuf],
    role: Role,
    options: &CollectOptions<'_>,
    skips: &mut Vec<Skip>,
) -> Result<Vec<(Role, String, String)>, String> {
    let mut files = Vec::new();

    for path in paths {
        let metadata = fs::metadata(path)
            .map_err(|error| format!("cannot read input path '{}': {error}", path.display()))?;

        if metadata.is_dir() {
            walk_directory(path, role, options, skips, &mut files)?;
        } else if metadata.is_file() {
            let text = fs::read_to_string(path).map_err(|error| {
                format!(
                    "cannot read input file '{}' as UTF-8: {error}",
                    path.display()
                )
            })?;
            files.push((role, path.to_string_lossy().into_owned(), text));
        } else {
            return Err(format!(
                "input path '{}' is neither a file nor a directory",
                path.display()
            ));
        }
    }

    Ok(files)
}

fn walk_directory(
    root: &Path,
    role: Role,
    options: &CollectOptions<'_>,
    skips: &mut Vec<Skip>,
    files: &mut Vec<(Role, String, String)>,
) -> Result<(), String> {
    let root_name = match root.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => root.to_string_lossy().into_owned(),
    };
    let root_name = if root_name.is_empty() {
        "root".to_string()
    } else {
        root_name
    };

    walk_inner(root, root, &root_name, role, options, skips, files)
}

fn walk_inner(
    dir: &Path,
    root: &Path,
    root_name: &str,
    role: Role,
    options: &CollectOptions<'_>,
    skips: &mut Vec<Skip>,
    files: &mut Vec<(Role, String, String)>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|error| format!("cannot read directory '{}': {error}", dir.display()))?;

    let mut collected = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| {
            format!(
                "cannot read directory entry in '{}': {error}",
                dir.display()
            )
        })?;
        collected.push(entry);
    }
    collected.sort_by_key(std::fs::DirEntry::file_name);

    for entry in collected {
        let path = entry.path();
        let name = entry.file_name();
        let name_text = name.to_string_lossy().into_owned();
        let bundle_path = bundle_path_for(root, root_name, &path);

        if options
            .excludes
            .iter()
            .any(|exclude| path.to_string_lossy().contains(exclude))
        {
            skips.push(Skip {
                path: bundle_path,
                reason: "excluded".to_string(),
            });
            continue;
        }

        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) => {
                skips.push(Skip {
                    path: bundle_path,
                    reason: format!("unreadable metadata: {error}"),
                });
                continue;
            }
        };

        if metadata.file_type().is_symlink() {
            skips.push(Skip {
                path: bundle_path,
                reason: "symlink".to_string(),
            });
            continue;
        }

        if metadata.is_dir() {
            if name_text == ".git" || name_text == "target" || name_text == "node_modules" {
                skips.push(Skip {
                    path: bundle_path,
                    reason: format!("directory '{name_text}'"),
                });
                continue;
            }
            walk_inner(&path, root, root_name, role, options, skips, files)?;
        } else if metadata.is_file() {
            if !extension_allowed(&path, options.extensions) {
                skips.push(Skip {
                    path: bundle_path,
                    reason: "extension not in --ext list".to_string(),
                });
                continue;
            }

            if metadata.len() > MAX_FILE_BYTES {
                skips.push(Skip {
                    path: bundle_path,
                    reason: format!("larger than 4 MiB ({} bytes)", metadata.len()),
                });
                continue;
            }

            match contains_nul(&path) {
                Ok(true) => {
                    skips.push(Skip {
                        path: bundle_path,
                        reason: "contains a NUL byte in the first 8 KiB".to_string(),
                    });
                    continue;
                }
                Ok(false) => {}
                Err(error) => {
                    skips.push(Skip {
                        path: bundle_path,
                        reason: format!("unreadable: {error}"),
                    });
                    continue;
                }
            }

            match fs::read_to_string(&path) {
                Ok(text) => files.push((role, bundle_path, text)),
                Err(error) => skips.push(Skip {
                    path: bundle_path,
                    reason: format!("unreadable as UTF-8: {error}"),
                }),
            }
        } else {
            skips.push(Skip {
                path: bundle_path,
                reason: "not a regular file".to_string(),
            });
        }
    }

    Ok(())
}

fn contains_nul(path: &Path) -> Result<bool, String> {
    let file = fs::File::open(path).map_err(|error| error.to_string())?;
    let mut reader = file.take(NUL_CHECK_BYTES);
    let mut buffer = Vec::new();
    reader
        .read_to_end(&mut buffer)
        .map_err(|error| error.to_string())?;
    Ok(buffer.contains(&0))
}

fn bundle_path_for(root: &Path, root_name: &str, path: &Path) -> String {
    let relative = match path.strip_prefix(root) {
        Ok(relative) => relative,
        Err(_) => path,
    };

    let mut parts = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(value) => parts.push(value.to_string_lossy().into_owned()),
            Component::ParentDir => parts.push("..".to_string()),
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
        }
    }

    let relative_text = parts.join("/");
    if relative_text.is_empty() {
        root_name.to_string()
    } else {
        format!("{root_name}/{relative_text}")
    }
}

fn build_skipped_note(skips: &[Skip]) -> Option<String> {
    if skips.is_empty() {
        return None;
    }

    let mut out = format!("Skipped inputs ({}):", skips.len());
    for skip in skips {
        out.push_str(&format!(
            "\n  - [{}] {}",
            sanitize(
                &skip.reason,
                SanitizeOpts {
                    single_line: true,
                    max_chars: 200,
                }
            ),
            sanitize(
                &skip.path,
                SanitizeOpts {
                    single_line: true,
                    max_chars: 200,
                }
            )
        ));
    }
    Some(out)
}

fn print_bundle_index(bundle: &Bundle) {
    println!("Files ({}):", bundle.files.len());
    for file in &bundle.files {
        println!(
            "  {} {} {} ({} lines)",
            file.id,
            file.role.as_str(),
            sanitize(
                &file.path,
                SanitizeOpts {
                    single_line: true,
                    max_chars: 200,
                }
            ),
            file.line_count()
        );
    }
}

fn print_truncations(bundle: &Bundle) {
    if bundle.truncations.is_empty() {
        return;
    }
    println!("Truncations:");
    for truncation in &bundle.truncations {
        println!(
            "  - {} {}: kept {} of {} lines",
            truncation.file_id,
            sanitize(
                &truncation.path,
                SanitizeOpts {
                    single_line: true,
                    max_chars: 200,
                }
            ),
            truncation.kept_lines,
            truncation.original_lines
        );
    }
}

fn budget_decision(
    bundle: &mut Bundle,
    max_tokens: usize,
    allow_truncate: bool,
) -> Result<String, String> {
    let before = bundle.estimated_tokens();
    if before <= max_tokens {
        return Ok(format!("within budget ({before} <= {max_tokens} tokens)"));
    }
    if !allow_truncate {
        return Err(format!(
            "input is over budget: estimated {before} tokens, max {max_tokens}; pass --allow-truncate to cut evidence"
        ));
    }

    bundle
        .enforce_budget(max_tokens, true)
        .map_err(|error| error.to_string())?;

    Ok(format!(
        "over budget ({before} > {max_tokens}); truncated {} evidence file(s), now {} tokens",
        bundle.truncations.len(),
        bundle.estimated_tokens()
    ))
}

#[derive(Debug, Default)]
struct CallResult {
    raw: Option<Value>,
    content: Option<String>,
    finish_reason: Option<String>,
    usage: Option<Value>,
    http_status: Option<u16>,
    elapsed_secs: f64,
    error: Option<String>,
}

fn call_savant_messages(
    messages: &[ChatMessage],
    model: &str,
    effort: Effort,
    api_key: &str,
    base_url: &str,
    prompt_cache_key: &str,
) -> CallResult {
    let messages_value = match serde_json::to_value(messages) {
        Ok(value) => value,
        Err(error) => {
            return call_error(format!("could not serialize messages: {error}"), None, 0.0)
        }
    };

    let body = json!({
        "model": model,
        "messages": messages_value,
        "reasoning_effort": effort.as_str(),
        "prompt_cache_key": prompt_cache_key,
    });
    let body_text = match serde_json::to_string(&body) {
        Ok(text) => text,
        Err(error) => {
            return call_error(format!("could not serialize request: {error}"), None, 0.0)
        }
    };

    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let authorization = format!("Bearer {api_key}");
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(45 * 60))
        .build();
    let started = Instant::now();
    let result = agent
        .post(&url)
        .set("Authorization", &authorization)
        .set("Content-Type", "application/json")
        .send_string(&body_text);

    match result {
        Ok(response) => {
            let status = response.status();
            let elapsed = started.elapsed().as_secs_f64();
            let body = match read_body_capped(response.into_reader()) {
                Ok(body) => body,
                Err(error) => {
                    return call_error(
                        format!("could not read Savant response: {error}"),
                        Some(status),
                        elapsed,
                    )
                }
            };

            if !(200..=299).contains(&status) {
                return call_error(
                    format!("Savant API returned HTTP {status}: {}", body_snippet(&body)),
                    Some(status),
                    elapsed,
                );
            }

            handle_success_body(status, &body, elapsed)
        }
        Err(ureq::Error::Status(status, response)) => {
            let elapsed = started.elapsed().as_secs_f64();
            let body = match read_body_capped(response.into_reader()) {
                Ok(body) => body,
                Err(error) => {
                    return call_error(
                        format!(
                            "Savant API returned HTTP {status}; could not read error body: {error}"
                        ),
                        Some(status),
                        elapsed,
                    )
                }
            };
            call_error(
                format!("Savant API returned HTTP {status}: {}", body_snippet(&body)),
                Some(status),
                elapsed,
            )
        }
        Err(ureq::Error::Transport(transport)) => {
            let elapsed = started.elapsed().as_secs_f64();
            call_error(
                sanitize_reason(&format!("Savant call failed: {transport}")),
                None,
                elapsed,
            )
        }
    }
}

fn handle_success_body(status: u16, body: &[u8], elapsed: f64) -> CallResult {
    let value: Value = match serde_json::from_slice(body) {
        Ok(value) => value,
        Err(error) => {
            return call_error(
                format!(
                    "Savant returned an unparseable body (HTTP {status}): {} ({error})",
                    body_snippet(body)
                ),
                Some(status),
                elapsed,
            )
        }
    };

    let usage = value.get("usage").cloned();
    match completion_fields(&value) {
        Ok((content, finish_reason)) => CallResult {
            raw: Some(value),
            content: Some(content),
            finish_reason,
            usage,
            http_status: Some(status),
            elapsed_secs: elapsed,
            error: None,
        },
        Err(error) => CallResult {
            raw: Some(value),
            content: None,
            finish_reason: None,
            usage,
            http_status: Some(status),
            elapsed_secs: elapsed,
            error: Some(format!("{error} (HTTP {status}): {}", body_snippet(body))),
        },
    }
}

fn call_error(message: String, http_status: Option<u16>, elapsed_secs: f64) -> CallResult {
    CallResult {
        raw: None,
        content: None,
        finish_reason: None,
        usage: None,
        http_status,
        elapsed_secs,
        error: Some(message),
    }
}

fn read_body_capped<R: Read>(reader: R) -> Result<Vec<u8>, String> {
    let mut buffer = Vec::new();
    let mut limited = reader.take((BODY_CAP as u64) + 1);
    limited
        .read_to_end(&mut buffer)
        .map_err(|error| format!("could not read response body: {error}"))?;
    if buffer.len() > BODY_CAP {
        return Err("response body exceeded the 64 MiB cap".to_string());
    }
    Ok(buffer)
}

fn body_snippet(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let snippet = sanitize(
        &text,
        SanitizeOpts {
            single_line: true,
            max_chars: 300,
        },
    );
    if snippet.trim().is_empty() {
        "(empty body)".to_string()
    } else {
        snippet
    }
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

fn usage_line(usage: &Value) -> String {
    let cached = usage
        .get("cached_tokens")
        .or_else(|| usage.pointer("/prompt_tokens_details/cached_tokens"))
        .or_else(|| usage.get("prompt_cache_hit_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let text = sanitize(
        &usage.to_string(),
        SanitizeOpts {
            single_line: true,
            max_chars: 500,
        },
    );
    format!("{text} (cached_tokens: {cached})")
}

fn run_meta_json(
    model: &str,
    effort: Effort,
    http_status: Option<u16>,
    elapsed_secs: f64,
    skipped_note: Option<&str>,
) -> Value {
    let mut meta = json!({
        "model": model,
        "effort": effort.as_str(),
        "http_status": http_status,
        "elapsed_seconds": elapsed_secs,
        "version": env!("CARGO_PKG_VERSION"),
    });

    if let Some(note) = skipped_note {
        if let Some(object) = meta.as_object_mut() {
            object.insert("skipped_notes".to_string(), Value::String(note.to_string()));
        }
    }

    meta
}

fn response_document(call: &CallResult, meta: Value) -> Value {
    match &call.raw {
        Some(Value::Object(object)) => {
            let mut object = object.clone();
            object.insert("meta".to_string(), meta);
            Value::Object(object)
        }
        Some(other) => json!({"response": other, "meta": meta}),
        None => {
            let error = match &call.error {
                Some(error) => sanitize_reason(error),
                None => "unknown error".to_string(),
            };
            json!({"error": error, "meta": meta})
        }
    }
}

fn repair_document(
    round: u32,
    feedback: Option<&ChatMessage>,
    call: &CallResult,
    mut meta: Value,
) -> Value {
    if let Some(object) = meta.as_object_mut() {
        let finish_reason = call
            .finish_reason
            .as_ref()
            .map_or(Value::Null, |reason| Value::String(reason.clone()));
        object.insert("finish_reason".to_string(), finish_reason);
        object.insert(
            "usage".to_string(),
            call.usage.clone().unwrap_or(Value::Null),
        );
    }

    let response = match (&call.error, &call.raw) {
        (Some(error), _) => json!({ "error": error }),
        (None, Some(raw)) => raw.clone(),
        (None, None) => json!({ "error": "unknown error" }),
    };
    let messages_tail: Vec<&ChatMessage> = feedback.into_iter().collect();

    json!({
        "round": round,
        "messages_tail": messages_tail,
        "response": response,
        "meta": meta,
    })
}

fn write_requested_outputs(
    report: &Report,
    bundle: &Bundle,
    response: &Value,
    common: &CommonRunArgs,
    repair_documents: &[(String, Value)],
) -> Result<(), String> {
    if let Some(path) = &common.out {
        write_text_file(path, &render_markdown(report))?;
    }
    if let Some(path) = &common.json {
        write_text_file(path, &render_json(report))?;
    }
    if let Some(dir) = &common.save_run {
        fs::create_dir_all(dir).map_err(|error| {
            format!(
                "cannot create save-run directory '{}': {error}",
                dir.display()
            )
        })?;

        let bundle_text = serde_json::to_string_pretty(bundle)
            .map_err(|error| format!("cannot serialize bundle: {error}"))?;
        write_text_file(&dir.join("bundle.json"), &bundle_text)?;

        let response_text = serde_json::to_string_pretty(response)
            .map_err(|error| format!("cannot serialize response: {error}"))?;
        write_text_file(&dir.join("response.json"), &response_text)?;

        for (name, document) in repair_documents {
            let text = serde_json::to_string_pretty(document)
                .map_err(|error| format!("cannot serialize repair round: {error}"))?;
            write_text_file(&dir.join(name), &text)?;
        }
    }
    Ok(())
}

fn write_text_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| {
                format!("cannot create directory '{}': {error}", parent.display())
            })?;
        }
    }
    fs::write(path, text).map_err(|error| format!("cannot write '{}': {error}", path.display()))
}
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
        let request_json = repair_request(
            &bundle_json,
            &prior,
            "{\"items\":[]}",
            &unsettled_json,
            10,
        )
        .expect("repair_request should succeed");
        let request: Value = serde_json::from_str(&request_json).expect("request is JSON");
        let messages = request["messages"].as_array().expect("messages array");
        assert!(messages.len() > 2);
        assert!(messages
            .last()
            .expect("last message")["content"]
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
  repairRounds: $("repair-rounds"),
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

function repairRoundsValue() {
  const number = Math.trunc(Number(ui.repairRounds.value));
  if (!Number.isFinite(number)) return 1;
  return Math.max(0, Math.min(3, number));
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

  let messages = prepared.messages;
  let priorReplyContent = "";
  let reportJson = "";
  let cancelled = false;
  let endedEarly = false;

  try {
    const outcome = await streamCompletion(messages, state.controller.signal);
    if (outcome === null) {
      cancelled = true;
    } else {
      const apiResponse = outcome.error ? { error: outcome.error } : outcome.completion;
      try {
        reportJson = finish(bundleJson, JSON.stringify(apiResponse));
      } catch (error) {
        setProgress(`Could not build the report: ${error.message}`);
        endedEarly = true;
      }

      if (reportJson) {
        showReport(reportJson);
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
              request = JSON.parse(
                repair_request(
                  bundleJson,
                  JSON.stringify(messages),
                  priorReplyContent,
                  reportJson,
                  MAX_ITEMS
                )
              );
            } catch (error) {
              setProgress(`Repair round ${round}: ${error.message}`);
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
              reportJson = merge_repair(
                bundleJson,
                reportJson,
                round,
                JSON.stringify(repairApiResponse)
              );
            } catch (error) {
              setProgress(`Repair round ${round}: ${error.message}`);
              endedEarly = true;
              break;
            }
            showReport(reportJson);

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
    const [bundleText, responseText] = await Promise.all([
      fetchText(`./demo/${name}/bundle.json`),
      fetchText(`./demo/${name}/response.json`),
    ]);
    const repairs = [];
    for (let number = 1; ; number += 1) {
      const text = await fetchOptionalText(`./demo/${name}/repair-${number}.json`);
      if (text === null) break;
      repairs.push(JSON.parse(text));
    }
    showReport(replay_run(bundleText, responseText, JSON.stringify(repairs)));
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
          deliberately pessimistic: <code>ceil(chars / 2)</code>.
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

function clampRounds(value) {
  const number = Math.trunc(Number(value));
  if (!Number.isFinite(number)) return 1;
  return Math.max(0, Math.min(3, number));
}

function completionContent(completion) {
  const choice = completion && completion.choices && completion.choices[0];
  const message = choice && choice.message;
  return message && typeof message.content === "string" ? message.content : "";
}

function repairMeta(model, effort, version, completion) {
  const choice = completion && completion.choices && completion.choices[0];
  return {
    model,
    effort,
    http_status: null,
    elapsed_seconds: 0,
    version,
    finish_reason: choice && choice.finish_reason ? choice.finish_reason : null,
    usage: completion && completion.usage ? completion.usage : null,
  };
}

function extensionVersion(context) {
  if (context && context.extension && context.extension.packageJSON) {
    return context.extension.packageJSON.version || "unknown";
  }
  return "unknown";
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

async function streamCompletion(
  baseUrl,
  apiKey,
  model,
  effort,
  messages,
  signal,
  progress,
  promptCacheKey
) {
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
        prompt_cache_key: promptCacheKey,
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
  const repairRounds = clampRounds(config.get("repairRounds", 1));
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

  const bundleJson = JSON.stringify(prepared.bundle);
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
          progress,
          nonce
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

  const responseJson = JSON.stringify(
    outcome.error ? { error: outcome.error } : outcome.completion
  );

  let reportJson;
  let report;
  try {
    reportJson = core().finish(bundleJson, responseJson);
    report = JSON.parse(reportJson);
  } catch (error) {
    vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(error)}`);
    return;
  }

  const messagesForRepair = prepared.messages;
  let messages = messagesForRepair;
  let priorReplyContent = outcome.error ? "" : completionContent(outcome.completion);
  const repairDocuments = [];
  const version = extensionVersion(context);

  if (!outcome.error) {
    for (let offset = 0; offset < repairRounds; offset += 1) {
      const round = offset + 2;
      let request;
      try {
        request = JSON.parse(
          core().repair_request(
            bundleJson,
            JSON.stringify(messages),
            priorReplyContent,
            reportJson,
            MAX_ITEMS
          )
        );
      } catch (error) {
        output.appendLine(`Repair round ${round}: ${errorMessage(error)}`);
        break;
      }
      if (!request.messages) {
        output.appendLine(`Repair round ${round}: nothing left to teach.`);
        break;
      }

      messages = request.messages;
      const feedback = messages[messages.length - 1];
      const asked = (report.items || []).filter(
        (item) => item.final_verdict === "NOT_RUN"
      ).length;
      output.appendLine(`Repair round ${round}: asking about ${asked} item(s)`);

      const repairController = new AbortController();
      let repairOutcome;
      try {
        repairOutcome = await vscode.window.withProgress(
          {
            location: vscode.ProgressLocation.Notification,
            title: `Savant is repairing (round ${round})…`,
            cancellable: true,
          },
          (progress, token) => {
            token.onCancellationRequested(() => repairController.abort());
            return streamCompletion(
              baseUrl,
              apiKey,
              model,
              effort,
              messages,
              repairController.signal,
              progress,
              nonce
            );
          }
        );
      } catch (error) {
        output.appendLine(`Repair round ${round}: ${errorMessage(error)}`);
        break;
      }

      if (repairOutcome === null) {
        output.appendLine(`Repair round ${round}: cancelled.`);
        break;
      }

      const repairResponseJson = JSON.stringify(
        repairOutcome.error ? { error: repairOutcome.error } : repairOutcome.completion
      );
      try {
        reportJson = core().merge_repair(bundleJson, reportJson, round, repairResponseJson);
        report = JSON.parse(reportJson);
      } catch (error) {
        output.appendLine(`Repair round ${round}: ${errorMessage(error)}`);
        break;
      }

      repairDocuments.push([
        `repair-${round}.json`,
        {
          round,
          messages_tail: feedback ? [feedback] : [],
          response: repairOutcome.error
            ? { error: repairOutcome.error }
            : repairOutcome.completion,
          meta: repairMeta(model, effort, version, repairOutcome.completion),
        },
      ]);

      if (repairOutcome.error) {
        output.appendLine(`Repair round ${round} failed: ${repairOutcome.error}`);
        break;
      }
      priorReplyContent = completionContent(repairOutcome.completion);
    }
  } else {
    output.appendLine(`The audit call failed: ${outcome.error}`);
  }

  showReportPanel(context, reportJson, report);
  publishDiagnostics(report);

  vscode.window.showInformationMessage(
    `Savant Verify: ${report.totals.verified} verified, ${report.totals.contradicted} contradicted, ${report.totals.not_run} not run (${report.status}).`
  );
  await offerSaveRun(bundleJson, responseJson, report, repairDocuments);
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

    if (item.round > 1 && item.final_verdict !== "NOT_RUN") {
      message += ` (repaired in round ${item.round})`;
    }
    if (item.final_verdict === "NOT_RUN" && item.missing_evidence) {
      message += ` To settle: ${visible(item.missing_evidence, 200)}`;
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
      (totals.not_run || 0) + " not run · " + (totals.downgraded || 0) + " downgraded · " +
      (totals.repaired || 0) + " repaired"));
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

async function offerSaveRun(bundleJson, responseJson, report, repairDocuments = []) {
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
  for (const [name, document] of repairDocuments) {
    await vscode.workspace.fs.writeFile(
      vscode.Uri.joinPath(folders[0], name),
      Buffer.from(JSON.stringify(document, null, 2), "utf8")
    );
  }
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
    const folder = folders[0];
    const bundleText = Buffer.from(
      await vscode.workspace.fs.readFile(vscode.Uri.joinPath(folder, "bundle.json"))
    ).toString("utf8");
    const responseText = Buffer.from(
      await vscode.workspace.fs.readFile(vscode.Uri.joinPath(folder, "response.json"))
    ).toString("utf8");

    const entries = await vscode.workspace.fs.readDirectory(folder);
    const repairFiles = [];
    for (const [name, type] of entries) {
      const match = /^repair-(\d+)\.json$/.exec(name);
      if (!match || type !== vscode.FileType.File) continue;
      repairFiles.push({ number: Number(match[1]), name });
    }
    repairFiles.sort((left, right) => left.number - right.number);

    const repairs = [];
    for (const entry of repairFiles) {
      const text = Buffer.from(
        await vscode.workspace.fs.readFile(vscode.Uri.joinPath(folder, entry.name))
      ).toString("utf8");
      repairs.push(JSON.parse(text));
    }

    const reportJson = core().replay_run(
      bundleText,
      responseText,
      JSON.stringify(repairs)
    );
    const report = JSON.parse(reportJson);
    showReportPanel(context, reportJson, report);
    publishDiagnostics(report);
  } catch (error) {
    vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(error)}`);
  }
}

module.exports = { activate, deactivate };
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
    "wasm/**"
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
          "description": "Input token budget. The estimate is deliberately pessimistic: ceil(chars / 2)."
        },
        "savantVerify.repairRounds": {
          "type": "number",
          "default": 1,
          "minimum": 0,
          "maximum": 3,
          "description": "Repair rounds after the first audit (0 disables)."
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
