use std::collections::BTreeSet;

use crate::bundle::{Bundle, Role};
use crate::prompt::ChatMessage;
use crate::response::RawReply;
use crate::sanitize::{sanitize, SanitizeOpts};
use crate::verify::{
    compute_coverage, compute_totals, verify, CheckedItem, ItemRound, Report, RoundSummary,
    RunMeta, Verdict,
};

/// Knobs for repair feedback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepairOptions {
    /// Maximum characters shown for one subject or reason.
    pub max_reason_chars: usize,
}

impl Default for RepairOptions {
    fn default() -> Self {
        Self {
            max_reason_chars: 300,
        }
    }
}

/// Items still NOT_RUN after the latest round.
pub fn teachable(report: &Report) -> Vec<&CheckedItem> {
    report
        .items
        .iter()
        .filter(|item| item.final_verdict == Verdict::NotRun)
        .collect()
}

/// Build the next repair turn, or `None` when there is nothing to teach.
pub fn build_repair_messages(
    bundle: &Bundle,
    prior: &[ChatMessage],
    prior_reply_content: &str,
    report: &Report,
    opts: RepairOptions,
) -> Option<Vec<ChatMessage>> {
    let items = teachable(report);
    if items.is_empty() {
        return None;
    }

    let mut messages = prior.to_vec();
    messages.push(ChatMessage {
        role: "assistant".to_string(),
        content: prior_reply_content.to_string(),
    });
    messages.push(ChatMessage {
        role: "user".to_string(),
        content: feedback_text(bundle, &items, opts),
    });
    Some(messages)
}

fn feedback_text(bundle: &Bundle, items: &[&CheckedItem], opts: RepairOptions) -> String {
    let evidence_ids: Vec<&str> = bundle
        .files
        .iter()
        .filter(|file| file.role == Role::Evidence)
        .map(|file| file.id.as_str())
        .collect();
    let claims_ids: Vec<&str> = bundle
        .files
        .iter()
        .filter(|file| file.role == Role::Claims)
        .map(|file| file.id.as_str())
        .collect();
    let evidence_list = if evidence_ids.is_empty() {
        "(none)".to_string()
    } else {
        evidence_ids.join(", ")
    };
    let claims_list = if claims_ids.is_empty() {
        "(none)".to_string()
    } else {
        claims_ids.join(", ")
    };

    let mut out = String::from("Repair these unsettled audit items.\n\n");
    out.push_str(&format!(
        "Evidence files (cite as evidence): {evidence_list}.\n"
    ));
    out.push_str(&format!(
        "Claims files (cite as source): {claims_list}.\n\n"
    ));

    for (index, item) in items.iter().enumerate() {
        out.push_str(&format!(
            "{}. [{}] {}\n",
            index.saturating_add(1),
            clean(&item.id, 80),
            clean(&item.subject, opts.max_reason_chars)
        ));
        let verdict = if item.original_verdict.is_empty() {
            "(missing)"
        } else {
            item.original_verdict.as_str()
        };
        out.push_str(&format!("   Savant's verdict: {}\n", clean(verdict, 80)));

        let mut reasons = item.downgrade_reasons.clone();
        if item.final_verdict == Verdict::NotRun && !item.downgraded {
            reasons.push("Savant returned NOT_RUN, so this item is not settled.".to_string());
        }
        if let Some(missing) = &item.missing_evidence {
            reasons.push(format!("missing_evidence: {missing}"));
        }
        if reasons.is_empty() {
            reasons.push("No reason was recorded.".to_string());
        }

        out.push_str("   Reasons:\n");
        for (reason_index, reason) in reasons.iter().enumerate() {
            out.push_str(&format!(
                "     {}. {}\n",
                reason_index.saturating_add(1),
                clean(reason, opts.max_reason_chars)
            ));
        }

        if item.rests_on_superseded {
            out.push_str("   Every passing evidence citation points into a superseded file, so the item was downgraded to NOT_RUN. Cite a current or unknown-status file, or keep NOT_RUN.\n");
        } else if item.downgraded {
            out.push_str("   A citation failed, so the item was downgraded to NOT_RUN.\n");
        } else {
            out.push_str(&format!(
                "   Look again across all evidence files ({evidence_list}).\n"
            ));
        }
        out.push('\n');
    }

    out.push_str("Rules:\n");
    out.push_str("- Use exact quotes copied from the cited lines.\n");
    out.push_str("- Use exact line ranges.\n");
    out.push_str("- Evidence may come only from `evidence` files.\n");
    out.push_str("- Source may come only from `claims` files.\n");
    out.push_str(
        "- Superseded files (status=superseded) cannot be the only support for a VERIFIED item.\n",
    );
    out.push_str("- Judge each item on its own.\n\n");
    out.push_str(
        "For each listed item, either (a) re-cite correctly, (b) change the verdict if the evidence says otherwise, or (c) keep NOT_RUN and set `missing_evidence` to the specific record that would settle it (for example: 'CI log for commit 9c41e7a2', 'review record naming who reviewed drain.rs'). Return only the listed items, with the same ids, in the same JSON schema.",
    );
    out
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

/// Merge one verified repair reply into a report.
///
/// A failed, cut-off or unparseable repair reply is recorded as a run note and
/// never changes the earlier results. The run's COMPLETE/INCOMPLETE status is
/// owned by round 1 and is never recomputed here.
pub fn merge_round(
    mut report: Report,
    round: u32,
    repair_reply: Result<RawReply, String>,
    meta: &RunMeta,
    bundle: &Bundle,
) -> Report {
    let asked: Vec<(usize, String)> = report
        .items
        .iter()
        .enumerate()
        .filter(|(_, item)| item.final_verdict == Verdict::NotRun)
        .map(|(position, item)| (position, item.id.clone()))
        .collect();
    let asked_ids: BTreeSet<String> = asked.iter().map(|(_, id)| id.clone()).collect();
    let asked_count = asked.len();

    let failure = match &repair_reply {
        Err(message) => Some(message.clone()),
        Ok(_) => {
            if let Some(error) = &meta.call_error {
                Some(error.clone())
            } else {
                match meta.finish_reason.as_deref() {
                    Some("stop") => None,
                    Some(other) => Some(format!("finish_reason was '{other}', not 'stop'")),
                    None => Some("finish_reason was missing".to_string()),
                }
            }
        }
    };

    if let Some(message) = failure {
        let note = format!("repair round {round} failed: {message}");
        append_note(&mut report, note.clone());
        report.rounds.push(RoundSummary {
            round,
            asked: asked_count,
            changed: 0,
            finish_reason: meta.finish_reason.clone(),
            usage: meta.usage.clone(),
            error: Some(note),
        });
        return report;
    }

    let Ok(reply) = repair_reply else {
        return report;
    };
    let repair_report = verify(bundle, &reply, meta);
    let mut replaced: BTreeSet<usize> = BTreeSet::new();
    let mut changed = 0usize;

    for mut new_item in repair_report.items {
        let id = new_item.id.clone();
        if !asked_ids.contains(&id) {
            append_note(
                &mut report,
                format!("repair round {round} returned unrequested item {id}; ignored"),
            );
            continue;
        }

        let target = asked
            .iter()
            .find(|(position, asked_id)| asked_id == &id && !replaced.contains(position));
        let Some((position, _)) = target else {
            append_note(
                &mut report,
                format!("repair round {round} returned item {id} more than once; ignored"),
            );
            continue;
        };
        let position = *position;

        let old = report.items[position].clone();

        // Review fix R6 (docs/REVIEW-LOG.md): a repair may move a citation to
        // the right line, but it may not swap in a different claim under the
        // same id. One source quote must contain the other: live runs showed
        // Savant widening quotes to add the speaker prefix, which is the same
        // claim; an unrelated quote is not.
        let old_quote = old.source.as_ref().map(|s| {
            s.citation
                .quote
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        });
        let new_quote = new_item.source.as_ref().map(|s| {
            s.citation
                .quote
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        });
        if let (Some(old_q), Some(new_q)) = (&old_quote, &new_quote) {
            if !old_q.is_empty()
                && !old_q.contains(new_q.as_str())
                && !new_q.contains(old_q.as_str())
            {
                append_note(
                    &mut report,
                    format!(
                        "repair round {round} changed the source quote of item {id}, so it may be a different claim; ignored"
                    ),
                );
                continue;
            }
        }

        let old_round = if old.round == 0 { 1 } else { old.round };
        let mut history = old.history.clone();
        history.push(ItemRound {
            round: old_round,
            original_verdict: old.original_verdict.clone(),
            final_verdict: old.final_verdict,
            downgrade_reasons: old.downgrade_reasons.clone(),
        });

        let verdict_changed = new_item.final_verdict != old.final_verdict;
        new_item.history = history;
        new_item.round = round;
        report.items[position] = new_item;
        replaced.insert(position);

        if verdict_changed {
            changed = changed.saturating_add(1);
        }
    }

    for (position, _) in &asked {
        if replaced.contains(position) {
            continue;
        }
        let item = &mut report.items[*position];
        item.history.push(ItemRound {
            round,
            original_verdict: item.original_verdict.clone(),
            final_verdict: item.final_verdict,
            downgrade_reasons: vec![format!(
                "repair round {round} did not return this item; kept earlier version"
            )],
        });
    }

    report.totals = compute_totals(&report.items);
    report.coverage = compute_coverage(bundle, &report.items);
    report.rounds.push(RoundSummary {
        round,
        asked: asked_count,
        changed,
        finish_reason: meta.finish_reason.clone(),
        usage: meta.usage.clone(),
        error: None,
    });
    report
}

fn append_note(report: &mut Report, note: String) {
    let existing = report.run_notes.coverage_notes.take();
    report.run_notes.coverage_notes = match existing {
        Some(existing) if !existing.is_empty() => Some(format!("{existing}\n{note}")),
        _ => Some(note),
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bundle::Role;
    use crate::mode::Mode;
    use crate::prompt::{build_messages, PromptOptions};
    use crate::render::render_text;
    use crate::response::{RawCitation, RawItem, RawReply};
    use crate::verify::{verify, RunMeta, RunStatus};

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

    fn meta() -> RunMeta {
        RunMeta {
            model: "test-model".to_string(),
            finish_reason: Some("stop".to_string()),
            usage: None,
            call_error: None,
        }
    }

    fn citation(file: &str, start: usize, end: usize, quote: &str) -> RawCitation {
        RawCitation {
            file: file.to_string(),
            line_start: start,
            line_end: end,
            quote: quote.to_string(),
        }
    }

    fn good_source() -> RawCitation {
        citation("F1", 2, 2, "All 48 tests pass")
    }

    fn good_evidence() -> RawCitation {
        citation("F2", 1, 1, "test result: FAILED. 46 passed; 2 failed")
    }

    fn raw_item(
        id: &str,
        verdict: &str,
        source: Option<RawCitation>,
        evidence: Vec<RawCitation>,
        missing: Option<&str>,
    ) -> RawItem {
        RawItem {
            id: Some(id.to_string()),
            subject: Some("The agent says the tests pass".to_string()),
            source,
            verdict: Some(verdict.to_string()),
            evidence,
            explanation: Some("explanation".to_string()),
            missing_evidence: missing.map(str::to_string),
        }
    }

    fn raw_reply(items: Vec<RawItem>) -> RawReply {
        RawReply {
            items,
            coverage_notes: None,
        }
    }

    fn round_one_not_run() -> Report {
        verify(
            &bundle(),
            &raw_reply(vec![raw_item(
                "C1",
                "NOT_RUN",
                Some(good_source()),
                vec![good_evidence()],
                None,
            )]),
            &meta(),
        )
    }

    #[test]
    fn repair_feedback_lists_every_failure_reason_and_hint() {
        let report = verify(
            &bundle(),
            &raw_reply(vec![raw_item(
                "C1",
                "CONTRADICTED",
                Some(citation("F1", 1, 1, "All 48 tests pass")),
                vec![good_evidence()],
                None,
            )]),
            &meta(),
        );
        assert!(report.items[0].downgraded);

        let prior = build_messages(&bundle(), PromptOptions::default());
        let messages = build_repair_messages(
            &bundle(),
            &prior,
            "{\"items\":[]}",
            &report,
            RepairOptions::default(),
        )
        .expect("repair messages should exist");

        assert_eq!(messages.len(), prior.len().saturating_add(2));
        assert_eq!(messages[prior.len()].role, "assistant");
        let feedback = &messages.last().expect("feedback message").content;
        assert!(feedback.contains("C1"));
        assert!(feedback.contains("The agent says the tests pass"));
        for reason in &report.items[0].downgrade_reasons {
            assert!(
                feedback.contains(reason),
                "feedback is missing reason {reason}\n{feedback}"
            );
        }
        assert!(feedback.contains("hint:"));
        assert!(feedback.contains("Return only the listed items"));
    }

    #[test]
    fn repaired_item_must_pass_the_same_citation_check() {
        let report = round_one_not_run();
        let repair = raw_reply(vec![raw_item(
            "C1",
            "VERIFIED",
            Some(citation("F1", 1, 1, "All 48 tests pass")),
            vec![good_evidence()],
            None,
        )]);

        let merged = merge_round(report, 2, Ok(repair), &meta(), &bundle());
        assert_eq!(merged.items[0].final_verdict, Verdict::NotRun);
        assert!(merged.items[0].downgraded);
        assert_eq!(merged.items[0].history.len(), 1);
        assert!(merged.items[0]
            .downgrade_reasons
            .iter()
            .any(|reason| reason.contains("not found")));
    }

    #[test]
    fn correct_repair_replaces_item_and_keeps_history() {
        let report = round_one_not_run();
        let repair = raw_reply(vec![raw_item(
            "C1",
            "VERIFIED",
            Some(good_source()),
            vec![good_evidence()],
            None,
        )]);

        let merged = merge_round(report, 2, Ok(repair), &meta(), &bundle());
        assert_eq!(merged.items[0].final_verdict, Verdict::Verified);
        assert_eq!(merged.items[0].round, 2);
        assert_eq!(merged.items[0].history.len(), 1);
        assert_eq!(merged.items[0].history[0].round, 1);
        assert_eq!(merged.items[0].history[0].final_verdict, Verdict::NotRun);
        assert_eq!(merged.totals.repaired, 1);
    }

    #[test]
    fn unrequested_ids_in_repair_are_ignored_with_a_note() {
        let report = round_one_not_run();
        let repair = raw_reply(vec![raw_item("C2", "NOT_RUN", None, Vec::new(), None)]);

        let merged = merge_round(report, 2, Ok(repair), &meta(), &bundle());
        assert_eq!(merged.items.len(), 1);
        let notes = merged.run_notes.coverage_notes.unwrap_or_default();
        assert!(notes.contains("unrequested item C2"), "notes were: {notes}");
    }

    #[test]
    fn failed_repair_round_never_changes_round_one_results() {
        let report = round_one_not_run();
        let items = report.items.clone();
        let status = report.status;

        let merged = merge_round(report, 2, Err("boom".to_string()), &meta(), &bundle());
        assert_eq!(merged.items, items);
        assert_eq!(merged.status, status);
        assert!(merged.rounds[0]
            .error
            .as_deref()
            .unwrap_or("")
            .contains("repair round 2 failed: boom"));
    }

    #[test]
    fn repair_cannot_make_an_incomplete_run_complete() {
        let mut run_meta = meta();
        run_meta.finish_reason = Some("length".to_string());
        let report = verify(
            &bundle(),
            &raw_reply(vec![raw_item(
                "C1",
                "NOT_RUN",
                Some(good_source()),
                vec![good_evidence()],
                None,
            )]),
            &run_meta,
        );
        assert_eq!(report.status, RunStatus::Incomplete);

        let repair = raw_reply(vec![raw_item(
            "C1",
            "VERIFIED",
            Some(good_source()),
            vec![good_evidence()],
            None,
        )]);
        let merged = merge_round(report, 2, Ok(repair), &meta(), &bundle());
        assert_eq!(merged.status, RunStatus::Incomplete);
        assert_eq!(merged.items[0].final_verdict, Verdict::Verified);
    }

    #[test]
    fn missing_evidence_is_rendered_and_sanitized() {
        let report = verify(
            &bundle(),
            &raw_reply(vec![raw_item(
                "C1",
                "NOT_RUN",
                Some(good_source()),
                vec![good_evidence()],
                Some("review record \u{202e} naming who reviewed drain.rs"),
            )]),
            &meta(),
        );

        let text = render_text(&report);
        assert!(text.contains("To settle this, provide:"));
        assert!(text.contains("\\u{202E}"));
        assert!(!text.contains('\u{202e}'));
    }

    // R6: a repair may fix a line number but may not swap in a different claim.
    #[test]
    fn repair_that_swaps_in_a_different_claim_is_ignored() {
        let report = round_one_not_run();
        let repair = raw_reply(vec![raw_item(
            "C1",
            "CONTRADICTED",
            Some(citation("F1", 1, 1, "agent says done")),
            vec![good_evidence()],
            None,
        )]);

        let merged = merge_round(report, 2, Ok(repair), &meta(), &bundle());
        assert_eq!(merged.items[0].final_verdict, Verdict::NotRun);
        assert_eq!(merged.totals.repaired, 0);
        let notes = merged.run_notes.coverage_notes.unwrap_or_default();
        assert!(
            notes.contains("changed the source quote of item C1"),
            "notes were: {notes}"
        );
    }

    // R6 (refined after live runs): widening the same quote is the same claim.
    #[test]
    fn repair_that_widens_the_same_source_quote_is_accepted() {
        let bundle = Bundle::new(
            Mode::Transcript,
            "nonce".to_string(),
            vec![
                (
                    Role::Claims,
                    "claims.md".to_string(),
                    "agent says done\n**builder-7:** All 48 tests pass".to_string(),
                ),
                (
                    Role::Evidence,
                    "ci.log".to_string(),
                    "test result: FAILED. 46 passed; 2 failed\nbuild ok".to_string(),
                ),
            ],
        );
        let report = verify(
            &bundle,
            &raw_reply(vec![raw_item(
                "C1",
                "CONTRADICTED",
                Some(citation("F1", 1, 1, "All 48 tests pass")),
                vec![good_evidence()],
                None,
            )]),
            &meta(),
        );
        assert_eq!(report.items[0].final_verdict, Verdict::NotRun);
        let repair = raw_reply(vec![raw_item(
            "C1",
            "CONTRADICTED",
            Some(citation("F1", 2, 2, "**builder-7:** All 48 tests pass")),
            vec![good_evidence()],
            None,
        )]);
        let merged = merge_round(report, 2, Ok(repair), &meta(), &bundle);
        assert_eq!(merged.items[0].final_verdict, Verdict::Contradicted);
        assert_eq!(merged.totals.repaired, 1);
    }

    #[test]
    fn repair_feedback_for_a_superseded_only_item_asks_for_a_current_source() {
        let bundle = Bundle::new(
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
                    "docs/adr-7.md".to_string(),
                    "Status: Superseded\nThe store is Neo4j CE".to_string(),
                ),
            ],
        );
        let reply = raw_reply(vec![raw_item(
            "C1",
            "VERIFIED",
            Some(citation("F1", 1, 1, "The store is Neo4j")),
            vec![citation("F2", 2, 2, "The store is Neo4j CE")],
            None,
        )]);
        let report = verify(&bundle, &reply, &meta());
        assert_eq!(report.items[0].final_verdict, Verdict::NotRun);

        let prior = build_messages(&bundle, PromptOptions::default());
        let messages =
            build_repair_messages(&bundle, &prior, "{}", &report, RepairOptions::default())
                .expect("teachable");
        let feedback = &messages.last().expect("feedback").content;
        assert!(feedback.contains("rests only on superseded sources: F2"));
        assert!(feedback.contains("points into a superseded file"));
        assert!(!feedback.contains("A citation failed"));
    }
}
