//! Rendering for absence reports: terminal text, Markdown, JSON and the
//! browser's view model.
//!
//! Text and Markdown are for a person reading the result; JSON is the complete
//! record and is never capped. [`absence_view`] carries every human-facing
//! string, built by the same helpers as text and Markdown, so the browser
//! never re-implements a sentence. Every string that came from outside goes
//! through [`sanitize`] before it is shown, and Markdown prose is escaped
//! after that. Prose Savant wrote is always labelled as Savant's.

use std::collections::BTreeSet;

use serde::Serialize;

use crate::absence::{
    skip_summary, AbsenceClaimResult, AbsenceReport, AbsenceVerdict, CheckedAbsenceMention,
    OccurrenceRef, Stance,
};
use crate::bundle::SkipKind;
use crate::sanitize::{sanitize, SanitizeOpts};

const QUOTE_MAX_CHARS: usize = 400;
const FIELD_MAX_CHARS: usize = 200;
const NOTE_MAX_CHARS: usize = 300;
const REASON_MAX_CHARS: usize = 400;
const TEXT_LIST_MAX: usize = 20;
const MARKDOWN_LIST_MAX: usize = 100;
const PLACES_IN_REASON: usize = 5;

/// The closing line under every PROVEN ABSENT and CONTESTED block.
pub const STANCE_CAVEAT: &str = "Quotes are checked by code; stances are Savant's reading.";

/// Labels for prose Savant wrote, so it is never read as a code fact.
pub const SAVANT_NOTE: &str = "Savant's note:";
/// Label for Savant's per-claim explanation.
pub const SAVANT_EXPLANATION: &str = "Savant's explanation:";
/// Label for what else Savant searched for.
pub const SAVANT_ALSO_SEARCHED: &str = "Savant also searched for:";
/// Label for Savant's coverage notes.
pub const SAVANT_COVERAGE_NOTES: &str = "Coverage notes from Savant:";

/// The closing section of the Markdown report.
const WHAT_THIS_PROVES_MD: &str =
    "Code checked every quote against the cited lines, and checked that every place the \
         terms occur is covered by a passing quote that holds the term on that line. It does \
         not prove Savant's stances are right: `asserts`, `denies` and `unrelated` are \
         Savant's reading. It also cannot see a mention that uses none of the terms unless \
         Savant reports it.";

/// Marker of the human reason that lists unaccounted places; the renderer
/// shows those places from the structured list instead.
const UNACCOUNTED_MARKER: &str = "not explained by a checked quote";

/// Rendering choices that are not part of the report itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AbsenceRenderOptions {
    /// The `--json` path the full report was written to, if any. Capped lists
    /// point there; without it they say how to get the full list.
    pub json_path: Option<String>,
}

impl AbsenceRenderOptions {
    fn see_all(&self) -> String {
        match &self.json_path {
            Some(path) => format!("see {} for all", clean(path, FIELD_MAX_CHARS)),
            None => "rerun with --json FILE to see all".to_string(),
        }
    }
}

/// Render the plain terminal report with default options.
pub fn render_absence_text(report: &AbsenceReport) -> String {
    render_absence_text_with(report, &AbsenceRenderOptions::default())
}

/// Render the Markdown report with default options.
pub fn render_absence_markdown(report: &AbsenceReport) -> String {
    render_absence_markdown_with(report, &AbsenceRenderOptions::default())
}

/// Render the plain terminal report.
pub fn render_absence_text_with(report: &AbsenceReport, options: &AbsenceRenderOptions) -> String {
    let mut out = String::new();
    out.push_str(&summary_line(report));
    out.push('\n');
    if let Some(scope) = scope_line(report) {
        out.push_str(&scope);
        out.push('\n');
    }

    if report.status == crate::verify::RunStatus::Incomplete {
        out.push_str("!!!!!!!!!!!!!!!!!!!! INCOMPLETE !!!!!!!!!!!!!!!!!!!!\n");
        for reason in incomplete_lines(report) {
            out.push_str(&format!("  - {reason}\n"));
        }
    }
    out.push('\n');

    for claim in &report.claims {
        render_claim_text(&mut out, report, claim, options);
    }

    if let Some(notes) = coverage_notes_line(report) {
        out.push_str(&notes);
        out.push('\n');
    }
    if !report.run_notes.is_empty() {
        out.push_str("Run notes:\n");
        for note in run_note_lines(report) {
            out.push_str(&format!("  - {note}\n"));
        }
    }
    for round in &report.rounds {
        out.push_str(&pass_line(round));
        out.push('\n');
    }

    out
}

/// Render the Markdown report.
pub fn render_absence_markdown_with(
    report: &AbsenceReport,
    options: &AbsenceRenderOptions,
) -> String {
    let mut out = String::new();
    out.push_str("# Absence report\n\n");
    out.push_str(&format!("**{}**\n\n", md(&summary_line(report), 400)));
    if let Some(scope) = scope_line(report) {
        out.push_str(&format!("{}\n\n", md(&scope, 1000)));
    }

    if report.status == crate::verify::RunStatus::Incomplete {
        out.push_str("> **INCOMPLETE**\n>\n");
        for reason in incomplete_lines(report) {
            out.push_str(&format!("> - {}\n", md_escape(&reason)));
        }
        out.push('\n');
    }

    out.push_str("| Claim | Verdict | Statement | Occurrences | Read and explained | Mentions |\n");
    out.push_str("|---|---|---|---:|---:|---:|\n");
    for claim in &report.claims {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            md(&claim.id, 80),
            md(&claim.verdict.to_string(), 40),
            md(&claim.statement, FIELD_MAX_CHARS),
            claim.occurrences.len(),
            claim.accounted,
            claim.mentions.len()
        ));
    }
    out.push('\n');

    for claim in &report.claims {
        render_claim_markdown(&mut out, report, claim, options);
    }

    if let Some(notes) = coverage_notes_text(report) {
        out.push_str("## Coverage notes from Savant\n\n");
        out.push_str(&format!("{}\n\n", md_escape(&notes)));
    }
    if !report.run_notes.is_empty() {
        out.push_str("## Run notes\n\n");
        for note in run_note_lines(report) {
            out.push_str(&format!("- {}\n", md_escape(&note)));
        }
        out.push('\n');
    }
    if !report.rounds.is_empty() {
        out.push_str("## Repair passes\n\n");
        for round in &report.rounds {
            out.push_str(&format!("- {}\n", md(&pass_line(round), 600)));
        }
        out.push('\n');
    }
    if !report.skipped.is_empty() {
        out.push_str("## Skipped paths\n\n");
        for skip in report.skipped.iter().take(MARKDOWN_LIST_MAX) {
            out.push_str(&format!(
                "- {} ({}, {})\n",
                md(&skip.path, FIELD_MAX_CHARS),
                md(&skip.reason, FIELD_MAX_CHARS),
                match skip.kind {
                    SkipKind::Scope => "out of scope",
                    SkipKind::Involuntary => "not read",
                }
            ));
        }
        let omitted = report.skipped.len().saturating_sub(MARKDOWN_LIST_MAX);
        if omitted > 0 {
            out.push_str(&format!(
                "- … and {omitted} more ({})\n",
                md(&options.see_all(), 300)
            ));
        }
        out.push('\n');
    }

    out.push_str("## What this proves\n\n");
    out.push_str(WHAT_THIS_PROVES_MD);
    out.push('\n');
    out
}

/// Render the complete JSON report. Nothing is capped here.
pub fn render_absence_json(report: &AbsenceReport) -> String {
    match serde_json::to_string_pretty(report) {
        Ok(text) => text,
        Err(_) => "{\"error\":\"could not serialize report\"}".to_string(),
    }
}

/// `Absence: 1 found · 1 contested · 1 not run · 1 proven absent (4 claims,
/// 101 evidence files)`. Every count is always shown, problems first.
pub fn summary_line(report: &AbsenceReport) -> String {
    let totals = &report.totals;
    format!(
        "Absence: {} found · {} contested · {} not run · {} proven absent ({}, {})",
        totals.found,
        totals.contested,
        totals.not_run,
        totals.proven_absent,
        count_of(report.claims.len(), "claim", "claims"),
        count_of(report.evidence_files, "evidence file", "evidence files"),
    )
}

fn scope_line(report: &AbsenceReport) -> Option<String> {
    let summary = skip_summary(&report.skipped, Some(SkipKind::Scope));
    if summary.is_empty() {
        None
    } else {
        Some(format!("Out of scope by your flags: {summary}."))
    }
}

fn pass_line(round: &crate::verify::RoundSummary) -> String {
    let name = match round.round {
        2 => "Second pass".to_string(),
        3 => "Third pass".to_string(),
        4 => "Fourth pass".to_string(),
        other => format!("Pass {other}"),
    };
    let asked = count_of(round.asked, "claim", "claims");
    match &round.error {
        Some(error) => format!(
            "{name}: re-asked Savant about {asked}; it failed, so nothing changed: {}",
            clean(error, NOTE_MAX_CHARS)
        ),
        None => format!(
            "{name}: re-asked Savant about {asked}; {} changed.",
            count_of(round.changed, "answer", "answers")
        ),
    }
}

fn count_of(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("{count} {one}")
    } else {
        format!("{count} {many}")
    }
}

fn passing(claim: &AbsenceClaimResult, stance: Stance) -> Vec<&CheckedAbsenceMention> {
    claim
        .mentions
        .iter()
        .filter(|mention| mention.passes() && mention.stance_kind() == Some(stance))
        .collect()
}

fn failing(claim: &AbsenceClaimResult) -> Vec<&CheckedAbsenceMention> {
    claim
        .mentions
        .iter()
        .filter(|mention| !mention.passes())
        .collect()
}

fn render_claim_text(
    out: &mut String,
    report: &AbsenceReport,
    claim: &AbsenceClaimResult,
    options: &AbsenceRenderOptions,
) {
    out.push_str(&format!(
        "{}  {}  {}\n",
        claim.verdict,
        clean(&claim.id, 80),
        clean(&claim.statement, 300)
    ));
    for line in claim_reason_lines(report, claim, TEXT_LIST_MAX, options) {
        out.push_str(&format!("{line}\n"));
    }

    for group in quote_groups(claim) {
        match group.kind {
            GroupKind::Unrelated => {
                out.push_str(&format!("{}: {}\n", group.title, group.mentions.len()));
            }
            GroupKind::Failed => {
                out.push_str(&format!("{}:\n", group.title));
                for mention in group.mentions.iter().take(TEXT_LIST_MAX) {
                    render_mention_text(out, report, mention, true);
                    for problem in mention_problems(report, mention) {
                        out.push_str(&format!("    - {problem}\n"));
                    }
                }
                let omitted = group.mentions.len().saturating_sub(TEXT_LIST_MAX);
                if omitted > 0 {
                    out.push_str(&format!("  … and {omitted} more ({})\n", options.see_all()));
                }
            }
            _ => {
                out.push_str(&format!("{}:\n", group.title));
                render_mentions_text(out, report, &group.mentions, group.show_stance, options);
            }
        }
    }

    if let Some(caveat) = caveat_for(claim) {
        out.push_str(caveat);
        out.push('\n');
    }
    out.push('\n');
}

fn render_mentions_text(
    out: &mut String,
    report: &AbsenceReport,
    mentions: &[&CheckedAbsenceMention],
    show_stance: bool,
    options: &AbsenceRenderOptions,
) {
    for mention in mentions.iter().take(TEXT_LIST_MAX) {
        render_mention_text(out, report, mention, show_stance);
    }
    let omitted = mentions.len().saturating_sub(TEXT_LIST_MAX);
    if omitted > 0 {
        out.push_str(&format!("  … and {omitted} more ({})\n", options.see_all()));
    }
}

fn render_mention_text(
    out: &mut String,
    report: &AbsenceReport,
    mention: &CheckedAbsenceMention,
    show_stance: bool,
) {
    let mut head = String::from("  ");
    if show_stance {
        head.push_str(&clean(&mention.stance, 40));
        head.push(' ');
    }
    head.push_str(&location(
        report,
        &mention.mention.file,
        mention.mention.line_start,
        mention.mention.line_end,
    ));
    if let Some(note) = note_text(mention) {
        head.push_str("  ");
        head.push_str(&note);
    }
    out.push_str(&head);
    out.push('\n');
    if !mention.mention.quote.is_empty() {
        out.push_str(&format!(
            "    {}\n",
            clean(&mention.mention.quote, QUOTE_MAX_CHARS)
        ));
    }
}

/// Why a mention was not counted: its check reasons (with the relocation
/// hint, shown as `path:line (F32)`) and a bad stance.
fn mention_problems(report: &AbsenceReport, mention: &CheckedAbsenceMention) -> Vec<String> {
    let mut out: Vec<String> = mention
        .check
        .reasons
        .iter()
        .map(|reason| {
            clean(
                &with_paths(report, &mention.mention.file, reason),
                REASON_MAX_CHARS,
            )
        })
        .collect();
    if mention.stance_kind().is_none() {
        out.push(format!(
            "stance '{}' is not asserts, denies or unrelated",
            clean(&mention.stance, 40)
        ));
    }
    out
}

/// Rewrite a check reason about one file so a person sees its path:
/// `in F32 at line 65` becomes `at docs/x.md:65 (F32)`, and the other
/// `F32` mentions become `docs/x.md (F32)`.
fn with_paths(report: &AbsenceReport, file_id: &str, reason: &str) -> String {
    let Some(path) = report.path_of(file_id).filter(|_| !file_id.is_empty()) else {
        return reason.to_string();
    };
    let at_line = format!("in {file_id} at line ");
    let mut text = String::new();
    let mut rest = reason;
    while let Some(index) = rest.find(&at_line) {
        let after = rest
            .get(index.saturating_add(at_line.len())..)
            .unwrap_or("");
        let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            text.push_str(
                rest.get(..index.saturating_add(at_line.len()))
                    .unwrap_or(""),
            );
            rest = after;
            continue;
        }
        text.push_str(rest.get(..index).unwrap_or(""));
        text.push_str(&format!("at {path}:{digits} ({file_id})"));
        rest = after.get(digits.len()..).unwrap_or("");
    }
    text.push_str(rest);
    for (from, to) in [
        (
            format!("in {file_id} lines "),
            format!("in {path} ({file_id}) lines "),
        ),
        (
            format!("anywhere in {file_id}"),
            format!("anywhere in {path} ({file_id})"),
        ),
        (
            format!("appears in {file_id} at "),
            format!("appears in {path} ({file_id}) at "),
        ),
        (
            format!("is outside {file_id} "),
            format!("is outside {path} ({file_id}) "),
        ),
    ] {
        text = text.replace(&from, &to);
    }
    text
}

fn render_claim_markdown(
    out: &mut String,
    report: &AbsenceReport,
    claim: &AbsenceClaimResult,
    options: &AbsenceRenderOptions,
) {
    out.push_str(&format!("## {} {}\n\n", claim.verdict, md(&claim.id, 80)));
    out.push_str(&format!("**Statement:** {}\n\n", md(&claim.statement, 300)));
    for line in claim_reason_lines(report, claim, MARKDOWN_LIST_MAX, options) {
        // Reason lines are already sanitized; escape them for Markdown.
        out.push_str(&format!("{}\n\n", md_escape(&line)));
    }

    let terms: Vec<String> = claim
        .terms
        .iter()
        .map(|term| inline_code(&clean(term, 80)))
        .collect();
    out.push_str(&format!("**Terms:** {}\n\n", terms.join(", ")));

    for group in quote_groups(claim) {
        out.push_str(&format!("### {}\n\n", group.title));
        if group.kind == GroupKind::Failed {
            for mention in group.mentions.iter().take(MARKDOWN_LIST_MAX) {
                render_mention_markdown(out, report, mention, true);
                for problem in mention_problems(report, mention) {
                    out.push_str(&format!("- {}\n", md_escape(&problem)));
                }
                out.push('\n');
            }
            let omitted = group.mentions.len().saturating_sub(MARKDOWN_LIST_MAX);
            if omitted > 0 {
                out.push_str(&format!(
                    "- … and {omitted} more ({})\n\n",
                    md(&options.see_all(), 300)
                ));
            }
        } else {
            render_mentions_markdown(out, report, &group.mentions, group.show_stance, options);
        }
    }

    if !claim.searched_for.is_empty() {
        out.push_str(&format!(
            "**{SAVANT_ALSO_SEARCHED}** {}\n\n",
            md(&claim.searched_for, QUOTE_MAX_CHARS)
        ));
    }
    if !claim.explanation.is_empty() {
        out.push_str(&format!(
            "**{SAVANT_EXPLANATION}** {}\n\n",
            md(&claim.explanation, QUOTE_MAX_CHARS)
        ));
    }
    if !claim.history.is_empty() {
        out.push_str("**History:**\n\n");
        for line in history_lines(claim) {
            out.push_str(&format!("- {}\n", md_escape(&line)));
        }
        out.push('\n');
    }

    if let Some(caveat) = caveat_for(claim) {
        out.push_str(&format!("> {caveat}\n\n"));
    }
}

fn render_mentions_markdown(
    out: &mut String,
    report: &AbsenceReport,
    mentions: &[&CheckedAbsenceMention],
    show_stance: bool,
    options: &AbsenceRenderOptions,
) {
    for mention in mentions.iter().take(MARKDOWN_LIST_MAX) {
        render_mention_markdown(out, report, mention, show_stance);
    }
    let omitted = mentions.len().saturating_sub(MARKDOWN_LIST_MAX);
    if omitted > 0 {
        out.push_str(&format!(
            "- … and {omitted} more ({})\n\n",
            md(&options.see_all(), 300)
        ));
    }
}

fn render_mention_markdown(
    out: &mut String,
    report: &AbsenceReport,
    mention: &CheckedAbsenceMention,
    show_stance: bool,
) {
    let place = inline_code(&location(
        report,
        &mention.mention.file,
        mention.mention.line_start,
        mention.mention.line_end,
    ));
    if show_stance {
        out.push_str(&format!("**{}** {place}\n\n", md(&mention.stance, 40)));
    } else {
        out.push_str(&format!("{place}\n\n"));
    }
    if let Some(note) = note_text(mention) {
        out.push_str(&format!("{}\n\n", md_escape(&note)));
    }
    if !mention.mention.quote.is_empty() {
        render_quote_markdown(out, &mention.mention.quote);
        out.push('\n');
    }
}

/// The verdict-specific explanation lines under a claim heading. Every line
/// is already sanitized.
fn claim_reason_lines(
    report: &AbsenceReport,
    claim: &AbsenceClaimResult,
    list_limit: usize,
    options: &AbsenceRenderOptions,
) -> Vec<String> {
    match claim.verdict {
        AbsenceVerdict::NotRun => not_run_lines(report, claim, list_limit, options),
        AbsenceVerdict::Found => {
            let asserting = passing(claim, Stance::Asserts);
            vec![format!(
                "The claim is false: {} {} it ({}).",
                asserting.len(),
                if asserting.len() == 1 {
                    "place asserts"
                } else {
                    "places assert"
                },
                mention_places(report, &asserting)
            )]
        }
        AbsenceVerdict::Contested => {
            let asserting = passing(claim, Stance::Asserts);
            let denying = passing(claim, Stance::Denies);
            vec![format!(
                "The claim is false, and the record disagrees with itself: {} {} it ({}) and {} {} it ({}).",
                asserting.len(),
                if asserting.len() == 1 {
                    "place asserts"
                } else {
                    "places assert"
                },
                mention_places(report, &asserting),
                denying.len(),
                if denying.len() == 1 { "denies" } else { "deny" },
                mention_places(report, &denying)
            )]
        }
        AbsenceVerdict::ProvenAbsent => {
            let line = if claim.terms_never_appear {
                "Its terms never appear, and Savant found no paraphrase either. This is the weakest form of proof.".to_string()
            } else if !claim.occurrences.is_empty() {
                let files: BTreeSet<&str> = claim
                    .occurrences
                    .iter()
                    .map(|occurrence| occurrence.file.as_str())
                    .collect();
                format!(
                    "All {} where its terms occur, in {}, were read and explained. None asserts it.",
                    count_of(claim.occurrences.len(), "place", "places"),
                    count_of(files.len(), "file", "files")
                )
            } else {
                "Its terms occur nowhere, and no mention Savant found asserts it.".to_string()
            };
            vec![line]
        }
    }
}

fn mention_places(report: &AbsenceReport, mentions: &[&CheckedAbsenceMention]) -> String {
    let shown: Vec<String> = mentions
        .iter()
        .take(PLACES_IN_REASON)
        .map(|mention| {
            location(
                report,
                &mention.mention.file,
                mention.mention.line_start,
                mention.mention.line_end,
            )
        })
        .collect();
    let omitted = mentions.len().saturating_sub(PLACES_IN_REASON);
    if omitted > 0 {
        format!("{}, and {omitted} more listed below", shown.join(", "))
    } else {
        shown.join(", ")
    }
}

fn not_run_lines(
    report: &AbsenceReport,
    claim: &AbsenceClaimResult,
    list_limit: usize,
    options: &AbsenceRenderOptions,
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut failed_mentions = 0usize;
    for reason in &claim.reasons {
        if report.incomplete_reasons.contains(reason) {
            // Already shown once in the INCOMPLETE block.
            continue;
        }
        if reason.contains(UNACCOUNTED_MARKER) {
            continue;
        }
        if reason.starts_with("Mention ") {
            failed_mentions = failed_mentions.saturating_add(1);
            continue;
        }
        lines.push(clean(reason, REASON_MAX_CHARS));
    }
    if !claim.unaccounted_occurrences.is_empty() {
        let (labels, omitted) =
            occurrence_places(report, &claim.unaccounted_occurrences, list_limit);
        let mut text = format!(
            "{} of {} where its terms occur {} not explained by a checked quote: {labels}",
            claim.unaccounted,
            count_of(claim.occurrences.len(), "place", "places"),
            if claim.unaccounted == 1 {
                "was"
            } else {
                "were"
            }
        );
        if omitted > 0 {
            text.push_str(&format!(" and {omitted} more ({})", options.see_all()));
        }
        text.push('.');
        lines.push(text);
    }
    if failed_mentions > 0 {
        let failed = failing(claim).len();
        lines.push(format!(
            "{} did not check out and {} not counted; see below.",
            count_of(failed, "quote", "quotes"),
            if failed == 1 { "was" } else { "were" }
        ));
    }
    if lines.is_empty() {
        if report.status == crate::verify::RunStatus::Incomplete {
            lines.push("The run is INCOMPLETE (see above), so no claim can be judged.".to_string());
        } else {
            lines.push("It could not be checked.".to_string());
        }
    }
    lines
}

fn occurrence_places(
    report: &AbsenceReport,
    items: &[OccurrenceRef],
    limit: usize,
) -> (String, usize) {
    let shown = items.len().min(limit);
    let labels = occurrence_labels(report, items.get(..shown).unwrap_or(items));
    (labels.join(", "), items.len().saturating_sub(shown))
}

fn occurrence_labels(report: &AbsenceReport, items: &[OccurrenceRef]) -> Vec<String> {
    items
        .iter()
        .map(|item| place(report, &item.file, item.line))
        .collect()
}

/// `docs/x.md:12 (F3)`, sanitized.
fn place(report: &AbsenceReport, file: &str, line: usize) -> String {
    match report.path_of(file).filter(|_| !file.is_empty()) {
        Some(path) => format!("{}:{line} ({})", clean(path, 160), clean(file, 40)),
        None => format!(
            "{}:{line}",
            clean(if file.is_empty() { "?" } else { file }, 80)
        ),
    }
}

/// `docs/x.md:12-14 (F3)`, sanitized.
fn location(report: &AbsenceReport, file: &str, start: usize, end: usize) -> String {
    let lines = if start == 0 && end == 0 {
        "?".to_string()
    } else if start == end {
        start.to_string()
    } else {
        format!("{start}-{end}")
    };
    match report.path_of(file).filter(|_| !file.is_empty()) {
        Some(path) => format!("{}:{lines} ({})", clean(path, 160), clean(file, 40)),
        None => format!(
            "{}:{lines}",
            clean(if file.is_empty() { "?" } else { file }, 80)
        ),
    }
}

// ---------------------------------------------------------------------------
// Pieces shared by text, Markdown and the view. Every string they return is
// already sanitized (single line) and path-mapped.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GroupKind {
    Asserting,
    Denying,
    Beyond,
    Unrelated,
    Failed,
}

impl GroupKind {
    fn key(self) -> &'static str {
        match self {
            GroupKind::Asserting => "asserting",
            GroupKind::Denying => "denying",
            GroupKind::Beyond => "beyond_terms",
            GroupKind::Unrelated => "unrelated",
            GroupKind::Failed => "did_not_check_out",
        }
    }
}

struct QuoteGroup<'a> {
    kind: GroupKind,
    title: &'static str,
    mentions: Vec<&'a CheckedAbsenceMention>,
    show_stance: bool,
}

/// The quote groups of one claim, in report order; empty groups are left out.
fn quote_groups(claim: &AbsenceClaimResult) -> Vec<QuoteGroup<'_>> {
    let beyond: Vec<&CheckedAbsenceMention> = claim
        .mentions
        .iter()
        .filter(|mention| mention.passes() && mention.beyond_terms)
        .collect();
    [
        QuoteGroup {
            kind: GroupKind::Asserting,
            title: "Asserting quotes",
            mentions: passing(claim, Stance::Asserts),
            show_stance: false,
        },
        QuoteGroup {
            kind: GroupKind::Denying,
            title: "Denying quotes",
            mentions: passing(claim, Stance::Denies),
            show_stance: false,
        },
        QuoteGroup {
            kind: GroupKind::Beyond,
            title: "Found beyond the terms",
            mentions: beyond,
            show_stance: true,
        },
        QuoteGroup {
            kind: GroupKind::Unrelated,
            title: "Unrelated mentions",
            mentions: passing(claim, Stance::Unrelated),
            show_stance: false,
        },
        QuoteGroup {
            kind: GroupKind::Failed,
            title: "Quotes that did not check out (not counted)",
            mentions: failing(claim),
            show_stance: true,
        },
    ]
    .into_iter()
    .filter(|group| !group.mentions.is_empty())
    .collect()
}

fn incomplete_lines(report: &AbsenceReport) -> Vec<String> {
    report
        .incomplete_reasons
        .iter()
        .map(|reason| clean(reason, REASON_MAX_CHARS))
        .collect()
}

fn run_note_lines(report: &AbsenceReport) -> Vec<String> {
    report
        .run_notes
        .iter()
        .map(|note| clean(note, QUOTE_MAX_CHARS))
        .collect()
}

fn coverage_notes_text(report: &AbsenceReport) -> Option<String> {
    report
        .coverage_notes
        .as_ref()
        .filter(|notes| !notes.is_empty())
        .map(|notes| clean(notes, QUOTE_MAX_CHARS))
}

fn coverage_notes_line(report: &AbsenceReport) -> Option<String> {
    coverage_notes_text(report).map(|notes| format!("{SAVANT_COVERAGE_NOTES} {notes}"))
}

fn note_text(mention: &CheckedAbsenceMention) -> Option<String> {
    if mention.mention.note.is_empty() {
        None
    } else {
        Some(format!(
            "{SAVANT_NOTE} {}",
            clean(&mention.mention.note, NOTE_MAX_CHARS)
        ))
    }
}

fn history_lines(claim: &AbsenceClaimResult) -> Vec<String> {
    claim
        .history
        .iter()
        .map(|entry| {
            let mut line = format!("Round {}: {}", entry.round, entry.verdict);
            if !entry.reasons.is_empty() {
                line.push_str(": ");
                line.push_str(&clean(&entry.reasons.join("; "), QUOTE_MAX_CHARS));
            }
            line
        })
        .collect()
}

fn caveat_for(claim: &AbsenceClaimResult) -> Option<&'static str> {
    matches!(
        claim.verdict,
        AbsenceVerdict::ProvenAbsent | AbsenceVerdict::Contested
    )
    .then_some(STANCE_CAVEAT)
}

// ---------------------------------------------------------------------------
// The view model for the browser

/// Every human-facing string of an absence report, sanitized and with places
/// shown as `path:line (F3)`. The browser renders only this, so it can never
/// disagree with the text or Markdown report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AbsenceView {
    /// `Absence: 1 found · 1 contested · 1 not run · 1 proven absent (...)`.
    pub summary: String,
    /// `COMPLETE` or `INCOMPLETE`.
    pub status: String,
    pub complete: bool,
    pub incomplete_reasons: Vec<String>,
    /// `Out of scope by your flags: 63 by --ext, 13 by --exclude.`
    pub scope: Option<String>,
    /// Every skipped path: `path (reason, not read)` or `(…, out of scope)`.
    pub skipped: Vec<String>,
    /// How many mentions Savant found beyond the terms, as a sentence.
    pub beyond_terms: Option<String>,
    pub claims: Vec<AbsenceClaimView>,
    /// `Coverage notes from Savant: …`
    pub coverage_notes: Option<String>,
    pub run_notes: Vec<String>,
    /// `Second pass: re-asked Savant about 2 claims; 1 answer changed.`
    pub passes: Vec<String>,
    /// What a capped list says about the rest.
    pub see_all: String,
    pub what_this_proves: String,
}

/// One claim in the view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AbsenceClaimView {
    pub id: String,
    /// Wire name: `PROVEN_ABSENT`, `FOUND`, `CONTESTED` or `NOT_RUN`.
    pub verdict: String,
    /// Label: `PROVEN ABSENT`, `FOUND`, `CONTESTED` or `NOT RUN`.
    pub verdict_label: String,
    pub statement: String,
    /// The one-sentence reason under the heading.
    pub headline: String,
    /// Further reasons (NOT RUN), after the headline.
    pub reasons: Vec<String>,
    pub accounted: usize,
    pub occurrences: usize,
    /// `9 of 11 places read and explained`.
    pub accounting: String,
    pub terms: Vec<String>,
    pub groups: Vec<AbsenceQuoteGroupView>,
    /// Every unaccounted place, as `path:line (F3)`.
    pub unaccounted: Vec<String>,
    /// `Savant also searched for: …`
    pub searched_for: Option<String>,
    /// `Savant's explanation: …`
    pub explanation: Option<String>,
    pub history: Vec<String>,
    pub caveat: Option<String>,
    /// Set when the terms never appear and the headline does not already say so.
    pub warning: Option<String>,
}

/// One group of quotes under a claim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AbsenceQuoteGroupView {
    /// `asserting`, `denying`, `beyond_terms`, `unrelated` or `did_not_check_out`.
    pub key: String,
    pub title: String,
    pub items: Vec<AbsenceQuoteView>,
}

/// One quote in the view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AbsenceQuoteView {
    /// `docs/x.md:12-14 (F3)`.
    pub place: String,
    pub stance: String,
    /// `Savant's note: …`
    pub note: Option<String>,
    /// The quote, sanitized; line breaks kept.
    pub quote: String,
    /// Whether the quote checked out and counts.
    pub counted: bool,
    /// Why it was not counted, with the relocation hint as a path.
    pub problems: Vec<String>,
}

/// Build the browser's view of a report from the same pieces as the text and
/// Markdown renderers.
pub fn absence_view(report: &AbsenceReport, opts: &AbsenceRenderOptions) -> AbsenceView {
    let complete = report.status == crate::verify::RunStatus::Complete;
    let beyond = report.totals.beyond_terms;
    AbsenceView {
        summary: summary_line(report),
        status: if complete { "COMPLETE" } else { "INCOMPLETE" }.to_string(),
        complete,
        incomplete_reasons: incomplete_lines(report),
        scope: scope_line(report),
        skipped: report
            .skipped
            .iter()
            .map(|skip| {
                format!(
                    "{} ({}, {})",
                    clean(&skip.path, FIELD_MAX_CHARS),
                    clean(&skip.reason, FIELD_MAX_CHARS),
                    match skip.kind {
                        SkipKind::Scope => "out of scope",
                        SkipKind::Involuntary => "not read",
                    }
                )
            })
            .collect(),
        beyond_terms: (beyond > 0).then(|| {
            format!(
                "Savant found {} beyond the search terms: a keyword search could not have found {}.",
                count_of(beyond, "mention", "mentions"),
                if beyond == 1 { "it" } else { "them" }
            )
        }),
        claims: report
            .claims
            .iter()
            .map(|claim| claim_view(report, claim, opts))
            .collect(),
        coverage_notes: coverage_notes_line(report),
        run_notes: run_note_lines(report),
        passes: report.rounds.iter().map(pass_line).collect(),
        see_all: opts.see_all(),
        what_this_proves: WHAT_THIS_PROVES_MD.replace('`', ""),
    }
}

fn claim_view(
    report: &AbsenceReport,
    claim: &AbsenceClaimResult,
    opts: &AbsenceRenderOptions,
) -> AbsenceClaimView {
    let mut lines = claim_reason_lines(report, claim, MARKDOWN_LIST_MAX, opts).into_iter();
    let headline = lines.next().unwrap_or_default();
    let total = claim.occurrences.len();
    AbsenceClaimView {
        id: clean(&claim.id, 80),
        verdict: claim.verdict.as_str().to_string(),
        verdict_label: claim.verdict.to_string(),
        statement: clean(&claim.statement, 300),
        headline,
        reasons: lines.collect(),
        accounted: claim.accounted,
        occurrences: total,
        accounting: format!(
            "{} of {} read and explained",
            claim.accounted,
            count_of(total, "place", "places")
        ),
        terms: claim.terms.iter().map(|term| clean(term, 80)).collect(),
        groups: quote_groups(claim)
            .into_iter()
            .map(|group| AbsenceQuoteGroupView {
                key: group.kind.key().to_string(),
                title: group.title.to_string(),
                items: group
                    .mentions
                    .iter()
                    .map(|mention| AbsenceQuoteView {
                        place: location(
                            report,
                            &mention.mention.file,
                            mention.mention.line_start,
                            mention.mention.line_end,
                        ),
                        stance: clean(&mention.stance, 40),
                        note: note_text(mention),
                        quote: sanitize(
                            &mention.mention.quote,
                            SanitizeOpts {
                                single_line: false,
                                max_chars: QUOTE_MAX_CHARS,
                            },
                        ),
                        counted: mention.passes(),
                        problems: if mention.passes() {
                            Vec::new()
                        } else {
                            mention_problems(report, mention)
                        },
                    })
                    .collect(),
            })
            .collect(),
        unaccounted: occurrence_labels(report, &claim.unaccounted_occurrences),
        searched_for: (!claim.searched_for.is_empty()).then(|| {
            format!(
                "{SAVANT_ALSO_SEARCHED} {}",
                clean(&claim.searched_for, QUOTE_MAX_CHARS)
            )
        }),
        explanation: (!claim.explanation.is_empty()).then(|| {
            format!(
                "{SAVANT_EXPLANATION} {}",
                clean(&claim.explanation, QUOTE_MAX_CHARS)
            )
        }),
        history: history_lines(claim),
        caveat: caveat_for(claim).map(str::to_string),
        warning: (claim.terms_never_appear && claim.verdict != AbsenceVerdict::ProvenAbsent).then(
            || {
                "Its terms never appear in the evidence, so only Savant's reading found anything to check. Consider adding terms."
                    .to_string()
            },
        ),
    }
}

fn clean(text: &str, max_chars: usize) -> String {
    sanitize(
        text,
        SanitizeOpts {
            single_line: true,
            max_chars,
        },
    )
}

/// Sanitize, then escape Markdown and HTML metacharacters (review fix M6).
fn md(text: &str, max_chars: usize) -> String {
    md_escape(&clean(text, max_chars))
}

fn md_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(
            ch,
            '\\' | '`' | '*' | '_' | '[' | ']' | '(' | ')' | '<' | '>' | '!' | '|' | '#'
        ) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Inline code whose backtick run is longer than any run inside, padded with
/// spaces so a leading or trailing backtick cannot merge with the fence
/// (review fix M6).
fn inline_code(text: &str) -> String {
    let fence = "`".repeat(longest_backtick_run(text).saturating_add(1));
    format!("{fence} {text} {fence}")
}

fn longest_backtick_run(text: &str) -> usize {
    let mut longest = 0usize;
    let mut run = 0usize;
    for ch in text.chars() {
        if ch == '`' {
            run = run.saturating_add(1);
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    longest
}

fn render_quote_markdown(out: &mut String, quote: &str) {
    let cleaned = sanitize(
        quote,
        SanitizeOpts {
            single_line: false,
            max_chars: QUOTE_MAX_CHARS,
        },
    );
    let fence = "`".repeat(fence_len(&cleaned));
    out.push_str(&fence);
    out.push('\n');
    out.push_str(&cleaned);
    if !cleaned.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&fence);
    out.push('\n');
}

fn fence_len(text: &str) -> usize {
    longest_backtick_run(text).max(2).saturating_add(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::absence::{
        parse_absence_claims, parse_absence_reply, scan_bundle, verify_absence, AbsenceClaimResult,
        AbsenceMention, AbsenceOptions, AbsenceReport, AbsenceTotals, AbsenceVerdict,
        CheckedAbsenceMention, Occurrence, OccurrenceRef,
    };
    use crate::bundle::{Bundle, Role, SkipCause, SkippedPath};
    use crate::mode::Mode;
    use crate::verify::{CitationCheck, RunMeta, RunStatus};

    fn bad(label: &str) -> String {
        format!("{label}\u{1b}[31m\u{202e}\u{200b}")
    }

    fn hostile_report() -> AbsenceReport {
        let hostile = bad("outside");
        AbsenceReport {
            mode: Mode::Absence,
            status: RunStatus::Complete,
            incomplete_reasons: vec![hostile.clone()],
            claims_file: hostile.clone(),
            evidence_files: 1,
            claims: vec![AbsenceClaimResult {
                id: "A1".to_string(),
                statement: hostile.clone(),
                terms: vec![hostile.clone()],
                verdict: AbsenceVerdict::ProvenAbsent,
                reasons: Vec::new(),
                occurrences: vec![Occurrence {
                    file: hostile.clone(),
                    line: 1,
                    terms: vec![hostile.clone()],
                    split_terms: Vec::new(),
                }],
                unaccounted_occurrences: vec![OccurrenceRef {
                    file: hostile.clone(),
                    line: 2,
                }],
                accounted: 1,
                unaccounted: 0,
                mentions: vec![CheckedAbsenceMention {
                    mention: AbsenceMention {
                        file: hostile.clone(),
                        line_start: 1,
                        line_end: 1,
                        quote: hostile.clone(),
                        stance: "asserts".to_string(),
                        note: hostile.clone(),
                    },
                    check: CitationCheck {
                        ok: true,
                        reasons: Vec::new(),
                        stripped_line_numbers: false,
                    },
                    stance: "asserts".to_string(),
                    covered_occurrence: true,
                    beyond_terms: false,
                }],
                searched_for: hostile.clone(),
                explanation: hostile.clone(),
                round: 1,
                history: Vec::new(),
                terms_never_appear: false,
            }],
            totals: AbsenceTotals {
                proven_absent: 1,
                ..AbsenceTotals::default()
            },
            coverage_notes: Some(hostile),
            run_notes: Vec::new(),
            rounds: Vec::new(),
            file_index: Vec::new(),
            skipped: Vec::new(),
        }
    }

    /// A real report: claims and evidence through scan, reply and verify.
    fn report(claims: &str, evidence: &[(&str, &str)], reply: &str) -> AbsenceReport {
        let mut inputs = vec![(Role::Claims, "claims.md".to_string(), claims.to_string())];
        for (path, text) in evidence {
            inputs.push((Role::Evidence, (*path).to_string(), (*text).to_string()));
        }
        let bundle = Bundle::new(Mode::Absence, "nonce".to_string(), inputs);
        let claims = parse_absence_claims(claims).expect("claims");
        let scans = scan_bundle(&claims, &bundle);
        let reply = parse_absence_reply(reply).expect("reply");
        let meta = RunMeta {
            model: "m".to_string(),
            finish_reason: Some("stop".to_string()),
            usage: None,
            call_error: None,
        };
        verify_absence(
            &bundle,
            &claims,
            &scans,
            &reply,
            &meta,
            AbsenceOptions::default(),
        )
    }

    const FOUR_CLAIMS: &str = "## A1 No daemon binds\nterms: daemon\n\n## A2 No proxy\nterms: proxy\n\n## A3 No cache\nterms: cache\n\n## A4 No zzz\nterms: zzzz\n";

    fn four_verdicts() -> AbsenceReport {
        report(
            FOUR_CLAIMS,
            &[(
                "docs/ops.md",
                "the daemon binds 0.0.0.0\nthe proxy is on\nthe proxy is off now\nthe cache line",
            )],
            r#"{"claims":[
                {"id":"A1","mentions":[{"file":"F2","line_start":1,"line_end":1,"quote":"the daemon binds 0.0.0.0","stance":"asserts","note":"binds all"}]},
                {"id":"A2","mentions":[
                    {"file":"F2","line_start":2,"line_end":2,"quote":"the proxy is on","stance":"asserts"},
                    {"file":"F2","line_start":3,"line_end":3,"quote":"the proxy is off now","stance":"denies"}]},
                {"id":"A3","mentions":[{"file":"F2","line_start":3,"line_end":3,"quote":"the cache line","stance":"unrelated"}]},
                {"id":"A4","mentions":[]}]}"#,
        )
    }

    #[test]
    fn outside_text_is_sanitized_in_text_and_markdown() {
        let report = hostile_report();
        let text = render_absence_text(&report);
        let markdown = render_absence_markdown(&report);

        for out in [&text, &markdown] {
            for raw in ['\u{1b}', '\u{202e}', '\u{200b}'] {
                assert!(!out.contains(raw), "raw {raw:?} in:\n{out}");
            }
            assert!(out.contains("\\u{1B}"), "{out}");
            assert!(out.contains("\\u{202E}"), "{out}");
            assert!(out.contains("\\u{200B}"), "{out}");
        }
    }

    #[test]
    fn markdown_prose_and_inline_code_cannot_inject_markup() {
        // Review fix M6.
        let mut report = hostile_report();
        report.claims[0].statement = "[click](http://x) <img src=x> **b** | # h".to_string();
        report.claims[0].terms = vec!["a`b".to_string()];
        report.claims[0].explanation = "![x](y)".to_string();
        let markdown = render_absence_markdown(&report);
        assert!(!markdown.contains("[click](http"), "{markdown}");
        assert!(!markdown.contains(" <img"), "{markdown}");
        assert!(!markdown.contains("![x]"), "{markdown}");
        assert!(
            markdown.contains("\\[click\\]\\(http://x\\) \\<img src=x\\>"),
            "{markdown}"
        );
        assert!(markdown.contains("`` a`b ``"), "{markdown}");
    }

    #[test]
    fn json_report_is_never_capped() {
        let occurrences: Vec<Occurrence> = (1..=500)
            .map(|line| Occurrence {
                file: format!("F{line}"),
                line,
                terms: vec!["daemon".to_string()],
                split_terms: Vec::new(),
            })
            .collect();
        let mut report = hostile_report();
        report.claims[0].occurrences = occurrences;
        report.claims[0].verdict = AbsenceVerdict::NotRun;

        let json = render_absence_json(&report);
        let loaded: AbsenceReport = serde_json::from_str(&json).expect("json round trip");
        assert_eq!(loaded.claims[0].occurrences.len(), 500);
        assert!(json.contains("\"F500\""));
    }

    #[test]
    fn summary_line_shows_every_count_problems_first() {
        let report = four_verdicts();
        let text = render_absence_text(&report);
        assert_eq!(
            text.lines().next(),
            Some("Absence: 1 found · 1 contested · 1 not run · 1 proven absent (4 claims, 1 evidence file)")
        );
    }

    #[test]
    fn blocks_are_verdict_first_and_close_with_the_caveat() {
        let report = four_verdicts();
        let text = render_absence_text(&report);
        let blocks: Vec<&str> = text.split("\n\n").collect();
        let block = |id: &str| -> &str {
            blocks
                .iter()
                .find(|block| {
                    block.split_whitespace().nth(1) == Some(id)
                        || block.split_whitespace().nth(2) == Some(id)
                })
                .copied()
                .unwrap_or("")
        };
        assert!(block("A1").starts_with("FOUND  A1  No daemon binds\nThe claim is false: 1 place asserts it (docs/ops.md:1 (F2))."), "{text}");
        assert!(!block("A1").contains(STANCE_CAVEAT));
        assert!(block("A2").starts_with("CONTESTED  A2"), "{text}");
        assert!(block("A2").trim_end().ends_with(STANCE_CAVEAT), "{text}");
        assert!(block("A3").starts_with("NOT RUN  A3"), "{text}");
        assert!(block("A4").starts_with("PROVEN ABSENT  A4"), "{text}");
        assert!(block("A4").trim_end().ends_with(STANCE_CAVEAT), "{text}");
        // Headings carry the stance; quotes under them do not repeat it.
        assert!(
            block("A1")
                .contains("Asserting quotes:\n  docs/ops.md:1 (F2)  Savant's note: binds all\n"),
            "{text}"
        );
    }

    #[test]
    fn places_render_as_path_line_and_file_id() {
        let report = four_verdicts();
        let text = render_absence_text(&report);
        let markdown = render_absence_markdown(&report);
        // A3's quote holds no term on line 4, so that place is unaccounted.
        assert!(text.contains("docs/ops.md:4 (F2)"), "{text}");
        assert!(
            markdown.contains("`` docs/ops.md:1 (F2) ``")
                || markdown.contains("` docs/ops.md:1 (F2) `"),
            "{markdown}"
        );
        assert!(markdown.contains(
            "| Claim | Verdict | Statement | Occurrences | Read and explained | Mentions |"
        ));
        assert!(
            markdown.contains("| A1 | FOUND | No daemon binds |"),
            "{markdown}"
        );
    }

    #[test]
    fn markdown_ends_with_what_this_proves() {
        let markdown = render_absence_markdown(&four_verdicts());
        let index = markdown.find("## What this proves").expect("section");
        assert!(!markdown[index..].contains("\n## "), "{markdown}");
        assert!(markdown.trim_end().ends_with("Savant reports it."));
    }

    #[test]
    fn failed_quote_shows_its_hint_with_a_path() {
        // UX 15: a line-number slip is the most useful thing on the page.
        let report = report(
            "## A1 No daemon\nterms: daemon\n",
            &[("docs/ops.md", "intro\nthe daemon binds")],
            r#"{"claims":[{"id":"A1","mentions":[{"file":"F2","line_start":1,"line_end":1,"quote":"the daemon binds","stance":"asserts"}]}]}"#,
        );
        let text = render_absence_text(&report);
        assert!(
            text.contains("Quotes that did not check out (not counted):"),
            "{text}"
        );
        assert!(
            text.contains("does appear at docs/ops.md:2 (F2) (one match)"),
            "{text}"
        );
        assert!(!text.contains("Asserting quotes:"), "{text}");
        let markdown = render_absence_markdown(&report);
        assert!(
            markdown.contains("### Quotes that did not check out \\(not counted\\)")
                || markdown.contains("### Quotes that did not check out (not counted)"),
            "{markdown}"
        );
    }

    #[test]
    fn capped_lists_point_at_the_json_path_or_say_how_to_get_it() {
        // UX 3.
        let mut evidence = String::new();
        for line in 0..30 {
            evidence.push_str(&format!("daemon {line}\n"));
        }
        let report = report(
            "## A1 No daemon\nterms: daemon\n",
            &[("e.log", &evidence)],
            r#"{"claims":[{"id":"A1","mentions":[]}]}"#,
        );
        let plain = render_absence_text(&report);
        assert!(
            plain.contains("rerun with --json FILE to see all"),
            "{plain}"
        );
        assert!(!plain.contains("report.json"), "{plain}");
        let named = render_absence_text_with(
            &report,
            &AbsenceRenderOptions {
                json_path: Some("out/a.json".to_string()),
            },
        );
        assert!(named.contains("see out/a.json for all"), "{named}");
    }

    #[test]
    fn scope_skips_are_counted_in_the_body() {
        let mut report = four_verdicts();
        report.skipped = vec![
            SkippedPath {
                path: "a.png".to_string(),
                reason: "extension not in --ext list".to_string(),
                kind: SkipCause::Ext.kind(),
                cause: SkipCause::Ext,
            },
            SkippedPath {
                path: "b.png".to_string(),
                reason: "extension not in --ext list".to_string(),
                kind: SkipCause::Ext.kind(),
                cause: SkipCause::Ext,
            },
        ];
        let text = render_absence_text(&report);
        assert_eq!(
            text.lines().nth(1),
            Some("Out of scope by your flags: 2 by --ext.")
        );
    }

    #[test]
    fn savant_prose_is_labelled_and_code_facts_are_not() {
        // Review fix R37: Savant's own words never read as a code fact.
        let mut report = four_verdicts();
        report.claims[3].explanation = "Every occurrence is accounted for".to_string();
        report.claims[3].searched_for = "bind all, wildcard".to_string();
        let text = render_absence_text(&report);
        let markdown = render_absence_markdown(&report);
        let view = absence_view(&report, &AbsenceRenderOptions::default());

        assert!(
            text.contains("docs/ops.md:1 (F2)  Savant's note: binds all"),
            "{text}"
        );
        assert!(markdown.contains("Savant's note: binds all"), "{markdown}");
        assert!(
            markdown.contains("**Savant's explanation:** Every occurrence is accounted for"),
            "{markdown}"
        );
        assert!(
            markdown.contains("**Savant also searched for:** bind all, wildcard"),
            "{markdown}"
        );
        assert!(!markdown.contains("**Explanation:**"), "{markdown}");
        assert!(!markdown.contains("\nNote: "), "{markdown}");

        let a4 = &view.claims[3];
        assert_eq!(
            a4.explanation.as_deref(),
            Some("Savant's explanation: Every occurrence is accounted for")
        );
        assert_eq!(
            a4.searched_for.as_deref(),
            Some("Savant also searched for: bind all, wildcard")
        );
        let note = view.claims[0].groups[0].items[0].note.as_deref();
        assert_eq!(note, Some("Savant's note: binds all"));
        // Code facts carry no Savant label.
        for line in [
            &view.summary,
            &view.claims[0].headline,
            &view.claims[0].accounting,
        ] {
            assert!(!line.contains("Savant's"), "{line}");
        }
    }

    #[test]
    fn view_carries_the_same_sentences_as_the_text_report() {
        let report = four_verdicts();
        let text = render_absence_text(&report);
        let view = absence_view(&report, &AbsenceRenderOptions::default());

        assert_eq!(view.summary, summary_line(&report));
        assert!(text.starts_with(&view.summary), "{text}");
        assert_eq!(view.status, "COMPLETE");
        assert!(view.complete);
        assert_eq!(view.claims.len(), 4);
        for claim in &view.claims {
            assert!(text.contains(&claim.headline), "{}\n{text}", claim.headline);
            for reason in &claim.reasons {
                assert!(text.contains(reason), "{reason}\n{text}");
            }
        }

        let found = &view.claims[0];
        assert_eq!(found.verdict, "FOUND");
        assert_eq!(found.verdict_label, "FOUND");
        assert_eq!(
            found.headline,
            "The claim is false: 1 place asserts it (docs/ops.md:1 (F2))."
        );
        assert_eq!(found.groups[0].key, "asserting");
        assert_eq!(found.groups[0].items[0].place, "docs/ops.md:1 (F2)");
        assert_eq!(found.groups[0].items[0].quote, "the daemon binds 0.0.0.0");
        assert!(found.groups[0].items[0].counted);
        assert_eq!(found.terms, vec!["daemon".to_string()]);
        assert_eq!(found.accounting, "1 of 1 place read and explained");

        let proven = &view.claims[3];
        assert_eq!(proven.verdict, "PROVEN_ABSENT");
        assert_eq!(proven.verdict_label, "PROVEN ABSENT");
        assert_eq!(proven.caveat.as_deref(), Some(STANCE_CAVEAT));
        assert!(found.caveat.is_none());
        assert!(view
            .what_this_proves
            .starts_with("Code checked every quote"));
        assert!(!view.what_this_proves.contains('`'));
        assert_eq!(view.see_all, "rerun with --json FILE to see all");
    }

    #[test]
    fn view_lists_every_unaccounted_place_and_failed_quote_reasons() {
        let mut lines = String::new();
        for _ in 0..150 {
            lines.push_str("the daemon runs here\n");
        }
        let report = report(
            "## A1 No daemon\nterms: daemon\n",
            &[("docs/many.md", &lines)],
            r#"{"claims":[{"id":"A1","mentions":[{"file":"F2","line_start":3,"line_end":3,"quote":"the daemon runs nowhere","stance":"unrelated"}]}]}"#,
        );
        let view = absence_view(
            &report,
            &AbsenceRenderOptions {
                json_path: Some("out.json".to_string()),
            },
        );
        let claim = &view.claims[0];
        assert_eq!(claim.verdict, "NOT_RUN");
        assert_eq!(claim.unaccounted.len(), 150);
        assert_eq!(claim.unaccounted[0], "docs/many.md:1 (F2)");
        assert_eq!(view.see_all, "see out.json for all");
        let failed = claim
            .groups
            .iter()
            .find(|group| group.key == "did_not_check_out")
            .expect("failed group");
        assert!(!failed.items[0].counted);
        assert!(!failed.items[0].problems.is_empty());
        assert!(
            failed.items[0].problems[0].contains("docs/many.md (F2)"),
            "{:?}",
            failed.items[0].problems
        );
    }

    #[test]
    fn view_strings_are_sanitized() {
        let view = absence_view(&hostile_report(), &AbsenceRenderOptions::default());
        let json = serde_json::to_string(&view).expect("view json");
        for raw in ['\u{1b}', '\u{202e}', '\u{200b}'] {
            assert!(!json.contains(raw), "raw {raw:?} in {json}");
        }
    }
}
