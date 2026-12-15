use std::fmt;

use serde::{Deserialize, Serialize};

use crate::mode::Mode;

/// What a bundled file may be used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Claims,
    Evidence,
}

impl Role {
    /// Lowercase wire name for the role.
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Claims => "claims",
            Role::Evidence => "evidence",
        }
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str((*self).as_str())
    }
}

/// Whether a file describes the present or is kept only as history.
///
/// Detected from a status marker near the top of the file
/// ([`detect_currency`]) or set by an operator override. A file saved before
/// this field existed reads back as `Unknown`, which never changes a verdict.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Currency {
    Current,
    Superseded,
    #[default]
    Unknown,
}

impl Currency {
    /// Lowercase wire name.
    pub fn as_str(self) -> &'static str {
        match self {
            Currency::Current => "current",
            Currency::Superseded => "superseded",
            Currency::Unknown => "unknown",
        }
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str((*self).as_str())
    }
}

/// An operator override: every file whose path contains `path_substr` gets
/// `currency`, whatever its text says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrencyOverride {
    pub path_substr: String,
    pub currency: Currency,
}

/// One input file with a stable id such as `F1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceFile {
    pub id: String,
    pub role: Role,
    pub path: String,
    pub text: String,
    #[serde(default)]
    pub currency: Currency,
}

impl SourceFile {
    /// Text split into lines. A trailing `\r` is dropped and a final newline
    /// does not create an extra empty line.
    pub fn lines(&self) -> Vec<&str> {
        self.text.lines().collect()
    }

    /// Number of lines as counted by [`SourceFile::lines`].
    pub fn line_count(&self) -> usize {
        self.text.lines().count()
    }
}

/// A record of one file that was shortened to fit the input budget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Truncation {
    pub file_id: String,
    pub path: String,
    pub original_lines: usize,
    pub kept_lines: usize,
}

/// Whether a skipped path was the user's declared scope or something the
/// walk could not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkipKind {
    /// The walk could not or would not read it: the record is incomplete.
    Involuntary,
    /// Left out by the user's flags or the default directory skips.
    Scope,
}

/// Why one path was skipped while collecting inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SkipCause {
    /// Extension not in the `--ext` list.
    Ext,
    /// Path matched an `--exclude` substring.
    Exclude,
    /// A `.git`, `target` or `node_modules` directory.
    DefaultDir,
    Symlink,
    /// Larger than the 4 MiB file limit.
    TooLarge,
    /// A NUL byte in the first 8 KiB (treated as binary).
    NulByte,
    NotUtf8,
    Unreadable,
    NotRegular,
    /// Its metadata could not be read.
    Metadata,
}

impl SkipCause {
    /// Scope causes are the user's declared scope; the rest are involuntary.
    pub fn kind(self) -> SkipKind {
        match self {
            SkipCause::Ext | SkipCause::Exclude | SkipCause::DefaultDir => SkipKind::Scope,
            _ => SkipKind::Involuntary,
        }
    }
}

/// One path the directory walk did not read, kept so a saved run records
/// exactly what was left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedPath {
    pub path: String,
    pub reason: String,
    pub kind: SkipKind,
    pub cause: SkipCause,
}

/// All inputs for one run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bundle {
    pub mode: Mode,
    pub nonce: String,
    pub files: Vec<SourceFile>,
    pub truncations: Vec<Truncation>,
    /// Operator overrides applied after detection, in the order given.
    #[serde(default)]
    pub currency_overrides: Vec<CurrencyOverride>,
    /// Paths the directory walk skipped. Only absence mode records these; it
    /// is empty (and not serialized) for the other modes, so their saved
    /// bundles are unchanged.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<SkippedPath>,
}

impl Bundle {
    /// Build a bundle, assigning `F1`, `F2`, ... in input order. Every file's
    /// currency is detected from its own text ([`detect_currency`]).
    pub fn new(mode: Mode, nonce: String, inputs: Vec<(Role, String, String)>) -> Self {
        let files = inputs
            .into_iter()
            .enumerate()
            .map(|(index, (role, path, text))| {
                let currency = detect_currency(&text);
                SourceFile {
                    id: format!("F{}", index.saturating_add(1)),
                    role,
                    path,
                    text,
                    currency,
                }
            })
            .collect();

        Self {
            mode,
            nonce,
            files,
            truncations: Vec::new(),
            currency_overrides: Vec::new(),
            skipped: Vec::new(),
        }
    }

    /// Apply operator overrides on top of detection and record them.
    ///
    /// An override always beats detection. When several overrides match one
    /// path, `Superseded` wins over `Current`: calling a stale file current is
    /// the mistake this feature exists to prevent. Empty substrings are
    /// ignored (they would match every file).
    pub fn apply_currency_overrides(&mut self, overrides: Vec<CurrencyOverride>) {
        let overrides: Vec<CurrencyOverride> = overrides
            .into_iter()
            .filter(|entry| !entry.path_substr.is_empty())
            .collect();
        for file in &mut self.files {
            let mut matched: Option<Currency> = None;
            for entry in &overrides {
                if file.path.contains(entry.path_substr.as_str()) {
                    matched = match (matched, entry.currency) {
                        (Some(Currency::Superseded), _) => Some(Currency::Superseded),
                        (_, currency) => Some(currency),
                    };
                }
            }
            if let Some(currency) = matched {
                file.currency = currency;
            }
        }
        self.currency_overrides.extend(overrides);
    }

    /// The currency of a file id, or `Unknown` if the id is not in the bundle.
    pub fn currency_of(&self, file_id: &str) -> Currency {
        self.files
            .iter()
            .find(|file| file.id == file_id)
            .map(|file| file.currency)
            .unwrap_or_default()
    }

    /// Pessimistic token estimate: `ceil(chars / CHARS_PER_TOKEN)` per file, summed.
    pub fn estimated_tokens(&self) -> usize {
        self.files
            .iter()
            .map(|file| estimate_tokens(&file.text))
            .fold(0usize, |total, value| total.saturating_add(value))
    }

    /// Enforce an input token budget.
    ///
    /// Without `allow_truncate` this refuses an over-budget bundle. With it, the
    /// largest evidence files are cut from the end, in line chunks, until the
    /// estimate fits. Every cut is recorded in [`Bundle::truncations`].
    pub fn enforce_budget(
        &mut self,
        max_tokens: usize,
        allow_truncate: bool,
    ) -> Result<(), BudgetError> {
        let mut estimated = self.estimated_tokens();
        if estimated <= max_tokens {
            return Ok(());
        }
        if !allow_truncate {
            return Err(BudgetError::OverBudget {
                estimated,
                max: max_tokens,
            });
        }

        loop {
            if estimated <= max_tokens {
                return Ok(());
            }

            let mut chosen: Option<(usize, usize)> = None;
            for (index, file) in self.files.iter().enumerate() {
                if file.role != Role::Evidence {
                    continue;
                }
                let tokens = estimate_tokens(&file.text);
                if tokens == 0 {
                    continue;
                }
                match chosen {
                    None => chosen = Some((index, tokens)),
                    Some((chosen_index, chosen_tokens)) => {
                        if tokens > chosen_tokens
                            || (tokens == chosen_tokens && index > chosen_index)
                        {
                            chosen = Some((index, tokens));
                        }
                    }
                }
            }

            let Some((index, _)) = chosen else {
                return Err(BudgetError::CannotFit {
                    estimated,
                    max: max_tokens,
                });
            };

            let (original_lines, kept, new_text) = {
                let lines: Vec<&str> = self.files[index].text.lines().collect();
                let original_lines = lines.len();
                let file_chars = self.files[index].text.chars().count();
                let total_without_file =
                    estimated.saturating_sub(estimate_tokens(&self.files[index].text));
                let char_counts: Vec<usize> =
                    lines.iter().map(|line| line.chars().count()).collect();

                let tokens_for_kept = |line_count: usize| -> usize {
                    if line_count == 0 {
                        return 0;
                    }
                    let chars = char_counts[..line_count]
                        .iter()
                        .copied()
                        .fold(0usize, |total, value| total.saturating_add(value));
                    estimate_tokens_from_chars(chars.saturating_add(line_count.saturating_sub(1)))
                };

                // Force at least one line to be cut. The bundle is over budget,
                // so silently normalizing the file would be wrong.
                let mut low = 0usize;
                let mut high = original_lines.saturating_sub(1);
                while low < high {
                    let middle = low.saturating_add((high - low).saturating_add(1) / 2);
                    let candidate = total_without_file.saturating_add(tokens_for_kept(middle));
                    if candidate <= max_tokens {
                        low = middle;
                    } else {
                        high = middle.saturating_sub(1);
                    }
                }

                let kept = low;
                let new_text = if kept == 0 {
                    String::new()
                } else {
                    lines[..kept].join("\n")
                };
                let _ = file_chars;
                (original_lines, kept, new_text)
            };

            self.files[index].text = new_text;

            if kept < original_lines {
                let file_id = self.files[index].id.clone();
                let path = self.files[index].path.clone();
                if let Some(existing) = self
                    .truncations
                    .iter_mut()
                    .find(|truncation| truncation.file_id == file_id)
                {
                    existing.kept_lines = kept;
                } else {
                    self.truncations.push(Truncation {
                        file_id,
                        path,
                        original_lines,
                        kept_lines: kept,
                    });
                }
            }

            estimated = self.estimated_tokens();
        }
    }
}

/// How many leading lines [`detect_currency`] reads.
pub const CURRENCY_SCAN_LINES: usize = 40;

const SUPERSEDED_WORDS: [&str; 5] = ["superseded", "deprecated", "retired", "obsolete", "stale"];
const CURRENT_WORDS: [&str; 3] = ["accepted", "current", "active"];

/// Detect whether a file marks itself superseded or current.
///
/// Only the first [`CURRENCY_SCAN_LINES`] lines are read, case-insensitively,
/// and only marker-shaped lines count, never ordinary prose:
///
/// - a status line or front-matter key: `Status: Superseded`,
///   `status: deprecated`, `**Status:** Superseded by ADR-0022`,
///   `| Status | Retired |`;
/// - a bracket tag: `[SUPERSEDED]`, `[STALE: see v2]`;
/// - a blockquote notice: `> Superseded by ADR-0022`, `> Deprecated: use X`;
/// - a `superseded_by:` / `deprecated: true` front-matter key with a value.
///
/// Any superseded marker wins. Otherwise a status line whose value starts with
/// accepted, current or active gives `Current`. Everything else is `Unknown`.
pub fn detect_currency(text: &str) -> Currency {
    let mut current = false;
    for line in text.lines().take(CURRENCY_SCAN_LINES) {
        let lower = line.to_lowercase();
        match line_marker(&lower) {
            Some(Currency::Superseded) => return Currency::Superseded,
            Some(Currency::Current) => current = true,
            _ => {}
        }
    }
    if current {
        Currency::Current
    } else {
        Currency::Unknown
    }
}

fn line_marker(lower: &str) -> Option<Currency> {
    // Markers sit at the left margin. Indented lines are code, nested data or
    // quoted examples, never a document's own status.
    let indent = lower.chars().take_while(|c| *c == ' ').count();
    if indent > 3 || lower.starts_with('\t') {
        return None;
    }

    if has_bracket_tag(lower) {
        return Some(Currency::Superseded);
    }

    let trimmed = lower.trim();
    let is_quote = trimmed.starts_with('>');
    let body = trimmed.trim_start_matches(|c: char| {
        c.is_whitespace() || matches!(c, '>' | '#' | '-' | '*' | '_' | '|' | '`')
    });

    if is_quote {
        for word in SUPERSEDED_WORDS {
            if let Some(rest) = body.strip_prefix(word) {
                let rest = rest.trim_start_matches(['*', '_']).trim_start();
                if rest.starts_with("by ") || rest.starts_with(':') || rest.starts_with('.') {
                    return Some(Currency::Superseded);
                }
            }
        }
    }

    let (key, value) = split_key_value(body)?;
    let value = clean_value(value);
    if value.contains("::") || value.contains(['{', ';']) {
        return None;
    }
    match key {
        "status" => {
            let first = words(value).next()?;
            if SUPERSEDED_WORDS.contains(&first) {
                Some(Currency::Superseded)
            } else if CURRENT_WORDS.contains(&first) {
                // "Accepted, superseded by ADR-0022" is history, not current.
                if contains_word(value, &SUPERSEDED_WORDS) {
                    Some(Currency::Superseded)
                } else {
                    Some(Currency::Current)
                }
            } else {
                None
            }
        }
        "superseded_by" | "superseded-by" | "superseded by" | "deprecated" => {
            let empty =
                value.is_empty() || matches!(value, "false" | "no" | "none" | "null" | "~" | "n/a");
            if empty {
                None
            } else {
                Some(Currency::Superseded)
            }
        }
        _ => None,
    }
}

/// `[superseded`, `[STALE` ... : a bracket tag, not an index or attribute.
/// The bracket must open at the margin or after whitespace or Markdown
/// emphasis (so `#[deprecated]` and `cache[stale]` are not tags), and the
/// keyword must end there (so `[stale_idx]` is not one either).
fn has_bracket_tag(lower: &str) -> bool {
    lower.match_indices('[').any(|(at, _)| {
        let before_ok = lower[..at]
            .chars()
            .next_back()
            .is_none_or(|c| c.is_whitespace() || matches!(c, '*' | '_' | '>' | '(' | '|'));
        if !before_ok {
            return false;
        }
        let after = lower[at.saturating_add(1)..].trim_start_matches(['*', '_', ' ']);
        SUPERSEDED_WORDS.iter().any(|word| {
            after.strip_prefix(word).is_some_and(|rest| {
                rest.chars()
                    .next()
                    .is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '('))
            })
        })
    })
}

/// Split `key: value`, `**key:** value`, `key = value` or a `| key | value |`
/// table row. The key must be short and come first on the line, so a colon in
/// the middle of a sentence never makes a status line.
fn split_key_value(body: &str) -> Option<(&str, &str)> {
    let at = body.find([':', '=', '|'])?;
    let key = body[..at]
        .trim()
        .trim_matches(|c: char| matches!(c, '*' | '_' | '`' | '"' | '\''))
        .trim();
    if key.is_empty() || key.chars().count() > 20 {
        return None;
    }
    if !key
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ' '))
    {
        return None;
    }
    Some((key, &body[at.saturating_add(1)..]))
}

fn clean_value(value: &str) -> &str {
    value.trim().trim_matches(|c: char| {
        c.is_whitespace() || matches!(c, '*' | '_' | '`' | '"' | '\'' | '|' | '[' | ']' | ',')
    })
}

fn words(value: &str) -> impl Iterator<Item = &str> {
    value
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

fn contains_word(value: &str, wanted: &[&str]) -> bool {
    words(value).any(|word| wanted.contains(&word))
}

/// Characters per token used for the budget estimate.
///
/// Review fix R4 (docs/REVIEW-LOG.md): the design first used 3, but real Savant
/// runs measured 2.44 chars/token on the transcript demo and 2.17 on the story
/// demo (line-number prefixes, hashes, JSON and diffs tokenize densely). With 3,
/// a bundle reported as in budget could overflow the window. 2 stays above both
/// measurements.
pub const CHARS_PER_TOKEN: usize = 2;

/// Token estimate for a text: `ceil(chars / CHARS_PER_TOKEN)`.
pub fn estimate_tokens(text: &str) -> usize {
    estimate_tokens_from_chars(text.chars().count())
}

fn estimate_tokens_from_chars(chars: usize) -> usize {
    let whole = chars / CHARS_PER_TOKEN;
    if chars.is_multiple_of(CHARS_PER_TOKEN) {
        whole
    } else {
        whole.saturating_add(1)
    }
}

/// Why a bundle could not be fitted to the budget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BudgetError {
    /// Truncation was not allowed and the input is too large.
    OverBudget { estimated: usize, max: usize },
    /// Even cutting every evidence file to zero lines is not enough.
    CannotFit { estimated: usize, max: usize },
}

impl fmt::Display for BudgetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BudgetError::OverBudget { estimated, max } => {
                write!(
                    f,
                    "input is over budget: estimated {estimated} tokens, max {max}"
                )
            }
            BudgetError::CannotFit { estimated, max } => {
                write!(
                    f,
                    "input cannot fit even after truncation: estimated {estimated} tokens, max {max}"
                )
            }
        }
    }
}

impl std::error::Error for BudgetError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn over_budget_without_truncate_is_an_error() {
        let mut bundle = Bundle::new(
            Mode::Transcript,
            "n".to_string(),
            vec![(Role::Evidence, "big.txt".to_string(), "x".repeat(300))],
        );

        let result = bundle.enforce_budget(10, false);
        assert!(matches!(result, Err(BudgetError::OverBudget { .. })));
        assert!(bundle.truncations.is_empty());
    }

    #[test]
    fn truncation_cuts_from_the_end_and_records_it() {
        let mut bundle = Bundle::new(
            Mode::Transcript,
            "n".to_string(),
            vec![(
                Role::Evidence,
                "ci.log".to_string(),
                "aaaa\nbbbb\ncccc".to_string(),
            )],
        );

        let result = bundle.enforce_budget(5, true);
        assert_eq!(result, Ok(()));
        assert!(bundle.estimated_tokens() <= 5);
        assert_eq!(bundle.truncations.len(), 1);
        assert_eq!(bundle.truncations[0].original_lines, 3);
        assert_eq!(bundle.truncations[0].kept_lines, 2);
        assert_eq!(bundle.files[0].text, "aaaa\nbbbb");
    }

    #[test]
    fn file_ids_are_assigned_in_order() {
        let bundle = Bundle::new(
            Mode::Drift,
            "n".to_string(),
            vec![
                (Role::Claims, "a.md".to_string(), "a".to_string()),
                (Role::Evidence, "b.rs".to_string(), "b".to_string()),
            ],
        );

        assert_eq!(bundle.files[0].id, "F1");
        assert_eq!(bundle.files[1].id, "F2");
    }

    #[test]
    fn detection_finds_superseded_status_markers() {
        let cases = [
            "Status: Superseded",
            "status: deprecated",
            "**Status:** Superseded by ADR-0022",
            "# ADR-0007\n\n**Status:** Superseded by ADR-0022",
            "[SUPERSEDED] old design",
            "[STALE: see v2]",
            "> Superseded by ADR-0022",
            "> **Deprecated:** use the v2 API",
            "---\ntitle: Old\nstatus: retired\n---",
            "- Status: Obsolete",
            "| Status | Retired |",
            "Status: Accepted, superseded by ADR-0022",
            "---\nsuperseded_by: ADR-0022\n---",
            "## Status\n\nStatus: stale",
            "Status: Superseded (see ADR-0022)",
            "deprecated: true",
        ];
        for text in cases {
            assert_eq!(detect_currency(text), Currency::Superseded, "{text:?}");
        }
    }

    #[test]
    fn detection_finds_current_status_markers() {
        for text in [
            "Status: Accepted",
            "status: current",
            "**Status:** Active",
            "---\nstatus: accepted\n---",
        ] {
            assert_eq!(detect_currency(text), Currency::Current, "{text:?}");
        }
    }

    #[test]
    fn body_prose_about_superseding_stays_unknown() {
        let cases = [
            "# Design\n\nThis approach superseded the old one, which was deprecated in May.",
            "We retired the old cache because it went stale.",
            "Note: the old store is obsolete now.",
            "## Superseded alternatives\n\nWe looked at three options.",
            "> This approach superseded the old one.",
            "The status of the old API is deprecated, see below.",
        ];
        for text in cases {
            assert_eq!(detect_currency(text), Currency::Unknown, "{text:?}");
        }
    }

    #[test]
    fn source_code_constructs_are_not_status_markers() {
        let cases = [
            "#[deprecated(note = \"use v2\")]\npub fn old() {}",
            "let x = cache[stale];",
            "let y = items[stale_idx];",
            "fn f() {\n    status: Status::Deprecated,\n}",
            "    status: deprecated",
            "\tstatus: superseded",
            "status: Status::Deprecated,",
            "deprecated: false,",
        ];
        for text in cases {
            assert_eq!(detect_currency(text), Currency::Unknown, "{text:?}");
        }
    }

    #[test]
    fn detection_reads_only_the_first_forty_lines() {
        let mut text = "filler\n".repeat(CURRENCY_SCAN_LINES);
        text.push_str("Status: Superseded\n");
        assert_eq!(detect_currency(&text), Currency::Unknown);

        let mut text = "filler\n".repeat(CURRENCY_SCAN_LINES - 1);
        text.push_str("Status: Superseded\n");
        assert_eq!(detect_currency(&text), Currency::Superseded);
    }

    #[test]
    fn any_superseded_marker_beats_a_current_one() {
        let text = "Status: Accepted\n\n> Superseded by ADR-0022";
        assert_eq!(detect_currency(text), Currency::Superseded);
    }

    #[test]
    fn bundle_new_detects_currency_for_every_file() {
        let bundle = Bundle::new(
            Mode::Drift,
            "n".to_string(),
            vec![
                (
                    Role::Claims,
                    "a.md".to_string(),
                    "Status: Accepted".to_string(),
                ),
                (
                    Role::Evidence,
                    "b.md".to_string(),
                    "[SUPERSEDED]".to_string(),
                ),
                (
                    Role::Evidence,
                    "c.rs".to_string(),
                    "fn main() {}".to_string(),
                ),
            ],
        );
        let found: Vec<Currency> = bundle.files.iter().map(|f| f.currency).collect();
        assert_eq!(
            found,
            vec![Currency::Current, Currency::Superseded, Currency::Unknown]
        );
    }

    #[test]
    fn override_flags_beat_detection_in_both_directions() {
        let mut bundle = Bundle::new(
            Mode::Drift,
            "n".to_string(),
            vec![
                (
                    Role::Evidence,
                    "docs/adr-1.md".to_string(),
                    "Status: Accepted".to_string(),
                ),
                (
                    Role::Evidence,
                    "docs/adr-2.md".to_string(),
                    "Status: Superseded".to_string(),
                ),
                (
                    Role::Evidence,
                    "src/lib.rs".to_string(),
                    "fn x() {}".to_string(),
                ),
            ],
        );
        bundle.apply_currency_overrides(vec![
            CurrencyOverride {
                path_substr: "adr-1".to_string(),
                currency: Currency::Superseded,
            },
            CurrencyOverride {
                path_substr: "adr-2".to_string(),
                currency: Currency::Current,
            },
        ]);
        assert_eq!(bundle.files[0].currency, Currency::Superseded);
        assert_eq!(bundle.files[1].currency, Currency::Current);
        assert_eq!(bundle.files[2].currency, Currency::Unknown);
        assert_eq!(bundle.currency_overrides.len(), 2);
    }

    #[test]
    fn superseded_override_wins_when_both_match_one_path() {
        let mut bundle = Bundle::new(
            Mode::Drift,
            "n".to_string(),
            vec![(Role::Evidence, "docs/adr-1.md".to_string(), "x".to_string())],
        );
        bundle.apply_currency_overrides(vec![
            CurrencyOverride {
                path_substr: "docs/".to_string(),
                currency: Currency::Superseded,
            },
            CurrencyOverride {
                path_substr: "adr-1".to_string(),
                currency: Currency::Current,
            },
        ]);
        assert_eq!(bundle.files[0].currency, Currency::Superseded);
    }

    #[test]
    fn empty_override_substring_is_ignored() {
        let mut bundle = Bundle::new(
            Mode::Drift,
            "n".to_string(),
            vec![(Role::Evidence, "a.md".to_string(), "x".to_string())],
        );
        bundle.apply_currency_overrides(vec![CurrencyOverride {
            path_substr: String::new(),
            currency: Currency::Superseded,
        }]);
        assert_eq!(bundle.files[0].currency, Currency::Unknown);
        assert!(bundle.currency_overrides.is_empty());
    }

    #[test]
    fn bundle_json_saved_before_currency_existed_still_loads_as_unknown() {
        let old = r#"{"mode":"drift","nonce":"n","files":[{"id":"F1","role":"evidence","path":"a.md","text":"Status: Superseded"}],"truncations":[]}"#;
        let bundle: Bundle = serde_json::from_str(old).expect("old bundle loads");
        assert_eq!(bundle.files[0].currency, Currency::Unknown);
        assert!(bundle.currency_overrides.is_empty());
    }

    #[test]
    fn currency_serializes_lowercase() {
        assert_eq!(
            serde_json::to_string(&Currency::Superseded).expect("json"),
            "\"superseded\""
        );
    }
}
