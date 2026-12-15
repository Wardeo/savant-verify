Add a **repair loop** to `savant-verify`, so a NOT RUN teaches the model what to find. The attached files are the current design, the core crate, the CLI crate and its tests, and the review log. Everything in docs/REVIEW-LOG.md (R1 to R5, F1, F2) is deliberate. Preserve all of it exactly, including the token-boundary match, the empty-reply rule, the relocation hint and `CHARS_PER_TOKEN = 2`.

## Behavior

1. Round 1 is today's audit, unchanged.
2. Collect the round's **teachable items**: every item whose final verdict is NOT_RUN, in two kinds.
   - **Downgraded**: Savant gave VERIFIED or CONTRADICTED but a citation failed. Feedback lists every failure reason, including the relocation hint.
   - **Unsettled**: Savant itself said NOT_RUN. Feedback asks it to look again across all evidence files.
3. If there are teachable items and rounds remain, send a **repair turn** in the same conversation: the round-1 messages, then an `assistant` message with Savant's exact round-1 reply content, then a new `user` message with the feedback. Send `prompt_cache_key` set to the bundle nonce on every call, so SubQ can reuse the cached prefix. The feedback message must:
   - name each teachable item by id, subject and Savant's verdict, with the exact reasons in a numbered list;
   - restate the rules: exact quotes, exact line ranges, evidence only from `evidence` files, source only from `claims` files, judge each item on its own;
   - say: "For each listed item, either (a) re-cite correctly, (b) change the verdict if the evidence says otherwise, or (c) keep NOT_RUN and set `missing_evidence` to the specific record that would settle it (for example: 'CI log for commit 9c41e7a2', 'review record naming who reviewed drain.rs'). Return only the listed items, with the same ids, in the same JSON schema."
4. Verify the repair reply with **exactly the same** rules (`verify`). Then merge it into the report:
   - an item with the same id replaces the earlier version; keep the earlier version in that item's `history`;
   - ids that weren't asked about are ignored, with a run note ("repair round 2 returned unrequested item X; ignored");
   - an asked item that's missing from the reply keeps its earlier version and gets a history note.
5. Repeat up to `repair_rounds` times, default **1** (0 disables). Each round asks only about the items still NOT_RUN.
6. A failed repair call, a cut-off repair reply or an unparseable repair reply never removes or changes round-1 results. It adds a run note ("repair round 2 failed: …"), and the run's COMPLETE or INCOMPLETE status is still decided by round 1 alone.

## Data model changes (core)

- `RawItem` gains an optional `missing_evidence: String`. This is allowed in round 1 too, and the round-1 system prompt should ask for it on NOT_RUN items.
- `CheckedItem` gains:
  - `missing_evidence: Option<String>` (sanitized when rendered);
  - `round: u32`, the round that produced the final version (1 = original);
  - `history: Vec<ItemRound { round, original_verdict, final_verdict, downgrade_reasons }>`.

  Use `#[serde(default)]` on every new field, so old saved reports and runs still load.
- `Totals` gains `repaired: usize` (items that were NOT_RUN after round 1 and are VERIFIED or CONTRADICTED after a later round, having passed the citation check).
- `Report` gains `rounds: Vec<RoundSummary { round, asked: usize, changed: usize, finish_reason: Option<String>, usage: Option<Value>, error: Option<String> }>` (serde default).
- New module `repair.rs`:
  - `teachable(&Report) -> Vec<&CheckedItem>`;
  - `build_repair_messages(bundle, prior: &[ChatMessage], prior_reply_content: &str, report: &Report, opts) -> Option<Vec<ChatMessage>>`;
  - `merge_round(report: Report, round: u32, repair_reply: Result<RawReply, String>, meta: &RunMeta, bundle) -> Report`.

  Keep these pure, with no I/O, so they also compile to WebAssembly.
- Rendering: items fixed in a later round show "repaired in round N" plus a one-line history ("round 1: Savant said CONTRADICTED; citation failed: …"). NOT_RUN items show "To settle this, provide: …" when `missing_evidence` is set. The summary line adds "N repaired". A "Repair rounds" section lists each round's asked and changed counts and any error.

## CLI changes

- `--repair-rounds N`, default 1.
- The saved run adds `repair-<n>.json` files, each holding the request messages' tail (only the new user feedback message, not the whole bundle again), the raw response or `{"error": ...}`, and meta.
- `replay` re-runs round 1, then every saved repair file in order, through the same `merge_round`, with no network, and must produce byte-identical reports.
- Print progress to stderr for each repair round: items asked, elapsed, usage, including `cached_tokens`.

## Tests (named by the property they protect)

Core:
- `repair_feedback_lists_every_failure_reason_and_hint`
- `repaired_item_must_pass_the_same_citation_check`, where a repair that still cites the wrong line stays NOT_RUN
- `correct_repair_replaces_item_and_keeps_history`
- `unrequested_ids_in_repair_are_ignored_with_a_note`
- `failed_repair_round_never_changes_round_one_results`
- `repair_cannot_make_an_incomplete_run_complete`
- `missing_evidence_is_rendered_and_sanitized`
- `old_report_json_without_new_fields_still_loads`

CLI: `replay_applies_saved_repair_rounds_in_order`.

Write complete files for everything you change: `crates/core/src/{lib,bundle,prompt,response,verify,render,repair}.rs` (only the ones you change, plus `repair.rs`), `crates/cli/src/lib.rs`, `crates/cli/src/main.rs` if changed, `crates/cli/tests/replay.rs` (keep every existing test) and `docs/DESIGN.md` (add a "Repair loop" section). Code must pass `cargo fmt --check` and `cargo clippy -D warnings` on Rust 1.91. No new dependencies, no `unsafe`, and no `unwrap()` or `expect()` outside tests.
