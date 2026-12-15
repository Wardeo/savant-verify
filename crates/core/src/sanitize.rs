/// Options for [`sanitize`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SanitizeOpts {
    /// Escape `\n` and `\t` as well as other controls.
    pub single_line: bool,
    /// Maximum display characters before an omission marker is added.
    pub max_chars: usize,
}

impl Default for SanitizeOpts {
    fn default() -> Self {
        Self {
            single_line: false,
            max_chars: usize::MAX,
        }
    }
}

/// Make outside text safe to display.
///
/// Control characters are escaped, as are bidirectional controls, zero-width
/// characters, Unicode tag characters and variation selectors. Ordinary text is
/// left unchanged.
pub fn sanitize(input: &str, opts: SanitizeOpts) -> String {
    let mut pieces: Vec<String> = Vec::new();

    for ch in input.chars() {
        match escape_char(ch, opts.single_line) {
            Some(piece) => pieces.push(piece),
            None => pieces.push(ch.to_string()),
        }
    }

    let total_chars = pieces
        .iter()
        .map(|piece| piece.chars().count())
        .fold(0usize, |total, value| total.saturating_add(value));

    if total_chars <= opts.max_chars {
        return pieces.concat();
    }

    let mut kept = String::new();
    let mut kept_chars = 0usize;
    for piece in &pieces {
        let piece_chars = piece.chars().count();
        if kept_chars.saturating_add(piece_chars) > opts.max_chars {
            break;
        }
        kept.push_str(piece);
        kept_chars = kept_chars.saturating_add(piece_chars);
    }

    let omitted = total_chars.saturating_sub(kept_chars);
    kept.push_str(&format!("…[+{omitted} chars]"));
    kept
}

fn escape_char(ch: char, single_line: bool) -> Option<String> {
    let code = ch as u32;

    if ch == '\n' {
        return if single_line {
            Some(control_escape(code))
        } else {
            None
        };
    }
    if ch == '\t' {
        return if single_line {
            Some(control_escape(code))
        } else {
            None
        };
    }

    if code <= 0x1F || (0x7F..=0x9F).contains(&code) {
        return Some(control_escape(code));
    }

    if is_bidi_control(code)
        || is_zero_width(code)
        || (0xE0000..=0xE007F).contains(&code)
        || (0xFE00..=0xFE0F).contains(&code)
    {
        return Some(unicode_escape(code));
    }

    None
}

fn control_escape(code: u32) -> String {
    format!("\\u{{{code:02X}}}")
}

fn unicode_escape(code: u32) -> String {
    if code <= 0xFFFF {
        format!("\\u{{{code:04X}}}")
    } else {
        format!("\\u{{{code:X}}}")
    }
}

fn is_bidi_control(code: u32) -> bool {
    matches!(
        code,
        0x061C
            | 0x200E
            | 0x200F
            | 0x202A..=0x202E
            | 0x2066..=0x2069
    )
}

fn is_zero_width(code: u32) -> bool {
    matches!(code, 0x200B..=0x200D | 0x2060 | 0xFEFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dangerous_characters_are_escaped_and_plain_text_is_unchanged() {
        let opts = SanitizeOpts {
            single_line: false,
            max_chars: 1000,
        };
        let input = "ok\u{1b}\u{202e}\u{200b}\u{e0041}done";
        let output = sanitize(input, opts);

        assert!(output.contains("ok"));
        assert!(output.contains("\\u{1B}"));
        assert!(output.contains("\\u{202E}"));
        assert!(output.contains("\\u{200B}"));
        assert!(output.contains("\\u{E0041}"));
        assert!(output.contains("done"));
        assert_eq!(sanitize("ordinary text", opts), "ordinary text");
    }

    #[test]
    fn single_line_mode_escapes_newlines_and_tabs() {
        let opts = SanitizeOpts {
            single_line: true,
            max_chars: 100,
        };
        let output = sanitize("a\nb\tc", opts);
        assert!(output.contains("\\u{0A}"));
        assert!(output.contains("\\u{09}"));
    }
}
