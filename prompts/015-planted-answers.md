Show a judge whether the demo verdicts were **right**, not just how many there were. The page (`web/index.html`, `web/app.js`, `web/style.css`), the staging script (`tools/stage-web.sh`), the planted answer key (`demo/staged/EXPECTED.md`), the script that scores runs against it (`demo/scaling/score.py`), the story demo's Definition of Done (`demo/story/inputs/definition-of-done.md`) and the committed transcript and story reports are attached.

Hold this to the same high bar as call 014 for UX, UI and security: correct, readable at 1440 px and 375 px, keyboard- and screen-reader-friendly, and nothing faked or hard-coded twice.

## The gap

The demo cards and report summaries say "2 verified · 4 contradicted · 3 not run", but never whether those verdicts were correct. The transcript and story demos were built with **planted answers written down before any audit ran** (`demo/staged/EXPECTED.md`). "Matches 7 of 8 planted answers" is the strongest line a judge can see, and the page never shows it. The drift, drift-max and absence demos have no planted answers: show nothing extra for them.

## What to build

### 1. `demo/staged/expected.json`: the answer key, machine-readable

A new committed file derived **only** from `demo/staged/EXPECTED.md`, so the page never hard-codes an answer. Shape:

```json
{
  "source": "demo/staged/EXPECTED.md",
  "note": "Planted answers, written down before any audit was run. ...",
  "rule": "...one sentence: how a report item is matched to a planted answer and when it counts as right...",
  "modes": {
    "transcript": [
      { "key": "Fix for #17 is committed", "claim": "Fix for #17 committed", "accept": ["VERIFIED"], "why": "..." },
      ...
    ],
    "story": [ ... ]
  }
}
```

- One entry per table row of EXPECTED.md, in table order: 8 for transcript, 7 for story. `accept` is the set of acceptable verdicts (`"CONTRADICTED or NOT_RUN"` becomes `["CONTRADICTED", "NOT_RUN"]`). `claim` and `why` are short plain text taken from the row.
- `key` is the phrase that finds the planted claim in a report, using **`score.py`'s rule**: an item belongs to a planted answer if its **source** citation's `quote` contains `key` as a plain, case-sensitive substring. For transcript, use exactly `score.py`'s `PLANTS` phrases. For story, take each `key` from the rung's own words in `definition-of-done.md` (e.g. `"Loom concurrency test covers drain racing push"`), long enough to match only that rung.
- Pretty-printed with two-space indent, UTF-8, ending in a newline. No other fields.

### 2. Scoring, in `web/app.js`, as `score.py` does it

Write one small pure function, `scorePlanted(report, answers)`, that returns `{ total, right, missed, rows }`, where each row is `{ claim, accept, verdicts, right, missed }`. For each planted answer: collect the report items whose `source.citation.quote` contains `key` (check types; a missing source or quote never matches); their `final_verdict`s form a set. Score exactly as `score.py`'s `acceptable()`:
- no items → **missed** (not right);
- wrong if the set contains the *opposite* of an acceptable verdict (VERIFIED ↔ CONTRADICTED);
- otherwise right if the set contains at least one acceptable verdict.
Add a comment that it mirrors `demo/scaling/score.py` (`acceptable`, final verdicts) and is presentation only: it never changes a verdict, a count or the exit code. Validate the answer file before using it (an object; `modes[mode]` an array of at most 50 entries; each `key` a non-empty string of at most 200 characters; each `accept` a non-empty array drawn only from `VERIFIED`, `CONTRADICTED`, `NOT_RUN`); anything malformed means "no planted answers" for that mode, plus one plain status message, never a crash and never a guessed score.

### 3. Where it shows

- **Staging**: `tools/stage-web.sh` copies `demo/staged/expected.json` to `dir/demo/expected.json` (a missing file is an error naming it, checked before anything is touched, like the others; remove a stale copy first). Keep every other behavior, and keep it working on bash 3.2 and bash 5 exactly as call 014 left it.
- **Page load**: fetch `./demo/expected.json` alongside the card numbers. If it is missing or malformed, the cards and reports simply show no planted-answer line (and the demo status line says the answer key could not be loaded).
- **Cards** (transcript and story only): under the verdict counts, one line such as **"Matches 7 of 8 planted answers"**, computed by `scorePlanted` from the committed `report.json` the card already loads. Use correct grammar for 1, and say "missed N" only when N > 0. Include it in the card's accessible name.
- **Report summary** (transcript and story **demo replays only**; a live run on the user's own files has no planted answers, so it shows nothing extra): below the plain-English sentence, a line "**Planted answers: matches 7 of 8.**" followed by a collapsed `<details>` "Planted answers (8)" holding a list with one row per answer: a ✓ or ✗ **plus the word "right" or "wrong"/"missed"** (never the symbol or color alone), the claim, "expected VERIFIED" (or "expected CONTRADICTED or NOT RUN"), and "got CONTRADICTED" (the set of final verdicts, "no item" when missed). End the details with one muted line saying where the answers come from: "Written down before the audit in demo/staged/EXPECTED.md; the page reads demo/staged/expected.json and scores it the way demo/scaling/score.py does." When the user picks another demo or runs a live audit, remove this block.
- The score uses the **replayed** report for the summary and the **committed** report for the card; they are expected to agree (014's cross-check already guards the totals).

### 4. Nothing else changes

- The Rust core, every `demo/` file other than the new `demo/staged/expected.json`, `vscode/` and the Pages workflow stay untouched. Core output stays byte-identical; the five demo replays must not change.
- Keep all of call 014's behavior: card numbers from data, focus and scroll to the report, cross-check warning, count tiles, marked quotes, folded history, favicon.

## Security and quality rules (unchanged)

- The CSP `<meta>` stays exactly as it is. No inline scripts or event handlers, no `style` attributes, no `innerHTML`, `insertAdjacentHTML`, `outerHTML` or `document.write` anywhere. Every string from a fetched file (the answer key included) is painted with `textContent` after `visible()`. No new network origins, scripts, fonts or dependencies; plain JavaScript, no build step.
- New elements meet 014's bar: visible focus ring on the `<summary>`, contrast at least 4.5:1 in light and dark (✓/✗ colors included), no horizontal scroll at 375 px, `aria-live` only through the existing status regions.

Return complete files for `demo/staged/expected.json`, `web/app.js`, `web/style.css`, `tools/stage-web.sh`, and `web/index.html` only if it must change. After the file blocks, add a short note: the scores you expect the page to show for transcript and story (computed by hand from the attached reports), and anything a reviewer should check.
