//! Rendering for absence reports: terminal text, Markdown and JSON.
//!
//! Text and Markdown are for a person reading the result; JSON is the complete
//! record and is never capped. Every string that came from outside goes through
//! [`sanitize`] before it is shown.

use std::collections::BTreeSet;

use crate::absence::{
    AbsenceClaimResult, AbsenceReport, AbsenceVerdict, CheckedAbsenceMention, OccurrenceRef, Stance,
};
use crate::sanitize::{sanitize, SanitizeOpts};

const QUOTE_MAX_CHARS: usize = 400;
const FIELD_MAX_CHARS: usize = 200;
const NOTE_MAX_CHARS: usize = 300;
const TEXT_LIST_MAX: usize = 20;
const MARKDOWN_LIST_MAX: usize = 100;

/// Render the plain terminal report.
pub fn render_absence_text(report: &AbsenceReport) -> String {
    let mut out = String::new();
    out.push_str(&summary_line(report));
    out.push('\n');

    if report.status == crate::verify::RunStatus::Incomplete {
        out.push_str("!!!!!!!!!!!!!!!!!!!! INCOMPLETE !!!!!!!!!!!!!!!!!!!!\n");
        for reason in &report.incomplete_reasons {
            out.push_str(&format!("  - {}\n", clean(reason, 300)));
        }
    }
    out.push('\n');

    for claim in &report.claims {
        render_claim_text(&mut out, claim);
    }

    if let Some(notes) = &report.coverage_notes {
        out.push_str(&format!(
            "Coverage notes: {}\n",
            clean(notes, QUOTE_MAX_CHARS)
        ));
    }
    if !report.run_notes.is_empty() {
        out.push_str("Run notes:\n");
        for note in &report.run_notes {
            out.push_str(&format!("  - {}\n", clean(note, QUOTE_MAX_CHARS)));
        }
    }
    if !report.rounds.is_empty() {
        out.push_str("Repair rounds:\n");
        for round in &report.rounds {
            out.push_str(&format!(
                "  - round {}: asked {}, changed {}",
                round.round, round.asked, round.changed
            ));
            if let Some(error) = &round.error {
                out.push_str(&format!("; error: {}", clean(error, NOTE_MAX_CHARS)));
            }
            out.push('\n');
        }
    }

    out
}

/// Render the Markdown report.
pub fn render_absence_markdown(report: &AbsenceReport) -> String {
    let mut out = String::new();
    out.push_str("# Absence report\n\n");
    out.push_str(&format!("**{}**\n\n", md(&summary_line(report), 400)));

    if report.status == crate::verify::RunStatus::Incomplete {
        out.push_str("> **INCOMPLETE**\n>\n");
        for reason in &report.incomplete_reasons {
            out.push_str(&format!("> - {}\n", md(reason, 300)));
        }
        out.push('\n');
    }

    out.push_str("| Claim | Verdict | Occurrences | Accounted | Mentions |\n");
    out.push_str("|---|---|---:|---:|---:|\n");
    for claim in &report.claims {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            markdown_cell(&claim.id),
            markdown_cell(&claim.verdict.to_string()),
            claim.occurrences.len(),
            claim.accounted,
            claim.mentions.len()
        ));
    }
    out.push('\n');

    for claim in &report.claims {
        render_claim_markdown(&mut out, claim);
    }

    if let Some(notes) = &report.coverage_notes {
        out.push_str("## Coverage notes\n\n");
        out.push_str(&format!("{}\n\n", md(notes, QUOTE_MAX_CHARS)));
    }
    if !report.run_notes.is_empty() {
        out.push_str("## Run notes\n\n");
        for note in &report.run_notes {
            out.push_str(&format!("- {}\n", md(note, QUOTE_MAX_CHARS)));
        }
        out.push('\n');
    }
    if !report.rounds.is_empty() {
        out.push_str("## Repair rounds\n\n");
        for round in &report.rounds {
            out.push_str(&format!(
                "- Round {}: asked {}, changed {}\n",
                round.round, round.asked, round.changed
            ));
            if let Some(error) = &round.error {
                out.push_str(&format!("  - error: {}\n", md(error, NOTE_MAX_CHARS)));
            }
        }
        out.push('\n');
    }

    out.push_str("## What this proves\n\n");
    out.push_str(
        "Code checked every quote against the cited lines, and checked that every place the \
         terms occur is covered by a passing mention. It does not prove Savant's stances are \
         right: `asserts`, `denies` and `unrelated` are Savant's reading. It also cannot see a \
         mention that uses none of the terms unless Savant reports it.\n",
    );
    out
}

/// Render the complete JSON report. Nothing is capped here.
pub fn render_absence_json(report: &AbsenceReport) -> String {
    match serde_json::to_string_pretty(report) {
        Ok(text) => text,
        Err(_) => "{\"error\":\"could not serialize report\"}".to_string(),
    }
}

fn summary_line(report: &AbsenceReport) -> String {
    let totals = &report.totals;
    let mut parts = vec![format!("{} proven absent", totals.proven_absent)];
    if totals.found > 0 {
        parts.push(format!("{} found", totals.found));
    }
    parts.push(format!("{} contested", totals.contested));
    parts.push(format!("{} not run", totals.not_run));
    format!(
        "Absence: {} ({} claims, {} evidence files)",
        parts.join(" · "),
        report.claims.len(),
        report.evidence_files
    )
}

fn render_claim_text(out: &mut String, claim: &AbsenceClaimResult) {
    out.push_str(&format!(
        "{}  {}  {}\n",
        claim.verdict,
        clean(&claim.id, 80),
        clean(&claim.statement, 300)
    ));
    out.push_str(&format!("{}\n", claim_reason(claim, TEXT_LIST_MAX)));

    render_stance_text(out, claim, Stance::Asserts);
    render_stance_text(out, claim, Stance::Denies);
    render_beyond_text(out, claim);

    let unrelated = claim
        .mentions
        .iter()
        .filter(|mention| mention.stance_kind() == Some(Stance::Unrelated))
        .count();
    if unrelated > 0 {
        out.push_str(&format!("Unrelated mentions: {unrelated}\n"));
    }

    if matches!(
        claim.verdict,
        AbsenceVerdict::ProvenAbsent | AbsenceVerdict::Contested
    ) {
        out.push_str("Quotes are checked by code; stances are Savant's reading.\n");
    }
    out.push('\n');
}

fn render_stance_text(out: &mut String, claim: &AbsenceClaimResult, stance: Stance) {
    let matching: Vec<&CheckedAbsenceMention> = claim
        .mentions
        .iter()
        .filter(|mention| mention.stance_kind() == Some(stance))
        .collect();
    if matching.is_empty() {
        return;
    }
    out.push_str(match stance {
        Stance::Asserts => "Asserting quotes:\n",
        Stance::Denies => "Denying quotes:\n",
        Stance::Unrelated => "Unrelated quotes:\n",
    });
    for mention in matching.iter().take(TEXT_LIST_MAX) {
        render_mention_text(out, mention);
    }
    let omitted = matching.len().saturating_sub(TEXT_LIST_MAX);
    if omitted > 0 {
        out.push_str(&format!("  ... and {omitted} more; see report.json\n"));
    }
}

fn render_beyond_text(out: &mut String, claim: &AbsenceClaimResult) {
    let beyond: Vec<&CheckedAbsenceMention> = claim
        .mentions
        .iter()
        .filter(|mention| mention.passes() && mention.beyond_terms)
        .collect();
    if beyond.is_empty() {
        return;
    }
    out.push_str("Found beyond the terms:\n");
    for mention in beyond.iter().take(TEXT_LIST_MAX) {
        render_mention_text(out, mention);
    }
    let omitted = beyond.len().saturating_sub(TEXT_LIST_MAX);
    if omitted > 0 {
        out.push_str(&format!("  ... and {omitted} more; see report.json\n"));
    }
}

fn render_mention_text(out: &mut String, mention: &CheckedAbsenceMention) {
    out.push_str(&format!(
        "  {} {}  {}\n",
        clean(&mention.stance, 40),
        location(
            &mention.mention.file,
            mention.mention.line_start,
            mention.mention.line_end
        ),
        clean(&mention.mention.note, NOTE_MAX_CHARS)
    ));
    if !mention.mention.quote.is_empty() {
        out.push_str(&format!(
            "    {}\n",
            clean(&mention.mention.quote, QUOTE_MAX_CHARS)
        ));
    }
    if !mention.check.ok {
        out.push_str("    not counted: the quote did not check out\n");
    }
}

fn render_claim_markdown(out: &mut String, claim: &AbsenceClaimResult) {
    out.push_str(&format!("## {} {}\n\n", claim.verdict, md(&claim.id, 80)));
    out.push_str(&format!("**Statement:** {}\n\n", md(&claim.statement, 300)));
    out.push_str(&format!(
        "{}\n\n",
        md_escape(&claim_reason(claim, MARKDOWN_LIST_MAX))
    ));

    let terms: Vec<String> = claim
        .terms
        .iter()
        .map(|term| inline_code(&clean(term, 80)))
        .collect();
    out.push_str(&format!("**Terms:** {}\n\n", terms.join(", ")));

    render_stance_markdown(out, claim, Stance::Asserts);
    render_stance_markdown(out, claim, Stance::Denies);
    render_beyond_markdown(out, claim);
    render_unrelated_markdown(out, claim);

    if !claim.searched_for.is_empty() {
        out.push_str(&format!(
            "**Also searched for:** {}\n\n",
            md(&claim.searched_for, QUOTE_MAX_CHARS)
        ));
    }
    if !claim.explanation.is_empty() {
        out.push_str(&format!(
            "**Explanation:** {}\n\n",
            md(&claim.explanation, QUOTE_MAX_CHARS)
        ));
    }
    if !claim.history.is_empty() {
        out.push_str("**History:**\n\n");
        for entry in &claim.history {
            out.push_str(&format!(
                "- round {}: {}",
                entry.round,
                markdown_cell(&entry.verdict.to_string())
            ));
            if !entry.reasons.is_empty() {
                out.push_str(&format!(
                    ": {}",
                    md(&entry.reasons.join("; "), QUOTE_MAX_CHARS)
                ));
            }
            out.push('\n');
        }
        out.push('\n');
    }

    if matches!(
        claim.verdict,
        AbsenceVerdict::ProvenAbsent | AbsenceVerdict::Contested
    ) {
        out.push_str("> Quotes are checked by code; stances are Savant's reading.\n\n");
    }
}

fn render_stance_markdown(out: &mut String, claim: &AbsenceClaimResult, stance: Stance) {
    let matching: Vec<&CheckedAbsenceMention> = claim
        .mentions
        .iter()
        .filter(|mention| mention.stance_kind() == Some(stance))
        .collect();
    if matching.is_empty() {
        return;
    }
    out.push_str(match stance {
        Stance::Asserts => "### Asserting quotes\n\n",
        Stance::Denies => "### Denying quotes\n\n",
        Stance::Unrelated => "### Unrelated mentions\n\n",
    });
    for mention in matching.iter().take(MARKDOWN_LIST_MAX) {
        render_mention_markdown(out, mention);
    }
    let omitted = matching.len().saturating_sub(MARKDOWN_LIST_MAX);
    if omitted > 0 {
        out.push_str(&format!("- {omitted} more; see report.json\n\n"));
    }
}

fn render_beyond_markdown(out: &mut String, claim: &AbsenceClaimResult) {
    let beyond: Vec<&CheckedAbsenceMention> = claim
        .mentions
        .iter()
        .filter(|mention| mention.passes() && mention.beyond_terms)
        .collect();
    if beyond.is_empty() {
        return;
    }
    out.push_str("### Found beyond the terms\n\n");
    for mention in beyond.iter().take(MARKDOWN_LIST_MAX) {
        render_mention_markdown(out, mention);
    }
    let omitted = beyond.len().saturating_sub(MARKDOWN_LIST_MAX);
    if omitted > 0 {
        out.push_str(&format!("- {omitted} more; see report.json\n\n"));
    }
}

fn render_unrelated_markdown(out: &mut String, claim: &AbsenceClaimResult) {
    let unrelated: Vec<&CheckedAbsenceMention> = claim
        .mentions
        .iter()
        .filter(|mention| mention.stance_kind() == Some(Stance::Unrelated))
        .collect();
    if unrelated.is_empty() {
        return;
    }
    out.push_str("### Unrelated mentions\n\n");
    for mention in unrelated {
        render_mention_markdown(out, mention);
    }
}

fn render_mention_markdown(out: &mut String, mention: &CheckedAbsenceMention) {
    out.push_str(&format!(
        "**{}** {}\n\n",
        md(&mention.stance, 40),
        inline_code(&location(
            &mention.mention.file,
            mention.mention.line_start,
            mention.mention.line_end
        ))
    ));
    if !mention.mention.note.is_empty() {
        out.push_str(&format!(
            "Note: {}\n\n",
            md(&mention.mention.note, NOTE_MAX_CHARS)
        ));
    }
    if !mention.mention.quote.is_empty() {
        out.push_str("Quote:\n\n");
        render_quote_markdown(out, &mention.mention.quote);
        out.push('\n');
    }
    if !mention.check.ok {
        out.push_str("- not counted: the quote did not check out\n");
        for reason in &mention.check.reasons {
            out.push_str(&format!("  - {}\n", md(reason, NOTE_MAX_CHARS)));
        }
        out.push('\n');
    }
}

fn claim_reason(claim: &AbsenceClaimResult, list_limit: usize) -> String {
    match claim.verdict {
        AbsenceVerdict::NotRun => not_run_reason(claim, list_limit),
        AbsenceVerdict::Found => {
            let count = count_stance(claim, Stance::Asserts);
            format!(
                "{} {} it.",
                count,
                if count == 1 {
                    "place asserts"
                } else {
                    "places assert"
                }
            )
        }
        AbsenceVerdict::Contested => {
            let asserts = count_stance(claim, Stance::Asserts);
            let denies = count_stance(claim, Stance::Denies);
            format!(
                "{} {} it and {} {} it.",
                asserts,
                if asserts == 1 {
                    "place asserts"
                } else {
                    "places assert"
                },
                denies,
                if denies == 1 { "denies" } else { "deny" }
            )
        }
        AbsenceVerdict::ProvenAbsent => {
            if claim.terms_never_appear {
                "its terms never appear; Savant found no paraphrase either. This is the weakest form of proof.".to_string()
            } else if !claim.occurrences.is_empty() {
                let files: BTreeSet<&str> = claim
                    .occurrences
                    .iter()
                    .map(|occurrence| occurrence.file.as_str())
                    .collect();
                format!(
                    "All {} places its terms occur, in {} {}, were read and accounted for. None asserts it.",
                    claim.occurrences.len(),
                    files.len(),
                    if files.len() == 1 { "file" } else { "files" }
                )
            } else {
                "No place its terms occur, and Savant found no mention that asserts it.".to_string()
            }
        }
    }
}

fn not_run_reason(claim: &AbsenceClaimResult, list_limit: usize) -> String {
    if !claim.unaccounted_occurrences.is_empty() {
        let (labels, omitted) = occurrence_labels(&claim.unaccounted_occurrences, list_limit);
        let total = claim.occurrences.len();
        let places = if total == 1 { "place" } else { "places" };
        let verb = if claim.unaccounted == 1 {
            "was"
        } else {
            "were"
        };
        let mut text = format!(
            "{} of {} {} where its terms occur {} not accounted for: {}",
            claim.unaccounted, total, places, verb, labels
        );
        if omitted > 0 {
            text.push_str(&format!(" and {omitted} more; see report.json"));
        }
        text.push('.');
        return text;
    }

    match claim.reasons.first() {
        Some(first) => {
            let mut text = clean(first, NOTE_MAX_CHARS);
            let more = claim.reasons.len().saturating_sub(1);
            if more > 0 {
                text.push_str(&format!(" ({more} more reasons; see report.json)"));
            }
            text
        }
        None => "It could not be checked.".to_string(),
    }
}

fn count_stance(claim: &AbsenceClaimResult, stance: Stance) -> usize {
    claim
        .mentions
        .iter()
        .filter(|mention| mention.passes() && mention.stance_kind() == Some(stance))
        .count()
}

fn occurrence_labels(items: &[OccurrenceRef], limit: usize) -> (String, usize) {
    let shown = items.len().min(limit);
    let labels: Vec<String> = items
        .iter()
        .take(shown)
        .map(|item| format!("{}:{}", clean(&item.file, 80), item.line))
        .collect();
    (labels.join(", "), items.len().saturating_sub(shown))
}

fn location(file: &str, start: usize, end: usize) -> String {
    let file = if file.is_empty() { "?" } else { file };
    if start == 0 && end == 0 {
        format!("{}:?", clean(file, 80))
    } else if start == end {
        format!("{}:{}", clean(file, 80), start)
    } else {
        format!("{}:{}-{}", clean(file, 80), start, end)
    }
}

fn markdown_cell(text: &str) -> String {
    md(text, FIELD_MAX_CHARS)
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

fn clean(text: &str, max_chars: usize) -> String {
    sanitize(
        text,
        SanitizeOpts {
            single_line: true,
            max_chars,
        },
    )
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
        AbsenceClaimResult, AbsenceMention, AbsenceReport, AbsenceTotals, AbsenceVerdict,
        CheckedAbsenceMention, Occurrence, OccurrenceRef,
    };
    use crate::mode::Mode;
    use crate::verify::{CitationCheck, RunStatus};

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
        let report = AbsenceReport {
            mode: Mode::Absence,
            status: RunStatus::Complete,
            incomplete_reasons: Vec::new(),
            claims_file: "claims.md".to_string(),
            evidence_files: 500,
            claims: vec![AbsenceClaimResult {
                id: "A1".to_string(),
                statement: "No daemon".to_string(),
                terms: vec!["daemon".to_string()],
                verdict: AbsenceVerdict::NotRun,
                reasons: vec!["many occurrences".to_string()],
                occurrences,
                unaccounted_occurrences: Vec::new(),
                accounted: 0,
                unaccounted: 0,
                mentions: Vec::new(),
                searched_for: String::new(),
                explanation: String::new(),
                round: 1,
                history: Vec::new(),
                terms_never_appear: false,
            }],
            totals: AbsenceTotals {
                not_run: 1,
                occurrences: 500,
                ..AbsenceTotals::default()
            },
            coverage_notes: None,
            run_notes: Vec::new(),
            rounds: Vec::new(),
            file_index: Vec::new(),
            skipped: Vec::new(),
        };

        let json = render_absence_json(&report);
        let loaded: AbsenceReport = serde_json::from_str(&json).expect("json round trip");
        assert_eq!(loaded.claims[0].occurrences.len(), 500);
        assert!(json.contains("\"F500\""));
    }
}
