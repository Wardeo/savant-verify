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
| R4 | (found by the demo runs) | `bundle.rs`, DESIGN, web, vscode | The design's "pessimistic" `chars / 3` token estimate wasn't pessimistic. Real runs measured 2.44 chars/token (transcript) and 2.17 (story), so a bundle reported as in budget could overflow the window. | `CHARS_PER_TOKEN = 2`, with the measurements in the doc comment. | Claude |
| R5 | (gap in coverage) | `crates/cli/tests/replay.rs` | The live runs never quoted the planted bidi branch name, so only a unit test covered the sanitizer. | End-to-end test: a hostile RLO/isolate line plus an ANSI escape in Savant's subject go through replay; neither text nor Markdown may contain the raw characters. | Claude |
| F2 | 002, 003 | all crates | `cargo fmt --check` failed (Savant's layout differs from rustfmt), and clippy `-D warnings` flagged `.is_multiple_of()` (in R4's own line), a char-slice pattern in `response.rs` and `sort_by_key` in the CLI. | `cargo fmt` plus three one-line clippy fixes. No behavior change. | Claude |
| H2 | 006 repair loop | (harness) | Savant's stream ended inside the 9th and last file (`docs/DESIGN.md`) with no finish reason, and the harness applied the 8 complete files from that unfinished reply without being asked to. | The harness now refuses to apply an unfinished reply. The 8 complete code files were reviewed and kept on purpose; the "Repair loop" section of DESIGN.md was written by Claude. | Claude |
| R6 | 006 repair loop | `repair.rs` | Gap: a repair reply could reuse an id like `C2` for a different claim, and it would replace the original if its own citations checked out. | A repair may move a citation, not swap the claim. First version required the identical source quote. **The live transcript run showed that was too strict**: Savant widened every quote to add the speaker prefix (`**builder-7:** …`), so all 5 repairs were rejected. Refined to "one quote contains the other". Tests: `repair_that_swaps_in_a_different_claim_is_ignored`, `repair_that_widens_the_same_source_quote_is_accepted`. | Claude |
| R7 | 007 repair everywhere | `web/app.js` | The browser's recorded-demo loader looked for `repair-1.json`, but the CLI saves repair rounds from `repair-2.json` (round 1 is the original audit). The 404 ended the loop, and the page silently showed round-1 numbers that differed from the CLI. | The loader starts at round 2. Checked in the browser: drift-max now shows 29 verified · 3 contradicted · 3 not run · 2 downgraded · 6 repaired, and transcript shows 2 · 4 · 3 · 0 · 2, both matching the CLI replay. | Claude |
| — | 003 CLI crate | `crates/cli/**` | Nothing. It compiled and passed its 4 tests with no edits. | — | — |
| — | 004 web + VS Code | `crates/web`, `web/`, `vscode/` | Its 3 native tests passed with no edits, and the browser replay worked on the first load. Only the `chars / 3` help text changed (R4). | — | — |

After F1, all 31 of Savant's own core tests passed on the first run. R1–R3 add 5.

## What the deterministic check does not prove

It proves that the quoted text sits at the cited place in the input, and that
proof comes only from evidence files. It does not prove that Savant drew the
right conclusion from that text. That's why every verdict prints its quote: a
reader can judge the reasoning in seconds, because the words are guaranteed to
be real.
