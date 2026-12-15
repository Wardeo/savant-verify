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

/// One input file with a stable id such as `F1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceFile {
    pub id: String,
    pub role: Role,
    pub path: String,
    pub text: String,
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

/// All inputs for one run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bundle {
    pub mode: Mode,
    pub nonce: String,
    pub files: Vec<SourceFile>,
    pub truncations: Vec<Truncation>,
}

impl Bundle {
    /// Build a bundle, assigning `F1`, `F2`, ... in input order.
    pub fn new(mode: Mode, nonce: String, inputs: Vec<(Role, String, String)>) -> Self {
        let files = inputs
            .into_iter()
            .enumerate()
            .map(|(index, (role, path, text))| SourceFile {
                id: format!("F{}", index.saturating_add(1)),
                role,
                path,
                text,
            })
            .collect();

        Self {
            mode,
            nonce,
            files,
            truncations: Vec::new(),
        }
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
}
