//! The `absence` subcommand: prove negative claims over a whole record.

use std::collections::BTreeMap;
use std::env;
use std::path::Path;

use savant_verify_core::absence::{
    build_absence_messages, build_absence_repair_messages, merge_absence_round,
    parse_absence_claims, parse_absence_reply, replay_absence_run, scan_bundle, teachable_absence,
    verify_absence, AbsenceClaim, AbsenceOptions, AbsenceReport, ClaimScan, ClaimsError,
    DEFAULT_MAX_OCCURRENCES,
};
use savant_verify_core::absence_render::{
    render_absence_json, render_absence_markdown, render_absence_text,
};
use savant_verify_core::bundle::{Bundle, Role, SkippedPath};
use savant_verify_core::mode::Mode;
use savant_verify_core::repair::RepairOptions;
use savant_verify_core::sanitize::{sanitize, SanitizeOpts};
use savant_verify_core::verify::RunMeta;
use serde_json::{json, Value};

use crate::{
    budget_decision, build_skipped_note, call_savant_messages, collect_role, currency_overrides,
    generate_nonce, normalize_extensions, print_bundle_index, print_truncations, repair_document,
    response_document, run_meta_json, savant_base_url, usage_line, write_text_file, AbsenceArgs,
    CollectOptions, CommonRunArgs,
};

/// Replay result for an absence run.
pub struct AbsenceReplayOutcome {
    pub report: AbsenceReport,
}

/// Run one absence audit.
pub fn run_absence(args: AbsenceArgs) -> Result<i32, String> {
    // Claims are parsed before any key check or call.
    let extensions = normalize_extensions(&args.common.ext);
    let collect = CollectOptions {
        extensions: &extensions,
        excludes: &args.common.exclude,
    };
    let mut skips = Vec::new();
    let claims_inputs = collect_role(&args.claims, Role::Claims, &collect, &mut skips)?;
    if claims_inputs.len() != 1 {
        return Err(format!(
            "absence mode needs exactly one claims file, found {}. Pass one --claims file or a directory holding one.",
            claims_inputs.len()
        ));
    }
    let claims = match claims_inputs.first() {
        Some((_, _, text)) => parse_absence_claims(text).map_err(claims_error)?,
        None => {
            return Err(
                "absence mode needs exactly one claims file. Pass --claims PATH.".to_string(),
            )
        }
    };

    if args.evidence.is_empty() {
        return Err("no evidence paths given; pass --evidence DIR.".to_string());
    }
    let evidence_inputs = collect_role(&args.evidence, Role::Evidence, &collect, &mut skips)?;
    if evidence_inputs.is_empty() {
        return Err(
            "no evidence files found after filtering; check the paths, --ext and --exclude."
                .to_string(),
        );
    }

    let skipped_note = build_skipped_note(&skips);
    let overrides = currency_overrides(&args.common)?;
    let nonce = generate_nonce()?;
    let mut inputs = claims_inputs;
    inputs.extend(evidence_inputs);

    let mut bundle = Bundle::new(Mode::Absence, nonce, inputs);
    bundle.apply_currency_overrides(overrides);
    // Review fix H1: skips travel in the bundle, so bundle.json records them
    // and replay reproduces exactly what the live run decided.
    bundle.skipped = skips
        .iter()
        .map(|skip| SkippedPath {
            path: skip.path.clone(),
            reason: skip.reason.clone(),
            kind: skip.cause.kind(),
            cause: skip.cause,
        })
        .collect();
    let options = AbsenceOptions {
        max_occurrences: args.max_occurrences,
    };
    let scans = scan_bundle(&claims, &bundle);
    let estimated = bundle.estimated_tokens();

    if args.common.dry_run {
        return dry_run(
            &mut bundle,
            &claims,
            &scans,
            &args.common,
            options,
            skipped_note.as_deref(),
            estimated,
        );
    }

    eprintln!("files: {}", bundle.files.len());
    eprintln!("estimated tokens: {estimated}");
    let decision = budget_decision(
        &mut bundle,
        args.common.max_input_tokens,
        args.common.allow_truncate,
    )?;
    eprintln!("budget: {decision}");
    if !bundle.truncations.is_empty() {
        eprintln!("truncated {} evidence file(s)", bundle.truncations.len());
        eprintln!(
            "warning: every absence claim will be NOT RUN because the whole record was not read."
        );
    }

    let api_key = match env::var("SUBQ_API_KEY") {
        Ok(value) if !value.trim().is_empty() => value.trim().to_string(),
        _ => return Err("SUBQ_API_KEY is not set; no Savant call was made.".to_string()),
    };
    let base_url = savant_base_url()?;

    let messages = build_absence_messages(&bundle, &claims, &scans, options);
    eprintln!("calling Savant…");
    let call = call_savant_messages(
        &messages,
        &args.common.model,
        args.common.effort,
        &api_key,
        &base_url,
        &bundle.nonce,
    );
    eprintln!("elapsed: {:.1}s", call.elapsed_secs);
    if let Some(usage) = &call.usage {
        eprintln!("usage: {}", usage_line(usage));
    }

    let run_meta = RunMeta {
        model: args.common.model.clone(),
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
        &args.common.model,
        args.common.effort,
        call.http_status,
        call.elapsed_secs,
        skipped_note.as_deref(),
    );
    if let Some(object) = meta.as_object_mut() {
        object.insert("max_occurrences".to_string(), json!(args.max_occurrences));
    }
    let response_document = response_document(&call, meta);
    let mut repair_documents: Vec<(String, Value)> = Vec::new();

    if args.common.repair_rounds > 0 {
        let mut conversation = messages;
        let mut prior_reply_content = call.content.clone().unwrap_or_default();

        for offset in 0..args.common.repair_rounds {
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

            eprintln!("repair round {round}: asking about {asked_count} claim(s)");
            let repair_call = call_savant_messages(
                &repair_messages,
                &args.common.model,
                args.common.effort,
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
                model: args.common.model.clone(),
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
                &args.common.model,
                args.common.effort,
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

    write_absence_outputs(
        &report,
        &bundle,
        &response_document,
        &args.common,
        &repair_documents,
    )?;

    print!("{}", render_absence_text(&report));
    Ok(report.exit_code())
}

fn dry_run(
    bundle: &mut Bundle,
    claims: &[AbsenceClaim],
    scans: &[ClaimScan],
    common: &CommonRunArgs,
    options: AbsenceOptions,
    skipped_note: Option<&str>,
    estimated: usize,
) -> Result<i32, String> {
    print_bundle_index(bundle);
    println!("estimated tokens: {estimated}");

    for claim in claims {
        let occurrences = scans
            .iter()
            .find(|scan| scan.claim_id == claim.id)
            .map(|scan| scan.occurrences.as_slice())
            .unwrap_or(&[]);
        let mut per_file: BTreeMap<&str, usize> = BTreeMap::new();
        for occurrence in occurrences {
            *per_file.entry(occurrence.file.as_str()).or_insert(0) += 1;
        }
        let id = shown(&claim.id);
        println!(
            "{}: {} {} in {} {}",
            id,
            occurrences.len(),
            if occurrences.len() == 1 {
                "occurrence"
            } else {
                "occurrences"
            },
            per_file.len(),
            if per_file.len() == 1 { "file" } else { "files" }
        );

        let mut entries: Vec<(&str, usize)> = per_file.into_iter().collect();
        entries.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        for (file, count) in entries.iter().take(10) {
            println!("    {}: {}", path_for(bundle, file), count);
        }
        if entries.len() > 10 {
            println!(
                "    ... and {} more files",
                entries.len().saturating_sub(10)
            );
        }

        if occurrences.is_empty() {
            println!(
                "warning: {}: its terms appear nowhere in the evidence. If Savant finds no paraphrase either, it will be PROVEN ABSENT on the weakest grounds. Consider adding terms.",
                id
            );
        }
        if occurrences.len() > options.max_occurrences {
            println!(
                "warning: {}: {} occurrences, more than --max-occurrences {}. It will be NOT RUN. Use narrower terms.",
                id, occurrences.len(), options.max_occurrences
            );
        }
    }

    match budget_decision(bundle, common.max_input_tokens, common.allow_truncate) {
        Ok(decision) => println!("budget: {decision}"),
        Err(error) => {
            println!("budget: refused: {error}");
            if let Some(note) = skipped_note {
                println!("{note}");
            }
            return Ok(2);
        }
    }

    if !bundle.truncations.is_empty() && common.allow_truncate {
        println!("warning: evidence was truncated; every absence claim will be NOT RUN.");
    }
    print_truncations(bundle);
    if let Some(note) = skipped_note {
        println!("{note}");
    }
    if common.out.is_some() || common.json.is_some() || common.save_run.is_some() {
        println!("dry run: no output files written");
    }
    Ok(0)
}

/// Review fix M5: outside text printed to the terminal is one escaped line.
fn shown(text: &str) -> String {
    sanitize(
        text,
        SanitizeOpts {
            single_line: true,
            max_chars: 200,
        },
    )
}

fn path_for(bundle: &Bundle, file_id: &str) -> String {
    shown(
        bundle
            .files
            .iter()
            .find(|file| file.id == file_id)
            .map(|file| file.path.as_str())
            .unwrap_or(file_id),
    )
}

fn claims_error(errors: Vec<ClaimsError>) -> String {
    let mut out = String::from("the claims file has problems:\n");
    for error in errors {
        out.push_str(&format!("  {error}\n"));
    }
    out.push_str("Fix every line above, then run again.");
    out
}

fn write_absence_outputs(
    report: &AbsenceReport,
    bundle: &Bundle,
    response: &Value,
    common: &CommonRunArgs,
    repair_documents: &[(String, Value)],
) -> Result<(), String> {
    if let Some(path) = &common.out {
        write_text_file(path, &render_absence_markdown(report))?;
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
