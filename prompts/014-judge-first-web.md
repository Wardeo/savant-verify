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
