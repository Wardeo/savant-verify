# Savant exchange 003: 000-speed-probe

- When (UTC): 2026-12-15T18:38:25+00:00
- Model: subq-savant-1.4
- HTTP: 200
- Seconds: 77.8
- finish_reason: stop
- Usage: `{"prompt_tokens": 154, "completion_tokens": 4446, "total_tokens": 4600, "prompt_tokens_details": {"cached_tokens": 0}, "completion_tokens_details": {"reasoning_tokens": 2510}}`
- Timing: `{"first_reasoning_s": 46.02, "first_content_s": 46.02, "total_s": 77.8}`
- Files written from reply: none

## Prompt

Throughput probe. Write one Rust file, `scratch/probe.rs`, about 150 lines: a small, well-commented `LineIndex` struct that maps byte offsets to (line, column) pairs and back, with unit tests. Return it as a file block.


## Reply

=== FILE: scratch/probe.rs ===
//! A tiny line index over a UTF-8 string.
//!
//! The index stores only the byte offset at which each line starts, which is
//! enough to answer both directions of the mapping:
//!
//! * [`LineIndex::line_col`] turns a byte offset into a `(line, column)` pair.
//! * [`LineIndex::offset`] turns a `(line, column)` pair back into a byte offset.
//!
//! Conventions (kept deliberately simple and documented):
//!
//! * Lines are 1-based and split on `'\n'` only. A trailing `'\n'` therefore
//!   produces a final, empty line, exactly like `str::lines` would not but a
//!   text editor would.
//! * Columns are 0-based **byte** offsets within the line, not character or
//!   grapheme counts. This keeps the mapping cheap and lossless.
//! * An offset that points at a `'\n'` belongs to the line that the newline
//!   terminates, with a column equal to that line's content length.

/// Maps byte offsets to `(line, column)` pairs and back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineIndex {
    /// Byte offset of the first byte of every line. Never empty: for the empty
    /// string this is `vec![0]`, i.e. one empty line.
    line_starts: Vec<usize>,
    /// Total length of the indexed text in bytes.
    len: usize,
}

impl LineIndex {
    /// Builds the index by scanning `text` once for newline bytes.
    pub fn new(text: &str) -> Self {
        let mut line_starts = vec![0];
        for (i, byte) in text.bytes().enumerate() {
            if byte == b'\n' {
                line_starts.push(i + 1);
            }
        }
        Self {
            line_starts,
            len: text.len(),
        }
    }

    /// Number of lines. Always at least 1.
    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// Length of the indexed text in bytes.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the indexed text is empty.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Byte offset of the first byte of `line` (1-based), if it exists.
    pub fn line_start(&self, line: usize) -> Option<usize> {
        line.checked_sub(1)
            .and_then(|i| self.line_starts.get(i).copied())
    }

    /// Byte offset just past the content of `line`, i.e. the position of its
    /// terminating `'\n'` (or the end of the text for the last line).
    fn line_content_end(&self, line: usize) -> Option<usize> {
        let idx = line.checked_sub(1)?;
        // `line_start` validates that the line exists.
        self.line_starts.get(idx)?;
        Some(match self.line_starts.get(idx + 1) {
            Some(next_start) => next_start - 1,
            None => self.len,
        })
    }

    /// Content of `line` without its trailing newline, if the line exists and
    /// `text` is the text this index was built from.
    pub fn line_text<'a>(&self, text: &'a str, line: usize) -> Option<&'a str> {
        let start = self.line_start(line)?;
        let end = self.line_content_end(line)?;
        text.get(start..end)
    }

    /// Maps a byte offset to a 1-based line and a 0-based byte column.
    ///
    /// `offset == len()` is accepted and maps to the position just past the
    /// last byte. Anything larger returns `None`.
    pub fn line_col(&self, offset: usize) -> Option<(usize, usize)> {
        if offset > self.len {
            return None;
        }
        // Number of line starts that are <= offset; the line containing the
        // offset is the one right before that count.
        let idx = self.line_starts.partition_point(|&start| start <= offset) - 1;
        Some((idx + 1, offset - self.line_starts[idx]))
    }

    /// Maps a 1-based line and 0-based byte column back to a byte offset.
    ///
    /// The column may point at the line's terminating newline (i.e. equal to
    /// the line's content length) but not past it.
    pub fn offset(&self, line: usize, col: usize) -> Option<usize> {
        let start = self.line_start(line)?;
        let end = self.line_content_end(line)?;
        let offset = start.checked_add(col)?;
        if offset > end {
            None
        } else {
            Some(offset)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::LineIndex;

    fn index(text: &str) -> LineIndex {
        LineIndex::new(text)
    }

    #[test]
    fn empty_text_is_one_empty_line() {
        let ix = index("");
        assert_eq!(ix.line_count(), 1);
        assert!(ix.is_empty());
        assert_eq!(ix.line_col(0), Some((1, 0)));
        assert_eq!(ix.line_col(1), None);
        assert_eq!(ix.offset(1, 0), Some(0));
        assert_eq!(ix.offset(1, 1), None);
        assert_eq!(ix.offset(2, 0), None);
    }

    #[test]
    fn single_line_without_newline() {
        let ix = index("hello");
        assert_eq!(ix.line_count(), 1);
        assert_eq!(ix.len(), 5);
        assert_eq!(ix.line_col(0), Some((1, 0)));
        assert_eq!(ix.line_col(5), Some((1, 5)));
        assert_eq!(ix.line_col(6), None);
        assert_eq!(ix.offset(1, 5), Some(5));
        assert_eq!(ix.offset(1, 6), None);
    }

    #[test]
    fn multiple_lines_and_trailing_newline() {
        let text = "abc\ndef\n";
        let ix = index(text);
        assert_eq!(ix.line_count(), 3);
        assert_eq!(ix.line_start(1), Some(0));
        assert_eq!(ix.line_start(2), Some(4));
        assert_eq!(ix.line_start(3), Some(8));
        assert_eq!(ix.line_start(4), None);

        // The newline byte belongs to the line it terminates.
        assert_eq!(ix.line_col(3), Some((1, 3)));
        assert_eq!(ix.line_col(4), Some((2, 0)));
        assert_eq!(ix.line_col(8), Some((3, 0)));

        assert_eq!(ix.line_text(text, 1), Some("abc"));
        assert_eq!(ix.line_text(text, 2), Some("def"));
        assert_eq!(ix.line_text(text, 3), Some(""));
        assert_eq!(ix.line_text(text, 4), None);
    }

    #[test]
    fn empty_lines_in_the_middle() {
        let text = "a\n\nb";
        let ix = index(text);
        assert_eq!(ix.line_count(), 3);
        assert_eq!(ix.line_text(text, 2), Some(""));
        assert_eq!(ix.line_col(2), Some((2, 0)));
        assert_eq!(ix.line_col(3), Some((3, 0)));
    }

    #[test]
    fn round_trip_for_every_offset() {
        let text = "first\nsecond line\n\nfourth";
        let ix = index(text);
        for offset in 0..=text.len() {
            let (line, col) = ix.line_col(offset).expect("offset in range");
            assert_eq!(ix.offset(line, col), Some(offset), "offset {offset}");
        }
    }

    #[test]
    fn columns_are_measured_in_bytes() {
        // "é" is two bytes in UTF-8, so "!" sits at byte column 2.
        let text = "é!\nnext";
        let ix = index(text);
        assert_eq!(ix.line_col(2), Some((1, 2)));
        assert_eq!(ix.line_col(3), Some((1, 3)));
        assert_eq!(ix.line_col(4), Some((2, 0)));
        assert_eq!(ix.line_text(text, 1), Some("é!"));
    }
}
=== END FILE ===
