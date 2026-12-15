//! CLI engine for `savant-verify`.
//!
//! The library holds everything except argument parsing and process exit, so
//! replay and report handling can be tested without a network or a terminal.

mod absence;

use std::env;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use clap::{Args, Parser, Subcommand, ValueEnum};
use savant_verify_core::absence::DEFAULT_MAX_OCCURRENCES;
use savant_verify_core::absence_render::{
    render_absence_json, render_absence_markdown_with, render_absence_text_with,
    AbsenceRenderOptions,
};
use savant_verify_core::bundle::{Bundle, Currency, CurrencyOverride, Role, SkipCause};
use savant_verify_core::mode::Mode;
use savant_verify_core::prompt::{build_messages, ChatMessage, PromptOptions};
use savant_verify_core::render::{render_json, render_markdown, render_text};
use savant_verify_core::repair::{build_repair_messages, merge_round, teachable, RepairOptions};
use savant_verify_core::replay::{completion_fields, replay_run};
use savant_verify_core::response::parse_reply;
use savant_verify_core::sanitize::{sanitize, SanitizeOpts};
use savant_verify_core::verify::{verify, Report, RunMeta};
use serde_json::{json, Value};

pub use absence::replay_absence_from_dir;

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
    /// Prove negative claims over a whole record.
    #[command(after_help = ABSENCE_EXAMPLES)]
    Absence(AbsenceArgs),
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

const ABSENCE_EXAMPLES: &str = "\
Examples:
  Check the claims and where their terms occur (no API key needed):
    savant-verify absence --claims claims.md --evidence docs/ --ext md --dry-run

  Run the proof and keep the full report:
    export SUBQ_API_KEY=...
    savant-verify absence --claims claims.md --evidence docs/ --ext md \\
      --out absence.md --json absence.json

Exit codes: 0 every claim PROVEN ABSENT; 1 any FOUND, CONTESTED or NOT RUN;
2 INCOMPLETE, refused or an error.";

/// Arguments for absence mode. Absence has its own flag set: it takes no
/// `--max-items` (it audits the claims file, not a list of items).
#[derive(Debug, Args)]
pub struct AbsenceArgs {
    /// The claims Markdown file: `## A1 <statement>` headings, each followed
    /// by a `terms: a | b` line. Exactly one file.
    #[arg(long, value_name = "FILE.md")]
    pub claims: Vec<PathBuf>,
    /// Files or directories to search: the whole record the claims are
    /// about. Repeatable.
    #[arg(long, value_name = "PATH")]
    pub evidence: Vec<PathBuf>,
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
    /// Absence never cuts evidence (a cut record proves nothing); with this
    /// flag an over-budget run is refused with a clear message.
    #[arg(long)]
    pub allow_truncate: bool,
    /// Extra repair rounds after the first audit (0 disables).
    #[arg(long, default_value_t = 1)]
    pub repair_rounds: usize,
    /// Write the Markdown report here.
    #[arg(long, value_name = "FILE.md")]
    pub out: Option<PathBuf>,
    /// Write the JSON report here.
    #[arg(long, value_name = "FILE.json")]
    pub json: Option<PathBuf>,
    /// Save `bundle.json`, `response.json` and `repair-<n>.json` here. They
    /// hold the evidence text in clear.
    #[arg(long, value_name = "DIR")]
    pub save_run: Option<PathBuf>,
    /// Check the claims and scan the evidence without calling Savant: where
    /// each claim's terms occur, warnings and the token budget. No API key
    /// needed.
    #[arg(long)]
    pub dry_run: bool,
    /// Mark files whose path contains this substring as superseded (history).
    #[arg(long, value_name = "PATH_SUBSTR")]
    pub superseded: Vec<String>,
    /// Mark files whose path contains this substring as current.
    #[arg(long, value_name = "PATH_SUBSTR")]
    pub current: Vec<String>,
    /// Most lines one claim's terms may occur on before the claim is NOT RUN.
    /// Prefer narrower terms to raising this.
    #[arg(long, default_value_t = DEFAULT_MAX_OCCURRENCES)]
    pub max_occurrences: usize,
    /// With --dry-run, also list every input file and every skipped path.
    #[arg(long)]
    pub verbose: bool,
}

impl AbsenceArgs {
    /// The options shared with the other modes' run code.
    pub(crate) fn common(&self) -> CommonRunArgs {
        CommonRunArgs {
            ext: self.ext.clone(),
            exclude: self.exclude.clone(),
            model: self.model.clone(),
            effort: self.effort,
            max_input_tokens: self.max_input_tokens,
            allow_truncate: self.allow_truncate,
            max_items: 60,
            repair_rounds: self.repair_rounds,
            out: self.out.clone(),
            json: self.json.clone(),
            save_run: self.save_run.clone(),
            dry_run: self.dry_run,
            superseded: self.superseded.clone(),
            current: self.current.clone(),
        }
    }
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

/// Options shared by the audit subcommands.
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
    /// Mark files whose path contains this substring as superseded (history),
    /// whatever their text says. Repeatable. Beats `--current` on a tie.
    #[arg(long, value_name = "PATH_SUBSTR")]
    pub superseded: Vec<String>,
    /// Mark files whose path contains this substring as current, whatever
    /// their text says. Repeatable.
    #[arg(long, value_name = "PATH_SUBSTR")]
    pub current: Vec<String>,
}

/// Turn `--superseded` / `--current` into core overrides, refusing empty
/// substrings (they would match every file).
pub fn currency_overrides(common: &CommonRunArgs) -> Result<Vec<CurrencyOverride>, String> {
    let mut overrides = Vec::new();
    for (values, currency, flag) in [
        (&common.superseded, Currency::Superseded, "--superseded"),
        (&common.current, Currency::Current, "--current"),
    ] {
        for value in values {
            if value.is_empty() {
                return Err(format!("{flag} needs a non-empty path substring"));
            }
            overrides.push(CurrencyOverride {
                path_substr: value.clone(),
                currency,
            });
        }
    }
    Ok(overrides)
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
        Command::Absence(args) => absence::run_absence(args),
        Command::Replay(args) => {
            if saved_bundle_mode(&args.dir)? == Mode::Absence {
                let outcome = absence::replay_absence_from_dir(&args.dir)?;
                let options = AbsenceRenderOptions {
                    json_path: args.json.as_deref().map(|path| path.display().to_string()),
                };
                if let Some(path) = args.out.as_deref() {
                    write_text_file(
                        path,
                        &render_absence_markdown_with(&outcome.report, &options),
                    )?;
                }
                if let Some(path) = args.json.as_deref() {
                    write_text_file(path, &render_absence_json(&outcome.report))?;
                }
                print!("{}", render_absence_text_with(&outcome.report, &options));
                return Ok(outcome.report.exit_code());
            }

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

fn saved_bundle_mode(dir: &Path) -> Result<Mode, String> {
    let bundle_path = dir.join("bundle.json");
    let bundle_text = fs::read_to_string(&bundle_path)
        .map_err(|error| format!("cannot read '{}': {error}", bundle_path.display()))?;
    let bundle: Bundle = serde_json::from_str(&bundle_text)
        .map_err(|error| format!("cannot parse '{}': {error}", bundle_path.display()))?;
    Ok(bundle.mode)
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

    let overrides = currency_overrides(&common)?;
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
    bundle.apply_currency_overrides(overrides);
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

    let base_url = savant_base_url()?;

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

    let mut meta = run_meta_json(
        &common.model,
        common.effort,
        call.http_status,
        call.elapsed_secs,
        skipped_note.as_deref(),
    );
    if !bundle.currency_overrides.is_empty() {
        if let Some(object) = meta.as_object_mut() {
            object.insert(
                "currency_overrides".to_string(),
                serde_json::to_value(&bundle.currency_overrides).unwrap_or(Value::Null),
            );
        }
    }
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

/// `SUBQ_BASE_URL`, or the default when unset or blank.
///
/// Review fix M7: the bearer token must never travel in clear, so the URL has
/// to be `https://`, except plain `http://` to this machine (localhost,
/// 127.0.0.1 or [::1]) for a local test server.
pub(crate) fn savant_base_url() -> Result<String, String> {
    let configured = env::var("SUBQ_BASE_URL").unwrap_or_default();
    if configured.trim().is_empty() {
        return Ok(DEFAULT_BASE_URL.to_string());
    }
    check_base_url(configured.trim())?;
    Ok(configured)
}

pub(crate) fn check_base_url(url: &str) -> Result<(), String> {
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("https://") {
        return Ok(());
    }
    if let Some(rest) = lower.strip_prefix("http://") {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        let host_port = authority.rsplit('@').next().unwrap_or("");
        let host = if host_port.starts_with('[') {
            match host_port.find(']') {
                Some(end) => host_port.get(..=end).unwrap_or(""),
                None => "",
            }
        } else {
            host_port.split(':').next().unwrap_or("")
        };
        if matches!(host, "localhost" | "127.0.0.1" | "[::1]") {
            return Ok(());
        }
    }
    Err(format!(
        "SUBQ_BASE_URL must start with https:// (got '{}'). Plain http:// is allowed only for localhost, 127.0.0.1 or [::1], so the API key is never sent unencrypted.",
        sanitize(
            url,
            SanitizeOpts {
                single_line: true,
                max_chars: 200,
            }
        )
    ))
}

fn claims_hint(mode: Mode) -> &'static str {
    match mode {
        Mode::Drift => "--claims or --docs",
        Mode::Story => "--claims, --dod or --notes",
        Mode::Transcript | Mode::Absence => "--claims",
    }
}

fn evidence_hint(mode: Mode) -> &'static str {
    match mode {
        Mode::Drift => "--evidence or --code",
        Mode::Story | Mode::Transcript | Mode::Absence => "--evidence",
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

/// A saved run loaded from disk.
pub(crate) struct SavedRun {
    pub(crate) bundle: Bundle,
    pub(crate) response: Value,
    pub(crate) repairs: Vec<Value>,
}

/// Load `bundle.json`, `response.json` and every `repair-<n>.json` from `dir`.
pub(crate) fn load_saved_run(dir: &Path) -> Result<SavedRun, String> {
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

    Ok(SavedRun {
        bundle,
        response,
        repairs,
    })
}

/// Load a saved run and produce its report with no network call.
pub fn replay_from_dir(dir: &Path) -> Result<ReplayOutcome, String> {
    let saved = load_saved_run(dir)?;
    Ok(ReplayOutcome {
        report: replay_run(&saved.bundle, &saved.response, &saved.repairs),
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

pub(crate) fn normalize_extensions(values: &[String]) -> Vec<String> {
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

pub(crate) struct CollectOptions<'a> {
    pub(crate) extensions: &'a [String],
    pub(crate) excludes: &'a [String],
}

pub(crate) struct Skip {
    pub(crate) path: String,
    pub(crate) reason: String,
    pub(crate) cause: SkipCause,
}

pub(crate) fn collect_role(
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
                cause: SkipCause::Exclude,
            });
            continue;
        }

        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) => {
                skips.push(Skip {
                    path: bundle_path,
                    reason: format!("unreadable metadata: {error}"),
                    cause: SkipCause::Metadata,
                });
                continue;
            }
        };

        if metadata.file_type().is_symlink() {
            skips.push(Skip {
                path: bundle_path,
                reason: "symlink".to_string(),
                cause: SkipCause::Symlink,
            });
            continue;
        }

        if metadata.is_dir() {
            if name_text == ".git" || name_text == "target" || name_text == "node_modules" {
                skips.push(Skip {
                    path: bundle_path,
                    reason: format!("directory '{name_text}'"),
                    cause: SkipCause::DefaultDir,
                });
                continue;
            }
            walk_inner(&path, root, root_name, role, options, skips, files)?;
        } else if metadata.is_file() {
            if !extension_allowed(&path, options.extensions) {
                skips.push(Skip {
                    path: bundle_path,
                    reason: "extension not in --ext list".to_string(),
                    cause: SkipCause::Ext,
                });
                continue;
            }

            if metadata.len() > MAX_FILE_BYTES {
                skips.push(Skip {
                    path: bundle_path,
                    reason: format!("larger than 4 MiB ({} bytes)", metadata.len()),
                    cause: SkipCause::TooLarge,
                });
                continue;
            }

            match contains_nul(&path) {
                Ok(true) => {
                    skips.push(Skip {
                        path: bundle_path,
                        reason: "contains a NUL byte in the first 8 KiB".to_string(),
                        cause: SkipCause::NulByte,
                    });
                    continue;
                }
                Ok(false) => {}
                Err(error) => {
                    skips.push(Skip {
                        path: bundle_path,
                        reason: format!("unreadable: {error}"),
                        cause: SkipCause::Unreadable,
                    });
                    continue;
                }
            }

            match fs::read_to_string(&path) {
                Ok(text) => files.push((role, bundle_path, text)),
                Err(error) => skips.push(Skip {
                    path: bundle_path,
                    reason: format!("unreadable as UTF-8: {error}"),
                    cause: SkipCause::NotUtf8,
                }),
            }
        } else {
            skips.push(Skip {
                path: bundle_path,
                reason: "not a regular file".to_string(),
                cause: SkipCause::NotRegular,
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

pub(crate) fn build_skipped_note(skips: &[Skip]) -> Option<String> {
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

pub(crate) fn print_bundle_index(bundle: &Bundle) {
    println!("Files ({}):", bundle.files.len());
    for file in &bundle.files {
        println!(
            "  {} {} {} ({} lines) status={}",
            file.id,
            file.role.as_str(),
            sanitize(
                &file.path,
                SanitizeOpts {
                    single_line: true,
                    max_chars: 200,
                }
            ),
            file.line_count(),
            file.currency.as_str()
        );
    }
}

pub(crate) fn print_truncations(bundle: &Bundle) {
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

pub(crate) fn budget_decision(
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
pub(crate) struct CallResult {
    pub(crate) raw: Option<Value>,
    pub(crate) content: Option<String>,
    pub(crate) finish_reason: Option<String>,
    pub(crate) usage: Option<Value>,
    pub(crate) http_status: Option<u16>,
    pub(crate) elapsed_secs: f64,
    pub(crate) error: Option<String>,
}

pub(crate) fn call_savant_messages(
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

pub(crate) fn usage_line(usage: &Value) -> String {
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

pub(crate) fn run_meta_json(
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

pub(crate) fn response_document(call: &CallResult, meta: Value) -> Value {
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

pub(crate) fn repair_document(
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

pub(crate) fn write_text_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| {
                format!("cannot create directory '{}': {error}", parent.display())
            })?;
        }
    }
    fs::write(path, text).map_err(|error| format!("cannot write '{}': {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_url_must_be_https_unless_it_is_this_machine() {
        // Review fix M7.
        for ok in [
            "https://api.subq.ai/v1",
            "HTTPS://example.com",
            "http://localhost:8080/v1",
            "http://127.0.0.1/v1",
            "http://[::1]:9000",
        ] {
            assert!(check_base_url(ok).is_ok(), "{ok}");
        }
        for bad in [
            "http://api.subq.ai/v1",
            "http://localhost@evil.example/v1",
            "http://localhost.evil.example",
            "ftp://localhost",
            "api.subq.ai",
            "http://127.0.0.1.evil.example",
        ] {
            let error = check_base_url(bad).expect_err(bad);
            assert!(error.contains("https://"), "{error}");
        }
    }
}
