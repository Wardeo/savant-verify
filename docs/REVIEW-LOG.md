# Review log: what Savant wrote, and what changed in review

Savant (`subq-savant-1.4`) wrote the code. Claude Code (Anthropic's Claude
Opus) reviewed it, compiled and tested it in Docker, and fixed what was wrong.
Every hand change is listed here, so the line between Savant's work and review
fixes stays visible. The raw exchanges are in [`savant-log/`](../savant-log/).

| # | Savant exchange | File | What was wrong | Fix | Who |
|---|---|---|---|---|---|
| H1 | 002 core crate | (harness) | Savant wrote one file header as `=== FILE: crates/core/src/sanitize.rs` without the closing ` ===`. The harness silently skipped that file. | The harness now accepts the header with or without the suffix, warns whenever header count and written-file count differ, and `--from-log` re-extracts from a saved exchange with no new call. Savant's text was not changed. | Claude |
| F1 | 002 core crate | `bundle.rs` (×2), `sanitize.rs` | `fold(0, …saturating_add…)`: an untyped integer literal, so the code didn't compile (E0689). | `fold(0usize, …)`. Three one-token edits. | Claude |
| R1 | 002 core crate | `verify.rs` | Design gap: a reply with zero items and `finish_reason: stop` gave exit code 0, so an empty audit looked like a clean pass. | Zero items makes the run INCOMPLETE (exit 2). Test: `empty_reply_is_incomplete_and_never_exit_zero`. | Claude |
| R2 | 002 core crate | `verify.rs` | Design gap: a plain substring check let the quote `48 passed; 0 failed` match the text `148 passed; 0 failed`. | The match must start and end on a token boundary. Tests: `quote_matching_only_inside_a_longer_number_is_downgraded`, `quote_on_token_boundaries_still_matches`. | Claude |

| R3 | (found by the demo runs) | `verify.rs` | In the transcript demo (869k prompt tokens), Savant quoted claims word for word but cited line 1151 for 9151 and 17383 for 37383. In the story demo it cited 422 for 421. The check rightly failed them, but left the reader to hunt. | A failed citation now gets a hint: where the exact quote really occurs in that file, or that it occurs nowhere. **The verdict still stays NOT RUN.** Tests: `misplaced_quote_fails_but_reports_its_real_line`, `invented_quote_hint_says_it_appears_nowhere`. | Claude |
| — | 003 CLI crate | `crates/cli/**` | Nothing. It compiled and passed its 4 tests with no edits. | — | — |

After F1, all 31 of Savant's own core tests passed on the first run. R1–R3 add 5.

## What the deterministic check does not prove

It proves that the quoted text sits at the cited place in the input, and that
proof comes only from evidence files. It does not prove that Savant drew the
right conclusion from that text. That's why every verdict prints its quote: a
reader can judge the reasoning in seconds, because the words are guaranteed to
be real.
