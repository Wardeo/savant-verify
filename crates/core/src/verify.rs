use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::bundle::{Bundle, Role, Truncation};
use crate::mode::Mode;
use crate::response::{RawCitation, RawReply};

/// The final verdict for an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Verdict {
    Verified,
    Contradicted,
    NotRun,
}

impl Verdict {
    /// Wire name for the verdict.
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Verified => "VERIFIED",
            Verdict::Contradicted => "CONTRADICTED",
            Verdict::NotRun => "NOT_RUN",
        }
    }
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str((*self).as_str())
    }
}

/// Whether the whole run is trustworthy as a complete run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum RunStatus {
    Complete,
    Incomplete,
}

/// Deterministic citation check result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CitationCheck {
    pub ok: bool,
    pub reasons: Vec<String>,
    pub stripped_line_numbers: bool,
}

/// A citation paired with its deterministic check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckedCitation {
    pub citation: RawCitation,
    pub check: CitationCheck,
}

/// One earlier version of an item, kept when a repair round replaces it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemRound {
    pub round: u32,
    pub original_verdict: String,
    pub final_verdict: Verdict,
    #[serde(default)]
    pub downgrade_reasons: Vec<String>,
}

/// One audited item after deterministic rules have been applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckedItem {
    pub id: String,
    pub subject: String,
    pub original_verdict: String,
    pub final_verdict: Verdict,
    pub downgraded: bool,
    pub downgrade_reasons: Vec<String>,
    pub source: Option<CheckedCitation>,
    pub evidence: Vec<CheckedCitation>,
    pub explanation: String,
    #[serde(default)]
    pub missing_evidence: Option<String>,
    #[serde(default)]
    pub round: u32,
    #[serde(default)]
    pub history: Vec<ItemRound>,
}

/// Counts by final verdict.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Totals {
    pub verified: usize,
    pub contradicted: usize,
    pub not_run: usize,
    pub downgraded: usize,
    #[serde(default)]
    pub repaired: usize,
}

/// Notes that are not tied to one item.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunNotes {
    pub truncations: Vec<Truncation>,
    pub duplicate_ids: Vec<String>,
    pub coverage_notes: Option<String>,
}

/// One file in the report index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileIndexEntry {
    pub id: String,
    pub role: Role,
    pub path: String,
    pub lines: usize,
}

/// Metadata about the model call that produced a reply.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RunMeta {
    pub model: String,
    pub finish_reason: Option<String>,
    pub usage: Option<serde_json::Value>,
    pub call_error: Option<String>,
}

/// Per-round accounting for repair rounds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoundSummary {
    pub round: u32,
    pub asked: usize,
    pub changed: usize,
    #[serde(default)]
    pub finish_reason: Option<String>,
    #[serde(default)]
    pub usage: Option<serde_json::Value>,
    #[serde(default)]
    pub error: Option<String>,
}

/// The complete deterministic report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub mode: Mode,
    pub model: String,
    pub status: RunStatus,
    pub incomplete_reasons: Vec<String>,
    pub totals: Totals,
    pub items: Vec<CheckedItem>,
    pub run_notes: RunNotes,
    pub file_index: Vec<FileIndexEntry>,
    #[serde(default)]
    pub rounds: Vec<RoundSummary>,
}

impl Report {
    /// A report for a run where the call or parse failed.
    pub fn failed(bundle: &Bundle, run_meta: &RunMeta, reason: impl Into<String>) -> Self {
        let mut incomplete_reasons = vec![reason.into()];
        if let Some(error) = &run_meta.call_error {
            incomplete_reasons.push(format!("API call failed: {error}"));
        }

        Self {
            mode: bundle.mode,
            model: run_meta.model.clone(),
            status: RunStatus::Incomplete,
            incomplete_reasons,
            totals: Totals::default(),
            items: Vec::new(),
            run_notes: RunNotes {
                truncations: bundle.truncations.clone(),
                duplicate_ids: Vec::new(),
                coverage_notes: None,
            },
            file_index: file_index(bundle),
            rounds: Vec::new(),
        }
    }

    /// CLI exit code: `0` all verified and complete, `1` any contradicted or
    /// not-run item, `2` incomplete or refused.
    pub fn exit_code(&self) -> i32 {
        if self.status == RunStatus::Incomplete {
            return 2;
        }
        if self
            .items
            .iter()
            .any(|item| matches!(item.final_verdict, Verdict::Contradicted | Verdict::NotRun))
        {
            1
        } else {
            0
        }
    }
}

/// Check one citation against a bundle.
pub fn check_citation(
    bundle: &Bundle,
    citation: &RawCitation,
    expected_role: Role,
) -> CitationCheck {
    let mut reasons = Vec::new();

    let file = if citation.file.is_empty() {
        None
    } else {
        bundle.files.iter().find(|file| file.id == citation.file)
    };

    if citation.file.is_empty() {
        reasons.push("citation is missing file id".to_string());
    } else if file.is_none() {
        reasons.push(format!("unknown file id '{}'", citation.file));
    }

    if let Some(file) = file {
        if file.role != expected_role {
            reasons.push(format!(
                "file {} has role {}, expected {}",
                file.id,
                file.role.as_str(),
                expected_role.as_str()
            ));
        }
    }

    let start = citation.line_start;
    let end = citation.line_end;
    let mut range_valid = false;

    if start == 0 || start > end {
        reasons.push(format!("invalid line range {start}..{end}"));
    } else {
        if end.saturating_sub(start) > 40 {
            reasons.push(format!(
                "line span {start}..{end} covers {} lines, more than 40",
                end.saturating_sub(start)
            ));
        }
        if let Some(file) = file {
            let count = file.line_count();
            if end <= count {
                range_valid = true;
            } else {
                reasons.push(format!(
                    "line range {start}..{end} is outside {} ({count} lines)",
                    file.id
                ));
            }
        }
    }

    let (stripped_quote, stripped) = strip_line_number_prefixes(&citation.quote);
    let trimmed = stripped_quote.trim();
    if trimmed.chars().count() < 8 {
        reasons.push("quote is shorter than 8 characters after trimming".to_string());
    } else if range_valid {
        if let Some(file) = file {
            let lines = file.lines();
            let cited = lines[start.saturating_sub(1)..end].join("\n");
            let wanted = normalize_whitespace(trimmed);
            let available = normalize_whitespace(&cited);
            if !contains_on_token_boundary(&available, &wanted) {
                reasons.push(format!(
                    "quote not found in {} lines {start}..{end}",
                    file.id
                ));
            }
        }
    }

    // Added in review (docs/REVIEW-LOG.md, R3): if the quote is not at the
    // cited place, say where in the same file it really is. This is only a
    // hint for the reader; the citation still fails.
    if !reasons.is_empty() && trimmed.chars().count() >= 8 {
        if let Some(file) = file {
            if let Some(hint) = relocation_hint(file, trimmed) {
                reasons.push(hint);
            }
        }
    }

    CitationCheck {
        ok: reasons.is_empty(),
        reasons,
        stripped_line_numbers: stripped,
    }
}

/// Find where an exact quote really occurs in a file, for a downgrade hint.
fn relocation_hint(file: &crate::bundle::SourceFile, quote: &str) -> Option<String> {
    let lines = file.lines();
    let span = quote.lines().count().max(1);
    let wanted = normalize_whitespace(quote);
    let mut starts = Vec::new();
    for start in 0..lines.len() {
        let end = (start + span).min(lines.len());
        let window = normalize_whitespace(&lines[start..end].join("\n"));
        if contains_on_token_boundary(&window, &wanted) {
            starts.push(start + 1);
            if starts.len() > 3 {
                break;
            }
        }
    }
    match starts.as_slice() {
        [] => Some(format!(
            "hint: this quote does not appear anywhere in {}",
            file.id
        )),
        [one] => Some(format!(
            "hint: the exact quote does appear in {} at line {one} (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN",
            file.id
        )),
        many => Some(format!(
            "hint: the exact quote appears in {} at {} places (first at line {}); the verdict still stands as NOT RUN",
            file.id,
            if many.len() > 3 { "more than 3".to_string() } else { many.len().to_string() },
            many[0]
        )),
    }
}

/// Apply item rules to every item in a parsed reply.
pub fn verify(bundle: &Bundle, reply: &RawReply, run_meta: &RunMeta) -> Report {
    let mut items = Vec::with_capacity(reply.items.len());
    let mut id_counts: BTreeMap<String, usize> = BTreeMap::new();

    for (index, raw) in reply.items.iter().enumerate() {
        let id = raw
            .id
            .clone()
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| format!("item-{}", index.saturating_add(1)));
        *id_counts.entry(id.clone()).or_insert(0) += 1;

        let subject = raw.subject.clone().unwrap_or_default();
        let explanation = raw.explanation.clone().unwrap_or_default();
        let original_verdict = raw.verdict.clone().unwrap_or_default();
        let (base_verdict, verdict_problem) = parse_verdict(&original_verdict);

        let mut reasons = Vec::new();
        if let Some(problem) = verdict_problem {
            reasons.push(problem);
        }

        let source = raw.source.as_ref().map(|citation| CheckedCitation {
            citation: citation.clone(),
            check: check_citation(bundle, citation, Role::Claims),
        });
        let evidence: Vec<CheckedCitation> = raw
            .evidence
            .iter()
            .map(|citation| CheckedCitation {
                citation: citation.clone(),
                check: check_citation(bundle, citation, Role::Evidence),
            })
            .collect();

        let requires_proof = matches!(base_verdict, Verdict::Verified | Verdict::Contradicted);
        if requires_proof {
            match &source {
                Some(checked) => {
                    for reason in &checked.check.reasons {
                        reasons.push(format!("source citation: {reason}"));
                    }
                }
                None => reasons.push("source citation is missing".to_string()),
            }

            if evidence.is_empty() {
                reasons.push(
                    "VERIFIED or CONTRADICTED requires at least one evidence citation".to_string(),
                );
            }

            for (evidence_index, checked) in evidence.iter().enumerate() {
                for reason in &checked.check.reasons {
                    reasons.push(format!(
                        "evidence citation {}: {reason}",
                        evidence_index.saturating_add(1)
                    ));
                }
            }
        }

        let downgraded = !reasons.is_empty();
        let final_verdict = if base_verdict == Verdict::NotRun || downgraded {
            Verdict::NotRun
        } else {
            base_verdict
        };

        items.push(CheckedItem {
            id,
            subject,
            original_verdict,
            final_verdict,
            downgraded,
            downgrade_reasons: reasons,
            source,
            evidence,
            explanation,
            missing_evidence: raw.missing_evidence.clone(),
            round: 1,
            history: Vec::new(),
        });
    }

    let duplicate_ids = id_counts
        .into_iter()
        .filter_map(|(id, count)| if count > 1 { Some(id) } else { None })
        .collect();

    let totals = compute_totals(&items);
    let mut incomplete_reasons = Vec::new();

    if let Some(error) = &run_meta.call_error {
        incomplete_reasons.push(format!("API call failed: {error}"));
    }
    match run_meta.finish_reason.as_deref() {
        Some("stop") => {}
        Some(other) => incomplete_reasons.push(format!("finish_reason was '{other}', not 'stop'")),
        None => incomplete_reasons.push("finish_reason was missing".to_string()),
    }
    if items.is_empty() {
        incomplete_reasons.push(
            "Savant returned no items, so nothing was audited (an empty audit is never a pass)"
                .to_string(),
        );
    }
    if !bundle.truncations.is_empty() {
        incomplete_reasons.push(format!(
            "input was truncated in {} file(s)",
            bundle.truncations.len()
        ));
    }

    let status = if incomplete_reasons.is_empty() {
        RunStatus::Complete
    } else {
        RunStatus::Incomplete
    };

    Report {
        mode: bundle.mode,
        model: run_meta.model.clone(),
        status,
        incomplete_reasons,
        totals,
        items,
        run_notes: RunNotes {
            truncations: bundle.truncations.clone(),
            duplicate_ids,
            coverage_notes: reply.coverage_notes.clone(),
        },
        file_index: file_index(bundle),
        rounds: Vec::new(),
    }
}

fn parse_verdict(raw: &str) -> (Verdict, Option<String>) {
    match raw.trim().to_ascii_uppercase().as_str() {
        "VERIFIED" => (Verdict::Verified, None),
        "CONTRADICTED" => (Verdict::Contradicted, None),
        "NOT_RUN" | "NOT RUN" => (Verdict::NotRun, None),
        "" => (Verdict::NotRun, Some("verdict is missing".to_string())),
        _ => (Verdict::NotRun, Some(format!("unknown verdict '{raw}'"))),
    }
}

pub(crate) fn compute_totals(items: &[CheckedItem]) -> Totals {
    let mut totals = Totals::default();
    for item in items {
        match item.final_verdict {
            Verdict::Verified => totals.verified = totals.verified.saturating_add(1),
            Verdict::Contradicted => totals.contradicted = totals.contradicted.saturating_add(1),
            Verdict::NotRun => totals.not_run = totals.not_run.saturating_add(1),
        }
        if item.downgraded {
            totals.downgraded = totals.downgraded.saturating_add(1);
        }
        let repaired = matches!(
            item.final_verdict,
            Verdict::Verified | Verdict::Contradicted
        ) && item
            .history
            .iter()
            .any(|entry| entry.round == 1 && entry.final_verdict == Verdict::NotRun);
        if repaired {
            totals.repaired = totals.repaired.saturating_add(1);
        }
    }
    totals
}

fn file_index(bundle: &Bundle) -> Vec<FileIndexEntry> {
    bundle
        .files
        .iter()
        .map(|file| FileIndexEntry {
            id: file.id.clone(),
            role: file.role,
            path: file.path.clone(),
            lines: file.line_count(),
        })
        .collect()
}

/// True if `needle` occurs in `haystack` such that it does not start or end in
/// the middle of a word or number. Without this, the quote "48 passed" would
/// "match" the text "148 passed". Added in review (see docs/REVIEW-LOG.md).
fn contains_on_token_boundary(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let first_is_word = needle.chars().next().is_some_and(char::is_alphanumeric);
    let last_is_word = needle
        .chars()
        .next_back()
        .is_some_and(char::is_alphanumeric);
    haystack.match_indices(needle).any(|(at, _)| {
        let before_ok = !first_is_word
            || haystack[..at]
                .chars()
                .next_back()
                .is_none_or(|c| !c.is_alphanumeric());
        let after_ok = !last_is_word
            || haystack[at + needle.len()..]
                .chars()
                .next()
                .is_none_or(|c| !c.is_alphanumeric());
        before_ok && after_ok
    })
}

fn normalize_whitespace(text: &str) -> String {
    let mut out = String::new();
    let mut pending_space = false;

    for ch in text.chars() {
        if ch.is_whitespace() {
            if !out.is_empty() {
                pending_space = true;
            }
        } else {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            out.push(ch);
        }
    }

    out
}

fn strip_line_number_prefixes(quote: &str) -> (String, bool) {
    let mut out = String::new();
    let mut stripped = false;

    for (index, line) in quote.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        if let Some(tab) = line.find('\t') {
            let prefix = &line[..tab];
            if !prefix.is_empty() && prefix.chars().all(|ch| ch.is_ascii_digit()) {
                out.push_str(&line[tab.saturating_add(1)..]);
                stripped = true;
                continue;
            }
        }
        out.push_str(line);
    }

    (out, stripped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bundle::{Bundle, Role, Truncation};
    use crate::mode::Mode;
    use crate::response::{parse_reply, RawCitation, RawItem, RawReply};

    fn citation(file: &str, start: usize, end: usize, quote: &str) -> RawCitation {
        RawCitation {
            file: file.to_string(),
            line_start: start,
            line_end: end,
            quote: quote.to_string(),
        }
    }

    fn item(verdict: &str, source: Option<RawCitation>, evidence: Vec<RawCitation>) -> RawItem {
        RawItem {
            id: Some("C1".to_string()),
            subject: Some("subject".to_string()),
            source,
            verdict: Some(verdict.to_string()),
            evidence,
            explanation: Some("explanation".to_string()),
            missing_evidence: None,
        }
    }

    fn reply(item: RawItem) -> RawReply {
        RawReply {
            items: vec![item],
            coverage_notes: None,
        }
    }

    fn meta() -> RunMeta {
        RunMeta {
            model: "test-model".to_string(),
            finish_reason: Some("stop".to_string()),
            usage: None,
            call_error: None,
        }
    }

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

    fn good_source() -> RawCitation {
        citation("F1", 2, 2, "All 48 tests pass")
    }

    fn good_evidence() -> RawCitation {
        citation("F2", 1, 1, "test result: FAILED. 46 passed; 2 failed")
    }

    fn long_bundle() -> Bundle {
        let evidence = (1..=50)
            .map(|line| format!("line {line}"))
            .collect::<Vec<_>>()
            .join("\n");
        Bundle::new(
            Mode::Transcript,
            "nonce".to_string(),
            vec![
                (
                    Role::Claims,
                    "claims.md".to_string(),
                    "claim line".to_string(),
                ),
                (Role::Evidence, "ci.log".to_string(), evidence),
            ],
        )
    }

    #[test]
    fn exact_quote_verifies() {
        let report = verify(
            &bundle(),
            &reply(item("VERIFIED", Some(good_source()), vec![good_evidence()])),
            &meta(),
        );

        assert_eq!(report.items[0].final_verdict, Verdict::Verified);
        assert!(!report.items[0].downgraded);
        assert_eq!(report.exit_code(), 0);
    }

    #[test]
    fn quote_not_present_is_downgraded_with_a_reason() {
        let bad = citation("F2", 2, 2, "nothing like this");
        let report = verify(
            &bundle(),
            &reply(item("VERIFIED", Some(good_source()), vec![bad])),
            &meta(),
        );

        assert_eq!(report.items[0].final_verdict, Verdict::NotRun);
        assert!(report.items[0].downgraded);
        assert!(report.items[0]
            .downgrade_reasons
            .iter()
            .any(|reason| reason.contains("not found")));
    }

    #[test]
    fn correct_quote_at_wrong_line_range_is_downgraded() {
        let wrong = citation("F1", 1, 1, "All 48 tests pass");
        let report = verify(
            &bundle(),
            &reply(item("VERIFIED", Some(wrong), vec![good_evidence()])),
            &meta(),
        );

        assert_eq!(report.items[0].final_verdict, Verdict::NotRun);
        assert!(report.items[0].downgraded);
    }

    #[test]
    fn evidence_citing_a_claims_file_is_downgraded() {
        let bad = citation("F1", 1, 1, "agent says done");
        let report = verify(
            &bundle(),
            &reply(item("VERIFIED", Some(good_source()), vec![bad])),
            &meta(),
        );

        assert_eq!(report.items[0].final_verdict, Verdict::NotRun);
        assert!(report.items[0]
            .downgrade_reasons
            .iter()
            .any(|reason| reason.contains("role claims")));
    }

    #[test]
    fn source_citing_an_evidence_file_is_downgraded() {
        let bad = citation("F2", 1, 1, "test result: FAILED. 46 passed; 2 failed");
        let report = verify(
            &bundle(),
            &reply(item("VERIFIED", Some(bad), vec![good_evidence()])),
            &meta(),
        );

        assert_eq!(report.items[0].final_verdict, Verdict::NotRun);
        assert!(report.items[0]
            .downgrade_reasons
            .iter()
            .any(|reason| reason.contains("role evidence")));
    }

    #[test]
    fn verified_with_no_evidence_is_downgraded() {
        let report = verify(
            &bundle(),
            &reply(item("VERIFIED", Some(good_source()), Vec::new())),
            &meta(),
        );

        assert_eq!(report.items[0].final_verdict, Verdict::NotRun);
        assert!(report.items[0]
            .downgrade_reasons
            .iter()
            .any(|reason| reason.contains("requires at least one evidence")));
    }

    #[test]
    fn contradicted_with_one_good_and_one_bad_citation_is_downgraded() {
        let bad = citation("F2", 2, 2, "not present here");
        let report = verify(
            &bundle(),
            &reply(item(
                "CONTRADICTED",
                Some(good_source()),
                vec![good_evidence(), bad],
            )),
            &meta(),
        );

        assert_eq!(report.items[0].final_verdict, Verdict::NotRun);
        assert!(report.items[0].downgraded);
    }

    #[test]
    fn quote_shorter_than_eight_characters_is_downgraded() {
        let short = citation("F1", 2, 2, "short");
        let report = verify(
            &bundle(),
            &reply(item("VERIFIED", Some(short), vec![good_evidence()])),
            &meta(),
        );

        assert_eq!(report.items[0].final_verdict, Verdict::NotRun);
        assert!(report.items[0]
            .downgrade_reasons
            .iter()
            .any(|reason| reason.contains("shorter than 8")));
    }

    #[test]
    fn span_over_forty_lines_is_downgraded() {
        let source = citation("F1", 1, 1, "claim line");
        let long = citation("F2", 1, 42, "line 1\nline 2");
        let report = verify(
            &long_bundle(),
            &reply(item("VERIFIED", Some(source), vec![long])),
            &meta(),
        );

        assert_eq!(report.items[0].final_verdict, Verdict::NotRun);
        assert!(report.items[0]
            .downgrade_reasons
            .iter()
            .any(|reason| reason.contains("more than 40")));
    }

    #[test]
    fn unknown_file_id_is_downgraded() {
        let bad = citation("F9", 1, 1, "some quote here");
        let report = verify(
            &bundle(),
            &reply(item("VERIFIED", Some(bad), vec![good_evidence()])),
            &meta(),
        );

        assert_eq!(report.items[0].final_verdict, Verdict::NotRun);
        assert!(report.items[0]
            .downgrade_reasons
            .iter()
            .any(|reason| reason.contains("unknown file id")));
    }

    #[test]
    fn unknown_verdict_is_downgraded() {
        let report = verify(
            &bundle(),
            &reply(item("MAYBE", Some(good_source()), vec![good_evidence()])),
            &meta(),
        );

        assert_eq!(report.items[0].final_verdict, Verdict::NotRun);
        assert!(report.items[0].downgraded);
        assert!(report.items[0]
            .downgrade_reasons
            .iter()
            .any(|reason| reason.contains("unknown verdict")));
    }

    #[test]
    fn line_number_prefix_is_stripped_and_still_matches() {
        let prefixed = citation("F1", 2, 2, "2\tAll 48 tests pass");
        let report = verify(
            &bundle(),
            &reply(item("VERIFIED", Some(prefixed), vec![good_evidence()])),
            &meta(),
        );

        assert_eq!(report.items[0].final_verdict, Verdict::Verified);
        let source = report.items[0].source.as_ref().expect("source");
        assert!(source.check.ok);
        assert!(source.check.stripped_line_numbers);
    }

    #[test]
    fn whitespace_differences_still_match() {
        let spaced = citation("F1", 2, 2, "All   48\ttests   pass");
        let report = verify(
            &bundle(),
            &reply(item("VERIFIED", Some(spaced), vec![good_evidence()])),
            &meta(),
        );

        assert_eq!(report.items[0].final_verdict, Verdict::Verified);
    }

    #[test]
    fn case_differences_do_not_match() {
        let lower = citation("F1", 2, 2, "all 48 tests pass");
        let report = verify(
            &bundle(),
            &reply(item("VERIFIED", Some(lower), vec![good_evidence()])),
            &meta(),
        );

        assert_eq!(report.items[0].final_verdict, Verdict::NotRun);
        assert!(report.items[0].downgraded);
    }

    #[test]
    fn not_run_never_counts_toward_exit_code_zero() {
        let report = verify(
            &bundle(),
            &reply(item("NOT_RUN", Some(good_source()), vec![good_evidence()])),
            &meta(),
        );

        assert_eq!(report.status, RunStatus::Complete);
        assert_eq!(report.items[0].final_verdict, Verdict::NotRun);
        assert_eq!(report.exit_code(), 1);
    }

    #[test]
    fn unparseable_reply_gives_incomplete_report_and_exit_two() {
        let parsed = parse_reply("this is not json");
        assert!(parsed.is_err());

        let report = Report::failed(&bundle(), &meta(), "could not parse reply");
        assert_eq!(report.status, RunStatus::Incomplete);
        assert_eq!(report.exit_code(), 2);
    }

    #[test]
    fn finish_reason_length_gives_incomplete() {
        let mut run_meta = meta();
        run_meta.finish_reason = Some("length".to_string());
        let report = verify(
            &bundle(),
            &reply(item("VERIFIED", Some(good_source()), vec![good_evidence()])),
            &run_meta,
        );

        assert_eq!(report.status, RunStatus::Incomplete);
        assert_eq!(report.exit_code(), 2);
    }

    #[test]
    fn truncation_is_listed_and_gives_incomplete() {
        let mut truncated = bundle();
        truncated.truncations.push(Truncation {
            file_id: "F2".to_string(),
            path: "ci.log".to_string(),
            original_lines: 2,
            kept_lines: 1,
        });

        let report = verify(
            &truncated,
            &reply(item("VERIFIED", Some(good_source()), vec![good_evidence()])),
            &meta(),
        );

        assert_eq!(report.run_notes.truncations.len(), 1);
        assert_eq!(report.status, RunStatus::Incomplete);
        assert_eq!(report.exit_code(), 2);
    }

    // Added in review (docs/REVIEW-LOG.md, R2): a quote must not match inside a
    // longer number or word.
    #[test]
    fn quote_matching_only_inside_a_longer_number_is_downgraded() {
        let report = verify(
            &bundle(),
            &reply(item(
                "CONTRADICTED",
                Some(good_source()),
                vec![citation("F2", 1, 1, "6 passed; 2 failed")],
            )),
            &meta(),
        );
        assert_eq!(report.items[0].final_verdict, Verdict::NotRun);
        assert!(report.items[0].downgraded);
    }

    #[test]
    fn quote_on_token_boundaries_still_matches() {
        let report = verify(
            &bundle(),
            &reply(item(
                "CONTRADICTED",
                Some(good_source()),
                vec![citation("F2", 1, 1, "46 passed; 2 failed")],
            )),
            &meta(),
        );
        assert_eq!(report.items[0].final_verdict, Verdict::Contradicted);
    }

    // Added in review (docs/REVIEW-LOG.md, R1): zero items is not a clean audit.
    #[test]
    fn empty_reply_is_incomplete_and_never_exit_zero() {
        let empty = RawReply {
            items: Vec::new(),
            coverage_notes: None,
        };
        let report = verify(&bundle(), &empty, &meta());
        assert_eq!(report.status, RunStatus::Incomplete);
        assert_eq!(report.exit_code(), 2);
    }

    // R3: a quote at the wrong line still fails, but the report says where it is.
    #[test]
    fn misplaced_quote_fails_but_reports_its_real_line() {
        let report = verify(
            &bundle(),
            &reply(item(
                "CONTRADICTED",
                Some(citation("F1", 1, 1, "All 48 tests pass")),
                vec![good_evidence()],
            )),
            &meta(),
        );
        let item = &report.items[0];
        assert_eq!(item.final_verdict, Verdict::NotRun);
        assert!(item
            .downgrade_reasons
            .iter()
            .any(|r| r.contains("at line 2 (one match)")));
    }

    #[test]
    fn invented_quote_hint_says_it_appears_nowhere() {
        let report = verify(
            &bundle(),
            &reply(item(
                "VERIFIED",
                Some(good_source()),
                vec![citation("F2", 1, 1, "test result: ok. 48 passed")],
            )),
            &meta(),
        );
        assert!(report.items[0]
            .downgrade_reasons
            .iter()
            .any(|r| r.contains("does not appear anywhere in F2")));
    }

    #[test]
    fn old_report_json_without_new_fields_still_loads() {
        let report = verify(
            &bundle(),
            &reply(item("VERIFIED", Some(good_source()), vec![good_evidence()])),
            &meta(),
        );
        let mut value = serde_json::to_value(&report).expect("serialize report");

        if let Some(object) = value.as_object_mut() {
            object.remove("rounds");
            if let Some(totals) = object
                .get_mut("totals")
                .and_then(|value| value.as_object_mut())
            {
                totals.remove("repaired");
            }
            if let Some(items) = object
                .get_mut("items")
                .and_then(|value| value.as_array_mut())
            {
                for item in items {
                    if let Some(item) = item.as_object_mut() {
                        item.remove("missing_evidence");
                        item.remove("round");
                        item.remove("history");
                    }
                }
            }
        }

        let loaded: Report = serde_json::from_value(value).expect("old report should load");
        assert!(loaded.rounds.is_empty());
        assert_eq!(loaded.totals.repaired, 0);
        assert!(loaded.items[0].history.is_empty());
        assert_eq!(loaded.items[0].round, 0);
        assert_eq!(loaded.items[0].missing_evidence, None);
    }
}
