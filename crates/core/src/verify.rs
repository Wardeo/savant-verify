use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::bundle::{Bundle, Currency, Role, Truncation};
use crate::mode::Mode;
use crate::response::{RawCitation, RawReply};

/// A cited range may cover at most this many lines past its first (41 lines in
/// all). A wider range is reported and not searched.
pub const MAX_CITATION_SPAN: usize = 40;
/// A quote longer than this is reported and not searched (review fix R42).
pub const MAX_CITATION_QUOTE_CHARS: usize = 4_000;
/// A quote with more lines than this is reported and not searched (R42).
pub const MAX_CITATION_QUOTE_LINES: usize = 41;
/// Relocation hints are help, not proof: one report computes at most this
/// many (R42). Later failed citations still fail, just without a hint.
pub const MAX_RELOCATION_HINTS: usize = 200;
/// A hint stops looking after this many raw occurrences of the quote in one
/// file and then gives no hint rather than a wrong one (R42).
const MAX_HINT_OCCURRENCES: usize = 1_000;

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
    /// Ids of superseded files among this item's passing evidence citations,
    /// in first-cited order. Empty when none are superseded.
    #[serde(default)]
    pub superseded_sources: Vec<String>,
    /// True when the item would have been VERIFIED but every passing evidence
    /// citation points into a superseded file, so it was downgraded.
    #[serde(default)]
    pub rests_on_superseded: bool,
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
    /// Items downgraded to NOT_RUN because their only support was superseded.
    /// Also counted in `downgraded`.
    #[serde(default)]
    pub superseded_only: usize,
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
    #[serde(default)]
    pub currency: Currency,
}

/// A file that no item cited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UncitedFile {
    pub id: String,
    pub path: String,
}

/// How many files of one role Savant cited at all.
///
/// A file counts as cited if any final item names it in a source or evidence
/// citation, whether or not that citation passed its check. `uncited` lists
/// every other file of the role, with no cap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleCoverage {
    pub role: Role,
    pub files_sent: usize,
    pub files_cited: usize,
    pub uncited: Vec<UncitedFile>,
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
    /// Citation coverage per role, evidence first. Empty in reports saved
    /// before coverage existed.
    #[serde(default)]
    pub coverage: Vec<RoleCoverage>,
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
            coverage: compute_coverage(bundle, &[]),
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
    CitationChecker::new(bundle).check(citation, expected_role)
}

/// Checks many citations against one bundle. Review fix R42: each file is
/// split into lines and normalized once per report rather than once per
/// citation, oversized quotes and ranges are refused before any search, and
/// relocation hints are bounded, so a hostile or runaway reply (or a saved run
/// someone hands you) cannot buy unbounded CPU or memory.
pub(crate) struct CitationChecker<'a> {
    bundle: &'a Bundle,
    files: HashMap<&'a str, FileIndex<'a>>,
    hints_left: usize,
}

/// One file's lines, and its whole text normalized with each line's place in
/// it, built on first use.
struct FileIndex<'a> {
    lines: Vec<&'a str>,
    normalized: Option<NormalizedFile>,
}

struct NormalizedFile {
    text: String,
    /// Start offset in `text` of each line that has non-space content, with
    /// its 0-based line index, in order.
    line_starts: Vec<(usize, usize)>,
}

impl<'a> CitationChecker<'a> {
    pub(crate) fn new(bundle: &'a Bundle) -> Self {
        CitationChecker {
            bundle,
            files: HashMap::new(),
            hints_left: MAX_RELOCATION_HINTS,
        }
    }

    fn index(&mut self, file: &'a crate::bundle::SourceFile) -> &mut FileIndex<'a> {
        self.files
            .entry(file.id.as_str())
            .or_insert_with(|| FileIndex {
                lines: file.lines(),
                normalized: None,
            })
    }

    pub(crate) fn check(&mut self, citation: &RawCitation, expected_role: Role) -> CitationCheck {
        let bundle = self.bundle;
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
        let mut searchable = true;

        if start == 0 || start > end {
            reasons.push(format!("invalid line range {start}..{end}"));
        } else {
            if end.saturating_sub(start) > MAX_CITATION_SPAN {
                reasons.push(format!(
                    "line span {start}..{end} covers {} lines, more than {MAX_CITATION_SPAN}",
                    end.saturating_sub(start)
                ));
                // R42: a wider range is not joined or searched.
                searchable = false;
            }
            if let Some(file) = file {
                let count = self.index(file).lines.len();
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

        // R42: refuse an oversized quote before stripping, normalizing or
        // searching it. Counting stops one past each cap.
        let quote_chars = citation
            .quote
            .chars()
            .take(MAX_CITATION_QUOTE_CHARS.saturating_add(1))
            .count();
        let quote_lines = citation
            .quote
            .split('\n')
            .take(MAX_CITATION_QUOTE_LINES.saturating_add(1))
            .count();
        if quote_chars > MAX_CITATION_QUOTE_CHARS {
            reasons.push(format!(
                "quote is longer than {MAX_CITATION_QUOTE_CHARS} characters; not searched"
            ));
            return CitationCheck {
                ok: false,
                reasons,
                stripped_line_numbers: false,
            };
        }
        if quote_lines > MAX_CITATION_QUOTE_LINES {
            reasons.push(format!(
                "quote has more than {MAX_CITATION_QUOTE_LINES} lines; not searched"
            ));
            return CitationCheck {
                ok: false,
                reasons,
                stripped_line_numbers: false,
            };
        }

        let (stripped_quote, stripped) = strip_line_number_prefixes(&citation.quote);
        let trimmed = stripped_quote.trim();
        if trimmed.chars().count() < 8 {
            reasons.push("quote is shorter than 8 characters after trimming".to_string());
        } else if range_valid && searchable {
            if let Some(file) = file {
                let lines = &self.index(file).lines;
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
        if !reasons.is_empty() && trimmed.chars().count() >= 8 && self.hints_left > 0 {
            if let Some(file) = file {
                self.hints_left = self.hints_left.saturating_sub(1);
                if let Some(hint) = self.relocation_hint(file, trimmed) {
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
    ///
    /// The answer is the same as sliding a window as tall as the quote down
    /// every line (the R3 rule), but only windows around a place where the
    /// normalized file contains the quote are tried (R42). A window can only
    /// match there, and each tried window is checked by the R3 rule itself.
    fn relocation_hint(
        &mut self,
        file: &'a crate::bundle::SourceFile,
        quote: &str,
    ) -> Option<String> {
        let span = quote.lines().count().max(1);
        let wanted = normalize_whitespace(quote);
        if wanted.is_empty() {
            return None;
        }
        let index = self.index(file);
        if index.normalized.is_none() {
            index.normalized = Some(normalize_file(&index.lines));
        }
        let lines = &index.lines;
        let normalized = index.normalized.as_ref()?;

        let window_matches = |start: usize| {
            let end = (start + span).min(lines.len());
            let window = normalize_whitespace(&lines[start..end].join("\n"));
            contains_on_token_boundary(&window, &wanted)
        };

        let mut starts: Vec<usize> = Vec::new();
        let mut next_unchecked = 0usize;
        let mut seen = 0usize;
        let mut from = 0usize;
        'occurrences: while let Some(found) = normalized.text[from..].find(&wanted) {
            let at = from + found;
            seen = seen.saturating_add(1);
            if seen > MAX_HINT_OCCURRENCES {
                return None;
            }
            let first_line = normalized.line_of(at);
            let last_line = normalized.line_of(at + wanted.len() - 1);
            if last_line.saturating_sub(first_line) < span {
                let lowest = (last_line + 1).saturating_sub(span).max(next_unchecked);
                for start in lowest..=first_line {
                    if window_matches(start) {
                        starts.push(start + 1);
                        if starts.len() > 3 {
                            break 'occurrences;
                        }
                    }
                }
                next_unchecked = next_unchecked.max(first_line + 1);
            }
            let step = normalized.text[at..]
                .chars()
                .next()
                .map_or(1, char::len_utf8);
            from = at + step;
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
}

/// Normalize a whole file the way [`normalize_whitespace`] would normalize its
/// lines joined by newlines, and remember where each line starts.
fn normalize_file(lines: &[&str]) -> NormalizedFile {
    let mut text = String::new();
    let mut line_starts = Vec::new();
    for (line_index, line) in lines.iter().enumerate() {
        let part = normalize_whitespace(line);
        if part.is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push(' ');
        }
        line_starts.push((text.len(), line_index));
        text.push_str(&part);
    }
    NormalizedFile { text, line_starts }
}

impl NormalizedFile {
    /// The 0-based line holding byte `offset` of the normalized text.
    fn line_of(&self, offset: usize) -> usize {
        let position = self
            .line_starts
            .partition_point(|(start, _)| *start <= offset);
        self.line_starts
            .get(position.saturating_sub(1))
            .map_or(0, |(_, line)| *line)
    }
}

/// Apply item rules to every item in a parsed reply.
pub fn verify(bundle: &Bundle, reply: &RawReply, run_meta: &RunMeta) -> Report {
    let mut items = Vec::with_capacity(reply.items.len());
    let mut id_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut checker = CitationChecker::new(bundle);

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
            check: checker.check(citation, Role::Claims),
        });
        let evidence: Vec<CheckedCitation> = raw
            .evidence
            .iter()
            .map(|citation| CheckedCitation {
                citation: citation.clone(),
                check: checker.check(citation, Role::Evidence),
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

        let mut downgraded = !reasons.is_empty();
        let mut final_verdict = if base_verdict == Verdict::NotRun || downgraded {
            Verdict::NotRun
        } else {
            base_verdict
        };

        // Source currency: a citation can match a superseded file exactly and
        // still describe the past. Unknown never downgrades.
        let passing: Vec<&str> = evidence
            .iter()
            .filter(|checked| checked.check.ok)
            .map(|checked| checked.citation.file.as_str())
            .collect();
        let mut superseded_sources: Vec<String> = Vec::new();
        for file_id in &passing {
            if bundle.currency_of(file_id) == Currency::Superseded
                && !superseded_sources.iter().any(|seen| seen == file_id)
            {
                superseded_sources.push((*file_id).to_string());
            }
        }
        let all_superseded = !passing.is_empty()
            && passing
                .iter()
                .all(|file_id| bundle.currency_of(file_id) == Currency::Superseded);
        let rests_on_superseded = final_verdict == Verdict::Verified && all_superseded;
        if rests_on_superseded {
            reasons.push(format!(
                "rests only on superseded sources: {}",
                superseded_sources.join(", ")
            ));
            downgraded = true;
            final_verdict = Verdict::NotRun;
        }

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
            superseded_sources,
            rests_on_superseded,
        });
    }

    let duplicate_ids = id_counts
        .into_iter()
        .filter_map(|(id, count)| if count > 1 { Some(id) } else { None })
        .collect();

    let totals = compute_totals(&items);
    let coverage = compute_coverage(bundle, &items);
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
        coverage,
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
        if item.rests_on_superseded && item.final_verdict == Verdict::NotRun {
            totals.superseded_only = totals.superseded_only.saturating_add(1);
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
            currency: file.currency,
        })
        .collect()
}

/// Per-role citation coverage over the final items, evidence first.
pub fn compute_coverage(bundle: &Bundle, items: &[CheckedItem]) -> Vec<RoleCoverage> {
    let mut cited: BTreeSet<&str> = BTreeSet::new();
    for item in items {
        if let Some(source) = &item.source {
            cited.insert(source.citation.file.as_str());
        }
        for evidence in &item.evidence {
            cited.insert(evidence.citation.file.as_str());
        }
    }

    [Role::Evidence, Role::Claims]
        .into_iter()
        .map(|role| {
            let mut files_sent = 0usize;
            let mut files_cited = 0usize;
            let mut uncited = Vec::new();
            for file in bundle.files.iter().filter(|file| file.role == role) {
                files_sent = files_sent.saturating_add(1);
                if cited.contains(file.id.as_str()) {
                    files_cited = files_cited.saturating_add(1);
                } else {
                    uncited.push(UncitedFile {
                        id: file.id.clone(),
                        path: file.path.clone(),
                    });
                }
            }
            RoleCoverage {
                role,
                files_sent,
                files_cited,
                uncited,
            }
        })
        .collect()
}

/// True if `needle` occurs in `haystack` such that it does not start or end in
/// the middle of a word or number. Without this, the quote "48 passed" would
/// "match" the text "148 passed". Added in review (see docs/REVIEW-LOG.md).
pub(crate) fn contains_on_token_boundary(haystack: &str, needle: &str) -> bool {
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

pub(crate) fn normalize_whitespace(text: &str) -> String {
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

pub(crate) fn strip_line_number_prefixes(quote: &str) -> (String, bool) {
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

    fn evidence_bundle(text: &str) -> Bundle {
        Bundle::new(
            Mode::Transcript,
            "nonce".to_string(),
            vec![
                (
                    Role::Claims,
                    "claims.md".to_string(),
                    "claim line".to_string(),
                ),
                (Role::Evidence, "e.log".to_string(), text.to_string()),
            ],
        )
    }

    /// The R3 hint rule exactly as it was before R42: slide a window as tall
    /// as the quote down every line. Kept here as the reference.
    fn reference_hint(text: &str, quote: &str) -> Vec<usize> {
        let lines: Vec<&str> = text.lines().collect();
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
        starts
    }

    fn hint_text(starts: &[usize]) -> String {
        match starts {
            [] => "hint: this quote does not appear anywhere in F2".to_string(),
            [one] => format!("hint: the exact quote does appear in F2 at line {one} (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN"),
            many => format!(
                "hint: the exact quote appears in F2 at {} places (first at line {}); the verdict still stands as NOT RUN",
                if many.len() > 3 { "more than 3".to_string() } else { many.len().to_string() },
                many[0]
            ),
        }
    }

    #[test]
    fn fast_hint_matches_the_sliding_window_rule() {
        // Review fix R42: the hint search only tries windows around places
        // where the normalized file holds the quote. It must give exactly the
        // answer of the original rule, including quotes split across lines,
        // blank lines, repeats, token boundaries and multi-byte text.
        let texts = [
            "alpha beta gamma\ndelta epsilon\n\nzeta eta theta\nalpha beta gamma",
            "x\n  alpha   beta\n\tgamma delta\n\n\nalpha\nbeta gamma delta\nend",
            "148 passed\n48 passed\n 48  passed \n48 passed; done\n48 passed",
            "aaaa aaaa\naaaa aaaa\naaaa aaaa aaaa\naaaa\naaaa aaaa",
            "naïve café über\nnaïve café\nüber naïve café über\n",
            "one two three four\nfive six\nseven eight\nnine ten\none two three",
            "\n\n\nlead space line\n   \n  lead space line  \ntrail",
        ];
        let quotes = [
            "alpha beta gamma",
            "beta gamma delta",
            "alpha beta\ngamma delta",
            "48 passed",
            "aaaa aaaa",
            "aaaa aaaa aaaa aaaa",
            "naïve café über",
            "café\nüber naïve",
            "three four five six",
            "four\nfive six\nseven",
            "lead space line",
            "not present at all",
            "gamma delta epsilon",
        ];
        let mut compared = 0;
        let mut found_somewhere = 0;
        for text in texts {
            // Quotes built from the file's own words, on one line and split
            // across two, so most cases really relocate.
            let words: Vec<&str> = text.split_whitespace().collect();
            let mut generated: Vec<String> = Vec::new();
            for first in 0..words.len() {
                for count in 2..=5 {
                    let Some(run) = words.get(first..first + count) else {
                        continue;
                    };
                    generated.push(run.join(" "));
                    let (head, tail) = run.split_at(count / 2);
                    generated.push(format!("{}\n{}", head.join(" "), tail.join(" ")));
                }
            }
            let all: Vec<&str> = quotes
                .iter()
                .copied()
                .chain(generated.iter().map(String::as_str))
                .collect();
            for quote in all {
                if quote.chars().count() < 8 {
                    continue;
                }
                let bundle = evidence_bundle(text);
                // Cite line 1..1 so the check fails and a hint is computed.
                let check = check_citation(&bundle, &citation("F2", 1, 1, quote), Role::Evidence);
                let hint = check
                    .reasons
                    .iter()
                    .find(|reason| reason.starts_with("hint:"))
                    .cloned();
                let want = reference_hint(text, quote);
                if check.ok {
                    continue;
                }
                assert_eq!(
                    hint.as_deref(),
                    Some(hint_text(&want).as_str()),
                    "text {text:?} quote {quote:?}"
                );
                compared += 1;
                if !want.is_empty() {
                    found_somewhere += 1;
                }
            }
        }
        assert!(compared >= 80, "only {compared} cases compared");
        assert!(found_somewhere >= 15, "only {found_somewhere} relocations");
    }

    #[test]
    fn oversized_quotes_and_ranges_are_refused_before_any_search() {
        // Review fix R42.
        let bundle = long_bundle();
        let long_quote = "line 1 ".repeat(MAX_CITATION_QUOTE_CHARS);
        let check = check_citation(&bundle, &citation("F2", 1, 1, &long_quote), Role::Evidence);
        assert!(!check.ok);
        assert!(check
            .reasons
            .iter()
            .any(|reason| reason == "quote is longer than 4000 characters; not searched"));
        assert!(!check
            .reasons
            .iter()
            .any(|reason| reason.starts_with("hint:")));

        let tall_quote = vec!["line 1"; MAX_CITATION_QUOTE_LINES + 1].join("\n");
        let check = check_citation(&bundle, &citation("F2", 1, 1, &tall_quote), Role::Evidence);
        assert!(check
            .reasons
            .iter()
            .any(|reason| reason == "quote has more than 41 lines; not searched"));

        // A range wider than 40 lines past its start is reported and not
        // searched, even when the quote is inside it.
        let check = check_citation(&bundle, &citation("F2", 1, 50, "line 49"), Role::Evidence);
        assert!(check
            .reasons
            .iter()
            .any(|reason| reason == "line span 1..50 covers 49 lines, more than 40"));
        assert!(!check
            .reasons
            .iter()
            .any(|reason| reason.starts_with("quote not found")));
    }

    #[test]
    fn one_report_computes_at_most_the_hint_budget() {
        // Review fix R42: every citation still fails on its own merits, but
        // only the first MAX_RELOCATION_HINTS get a hint.
        let bundle = long_bundle();
        let evidence: Vec<RawCitation> = (0..MAX_RELOCATION_HINTS + 5)
            .map(|_| citation("F2", 1, 1, "line 42 is here"))
            .collect();
        let report = verify(
            &bundle,
            &reply(item(
                "VERIFIED",
                Some(citation("F1", 1, 1, "claim line")),
                evidence,
            )),
            &meta(),
        );
        let reasons = &report.items[0].downgrade_reasons;
        let failed = reasons
            .iter()
            .filter(|reason| reason.contains("quote not found"))
            .count();
        let hints = reasons
            .iter()
            .filter(|reason| reason.contains("hint:"))
            .count();
        assert_eq!(failed, MAX_RELOCATION_HINTS + 5);
        assert_eq!(hints, MAX_RELOCATION_HINTS);
        assert_eq!(report.items[0].final_verdict, Verdict::NotRun);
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

    /// Claims F1; evidence F2 superseded, F3 superseded, F4 current, F5 unknown.
    fn currency_bundle() -> Bundle {
        Bundle::new(
            Mode::Drift,
            "nonce".to_string(),
            vec![
                (
                    Role::Claims,
                    "README.md".to_string(),
                    "The store is Neo4j".to_string(),
                ),
                (
                    Role::Evidence,
                    "docs/adr-0007.md".to_string(),
                    "Status: Superseded by ADR-0022\nThe store is SurrealDB embedded".to_string(),
                ),
                (
                    Role::Evidence,
                    "docs/old-notes.md".to_string(),
                    "[STALE]\nThe store is SurrealDB embedded".to_string(),
                ),
                (
                    Role::Evidence,
                    "docs/adr-0022.md".to_string(),
                    "Status: Accepted\nThe store is Neo4j CE in production".to_string(),
                ),
                (
                    Role::Evidence,
                    "src/store.rs".to_string(),
                    "// The store is SurrealDB embedded\nfn open() {}".to_string(),
                ),
            ],
        )
    }

    fn currency_item(verdict: &str, evidence: Vec<RawCitation>) -> RawItem {
        item(
            verdict,
            Some(citation("F1", 1, 1, "The store is Neo4j")),
            evidence,
        )
    }

    #[test]
    fn verified_item_resting_only_on_superseded_files_is_downgraded_to_not_run() {
        let bundle = currency_bundle();
        let raw = currency_item(
            "VERIFIED",
            vec![
                citation("F2", 2, 2, "The store is SurrealDB embedded"),
                citation("F3", 2, 2, "The store is SurrealDB embedded"),
            ],
        );
        let report = verify(&bundle, &reply(raw), &meta());
        let checked = &report.items[0];

        assert_eq!(checked.final_verdict, Verdict::NotRun);
        assert!(checked.downgraded);
        assert!(checked.rests_on_superseded);
        assert_eq!(checked.superseded_sources, vec!["F2", "F3"]);
        assert!(checked
            .downgrade_reasons
            .contains(&"rests only on superseded sources: F2, F3".to_string()));
        assert_eq!(report.totals.superseded_only, 1);
        assert_eq!(report.totals.downgraded, 1);
        assert_eq!(report.totals.verified, 0);
        assert_eq!(report.exit_code(), 1);
    }

    #[test]
    fn verified_item_with_mixed_sources_stays_verified_and_records_the_superseded_ones() {
        let bundle = currency_bundle();
        let raw = currency_item(
            "VERIFIED",
            vec![
                citation("F2", 2, 2, "The store is SurrealDB embedded"),
                citation("F4", 2, 2, "The store is Neo4j CE in production"),
            ],
        );
        let report = verify(&bundle, &reply(raw), &meta());
        let checked = &report.items[0];

        assert_eq!(checked.final_verdict, Verdict::Verified);
        assert!(!checked.downgraded);
        assert!(!checked.rests_on_superseded);
        assert_eq!(checked.superseded_sources, vec!["F2"]);
        assert_eq!(report.totals.superseded_only, 0);
    }

    #[test]
    fn unknown_status_evidence_never_downgrades() {
        let bundle = currency_bundle();
        let raw = currency_item(
            "VERIFIED",
            vec![citation("F5", 1, 1, "The store is SurrealDB embedded")],
        );
        let report = verify(&bundle, &reply(raw), &meta());
        let checked = &report.items[0];

        assert_eq!(bundle.files[4].currency, Currency::Unknown);
        assert_eq!(checked.final_verdict, Verdict::Verified);
        assert!(checked.superseded_sources.is_empty());
        assert!(checked.downgrade_reasons.is_empty());
    }

    #[test]
    fn superseded_plus_unknown_evidence_stays_verified() {
        let bundle = currency_bundle();
        let raw = currency_item(
            "VERIFIED",
            vec![
                citation("F2", 2, 2, "The store is SurrealDB embedded"),
                citation("F5", 1, 1, "The store is SurrealDB embedded"),
            ],
        );
        let report = verify(&bundle, &reply(raw), &meta());
        assert_eq!(report.items[0].final_verdict, Verdict::Verified);
        assert_eq!(report.items[0].superseded_sources, vec!["F2"]);
    }

    #[test]
    fn failed_citation_into_a_superseded_file_does_not_count_as_support() {
        // F2's citation fails (wrong quote); the passing one is current, so the
        // item is judged on the normal rules only.
        let bundle = currency_bundle();
        let raw = currency_item(
            "VERIFIED",
            vec![
                citation("F2", 2, 2, "this text is not in the file"),
                citation("F4", 2, 2, "The store is Neo4j CE in production"),
            ],
        );
        let report = verify(&bundle, &reply(raw), &meta());
        let checked = &report.items[0];
        assert_eq!(checked.final_verdict, Verdict::NotRun);
        assert!(!checked.rests_on_superseded);
        assert!(checked.superseded_sources.is_empty());
    }

    #[test]
    fn contradicted_item_on_superseded_sources_is_not_downgraded_but_records_them() {
        let bundle = currency_bundle();
        let raw = currency_item(
            "CONTRADICTED",
            vec![citation("F2", 2, 2, "The store is SurrealDB embedded")],
        );
        let report = verify(&bundle, &reply(raw), &meta());
        let checked = &report.items[0];
        assert_eq!(checked.final_verdict, Verdict::Contradicted);
        assert!(!checked.rests_on_superseded);
        assert_eq!(checked.superseded_sources, vec!["F2"]);
    }

    #[test]
    fn coverage_counts_every_file_and_lists_every_uncited_one() {
        let bundle = currency_bundle();
        let raw = currency_item(
            "VERIFIED",
            vec![citation("F4", 2, 2, "The store is Neo4j CE in production")],
        );
        let report = verify(&bundle, &reply(raw), &meta());

        assert_eq!(report.coverage.len(), 2);
        let evidence = &report.coverage[0];
        assert_eq!(evidence.role, Role::Evidence);
        assert_eq!(evidence.files_sent, 4);
        assert_eq!(evidence.files_cited, 1);
        let uncited: Vec<&str> = evidence.uncited.iter().map(|f| f.id.as_str()).collect();
        assert_eq!(uncited, vec!["F2", "F3", "F5"]);
        assert_eq!(evidence.uncited[0].path, "docs/adr-0007.md");

        let claims = &report.coverage[1];
        assert_eq!(claims.role, Role::Claims);
        assert_eq!(claims.files_sent, 1);
        assert_eq!(claims.files_cited, 1);
        assert!(claims.uncited.is_empty());
    }

    #[test]
    fn coverage_scales_to_hundreds_of_files_with_no_cap() {
        let mut inputs = vec![(
            Role::Claims,
            "c.md".to_string(),
            "claim text here".to_string(),
        )];
        for index in 0..300 {
            inputs.push((
                Role::Evidence,
                format!("e/{index}.log"),
                format!("evidence line {index}"),
            ));
        }
        let bundle = Bundle::new(Mode::Drift, "n".to_string(), inputs);
        let raw = item(
            "VERIFIED",
            Some(citation("F1", 1, 1, "claim text here")),
            vec![citation("F2", 1, 1, "evidence line 0")],
        );
        let report = verify(&bundle, &reply(raw), &meta());
        let evidence = &report.coverage[0];
        assert_eq!(evidence.files_sent, 300);
        assert_eq!(evidence.files_cited, 1);
        assert_eq!(evidence.uncited.len(), 299);
    }

    #[test]
    fn failed_report_still_reports_coverage_with_nothing_cited() {
        let bundle = currency_bundle();
        let report = Report::failed(&bundle, &meta(), "boom");
        assert_eq!(report.coverage[0].files_sent, 4);
        assert_eq!(report.coverage[0].files_cited, 0);
        assert_eq!(report.coverage[0].uncited.len(), 4);
    }

    #[test]
    fn report_saved_before_currency_and_coverage_still_deserializes() {
        let bundle = currency_bundle();
        let raw = currency_item(
            "VERIFIED",
            vec![citation("F4", 2, 2, "The store is Neo4j CE in production")],
        );
        let report = verify(&bundle, &reply(raw), &meta());
        let mut value = serde_json::to_value(&report).expect("serialize");
        let object = value.as_object_mut().expect("object");
        object.remove("coverage");
        object["totals"]
            .as_object_mut()
            .expect("totals")
            .remove("superseded_only");
        for entry in object["file_index"].as_array_mut().expect("index") {
            entry.as_object_mut().expect("entry").remove("currency");
        }
        for entry in object["items"].as_array_mut().expect("items") {
            let entry = entry.as_object_mut().expect("item");
            entry.remove("superseded_sources");
            entry.remove("rests_on_superseded");
        }

        let loaded: Report = serde_json::from_value(value).expect("old report loads");
        assert!(loaded.coverage.is_empty());
        assert_eq!(loaded.totals.superseded_only, 0);
        assert_eq!(loaded.file_index[0].currency, Currency::Unknown);
        assert!(loaded.items[0].superseded_sources.is_empty());
    }
}
