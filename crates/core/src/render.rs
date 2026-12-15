use crate::bundle::Currency;
use crate::sanitize::{sanitize, SanitizeOpts};
use crate::verify::{
    CheckedCitation, CheckedItem, ItemRound, Report, RoleCoverage, RunStatus, Verdict,
};

const QUOTE_MAX_CHARS: usize = 400;
const FIELD_MAX_CHARS: usize = 200;
/// Uncited files listed per role in the terminal; the rest are counted.
const UNCITED_TEXT_MAX: usize = 20;
/// Uncited files listed per role in Markdown; the rest are counted.
const UNCITED_MARKDOWN_MAX: usize = 100;

/// Plain terminal rendering, without colors.
pub fn render_text(report: &Report) -> String {
    let mut out = String::new();

    out.push_str(&format!("Verdicts: {}\n", summary(report)));
    out.push_str(&format!("Status: {}\n", status_word(report)));

    if report.status == RunStatus::Incomplete {
        out.push_str("!!!!!!!!!!!!!!!!!!!! INCOMPLETE !!!!!!!!!!!!!!!!!!!!\n");
        for reason in &report.incomplete_reasons {
            out.push_str(&format!("  - {}\n", clean(reason, 300)));
        }
    }
    out.push('\n');

    for verdict in [Verdict::Contradicted, Verdict::NotRun, Verdict::Verified] {
        let matching: Vec<&CheckedItem> = report
            .items
            .iter()
            .filter(|item| item.final_verdict == verdict)
            .collect();
        if matching.is_empty() {
            continue;
        }

        let heading = group_heading(verdict);
        out.push_str(&format!("{heading}\n{}\n", "-".repeat(heading.len())));
        for item in matching {
            render_item_text(&mut out, item);
        }
    }

    render_notes_text(&mut out, report);
    render_coverage_text(&mut out, report);
    render_files_text(&mut out, report);
    out
}

/// Markdown rendering.
pub fn render_markdown(report: &Report) -> String {
    let mut out = String::new();

    out.push_str("# Savant Verify\n\n");
    out.push_str(&format!("**Verdicts:** {}\n\n", summary(report)));
    out.push_str(&format!("**Status:** {}\n\n", status_word(report)));

    if report.status == RunStatus::Incomplete {
        out.push_str("> **INCOMPLETE**\n>\n");
        for reason in &report.incomplete_reasons {
            out.push_str(&format!("> - {}\n", clean(reason, 300)));
        }
        out.push('\n');
    }

    for verdict in [Verdict::Contradicted, Verdict::NotRun, Verdict::Verified] {
        let matching: Vec<&CheckedItem> = report
            .items
            .iter()
            .filter(|item| item.final_verdict == verdict)
            .collect();
        if matching.is_empty() {
            continue;
        }

        out.push_str(&format!("## {}\n\n", group_heading(verdict)));
        for item in matching {
            render_item_markdown(&mut out, item);
        }
    }

    render_notes_markdown(&mut out, report);
    render_coverage_markdown(&mut out, report);
    render_files_markdown(&mut out, report);
    out
}

/// Pretty JSON rendering.
pub fn render_json(report: &Report) -> String {
    match serde_json::to_string_pretty(report) {
        Ok(text) => text,
        Err(_) => "{\"error\":\"could not serialize report\"}".to_string(),
    }
}

fn summary(report: &Report) -> String {
    let mut text = format!(
        "{} verified, {} contradicted, {} not run, {} downgraded, {} repaired",
        report.totals.verified,
        report.totals.contradicted,
        report.totals.not_run,
        report.totals.downgraded,
        report.totals.repaired
    );
    if report.totals.superseded_only > 0 {
        text.push_str(&format!(
            ", {} rest only on superseded sources",
            report.totals.superseded_only
        ));
    }
    text
}

fn coverage_line(coverage: &RoleCoverage) -> String {
    format!(
        "Coverage: {} of {} {} files cited",
        coverage.files_cited,
        coverage.files_sent,
        coverage.role.as_str()
    )
}

fn render_coverage_text(out: &mut String, report: &Report) {
    for coverage in &report.coverage {
        if coverage.files_sent == 0 {
            continue;
        }
        out.push_str(&coverage_line(coverage));
        out.push('\n');
        if coverage.uncited.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "  uncited {} files ({}):\n",
            coverage.role.as_str(),
            coverage.uncited.len()
        ));
        for file in coverage.uncited.iter().take(UNCITED_TEXT_MAX) {
            out.push_str(&format!(
                "    - {} {}\n",
                clean(&file.id, 80),
                clean(&file.path, 120)
            ));
        }
        let omitted = coverage.uncited.len().saturating_sub(UNCITED_TEXT_MAX);
        if omitted > 0 {
            out.push_str(&format!(
                "    ... and {omitted} more not shown; report.json lists all of them\n"
            ));
        }
    }
}

fn render_coverage_markdown(out: &mut String, report: &Report) {
    if report
        .coverage
        .iter()
        .all(|coverage| coverage.files_sent == 0)
    {
        return;
    }
    out.push_str("## Coverage\n\n");
    for coverage in &report.coverage {
        if coverage.files_sent == 0 {
            continue;
        }
        out.push_str(&format!("**{}**\n\n", coverage_line(coverage)));
        if coverage.uncited.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "Uncited {} files ({}):\n\n",
            coverage.role.as_str(),
            coverage.uncited.len()
        ));
        for file in coverage.uncited.iter().take(UNCITED_MARKDOWN_MAX) {
            out.push_str(&format!(
                "- {} {}\n",
                clean(&file.id, 80),
                clean(&file.path, 120)
            ));
        }
        let omitted = coverage.uncited.len().saturating_sub(UNCITED_MARKDOWN_MAX);
        if omitted > 0 {
            out.push_str(&format!(
                "- ... and {omitted} more not shown; report.json lists all of them\n"
            ));
        }
        out.push('\n');
    }
}

fn currency_tag(currency: Currency) -> &'static str {
    match currency {
        Currency::Current => " [current]",
        Currency::Superseded => " [superseded]",
        Currency::Unknown => "",
    }
}

fn status_word(report: &Report) -> &'static str {
    match report.status {
        RunStatus::Complete => "COMPLETE",
        RunStatus::Incomplete => "INCOMPLETE",
    }
}

fn group_heading(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Contradicted => "CONTRADICTED",
        Verdict::NotRun => "NOT RUN",
        Verdict::Verified => "VERIFIED",
    }
}

fn render_item_text(out: &mut String, item: &CheckedItem) {
    out.push_str(&format!(
        "[{}] {}\n",
        clean(&item.id, 80),
        clean(&item.subject, FIELD_MAX_CHARS)
    ));
    out.push_str(&format!("  verdict: {}", item.final_verdict));
    if item.downgraded {
        out.push_str(&format!(" (downgraded from {})", original_verdict(item)));
    }
    out.push('\n');

    if item.round > 1 && item.final_verdict != Verdict::NotRun {
        out.push_str(&format!("  repaired in round {}\n", item.round));
    }
    if item.final_verdict == Verdict::NotRun {
        if let Some(missing) = &item.missing_evidence {
            out.push_str(&format!(
                "  To settle this, provide: {}\n",
                clean(missing, QUOTE_MAX_CHARS)
            ));
        }
    }
    for entry in &item.history {
        out.push_str(&format!("  history: {}\n", history_line(entry)));
    }

    if !item.superseded_sources.is_empty() {
        out.push_str(&format!(
            "  superseded sources: {}\n",
            clean(&item.superseded_sources.join(", "), FIELD_MAX_CHARS)
        ));
    }

    if !item.downgrade_reasons.is_empty() {
        out.push_str("  downgrade reasons:\n");
        for reason in &item.downgrade_reasons {
            out.push_str(&format!("    - {}\n", clean(reason, 300)));
        }
    }

    match &item.source {
        Some(source) => render_citation_text(out, "source", source),
        None => out.push_str("  source: (missing)\n"),
    }

    if item.evidence.is_empty() {
        out.push_str("  evidence: (none)\n");
    } else {
        for (index, evidence) in item.evidence.iter().enumerate() {
            render_citation_text(
                out,
                &format!("evidence {}", index.saturating_add(1)),
                evidence,
            );
        }
    }

    if !item.explanation.is_empty() {
        out.push_str(&format!(
            "  explanation: {}\n",
            clean(&item.explanation, QUOTE_MAX_CHARS)
        ));
    }
    out.push('\n');
}

fn render_citation_text(out: &mut String, label: &str, checked: &CheckedCitation) {
    let file = if checked.citation.file.is_empty() {
        "?"
    } else {
        &checked.citation.file
    };
    out.push_str(&format!(
        "  {}: {}:{}-{}\n",
        label,
        clean(file, 80),
        checked.citation.line_start,
        checked.citation.line_end
    ));

    if !checked.citation.quote.is_empty() {
        out.push_str(&format!(
            "    quote: {}\n",
            sanitize(
                &checked.citation.quote,
                SanitizeOpts {
                    single_line: true,
                    max_chars: QUOTE_MAX_CHARS,
                }
            )
        ));
    }

    if checked.check.ok {
        out.push_str("    check: OK\n");
    } else {
        out.push_str("    check: FAILED\n");
        for reason in &checked.check.reasons {
            out.push_str(&format!("      - {}\n", clean(reason, 300)));
        }
    }

    if checked.check.stripped_line_numbers {
        out.push_str("    note: line-number prefix stripped from quote\n");
    }
}

fn render_item_markdown(out: &mut String, item: &CheckedItem) {
    out.push_str(&format!(
        "### [{}] {}\n\n",
        clean(&item.id, 80),
        clean(&item.subject, FIELD_MAX_CHARS)
    ));
    out.push_str(&format!("**Verdict:** {}", item.final_verdict));
    if item.downgraded {
        out.push_str(&format!(" (downgraded from {})", original_verdict(item)));
    }
    out.push_str("\n\n");

    if item.round > 1 && item.final_verdict != Verdict::NotRun {
        out.push_str(&format!("**Repaired in round {}.**\n\n", item.round));
    }
    if item.final_verdict == Verdict::NotRun {
        if let Some(missing) = &item.missing_evidence {
            out.push_str(&format!(
                "**To settle this, provide:** {}\n\n",
                clean(missing, QUOTE_MAX_CHARS)
            ));
        }
    }
    if !item.history.is_empty() {
        out.push_str("**History:**\n\n");
        for entry in &item.history {
            out.push_str(&format!("- {}\n", history_line(entry)));
        }
        out.push('\n');
    }

    if !item.superseded_sources.is_empty() {
        out.push_str(&format!(
            "**Superseded sources:** {}\n\n",
            clean(&item.superseded_sources.join(", "), FIELD_MAX_CHARS)
        ));
    }

    if !item.downgrade_reasons.is_empty() {
        out.push_str("**Downgrade reasons:**\n\n");
        for reason in &item.downgrade_reasons {
            out.push_str(&format!("- {}\n", clean(reason, 300)));
        }
        out.push('\n');
    }

    match &item.source {
        Some(source) => render_citation_markdown(out, "Source", source),
        None => out.push_str("**Source:** missing\n\n"),
    }

    if item.evidence.is_empty() {
        out.push_str("**Evidence:** none\n\n");
    } else {
        for (index, evidence) in item.evidence.iter().enumerate() {
            render_citation_markdown(
                out,
                &format!("Evidence {}", index.saturating_add(1)),
                evidence,
            );
        }
    }

    if !item.explanation.is_empty() {
        out.push_str(&format!(
            "**Explanation:** {}\n\n",
            clean(&item.explanation, QUOTE_MAX_CHARS)
        ));
    }
}

fn render_citation_markdown(out: &mut String, label: &str, checked: &CheckedCitation) {
    let file = if checked.citation.file.is_empty() {
        "?"
    } else {
        &checked.citation.file
    };
    out.push_str(&format!(
        "**{}:** `{}:{}-{}`\n\n",
        label,
        clean(file, 80),
        checked.citation.line_start,
        checked.citation.line_end
    ));

    if !checked.citation.quote.is_empty() {
        out.push_str("Quote:\n\n");
        render_quote_markdown(out, &checked.citation.quote);
        out.push('\n');
    }

    if checked.check.ok {
        out.push_str("- check: OK\n");
    } else {
        out.push_str("- check: FAILED\n");
        for reason in &checked.check.reasons {
            out.push_str(&format!("  - {}\n", clean(reason, 300)));
        }
    }

    if checked.check.stripped_line_numbers {
        out.push_str("- note: line-number prefix stripped from quote\n");
    }
    out.push('\n');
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
    longest.max(2).saturating_add(1)
}

fn original_verdict(item: &CheckedItem) -> String {
    if item.original_verdict.is_empty() {
        "(missing)".to_string()
    } else {
        clean(&item.original_verdict, 80)
    }
}

fn history_line(entry: &ItemRound) -> String {
    let original = if entry.original_verdict.is_empty() {
        "(missing)"
    } else {
        entry.original_verdict.as_str()
    };
    let mut text = format!("round {}: Savant said {}", entry.round, original);
    if entry.final_verdict == Verdict::NotRun
        && !entry
            .original_verdict
            .trim()
            .eq_ignore_ascii_case("NOT_RUN")
    {
        text.push_str("; citation failed");
    }
    if entry.final_verdict != Verdict::NotRun {
        text.push_str(&format!("; final {}", entry.final_verdict));
    }
    if !entry.downgrade_reasons.is_empty() {
        text.push_str(": ");
        text.push_str(&entry.downgrade_reasons.join("; "));
    }
    clean(&text, QUOTE_MAX_CHARS)
}

fn render_notes_text(out: &mut String, report: &Report) {
    if !report.run_notes.truncations.is_empty() {
        out.push_str("Truncations:\n");
        for truncation in &report.run_notes.truncations {
            out.push_str(&format!(
                "  - {} {}: kept {} of {} lines\n",
                clean(&truncation.file_id, 80),
                clean(&truncation.path, 120),
                truncation.kept_lines,
                truncation.original_lines
            ));
        }
    }

    if !report.run_notes.duplicate_ids.is_empty() {
        out.push_str("Duplicate item ids:\n");
        for id in &report.run_notes.duplicate_ids {
            out.push_str(&format!("  - {}\n", clean(id, 80)));
        }
    }

    render_repair_rounds_text(out, report);

    if let Some(notes) = &report.run_notes.coverage_notes {
        out.push_str(&format!(
            "Coverage notes: {}\n",
            clean(notes, QUOTE_MAX_CHARS)
        ));
    }
}

fn render_notes_markdown(out: &mut String, report: &Report) {
    if !report.run_notes.truncations.is_empty() {
        out.push_str("## Truncations\n\n");
        for truncation in &report.run_notes.truncations {
            out.push_str(&format!(
                "- {} {}: kept {} of {} lines\n",
                clean(&truncation.file_id, 80),
                clean(&truncation.path, 120),
                truncation.kept_lines,
                truncation.original_lines
            ));
        }
        out.push('\n');
    }

    if !report.run_notes.duplicate_ids.is_empty() {
        out.push_str("## Duplicate item ids\n\n");
        for id in &report.run_notes.duplicate_ids {
            out.push_str(&format!("- {}\n", clean(id, 80)));
        }
        out.push('\n');
    }

    render_repair_rounds_markdown(out, report);

    if let Some(notes) = &report.run_notes.coverage_notes {
        out.push_str("## Coverage notes\n\n");
        out.push_str(&format!("{}\n\n", clean(notes, QUOTE_MAX_CHARS)));
    }
}

fn render_repair_rounds_text(out: &mut String, report: &Report) {
    if report.rounds.is_empty() {
        return;
    }
    out.push_str("Repair rounds:\n");
    for round in &report.rounds {
        out.push_str(&format!(
            "  - round {}: asked {}, changed {}",
            round.round, round.asked, round.changed
        ));
        if let Some(error) = &round.error {
            out.push_str(&format!("; error: {}", clean(error, 300)));
        }
        out.push('\n');
    }
}

fn render_repair_rounds_markdown(out: &mut String, report: &Report) {
    if report.rounds.is_empty() {
        return;
    }
    out.push_str("## Repair rounds\n\n");
    for round in &report.rounds {
        out.push_str(&format!(
            "- Round {}: asked {}, changed {}\n",
            round.round, round.asked, round.changed
        ));
        if let Some(error) = &round.error {
            out.push_str(&format!("  - error: {}\n", clean(error, 300)));
        }
    }
    out.push('\n');
}

fn render_files_text(out: &mut String, report: &Report) {
    if report.file_index.is_empty() {
        return;
    }
    out.push_str("Files:\n");
    for file in &report.file_index {
        out.push_str(&format!(
            "  - {} {} {} ({} lines){}\n",
            clean(&file.id, 80),
            file.role.as_str(),
            clean(&file.path, 120),
            file.lines,
            currency_tag(file.currency)
        ));
    }
}

fn render_files_markdown(out: &mut String, report: &Report) {
    if report.file_index.is_empty() {
        return;
    }
    out.push_str("## Files\n\n");
    for file in &report.file_index {
        out.push_str(&format!(
            "- {} {} {} ({} lines){}\n",
            clean(&file.id, 80),
            file.role.as_str(),
            clean(&file.path, 120),
            file.lines,
            currency_tag(file.currency)
        ));
    }
    out.push('\n');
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_fence_is_longer_than_an_embedded_backtick_run() {
        let mut out = String::new();
        render_quote_markdown(&mut out, "before ````` after");

        let fence = out.lines().next().expect("fence line");
        assert!(fence.chars().all(|ch| ch == '`'));
        assert!(fence.len() > 5);
    }

    fn coverage_report(evidence_files: usize) -> Report {
        use crate::bundle::{Bundle, Role};
        use crate::mode::Mode;
        use crate::response::{RawCitation, RawItem, RawReply};
        use crate::verify::{verify, RunMeta};

        let mut inputs = vec![(
            Role::Claims,
            "claims.md".to_string(),
            "claim text here".to_string(),
        )];
        for index in 0..evidence_files {
            let text = if index == 0 {
                "Status: Superseded\nold evidence line".to_string()
            } else {
                format!("evidence line {index}")
            };
            inputs.push((Role::Evidence, format!("e/{index}.log"), text));
        }
        let bundle = Bundle::new(Mode::Drift, "n".to_string(), inputs);
        let cite = |file: &str, line: usize, quote: &str| RawCitation {
            file: file.to_string(),
            line_start: line,
            line_end: line,
            quote: quote.to_string(),
        };
        let reply = RawReply {
            items: vec![RawItem {
                id: Some("C1".to_string()),
                subject: Some("subject".to_string()),
                source: Some(cite("F1", 1, "claim text here")),
                verdict: Some("VERIFIED".to_string()),
                evidence: vec![cite("F2", 2, "old evidence line")],
                explanation: None,
                missing_evidence: None,
            }],
            coverage_notes: None,
        };
        let meta = RunMeta {
            model: "m".to_string(),
            finish_reason: Some("stop".to_string()),
            usage: None,
            call_error: None,
        };
        verify(&bundle, &reply, &meta)
    }

    #[test]
    fn text_and_markdown_show_the_coverage_line_and_superseded_downgrade() {
        let report = coverage_report(3);
        let text = render_text(&report);
        let markdown = render_markdown(&report);
        for out in [&text, &markdown] {
            assert!(
                out.contains("Coverage: 1 of 3 evidence files cited"),
                "{out}"
            );
            assert!(out.contains("Coverage: 1 of 1 claims files cited"), "{out}");
            assert!(out.contains("1 rest only on superseded sources"), "{out}");
            assert!(
                out.contains("rests only on superseded sources: F2"),
                "{out}"
            );
            assert!(out.contains("e/1.log") && out.contains("e/2.log"), "{out}");
            assert!(out.contains("[superseded]"), "{out}");
            assert!(!out.contains("more not shown"), "{out}");
        }
    }

    #[test]
    fn long_uncited_lists_are_capped_with_an_explicit_omitted_count() {
        let report = coverage_report(262);
        let text = render_text(&report);
        let markdown = render_markdown(&report);

        assert!(text.contains("Coverage: 1 of 262 evidence files cited"));
        let omitted_text = 261 - UNCITED_TEXT_MAX;
        assert!(text.contains(&format!(
            "... and {omitted_text} more not shown; report.json lists all of them"
        )));
        let omitted_markdown = 261 - UNCITED_MARKDOWN_MAX;
        assert!(markdown.contains(&format!(
            "... and {omitted_markdown} more not shown; report.json lists all of them"
        )));
        // The JSON report keeps every uncited file.
        assert!(render_json(&report).contains("e/261.log"));
        assert_eq!(report.coverage[0].uncited.len(), 261);
    }

    #[test]
    fn report_without_coverage_renders_no_coverage_section() {
        let mut report = coverage_report(2);
        report.coverage.clear();
        assert!(!render_text(&report).contains("Coverage:"));
        assert!(!render_markdown(&report).contains("## Coverage"));
    }
}
