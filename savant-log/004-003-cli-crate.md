# Savant exchange 004: 003-cli-crate

- When (UTC): 2026-12-15T18:50:18+00:00
- Model: subq-savant-1.4
- HTTP: 200
- Seconds: 659.6
- finish_reason: stop
- Usage: `{"prompt_tokens": 20779, "completion_tokens": 46026, "total_tokens": 66805, "prompt_tokens_details": {"cached_tokens": 0}, "completion_tokens_details": {"reasoning_tokens": 35523}}`
- Timing: `{"first_reasoning_s": 528.71, "first_content_s": 528.71, "total_s": 659.6}`
- Files written from reply: crates/cli/Cargo.toml, crates/cli/src/lib.rs, crates/cli/src/main.rs, crates/cli/tests/replay.rs

## Prompt

Write the terminal CLI crate for `savant-verify`. The attached files are docs/DESIGN.md and the reviewed `savant-verify-core` crate. Use the core's public API as it actually is; do not change the core. If the core lacks something you need, write it in the CLI and say so in a note.

Write these files:

1. `crates/cli/Cargo.toml`: package `savant-verify` with binary `savant-verify`. Dependencies: `savant-verify-core = { path = "../core" }`, serde, serde_json (workspace), `clap = { version = "4", features = ["derive"] }`, `ureq = { version = "2", default-features = false, features = ["tls"] }` (rustls) and `getrandom = "0.2"`. Nothing else.
2. `crates/cli/src/main.rs` plus modules as you see fit:
   - Subcommands `transcript`, `drift` and `story`, which share these options:
     - `--claims PATH` and `--evidence PATH`, each repeatable. A PATH may be a file or a directory, walked recursively in sorted order.
     - Mode aliases: `--docs` means claims and `--code` means evidence for drift; `--dod` and `--notes` mean claims for story.
     - `--ext rs,md,...`: when given, only files with these extensions are taken from directories. Explicit file paths are always taken.
     - `--exclude SUBSTR`, repeatable.
     - `--model` (default `subq-savant-1.4`), `--effort low|high|max` (default high), `--max-input-tokens` (default 3600000), `--allow-truncate`, `--max-items` (default 60).
     - `--out FILE.md`, `--json FILE.json`, `--save-run DIR` and `--dry-run`. A dry run prints the file index, the token estimate and the budget decision, then makes no call.
   - Directory walking skips `.git`, `target` and `node_modules`, symlinks, files containing a NUL byte in the first 8 KiB, and files over 4 MiB. Every skip is counted and listed in a "skipped inputs" note, and those notes are added to the report's run notes. Paths in the bundle are relative to the directory given, prefixed with that directory's own name.
   - At least one claims file and one evidence file are required; otherwise exit 2 with a clear message.
   - The nonce is 12 hex chars from getrandom.
   - The API key comes only from env `SUBQ_API_KEY`, and the base URL from env `SUBQ_BASE_URL` (default `https://api.subq.ai/v1`). Never print, log or save the key. With no key and no `--dry-run`, exit 2 with "SUBQ_API_KEY is not set; no Savant call was made."
   - POST `{base}/chat/completions` with `{model, messages, reasoning_effort}`. Timeout 45 minutes. Read the body with a 64 MiB cap. On a transport error, a non-2xx status, an unparseable body or missing choices, build `Report::failed` with a sanitized reason (include the HTTP status and at most 300 chars of the error body) and still write every requested output.
   - Print progress to stderr: file count, token estimate, "calling Savant…", and elapsed seconds plus usage when done.
   - `--save-run DIR` writes `bundle.json` (the serialized Bundle) and `response.json`. The latter is the full raw API response, or `{"error": "..."}`, plus a `meta` object holding model, effort, HTTP status, elapsed seconds and the `savant-verify` version.
   - Subcommand `replay DIR [--out] [--json]` loads those two files, then parses, verifies and renders with no network call.
   - Print `render_text` to stdout. Exit with `report.exit_code()`.
3. `crates/cli/tests/replay.rs`: integration tests that build a tiny bundle in a temp dir (std only, no tempfile crate: use `std::env::temp_dir()` plus a unique name), write a fake `response.json` and run the `replay` logic through a library function (put the logic in `crates/cli/src/lib.rs` so it can be tested). Assert:
   - a correct citation stays VERIFIED;
   - a tampered quote is downgraded to NOT_RUN, the report text contains the word "downgraded", and the exit code is 1;
   - a response with `finish_reason: "length"` gives exit code 2;
   - an error response gives exit 2 with the error in the report.

Constraints: no `unsafe`, no `unwrap()` or `expect()` outside tests, and every error path has a clear message. Only write the files listed.


Context files sent: docs/DESIGN.md, Cargo.toml, crates/core/Cargo.toml, crates/core/src/lib.rs, crates/core/src/mode.rs, crates/core/src/bundle.rs, crates/core/src/prompt.rs, crates/core/src/response.rs, crates/core/src/verify.rs, crates/core/src/sanitize.rs, crates/core/src/render.rs

## Reply

=== FILE: crates/cli/Cargo.toml ===
[package]
name = "savant-verify"
version.workspace = true
edition.workspace = true
license.workspace = true
repository.workspace = true

[[bin]]
name = "savant-verify"
path = "src/main.rs"

[dependencies]
savant-verify-core = { path = "../core" }
serde.workspace = true
serde_json.workspace = true
clap = { version = "4", features = ["derive"] }
ureq = { version = "2", default-features = false, features = ["tls"] }
getrandom = "0.2"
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
use savant_verify_core::prompt::{build_messages, PromptOptions};
use savant_verify_core::render::{render_json, render_markdown, render_text};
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
    /// Write the Markdown report here.
    #[arg(long, value_name = "FILE.md")]
    pub out: Option<PathBuf>,
    /// Write the JSON report here.
    #[arg(long, value_name = "FILE.json")]
    pub json: Option<PathBuf>,
    /// Save `bundle.json` and `response.json` here.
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
        _ => {
            return Err(
                "SUBQ_API_KEY is not set; no Savant call was made.".to_string(),
            )
        }
    };

    let configured_base =
        env::var("SUBQ_BASE_URL").unwrap_or_else(|_| DEFAULT_BASE_URL.to_string());
    let base_url = if configured_base.trim().is_empty() {
        DEFAULT_BASE_URL.to_string()
    } else {
        configured_base
    };

    eprintln!("calling Savant…");
    let call = call_savant(
        &bundle,
        &common.model,
        common.effort,
        common.max_items,
        &api_key,
        &base_url,
    );
    eprintln!("elapsed: {:.1}s", call.elapsed_secs);
    if let Some(usage) = &call.usage {
        eprintln!(
            "usage: {}",
            sanitize(
                &usage.to_string(),
                SanitizeOpts {
                    single_line: true,
                    max_chars: 500,
                }
            )
        );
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
        (None, None) => Report::failed(
            &bundle,
            &run_meta,
            "Savant call produced no content",
        ),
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

    write_requested_outputs(&report, &bundle, &response_document, &common)?;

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
/// render with no network call.
pub fn replay_from_dir(dir: &Path) -> Result<ReplayOutcome, String> {
    let bundle_path = dir.join("bundle.json");
    let response_path = dir.join("response.json");

    let bundle_text = fs::read_to_string(&bundle_path).map_err(|error| {
        format!(
            "cannot read '{}': {error}",
            bundle_path.display()
        )
    })?;
    let bundle: Bundle = serde_json::from_str(&bundle_text).map_err(|error| {
        format!(
            "cannot parse '{}': {error}",
            bundle_path.display()
        )
    })?;

    let response_text = fs::read_to_string(&response_path).map_err(|error| {
        format!(
            "cannot read '{}': {error}",
            response_path.display()
        )
    })?;
    let response: Value = serde_json::from_str(&response_text).map_err(|error| {
        format!(
            "cannot parse '{}': {error}",
            response_path.display()
        )
    })?;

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
            &bundle,
            &run_meta,
            format!("Savant call failed: {}", sanitize_reason(&error_text)),
        )
    } else {
        match completion_fields(&response) {
            Ok((content, finish_reason)) => {
                let run_meta = RunMeta {
                    model,
                    finish_reason,
                    usage: response.get("usage").cloned(),
                    call_error: None,
                };
                match parse_reply(&content) {
                    Ok(reply) => verify(&bundle, &reply, &run_meta),
                    Err(error) => Report::failed(
                        &bundle,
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
                Report::failed(&bundle, &run_meta, error)
            }
        }
    };

    if let Some(note) = &skipped_note {
        if !note.is_empty() {
            add_coverage_note(&mut report, note);
        }
    }

    Ok(ReplayOutcome { report })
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
        let metadata = fs::metadata(path).map_err(|error| {
            format!("cannot read input path '{}': {error}", path.display())
        })?;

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
            format!("cannot read directory entry in '{}': {error}", dir.display())
        })?;
        collected.push(entry);
    }
    collected.sort_by(|left, right| left.file_name().cmp(&right.file_name()));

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

fn call_savant(
    bundle: &Bundle,
    model: &str,
    effort: Effort,
    max_items: usize,
    api_key: &str,
    base_url: &str,
) -> CallResult {
    let messages = build_messages(bundle, PromptOptions { max_items });
    let messages_value = match serde_json::to_value(messages) {
        Ok(value) => value,
        Err(error) => {
            return call_error(
                format!("could not serialize messages: {error}"),
                None,
                0.0,
            )
        }
    };

    let body = json!({
        "model": model,
        "messages": messages_value,
        "reasoning_effort": effort.as_str(),
    });
    let body_text = match serde_json::to_string(&body) {
        Ok(text) => text,
        Err(error) => {
            return call_error(
                format!("could not serialize request: {error}"),
                None,
                0.0,
            )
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
                    format!(
                        "Savant API returned HTTP {status}: {}",
                        body_snippet(&body)
                    ),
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
                format!(
                    "Savant API returned HTTP {status}: {}",
                    body_snippet(&body)
                ),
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
            error: Some(format!(
                "{error} (HTTP {status}): {}",
                body_snippet(body)
            )),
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

fn completion_fields(value: &Value) -> Result<(String, Option<String>), String> {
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

fn write_requested_outputs(
    report: &Report,
    bundle: &Bundle,
    response: &Value,
    common: &CommonRunArgs,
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
    }
    Ok(())
}

fn write_text_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| {
                format!(
                    "cannot create directory '{}': {error}",
                    parent.display()
                )
            })?;
        }
    }
    fs::write(path, text).map_err(|error| format!("cannot write '{}': {error}", path.display()))
}
=== END FILE ===

=== FILE: crates/cli/src/main.rs ===
use clap::Parser;
use savant_verify::{run_cli, Cli};
use std::process::ExitCode;

fn main() -> ExitCode {
    let cli = Cli::parse();

    match run_cli(cli) {
        Ok(code) => {
            let code = match code {
                0 => 0,
                1 => 1,
                _ => 2,
            };
            ExitCode::from(code)
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}
=== END FILE ===

=== FILE: crates/cli/tests/replay.rs ===
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use savant_verify::replay_from_dir;
use savant_verify_core::bundle::{Bundle, Role};
use savant_verify_core::mode::Mode;
use savant_verify_core::render::render_text;
use savant_verify_core::verify::Verdict;
use serde_json::{json, Value};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new() -> Self {
        let unique = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "savant-verify-replay-{}-{}-{}",
            std::process::id(),
            unique,
            nanos
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn bundle() -> Bundle {
    Bundle::new(
        Mode::Transcript,
        "0123456789ab".to_string(),
        vec![
            (
                Role::Claims,
                "claims.md".to_string(),
                "agent says done\nAll 48 tests pass".to_string(),
            ),
            (
                Role::Evidence,
                "ci.log".to_string(),
                "test result: FAILED. 46 passed; 2 failed".to_string(),
            ),
        ],
    )
}

fn reply_content(evidence_quote: &str) -> String {
    json!({
        "items": [
            {
                "id": "C1",
                "subject": "The agent says the tests pass",
                "source": {
                    "file": "F1",
                    "line_start": 2,
                    "line_end": 2,
                    "quote": "All 48 tests pass"
                },
                "verdict": "VERIFIED",
                "evidence": [
                    {
                        "file": "F2",
                        "line_start": 1,
                        "line_end": 1,
                        "quote": evidence_quote
                    }
                ],
                "explanation": "Checked against the CI log."
            }
        ],
        "coverage_notes": null
    })
    .to_string()
}

fn response(content: &str, finish_reason: &str) -> Value {
    json!({
        "choices": [
            {
                "message": {
                    "content": content
                },
                "finish_reason": finish_reason
            }
        ],
        "usage": {
            "prompt_tokens": 10,
            "completion_tokens": 5,
            "total_tokens": 15
        },
        "meta": {
            "model": "test-model",
            "effort": "high",
            "http_status": 200,
            "elapsed_seconds": 0.01,
            "version": "0.1.0"
        }
    })
}

fn error_response() -> Value {
    json!({
        "error": "boom",
        "meta": {
            "model": "test-model",
            "effort": "high",
            "http_status": 500,
            "elapsed_seconds": 0.01,
            "version": "0.1.0"
        }
    })
}

fn write_run(dir: &TempDir, bundle: &Bundle, response: &Value) {
    let bundle_text = serde_json::to_string_pretty(bundle).expect("serialize bundle");
    fs::write(dir.path().join("bundle.json"), bundle_text).expect("write bundle");

    let response_text = serde_json::to_string_pretty(response).expect("serialize response");
    fs::write(dir.path().join("response.json"), response_text).expect("write response");
}

#[test]
fn correct_citation_stays_verified() {
    let dir = TempDir::new();
    let content = reply_content("test result: FAILED. 46 passed; 2 failed");
    write_run(&dir, &bundle(), &response(&content, "stop"));

    let outcome = replay_from_dir(dir.path()).expect("replay");
    let report = outcome.report;

    assert_eq!(report.items[0].final_verdict, Verdict::Verified);
    assert!(!report.items[0].downgraded);
    assert_eq!(report.exit_code(), 0);
}

#[test]
fn tampered_quote_is_downgraded() {
    let dir = TempDir::new();
    let content = reply_content("test result: OK. all tests passed");
    write_run(&dir, &bundle(), &response(&content, "stop"));

    let outcome = replay_from_dir(dir.path()).expect("replay");
    let report = outcome.report;
    let text = render_text(&report);

    assert_eq!(report.items[0].final_verdict, Verdict::NotRun);
    assert!(text.contains("downgraded"), "text was:\n{text}");
    assert_eq!(report.exit_code(), 1);
}

#[test]
fn finish_reason_length_gives_exit_two() {
    let dir = TempDir::new();
    let content = reply_content("test result: FAILED. 46 passed; 2 failed");
    write_run(&dir, &bundle(), &response(&content, "length"));

    let outcome = replay_from_dir(dir.path()).expect("replay");
    let report = outcome.report;

    assert_eq!(report.exit_code(), 2);
}

#[test]
fn error_response_gives_exit_two_and_shows_the_error() {
    let dir = TempDir::new();
    write_run(&dir, &bundle(), &error_response());

    let outcome = replay_from_dir(dir.path()).expect("replay");
    let report = outcome.report;
    let text = render_text(&report);

    assert_eq!(report.exit_code(), 2);
    assert!(text.contains("boom"), "text was:\n{text}");
}
=== END FILE ===

Notes:
- `savant-verify-core` has no field for skipped inputs, so the CLI keeps the "Skipped inputs" note in `RunNotes.coverage_notes` and also stores it in `response.json`'s `meta.skipped_notes` so `replay` can restore it.
- The core has no network, clock, or RNG code; the CLI owns the HTTP call, 12-hex nonce generation, timeout, and 64 MiB response cap.
