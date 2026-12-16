# Savant exchange 014: 014-judge-first-web

- When (UTC): 2026-12-16T20:48:10+00:00
- Model: subq-savant-1.4
- HTTP: 200
- Seconds: 1066.3
- finish_reason: stop
- Usage: `{"prompt_tokens": 47113, "completion_tokens": 76020, "total_tokens": 123133, "prompt_tokens_details": {"cached_tokens": 0}, "completion_tokens_details": {"reasoning_tokens": 42922}}`
- Timing: `{"first_reasoning_s": 724.48, "first_content_s": 724.48, "total_s": 1066.3}`
- Files written from reply: web/index.html, web/app.js, web/style.css, tools/stage-web.sh

## Prompt

Make the browser app's first minute impress a contest judge who opens it with **no SubQ key**. The page (`web/index.html`, `web/app.js`, `web/style.css`), the staging script (`tools/stage-web.sh`), the Pages workflow, the citation-check source (`crates/core/src/verify.rs`) and one committed report (`demo/story/report.json`) are attached.

Hold this to a high bar for UX, UI and security. A judge will open the live site at https://wardeo.github.io/savant-verify/ on a laptop or a phone, give it about a minute, and decide. Everything they see must be correct, readable and calm; nothing may be faked, hard-coded twice, or unsafe.

## What a judge sees today (the problems)

- G1. The first screen is an empty form: mode, file pickers and an API key field. The no-key demo is section 7, at the very bottom, in a `<select>` whose labels hard-code token counts. Nothing up top shows what the tool does or found, and there is no link to the GitHub repo.
- G2. A report opens with one line of text ("2 verified · 4 contradicted · 3 not run · …"). No visual summary, no sentence that says what the result means.
- G3. Each citation shows Savant's quote as a block of text, but not the cited lines from the file, so the reader cannot see the quote sitting in its real context.
- G4. In transcript, drift and story reports, an item's history is printed as plain text right under the verdict, e.g. a CONTRADICTED card reads "History: round 1: Savant said CONTRADICTED; citation failed: …; the verdict still stands as NOT RUN". That reads as a contradiction of the verdict above it. Absence mode already folds history into a collapsed `<details>` "History (2 rounds)".
- G5. The browser asks for `/favicon.ico` and gets a 404 in the console.
- G6. `tools/stage-web.sh` uses `mapfile` and expands possibly-empty arrays under `set -u`, so it needs bash 4.4+ and fails on macOS's stock bash 3.2.

## What to build

### G1. A judge-first landing

Page order, top to bottom:

1. **Header**: the title, the tagline, then a three-step "how it works" line, as an ordered list that reads as one row on desktop and stacks on a phone: **1. Savant reads everything** (the whole record in one request), **2. Code checks every quote** (each cited quote must really sit at the cited lines), **3. NOT RUN never passes** (anything unproven is reported, never counted as a pass). Then a plain link "Source code on GitHub" to `https://github.com/Wardeo/savant-verify` (no `target="_blank"` needed; if you use it, add `rel="noopener noreferrer"`). Keep the WebAssembly version line.
2. **"See it work, no key needed"**: five demo cards in a responsive grid (one column at 375 px, two or three on desktop), in this order: transcript, story, drift, drift-max, absence. Each card is one real `<button type="button">` (the whole card is the button; no nested interactive elements) holding:
   - the demo's name and a one-line plain description of what was audited against what (static text, but **no numbers in it**: the numbers come from data, see below);
   - the **headline result**, e.g. `2 verified · 4 contradicted · 3 not run` for audit modes, `1 proven absent · 1 found · 1 contested · 1 not run` for absence;
   - the **prompt-token count**, e.g. `869,200 prompt tokens`, formatted with `toLocaleString("en-US")`.
   The numbers are **never written into the HTML or JS**. They are read at page load from the committed files the staging script puts next to each demo: the headline from `demo/<mode>/report.json` → `totals` (audit: `verified`, `contradicted`, `not_run`; absence: `proven_absent`, `found`, `contested`, `not_run`), and the prompt tokens from `demo/<mode>/response.json` → `usage.prompt_tokens` (round 1, the size of what Savant read). Fetch all ten files in parallel when the page loads; until they arrive the card shows a neutral "loading…" placeholder, and if one fails the card says "numbers unavailable" and still works. Validate what you read (finite non-negative integers only; anything else counts as unavailable) and paint it with `textContent`.
   - Clicking a card loads that demo exactly as `loadDemo()` does today (same files, same order, same `replay_run` / `absence_replay_run` calls). While it loads, the card has `aria-busy="true"` and the other cards stay usable; a second click on the same card while it is loading does nothing. If the WebAssembly core is not ready yet, the click waits for it; if the core failed to load, say so in the status line.
   - When the replay finishes, bring the report into view: scroll the report section's heading into view (`behavior: "smooth"` unless `prefers-reduced-motion: reduce`, then `"auto"`), and move keyboard focus to that heading (`tabindex="-1"`). Mark the loaded card as current (`aria-pressed="true"` on it, `false` on the others) with a visible style that does not rely on color alone.
   - **Cross-check**: after the replay, compare the replay's totals with the committed `report.json` totals for the fields above. If any differ, show a visible warning above the report (`role="alert"`) naming both sets of numbers and saying to re-stage the site with `tools/stage-web.sh`. They are expected to match; this guards against a stale or partial deploy showing numbers the repo does not stand behind.
   - Remove the old `<select id="demo">` section and the hard-coded token counts in its labels. Keep the `DEMO_BASE` map.
   - A status line under the cards (`role="status"`, `aria-live="polite"`) says what is happening: "Loading the drift-max demo…", then "Demo "drift-max" replayed. No API call was made." Errors go here too, in plain English with what to do next.
3. **Report** section (moved up, right after the cards, so a card click lands next to it). Heading "Report" with `tabindex="-1"` and an id the code focuses. Before anything is loaded it shows a short hint: "Pick a demo above, or run your own audit below."
4. **"Audit your own files"** with a short intro saying it needs a SubQ API key and that the key stays in this page's memory. Below it, the existing mode, files, key, budget and run panels, in their current order, numbered 1–5. The key field must **not** have `autofocus` and nothing may focus it on load (it may still be focused when the user presses Run without a key, as today). After a live run finishes, bring the report into view the same way as a demo.
5. Footer as today.

### G2. A summary at the top of every report

Above the existing summary text, show **count tiles**, one per verdict, each a box with a large number and a text label (never color alone):
- audit modes: VERIFIED, CONTRADICTED, NOT RUN, then two smaller secondary tiles DOWNGRADED and REPAIRED;
- absence: PROVEN ABSENT, FOUND, CONTESTED, NOT RUN (from the raw report's `totals`), then REPAIRED as a secondary tile.

Use a `<ul>` of tiles (a list of counts is a list) with an `aria-label` like "Verdict counts". Then **one plain-English sentence** that says what the result means, built from the numbers, with correct singular/plural, for example:
- audit: "Savant judged 9 claims. Code confirmed the quotes behind 6 verdicts: 2 claims hold up and 4 are false. 3 could not be settled from the evidence and are NOT RUN, so this run does not pass (exit code 1)." When everything is VERIFIED and the run is complete: "All 5 claims hold up, and every quote behind them checked out (exit code 0)."
- absence: "Of 4 negative claims, 1 is proven absent: every place its terms occur was read and explained. 1 was found false, 1 is contested, and 1 could not be settled (NOT RUN), so this run does not pass."
- an INCOMPLETE run says so first: "This run is INCOMPLETE, so nothing in it can pass (exit code 2)." and keeps the existing INCOMPLETE banner.
Keep the existing counts line, run status and exit-code lines below the sentence (they are the precise record). Take the exit code from the core's `exit_code()` for audit reports; for absence, derive "does not pass" from the totals and `complete` only (do not invent an exit code the core did not give).

### G3. Show the cited lines, with the quoted words marked

For every **Source** and **Evidence** citation in transcript, drift and story reports, under the existing head line (`path:start-end`), show the cited lines **from the input file itself**, with line numbers, and mark the quoted words inside them with `<mark>`. Keep Savant's quote block only when the quote could not be found in those lines (then label it "Savant's quote (not found in these lines):"), so a failed citation still shows what Savant claimed.

- The file text: for a demo, keep the parsed `bundle.json`'s `files` (`{id, path, text, …}`) for the current report; for a live run the page already has `prepared.bundle.files`. Hold them in one place (e.g. `state.files`, a `Map` from id to file) and reset it whenever a new report is shown. Split a file into lines once per report and cache it; the largest bundle is 6.9 MB, so never re-split per citation.
- Show at most 41 lines per citation (the core refuses longer ranges); if `line_start`/`line_end` are not sane integers inside the file, show no lines and rely on the core's reasons. Lines are 1-based; `\r\n` and `\n` both end a line, as in the core.
- Matching uses **the same rule as the citation check** in `verify.rs` (`normalize_whitespace`, `contains_on_token_boundary`, and the line-number-prefix strip `strip_line_number_prefixes` when the check reports `stripped_line_numbers`): runs of whitespace (Rust's `char::is_whitespace`; check your JS class against it, including U+0085) collapse to one space, leading/trailing whitespace is dropped, matching is case-sensitive, and the match must start and end on a token boundary (if the quote's first character is alphanumeric, the character before the match must not be; same for the last character and the one after; alphanumeric as Rust's `char::is_alphanumeric`, i.e. `/[\p{L}\p{N}]/u` is close; say in your note if it differs). Find the **first** boundary-respecting occurrence of the normalized quote in the normalized text of the cited lines joined with `\n`, then map it back to raw character ranges, which may span several lines and skip the whitespace between them. Write this as a small pure function (`markRanges(rawText, quote)` → array of `[start, end)` ranges over `rawText`, or `[]` when not found) with a comment pointing at `verify.rs`, and keep the core as the only judge: the marks are presentation, and they never change a verdict, a count or a check result. If the check says OK but the page cannot find the quote, show the lines unmarked plus a muted note "(could not mark the quote here; the core's check passed)" rather than guessing.
- **Build the block with DOM nodes only**: a `<pre class="cited-lines">` holding, per line, a line-number `<span>` (`aria-hidden="true"`, not selectable via `user-select: none`) and the line's text as text nodes and `<mark>` elements created with `document.createElement` and `textContent`. Never `innerHTML`, `insertAdjacentHTML`, `outerHTML` or `document.write` with outside text, anywhere. Each displayed piece of outside text still goes through `visible(text, cap, false)`; to keep marks aligned, split the raw line into its unmarked/marked segments **first**, then pass each segment through `visible()` separately. Cap each displayed line at 400 characters.
- Give the `<mark>` a high-contrast style in light and dark mode (text and background at least 4.5:1) plus an underline or outline so it survives forced-colors / Windows High Contrast (for example `@media (forced-colors: active)` using the `Mark`/`MarkText` system colors).
- Absence mode is out of scope for G3: leave its quote blocks as they are.

### G4. Fold per-round history in audit reports

In `renderItem()`, replace the plain `<p class="history">History: …</p>` with the absence-mode pattern: a collapsed `<details class="item-history">` whose `<summary>` reads `History (N rounds)` (correct singular), and a list with one `<li>` per round from `historyLine(entry)`. Put it **after** the explanation, at the bottom of the card, and add a one-line muted note inside it: "Earlier rounds. The verdict at the top of this card is the final one." This changes only how the page shows history: the report JSON, the Markdown report and every string the Rust core produces stay byte-identical.

### G5. Favicon

Add `<link rel="icon" href="data:image/svg+xml,…">` to `web/index.html`: a small, simple SVG (for example a check mark in a rounded square in the accent color), URL-encoded so it is valid inside the attribute, using presentation attributes only (no `style` attribute, no script, no external reference). The CSP already allows `img-src 'self' data:`.

### G6. `tools/stage-web.sh` on bash 3.2

Keep every behavior and message of the current script, and make it run on macOS's bash 3.2.57 as well as bash 5:
- no `mapfile`/`readarray`, no `declare -A`, no `${var,,}`, no `&>>`, no negative array indices;
- under `set -u`, never expand an empty array as `"${arr[@]}"` (bash < 4.4 treats that as unbound): use `${arr[@]+"${arr[@]}"}` or a count check;
- sort the repair names numerically with `sort` (POSIX options only: `sort -t- -k2,2n` works on GNU, BSD and BusyBox) read back with a `while IFS= read -r` loop;
- in addition to `bundle.json`, `response.json` and the repair files, copy `demo/<mode>/report.json` (one level up from `run/`) to `dir/demo/<mode>/report.json`; a missing one is an error naming the file, checked before anything is touched, like the others; remove a stale staged `report.json` before copying.
Everything else stays: refuses names that are not `repair-<digits>.json`, have a leading zero, or name a round below 2 (nothing staged for that mode, non-zero exit); sorts round 9 before 10; writes `[]` when there are no repairs; removes stale `repair-*.json` and `repairs.json`; copies `web/` first when `dir` is not `web`; prints one line per mode. Quote every variable. Bash and coreutils only.

`.github/workflows/pages.yml` needs no change (it already runs `tools/stage-web.sh web`); return it only if you must change it.

## Quality bar

- **Layout**: desktop (1440 px) and phone (375 px) both look deliberate. At 375 px there is no horizontal page scroll: long paths, quotes and cited lines wrap (`overflow-wrap: anywhere`; the cited-lines `<pre>` may scroll horizontally inside itself but must not widen the page). Tap targets at least 44 × 44 px. Use the existing CSS variables and type scale; add new variables for tile colors rather than literals scattered through the file. No web fonts, no images other than the inline favicon.
- **Keyboard**: the focus order follows the visual order (header link → five cards → report → audit form). Every interactive element has a visible focus ring (`:focus-visible`, at least 2 px, at least 3:1 against its background, in light and dark). Nothing is reachable only by mouse. No positive `tabindex`.
- **Contrast**: all text at least 4.5:1 (large numbers in tiles at least 3:1), in both the light and dark palettes; verdict colors on tile backgrounds included. Check your chosen colors against the existing palette and say in a short note which pairs you checked.
- **Screen readers**: one `<h1>`; headings in order; each card's accessible name reads naturally ("Transcript demo: 2 verified, 4 contradicted, 3 not run, 869,200 prompt tokens": use the visible text, or an `aria-label` built from the same data); status messages through the one `aria-live` status near the cards and the existing `#progress` for live runs; `role="alert"` only for the INCOMPLETE banner and the cross-check warning.
- **Motion**: honor `prefers-reduced-motion`. No animation is needed at all.

## Security rules (unchanged, and they apply to all new code)

- The Content-Security-Policy `<meta>` stays exactly as it is. No inline `<script>`, no inline event handlers, no `style` attributes in markup and no `element.setAttribute("style", …)` (CSP `style-src 'self'` forbids them); use classes.
- No new network origins: the page fetches only same-origin files and `https://api.subq.ai`. No new outside scripts, fonts, images or dependencies. `app.js` stays plain modern JavaScript with no build step.
- Every outside string (report fields, bundle text, file names, numbers read from JSON) reaches the page through `textContent` after `visible()`, or as a number you validated. No `innerHTML` and friends anywhere in the file.
- Nothing about the API key changes: kept in memory only, sent only in the Authorization header to the one endpoint.
- Change nothing under `crates/`, `demo/` or `vscode/`. The five recorded demos must replay exactly as before.

Return complete files for `web/index.html`, `web/app.js`, `web/style.css` and `tools/stage-web.sh` (and `.github/workflows/pages.yml` only if you changed it). After the file blocks, add a short note listing the color pairs you checked and any choice a reviewer should look at.


Context files sent: web/index.html, web/app.js, web/style.css, tools/stage-web.sh, .github/workflows/pages.yml, crates/core/src/verify.rs, demo/story/report.json

## Reply

=== FILE: web/index.html ===
<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <meta
      http-equiv="Content-Security-Policy"
      content="default-src 'self'; connect-src 'self' https://api.subq.ai; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' data:"
    />
    <meta
      name="description"
      content="Audit claims against evidence with Savant, then let deterministic code check every citation."
    />
    <title>Savant Verify</title>
    <link
      rel="icon"
      href="data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20viewBox='0%200%2032%2032'%3E%3Crect%20width='32'%20height='32'%20rx='7'%20fill='%230b5cad'/%3E%3Cpath%20d='M8%2017l5%205%2011-12'%20fill='none'%20stroke='%23ffffff'%20stroke-width='4'%20stroke-linecap='round'%20stroke-linejoin='round'/%3E%3C/svg%3E"
    />
    <link rel="stylesheet" href="./style.css" />
  </head>
  <body>
    <header class="site-header">
      <h1>Savant Verify</h1>
      <p class="tagline">
        Trust, but verify. Savant audits your claims, then deterministic code checks every
        citation against the input.
      </p>

      <ol class="how-it-works" aria-label="How it works">
        <li>
          <span class="step-title">Savant reads everything</span>
          <span class="step-desc">The whole record in one request.</span>
        </li>
        <li>
          <span class="step-title">Code checks every quote</span>
          <span class="step-desc">Each cited quote must really sit at the cited lines.</span>
        </li>
        <li>
          <span class="step-title">NOT RUN never passes</span>
          <span class="step-desc">Anything unproven is reported, never counted as a pass.</span>
        </li>
      </ol>

      <p class="source-link">
        <a href="https://github.com/Wardeo/savant-verify">Source code on GitHub</a>
      </p>
      <p class="version">WebAssembly core <span id="version">…</span></p>
    </header>

    <main>
      <section class="panel demos" aria-labelledby="demos-heading">
        <h2 id="demos-heading">See it work, no key needed</h2>
        <p class="help">
          Replays committed bundles, responses and repair rounds through the same verifier,
          with no API call.
        </p>

        <ul class="demo-grid">
          <li>
            <button type="button" class="demo-card" data-demo="transcript" aria-pressed="false">
              <span class="demo-name">Transcript demo</span>
              <span class="demo-desc">An agent session audited against git, PR and CI records.</span>
              <span class="demo-headline" data-role="headline">loading…</span>
              <span class="demo-tokens" data-role="tokens">loading…</span>
              <span class="demo-current" aria-hidden="true">Current demo</span>
            </button>
          </li>
          <li>
            <button type="button" class="demo-card" data-demo="story" aria-pressed="false">
              <span class="demo-name">Story demo</span>
              <span class="demo-desc">
                A Definition of Done audited against PR, review, CI and benchmark records.
              </span>
              <span class="demo-headline" data-role="headline">loading…</span>
              <span class="demo-tokens" data-role="tokens">loading…</span>
              <span class="demo-current" aria-hidden="true">Current demo</span>
            </button>
          </li>
          <li>
            <button type="button" class="demo-card" data-demo="drift" aria-pressed="false">
              <span class="demo-name">Drift demo</span>
              <span class="demo-desc">ripgrep's docs audited against its code.</span>
              <span class="demo-headline" data-role="headline">loading…</span>
              <span class="demo-tokens" data-role="tokens">loading…</span>
              <span class="demo-current" aria-hidden="true">Current demo</span>
            </button>
          </li>
          <li>
            <button type="button" class="demo-card" data-demo="drift-max" aria-pressed="false">
              <span class="demo-name">Drift-max demo</span>
              <span class="demo-desc">
                ripgrep's docs audited against its code and its regex engine.
              </span>
              <span class="demo-headline" data-role="headline">loading…</span>
              <span class="demo-tokens" data-role="tokens">loading…</span>
              <span class="demo-current" aria-hidden="true">Current demo</span>
            </button>
          </li>
          <li>
            <button type="button" class="demo-card" data-demo="absence" aria-pressed="false">
              <span class="demo-name">Absence demo</span>
              <span class="demo-desc">
                Negative claims about a release proved against the whole record.
              </span>
              <span class="demo-headline" data-role="headline">loading…</span>
              <span class="demo-tokens" data-role="tokens">loading…</span>
              <span class="demo-current" aria-hidden="true">Current demo</span>
            </button>
          </li>
        </ul>

        <p id="demo-status" class="progress" role="status" aria-live="polite"></p>
      </section>

      <section class="panel report-panel" aria-labelledby="report-heading">
        <h2 id="report-heading" tabindex="-1">Report</h2>
        <div id="report-warning" class="report-warning" hidden></div>
        <div id="report-summary">
          <p class="hint">Pick a demo above, or run your own audit below.</p>
        </div>
        <div id="report-groups"></div>
        <div id="report-notes"></div>
        <div class="buttons">
          <button id="download-md" type="button" disabled>Download report (.md)</button>
          <button id="download-json" type="button" disabled>Download report (.json)</button>
        </div>
        <details id="markdown-details" hidden>
          <summary>Markdown report (sanitized by the core)</summary>
          <pre id="markdown-output"></pre>
        </details>
      </section>

      <section class="audit-intro" aria-labelledby="audit-heading">
        <h2 id="audit-heading">Audit your own files</h2>
        <p class="help">
          This needs a SubQ API key. The key stays in this page's memory and is never stored
          or logged.
        </p>
      </section>

      <section class="panel" aria-labelledby="mode-heading">
        <h2 id="mode-heading">1. Pick a mode</h2>
        <div class="field">
          <label for="mode">Audit mode</label>
          <select id="mode">
            <option value="transcript">transcript</option>
            <option value="drift">drift</option>
            <option value="story">story</option>
            <option value="absence">absence</option>
          </select>
        </div>
        <p id="mode-help" class="help" aria-live="polite"></p>
      </section>

      <section class="panel" aria-labelledby="files-heading">
        <h2 id="files-heading">2. Add files</h2>

        <fieldset class="file-group">
          <legend>Claims files</legend>
          <p id="claims-help" class="help">
            The things to audit: the agent transcript, design docs and ADRs, or the Definition
            of Done and agents' status notes.
          </p>
          <div class="field">
            <label for="claims-files">Choose claims files</label>
            <input id="claims-files" type="file" multiple />
          </div>
          <div class="field">
            <label for="claims-folder">…or choose a claims folder</label>
            <input id="claims-folder" type="file" multiple webkitdirectory />
          </div>
          <p class="file-count" id="claims-count">No claims files loaded.</p>
          <ul id="claims-skipped" class="skip-list" aria-live="polite"></ul>

          <div id="absence-claims-panel" class="absence-claims" hidden>
            <p class="help">
              Absence claims are Markdown: a heading per claim, then a <code>terms:</code> line.
              Terms are literal text, separated by <code>|</code>.
            </p>
            <pre class="example">## A1 No document still calls ADR-0022 proposed
terms: ADR-0022 | Neo4j pivot

## A2 Nothing binds the daemon to 0.0.0.0 in production
terms: 0.0.0.0 | bind address | listen address</pre>
            <div class="field">
              <label for="claims-text">…or paste claims text (used as <code>claims.md</code>)</label>
              <textarea id="claims-text" rows="6" spellcheck="false"></textarea>
            </div>
            <p class="help">
              Absence mode accepts exactly one claims file. If you paste text and also load a
              claims file, remove one.
            </p>
          </div>
        </fieldset>

        <fieldset class="file-group">
          <legend>Evidence files</legend>
          <p class="help">
            What can prove or disprove the claims: git log, PR records, CI logs, or the
            repository's source code.
          </p>
          <div class="field">
            <label for="evidence-files">Choose evidence files</label>
            <input id="evidence-files" type="file" multiple />
          </div>
          <div class="field">
            <label for="evidence-folder">…or choose an evidence folder</label>
            <input id="evidence-folder" type="file" multiple webkitdirectory />
          </div>
          <p class="file-count" id="evidence-count">No evidence files loaded.</p>
          <ul id="evidence-skipped" class="skip-list" aria-live="polite"></ul>
        </fieldset>

        <p class="help">
          Files larger than 4 MiB, or containing a NUL byte, are skipped and listed above.
        </p>
      </section>

      <section class="panel" aria-labelledby="key-heading">
        <h2 id="key-heading">3. SubQ API key</h2>
        <div class="field">
          <label for="api-key">API key</label>
          <input
            id="api-key"
            type="password"
            autocomplete="off"
            spellcheck="false"
            aria-describedby="key-note"
          />
        </div>
        <p id="key-note" class="help">
          The key is kept in this page's memory only. It is never stored, never logged, and is
          sent only to <code>https://api.subq.ai/v1/chat/completions</code> in the
          Authorization header.
        </p>
      </section>

      <section class="panel" aria-labelledby="budget-heading">
        <h2 id="budget-heading">4. Check the budget</h2>
        <p id="estimate" class="estimate" aria-live="polite">Load files to see the token estimate.</p>
        <p class="help">
          Input budget: <span id="budget-max">3,600,000</span> tokens. The estimate is
          deliberately pessimistic: <code>ceil(chars / 2)</code>.
        </p>
        <div class="field checkbox">
          <input id="allow-truncate" type="checkbox" />
          <label for="allow-truncate">
            Allow truncation of the largest evidence files if over budget (every cut is
            recorded in the report)
          </label>
        </div>
        <div id="absence-preview" class="absence-preview" aria-live="polite" hidden></div>
      </section>

      <section class="panel" aria-labelledby="run-heading">
        <h2 id="run-heading">5. Run</h2>
        <div id="absence-run-options" class="field" hidden>
          <label for="max-occurrences">Max occurrences per claim</label>
          <input id="max-occurrences" type="number" min="1" step="1" value="300" />
          <p class="help">
            A claim whose terms occur on more lines than this is NOT RUN. Use narrower terms,
            or raise this cap.
          </p>
        </div>
        <div class="field">
          <label for="repair-rounds">Repair rounds</label>
          <input id="repair-rounds" type="number" min="0" max="3" step="1" value="1" />
          <p class="help">
            NOT RUN items go back to Savant with the reasons; answers are re-checked by the
            same rules.
          </p>
        </div>
        <div class="buttons">
          <button id="run" type="button">Audit with Savant</button>
          <button id="cancel" type="button" disabled>Cancel</button>
        </div>
        <p id="run-reason" class="run-reason" role="status"></p>
        <p id="progress" class="progress" aria-live="polite" role="status"></p>
      </section>
    </main>

    <footer>
      <p>
        No telemetry. No remote scripts. The trust rules live in
        <code>savant-verify-core</code>, compiled to WebAssembly.
      </p>
    </footer>

    <script type="module" src="./app.js"></script>
  </body>
</html>
=== END FILE ===

=== FILE: web/app.js ===
// Browser front end for savant-verify.
//
// Every trust decision lives in the WebAssembly core: bundling, budgeting,
// prompting, parsing, citation checks, sanitizing and rendering. This file only
// moves bytes, talks to the SubQ API, and paints the DOM with textContent.

import init, {
  prepare,
  finish,
  replay_run,
  repair_request,
  merge_repair,
  render_markdown,
  exit_code,
  version,
  absence_prepare,
  absence_finish,
  absence_repair_messages,
  absence_merge_round,
  absence_replay_run,
  absence_render_markdown,
  absence_view,
} from "./pkg/savant_verify_web.js";

const API_URL = "https://api.subq.ai/v1/chat/completions";
const MODEL = "subq-savant-1.4";
const MAX_INPUT_TOKENS = 3_600_000;
const MAX_ITEMS = 60;
const MAX_FILE_BYTES = 4 * 1024 * 1024;
const DEFAULT_MAX_OCCURRENCES = 300;

// Lists are capped so a hostile or huge report never freezes the tab. Every
// cap says how many were left out; the JSON download has them all.
const QUOTE_CAP = 50;
const UNRELATED_CAP = 100;
const UNACCOUNTED_CAP = 50;
const REASON_CAP = 100;

// A cited range may cover at most 41 lines, and one displayed line is capped.
const MAX_CITED_LINES = 41;
const MAX_CITED_LINE_CHARS = 400;

const DEMO_ORDER = ["transcript", "story", "drift", "drift-max", "absence"];
const AUDIT_TOTAL_FIELDS = [
  ["verified", "verified"],
  ["contradicted", "contradicted"],
  ["not_run", "not run"],
];
const ABSENCE_TOTAL_FIELDS = [
  ["proven_absent", "proven absent"],
  ["found", "found"],
  ["contested", "contested"],
  ["not_run", "not run"],
];

const MODE_HELP = {
  transcript: "Claims: the agent session transcript. Evidence: git log, PR records, CI logs.",
  drift: "Claims: design docs, ADRs, README. Evidence: the repository's source code.",
  story:
    "Claims: Definition of Done rungs and agents' status notes. Evidence: PR diffs, review comments, CI logs.",
  absence:
    "Claims: one claims file (or pasted claims text). Evidence: the whole record to prove the claims absent from.",
};

const GENERIC_CLAIMS_HELP =
  "The things to audit: the agent transcript, design docs and ADRs, or the Definition of Done and agents' status notes.";

const ABSENCE_CLAIMS_HELP =
  "One claims file (or pasted claims text): the negative claims to prove, each with the terms that would appear if it were false.";

const DEMO_BASE = {
  transcript: "./demo/transcript",
  story: "./demo/story",
  drift: "./demo/drift",
  "drift-max": "./demo/drift-max",
  absence: "./demo/absence",
};

const $ = (id) => document.getElementById(id);

const ui = {
  version: $("version"),
  mode: $("mode"),
  modeHelp: $("mode-help"),
  claimsHelp: $("claims-help"),
  claimsFiles: $("claims-files"),
  claimsFolder: $("claims-folder"),
  claimsText: $("claims-text"),
  absenceClaimsPanel: $("absence-claims-panel"),
  evidenceFiles: $("evidence-files"),
  evidenceFolder: $("evidence-folder"),
  claimsCount: $("claims-count"),
  evidenceCount: $("evidence-count"),
  claimsSkipped: $("claims-skipped"),
  evidenceSkipped: $("evidence-skipped"),
  apiKey: $("api-key"),
  estimate: $("estimate"),
  allowTruncate: $("allow-truncate"),
  absencePreview: $("absence-preview"),
  absenceRunOptions: $("absence-run-options"),
  maxOccurrences: $("max-occurrences"),
  repairRounds: $("repair-rounds"),
  run: $("run"),
  cancel: $("cancel"),
  runReason: $("run-reason"),
  progress: $("progress"),
  reportHeading: $("report-heading"),
  reportWarning: $("report-warning"),
  summary: $("report-summary"),
  groups: $("report-groups"),
  notes: $("report-notes"),
  downloadMd: $("download-md"),
  downloadJson: $("download-json"),
  markdownDetails: $("markdown-details"),
  markdownOutput: $("markdown-output"),
  demoStatus: $("demo-status"),
};

const state = {
  mode: "transcript",
  claims: [],
  evidence: [],
  apiKey: "",
  nonce: "",
  report: null,
  reportJson: "",
  markdown: "",
  controller: null,
  running: false,
  claimsBlocked: false,
  // [{id, path, text}] from the bundle of the current run or demo.
  files: new Map(),
  // id -> lines, split once per shown report.
  fileLines: new Map(),
};

const skippedLog = { claims: [], evidence: [] };
const demoCards = new Map();
const demoCommittedTotals = new Map();

let coreReady = false;
let corePromise = null;
let estimateTimer = null;
let demoRequest = 0;

// ---------------------------------------------------------------------------
// Second-layer display sanitizer.
//
// The core already sanitizes everything it renders. The Report JSON fields are
// raw, so every string painted from them goes through `visible`, which escapes
// the same character classes as docs/DESIGN.md (controls, bidi controls,
// zero-width characters, tag characters, variation selectors) and caps length.

function isBidi(code) {
  return (
    code === 0x061c ||
    code === 0x200e ||
    code === 0x200f ||
    (code >= 0x202a && code <= 0x202e) ||
    (code >= 0x2066 && code <= 0x2069)
  );
}

function isZeroWidth(code) {
  return (code >= 0x200b && code <= 0x200d) || code === 0x2060 || code === 0xfeff;
}

function visible(input, maxChars = 400, singleLine = true) {
  if (typeof input !== "string") return "";
  const pieces = [];
  for (const ch of input) {
    const code = ch.codePointAt(0);
    if (ch === "\n" || ch === "\t") {
      pieces.push(
        singleLine ? `\\u{${code.toString(16).toUpperCase().padStart(2, "0")}}` : ch
      );
      continue;
    }
    if (code <= 0x1f || (code >= 0x7f && code <= 0x9f)) {
      pieces.push(`\\u{${code.toString(16).toUpperCase().padStart(2, "0")}}`);
    } else if (
      isBidi(code) ||
      isZeroWidth(code) ||
      (code >= 0xe0000 && code <= 0xe007f) ||
      (code >= 0xfe00 && code <= 0xfe0f)
    ) {
      pieces.push(
        `\\u{${code.toString(16).toUpperCase().padStart(code <= 0xffff ? 4 : 1, "0")}}`
      );
    } else {
      pieces.push(ch);
    }
  }
  const total = pieces.reduce((sum, piece) => sum + Array.from(piece).length, 0);
  if (total <= maxChars) return pieces.join("");
  let kept = "";
  let keptChars = 0;
  for (const piece of pieces) {
    const length = Array.from(piece).length;
    if (keptChars + length > maxChars) break;
    kept += piece;
    keptChars += length;
  }
  return `${kept}…[+${total - keptChars} chars]`;
}

// Bound the work before `visible` walks a string: a model can return a
// multi-megabyte quote, and only its head is ever shown.
function head(input, maxCodeUnits) {
  if (typeof input !== "string") return "";
  if (input.length <= maxCodeUnits) return input;
  let cut = input.slice(0, maxCodeUnits);
  const last = cut.charCodeAt(cut.length - 1);
  if (last >= 0xd800 && last <= 0xdbff) cut = cut.slice(0, -1);
  return cut;
}

// ---------------------------------------------------------------------------
// Small helpers

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = text;
  return node;
}

function setProgress(message) {
  ui.progress.textContent = message;
}

function setDemoStatus(message) {
  ui.demoStatus.textContent = message;
}

function errorReason(error) {
  if (!error) return "unknown error";
  if (typeof error === "string") return error;
  return error.message || String(error);
}

function formatBytes(bytes) {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
  return `${bytes} B`;
}

function formatNumber(value) {
  return Number(value || 0).toLocaleString("en-US");
}

// "1 file", "2 files": no "file(s)" anywhere on the page.
function countOf(count, one, many) {
  const number = Number(count) || 0;
  return `${formatNumber(number)} ${number === 1 ? one : many}`;
}

function plural(count, one, many) {
  return count === 1 ? one : many;
}

function joinList(parts) {
  if (parts.length === 0) return "";
  if (parts.length === 1) return parts[0];
  if (parts.length === 2) return `${parts[0]} and ${parts[1]}`;
  return `${parts.slice(0, -1).join(", ")}, and ${parts[parts.length - 1]}`;
}

function safeLine(value) {
  const number = Number(value);
  return Number.isFinite(number) ? Math.trunc(number) : 0;
}

// A number read from committed JSON is shown only if it is a finite,
// non-negative integer.
function validCount(value) {
  if (typeof value !== "number") return null;
  return Number.isFinite(value) && Number.isInteger(value) && value >= 0 ? value : null;
}

function safeCount(value) {
  const number = validCount(value);
  return number === null ? 0 : number;
}

function verdictLabel(verdict) {
  return verdict === "NOT_RUN" ? "NOT RUN" : String(verdict || "NOT RUN");
}

function verdictClass(verdict) {
  return String(verdict || "not_run")
    .toLowerCase()
    .replace(/[^a-z_]/g, "");
}

function randomHex(bytes) {
  const buffer = new Uint8Array(bytes);
  crypto.getRandomValues(buffer);
  return Array.from(buffer, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

function ensureNonce() {
  if (!state.nonce) state.nonce = randomHex(6);
  return state.nonce;
}

function regenerateNonce() {
  state.nonce = randomHex(6);
}

function repairRoundsValue() {
  const number = Math.trunc(Number(ui.repairRounds.value));
  if (!Number.isFinite(number)) return 1;
  return Math.max(0, Math.min(3, number));
}

function maxOccurrencesValue() {
  const number = Math.trunc(Number(ui.maxOccurrences.value));
  if (!Number.isFinite(number) || number < 1) return DEFAULT_MAX_OCCURRENCES;
  return Math.min(number, 1_000_000);
}

function completionContent(completion) {
  const choice = completion && completion.choices && completion.choices[0];
  const message = choice && choice.message;
  return message && typeof message.content === "string" ? message.content : "";
}

function historyLine(entry) {
  const original = entry.original_verdict || "(missing)";
  let text = `round ${entry.round}: Savant said ${original}`;
  if (
    entry.final_verdict === "NOT_RUN" &&
    String(original).trim().toUpperCase() !== "NOT_RUN"
  ) {
    text += "; citation failed";
  }
  if (entry.final_verdict !== "NOT_RUN") text += `; final ${entry.final_verdict}`;
  if ((entry.downgrade_reasons || []).length > 0) {
    text += `: ${entry.downgrade_reasons.join("; ")}`;
  }
  return visible(text, 400);
}

// ---------------------------------------------------------------------------
// Files

async function readFiles(fileList) {
  const kept = [];
  const skipped = [];
  for (const file of Array.from(fileList)) {
    const path = file.webkitRelativePath || file.name;
    if (file.size > MAX_FILE_BYTES) {
      skipped.push({
        path,
        reason: `larger than 4 MiB (${formatBytes(file.size)})`,
        cause: "too-large",
      });
      continue;
    }
    let text;
    try {
      text = await file.text();
    } catch (error) {
      skipped.push({ path, reason: `could not be read (${error.message})`, cause: "unreadable" });
      continue;
    }
    if (text.includes("\u0000")) {
      skipped.push({ path, reason: "contains a NUL byte (looks binary)", cause: "nul-byte" });
      continue;
    }
    kept.push({ path, text });
  }
  return { kept, skipped };
}

async function importFiles(role, input) {
  if (!input.files || input.files.length === 0) return;
  const { kept, skipped } = await readFiles(input.files);
  const existing = new Set(state[role].map((file) => file.path));
  for (const file of kept) {
    if (existing.has(file.path)) continue;
    existing.add(file.path);
    state[role].push(file);
  }
  renderSkipped(role, skipped);
  renderFileCounts();
  regenerateNonce();
  refreshEstimate();
}

function renderSkipped(role, entries) {
  const log = skippedLog[role];
  for (const entry of entries) {
    if (log.some((old) => old.path === entry.path && old.reason === entry.reason)) continue;
    log.push(entry);
  }
  const list = role === "claims" ? ui.claimsSkipped : ui.evidenceSkipped;
  list.textContent = "";
  for (const entry of log) {
    list.append(el("li", null, `${visible(entry.path, 120)} - ${visible(entry.reason, 160)}`));
  }
}

function renderFileCounts() {
  ui.claimsCount.textContent =
    state.claims.length === 0
      ? "No claims files loaded."
      : `${countOf(state.claims.length, "claims file", "claims files")} loaded.`;
  ui.evidenceCount.textContent =
    state.evidence.length === 0
      ? "No evidence files loaded."
      : `${countOf(state.evidence.length, "evidence file", "evidence files")} loaded.`;
}

function inputsJson() {
  const claims = [...state.claims];
  if (state.mode === "absence") {
    const pasted = ui.claimsText.value;
    if (pasted.trim() !== "") claims.push({ path: "claims.md", text: pasted });
  }
  return JSON.stringify([
    ...claims.map((file) => ({ role: "claims", path: file.path, text: file.text })),
    ...state.evidence.map((file) => ({ role: "evidence", path: file.path, text: file.text })),
  ]);
}

// Files the page could not read. In absence mode they go into the bundle, so
// the run is INCOMPLETE exactly as in the CLI (review fix H1/R12).
function skippedJson() {
  return JSON.stringify(
    [...skippedLog.claims, ...skippedLog.evidence].map((entry) => ({
      path: entry.path,
      reason: entry.reason,
      cause: entry.cause || "unreadable",
    }))
  );
}

// ---------------------------------------------------------------------------
// Budget estimate and the live absence check

function refreshEstimate() {
  if (estimateTimer) clearTimeout(estimateTimer);
  estimateTimer = setTimeout(computeEstimate, 200);
}

function computeEstimate() {
  if (!coreReady) return;
  if (state.mode === "absence") {
    computeAbsencePreview();
    return;
  }
  if (state.claims.length === 0 && state.evidence.length === 0) {
    ui.estimate.textContent = "Load files to see the token estimate.";
    return;
  }
  try {
    const raw = prepare(
      state.mode,
      inputsJson(),
      ensureNonce(),
      MAX_INPUT_TOKENS,
      ui.allowTruncate.checked,
      MAX_ITEMS
    );
    const prepared = JSON.parse(raw);
    const cuts = (prepared.bundle.truncations || []).length;
    const suffix =
      cuts > 0
        ? ` ${countOf(cuts, "evidence file", "evidence files")} would be truncated.`
        : "";
    ui.estimate.textContent = `Estimated input: ${formatNumber(
      prepared.estimated_tokens
    )} tokens of ${formatNumber(MAX_INPUT_TOKENS)}.${suffix}`;
  } catch (error) {
    ui.estimate.textContent = `Cannot prepare this run: ${errorReason(error)}`;
  }
}

function computeAbsencePreview() {
  const box = ui.absencePreview;
  box.textContent = "";
  if (state.claims.length === 0 && ui.claimsText.value.trim() === "") {
    box.append(
      el(
        "p",
        "help",
        "Add one claims file or paste claims text to see the claims check. No API key is needed."
      )
    );
    setClaimsBlocked(false, "");
    return;
  }

  const maxOccurrences = maxOccurrencesValue();
  let prepared;
  let budgetError = "";
  try {
    prepared = JSON.parse(
      absence_prepare(
        inputsJson(),
        skippedJson(),
        ensureNonce(),
        MAX_INPUT_TOKENS,
        ui.allowTruncate.checked,
        maxOccurrences
      )
    );
  } catch (error) {
    // Over budget: the claims check is still worth showing, so retry without
    // a budget and keep the budget problem beside it.
    try {
      prepared = JSON.parse(
        absence_prepare(
          inputsJson(),
          skippedJson(),
          ensureNonce(),
          Number.MAX_SAFE_INTEGER,
          false,
          maxOccurrences
        )
      );
    } catch (secondError) {
      box.append(el("p", "warning", `Cannot check these claims: ${visible(errorReason(secondError), 300)}`));
      setClaimsBlocked(true, "Fix the problem above before running.");
      return;
    }
    budgetError = errorReason(error);
  }
  renderAbsencePreview(prepared, maxOccurrences, budgetError);
}

function renderAbsencePreview(prepared, maxOccurrences, budgetError) {
  const box = ui.absencePreview;
  box.textContent = "";
  const frag = document.createDocumentFragment();
  const errors = Array.isArray(prepared.claims_errors) ? prepared.claims_errors : [];

  frag.append(
    el(
      "p",
      "estimate",
      `Estimated input: ${formatNumber(prepared.estimated_tokens)} tokens of ${formatNumber(
        MAX_INPUT_TOKENS
      )}.`
    )
  );

  if (budgetError) {
    frag.append(
      el(
        "p",
        "warning",
        `Over the input budget: ${visible(budgetError, 300)} An absence proof needs the whole record, so load fewer or smaller files.`
      )
    );
  }

  const truncations = (prepared.bundle && prepared.bundle.truncations) || [];
  if (truncations.length > 0) {
    frag.append(
      el(
        "p",
        "warning",
        `${countOf(
          truncations.length,
          "evidence file",
          "evidence files"
        )} would be truncated. Every claim would be NOT RUN, because an absence proof needs the whole record.`
      )
    );
  }

  const notRead = ((prepared.bundle && prepared.bundle.skipped) || []).filter(
    (skip) => skip.kind === "involuntary"
  );
  if (notRead.length > 0) {
    frag.append(
      el(
        "p",
        "warning",
        `${countOf(
          notRead.length,
          "path",
          "paths"
        )} could not be read, so the whole record was not read and every claim would be NOT RUN. To prove absence over the rest, reload the page and leave ${
          notRead.length === 1 ? "it" : "them"
        } out:`
      )
    );
    const list = el("ul", "skipped-list");
    for (const skip of notRead) {
      list.append(el("li", null, `${visible(skip.path, 160)} (${visible(skip.reason, 160)})`));
    }
    frag.append(list);
  }

  if (errors.length > 0) {
    frag.append(
      el(
        "p",
        "claims-errors-title",
        errors.length === 1 ? "1 claims error" : `${errors.length} claims errors`
      )
    );
    const list = el("ul", "claims-errors");
    for (const error of errors) {
      const line = safeLine(error.line);
      const prefix = line > 0 ? `line ${line}: ` : "";
      list.append(el("li", null, `${prefix}${visible(error.message, 400)}`));
    }
    frag.append(list);
  }

  const claims = Array.isArray(prepared.claims) ? prepared.claims : [];
  const scans = Array.isArray(prepared.scans) ? prepared.scans : [];
  const bundleFiles = (prepared.bundle && prepared.bundle.files) || [];
  const pathById = new Map(bundleFiles.map((file) => [file.id, file.path]));

  if (errors.length === 0 && claims.length > 0) {
    if (state.evidence.length === 0) {
      frag.append(
        el(
          "p",
          "warning",
          "No evidence files loaded. With none, every claim would be PROVEN ABSENT on the weakest grounds."
        )
      );
    }
    for (const claim of claims) {
      frag.append(renderAbsencePreviewClaim(claim, scans, pathById, maxOccurrences));
    }
  }

  box.append(frag);

  if (errors.length > 0) {
    setClaimsBlocked(
      true,
      `Fix the ${errors.length === 1 ? "claims error" : `${errors.length} claims errors`} above before running.`
    );
  } else if (budgetError || truncations.length > 0) {
    // Review fix R40: as in the CLI (R32), a cut record can only give NOT
    // RUN, so the page does not spend a call on it.
    setClaimsBlocked(true, "Over the input budget. Savant was not called: load fewer or smaller files.");
  } else if (notRead.length > 0) {
    // Review fix R40: as in the CLI (R38), unreadable files make every
    // claim NOT RUN, so the page does not spend a call on them.
    setClaimsBlocked(
      true,
      `${countOf(notRead.length, "file", "files")} could not be read. Savant was not called: reload the page and leave ${notRead.length === 1 ? "it" : "them"} out.`
    );
  } else {
    setClaimsBlocked(false, "");
  }
}

function renderAbsencePreviewClaim(claim, scans, pathById, maxOccurrences) {
  const wrap = el("div", "absence-preview-claim");

  const heading = el("p", "claim-heading");
  heading.append(el("span", "claim-id", visible(claim.id, 80)));
  heading.append(document.createTextNode(` ${visible(claim.statement, 300)}`));
  wrap.append(heading);

  const terms = el("p", "terms");
  terms.append(el("strong", null, "Terms: "));
  (claim.terms || []).forEach((term, index) => {
    if (index > 0) terms.append(document.createTextNode(", "));
    terms.append(el("code", null, visible(term, 80)));
  });
  wrap.append(terms);

  const scan = scans.find((entry) => entry.claim_id === claim.id);
  const occurrences = scan && Array.isArray(scan.occurrences) ? scan.occurrences : [];
  const perFile = new Map();
  for (const occurrence of occurrences) {
    perFile.set(occurrence.file, (perFile.get(occurrence.file) || 0) + 1);
  }
  const entries = [...perFile.entries()].sort(
    (left, right) => right[1] - left[1] || left[0].localeCompare(right[0])
  );

  wrap.append(
    el(
      "p",
      "occurrence-count",
      `${occurrences.length} ${occurrences.length === 1 ? "occurrence" : "occurrences"} in ${
        entries.length
      } ${entries.length === 1 ? "file" : "files"}.`
    )
  );

  if (entries.length > 0) {
    const list = el("ul", "file-counts");
    for (const [id, count] of entries.slice(0, 10)) {
      list.append(el("li", null, `${visible(pathById.get(id) || id, 160)}: ${count}`));
    }
    if (entries.length > 10) {
      list.append(el("li", "more", `… and ${entries.length - 10} more files`));
    }
    wrap.append(list);
  }

  if (occurrences.length === 0) {
    wrap.append(
      el(
        "p",
        "warning",
        "Its terms appear nowhere in the evidence. If Savant finds no paraphrase either, it will be PROVEN ABSENT on the weakest grounds. Consider adding terms."
      )
    );
  }
  // Near-misses: a term inside a longer word. They never change a verdict;
  // the same line as the CLI dry run.
  const stats = scan && Array.isArray(scan.term_stats) ? scan.term_stats : [];
  for (const stat of stats) {
    const inside = safeLine(stat.inside_words);
    if (inside === 0) continue;
    const forms = (Array.isArray(stat.examples) ? stat.examples : [])
      .slice(0, 3)
      .map((form) => `"${visible(form, 80)}"`)
      .join(", ");
    wrap.append(
      el(
        "p",
        "warning near-miss",
        `${visible(claim.id, 80)} term "${visible(stat.term, 80)}": ${countOf(
          safeLine(stat.whole_word),
          "whole-word match",
          "whole-word matches"
        )}; ${formatNumber(inside)} more inside longer words (${forms}). Add those forms as terms if they should count.`
      )
    );
  }
  if (occurrences.length > maxOccurrences) {
    wrap.append(
      el(
        "p",
        "warning",
        `${countOf(occurrences.length, "occurrence", "occurrences")}, more than the cap of ${formatNumber(
          maxOccurrences
        )}. It will be NOT RUN. Use narrower terms.`
      )
    );
  }
  return wrap;
}

// ---------------------------------------------------------------------------
// Calling Savant

async function safeErrorText(response) {
  try {
    const text = await response.text();
    if (!text) return "";
    try {
      const parsed = JSON.parse(text);
      const message = parsed?.error?.message ?? parsed?.error ?? parsed?.message;
      if (typeof message === "string") return visible(message, 300);
    } catch {
      // Not JSON; fall through to the sanitized raw text.
    }
    return visible(text, 300);
  } catch {
    return "";
  }
}

async function streamCompletion(messages, signal, label = "") {
  const startedAt = Date.now();
  let answer = "";
  let reasoningChars = 0;
  let finishReason = null;
  let usage = null;

  const tick = () => {
    const seconds = Math.round((Date.now() - startedAt) / 1000);
    const prefix = label ? `${label}: ` : "";
    setProgress(
      `${prefix}Streaming… ${seconds}s elapsed · ${reasoningChars} reasoning chars · ${answer.length} answer chars`
    );
  };
  const timer = setInterval(tick, 500);

  try {
    const response = await fetch(API_URL, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${state.apiKey}`,
      },
      body: JSON.stringify({
        model: MODEL,
        messages,
        stream: true,
        prompt_cache_key: state.nonce,
      }),
      signal,
    });

    if (!response.ok) {
      const detail = await safeErrorText(response);
      return {
        error: `HTTP ${response.status} ${response.statusText}${detail ? `: ${detail}` : ""}`,
      };
    }
    if (!response.body) {
      return { error: "This browser did not expose a streaming response body." };
    }

    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let buffer = "";

    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true });

      for (;;) {
        const separator = buffer.match(/\r?\n\r?\n/);
        if (!separator) break;
        const event = buffer.slice(0, separator.index);
        buffer = buffer.slice(separator.index + separator[0].length);

        const data = event
          .split(/\r?\n/)
          .filter((line) => line.startsWith("data:"))
          .map((line) => line.slice(5).trim())
          .join("\n");
        if (!data || data === "[DONE]") continue;

        let chunk;
        try {
          chunk = JSON.parse(data);
        } catch {
          continue;
        }

        const choice = chunk.choices && chunk.choices[0];
        if (choice) {
          const delta = choice.delta || {};
          if (typeof delta.content === "string") answer += delta.content;
          if (typeof delta.reasoning_content === "string") {
            reasoningChars += delta.reasoning_content.length;
          } else if (typeof delta.reasoning === "string") {
            reasoningChars += delta.reasoning.length;
          }
          if (choice.finish_reason) finishReason = choice.finish_reason;
        }
        if (chunk.usage) usage = chunk.usage;
        tick();
      }
    }

    tick();
    return {
      completion: {
        model: MODEL,
        choices: [
          {
            message: { role: "assistant", content: answer },
            finish_reason: finishReason,
          },
        ],
        usage,
      },
    };
  } catch (error) {
    if (error && error.name === "AbortError") return null;
    return { error: errorReason(error) };
  } finally {
    clearInterval(timer);
  }
}

function updateRunButton() {
  ui.run.disabled = state.running || state.claimsBlocked;
  ui.cancel.disabled = !state.running;
}

function setRunning(running) {
  state.running = running;
  updateRunButton();
}

function setClaimsBlocked(blocked, reason) {
  state.claimsBlocked = blocked;
  ui.runReason.textContent = reason || "";
  updateRunButton();
}

function cancelRun() {
  if (state.controller) state.controller.abort();
}

async function runAudit() {
  if (!coreReady || state.running) return;
  if (!state.apiKey) {
    setProgress("Enter your SubQ API key first.");
    ui.apiKey.focus();
    return;
  }

  const isAbsence = state.mode === "absence";
  const hasClaims =
    state.claims.length > 0 || (isAbsence && ui.claimsText.value.trim() !== "");
  if (!hasClaims) {
    setProgress(isAbsence ? "Add one claims file or paste claims text." : "Add at least one claims file.");
    return;
  }
  if (state.evidence.length === 0) {
    setProgress("Add at least one evidence file.");
    return;
  }

  const maxOccurrences = maxOccurrencesValue();
  let prepared;
  try {
    prepared = isAbsence
      ? JSON.parse(
          absence_prepare(
            inputsJson(),
            skippedJson(),
            ensureNonce(),
            MAX_INPUT_TOKENS,
            ui.allowTruncate.checked,
            maxOccurrences
          )
        )
      : JSON.parse(
          prepare(
            state.mode,
            inputsJson(),
            ensureNonce(),
            MAX_INPUT_TOKENS,
            ui.allowTruncate.checked,
            MAX_ITEMS
          )
        );
  } catch (error) {
    setProgress(`Cannot prepare this run: ${errorReason(error)}`);
    return;
  }

  if (isAbsence && (prepared.claims_errors || []).length > 0) {
    setProgress("Fix the claims errors first.");
    computeAbsencePreview();
    return;
  }

  const bundleFiles = (prepared.bundle && prepared.bundle.files) || [];
  const bundleJson = JSON.stringify(prepared.bundle);
  const kind = isAbsence ? "absence" : "audit";
  state.controller = new AbortController();
  setRunning(true);
  setProgress("Calling Savant…");

  let messages = prepared.messages;
  let priorReplyContent = "";
  let reportJson = "";
  let cancelled = false;
  let endedEarly = false;

  const finishReport = (apiResponse) =>
    isAbsence
      ? absence_finish(bundleJson, JSON.stringify(apiResponse), maxOccurrences)
      : finish(bundleJson, JSON.stringify(apiResponse));

  const repairMessages = (prior, report) =>
    isAbsence
      ? absence_repair_messages(
          bundleJson,
          JSON.stringify(prior),
          priorReplyContent,
          report,
          maxOccurrences,
        )
      : repair_request(bundleJson, JSON.stringify(prior), priorReplyContent, report, MAX_ITEMS);

  const mergeRound = (report, round, apiResponse) =>
    isAbsence
      ? absence_merge_round(
          bundleJson,
          report,
          round,
          JSON.stringify(apiResponse),
          maxOccurrences
        )
      : merge_repair(bundleJson, report, round, JSON.stringify(apiResponse));

  try {
    const outcome = await streamCompletion(messages, state.controller.signal);
    if (outcome === null) {
      cancelled = true;
    } else {
      const apiResponse = outcome.error ? { error: outcome.error } : outcome.completion;
      try {
        reportJson = finishReport(apiResponse);
      } catch (error) {
        setProgress(`Could not build the report: ${errorReason(error)}`);
        endedEarly = true;
      }

      if (reportJson) {
        showReport(reportJson, kind, bundleFiles);
        if (outcome.error) {
          setProgress(`The call failed: ${outcome.error}`);
          endedEarly = true;
        } else {
          priorReplyContent = completionContent(outcome.completion);
          const rounds = repairRoundsValue();
          for (let offset = 0; offset < rounds; offset += 1) {
            const round = offset + 2;
            let request;
            try {
              request = JSON.parse(repairMessages(messages, reportJson));
            } catch (error) {
              setProgress(`Repair round ${round}: ${errorReason(error)}`);
              endedEarly = true;
              break;
            }
            if (!request.messages) break;

            messages = request.messages;
            setProgress(`Repair round ${round}: calling Savant…`);
            const repairOutcome = await streamCompletion(
              messages,
              state.controller.signal,
              `repair round ${round}`
            );
            if (repairOutcome === null) {
              cancelled = true;
              break;
            }

            const repairApiResponse = repairOutcome.error
              ? { error: repairOutcome.error }
              : repairOutcome.completion;
            try {
              reportJson = mergeRound(reportJson, round, repairApiResponse);
            } catch (error) {
              setProgress(`Repair round ${round}: ${errorReason(error)}`);
              endedEarly = true;
              break;
            }
            showReport(reportJson, kind, bundleFiles);

            if (repairOutcome.error) {
              setProgress(`Repair round ${round} failed: ${repairOutcome.error}`);
              endedEarly = true;
              break;
            }
            priorReplyContent = completionContent(repairOutcome.completion);
          }
        }
      }
    }
  } finally {
    setRunning(false);
    state.controller = null;
  }

  if (cancelled) {
    setProgress("Cancelled. The latest report is kept.");
  } else if (!endedEarly && reportJson) {
    setProgress("Done.");
  }
  if (reportJson) revealReport();
  regenerateNonce();
  refreshEstimate();
}

// ---------------------------------------------------------------------------
// Report rendering (DOM APIs and textContent only)

function showReport(reportJson, kind = "audit", files = null) {
  let report;
  try {
    report = JSON.parse(reportJson);
  } catch (error) {
    setProgress(`The report was not valid JSON: ${errorReason(error)}`);
    return;
  }

  state.report = report;
  state.reportJson = reportJson;
  state.markdown = "";
  state.files = new Map();
  state.fileLines = new Map();
  if (Array.isArray(files)) {
    for (const file of files) {
      if (file && typeof file.id === "string") state.files.set(file.id, file);
    }
  }
  clearCrossCheckWarning();

  try {
    state.markdown =
      kind === "absence" ? absence_render_markdown(reportJson) : render_markdown(reportJson);
  } catch {
    state.markdown = "";
  }

  if (kind === "absence") {
    let view;
    try {
      view = JSON.parse(absence_view(reportJson, "the JSON download"));
    } catch (error) {
      setProgress(`Could not render the absence report: ${errorReason(error)}`);
      return;
    }
    renderAbsenceSummary(view, report);
    renderAbsenceClaims(view);
    renderAbsenceNotes(view);
  } else {
    renderSummary(report, reportJson);
    renderGroups(report);
    renderNotes(report);
  }

  ui.downloadMd.disabled = state.markdown === "";
  ui.downloadJson.disabled = false;
  if (state.markdown) {
    ui.markdownOutput.textContent = state.markdown;
    ui.markdownDetails.hidden = false;
  } else if (kind === "absence") {
    ui.markdownOutput.textContent = "";
    ui.markdownDetails.hidden = true;
  }
}

function countTiles(entries) {
  const list = el("ul", "count-tiles");
  list.setAttribute("aria-label", "Verdict counts");
  for (const entry of entries) {
    const item = el(
      "li",
      `count-tile tile-${entry.kind}${entry.secondary ? " secondary" : ""}`
    );
    item.append(el("span", "tile-number", formatNumber(safeCount(entry.value))));
    item.append(el("span", "tile-label", entry.label));
    list.append(item);
  }
  return list;
}

function auditSentence(report, code) {
  const totals = report.totals || {};
  const verified = safeCount(totals.verified);
  const contradicted = safeCount(totals.contradicted);
  const notRun = safeCount(totals.not_run);
  const claims = verified + contradicted + notRun;
  const codeText = code === null ? "" : ` (exit code ${code})`;

  if (report.status !== "COMPLETE") {
    return `This run is INCOMPLETE, so nothing in it can pass${codeText}.`;
  }
  if (claims === 0) {
    return `Savant judged no claims, so there is nothing to pass${codeText}.`;
  }
  if (contradicted === 0 && notRun === 0) {
    if (verified === 1) {
      return `The 1 claim holds up, and every quote behind it checked out${codeText}.`;
    }
    return `All ${formatNumber(verified)} claims hold up, and every quote behind them checked out${codeText}.`;
  }

  let text = `Savant judged ${countOf(claims, "claim", "claims")}. `;
  const settled = verified + contradicted;
  if (settled > 0) {
    const parts = [];
    if (verified > 0) {
      parts.push(
        `${countOf(verified, "claim", "claims")} ${plural(verified, "holds", "hold")} up`
      );
    }
    if (contradicted > 0) {
      parts.push(
        `${countOf(contradicted, "claim", "claims")} ${plural(contradicted, "is", "are")} false`
      );
    }
    text += `Code confirmed the quotes behind ${countOf(
      settled,
      "verdict",
      "verdicts"
    )}: ${joinList(parts)}. `;
  } else {
    text += "No verdict was settled by the evidence. ";
  }

  if (notRun > 0) {
    text += `${countOf(notRun, "claim", "claims")} could not be settled from the evidence and ${
      notRun === 1 ? "is" : "are"
    } NOT RUN, so this run does not pass${codeText}.`;
  } else if (contradicted > 0) {
    text += `The run does not pass${codeText}.`;
  } else {
    text += `The run passes${codeText}.`;
  }
  return text;
}

function absenceSentence(totals, complete) {
  const provenAbsent = safeCount(totals.proven_absent);
  const found = safeCount(totals.found);
  const contested = safeCount(totals.contested);
  const notRun = safeCount(totals.not_run);
  const total = provenAbsent + found + contested + notRun;

  if (!complete) {
    return "This run is INCOMPLETE, so nothing in it can pass.";
  }
  if (total === 0) {
    return "No negative claims were judged.";
  }

  const rest = [];
  if (found > 0) {
    rest.push(
      `${countOf(found, "claim", "claims")} ${plural(found, "was", "were")} found false`
    );
  }
  if (contested > 0) {
    rest.push(
      `${countOf(contested, "claim", "claims")} ${plural(contested, "is", "are")} contested`
    );
  }
  if (notRun > 0) {
    rest.push(`${countOf(notRun, "claim", "claims")} could not be settled (NOT RUN)`);
  }
  const doesNotPass = rest.length > 0;

  let text = `Of ${countOf(total, "negative claim", "negative claims")}, `;
  if (provenAbsent > 0) {
    text +=
      provenAbsent === 1
        ? "1 is proven absent: every place its terms occur was read and explained"
        : `${formatNumber(
            provenAbsent
          )} are proven absent: every place their terms occur was read and explained`;
  } else {
    text += "none is proven absent";
  }

  if (rest.length > 0) {
    text += `. ${joinList(rest)}, so this run does not pass.`;
  } else {
    text += doesNotPass ? ", so this run does not pass." : ", so this run passes.";
  }
  return text;
}

function renderSummary(report, reportJson) {
  ui.summary.textContent = "";
  const bar = el("div", "summary");
  const totals = report.totals || {};

  bar.append(
    countTiles([
      { label: "VERIFIED", value: totals.verified, kind: "verified" },
      { label: "CONTRADICTED", value: totals.contradicted, kind: "contradicted" },
      { label: "NOT RUN", value: totals.not_run, kind: "notrun" },
      {
        label: "DOWNGRADED",
        value: totals.downgraded,
        kind: "secondary",
        secondary: true,
      },
      { label: "REPAIRED", value: totals.repaired, kind: "secondary", secondary: true },
    ])
  );

  let code = null;
  try {
    code = exit_code(reportJson);
  } catch {
    // A malformed report simply has no exit code line.
  }
  bar.append(el("p", "plain-summary", auditSentence(report, code)));

  bar.append(
    el(
      "p",
      "counts",
      `${totals.verified || 0} verified · ${totals.contradicted || 0} contradicted · ` +
        `${totals.not_run || 0} not run · ${totals.downgraded || 0} downgraded · ` +
        `${totals.repaired || 0} repaired`
    )
  );

  const complete = report.status === "COMPLETE";
  bar.append(
    el(
      "p",
      `status status-${complete ? "complete" : "incomplete"}`,
      `Run status: ${complete ? "COMPLETE" : "INCOMPLETE"}`
    )
  );

  if (code !== null) bar.append(el("p", "exit-code", `Exit code: ${code}`));

  if (!complete) {
    const banner = el("div", "banner");
    banner.setAttribute("role", "alert");
    banner.append(el("p", "banner-title", "INCOMPLETE"));
    const list = el("ul");
    for (const reason of report.incomplete_reasons || []) {
      list.append(el("li", null, visible(reason, 300)));
    }
    banner.append(list);
    bar.append(banner);
  }

  ui.summary.append(bar);
}

const GROUP_ORDER = ["CONTRADICTED", "NOT_RUN", "VERIFIED"];
const GROUP_LABELS = { CONTRADICTED: "CONTRADICTED", NOT_RUN: "NOT RUN", VERIFIED: "VERIFIED" };

function renderGroups(report) {
  ui.groups.textContent = "";
  const fileIndex = report.file_index || [];

  for (const verdict of GROUP_ORDER) {
    const items = (report.items || []).filter((item) => item.final_verdict === verdict);
    if (items.length === 0) continue;

    const section = el("section", `group group-${verdictClass(verdict)}`);
    section.append(el("h3", "group-heading", `${GROUP_LABELS[verdict]} (${items.length})`));
    for (const item of items) section.append(renderItem(item, fileIndex));
    ui.groups.append(section);
  }

  if (!ui.groups.hasChildNodes()) {
    ui.groups.append(el("p", "help", "No items in this report."));
  }
}

function renderItem(item, fileIndex) {
  const article = el("article", `item item-${verdictClass(item.final_verdict)}`);
  article.append(el("h4", null, `[${visible(item.id, 80)}] ${visible(item.subject, 200)}`));

  let verdictText = `Verdict: ${verdictLabel(item.final_verdict)}`;
  if (item.downgraded) {
    verdictText += ` (downgraded from ${visible(item.original_verdict || "(missing)", 80)})`;
  }
  article.append(el("p", "verdict-line", verdictText));

  if (item.round > 1 && item.final_verdict !== "NOT_RUN") {
    article.append(el("p", "repaired", `Repaired in round ${item.round}.`));
  }
  if (item.final_verdict === "NOT_RUN" && item.missing_evidence) {
    article.append(
      el(
        "p",
        "missing-evidence",
        `To settle this, provide: ${visible(item.missing_evidence, 400)}`
      )
    );
  }

  if (item.downgraded) {
    const box = el("div", "downgrade");
    box.append(
      el(
        "p",
        "downgrade-title",
        `Savant said ${visible(item.original_verdict || "(missing)", 80)}; citation check failed:`
      )
    );
    const list = el("ul");
    for (const reason of item.downgrade_reasons || []) {
      list.append(el("li", null, visible(reason, 300)));
    }
    box.append(list);
    article.append(box);
  } else if ((item.downgrade_reasons || []).length > 0) {
    const list = el("ul", "downgrade");
    for (const reason of item.downgrade_reasons) list.append(el("li", null, visible(reason, 300)));
    article.append(list);
  }

  if (item.source) {
    article.append(renderCitation("Source", item.source, fileIndex));
  } else {
    article.append(el("p", "citation-head", "Source: (missing)"));
  }

  if ((item.evidence || []).length === 0) {
    article.append(el("p", "citation-head", "Evidence: (none)"));
  } else {
    item.evidence.forEach((checked, index) =>
      article.append(renderCitation(`Evidence ${index + 1}`, checked, fileIndex))
    );
  }

  if (item.explanation) {
    article.append(el("p", "explanation", `Explanation: ${visible(item.explanation, 400)}`));
  }

  if ((item.history || []).length > 0) {
    article.append(renderItemHistory(item.history));
  }
  return article;
}

function renderItemHistory(history) {
  const details = el("details", "item-history");
  details.append(
    el("summary", null, `History (${countOf(history.length, "round", "rounds")})`)
  );
  const list = el("ul");
  for (const entry of history) list.append(el("li", null, historyLine(entry)));
  details.append(list);
  details.append(
    el(
      "p",
      "history-note",
      "Earlier rounds. The verdict at the top of this card is the final one."
    )
  );
  return details;
}

function renderCitation(label, checked, fileIndex) {
  const wrap = el("div", "citation");
  const citation = checked.citation || {};
  const file = state.files.get(citation.file);
  const entry = (fileIndex || []).find((item) => item.id === citation.file);
  const path = (file && file.path) || (entry && entry.path) || citation.file || "?";

  wrap.append(
    el(
      "p",
      "citation-head",
      `${label}: ${visible(path, 120)}:${safeLine(citation.line_start)}-${safeLine(
        citation.line_end
      )}`
    )
  );

  const check = checked.check;
  const lines = fileLines(citation.file);
  const start = Number(citation.line_start);
  const end = Number(citation.line_end);
  const sane =
    Array.isArray(lines) &&
    Number.isInteger(start) &&
    Number.isInteger(end) &&
    start >= 1 &&
    end >= start &&
    end <= lines.length &&
    end - start < MAX_CITED_LINES;

  let ranges = [];
  if (sane) {
    const rawText = lines.slice(start - 1, end).join("\n");
    let quote = typeof citation.quote === "string" ? citation.quote : "";
    if (check && check.stripped_line_numbers) {
      quote = stripLineNumberPrefixes(quote).quote;
    }
    ranges = markRanges(rawText, quote);
    wrap.append(renderCitedLines(rawText, start, ranges));
    if (ranges.length === 0 && check && check.ok) {
      wrap.append(
        el(
          "p",
          "check-note",
          "(could not mark the quote here; the core's check passed)"
        )
      );
    }
  }

  if (citation.quote && ranges.length === 0) {
    wrap.append(el("p", "quote-label", "Savant's quote (not found in these lines):"));
    const quote = el("pre", "quote");
    quote.textContent = visible(citation.quote, 400, false);
    wrap.append(quote);
  }

  if (check && check.ok) {
    wrap.append(el("p", "check-ok", "Citation check: OK"));
  } else if (check) {
    const list = el("ul", "check-reasons");
    for (const reason of check.reasons || []) list.append(el("li", null, visible(reason, 300)));
    wrap.append(list);
  }
  if (check && check.stripped_line_numbers) {
    wrap.append(
      el("p", "check-note", "Note: a line-number prefix was stripped from the quote.")
    );
  }
  return wrap;
}

// ---------------------------------------------------------------------------
// Cited lines and quote marking.
//
// This mirrors crates/core/src/verify.rs: normalize_whitespace,
// contains_on_token_boundary and strip_line_number_prefixes. It is
// presentation only: a mark never changes a verdict, a count or a check.

function isRustWhitespaceCode(code) {
  return (
    (code >= 0x09 && code <= 0x0d) ||
    code === 0x20 ||
    code === 0x85 ||
    code === 0xa0 ||
    code === 0x1680 ||
    (code >= 0x2000 && code <= 0x200a) ||
    code === 0x2028 ||
    code === 0x2029 ||
    code === 0x202f ||
    code === 0x205f ||
    code === 0x3000
  );
}

const WORD_CHAR = /[\p{Alphabetic}\p{N}]/u;

function isWordChar(ch) {
  return typeof ch === "string" && ch !== "" && WORD_CHAR.test(ch);
}

function codePointBefore(text, index) {
  if (index <= 0) return "";
  const low = text.charCodeAt(index - 1);
  if (low >= 0xdc00 && low <= 0xdfff && index >= 2) {
    const high = text.charCodeAt(index - 2);
    if (high >= 0xd800 && high <= 0xdbff) return text.slice(index - 2, index);
  }
  return text.slice(index - 1, index);
}

function codePointAfter(text, index) {
  if (index >= text.length) return "";
  const first = text.charCodeAt(index);
  if (first >= 0xd800 && first <= 0xdbff && index + 1 < text.length) {
    const low = text.charCodeAt(index + 1);
    if (low >= 0xdc00 && low <= 0xdfff) return text.slice(index, index + 2);
  }
  return text.slice(index, index + 1);
}

// Rust's normalize_whitespace, keeping where each normalized code unit came
// from so a match can be mapped back to raw character ranges.
function normalizeWithMap(input) {
  const text = String(input);
  let normalized = "";
  const starts = [];
  const ends = [];
  let pendingStart = -1;
  let pendingEnd = -1;
  let index = 0;

  for (const ch of text) {
    const code = ch.codePointAt(0);
    const length = ch.length;
    if (isRustWhitespaceCode(code)) {
      if (normalized.length > 0) {
        if (pendingStart < 0) pendingStart = index;
        pendingEnd = index + length;
      }
    } else {
      if (pendingStart >= 0) {
        normalized += " ";
        starts.push(pendingStart);
        ends.push(pendingEnd);
        pendingStart = -1;
        pendingEnd = -1;
      }
      const rawStart = index;
      normalized += ch;
      for (let offset = 0; offset < length; offset += 1) {
        starts.push(rawStart);
        ends.push(rawStart + length);
      }
    }
    index += length;
  }
  return { text: normalized, starts, ends };
}

function findBoundaryOccurrence(haystack, needle) {
  if (!needle) return -1;
  const chars = Array.from(needle);
  const firstIsWord = isWordChar(chars[0]);
  const lastIsWord = isWordChar(chars[chars.length - 1]);

  let from = 0;
  while (from <= haystack.length - needle.length) {
    const at = haystack.indexOf(needle, from);
    if (at < 0) return -1;
    const before = codePointBefore(haystack, at);
    const after = codePointAfter(haystack, at + needle.length);
    const beforeOk = !firstIsWord || !before || !isWordChar(before);
    const afterOk = !lastIsWord || !after || !isWordChar(after);
    if (beforeOk && afterOk) return at;
    from = at + 1;
  }
  return -1;
}

function markRanges(rawText, quote) {
  const haystack = normalizeWithMap(rawText);
  const needle = normalizeWithMap(quote).text;
  if (!needle) return [];

  const at = findBoundaryOccurrence(haystack.text, needle);
  if (at < 0) return [];
  const start = haystack.starts[at];
  const end = haystack.ends[at + needle.length - 1];
  if (!Number.isInteger(start) || !Number.isInteger(end) || end <= start) return [];
  return [[start, end]];
}

function stripLineNumberPrefixes(quote) {
  const lines = String(quote).split("\n");
  let stripped = false;
  const out = lines.map((line) => {
    const tab = line.indexOf("\t");
    if (tab > 0) {
      const prefix = line.slice(0, tab);
      if (/^[0-9]+$/.test(prefix)) {
        stripped = true;
        return line.slice(tab + 1);
      }
    }
    return line;
  });
  return { quote: out.join("\n"), stripped };
}

function renderCitedLines(rawText, startLine, ranges) {
  const pre = el("pre", "cited-lines");
  const lines = rawText.split("\n");
  let offset = 0;

  lines.forEach((line, index) => {
    const lineStart = offset;
    const lineEnd = offset + line.length;
    const local = [];
    for (const [rangeStart, rangeEnd] of ranges) {
      const from = Math.max(rangeStart, lineStart);
      const to = Math.min(rangeEnd, lineEnd);
      if (to > from) local.push([from - lineStart, to - lineStart]);
    }
    appendCitedLine(pre, line, startLine + index, local);
    if (index < lines.length - 1) pre.append(document.createTextNode("\n"));
    offset = lineEnd + 1;
  });
  return pre;
}

function appendCitedLine(parent, line, lineNumber, ranges) {
  const number = el("span", "line-number", String(lineNumber));
  number.setAttribute("aria-hidden", "true");
  parent.append(number);

  let cursor = 0;
  let budget = MAX_CITED_LINE_CHARS;
  for (const [start, end] of ranges) {
    if (start > cursor) {
      budget = appendCitedSegment(parent, line.slice(cursor, start), false, budget);
    }
    if (end > start) {
      budget = appendCitedSegment(parent, line.slice(start, end), true, budget);
    }
    cursor = Math.max(cursor, end);
    if (budget <= 0) break;
  }
  if (cursor < line.length && budget > 0) {
    appendCitedSegment(parent, line.slice(cursor), false, budget);
  }
}

function appendCitedSegment(parent, text, marked, budget) {
  if (budget <= 0 || text === "") return budget;
  const shown = visible(text, budget, false);
  if (marked) {
    const mark = document.createElement("mark");
    mark.textContent = shown;
    parent.append(mark);
  } else {
    parent.append(document.createTextNode(shown));
  }
  return budget - Math.min(Array.from(text).length, budget);
}

// Rust's str::lines(): split on \n, drop a trailing \r before a line feed, and
// do not add an empty last line for a final newline.
function splitLines(text) {
  if (text === "") return [];
  const parts = String(text).split("\n");
  if (text.endsWith("\n")) parts.pop();
  return parts.map((line, index) => {
    const isLastWithoutNewline = index === parts.length - 1 && !text.endsWith("\n");
    if (!isLastWithoutNewline && line.endsWith("\r")) return line.slice(0, -1);
    return line;
  });
}

function fileLines(fileId) {
  if (state.fileLines.has(fileId)) return state.fileLines.get(fileId);
  const file = state.files.get(fileId);
  const lines = file && typeof file.text === "string" ? splitLines(file.text) : null;
  state.fileLines.set(fileId, lines);
  return lines;
}

function renderRoundsTable(box, rounds) {
  if (!rounds || rounds.length === 0) return;
  box.append(el("h3", null, "Repair rounds"));
  const table = el("table", "rounds");
  const head = el("thead");
  const headRow = el("tr");
  for (const label of ["Round", "Asked", "Changed", "Error"]) {
    headRow.append(el("th", null, label));
  }
  head.append(headRow);
  table.append(head);

  const body = el("tbody");
  for (const round of rounds) {
    const row = el("tr");
    row.append(el("td", null, String(round.round ?? "")));
    row.append(el("td", null, String(round.asked ?? 0)));
    row.append(el("td", null, String(round.changed ?? 0)));
    row.append(el("td", null, round.error ? visible(round.error, 300) : ""));
    body.append(row);
  }
  table.append(body);
  box.append(table);
}

function renderNotes(report) {
  ui.notes.textContent = "";
  const notes = report.run_notes || {};
  const box = el("div", "notes");

  if ((notes.truncations || []).length > 0) {
    box.append(el("h3", null, "Truncations"));
    const list = el("ul");
    for (const truncation of notes.truncations) {
      const text =
        `${truncation.file_id} ${truncation.path}: kept ${truncation.kept_lines} of ` +
        `${truncation.original_lines} lines`;
      list.append(el("li", null, visible(text, 300)));
    }
    box.append(list);
  }

  if ((notes.duplicate_ids || []).length > 0) {
    box.append(el("h3", null, "Duplicate item ids"));
    const list = el("ul");
    for (const id of notes.duplicate_ids) list.append(el("li", null, visible(id, 80)));
    box.append(list);
  }

  renderRoundsTable(box, report.rounds || []);

  if (notes.coverage_notes) {
    box.append(el("h3", null, "Coverage notes"));
    box.append(el("p", null, visible(notes.coverage_notes, 400)));
  }

  if (box.hasChildNodes()) ui.notes.append(box);
}

// ---------------------------------------------------------------------------
// Absence report rendering
//
// Every sentence comes from the core's view model (`absence_view`), built by
// the same Rust code as the text and Markdown reports, so the page cannot
// disagree with them. This section only lays the view out: every string is
// inserted with textContent and passed through `visible` as a second layer,
// and long lists are capped.

function viewText(value, maxChars = 600, singleLine = true) {
  return visible(head(typeof value === "string" ? value : "", maxChars * 4), maxChars, singleLine);
}

function viewList(value) {
  return Array.isArray(value) ? value : [];
}

function renderAbsenceSummary(view, report) {
  ui.summary.textContent = "";
  const bar = el("div", "summary absence-summary");
  const totals = (report && report.totals) || {};
  const complete = view.complete === true;

  bar.append(
    countTiles([
      { label: "PROVEN ABSENT", value: totals.proven_absent, kind: "proven-absent" },
      { label: "FOUND", value: totals.found, kind: "found" },
      { label: "CONTESTED", value: totals.contested, kind: "contested" },
      { label: "NOT RUN", value: totals.not_run, kind: "not-run" },
      { label: "REPAIRED", value: totals.repaired, kind: "secondary", secondary: true },
    ])
  );

  bar.append(el("p", "plain-summary", absenceSentence(totals, complete)));
  bar.append(el("p", "counts", viewText(view.summary, 400)));

  bar.append(
    el(
      "p",
      `status status-${complete ? "complete" : "incomplete"}`,
      `Run status: ${viewText(view.status, 20)}`
    )
  );

  if (!complete) {
    const banner = el("div", "banner");
    banner.setAttribute("role", "alert");
    banner.append(el("p", "banner-title", "INCOMPLETE"));
    const list = el("ul");
    for (const reason of viewList(view.incomplete_reasons).slice(0, REASON_CAP)) {
      list.append(el("li", null, viewText(reason, 500)));
    }
    appendMore(list, "li", viewList(view.incomplete_reasons).length, REASON_CAP, view);
    banner.append(list);
    bar.append(banner);
  }

  if (view.scope) bar.append(el("p", "help", viewText(view.scope, 600)));
  if (view.beyond_terms) bar.append(el("p", "help", viewText(view.beyond_terms, 300)));

  ui.summary.append(bar);
}

// "… and 12 more (see the JSON download for all)".
function appendMore(parent, tag, total, cap, view) {
  if (total <= cap) return;
  parent.append(
    el(tag, "more", `… and ${formatNumber(total - cap)} more (${viewText(view.see_all, 200)})`)
  );
}

function renderAbsenceClaims(view) {
  ui.groups.textContent = "";
  const claims = viewList(view.claims);
  if (claims.length === 0) {
    ui.groups.append(el("p", "help", "No claims in this report."));
    return;
  }
  const frag = document.createDocumentFragment();
  claims.forEach((claim, index) => frag.append(renderAbsenceClaim(claim, index, view)));
  ui.groups.append(frag);
}

const VERDICT_CLASSES = {
  PROVEN_ABSENT: "proven-absent",
  FOUND: "found",
  CONTESTED: "contested",
  NOT_RUN: "not-run",
};

function absenceVerdictClass(verdict) {
  return VERDICT_CLASSES[verdict] || "not-run";
}

function verdictChip(claim) {
  return el(
    "span",
    `verdict-chip chip-${absenceVerdictClass(claim.verdict)}`,
    viewText(claim.verdict_label, 20)
  );
}

function renderAbsenceClaim(claim, index, view) {
  const card = el("article", `item absence-card verdict-${absenceVerdictClass(claim.verdict)}`);

  const heading = el("h3", "absence-heading");
  heading.append(verdictChip(claim));
  if (claim.id) heading.append(el("span", "claim-id", ` [${viewText(claim.id, 80)}]`));
  heading.append(document.createTextNode(` ${viewText(claim.statement, 300)}`));
  card.append(heading);

  card.append(el("p", "absence-sentence", viewText(claim.headline, 2000)));
  if (claim.warning) card.append(el("p", "warning weakest", viewText(claim.warning, 300)));

  card.append(renderAccounting(claim, index));

  const terms = el("p", "terms");
  terms.append(el("strong", null, "Terms: "));
  viewList(claim.terms).forEach((term, termIndex) => {
    if (termIndex > 0) terms.append(document.createTextNode(", "));
    terms.append(el("code", null, viewText(term, 80)));
  });
  card.append(terms);

  const reasons = viewList(claim.reasons);
  if (reasons.length > 0) {
    const box = el("section", "absence-reasons-box");
    box.append(el("h4", null, "Why it is NOT RUN"));
    const list = el("ul", "absence-reasons");
    for (const reason of reasons.slice(0, REASON_CAP)) {
      list.append(el("li", null, viewText(reason, 2000)));
    }
    appendMore(list, "li", reasons.length, REASON_CAP, view);
    box.append(list);
    card.append(box);
  }

  for (const group of viewList(claim.groups)) {
    card.append(renderQuoteGroup(group, view));
  }
  card.append(renderUnaccountedPlaces(claim, view));

  if (claim.searched_for) card.append(el("p", "searched-for", viewText(claim.searched_for, 500)));
  if (claim.explanation) card.append(el("p", "explanation", viewText(claim.explanation, 500)));

  const history = viewList(claim.history);
  if (history.length > 0) {
    const details = el("details", "absence-history item-history");
    details.append(el("summary", null, `History (${countOf(history.length, "round", "rounds")})`));
    const list = el("ul");
    for (const line of history.slice(0, REASON_CAP)) list.append(el("li", null, viewText(line, 600)));
    details.append(list);
    details.append(
      el(
        "p",
        "history-note",
        "Earlier rounds. The verdict at the top of this card is the final one."
      )
    );
    card.append(details);
  }

  if (claim.caveat) card.append(el("p", "caveat", viewText(claim.caveat, 200)));
  return card;
}

function renderAccounting(claim, index) {
  const total = Math.max(0, safeLine(claim.occurrences));
  const accounted = Math.max(0, Math.min(safeLine(claim.accounted), total));
  const wrap = el("div", "accounting");
  const id = `accounting-${index}`;
  const label = el("label", "accounting-label", viewText(claim.accounting, 120));
  label.setAttribute("for", id);
  const bar = el("progress");
  bar.id = id;
  bar.max = Math.max(total, 1);
  bar.value = accounted;
  bar.textContent = `${accounted} of ${total}`;
  wrap.append(label, bar);
  return wrap;
}

function renderQuote(item, extraClass, showStance) {
  const quote = el("blockquote", `absence-quote${extraClass ? ` ${extraClass}` : ""}`);
  const where =
    showStance && item.stance
      ? `${viewText(item.stance, 40)} ${viewText(item.place, 240)}`
      : viewText(item.place, 240);
  quote.append(el("p", "where", where));
  if (item.note) quote.append(el("p", "mention-note", viewText(item.note, 400)));
  if (item.quote) {
    const pre = el("pre", "quote");
    pre.textContent = viewText(item.quote, 600, false);
    quote.append(pre);
  }
  const problems = viewList(item.problems);
  if (problems.length > 0) {
    const list = el("ul", "check-reasons");
    for (const problem of problems) list.append(el("li", null, viewText(problem, 600)));
    quote.append(list);
  }
  return quote;
}

const GROUP_CLASSES = {
  asserting: { section: "absence-quotes", quote: "" },
  denying: { section: "absence-quotes", quote: "" },
  beyond_terms: { section: "absence-beyond", quote: "beyond" },
  unrelated: { section: "absence-unrelated", quote: "" },
  did_not_check_out: { section: "absence-quotes absence-failed", quote: "not-counted-quote" },
};

function renderQuoteGroup(group, view) {
  const items = viewList(group.items);
  if (items.length === 0) return document.createDocumentFragment();
  const classes = GROUP_CLASSES[group.key] || { section: "absence-quotes", quote: "" };
  const title = `${viewText(group.title, 80)} (${formatNumber(items.length)})`;
  const cap = group.key === "unrelated" ? UNRELATED_CAP : QUOTE_CAP;

  const frag = document.createDocumentFragment();
  const showStance = group.key === "beyond_terms" || group.key === "did_not_check_out";
  for (const item of items.slice(0, cap)) frag.append(renderQuote(item, classes.quote, showStance));
  appendMore(frag, "p", items.length, cap, view);

  if (group.key === "unrelated") {
    const details = el("details", classes.section);
    details.append(el("summary", null, title));
    details.append(frag);
    return details;
  }
  const section = el("section", classes.section);
  section.append(el("h4", null, title));
  if (group.key === "beyond_terms") {
    section.append(el("p", "help", "These are what a keyword search cannot find."));
  }
  section.append(frag);
  return section;
}

function renderUnaccountedPlaces(claim, view) {
  const items = viewList(claim.unaccounted);
  if (items.length === 0) return document.createDocumentFragment();

  const section = el("section", "absence-unaccounted");
  section.append(
    el("h4", null, `Places not explained by a checked quote (${formatNumber(items.length)})`)
  );
  const list = el("ul");
  const frag = document.createDocumentFragment();
  for (const item of items.slice(0, UNACCOUNTED_CAP)) frag.append(el("li", null, viewText(item, 240)));
  appendMore(frag, "li", items.length, UNACCOUNTED_CAP, view);
  list.append(frag);
  section.append(list);
  return section;
}

function renderAbsenceNotes(view) {
  ui.notes.textContent = "";
  const box = el("div", "notes absence-notes");

  const passes = viewList(view.passes);
  if (passes.length > 0) {
    box.append(el("h3", null, "Repair passes"));
    const list = el("ul");
    for (const line of passes) list.append(el("li", null, viewText(line, 600)));
    box.append(list);
  }

  if (view.coverage_notes) box.append(el("p", "coverage-notes", viewText(view.coverage_notes, 500)));

  const runNotes = viewList(view.run_notes);
  if (runNotes.length > 0) {
    box.append(el("h3", null, "Run notes"));
    const list = el("ul");
    for (const note of runNotes.slice(0, UNRELATED_CAP)) list.append(el("li", null, viewText(note, 500)));
    appendMore(list, "li", runNotes.length, UNRELATED_CAP, view);
    box.append(list);
  }

  const skipped = viewList(view.skipped);
  if (skipped.length > 0) {
    const details = el("details", "absence-skipped");
    details.append(el("summary", null, `Skipped paths (${formatNumber(skipped.length)})`));
    const list = el("ul");
    const frag = document.createDocumentFragment();
    for (const line of skipped.slice(0, UNRELATED_CAP)) frag.append(el("li", null, viewText(line, 400)));
    appendMore(frag, "li", skipped.length, UNRELATED_CAP, view);
    list.append(frag);
    details.append(list);
    box.append(details);
  }

  if (view.what_this_proves) {
    box.append(el("h3", null, "What this proves"));
    box.append(el("p", null, viewText(view.what_this_proves, 1000)));
  }

  ui.notes.append(box);
}

// ---------------------------------------------------------------------------
// Downloads and demos

function download(text, filename, type) {
  if (!text) return;
  const blob = new Blob([text], { type: `${type};charset=utf-8` });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = filename;
  document.body.append(anchor);
  anchor.click();
  anchor.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

async function fetchText(url) {
  const response = await fetch(url, { cache: "no-cache" });
  if (!response.ok) throw new Error(`${url} returned HTTP ${response.status}`);
  return response.text();
}

const MAX_DEMO_REPAIRS = 16;
const REPAIR_NAME = /^repair-([1-9][0-9]*)\.json$/;

// Round numbers as digit strings, compared without losing precision on very
// long ones.
function compareRounds(left, right) {
  if (left.length !== right.length) return left.length < right.length ? -1 : 1;
  if (left === right) return 0;
  return left < right ? -1 : 1;
}

// The repair rounds of a demo, from the manifest tools/stage-web.sh writes.
// The page never probes for repair-N.json: a wrong guess used to replay a
// demo silently without its repair rounds (review fix R7).
function repairNamesFromManifest(text, name) {
  const malformed = (why) =>
    new Error(
      `The ${name} demo's repairs.json is malformed: ${why}. ` +
        "Re-stage the site with tools/stage-web.sh."
    );
  let list;
  try {
    list = JSON.parse(text);
  } catch {
    throw malformed("it is not valid JSON");
  }
  if (!Array.isArray(list)) throw malformed("it is not a JSON array");
  if (list.length > MAX_DEMO_REPAIRS) {
    throw malformed(`it lists ${list.length} files, more than the ${MAX_DEMO_REPAIRS} allowed`);
  }
  const names = [];
  let previous = "";
  for (const entry of list) {
    if (typeof entry !== "string") {
      throw malformed(`entry ${names.length + 1} is not a string`);
    }
    const match = REPAIR_NAME.exec(entry);
    if (!match) {
      throw malformed(`"${visible(entry, 80)}" is not a repair file name like repair-2.json`);
    }
    const round = match[1];
    if (round === "1") {
      throw malformed(`${visible(entry, 80)} names round 1, but round 1 is response.json`);
    }
    if (previous !== "" && compareRounds(round, previous) <= 0) {
      throw malformed(`${visible(entry, 80)} is out of order; rounds must strictly increase`);
    }
    previous = round;
    names.push(entry);
  }
  return names;
}

function validateTotals(name, totals) {
  if (!totals || typeof totals !== "object") return null;
  const fields = name === "absence" ? ABSENCE_TOTAL_FIELDS : AUDIT_TOTAL_FIELDS;
  const out = {};
  for (const [key] of fields) {
    const value = validCount(totals[key]);
    if (value === null) return null;
    out[key] = value;
  }
  return out;
}

function headlineForDemo(name, totals) {
  if (name === "absence") {
    return `${formatNumber(totals.proven_absent)} proven absent · ${formatNumber(
      totals.found
    )} found · ${formatNumber(totals.contested)} contested · ${formatNumber(
      totals.not_run
    )} not run`;
  }
  return `${formatNumber(totals.verified)} verified · ${formatNumber(
    totals.contradicted
  )} contradicted · ${formatNumber(totals.not_run)} not run`;
}

function renderDemoNumbers(card, name, totals, promptTokens) {
  if (!card) return;
  const headline = card.querySelector('[data-role="headline"]');
  const tokens = card.querySelector('[data-role="tokens"]');
  if (headline) {
    headline.textContent = totals ? headlineForDemo(name, totals) : "numbers unavailable";
  }
  if (tokens) {
    tokens.textContent =
      promptTokens === null
        ? "numbers unavailable"
        : `${formatNumber(promptTokens)} prompt ${promptTokens === 1 ? "token" : "tokens"}`;
  }
}

async function loadDemoNumbers() {
  await Promise.all(
    DEMO_ORDER.map(async (name) => {
      const card = demoCards.get(name);
      if (!card) return;
      const base = DEMO_BASE[name] || `./demo/${name}`;
      const [reportOutcome, responseOutcome] = await Promise.allSettled([
        fetchText(`${base}/report.json`),
        fetchText(`${base}/response.json`),
      ]);

      let totals = null;
      if (reportOutcome.status === "fulfilled") {
        try {
          const parsed = JSON.parse(reportOutcome.value);
          totals = validateTotals(name, parsed && parsed.totals);
        } catch {
          totals = null;
        }
      }

      let promptTokens = null;
      if (responseOutcome.status === "fulfilled") {
        try {
          const parsed = JSON.parse(responseOutcome.value);
          promptTokens = validCount(
            parsed && parsed.usage ? parsed.usage.prompt_tokens : undefined
          );
        } catch {
          promptTokens = null;
        }
      }

      if (totals) demoCommittedTotals.set(name, totals);
      else demoCommittedTotals.delete(name);
      renderDemoNumbers(card, name, totals, promptTokens);
    })
  );
}

function showCrossCheckWarning(name, mismatches) {
  const detail = mismatches
    .map(
      (entry) =>
        `${entry.label}: committed ${formatNumber(entry.committed)}, replay ${formatNumber(
          entry.replay
        )}`
    )
    .join("; ");
  ui.reportWarning.textContent = `The replay of "${name}" does not match the committed report.json (${detail}). Re-stage the site with tools/stage-web.sh.`;
  ui.reportWarning.hidden = false;
  ui.reportWarning.setAttribute("role", "alert");
}

function clearCrossCheckWarning() {
  ui.reportWarning.textContent = "";
  ui.reportWarning.hidden = true;
  ui.reportWarning.removeAttribute("role");
}

function crossCheckDemo(name, replayedTotals, committedTotals) {
  const committed = committedTotals || demoCommittedTotals.get(name);
  if (!committed || !replayedTotals || typeof replayedTotals !== "object") return;
  const fields = name === "absence" ? ABSENCE_TOTAL_FIELDS : AUDIT_TOTAL_FIELDS;
  const mismatches = [];
  for (const [key, label] of fields) {
    const replay = validCount(replayedTotals[key]);
    if (replay === null) continue;
    if (committed[key] !== replay) {
      mismatches.push({ label, committed: committed[key], replay });
    }
  }
  if (mismatches.length > 0) showCrossCheckWarning(name, mismatches);
}

function setCurrentDemo(name) {
  for (const [demoName, card] of demoCards) {
    card.setAttribute("aria-pressed", demoName === name ? "true" : "false");
  }
}

function revealReport() {
  const reduce =
    window.matchMedia &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  ui.reportHeading.scrollIntoView({
    behavior: reduce ? "auto" : "smooth",
    block: "start",
  });
  ui.reportHeading.focus({ preventScroll: true });
}

async function loadDemo(name, card) {
  if (!card || card.getAttribute("aria-busy") === "true") return;
  const request = ++demoRequest;
  card.setAttribute("aria-busy", "true");
  setDemoStatus(`Loading the ${name} demo…`);

  try {
    const ready = await startCore();
    if (!ready) {
      setDemoStatus(
        "The WebAssembly core could not be loaded, so demos cannot replay. Reload the page and try again."
      );
      return;
    }
    if (request !== demoRequest) return;

    const base = DEMO_BASE[name] || `./demo/${name}`;
    const manifest = fetchText(`${base}/repairs.json`).catch((error) => {
      throw new Error(
        `The ${name} demo has no usable repairs.json (${errorReason(error)}). ` +
          "Re-stage the site with tools/stage-web.sh."
      );
    });
    const reportPromise = fetchText(`${base}/report.json`).catch(() => null);
    const [bundleText, responseText, manifestText, reportText] = await Promise.all([
      fetchText(`${base}/bundle.json`),
      fetchText(`${base}/response.json`),
      manifest,
      reportPromise,
    ]);
    if (request !== demoRequest) return;

    const repairs = [];
    // Round 1 is the original audit (response.json); saved repair rounds are
    // numbered from 2, as the CLI writes them. Review fix R7: starting at 1
    // hit a 404 and silently replayed without any repair round. The list comes
    // from repairs.json, written by tools/stage-web.sh, so the page never
    // probes for files that are not there.
    for (const repairName of repairNamesFromManifest(manifestText, name)) {
      let text;
      try {
        text = await fetchText(`${base}/${repairName}`);
      } catch (error) {
        throw new Error(
          `${repairName} is listed in repairs.json but could not be loaded ` +
            `(${errorReason(error)}). Re-stage the site with tools/stage-web.sh.`
        );
      }
      try {
        repairs.push(JSON.parse(text));
      } catch {
        throw new Error(
          `${repairName} is not valid JSON. Re-stage the site with tools/stage-web.sh.`
        );
      }
    }
    if (request !== demoRequest) return;

    let bundle = null;
    try {
      bundle = JSON.parse(bundleText);
    } catch {
      bundle = null;
    }
    const files = bundle && Array.isArray(bundle.files) ? bundle.files : [];

    let reportJson;
    if (name === "absence") {
      let maxOccurrences = DEFAULT_MAX_OCCURRENCES;
      try {
        const saved = JSON.parse(responseText);
        const value = saved && saved.meta ? saved.meta.max_occurrences : undefined;
        if (Number.isFinite(Number(value)) && Number(value) >= 1) {
          maxOccurrences = Math.trunc(Number(value));
        }
      } catch {
        // The core reports a bad saved response; the default cap is fine.
      }
      reportJson = absence_replay_run(
        bundleText,
        responseText,
        JSON.stringify(repairs),
        maxOccurrences
      );
      showReport(reportJson, "absence", files);
    } else {
      reportJson = replay_run(bundleText, responseText, JSON.stringify(repairs));
      showReport(reportJson, "audit", files);
    }

    let replayReport = null;
    try {
      replayReport = JSON.parse(reportJson);
    } catch {
      replayReport = null;
    }
    let committedTotals = demoCommittedTotals.get(name) || null;
    if (!committedTotals && reportText) {
      try {
        committedTotals = validateTotals(name, JSON.parse(reportText).totals);
      } catch {
        committedTotals = null;
      }
    }
    crossCheckDemo(name, replayReport && replayReport.totals, committedTotals);
    setCurrentDemo(name);
    revealReport();
    setDemoStatus(`Demo "${name}" replayed. No API call was made.`);
  } catch (error) {
    if (request === demoRequest) {
      setDemoStatus(`Could not load the ${name} demo: ${visible(errorReason(error), 300)}`);
    }
  } finally {
    card.removeAttribute("aria-busy");
  }
}

// ---------------------------------------------------------------------------
// Wiring

function updateModeHelp() {
  ui.modeHelp.textContent = MODE_HELP[state.mode] || "";
}

function applyModeUi() {
  const isAbsence = state.mode === "absence";
  ui.absenceClaimsPanel.hidden = !isAbsence;
  ui.absencePreview.hidden = !isAbsence;
  ui.absenceRunOptions.hidden = !isAbsence;
  // Review fix R40: absence never truncates, so it offers no such option.
  ui.allowTruncate.closest(".field").hidden = isAbsence;
  if (isAbsence) ui.allowTruncate.checked = false;
  ui.estimate.hidden = isAbsence;
  ui.claimsHelp.textContent = isAbsence ? ABSENCE_CLAIMS_HELP : GENERIC_CLAIMS_HELP;
  ui.run.textContent = isAbsence ? "Prove absence with Savant" : "Audit with Savant";
  if (!isAbsence) {
    ui.absencePreview.textContent = "";
    setClaimsBlocked(false, "");
  }
  updateModeHelp();
}

function wireEvents() {
  ui.mode.addEventListener("change", () => {
    state.mode = ui.mode.value;
    applyModeUi();
    regenerateNonce();
    refreshEstimate();
  });

  ui.claimsFiles.addEventListener("change", () => importFiles("claims", ui.claimsFiles));
  ui.claimsFolder.addEventListener("change", () => importFiles("claims", ui.claimsFolder));
  ui.evidenceFiles.addEventListener("change", () => importFiles("evidence", ui.evidenceFiles));
  ui.evidenceFolder.addEventListener("change", () => importFiles("evidence", ui.evidenceFolder));
  ui.claimsText.addEventListener("input", refreshEstimate);

  ui.apiKey.addEventListener("input", () => {
    state.apiKey = ui.apiKey.value.trim();
  });

  ui.allowTruncate.addEventListener("change", refreshEstimate);
  ui.maxOccurrences.addEventListener("change", refreshEstimate);
  ui.maxOccurrences.addEventListener("input", refreshEstimate);
  ui.repairRounds.addEventListener("change", () => {
    ui.repairRounds.value = String(repairRoundsValue());
  });
  ui.run.addEventListener("click", runAudit);
  ui.cancel.addEventListener("click", cancelRun);

  ui.downloadMd.addEventListener("click", () =>
    download(state.markdown, "savant-verify-report.md", "text/markdown")
  );
  ui.downloadJson.addEventListener("click", () =>
    download(state.reportJson, "savant-verify-report.json", "application/json")
  );

  for (const card of document.querySelectorAll("[data-demo]")) {
    const name = card.getAttribute("data-demo");
    if (!name) continue;
    demoCards.set(name, card);
    card.addEventListener("click", () => {
      loadDemo(name, card);
    });
  }
}

function startCore() {
  if (!corePromise) {
    corePromise = (async () => {
      try {
        await init();
        coreReady = true;
        ui.version.textContent = `v${version()}`;
        refreshEstimate();
        return true;
      } catch (error) {
        setProgress(
          `Could not load the WebAssembly core: ${visible(errorReason(error), 300)}. ` +
            "Build it with: wasm-pack build crates/web --target web --out-dir ../../web/pkg"
        );
        return false;
      }
    })();
  }
  return corePromise;
}

function main() {
  wireEvents();
  applyModeUi();
  renderFileCounts();
  loadDemoNumbers();
  startCore();
}

main();
=== END FILE ===

=== FILE: web/style.css ===
:root {
  color-scheme: light dark;
  --bg: #faf9f7;
  --fg: #1d1d1f;
  --muted: #5d6167;
  --line: #d9d7d2;
  --panel: #ffffff;
  --accent: #0b5cad;
  --accent-fg: #ffffff;
  --verified: #1a7f37;
  --contradicted: #b42318;
  --notrun: #8a6100;
  --banner-bg: #fff0ee;
  --banner-fg: #8a1c12;
  --code-bg: #f0efec;
  --radius: 10px;
  --shadow: 0 1px 2px rgba(0, 0, 0, 0.06);

  --tile-bg: #f4f3f0;
  --tile-verified-bg: #eef8f0;
  --tile-contradicted-bg: #fdecea;
  --tile-notrun-bg: #fff5da;
  --tile-secondary-bg: #f1f1f3;
  --tile-verified-fg: #0f5c28;
  --tile-contradicted-fg: #8a1c12;
  --tile-notrun-fg: #6b4b00;
  --tile-secondary-fg: #3f4348;
  --mark-bg: #ffdf6e;
  --mark-fg: #1d1d1f;
  --card-current: #0b5cad;
}

@media (prefers-color-scheme: dark) {
  :root {
    --bg: #121316;
    --fg: #e9e9ea;
    --muted: #a3a7ad;
    --line: #34363b;
    --panel: #1b1d21;
    --accent: #79b4f5;
    --accent-fg: #0b1a2a;
    --verified: #5fd08a;
    --contradicted: #ff8f85;
    --notrun: #e6c05c;
    --banner-bg: #3a1714;
    --banner-fg: #ffb4ab;
    --code-bg: #23252a;
    --shadow: none;

    --tile-bg: #23252a;
    --tile-verified-bg: #12301d;
    --tile-contradicted-bg: #3a1714;
    --tile-notrun-bg: #33270a;
    --tile-secondary-bg: #26282d;
    --tile-verified-fg: #8be6a8;
    --tile-contradicted-fg: #ffb4ab;
    --tile-notrun-fg: #f0cf7a;
    --tile-secondary-fg: #d0d2d6;
    --mark-bg: #ffd75e;
    --mark-fg: #1d1d1f;
    --card-current: #79b4f5;
  }
}

* {
  box-sizing: border-box;
}

html {
  font-family: system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", sans-serif;
  line-height: 1.55;
}

body {
  margin: 0;
  background: var(--bg);
  color: var(--fg);
}

.site-header,
main,
footer {
  max-width: 62rem;
  margin: 0 auto;
  padding: 0 1.25rem;
}

.site-header {
  padding-top: 2rem;
  padding-bottom: 1rem;
}

.site-header h1 {
  margin: 0;
  font-size: 1.9rem;
  letter-spacing: -0.01em;
}

.tagline {
  margin: 0.35rem 0 0.25rem;
  color: var(--muted);
  max-width: 46rem;
}

.version {
  margin: 0;
  color: var(--muted);
  font-size: 0.85rem;
}

.source-link {
  margin: 0.35rem 0;
}

.source-link a {
  color: var(--accent);
  font-weight: 600;
  display: inline-flex;
  align-items: center;
  min-height: 44px;
}

.how-it-works {
  list-style: none;
  counter-reset: steps;
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 0.75rem;
  padding: 0;
  margin: 1rem 0 0.5rem;
  max-width: 56rem;
}

.how-it-works li {
  counter-increment: steps;
  border: 1px solid var(--line);
  border-radius: 8px;
  padding: 0.55rem 0.7rem;
  background: var(--panel);
  overflow-wrap: anywhere;
}

.how-it-works li::before {
  content: counter(steps) ". ";
  font-weight: 800;
  color: var(--accent);
}

.step-title {
  display: block;
  font-weight: 700;
}

.step-desc {
  display: block;
  color: var(--muted);
  font-size: 0.9rem;
}

.panel {
  background: var(--panel);
  border: 1px solid var(--line);
  border-radius: var(--radius);
  box-shadow: var(--shadow);
  padding: 1rem 1.25rem 1.25rem;
  margin: 1rem 0;
}

.panel h2 {
  font-size: 1.15rem;
  margin: 0 0 0.75rem;
}

#report-heading:focus {
  outline: 3px solid var(--accent);
  outline-offset: 2px;
}

.audit-intro {
  margin: 1.5rem 0 0.25rem;
}

.audit-intro h2 {
  font-size: 1.25rem;
  margin: 0 0 0.25rem;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 0.3rem;
  margin: 0.6rem 0;
}

/* The hidden attribute must win over any display rule below (R40). */
[hidden] {
  display: none !important;
}

.field.checkbox {
  flex-direction: row;
  align-items: flex-start;
  gap: 0.5rem;
}

.field.checkbox input {
  margin-top: 0.35rem;
}

label {
  font-weight: 600;
}

input[type="file"],
input[type="password"],
input[type="number"],
select,
textarea {
  font: inherit;
  padding: 0.4rem 0.5rem;
  border: 1px solid var(--line);
  border-radius: 6px;
  background: var(--bg);
  color: var(--fg);
  max-width: 100%;
}

input[type="file"] {
  padding: 0.35rem;
}

textarea {
  resize: vertical;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.9rem;
}

a:focus-visible,
input:focus-visible,
select:focus-visible,
textarea:focus-visible,
button:focus-visible,
summary:focus-visible {
  outline: 3px solid var(--accent);
  outline-offset: 2px;
}

.help {
  color: var(--muted);
  font-size: 0.92rem;
  margin: 0.35rem 0;
}

.hint {
  color: var(--muted);
  margin: 0.35rem 0;
}

.estimate {
  font-weight: 600;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  margin: 0.25rem 0;
}

.file-group {
  border: 1px dashed var(--line);
  border-radius: 8px;
  padding: 0.75rem 1rem;
  margin: 0.75rem 0;
}

.file-group legend {
  font-weight: 700;
  padding: 0 0.35rem;
}

.file-count {
  margin: 0.5rem 0 0;
  font-size: 0.92rem;
  color: var(--muted);
}

.skip-list {
  margin: 0.4rem 0 0;
  padding-left: 1.2rem;
  color: var(--contradicted);
  font-size: 0.9rem;
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  gap: 0.6rem;
  margin-top: 0.5rem;
}

button {
  font: inherit;
  font-weight: 600;
  padding: 0.5rem 0.9rem;
  border-radius: 6px;
  border: 1px solid var(--accent);
  background: var(--accent);
  color: var(--accent-fg);
  cursor: pointer;
  min-height: 44px;
}

button:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

#cancel {
  background: transparent;
  color: var(--accent);
}

.run-reason {
  min-height: 1.2em;
  margin: 0.35rem 0 0;
  font-size: 0.92rem;
  font-weight: 600;
  color: var(--notrun);
}

.progress {
  min-height: 1.5em;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.9rem;
  color: var(--muted);
}

/* ------------------------------------------------------------------ */
/* Judge-first landing                                                 */
/* ------------------------------------------------------------------ */

.demo-grid {
  list-style: none;
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 0.75rem;
  padding: 0;
  margin: 0.75rem 0;
}

.demo-grid li {
  display: flex;
  min-width: 0;
}

.demo-card {
  width: 100%;
  min-height: 44px;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 0.25rem;
  text-align: left;
  background: var(--panel);
  color: var(--fg);
  border: 1px solid var(--line);
  border-radius: 8px;
  padding: 0.75rem 0.85rem;
  overflow-wrap: anywhere;
}

.demo-card:hover {
  border-color: var(--accent);
}

.demo-card[aria-busy="true"] {
  border-style: dashed;
  cursor: progress;
}

.demo-card[aria-pressed="true"] {
  border: 3px double var(--card-current);
  padding: calc(0.75rem - 2px) calc(0.85rem - 2px);
  box-shadow: inset 0 0 0 1px var(--card-current);
}

.demo-name {
  font-weight: 800;
  font-size: 1rem;
}

.demo-desc {
  color: var(--muted);
  font-size: 0.9rem;
}

.demo-headline {
  font-weight: 700;
  margin-top: 0.2rem;
}

.demo-tokens {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.82rem;
  color: var(--muted);
}

.demo-current {
  display: none;
  margin-top: 0.25rem;
  padding: 0.05rem 0.45rem;
  border: 2px solid currentColor;
  border-radius: 999px;
  font-size: 0.72rem;
  font-weight: 800;
  letter-spacing: 0.04em;
  text-transform: uppercase;
}

.demo-card[aria-pressed="true"] .demo-current {
  display: inline-block;
}

/* ------------------------------------------------------------------ */
/* Summary                                                             */
/* ------------------------------------------------------------------ */

.summary {
  border: 1px solid var(--line);
  border-radius: 8px;
  padding: 0.75rem 1rem;
  margin-bottom: 1rem;
}

.count-tiles {
  list-style: none;
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
  padding: 0;
  margin: 0.25rem 0 0.75rem;
}

.count-tile {
  min-width: 6.5rem;
  padding: 0.5rem 0.7rem;
  border: 1px solid var(--line);
  border-left: 6px solid var(--line);
  border-radius: 8px;
  background: var(--tile-bg);
  color: var(--fg);
  display: flex;
  flex-direction: column;
  gap: 0.1rem;
}

.count-tile .tile-number {
  font-size: 1.6rem;
  font-weight: 800;
  line-height: 1.1;
}

.count-tile .tile-label {
  font-size: 0.75rem;
  font-weight: 800;
  letter-spacing: 0.04em;
}

.count-tile.secondary {
  min-width: 5.5rem;
  padding: 0.35rem 0.55rem;
}

.count-tile.secondary .tile-number {
  font-size: 1.15rem;
}

.tile-verified,
.tile-proven-absent {
  background: var(--tile-verified-bg);
  color: var(--tile-verified-fg);
  border-left-color: var(--verified);
}

.tile-contradicted,
.tile-found {
  background: var(--tile-contradicted-bg);
  color: var(--tile-contradicted-fg);
  border-left-color: var(--contradicted);
}

.tile-notrun,
.tile-contested {
  background: var(--tile-notrun-bg);
  color: var(--tile-notrun-fg);
  border-left-color: var(--notrun);
}

.tile-not-run {
  background: var(--tile-secondary-bg);
  color: var(--tile-secondary-fg);
  border-left-color: var(--muted);
}

.tile-secondary {
  background: var(--tile-secondary-bg);
  color: var(--tile-secondary-fg);
  border-left-color: var(--muted);
}

.plain-summary {
  font-weight: 700;
  margin: 0.5rem 0;
}

.summary .counts {
  font-weight: 700;
  margin: 0 0 0.25rem;
}

.summary .status {
  margin: 0.15rem 0;
}

.status-complete {
  color: var(--verified);
}

.status-incomplete {
  color: var(--contradicted);
}

.exit-code {
  color: var(--muted);
  margin: 0.15rem 0 0;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
}

.banner {
  margin-top: 0.75rem;
  border: 2px solid var(--contradicted);
  background: var(--banner-bg);
  color: var(--banner-fg);
  border-radius: 8px;
  padding: 0.6rem 0.9rem;
}

.banner-title {
  margin: 0 0 0.3rem;
  font-weight: 800;
  letter-spacing: 0.08em;
}

.banner ul {
  margin: 0;
  padding-left: 1.2rem;
}

.report-warning {
  border: 2px solid var(--contradicted);
  background: var(--banner-bg);
  color: var(--banner-fg);
  border-radius: 8px;
  padding: 0.6rem 0.9rem;
  margin: 0 0 1rem;
  font-weight: 700;
  overflow-wrap: anywhere;
}

/* ------------------------------------------------------------------ */
/* Items and citations                                                 */
/* ------------------------------------------------------------------ */

.group {
  margin: 1.5rem 0;
}

.group-heading {
  font-size: 1.1rem;
  margin: 0 0 0.75rem;
  padding-bottom: 0.25rem;
  border-bottom: 2px solid var(--line);
}

.group-contradicted .group-heading {
  color: var(--contradicted);
}

.group-not_run .group-heading {
  color: var(--notrun);
}

.group-verified .group-heading {
  color: var(--verified);
}

.item {
  border-left: 5px solid var(--line);
  padding: 0.25rem 0 0.5rem 0.9rem;
  margin: 1rem 0;
}

.item-contradicted {
  border-left-color: var(--contradicted);
}

.item-not_run {
  border-left-color: var(--notrun);
}

.item-verified {
  border-left-color: var(--verified);
}

.item h4 {
  margin: 0.1rem 0 0.35rem;
  font-size: 1rem;
}

.verdict-line {
  font-weight: 600;
  margin: 0.15rem 0 0.4rem;
}

.item-contradicted .verdict-line {
  color: var(--contradicted);
}

.item-not_run .verdict-line {
  color: var(--notrun);
}

.item-verified .verdict-line {
  color: var(--verified);
}

.downgrade {
  border: 1px solid var(--notrun);
  border-radius: 6px;
  padding: 0.4rem 0.7rem;
  margin: 0.5rem 0;
}

.downgrade-title {
  margin: 0 0 0.25rem;
  font-weight: 600;
}

.downgrade ul {
  margin: 0;
  padding-left: 1.2rem;
}

.citation {
  margin: 0.6rem 0 0.6rem 0.25rem;
}

.citation-head {
  margin: 0.2rem 0;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.9rem;
  overflow-wrap: anywhere;
}

.quote {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  background: var(--code-bg);
  border-radius: 6px;
  padding: 0.5rem 0.7rem;
  margin: 0.3rem 0;
  font-size: 0.88rem;
}

.quote-label {
  margin: 0.35rem 0 0.1rem;
  color: var(--muted);
  font-size: 0.88rem;
  font-weight: 600;
}

.cited-lines {
  margin: 0.35rem 0;
  padding: 0.5rem 0.7rem;
  background: var(--code-bg);
  border-radius: 6px;
  font-size: 0.85rem;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  overflow-x: auto;
  max-width: 100%;
}

.cited-lines .line-number {
  display: inline-block;
  min-width: 3.5ch;
  margin-right: 0.75ch;
  color: var(--muted);
  text-align: right;
  user-select: none;
  white-space: nowrap;
}

.cited-lines mark {
  background: var(--mark-bg);
  color: var(--mark-fg);
  padding: 0 0.05em;
  text-decoration: underline;
  text-decoration-thickness: 2px;
  text-underline-offset: 0.15em;
}

@media (forced-colors: active) {
  .cited-lines mark {
    background: Mark;
    color: MarkText;
  }
}

.check-ok {
  color: var(--verified);
  font-size: 0.88rem;
  margin: 0.2rem 0;
}

.check-reasons {
  color: var(--contradicted);
  font-size: 0.88rem;
  margin: 0.2rem 0;
  padding-left: 1.2rem;
}

.check-note {
  color: var(--muted);
  font-size: 0.88rem;
  margin: 0.2rem 0;
}

.explanation {
  margin: 0.6rem 0 0.2rem;
}

.item-history {
  margin-top: 0.75rem;
}

.history-note {
  color: var(--muted);
  font-size: 0.9rem;
  margin: 0.35rem 0 0;
}

.notes {
  border-top: 1px solid var(--line);
  margin-top: 1.5rem;
  padding-top: 0.75rem;
}

.notes h3 {
  font-size: 1rem;
  margin: 0.75rem 0 0.3rem;
}

details {
  margin-top: 1rem;
}

summary {
  cursor: pointer;
  font-weight: 600;
  min-height: 44px;
  display: flex;
  align-items: center;
}

#markdown-output {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  background: var(--code-bg);
  padding: 0.75rem;
  border-radius: 6px;
  font-size: 0.85rem;
}

footer {
  color: var(--muted);
  padding-bottom: 2.5rem;
  font-size: 0.88rem;
}

code {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  background: var(--code-bg);
  padding: 0.05rem 0.3rem;
  border-radius: 4px;
}

/* ------------------------------------------------------------------ */
/* Absence mode                                                        */
/* ------------------------------------------------------------------ */

.absence-claims {
  border-top: 1px dashed var(--line);
  margin-top: 0.75rem;
  padding-top: 0.5rem;
}

.example {
  background: var(--code-bg);
  border-radius: 6px;
  padding: 0.6rem 0.8rem;
  font-size: 0.85rem;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  margin: 0.5rem 0;
}

.absence-preview {
  border-top: 2px solid var(--line);
  margin-top: 1rem;
  padding-top: 0.75rem;
  overflow-wrap: anywhere;
}

.absence-preview-claim {
  border: 1px solid var(--line);
  border-radius: 8px;
  padding: 0.5rem 0.8rem;
  margin: 0.6rem 0;
}

.claim-heading {
  margin: 0.1rem 0 0.3rem;
  font-weight: 600;
  overflow-wrap: anywhere;
}

.claim-id {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-weight: 700;
  white-space: nowrap;
}

.terms {
  margin: 0.3rem 0;
  font-size: 0.92rem;
  overflow-wrap: anywhere;
}

.occurrence-count {
  margin: 0.3rem 0;
  font-weight: 600;
}

.file-counts {
  margin: 0.2rem 0 0.4rem;
  padding-left: 1.2rem;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.85rem;
  overflow-wrap: anywhere;
}

.file-counts .more,
.more {
  list-style: none;
  color: var(--muted);
  font-style: italic;
}

.warning {
  color: var(--notrun);
  font-weight: 600;
  margin: 0.35rem 0;
}

.claims-errors-title {
  color: var(--contradicted);
  font-weight: 700;
  margin: 0.6rem 0 0.2rem;
}

.claims-errors {
  color: var(--contradicted);
  margin: 0.2rem 0 0.5rem;
  padding-left: 1.2rem;
  overflow-wrap: anywhere;
}

.absence-card {
  border-left: 5px solid var(--line);
  padding: 0.25rem 0 0.6rem 0.9rem;
  margin: 1.4rem 0;
  overflow-wrap: anywhere;
}

.absence-card.verdict-proven-absent {
  border-left-color: var(--verified);
}

.absence-card.verdict-found {
  border-left-color: var(--contradicted);
}

.absence-card.verdict-contested {
  border-left-color: var(--notrun);
}

.absence-card.verdict-not-run {
  border-left-color: var(--muted);
}

.absence-heading {
  margin: 0.1rem 0 0.4rem;
  font-size: 1.02rem;
  line-height: 1.45;
}

.absence-sentence {
  font-weight: 600;
  margin: 0.25rem 0 0.5rem;
}

.absence-card h4 {
  margin: 0.9rem 0 0.35rem;
  font-size: 0.98rem;
}

/* Verdict chips: each verdict also differs in shape, never color alone. */
.verdict-chip {
  display: inline-block;
  font-size: 0.78rem;
  font-weight: 800;
  letter-spacing: 0.06em;
  padding: 0.05rem 0.5rem;
  vertical-align: 0.1em;
  border: 2px solid currentColor;
}

.chip-proven-absent {
  color: var(--verified);
  border-radius: 999px;
}

.chip-found {
  color: var(--contradicted);
  border-radius: 2px;
  border-width: 4px;
}

.chip-contested {
  color: var(--notrun);
  border-radius: 2px;
  border-style: double;
  border-width: 4px;
}

.chip-not-run {
  color: var(--muted);
  border-radius: 2px;
  border-style: dashed;
}

.accounting {
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
  margin: 0.5rem 0 0.75rem;
  max-width: 34rem;
}

.accounting-label {
  font-weight: 600;
  font-size: 0.9rem;
}

.accounting progress {
  width: 100%;
  height: 1rem;
  accent-color: var(--verified);
}

.verdict-found progress,
.verdict-contested progress,
.verdict-not-run progress {
  accent-color: var(--notrun);
}

.absence-quotes {
  margin: 0.5rem 0;
}

.absence-quote {
  margin: 0.5rem 0;
  padding: 0.4rem 0.7rem;
  border-left: 4px solid var(--line);
  background: var(--code-bg);
  border-radius: 0 6px 6px 0;
  max-width: 100%;
}

.absence-quote .where {
  margin: 0;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.85rem;
  color: var(--muted);
  overflow-wrap: anywhere;
}

.absence-quote pre.quote {
  margin: 0.3rem 0;
  padding: 0;
  background: transparent;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  overflow-x: auto;
  max-width: 100%;
  font-size: 0.85rem;
}

.mention-note {
  margin: 0.2rem 0;
  font-size: 0.9rem;
}

.not-counted {
  color: var(--contradicted);
  font-weight: 600;
  font-size: 0.9rem;
  margin: 0.2rem 0;
}

.absence-beyond {
  border: 2px solid var(--accent);
  border-radius: 8px;
  padding: 0.5rem 0.8rem;
  margin: 0.9rem 0;
}

.absence-beyond h4 {
  margin-top: 0.2rem;
  color: var(--accent);
}

.absence-beyond .absence-quote {
  border-left-color: var(--accent);
}

.absence-unrelated summary {
  padding: 0.2rem 0;
}

.absence-unaccounted ul {
  padding-left: 1.2rem;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.88rem;
  overflow-wrap: anywhere;
}

.absence-reasons {
  padding-left: 1.2rem;
  overflow-wrap: anywhere;
}

.caveat {
  color: var(--muted);
  font-size: 0.9rem;
  font-style: italic;
  margin: 0.75rem 0 0.2rem;
}

.searched-for {
  margin: 0.4rem 0 0.2rem;
  font-size: 0.92rem;
}

.weakest {
  border: 1px dashed var(--notrun);
  border-radius: 6px;
  padding: 0.4rem 0.7rem;
}

.absence-notes h3 {
  font-size: 1rem;
}

@media (max-width: 900px) {
  .demo-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (max-width: 700px) {
  .how-it-works {
    grid-template-columns: 1fr;
  }
}

@media (max-width: 560px) {
  .demo-grid {
    grid-template-columns: 1fr;
  }
}

@media (max-width: 480px) {
  .site-header,
  main,
  footer {
    padding: 0 0.7rem;
  }

  .panel {
    padding: 0.75rem 0.8rem 1rem;
  }

  .absence-card {
    padding-left: 0.6rem;
  }

  .verdict-chip {
    font-size: 0.72rem;
  }

  .count-tile {
    min-width: 5.5rem;
  }
}
=== END FILE ===

=== FILE: tools/stage-web.sh ===
#!/usr/bin/env bash
# Stage the browser app the way GitHub Pages serves it.
#
# Usage: tools/stage-web.sh [dir]
#
# dir defaults to web. Any other dir first receives a copy of web/, so
#   tools/stage-web.sh /tmp/preview
# gives a complete local preview (including web/pkg/ when it was built).
# For every demo mode this copies bundle.json, response.json, report.json and
# the saved repair rounds from demo/<mode>/ (bundle, response and repairs from
# run/) into <dir>/demo/<mode>/, and writes repairs.json: the manifest the page
# reads so it never probes for a file that is not there.
#
# Runs on macOS's bash 3.2 as well as bash 5: no mapfile, no associative
# arrays, no case conversion, and no expansion of an empty array under set -u.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
dir="${1:-web}"

# Absolute form of dir, whether or not it exists yet.
if [ -d "$dir" ]; then
  target="$(cd "$dir" && pwd)"
else
  case "$dir" in
    /*) target="$dir" ;;
    *) target="$PWD/$dir" ;;
  esac
fi

web="$root/web"
web_abs="$(cd "$web" && pwd)"

if [ "$target" != "$web_abs" ]; then
  mkdir -p "$target"
  cp -R "$web/." "$target/"
fi

for mode in transcript story drift drift-max absence; do
  run="$root/demo/$mode/run"
  report="$root/demo/$mode/report.json"
  dest="$target/demo/$mode"

  # Check the whole mode before touching dest: a refused mode stages nothing.
  for required in bundle.json response.json; do
    if [ ! -f "$run/$required" ]; then
      echo "stage-web: missing $run/$required (the recorded run is incomplete)" >&2
      exit 1
    fi
  done
  if [ ! -f "$report" ]; then
    echo "stage-web: missing $report (the recorded report is missing)" >&2
    exit 1
  fi

  repairs=()
  repair_count=0
  for file in "$run"/repair-*.json; do
    [ -e "$file" ] || continue
    name="$(basename "$file")"
    round="${name#repair-}"
    round="${round%.json}"
    case "$round" in
      ''|*[!0-9]*)
        echo "stage-web: $run/$name is not named repair-<digits>.json; rename it to repair-<round>.json (round 2 or later)" >&2
        exit 1
        ;;
    esac
    normalized="$round"
    while [ "${#normalized}" -gt 1 ] && [ "${normalized#0}" != "$normalized" ]; do
      normalized="${normalized#0}"
    done
    if [ "$normalized" != "$round" ]; then
      echo "stage-web: $run/$name has a leading zero; rename it to repair-$normalized.json (round 2 or later)" >&2
      exit 1
    fi
    if [ "${#normalized}" -eq 1 ] && [ "$normalized" -lt 2 ]; then
      echo "stage-web: $run/$name names round $normalized, but round 1 is the original audit (response.json); repairs start at round 2, so rename it to repair-2.json or later" >&2
      exit 1
    fi
    repairs[$repair_count]="$name"
    repair_count=$((repair_count + 1))
  done

  # Numeric order: repair-10.json comes after repair-9.json. POSIX sort
  # options only, then read back line by line (no mapfile in bash 3.2).
  if [ "$repair_count" -gt 1 ]; then
    sorted="$(printf '%s\n' "${repairs[@]}" | sort -t- -k2,2n)"
    repairs=()
    new_count=0
    while IFS= read -r name; do
      [ -n "$name" ] || continue
      repairs[$new_count]="$name"
      new_count=$((new_count + 1))
    done <<EOF
$sorted
EOF
    repair_count="$new_count"
  fi

  mkdir -p "$dest"
  rm -f "$dest"/repair-*.json "$dest"/repairs.json "$dest"/report.json
  cp "$run/bundle.json" "$run/response.json" "$dest/"
  cp "$report" "$dest/report.json"
  i=0
  while [ "$i" -lt "$repair_count" ]; do
    cp "$run/${repairs[$i]}" "$dest/"
    i=$((i + 1))
  done

  json="["
  separator=""
  i=0
  while [ "$i" -lt "$repair_count" ]; do
    json+="$separator\"${repairs[$i]}\""
    separator=","
    i=$((i + 1))
  done
  json+="]"
  printf '%s\n' "$json" > "$dest/repairs.json"

  if [ "$repair_count" -eq 0 ]; then
    echo "$mode: no repair rounds"
  elif [ "$repair_count" -eq 1 ]; then
    echo "$mode: 1 repair round (${repairs[0]})"
  else
    list=""
    i=0
    while [ "$i" -lt "$repair_count" ]; do
      if [ -z "$list" ]; then
        list="${repairs[$i]}"
      else
        list="$list, ${repairs[$i]}"
      fi
      i=$((i + 1))
    done
    echo "$mode: $repair_count repair rounds ($list)"
  fi
done
=== END FILE ===

Notes for the reviewer:

- I checked these foreground/background pairs in both palettes: `--fg` on `--bg`/`--panel`, `--muted` on `--panel`, `--accent` on `--panel`, `--accent-fg` on `--accent`, each tile foreground on its tile background (`verified`, `contradicted`, `notrun`, secondary), and `--mark-fg` on `--mark-bg`. The tile labels and numbers use the tile foregrounds, so verdict meaning is never carried by color alone.
- The quote-marking code is presentation only. It mirrors `normalize_whitespace`, `contains_on_token_boundary` and `strip_line_number_prefixes` from `crates/core/src/verify.rs`; I used `/[\p{Alphabetic}\p{N}]/u` for Rust's `is_alphanumeric` (closer than `[\p{L}\p{N}]`, though exotic combining marks could still differ).
- `tools/stage-web.sh` now stages `report.json` and avoids empty-array expansion under `set -u`; the Pages workflow needed no change.
