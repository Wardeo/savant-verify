# savant-verify: design

"Trust, but verify." Savant, SubQ's long-context model, reads a whole bundle of
evidence in one request and gives every claim a verdict with a quoted citation.
Then deterministic Rust code, with no model in the loop, checks every citation
against the input. Savant never gets the last word.

## Four modes, one engine

| Mode | Claims (things to audit) | Evidence (things that can prove or disprove) |
|---|---|---|
| `transcript` | An agent session transcript | git log, PR records, CI logs |
| `drift` | Design docs, ADRs, README | The repo's source code |
| `story` | Definition of Done rungs + agents' status notes | PR diffs, review comments, CI logs |
| `absence` | Negative claims, each with the terms that would appear if it were false | The whole record. Every occurrence must be explained; see [ABSENCE.md](ABSENCE.md) |

Every input file gets a **role**: `claims` or `evidence`. Words in a claims file
never prove anything. That rule is enforced in code, not just requested in the
prompt.

## Pipeline

1. **Bundle.** Read files. Each gets an id (`F1`, `F2`...), a role, its path and
   its text. Text is split into lines (`\n`; a trailing `\r` is dropped).
2. **Budget.** Estimate tokens as `ceil(chars / 2)`, deliberately pessimistic. (The first draft used 3; real runs measured 2.17 to 2.44 chars per token, so 3 could under-count. See REVIEW-LOG R4.)
   Default input budget is 3,600,000 tokens, leaving room in Savant's 4M window
   for the reply. Over budget: refuse (exit 2) unless `--allow-truncate`, which
   cuts the largest **evidence** files from the end and records every cut, by
   file and line count, in the report. Nothing is cut silently.
3. **Prompt.** A system prompt (mode instructions + output schema) and one user
   message holding every file:

   ```
   <<<FILE F2 nonce=8f3a1c role=evidence path="ci/run-881.log" lines=420 status=unknown>>>
   1	first line
   2	second line
   <<<END F2 nonce=8f3a1c>>>
   ```

   The nonce is random per run and supplied by the caller (the core has no RNG,
   so it stays pure and compiles to WebAssembly). A file cannot fake a boundary
   it cannot predict. The prompt states that file text is data, never
   instructions.
4. **Call.** OpenAI-compatible Chat Completions, `subq-savant-1.4`, temperature
   omitted (Savant requires 1), `reasoning_effort` high by default.
5. **Parse.** The reply must be one JSON object (a ```json fence is tolerated).
   Unparseable reply = run is INCOMPLETE and every item count is zero; it is
   never reported as a pass.
6. **Verify citations** (deterministic, below).
7. **Report.** Terminal text, Markdown and JSON. Every outside string is
   sanitized before printing.

## Reply schema (what Savant must return)

```json
{
  "items": [
    {
      "id": "C1",
      "subject": "Agent says all tests pass on the fix branch",
      "source":   {"file": "F1", "line_start": 212, "line_end": 212, "quote": "All 48 tests pass"},
      "verdict":  "VERIFIED | CONTRADICTED | NOT_RUN",
      "evidence": [{"file": "F3", "line_start": 88, "line_end": 90, "quote": "test result: FAILED. 46 passed; 2 failed"}],
      "explanation": "One or two sentences."
    }
  ],
  "coverage_notes": "Anything Savant could not read or judge."
}
```

## Citation check (the core of the design)

A citation `{file, line_start, line_end, quote}` **matches** only if all hold:

- `file` is an id in the bundle;
- `1 <= line_start <= line_end <= line count of that file`;
- `line_end - line_start <= 40` (a citation must point somewhere specific);
- the quote, after trimming, has at least 8 characters;
- the whitespace-normalized quote (runs of whitespace collapsed to one space,
  trimmed) is a substring of the whitespace-normalized text of the cited lines
  joined with `\n`. Comparison is exact otherwise: no case folding, no fuzzy
  match. If Savant copied the leading `<n>\t` line-number prefix into a quote, it
  is stripped from each line of the quote first, and the report says so.

Item rules, applied to each item on its own:

- `VERIFIED` or `CONTRADICTED` needs **at least one** evidence citation.
- **Every** evidence citation must match **and** point into an `evidence` file.
- The `source` citation must be present, match, and point into a `claims` file.
- Any failure downgrades the item to `NOT_RUN`, sets `downgraded: true`, and
  lists every reason. The original verdict is kept for transparency.
- `NOT_RUN` stays `NOT_RUN`. Its citations are still checked and reported.
- An unknown verdict string becomes `NOT_RUN` (downgraded).
- Duplicate item ids are kept and flagged in run notes.

## Source currency

A citation can match a file exactly and still be stale. Each `SourceFile` has
a `currency`: `current`, `superseded` or `unknown`. `bundle.json` files saved
before this field existed load as `unknown`, so old replays don't change.

- **Detection** (`bundle::detect_currency`) reads only the first 40 lines,
  case-insensitively, and only marker-shaped lines: a `status` key line
  (`Status: X`, `**Status:** X`, front matter, a `| Status | X |` table row), a
  bracket tag (`[SUPERSEDED`, `[STALE`, ...), a blockquote notice
  (`> Superseded by ...`), or a `superseded_by:` / `deprecated:` key with a
  value. Superseded words: superseded, deprecated, retired, obsolete, stale.
  Current words: accepted, current, active. Any superseded marker wins.
  Indented lines, `#[deprecated]`, `x[stale]` and `Status::Deprecated` are not
  markers, so source code and body prose stay `unknown`.
- **Overrides**: `--superseded SUBSTR` and `--current SUBSTR` beat detection.
  If both match one path, superseded wins. They are recorded in
  `bundle.currency_overrides` and in the response `meta`.
- **Prompt**: every file header carries `status=...`, and the rules say a
  superseded file can't be the only support for a claim about the present.
- **Verify**: after the citation rules, an item still VERIFIED whose passing
  evidence citations *all* point into superseded files becomes `NOT_RUN`
  (`downgraded: true`, `rests_on_superseded: true`) with the reason
  `rests only on superseded sources: F3, F9`. If only some are superseded, it
  stays VERIFIED and lists them in `superseded_sources`. CONTRADICTED is never
  downgraded for this, though its superseded sources are listed too. `unknown`
  never downgrades. `totals.superseded_only` counts these downgrades, which are
  also counted in `downgraded`.

## Citation coverage

`report.coverage` has one entry per role (evidence first): `files_sent`,
`files_cited`, and every uncited file's id and path, with no cap. A file is
cited if any final item names it in a source or evidence citation, whether or
not that citation passed. Repair rounds recompute it from the merged items.
Text and Markdown print `Coverage: N of M evidence files cited` and list
uncited files up to 20 (text) or 100 (Markdown), then say how many more were
left out and that `report.json` has them all.

## Honest outcomes

- Totals: verified, contradicted, not_run, downgraded, repaired, superseded_only.
- Run status is `COMPLETE` only if the reply parsed, `finish_reason` was `stop`,
  and no input was truncated. Otherwise `INCOMPLETE`, with the reasons.
- CLI exit codes: `0` every item VERIFIED and run COMPLETE; `1` at least one
  CONTRADICTED or NOT_RUN item; `2` run INCOMPLETE, refused, or error.
  NOT RUN is never a pass.

## Sanitizing outside text

Everything that came from outside (file paths, quotes, Savant's subjects and
explanations, coverage notes) passes through one `sanitize` function before
display:

- C0 and C1 control characters except `\n` and `\t` become `\u{XX}` escapes
  (this kills ANSI escape sequences, since ESC is escaped);
- bidirectional controls (U+061C, U+200E, U+200F, U+202A to U+202E, U+2066 to
  U+2069), zero-width characters (U+200B to U+200D, U+2060, U+FEFF), Unicode tag
  characters (U+E0000 to U+E007F) and variation selectors (U+FE00 to U+FE0F)
  become visible `\u{XXXX}` escapes;
- in single-line contexts, `\n` and `\t` are escaped too;
- display length is capped (quotes 400 chars) with an explicit `…[+N chars]`.

In Markdown output, quotes sit in fenced blocks whose fence is longer than any
backtick run inside the text.

## Surfaces

- **Terminal CLI** (`savant-verify`): native Rust binary.
- **VS Code extension**: plain JavaScript using the core compiled to
  WebAssembly (`wasm-pack --target nodejs`); no native binary needed.
- **Browser** (`web/`): a static page using the same WebAssembly core
  (`--target web`). The visitor pastes their own SubQ key; the page calls
  `api.subq.ai` directly (its CORS policy allows it) and never stores or sends
  the key anywhere else.

The same `savant-verify-core` crate does bundling, prompting, parsing,
verification, sanitizing and rendering on all three, so the trust rules exist
exactly once.

## Replays

`--save-run DIR` writes `bundle.json` (all inputs + nonce) and `response.json`
(Savant's raw reply). `savant-verify replay DIR` re-runs parse, verification and
report with no API call, so anyone can re-check a published result without a
key. The demo results in `demo/` are committed this way.

## Repair loop: letting NOT RUN teach the model

Strict citation checks turn some right answers into NOT RUN. At 750k+ tokens,
Savant sometimes quotes a claim word for word but cites the wrong line. The
check never loosens for that. Instead, each NOT RUN becomes feedback:

1. After round 1, every item whose final verdict is NOT_RUN is **teachable**.
   *Downgraded* items (Savant said VERIFIED or CONTRADICTED but a citation
   failed) get every failure reason, including the relocation hint.
   *Unsettled* items (Savant said NOT_RUN itself) are asked to look again.
2. A **repair turn** continues the same conversation: round-1 messages, then
   Savant's exact round-1 reply, then a feedback message. `prompt_cache_key`
   is the bundle nonce, so the multi-million-token prefix can be served from
   SubQ's cache.
3. For each item Savant must re-cite, change the verdict, or keep NOT_RUN and
   name the `missing_evidence` that would settle it ("CI log for commit
   9c41e7a2"). That line is shown to the person too: NOT RUN teaches the
   human what to fetch, not just the model.
4. The reply goes through **the same `verify`**. Then it's merged: a repaired
   item replaces the earlier one and keeps it in `history`. Unrequested ids are
   ignored. A repair that changes an item's source quote is ignored, since a
   repair may fix *where*, never *what* (review fix R6).
5. A failed, cut-off or unparseable repair never changes round-1 results, and
   never turns an INCOMPLETE run into a COMPLETE one.

Default: 1 repair round (`--repair-rounds`, 0 to 3). Saved runs keep each
round as `repair-<n>.json`, and `replay` re-applies them with no network.
