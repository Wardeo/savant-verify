//! The `absence` subcommand: prove negative claims over a whole record.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use savant_verify_core::absence::{
    build_absence_messages, build_absence_repair_messages, merge_absence_round,
    parse_absence_claims, parse_absence_reply, replay_absence_run, scan_bundle, skip_summary,
    teachable_absence, verify_absence, AbsenceClaim, AbsenceOptions, AbsenceReport, ClaimScan,
    ClaimsError, DEFAULT_MAX_OCCURRENCES,
};
use savant_verify_core::absence_render::{
    render_absence_json, render_absence_markdown_with, render_absence_text_with,
    AbsenceRenderOptions,
};
use savant_verify_core::bundle::{Bundle, Role, SkipKind, SkippedPath};
use savant_verify_core::mode::Mode;
use savant_verify_core::repair::RepairOptions;
use savant_verify_core::sanitize::{sanitize, SanitizeOpts};
use savant_verify_core::verify::RunMeta;
use serde_json::{json, Value};

use crate::{
    build_skipped_note, call_savant_messages, collect_role, currency_overrides, generate_nonce,
    normalize_extensions, print_bundle_index, repair_document, response_document, run_meta_json,
    savant_base_url, usage_line, write_text_file, AbsenceArgs, CollectOptions, CommonRunArgs, Skip,
};

/// Replay result for an absence run.
pub struct AbsenceReplayOutcome {
    pub report: AbsenceReport,
}

/// Run one absence audit.
pub fn run_absence(args: AbsenceArgs) -> Result<i32, String> {
    let common = args.common();

    // Every input problem is reported before any key check or call.
    let claims_path = match args.claims.as_slice() {
        [] => {
            return Err(
                "--claims is required: point it at your claims Markdown file (see demo/absence/claims.md)."
                    .to_string(),
            )
        }
        [one] => one.clone(),
        [first, second, rest @ ..] => {
            let more = if rest.is_empty() {
                String::new()
            } else {
                format!(" (and {} more)", rest.len())
            };
            return Err(format!(
                "Only one --claims file is allowed; got {} and {}{more}. Merge them into one file.",
                shown_path(first),
                shown_path(second)
            ));
        }
    };
    if args.evidence.is_empty() {
        return Err(
            "--evidence is required: point it at the files or directories to search, e.g. --evidence docs/."
                .to_string(),
        );
    }
    check_exists("--claims", std::slice::from_ref(&claims_path))?;
    check_exists("--evidence", &args.evidence)?;

    let extensions = normalize_extensions(&common.ext);
    let collect = CollectOptions {
        extensions: &extensions,
        excludes: &common.exclude,
    };
    let mut skips: Vec<Skip> = Vec::new();
    let claims_inputs = collect_role(
        std::slice::from_ref(&claims_path),
        Role::Claims,
        &collect,
        &mut skips,
    )?;
    let claims = match claims_inputs.as_slice() {
        [(_, path, text)] => parse_absence_claims(text).map_err(|errors| claims_error(path, errors))?,
        [] => {
            return Err(format!(
                "--claims {} holds no readable claims file after --ext and --exclude. Point --claims at the file.",
                shown_path(&claims_path)
            ))
        }
        many => {
            return Err(format!(
                "--claims {} is a directory holding {} files; absence mode needs exactly one claims file. Point --claims at the file.",
                shown_path(&claims_path),
                many.len()
            ))
        }
    };

    let evidence_inputs = collect_role(&args.evidence, Role::Evidence, &collect, &mut skips)?;
    let skipped: Vec<SkippedPath> = skips
        .iter()
        .map(|skip| SkippedPath {
            path: skip.path.clone(),
            reason: skip.reason.clone(),
            kind: skip.cause.kind(),
            cause: skip.cause,
        })
        .collect();
    if evidence_inputs.is_empty() {
        let summary = skip_summary(&skipped, None);
        let detail = if summary.is_empty() {
            String::new()
        } else {
            format!(" Skipped: {summary}.")
        };
        return Err(format!(
            "No evidence files found under --evidence after filtering.{detail} Check the paths, --ext and --exclude."
        ));
    }

    let skipped_note = build_skipped_note(&skips);
    let overrides = currency_overrides(&common)?;
    let nonce = generate_nonce()?;
    let evidence_count = evidence_inputs.len();
    let mut inputs = claims_inputs;
    inputs.extend(evidence_inputs);

    let mut bundle = Bundle::new(Mode::Absence, nonce, inputs);
    bundle.apply_currency_overrides(overrides);
    // Review fix H1: skips travel in the bundle, so bundle.json records them
    // and replay reproduces exactly what the live run decided.
    bundle.skipped = skipped;
    let options = AbsenceOptions {
        max_occurrences: args.max_occurrences,
    };
    let scans = scan_bundle(&claims, &bundle);
    let estimated = bundle.estimated_tokens();

    if common.dry_run {
        return Ok(dry_run(
            &bundle,
            &claims,
            &scans,
            &common,
            options,
            estimated,
            args.verbose,
        ));
    }

    // UX 5: the key is checked before any budget line is printed.
    let api_key = match env::var("SUBQ_API_KEY") {
        Ok(value) if !value.trim().is_empty() => value.trim().to_string(),
        _ => {
            return Err("SUBQ_API_KEY is not set, so Savant was not called. Set it (export SUBQ_API_KEY=...) and run again, or add --dry-run to check your claims without a key.".to_string())
        }
    };
    let base_url = savant_base_url()?;

    eprintln!(
        "Evidence: {} (plus the claims file {})",
        count_of(evidence_count, "file", "files"),
        shown_text(&bundle_claims_path(&bundle))
    );
    if let Some(refusal) = budget_refusal(estimated, common.max_input_tokens, common.allow_truncate)
    {
        return Err(refusal);
    }
    eprintln!("{}", budget_ok_line(estimated, common.max_input_tokens));
    let involuntary: Vec<&SkippedPath> = bundle
        .skipped
        .iter()
        .filter(|skip| skip.kind == SkipKind::Involuntary)
        .collect();
    // Review fix R38 (from the ripgrep demo): an unreadable path makes the
    // run INCOMPLETE, so every claim would be NOT RUN. Calling Savant would
    // only spend the tokens; refuse first, as the budget check does.
    if !involuntary.is_empty() {
        let mut text = format!(
            "{} could not be read, so every claim would be NOT RUN. Not calling Savant. Fix them, or leave them out on purpose with --exclude:",
            count_of(involuntary.len(), "path", "paths")
        );
        for skip in &involuntary {
            text.push_str(&format!(
                "\n  - {} ({})",
                shown_text(&skip.path),
                shown_text(&skip.reason)
            ));
        }
        return Err(text);
    }

    let messages = build_absence_messages(&bundle, &claims, &scans, options);
    eprintln!("Calling Savant…");
    let call = call_savant_messages(
        &messages,
        &common.model,
        common.effort,
        &api_key,
        &base_url,
        &bundle.nonce,
    );
    eprintln!("Elapsed: {:.1}s", call.elapsed_secs);
    if let Some(usage) = &call.usage {
        eprintln!("Usage: {}", usage_line(usage));
    }

    let run_meta = RunMeta {
        model: common.model.clone(),
        finish_reason: call.finish_reason.clone(),
        usage: call.usage.clone(),
        call_error: None,
    };
    let mut report = match (&call.error, &call.content) {
        (Some(error), _) => {
            AbsenceReport::failed(&bundle, &claims, &scans, &run_meta, error.clone(), options)
        }
        (None, Some(content)) => match parse_absence_reply(content) {
            Ok(reply) => verify_absence(&bundle, &claims, &scans, &reply, &run_meta, options),
            Err(error) => AbsenceReport::failed(
                &bundle,
                &claims,
                &scans,
                &run_meta,
                format!("could not parse Savant reply: {error}"),
                options,
            ),
        },
        (None, None) => AbsenceReport::failed(
            &bundle,
            &claims,
            &scans,
            &run_meta,
            "Savant call produced no content",
            options,
        ),
    };

    let mut meta = run_meta_json(
        &common.model,
        common.effort,
        call.http_status,
        call.elapsed_secs,
        skipped_note.as_deref(),
    );
    if let Some(object) = meta.as_object_mut() {
        object.insert("max_occurrences".to_string(), json!(args.max_occurrences));
    }
    let response_document = response_document(&call, meta);
    let mut repair_documents: Vec<(String, Value)> = Vec::new();

    if common.repair_rounds > 0 {
        let mut conversation = messages;
        let mut prior_reply_content = call.content.clone().unwrap_or_default();

        for offset in 0..common.repair_rounds {
            let round = u32::try_from(offset.saturating_add(2)).unwrap_or(u32::MAX);
            let asked_count = teachable_absence(&report).len();
            if asked_count == 0 {
                break;
            }

            let Some(repair_messages) = build_absence_repair_messages(
                &bundle,
                &conversation,
                &prior_reply_content,
                &report,
                RepairOptions::default(),
                options,
            ) else {
                break;
            };
            let feedback = repair_messages.last().cloned();

            eprintln!(
                "Repair round {round}: re-asking Savant about {}",
                count_of(asked_count, "claim", "claims")
            );
            let repair_call = call_savant_messages(
                &repair_messages,
                &common.model,
                common.effort,
                &api_key,
                &base_url,
                &bundle.nonce,
            );
            eprintln!(
                "Repair round {round}: elapsed {:.1}s",
                repair_call.elapsed_secs
            );
            if let Some(usage) = &repair_call.usage {
                eprintln!("Repair round {round}: usage: {}", usage_line(usage));
            }

            let repair_meta = RunMeta {
                model: common.model.clone(),
                finish_reason: repair_call.finish_reason.clone(),
                usage: repair_call.usage.clone(),
                call_error: None,
            };
            let repair_result = match (&repair_call.error, &repair_call.content) {
                (Some(error), _) => Err(error.clone()),
                (None, Some(content)) => parse_absence_reply(content)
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

            report = merge_absence_round(
                report,
                round,
                repair_result,
                &repair_meta,
                &bundle,
                &claims,
                &scans,
                options,
            );

            if succeeded {
                conversation = repair_messages;
                prior_reply_content = repair_call.content.clone().unwrap_or_default();
            } else {
                break;
            }
        }
    }

    let render_options = AbsenceRenderOptions {
        json_path: common
            .json
            .as_deref()
            .map(|path| path.display().to_string()),
    };
    write_absence_outputs(
        &report,
        &bundle,
        &response_document,
        &common,
        &repair_documents,
        &render_options,
    )?;

    print!("{}", render_absence_text_with(&report, &render_options));
    Ok(report.exit_code())
}

/// UX 6: a missing path names the flag it came from.
fn check_exists(flag: &str, paths: &[PathBuf]) -> Result<(), String> {
    for path in paths {
        match fs::metadata(path) {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(format!(
                    "{flag} {} does not exist. Check the path (inside Docker, is it mounted?).",
                    shown_path(path)
                ))
            }
            Err(error) => {
                return Err(format!(
                    "{flag} {} cannot be read: {}",
                    shown_path(path),
                    shown_text(&error.to_string())
                ))
            }
        }
    }
    Ok(())
}

/// Over budget is always refused in absence mode: a cut record proves
/// nothing, so calling Savant would only buy NOT RUN verdicts (UX 13).
fn budget_refusal(estimated: usize, max: usize, allow_truncate: bool) -> Option<String> {
    if estimated <= max {
        return None;
    }
    let numbers = format!(
        "Budget: {} of {} tokens.",
        thousands(estimated),
        thousands(max)
    );
    if allow_truncate {
        Some(format!(
            "{numbers} Evidence must be cut to fit, so every claim would be NOT RUN. Not calling Savant. Narrow with --exclude/--ext, or raise --max-input-tokens."
        ))
    } else {
        Some(format!(
            "{numbers} Over budget, so Savant was not called. Narrow with --exclude/--ext, or raise --max-input-tokens."
        ))
    }
}

fn budget_ok_line(estimated: usize, max: usize) -> String {
    format!(
        "Budget: {} of {} tokens. OK.",
        thousands(estimated),
        thousands(max)
    )
}

fn dry_run(
    bundle: &Bundle,
    claims: &[AbsenceClaim],
    scans: &[ClaimScan],
    common: &CommonRunArgs,
    options: AbsenceOptions,
    estimated: usize,
    verbose: bool,
) -> i32 {
    let mut warnings: Vec<String> = Vec::new();

    for claim in claims {
        let scan = scans.iter().find(|scan| scan.claim_id == claim.id);
        let occurrences = scan.map(|scan| scan.occurrences.as_slice()).unwrap_or(&[]);
        let mut per_file: BTreeMap<&str, usize> = BTreeMap::new();
        for occurrence in occurrences {
            let count = per_file.entry(occurrence.file.as_str()).or_insert(0);
            *count = count.saturating_add(1);
        }
        let id = shown_text(&claim.id);
        println!("{id}  {}", shown_text(&claim.statement));
        let terms: Vec<String> = claim
            .terms
            .iter()
            .map(String::as_str)
            .map(shown_text)
            .collect();
        println!("  terms: {}", terms.join(" | "));
        println!(
            "  {} in {}{}",
            count_of(occurrences.len(), "occurrence", "occurrences"),
            count_of(per_file.len(), "file", "files"),
            if per_file.is_empty() { "" } else { ":" }
        );

        let mut entries: Vec<(&str, usize)> = per_file.into_iter().collect();
        entries.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        for (file, count) in entries.iter().take(10) {
            println!("    {} ({file}): {count}", path_for(bundle, file));
        }
        if entries.len() > 10 {
            println!(
                "    … and {} more",
                count_of(entries.len().saturating_sub(10), "file", "files")
            );
        }
        println!();

        if occurrences.is_empty() {
            warnings.push(format!(
                "{id}: its terms appear nowhere in the evidence. If Savant finds no paraphrase either, it will be PROVEN ABSENT on the weakest grounds. Consider adding terms."
            ));
        }
        if occurrences.len() > options.max_occurrences {
            warnings.push(format!(
                "{id}: {} occurrences, more than --max-occurrences {}. It will be NOT RUN. Use narrower terms.",
                occurrences.len(),
                options.max_occurrences
            ));
        }
        // UX 16: a term that only occurs inside longer words probably needs
        // those forms as terms of their own.
        for stats in scan.map(|scan| scan.term_stats.as_slice()).unwrap_or(&[]) {
            if stats.inside_words == 0 {
                continue;
            }
            let examples: Vec<String> = stats
                .examples
                .iter()
                .map(|form| format!("\"{}\"", shown_text(form)))
                .collect();
            warnings.push(format!(
                "{id} term \"{}\": {} whole-word {}; {} more inside longer words ({}). Add those forms as terms if they should count.",
                shown_text(&stats.term),
                stats.whole_word,
                if stats.whole_word == 1 { "match" } else { "matches" },
                stats.inside_words,
                examples.join(", ")
            ));
        }
    }

    let involuntary: Vec<&SkippedPath> = bundle
        .skipped
        .iter()
        .filter(|skip| skip.kind == SkipKind::Involuntary)
        .collect();
    if !involuntary.is_empty() {
        let mut text = format!(
            "{} could not be read, so a real run would be INCOMPLETE and every claim NOT RUN. Fix them, or leave them out on purpose with --exclude:",
            count_of(involuntary.len(), "path", "paths")
        );
        for skip in &involuntary {
            text.push_str(&format!(
                "\n      {} ({})",
                shown_text(&skip.path),
                shown_text(&skip.reason)
            ));
        }
        warnings.push(text);
    }

    if !warnings.is_empty() {
        println!("Warnings:");
        for warning in &warnings {
            println!("  - {warning}");
        }
    }

    let refusal = budget_refusal(estimated, common.max_input_tokens, common.allow_truncate);
    match &refusal {
        Some(text) => println!("{text}"),
        None => println!("{}", budget_ok_line(estimated, common.max_input_tokens)),
    }
    if refusal.is_some() {
        println!("Next: narrow the evidence, then run --dry-run again.");
    } else if !involuntary.is_empty() {
        println!("Next: fix or --exclude the unreadable paths above, then run again without --dry-run (needs SUBQ_API_KEY).");
    } else {
        println!("Next: run again without --dry-run (needs SUBQ_API_KEY).");
    }

    let evidence = bundle
        .files
        .iter()
        .filter(|file| file.role == Role::Evidence)
        .count();
    if verbose {
        print_bundle_index(bundle);
        if let Some(note) = build_skip_list(&bundle.skipped) {
            println!("{note}");
        }
    } else {
        println!(
            "Index: {} (1 claims file, {evidence} evidence); add --verbose to list them.",
            count_of(bundle.files.len(), "file", "files")
        );
        if !bundle.skipped.is_empty() {
            println!(
                "Skipped {} ({}); add --verbose to list them.",
                count_of(bundle.skipped.len(), "path", "paths"),
                skip_summary(&bundle.skipped, None)
            );
        }
    }
    if common.out.is_some() || common.json.is_some() || common.save_run.is_some() {
        println!("Dry run: no output files written.");
    }
    if refusal.is_some() {
        2
    } else {
        0
    }
}

fn build_skip_list(skipped: &[SkippedPath]) -> Option<String> {
    if skipped.is_empty() {
        return None;
    }
    let mut out = format!("Skipped paths ({}):", skipped.len());
    for skip in skipped {
        out.push_str(&format!(
            "\n  - [{}] {}",
            shown_text(&skip.reason),
            shown_text(&skip.path)
        ));
    }
    Some(out)
}

fn thousands(value: usize) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len().saturating_add(digits.len() / 3));
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && digits.len().saturating_sub(index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn count_of(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("{count} {one}")
    } else {
        format!("{count} {many}")
    }
}

/// Review fix M5: every outside string printed to the terminal is one
/// escaped line.
fn shown_text(text: &str) -> String {
    sanitize(
        text,
        SanitizeOpts {
            single_line: true,
            max_chars: 200,
        },
    )
}

fn shown_path(path: &Path) -> String {
    shown_text(&path.display().to_string())
}

fn path_for(bundle: &Bundle, file_id: &str) -> String {
    shown_text(
        bundle
            .files
            .iter()
            .find(|file| file.id == file_id)
            .map(|file| file.path.as_str())
            .unwrap_or(file_id),
    )
}

fn bundle_claims_path(bundle: &Bundle) -> String {
    bundle
        .files
        .iter()
        .find(|file| file.role == Role::Claims)
        .map(|file| file.path.clone())
        .unwrap_or_default()
}

/// UX 11: every error line starts with the claims file's name.
fn claims_error(path: &str, errors: Vec<ClaimsError>) -> String {
    let path = shown_text(path);
    let count = errors.len();
    let mut out = format!(
        "The claims file has {}:\n",
        count_of(count, "problem", "problems")
    );
    for error in errors {
        out.push_str(&format!("  {path} {error}\n"));
    }
    out.push_str(if count == 1 {
        "Fix the line above, then run again."
    } else {
        "Fix every line above, then run again."
    });
    out
}

fn write_absence_outputs(
    report: &AbsenceReport,
    bundle: &Bundle,
    response: &Value,
    common: &CommonRunArgs,
    repair_documents: &[(String, Value)],
    render_options: &AbsenceRenderOptions,
) -> Result<(), String> {
    if let Some(path) = &common.out {
        write_text_file(path, &render_absence_markdown_with(report, render_options))?;
    }
    if let Some(path) = &common.json {
        write_text_file(path, &render_absence_json(report))?;
    }
    if let Some(dir) = &common.save_run {
        std::fs::create_dir_all(dir).map_err(|error| {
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

/// Replay an absence run from a saved run directory.
pub fn replay_absence_from_dir(dir: &Path) -> Result<AbsenceReplayOutcome, String> {
    let saved = crate::load_saved_run(dir)?;
    if saved.bundle.mode != Mode::Absence {
        return Err(format!(
            "'{}' is a {} run, not an absence run",
            dir.display(),
            saved.bundle.mode
        ));
    }
    let max_occurrences = saved
        .response
        .pointer("/meta/max_occurrences")
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
        .unwrap_or(DEFAULT_MAX_OCCURRENCES);
    let report = replay_absence_run(
        &saved.bundle,
        &saved.response,
        &saved.repairs,
        max_occurrences,
    )?;
    Ok(AbsenceReplayOutcome { report })
}
