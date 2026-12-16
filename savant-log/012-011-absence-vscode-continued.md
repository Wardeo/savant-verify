# Savant exchange 012: 011-absence-vscode-continued

- When (UTC): 2026-12-16T17:52:27+00:00
- Model: subq-savant-1.4
- HTTP: 200
- Seconds: 236.3
- finish_reason: stop
- Usage: `{"prompt_tokens": 75107, "completion_tokens": 11727, "total_tokens": 86834, "prompt_tokens_details": {"cached_tokens": 0}, "completion_tokens_details": {"reasoning_tokens": 7812}}`
- Timing: `{"first_reasoning_s": 177.07, "first_content_s": 177.07, "total_s": 236.3}`
- Files written from reply: vscode/extension.js, vscode/package.json, vscode/README.md

## Prompt

Bring the **absence** mode to the VS Code extension. The mode's full specification is the attached `prompts/008-absence.md`; its **Security** and **User experience** sections apply here too. The bar is very high: contest judges and security engineers will install this extension.

The core, the CLI, the WebAssembly bindings (`crates/web/src/lib.rs`) and the browser app (`web/app.js`) are done, reviewed and tested; they are attached. Use the bindings as they are. **Change only `vscode/extension.js`, `vscode/package.json` and `vscode/README.md`.** Do not change any Rust, any file under `web/` or `demo/`, or `vscode/test/suite.js`.

`vscode/test/suite.js` is the acceptance test. It runs the packaged extension in a real VS Code. Its existing 52 checks must keep passing, and its `absenceChecks` and `absenceAuditChecks` functions (14 checks) describe exactly what this work must do. Read them first.

## The bindings you will call

All take and return JSON strings; errors are thrown as `Error` with a plain message.

- `absence_prepare(inputs_json, skipped_json, nonce, max_input_tokens, allow_truncate, max_occurrences)` returns `{ bundle, messages, estimated_tokens, claims, scans, claims_errors }`. `inputs_json` is the same shape as for `prepare` (one file has role `claims`, the rest `evidence`). `skipped_json` is a JSON array of `{ path, role, reason }` for files the extension could not read. Claims errors are returned as `[{ line, message }]` (1-based lines), not thrown. Only a record over the token budget throws.
- `absence_finish(bundle_json, api_response_json, max_occurrences)` returns the report.
- `absence_repair_messages(bundle_json, prior_messages_json, prior_reply_content, report_json, max_occurrences)` returns `{ messages }`, where `messages` is `null` when no repair round is needed.
- `absence_merge_round(bundle_json, report_json, round, api_response_json, max_occurrences)` returns the merged report.
- `absence_replay_run(bundle_json, response_json, repairs_json, max_occurrences)` replays a saved run offline. `replay_run` refuses absence bundles (review row R41).
- `absence_view(report_json, json_path)` returns the display model the CLI and browser render: summary, status, complete, incomplete_reasons, scope, skipped, beyond_terms, coverage_notes, run_notes, passes, see_all, what_this_proves, and `claims[]` with id, verdict, verdict_label, statement, headline, reasons, accounting, terms, groups (each with title and items of place, stance, note, quote), unaccounted, searched_for, explanation, history, caveat and warning.
- `absence_render_markdown(report_json)` returns the Markdown report.

An absence bundle has `mode: "absence"`. The report's claims have `id`, `verdict` (`PROVEN_ABSENT`, `FOUND`, `CONTESTED`, `NOT_RUN`), `statement` and `round`; `report.totals.repaired` counts claims whose verdict is not `NOT_RUN` and whose round is above 1. A saved run's `response.json` carries `meta.max_occurrences` (default 300), and replay must use that value. Claims in the claims file are `## <ID> <statement>` headings, the ID being the first whitespace-separated token after `## `, each followed by a `terms:` line.

## What to build

1. **Audit…**: add `absence` to the existing mode quick-pick. It asks for exactly one claims file, then for the evidence files or folders.
   - Read files with the extension's existing collection code. A file that is too large, contains a NUL byte, cannot be read or is not valid UTF-8 is not silently decoded: it is listed in `skipped_json` and, as in the CLI (R32, R38) and the browser (R40), **the run is refused before any call**. Show one error saying how many files could not be read, naming the reasons, ending with "Savant was not called", and saying what to do next.
   - Claims errors become diagnostics on the claims file at their lines, each message starting `Claims file: `, plus one error message saying Savant was not called. No truncation offer: an absence proof needs the whole record, so over budget is an error that says so.
   - Then the same API-key check, streaming, progress, cancel and `prompt_cache_key` = nonce as the other modes, then `absence_finish`, then the repair rounds (`savantVerify.repairRounds`) with `absence_repair_messages` and `absence_merge_round`. Offer to save the run in the same folder layout as the other modes (`bundle.json`, `response.json` with `meta.max_occurrences`, `repair-N.json` from round 2 upward), so Open Saved Run… can replay it.
   - Add a `savantVerify.maxOccurrences` setting (number, default 300, minimum 1).
2. **Open Saved Run…**: if `bundle.mode === "absence"`, replay with `absence_replay_run` and the saved cap.
3. **Findings**: one diagnostic per claim, on its `## <ID>` heading line in the claims file. FOUND is an Error, PROVEN ABSENT is Information, CONTESTED and NOT RUN are Warnings. The message starts `<verdict label>: <statement>`, where the labels are `FOUND`, `PROVEN ABSENT`, `CONTESTED` and `NOT RUN`, then the headline and the accounting, and ends with `(repaired in round N)` when a claim's verdict came from a repair round.
   - **R9 applies**: findings go on the workspace claims file only if its text is identical to what Savant read; otherwise on the extension's existing read-only bundled copy (scheme `savant-verify-bundle`).
   - **R10 applies**: every one-line message passes through the existing sanitizer, so line breaks show as `↵` and control or bidi characters never appear raw.
4. **Report panel**: open the existing webview panel with an absence view built only from `absence_view`, one card per claim, verdict first, with the same content the browser shows (verdict chip with a text label, statement, headline, accounting, the groups of places with quotes, unaccounted places capped at 50 with the `see_all` note, warnings, caveat, and every NOT RUN reason), plus the Markdown from `absence_render_markdown`. The extension never decides a verdict.
5. **`vscode/README.md`**: document absence Audit…, Open Saved Run… for absence runs, and the new setting.

## Security (non-negotiable)

- In the webview, every outside string goes in with `textContent` or `createTextNode` after the webview's existing `visible()` sanitizer: never `innerHTML`, `insertAdjacentHTML`, `outerHTML` or `document.write`. Do not loosen the webview's Content-Security-Policy; no new network origins, no inline scripts, no eval, no third-party code.
- The API key stays in VS Code's secret storage and memory only: never logged, shown, written to a saved run, or sent anywhere but `api.subq.ai`.
- Hostile input must not hang the editor: cap long lists with "N more", and build them with a `DocumentFragment`.

## User experience (non-negotiable)

- Plain words. Every error says what to do next.
- The webview is keyboard reachable, headings are in order, and verdicts never rely on color alone.
- The transcript, drift and story modes behave exactly as before.

Return complete files for everything you change. Keep `extension.js` plain modern JavaScript with no build step and no new dependencies.


Context files sent: prompts/008-absence.md, docs/ABSENCE.md, docs/REVIEW-LOG.md, crates/web/src/lib.rs, vscode/extension.js, vscode/package.json, vscode/README.md, vscode/test/suite.js, web/app.js

## Reply

I'll implement absence mode in the VS Code extension. Only `vscode/extension.js`, `vscode/package.json` and `vscode/README.md` change.

Key design points from the acceptance test:
- Audit… must include `absence`, refuse unreadable files (via `skipped`) and claims errors before the key prompt.
- Replay must branch on `bundle.mode === "absence"`, use `meta.max_occurrences`, and publish one diagnostic per claim on its `## <ID>` heading (R9/R10).
- The panel renders only `absence_view` + `absence_render_markdown`.

=== FILE: vscode/extension.js ===
// Savant Verify for VS Code.
//
// The trust rules live in savant-verify-core, compiled to WebAssembly with
//   wasm-pack build crates/web --target nodejs --out-dir ../../vscode/wasm
// This file only moves bytes, paints the UI and publishes diagnostics.

const vscode = require("vscode");
const nodeCrypto = require("crypto");

const MODEL = "subq-savant-1.4";
const MAX_FILE_BYTES = 4 * 1024 * 1024;
const MAX_ITEMS = 60;
const SECRET_KEY = "savantVerify.apiKey";
const DEFAULT_MAX_OCCURRENCES = 300;

// Absence verdict labels, exactly as the report shows them. The label is
// always written out, so a verdict never relies on colour alone.
const ABSENCE_LABELS = {
  FOUND: "FOUND",
  PROVEN_ABSENT: "PROVEN ABSENT",
  CONTESTED: "CONTESTED",
  NOT_RUN: "NOT RUN",
};

let output;
let diagnostics;
let wasm;
let uriByPath = new Map();

// Replayed runs may come from another machine or folder. A finding is placed
// on a workspace file only when its text is exactly what Savant read;
// otherwise it goes on a read-only copy of the bundled text (review fix R9).
const BUNDLE_SCHEME = "savant-verify-bundle";
const bundledText = new Map();

function core() {
  if (!wasm) wasm = require("./wasm/savant_verify_web.js");
  return wasm;
}

function activate(context) {
  output = vscode.window.createOutputChannel("Savant Verify");
  diagnostics = vscode.languages.createDiagnosticCollection("savant-verify");
  context.subscriptions.push(output, diagnostics);
  context.subscriptions.push(
    vscode.workspace.registerTextDocumentContentProvider(BUNDLE_SCHEME, {
      provideTextDocumentContent: (uri) => bundledText.get(uri.query) || "",
    })
  );

  context.subscriptions.push(
    vscode.commands.registerCommand("savantVerify.setKey", () => setKey(context)),
    vscode.commands.registerCommand("savantVerify.audit", () => audit(context)),
    vscode.commands.registerCommand("savantVerify.replay", () => replayRun(context)),
    vscode.commands.registerCommand("savantVerify.clear", () => {
      diagnostics.clear();
      output.appendLine("Findings cleared.");
    }),
    vscode.commands.registerCommand("savantVerify.menu", showMenu)
  );

  // A status-bar entry, so every action is one click away without the
  // Command Palette.
  const button = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 100);
  button.text = "$(checklist) Savant Verify";
  button.tooltip = "Audit claims against evidence, or open a saved run";
  button.command = "savantVerify.menu";
  button.show();
  context.subscriptions.push(button);
}

async function showMenu() {
  const actions = [
    { label: "$(folder-opened) Open Saved Run…", detail: "Replay and re-check a saved run. No key needed.", command: "savantVerify.replay" },
    { label: "$(search) Audit…", detail: "Send claims and evidence to Savant, then check every citation.", command: "savantVerify.audit" },
    { label: "$(clear-all) Clear Findings", command: "savantVerify.clear" },
    { label: "$(key) Set SubQ API Key", command: "savantVerify.setKey" },
  ];
  const pick = await vscode.window.showQuickPick(actions, { title: "Savant Verify" });
  if (pick) await vscode.commands.executeCommand(pick.command);
}

function deactivate() {
  if (diagnostics) diagnostics.dispose();
}

// ---------------------------------------------------------------------------
// Second-layer display sanitizer (same character classes as docs/DESIGN.md).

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
  let afterBreak = false;
  for (const ch of input) {
    const code = ch.codePointAt(0);
    // On one line, a line break is shown as a visible "↵" and the indentation
    // after it is dropped; a tab becomes a space. Neither can fake structure,
    // and multi-line evidence stays readable (review fix R10).
    if (singleLine && afterBreak && (ch === " " || ch === "\t")) continue;
    afterBreak = false;
    if (ch === "\n" || ch === "\t") {
      if (!singleLine) pieces.push(ch);
      else if (ch === "\t") pieces.push(" ");
      else {
        pieces.push(" ↵ ");
        afterBreak = true;
      }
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

// A string from the core's view model may already carry its one-line escape
// for a line break. The R10 rule is that a break reads as ↵, never as an
// escape sequence, so that spelling is turned back into the visible mark.
function oneLine(input, maxChars = 400) {
  const text = String(input === undefined || input === null ? "" : input).replace(
    /\\u\{0a\}/gi,
    "↵"
  );
  return visible(text, maxChars);
}

function errorMessage(error) {
  if (!error) return "unknown error";
  if (typeof error === "string") return error;
  return error.message || String(error);
}

function clampRounds(value) {
  const number = Math.trunc(Number(value));
  if (!Number.isFinite(number)) return 1;
  return Math.max(0, Math.min(3, number));
}

function clampOccurrences(value) {
  const number = Math.trunc(Number(value));
  if (!Number.isFinite(number) || number < 1) return DEFAULT_MAX_OCCURRENCES;
  // The binding takes a u32.
  return Math.min(number, 0xffffffff);
}

function completionContent(completion) {
  const choice = completion && completion.choices && completion.choices[0];
  const message = choice && choice.message;
  return message && typeof message.content === "string" ? message.content : "";
}

function repairMeta(model, effort, version, completion) {
  const choice = completion && completion.choices && completion.choices[0];
  return {
    model,
    effort,
    http_status: null,
    elapsed_seconds: 0,
    version,
    finish_reason: choice && choice.finish_reason ? choice.finish_reason : null,
    usage: completion && completion.usage ? completion.usage : null,
  };
}

// A saved absence response carries the occurrence cap, so a replay uses the
// same cap the live run did.
function absenceMeta(model, effort, version, maxOccurrences, completion) {
  const choice = completion && completion.choices && completion.choices[0];
  return {
    model,
    effort,
    http_status: null,
    elapsed_seconds: 0,
    version,
    finish_reason: choice && choice.finish_reason ? choice.finish_reason : null,
    usage: completion && completion.usage ? completion.usage : null,
    max_occurrences: maxOccurrences,
  };
}

function savedMaxOccurrences(responseText) {
  try {
    const saved = JSON.parse(responseText);
    const value = Number(saved && saved.meta ? saved.meta.max_occurrences : NaN);
    if (Number.isFinite(value) && value >= 1) return Math.trunc(value);
  } catch {
    // A bad saved response is the core's to report; the default cap is fine.
  }
  return DEFAULT_MAX_OCCURRENCES;
}

function extensionVersion(context) {
  if (context && context.extension && context.extension.packageJSON) {
    return context.extension.packageJSON.version || "unknown";
  }
  return "unknown";
}

// ---------------------------------------------------------------------------
// API key

async function setKey(context) {
  const value = await vscode.window.showInputBox({
    password: true,
    prompt: "SubQ API key (stored in VS Code Secret Storage, never in settings)",
    placeHolder: "subq-…",
    ignoreFocusOut: true,
  });
  if (value === undefined) return;

  if (value.trim() === "") {
    await context.secrets.delete(SECRET_KEY);
    vscode.window.showInformationMessage("Savant Verify: API key removed.");
    return;
  }
  await context.secrets.store(SECRET_KEY, value.trim());
  vscode.window.showInformationMessage("Savant Verify: API key saved to Secret Storage.");
}

// ---------------------------------------------------------------------------
// Reading files
//
// `skipped` is only passed in absence mode. There, a file that cannot be read
// is not silently dropped: it is recorded with a reason and a cause, and the
// run is refused before any call, exactly as the CLI does (R32, R38).

async function collectFiles(uris, role, uriMap, skipped = null) {
  const files = [];
  for (const uri of uris) {
    const relative = vscode.workspace.asRelativePath(uri, false);
    let stat;
    try {
      stat = await vscode.workspace.fs.stat(uri);
    } catch (error) {
      output.appendLine(`Skipped ${relative}: ${errorMessage(error)}`);
      if (skipped) {
        skipped.push({
          path: relative,
          reason: `could not be read (${errorMessage(error)})`,
          cause: "unreadable",
        });
      }
      continue;
    }
    if (stat.type === vscode.FileType.Directory) {
      await walkDirectory(uri, role, files, uriMap, skipped);
    } else if (stat.type === vscode.FileType.File) {
      await addFile(uri, role, files, uriMap, skipped);
    } else if (skipped) {
      skipped.push({
        path: relative,
        reason: "is not a regular file (a symlink or a special file)",
        cause: "unreadable",
      });
    }
  }
  return dedupe(files);
}

async function walkDirectory(uri, role, files, uriMap, skipped = null) {
  let entries;
  try {
    entries = await vscode.workspace.fs.readDirectory(uri);
  } catch (error) {
    output.appendLine(`Skipped folder ${uri.fsPath}: ${errorMessage(error)}`);
    if (skipped) {
      skipped.push({
        path: vscode.workspace.asRelativePath(uri, false),
        reason: `could not be read (${errorMessage(error)})`,
        cause: "unreadable",
      });
    }
    return;
  }
  for (const [name, type] of entries) {
    const child = vscode.Uri.joinPath(uri, name);
    if (type === vscode.FileType.Directory) {
      await walkDirectory(child, role, files, uriMap, skipped);
    } else if (type === vscode.FileType.File) {
      await addFile(child, role, files, uriMap, skipped);
    } else if (skipped) {
      skipped.push({
        path: vscode.workspace.asRelativePath(child, false),
        reason: "is not a regular file (a symlink or a special file)",
        cause: "unreadable",
      });
    }
  }
}

async function addFile(uri, role, files, uriMap, skipped = null) {
  const relative = vscode.workspace.asRelativePath(uri, false);
  let stat;
  try {
    stat = await vscode.workspace.fs.stat(uri);
  } catch (error) {
    output.appendLine(`Skipped ${relative} (${role}): ${errorMessage(error)}`);
    if (skipped) {
      skipped.push({
        path: relative,
        reason: `could not be read (${errorMessage(error)})`,
        cause: "unreadable",
      });
    }
    return;
  }
  if (stat.size > MAX_FILE_BYTES) {
    output.appendLine(`Skipped ${relative} (${role}): larger than 4 MiB.`);
    if (skipped) {
      skipped.push({ path: relative, reason: "larger than 4 MiB", cause: "too-large" });
    }
    return;
  }

  let bytes;
  if (skipped) {
    try {
      bytes = await vscode.workspace.fs.readFile(uri);
    } catch (error) {
      output.appendLine(`Skipped ${relative} (${role}): ${errorMessage(error)}`);
      skipped.push({
        path: relative,
        reason: `could not be read (${errorMessage(error)})`,
        cause: "unreadable",
      });
      return;
    }
  } else {
    bytes = await vscode.workspace.fs.readFile(uri);
  }

  const buffer = Buffer.from(bytes);
  if (buffer.includes(0)) {
    output.appendLine(`Skipped ${relative} (${role}): contains a NUL byte (looks binary).`);
    if (skipped) {
      skipped.push({
        path: relative,
        reason: "contains a NUL byte (looks binary)",
        cause: "nul-byte",
      });
    }
    return;
  }

  let text;
  if (skipped) {
    try {
      // fatal: invalid UTF-8 is reported, never silently decoded to U+FFFD.
      // ignoreBOM keeps the text exactly what the CLI would read.
      text = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(buffer);
    } catch {
      output.appendLine(`Skipped ${relative} (${role}): not valid UTF-8 text.`);
      skipped.push({ path: relative, reason: "is not valid UTF-8 text", cause: "not-utf8" });
      return;
    }
  } else {
    text = buffer.toString("utf8");
  }

  files.push({ path: relative, text });
  uriMap.set(relative, uri);
}

function dedupe(files) {
  const seen = new Set();
  const out = [];
  for (const file of files) {
    if (seen.has(file.path)) continue;
    seen.add(file.path);
    out.push(file);
  }
  return out;
}

function dedupeSkips(skipped) {
  const seen = new Set();
  const out = [];
  for (const entry of skipped) {
    const key = `${entry.path}\u0000${entry.cause}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(entry);
  }
  return out;
}

// ---------------------------------------------------------------------------
// Streaming the audit call

async function streamCompletion(
  baseUrl,
  apiKey,
  model,
  effort,
  messages,
  signal,
  progress,
  promptCacheKey
) {
  const startedAt = Date.now();
  let answer = "";
  let reasoningChars = 0;
  let finishReason = null;
  let usage = null;

  try {
    const response = await fetch(`${baseUrl}/chat/completions`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${apiKey}`,
      },
      body: JSON.stringify({
        model,
        messages,
        stream: true,
        reasoning_effort: effort,
        prompt_cache_key: promptCacheKey,
      }),
      signal,
    });

    if (!response.ok) {
      const detail = await safeErrorText(response);
      return {
        error: `HTTP ${response.status} ${response.statusText}${detail ? `: ${detail}` : ""}`,
      };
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

        const seconds = Math.round((Date.now() - startedAt) / 1000);
        progress.report({
          message: `${seconds}s · ${reasoningChars} reasoning chars · ${answer.length} answer chars`,
        });
      }
    }

    return {
      completion: {
        model,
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
    return { error: errorMessage(error) };
  }
}

async function safeErrorText(response) {
  try {
    const text = await response.text();
    if (!text) return "";
    try {
      const parsed = JSON.parse(text);
      const message = parsed?.error?.message ?? parsed?.error ?? parsed?.message;
      if (typeof message === "string") return visible(message, 300);
    } catch {
      // Not JSON.
    }
    return visible(text, 300);
  } catch {
    return "";
  }
}

// ---------------------------------------------------------------------------
// Audit command

async function audit(context) {
  const modePick = await vscode.window.showQuickPick(
    [
      { label: "transcript", description: "Agent transcript vs git log, PR records, CI logs" },
      { label: "drift", description: "Design docs, ADRs, README vs source code" },
      { label: "story", description: "Definition of Done vs PR diffs, reviews, CI logs" },
      { label: "absence", description: "Prove negative claims over a whole record" },
    ],
    { placeHolder: "Audit mode" }
  );
  if (!modePick) return;
  const isAbsence = modePick.label === "absence";

  const claimsUris = await vscode.window.showOpenDialog({
    canSelectFiles: true,
    canSelectFolders: !isAbsence,
    canSelectMany: !isAbsence,
    openLabel: isAbsence ? "Select the claims file" : "Select claims files or folders",
  });
  if (!claimsUris || claimsUris.length === 0) return;

  const evidenceUris = await vscode.window.showOpenDialog({
    canSelectFiles: true,
    canSelectFolders: true,
    canSelectMany: true,
    openLabel: "Select evidence files or folders",
  });
  if (!evidenceUris || evidenceUris.length === 0) return;

  uriByPath = new Map();
  output.appendLine(`--- Audit (${modePick.label}) ---`);
  const skipped = [];
  const claims = await collectFiles(claimsUris, "claims", uriByPath, isAbsence ? skipped : null);
  const evidence = await collectFiles(evidenceUris, "evidence", uriByPath, isAbsence ? skipped : null);
  output.appendLine(`Loaded ${claims.length} claims file(s) and ${evidence.length} evidence file(s).`);

  if (isAbsence) {
    await auditAbsence(context, claims, evidence, skipped);
    return;
  }

  if (claims.length === 0 || evidence.length === 0) {
    vscode.window.showErrorMessage(
      "Savant Verify: need at least one claims file and one evidence file after skips."
    );
    return;
  }

  const apiKey = await context.secrets.get(SECRET_KEY);
  if (!apiKey) {
    const choice = await vscode.window.showWarningMessage(
      "Savant Verify: no SubQ API key stored.",
      "Set key"
    );
    if (choice === "Set key") await setKey(context);
    return;
  }

  const config = vscode.workspace.getConfiguration("savantVerify");
  const model = String(config.get("model", MODEL));
  const effort = String(config.get("effort", "high"));
  const maxTokens = Number(config.get("maxInputTokens", 3600000)) || 3600000;
  const repairRounds = clampRounds(config.get("repairRounds", 1));
  const baseUrl = String(config.get("baseUrl", "https://api.subq.ai/v1")).replace(/\/+$/, "");

  const inputsJson = JSON.stringify([
    ...claims.map((file) => ({ role: "claims", path: file.path, text: file.text })),
    ...evidence.map((file) => ({ role: "evidence", path: file.path, text: file.text })),
  ]);
  const nonce = nodeCrypto.randomBytes(6).toString("hex");

  let preparedJson;
  try {
    preparedJson = core().prepare(modePick.label, inputsJson, nonce, maxTokens, false, MAX_ITEMS);
  } catch (error) {
    const message = errorMessage(error);
    if (!/over budget/i.test(message)) {
      vscode.window.showErrorMessage(`Savant Verify: ${message}`);
      return;
    }
    const choice = await vscode.window.showWarningMessage(
      `Savant Verify: ${message}`,
      "Allow truncation",
      "Cancel"
    );
    if (choice !== "Allow truncation") return;
    try {
      preparedJson = core().prepare(modePick.label, inputsJson, nonce, maxTokens, true, MAX_ITEMS);
    } catch (secondError) {
      vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(secondError)}`);
      return;
    }
  }

  const prepared = JSON.parse(preparedJson);
  output.appendLine(
    `Bundle: ${prepared.bundle.files.length} file(s), ~${prepared.estimated_tokens} tokens.`
  );
  for (const truncation of prepared.bundle.truncations || []) {
    output.appendLine(
      `Truncated ${truncation.file_id} ${truncation.path}: kept ${truncation.kept_lines} of ${truncation.original_lines} lines.`
    );
  }

  const bundleJson = JSON.stringify(prepared.bundle);
  const controller = new AbortController();
  let outcome;
  try {
    outcome = await vscode.window.withProgress(
      {
        location: vscode.ProgressLocation.Notification,
        title: "Savant is auditing…",
        cancellable: true,
      },
      (progress, token) => {
        token.onCancellationRequested(() => controller.abort());
        return streamCompletion(
          baseUrl,
          apiKey,
          model,
          effort,
          prepared.messages,
          controller.signal,
          progress,
          nonce
        );
      }
    );
  } catch (error) {
    vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(error)}`);
    return;
  }

  if (outcome === null) {
    output.appendLine("Cancelled.");
    return;
  }

  const responseJson = JSON.stringify(
    outcome.error ? { error: outcome.error } : outcome.completion
  );

  let reportJson;
  let report;
  try {
    reportJson = core().finish(bundleJson, responseJson);
    report = JSON.parse(reportJson);
  } catch (error) {
    vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(error)}`);
    return;
  }

  const messagesForRepair = prepared.messages;
  let messages = messagesForRepair;
  let priorReplyContent = outcome.error ? "" : completionContent(outcome.completion);
  const repairDocuments = [];
  const version = extensionVersion(context);

  if (!outcome.error) {
    for (let offset = 0; offset < repairRounds; offset += 1) {
      const round = offset + 2;
      let request;
      try {
        request = JSON.parse(
          core().repair_request(
            bundleJson,
            JSON.stringify(messages),
            priorReplyContent,
            reportJson,
            MAX_ITEMS
          )
        );
      } catch (error) {
        output.appendLine(`Repair round ${round}: ${errorMessage(error)}`);
        break;
      }
      if (!request.messages) {
        output.appendLine(`Repair round ${round}: nothing left to teach.`);
        break;
      }

      messages = request.messages;
      const feedback = messages[messages.length - 1];
      const asked = (report.items || []).filter(
        (item) => item.final_verdict === "NOT_RUN"
      ).length;
      output.appendLine(`Repair round ${round}: asking about ${asked} item(s)`);

      const repairController = new AbortController();
      let repairOutcome;
      try {
        repairOutcome = await vscode.window.withProgress(
          {
            location: vscode.ProgressLocation.Notification,
            title: `Savant is repairing (round ${round})…`,
            cancellable: true,
          },
          (progress, token) => {
            token.onCancellationRequested(() => repairController.abort());
            return streamCompletion(
              baseUrl,
              apiKey,
              model,
              effort,
              messages,
              repairController.signal,
              progress,
              nonce
            );
          }
        );
      } catch (error) {
        output.appendLine(`Repair round ${round}: ${errorMessage(error)}`);
        break;
      }

      if (repairOutcome === null) {
        output.appendLine(`Repair round ${round}: cancelled.`);
        break;
      }

      const repairResponseJson = JSON.stringify(
        repairOutcome.error ? { error: repairOutcome.error } : repairOutcome.completion
      );
      try {
        reportJson = core().merge_repair(bundleJson, reportJson, round, repairResponseJson);
        report = JSON.parse(reportJson);
      } catch (error) {
        output.appendLine(`Repair round ${round}: ${errorMessage(error)}`);
        break;
      }

      repairDocuments.push([
        `repair-${round}.json`,
        {
          round,
          messages_tail: feedback ? [feedback] : [],
          response: repairOutcome.error
            ? { error: repairOutcome.error }
            : repairOutcome.completion,
          meta: repairMeta(model, effort, version, repairOutcome.completion),
        },
      ]);

      if (repairOutcome.error) {
        output.appendLine(`Repair round ${round} failed: ${repairOutcome.error}`);
        break;
      }
      priorReplyContent = completionContent(repairOutcome.completion);
    }
  } else {
    output.appendLine(`The audit call failed: ${outcome.error}`);
  }

  showReportPanel(context, reportJson, report);
  publishDiagnostics(report);

  vscode.window.showInformationMessage(
    `Savant Verify: ${report.totals.verified} verified, ${report.totals.contradicted} contradicted, ${report.totals.not_run} not run (${report.status}).`
  );
  await offerSaveRun(bundleJson, responseJson, report, repairDocuments);
}

// ---------------------------------------------------------------------------
// Absence audit

async function auditAbsence(context, claims, evidence, rawSkipped) {
  const skipped = dedupeSkips(rawSkipped);

  if (skipped.length > 0) {
    refuseUnreadable(skipped);
    return;
  }
  if (claims.length === 0) {
    vscode.window.showErrorMessage(
      "Savant Verify: no claims file was read. Pick one claims file, then run again."
    );
    return;
  }
  if (evidence.length === 0) {
    vscode.window.showErrorMessage(
      "Savant Verify: no evidence file was read. Choose the files or folders that hold the record, then run again."
    );
    return;
  }

  const config = vscode.workspace.getConfiguration("savantVerify");
  const model = String(config.get("model", MODEL));
  const effort = String(config.get("effort", "high"));
  const maxTokens = Number(config.get("maxInputTokens", 3600000)) || 3600000;
  const repairRounds = clampRounds(config.get("repairRounds", 1));
  const maxOccurrences = clampOccurrences(config.get("maxOccurrences", DEFAULT_MAX_OCCURRENCES));
  const baseUrl = String(config.get("baseUrl", "https://api.subq.ai/v1")).replace(/\/+$/, "");
  const nonce = nodeCrypto.randomBytes(6).toString("hex");

  const inputsJson = JSON.stringify([
    ...claims.map((file) => ({ role: "claims", path: file.path, text: file.text })),
    ...evidence.map((file) => ({ role: "evidence", path: file.path, text: file.text })),
  ]);

  let prepared;
  try {
    prepared = JSON.parse(
      core().absence_prepare(
        inputsJson,
        "[]",
        nonce,
        maxTokens,
        false,
        maxOccurrences
      )
    );
  } catch (error) {
    vscode.window.showErrorMessage(
      `Savant Verify: ${errorMessage(error)} An absence proof needs the whole record, so narrow the evidence (fewer or smaller files) or raise savantVerify.maxInputTokens. Savant was not called.`
    );
    return;
  }

  const claimsErrors = Array.isArray(prepared.claims_errors) ? prepared.claims_errors : [];
  if (claimsErrors.length > 0) {
    showClaimsErrors(claims[0], claimsErrors);
    return;
  }

  const apiKey = await context.secrets.get(SECRET_KEY);
  if (!apiKey) {
    const choice = await vscode.window.showWarningMessage(
      "Savant Verify: no SubQ API key stored.",
      "Set key"
    );
    if (choice === "Set key") await setKey(context);
    return;
  }

  const bundleJson = JSON.stringify(prepared.bundle);
  output.appendLine(
    `Bundle: ${prepared.bundle.files.length} file(s), ~${prepared.estimated_tokens} tokens, at most ${maxOccurrences} occurrence(s) counted per claim.`
  );

  const controller = new AbortController();
  let outcome;
  try {
    outcome = await vscode.window.withProgress(
      {
        location: vscode.ProgressLocation.Notification,
        title: "Savant is proving absence…",
        cancellable: true,
      },
      (progress, token) => {
        token.onCancellationRequested(() => controller.abort());
        return streamCompletion(
          baseUrl,
          apiKey,
          model,
          effort,
          prepared.messages,
          controller.signal,
          progress,
          nonce
        );
      }
    );
  } catch (error) {
    vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(error)}`);
    return;
  }

  if (outcome === null) {
    output.appendLine("Cancelled.");
    return;
  }

  const apiResponseJson = JSON.stringify(
    outcome.error ? { error: outcome.error } : outcome.completion
  );
  if (outcome.error) output.appendLine(`The absence call failed: ${outcome.error}`);

  let reportJson;
  let report;
  try {
    reportJson = core().absence_finish(bundleJson, apiResponseJson, maxOccurrences);
    report = JSON.parse(reportJson);
  } catch (error) {
    vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(error)}`);
    return;
  }

  const version = extensionVersion(context);
  let messages = prepared.messages;
  let priorReplyContent = outcome.error ? "" : completionContent(outcome.completion);
  const repairDocuments = [];

  if (!outcome.error) {
    for (let offset = 0; offset < repairRounds; offset += 1) {
      const round = offset + 2;
      let request;
      try {
        request = JSON.parse(
          core().absence_repair_messages(
            bundleJson,
            JSON.stringify(messages),
            priorReplyContent,
            reportJson,
            maxOccurrences
          )
        );
      } catch (error) {
        output.appendLine(`Repair round ${round}: ${errorMessage(error)}`);
        break;
      }
      if (!request.messages) {
        output.appendLine(`Repair round ${round}: nothing left to teach.`);
        break;
      }

      messages = request.messages;
      const feedback = messages[messages.length - 1];
      output.appendLine(`Repair round ${round}: asking Savant again`);

      const repairController = new AbortController();
      let repairOutcome;
      try {
        repairOutcome = await vscode.window.withProgress(
          {
            location: vscode.ProgressLocation.Notification,
            title: `Savant is repairing (round ${round})…`,
            cancellable: true,
          },
          (progress, token) => {
            token.onCancellationRequested(() => repairController.abort());
            return streamCompletion(
              baseUrl,
              apiKey,
              model,
              effort,
              messages,
              repairController.signal,
              progress,
              nonce
            );
          }
        );
      } catch (error) {
        output.appendLine(`Repair round ${round}: ${errorMessage(error)}`);
        break;
      }

      if (repairOutcome === null) {
        output.appendLine(`Repair round ${round}: cancelled.`);
        break;
      }

      const repairResponseJson = JSON.stringify(
        repairOutcome.error ? { error: repairOutcome.error } : repairOutcome.completion
      );
      try {
        reportJson = core().absence_merge_round(
          bundleJson,
          reportJson,
          round,
          repairResponseJson,
          maxOccurrences
        );
        report = JSON.parse(reportJson);
      } catch (error) {
        output.appendLine(`Repair round ${round}: ${errorMessage(error)}`);
        break;
      }

      repairDocuments.push([
        `repair-${round}.json`,
        {
          round,
          messages_tail: feedback ? [feedback] : [],
          response: repairOutcome.error
            ? { error: repairOutcome.error }
            : repairOutcome.completion,
          meta: repairMeta(model, effort, version, repairOutcome.completion),
        },
      ]);

      if (repairOutcome.error) {
        output.appendLine(`Repair round ${round} failed: ${repairOutcome.error}`);
        break;
      }
      priorReplyContent = completionContent(repairOutcome.completion);
    }
  }

  showAbsenceReportPanel(context, reportJson);
  publishAbsenceDiagnostics(report, { path: claims[0].path, text: claims[0].text });

  const totals = report.totals || {};
  vscode.window.showInformationMessage(
    `Savant Verify: ${totals.proven_absent || 0} proven absent, ${totals.found || 0} found, ${totals.contested || 0} contested, ${totals.not_run || 0} not run (${report.status}).`
  );

  const savedResponse = outcome.error
    ? {
        error: outcome.error,
        meta: absenceMeta(model, effort, version, maxOccurrences, null),
      }
    : {
        ...outcome.completion,
        meta: absenceMeta(model, effort, version, maxOccurrences, outcome.completion),
      };
  await offerSaveRun(
    bundleJson,
    JSON.stringify(savedResponse),
    report,
    repairDocuments,
    `${totals.proven_absent || 0} proven absent, ${totals.found || 0} found, ${totals.contested || 0} contested, ${totals.not_run || 0} not run`
  );
}

function refuseUnreadable(skipped) {
  const reasons = [...new Set(skipped.map((entry) => entry.reason))].join("; ");
  const names = skipped
    .slice(0, 4)
    .map((entry) => entry.path)
    .join(", ");
  const more = skipped.length > 4 ? ` and ${skipped.length - 4} more` : "";
  const plural = skipped.length === 1 ? "" : "s";
  const pronoun = skipped.length === 1 ? "it" : "them";
  vscode.window.showErrorMessage(
    `Savant Verify: ${skipped.length} file${plural} could not be read (${visible(reasons, 300)}): ${visible(names, 300)}${more}. ` +
      `Fix ${pronoun}, leave ${pronoun} out, or exclude ${pronoun}, then run again. Savant was not called.`
  );
}

function showClaimsErrors(claimsFile, errors) {
  const uri = claimsFile ? resolveUri(claimsFile.path) : null;
  if (uri) {
    const list = errors.map((entry) => {
      const line = Math.max(1, Math.trunc(Number(entry.line)) || 1);
      const diagnostic = new vscode.Diagnostic(
        new vscode.Range(line - 1, 0, line - 1, 200),
        `Claims file: ${visible(entry.message, 500)}`,
        vscode.DiagnosticSeverity.Error
      );
      diagnostic.source = "savant-verify";
      return diagnostic;
    });
    diagnostics.set(uri, list);
  }
  const plural = errors.length === 1 ? "" : "s";
  vscode.window.showErrorMessage(
    `Savant Verify: the claims file has ${errors.length} problem${plural}. Fix the marked lines, then run again. Savant was not called.`
  );
}

// ---------------------------------------------------------------------------
// Diagnostics

// For a replayed run: map each claims file to the workspace file with the same
// path only if the contents are identical; otherwise to the bundled copy.
async function mapReplayedFiles(bundle) {
  uriByPath = new Map();
  bundledText.clear();
  const normalize = (text) => text.replace(/\r\n/g, "\n");
  let copies = 0;
  for (const file of bundle.files || []) {
    if (file.role !== "claims" || typeof file.path !== "string") continue;
    const candidate = workspaceUri(file.path);
    let same = false;
    if (candidate) {
      try {
        const bytes = await vscode.workspace.fs.readFile(candidate);
        same = normalize(Buffer.from(bytes).toString("utf8")) === normalize(file.text || "");
      } catch (_) {
        same = false;
      }
    }
    if (same) {
      uriByPath.set(file.path, candidate);
    } else {
      bundledText.set(file.path, file.text || "");
      const name = file.path.split(/[\\/]/).pop() || "file";
      uriByPath.set(
        file.path,
        vscode.Uri.from({ scheme: BUNDLE_SCHEME, path: `/${name}`, query: file.path })
      );
      copies += 1;
    }
  }
  if (copies > 0) {
    output.appendLine(
      `${copies} claims file(s) are not in this workspace with the same contents; ` +
        "their findings are shown on read-only copies of the text Savant read."
    );
  }
}

function workspaceUri(path) {
  if (path && (path.startsWith("/") || /^[A-Za-z]:\\/.test(path))) {
    return vscode.Uri.file(path);
  }
  const folder = vscode.workspace.workspaceFolders && vscode.workspace.workspaceFolders[0];
  return folder ? vscode.Uri.joinPath(folder.uri, path) : null;
}

function resolveUri(path) {
  if (uriByPath.has(path)) return uriByPath.get(path);
  if (path && (path.startsWith("/") || /^[A-Za-z]:\\/.test(path))) {
    return vscode.Uri.file(path);
  }
  const folder = vscode.workspace.workspaceFolders && vscode.workspace.workspaceFolders[0];
  if (folder) return vscode.Uri.joinPath(folder.uri, path);
  return null;
}

function publishDiagnostics(report) {
  diagnostics.clear();
  const byPath = new Map();

  for (const item of report.items || []) {
    const source = item.source;
    if (!source || !source.citation) continue;
    const citation = source.citation;
    const entry = (report.file_index || []).find((file) => file.id === citation.file);
    if (!entry || entry.role !== "claims") continue;

    const line = Math.max(1, Number(citation.line_start) || 1);
    const severity =
      item.final_verdict === "CONTRADICTED"
        ? vscode.DiagnosticSeverity.Error
        : item.final_verdict === "NOT_RUN"
          ? vscode.DiagnosticSeverity.Warning
          : vscode.DiagnosticSeverity.Information;

    const firstEvidence = (item.evidence || [])[0];
    const quote =
      firstEvidence && firstEvidence.citation ? firstEvidence.citation.quote || "" : "";
    const subject = visible(item.subject, 200);
    const evidenceText = quote ? ` Evidence: "${visible(quote, 200)}"` : "";

    let message;
    if (item.final_verdict === "NOT_RUN") {
      const prefix = item.downgraded ? "NOT RUN (downgraded)" : "NOT RUN";
      message = `${prefix}: ${subject}${evidenceText}`;
      if (item.downgraded && (item.downgrade_reasons || []).length > 0) {
        message += ` Reasons: ${item.downgrade_reasons
          .map((reason) => visible(reason, 200))
          .join("; ")}`;
      }
    } else {
      message = `${item.final_verdict}: ${subject}${evidenceText}`;
    }

    if (item.round > 1 && item.final_verdict !== "NOT_RUN") {
      message += ` (repaired in round ${item.round})`;
    }
    if (item.final_verdict === "NOT_RUN" && item.missing_evidence) {
      message += ` To settle: ${visible(item.missing_evidence, 200)}`;
    }

    const uri = resolveUri(entry.path);
    if (!uri) continue;

    const range = new vscode.Range(line - 1, 0, line - 1, 200);
    const diagnostic = new vscode.Diagnostic(range, message, severity);
    diagnostic.source = "savant-verify";
    const key = uri.toString();
    const list = byPath.get(key) || { uri, diagnostics: [] };
    list.diagnostics.push(diagnostic);
    byPath.set(key, list);
  }

  for (const { uri, diagnostics: list } of byPath.values()) {
    diagnostics.set(uri, list);
  }
  output.appendLine(`Published ${[...byPath.values()].reduce((n, e) => n + e.diagnostics.length, 0)} finding(s).`);
}

// The line of each claim's `## <ID>` heading, 1-based, first heading wins.
function claimHeadingLines(claimsText) {
  const lines = new Map();
  String(claimsText || "")
    .split("\n")
    .forEach((line, index) => {
      if (!line.startsWith("## ")) return;
      const id = line.slice(3).trim().split(/\s+/)[0];
      if (id && !lines.has(id)) lines.set(id, index + 1);
    });
  return lines;
}

// One finding per absence claim, on its heading line in the claims file (or
// the read-only bundled copy, already resolved by mapReplayedFiles). FOUND is
// an error, CONTESTED and NOT RUN are warnings, PROVEN ABSENT is information.
function publishAbsenceDiagnostics(report, claimsFile) {
  if (!report || !claimsFile) return;
  const uri = resolveUri(claimsFile.path);
  if (!uri) return;

  const heading = claimHeadingLines(claimsFile.text);
  const viewById = new Map();
  try {
    const view = JSON.parse(core().absence_view(JSON.stringify(report)));
    for (const claim of view.claims || []) viewById.set(claim.id, claim);
  } catch {
    // The message is still useful without the view's headline.
  }

  const list = [];
  for (const claim of report.claims || []) {
    const line = heading.get(claim.id);
    if (!line) continue;
    const label = ABSENCE_LABELS[claim.verdict] || "NOT RUN";
    const severity =
      claim.verdict === "FOUND"
        ? vscode.DiagnosticSeverity.Error
        : claim.verdict === "PROVEN_ABSENT"
          ? vscode.DiagnosticSeverity.Information
          : vscode.DiagnosticSeverity.Warning;

    const fromView = viewById.get(claim.id) || {};
    let message = `${label}: ${visible(claim.statement, 400)}`;
    if (fromView.headline) message += ` ${oneLine(fromView.headline, 400)}`;
    if (fromView.accounting) message += ` ${oneLine(fromView.accounting, 120)}`;
    if (claim.verdict !== "NOT_RUN" && Number(claim.round) > 1) {
      message += ` (repaired in round ${Math.trunc(Number(claim.round))})`;
    }

    const diagnostic = new vscode.Diagnostic(
      new vscode.Range(line - 1, 0, line - 1, 200),
      message,
      severity
    );
    diagnostic.source = "savant-verify";
    list.push(diagnostic);
  }

  diagnostics.set(uri, list);
  output.appendLine(`Published ${list.length} absence finding(s).`);
}

// ---------------------------------------------------------------------------
// Report webview

function createReportPanel(context, title) {
  const panel = vscode.window.createWebviewPanel(
    "savantVerifyReport",
    title,
    vscode.ViewColumn.Active,
    { enableScripts: true, retainContextWhenHidden: true }
  );
  context.subscriptions.push(panel);
  const nonce = nodeCrypto.randomBytes(16).toString("base64");
  panel.webview.html = webviewHtml(nonce);
  return panel;
}

function showReportPanel(context, reportJson, report) {
  const panel = createReportPanel(context, "Savant Verify Report");

  let markdown = "";
  try {
    markdown = core().render_markdown(reportJson);
  } catch {
    markdown = "";
  }

  const listener = panel.webview.onDidReceiveMessage((message) => {
    if (message && message.type === "ready") {
      panel.webview.postMessage({ type: "report", report, markdown });
    }
  });
  panel.onDidDispose(() => listener.dispose());
}

// The absence panel renders only the core's view model and Markdown; the
// extension never writes a sentence of its own about a verdict.
function showAbsenceReportPanel(context, reportJson) {
  const panel = createReportPanel(context, "Savant Verify Absence Report");

  let view = null;
  let markdown = "";
  try {
    view = JSON.parse(core().absence_view(reportJson));
  } catch {
    view = null;
  }
  try {
    markdown = core().absence_render_markdown(reportJson);
  } catch {
    markdown = "";
  }

  const listener = panel.webview.onDidReceiveMessage((message) => {
    if (message && message.type === "ready") {
      panel.webview.postMessage({ type: "absence", view, markdown });
    }
  });
  panel.onDidDispose(() => listener.dispose());
}

// String.raw keeps the script's backslashes intact; the inline script uses no
// template literals, so `${nonce}` below is the only interpolation.
function webviewHtml(nonce) {
  return String.raw`<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'nonce-${nonce}'; script-src 'nonce-${nonce}';" />
<title>Savant Verify Report</title>
<style nonce="${nonce}">
  body {
    font-family: var(--vscode-font-family);
    color: var(--vscode-foreground);
    background: var(--vscode-editor-background);
    padding: 1rem 1.5rem;
    line-height: 1.5;
  }
  h1 { font-size: 1.4rem; }
  h2 { font-size: 1.1rem; margin-top: 1.5rem; border-bottom: 1px solid var(--vscode-panel-border); padding-bottom: 0.25rem; }
  h3 { font-size: 1rem; }
  .counts { font-weight: bold; }
  .status { font-weight: bold; }
  .banner {
    border: 1px solid var(--vscode-errorForeground);
    background: var(--vscode-inputValidation-errorBackground);
    padding: 0.5rem 0.75rem;
    margin: 0.75rem 0;
  }
  .banner-title { font-weight: bold; margin: 0 0 0.25rem; letter-spacing: 0.06em; }
  .item { border-left: 4px solid var(--vscode-panel-border); padding: 0.25rem 0 0.25rem 0.75rem; margin: 0.75rem 0; }
  .verdict { font-weight: bold; }
  .citation { margin: 0.5rem 0 0.5rem 0.75rem; }
  .citation-head { font-family: var(--vscode-editor-font-family); margin: 0.25rem 0; }
  pre.quote {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    background: var(--vscode-textCodeBlock-background);
    padding: 0.5rem;
    border-radius: 4px;
    margin: 0.25rem 0;
  }
  .check-reasons { color: var(--vscode-errorForeground); }
  details { margin-top: 1.5rem; }
  summary { cursor: pointer; font-weight: bold; }
  pre#markdown { white-space: pre-wrap; overflow-wrap: anywhere; font-size: 0.85rem; }

  /* Absence */
  .verdict-chip {
    display: inline-block;
    font-weight: bold;
    border: 1px solid currentColor;
    border-radius: 3px;
    padding: 0 0.35rem;
    margin-right: 0.35rem;
  }
  .absence-card { border-left-width: 6px; }
  .absence-sentence { font-weight: bold; }
  .accounting { font-family: var(--vscode-editor-font-family); }
  .where { font-family: var(--vscode-editor-font-family); margin: 0.25rem 0; }
  .stance { font-weight: bold; }
  .mention-note { margin: 0.15rem 0; }
  blockquote.absence-quote {
    margin: 0.5rem 0 0.5rem 0.75rem;
    padding-left: 0.5rem;
    border-left: 2px solid var(--vscode-panel-border);
  }
  .more { font-style: italic; }
</style>
</head>
<body>
<h1>Savant Verify</h1>
<main id="root" aria-live="polite"></main>
<details id="markdown-details" hidden>
  <summary>Full Markdown report</summary>
  <pre id="markdown"></pre>
</details>
<script nonce="${nonce}">
(function () {
  var vscode = acquireVsCodeApi();
  var root = document.getElementById("root");
  var markdownDetails = document.getElementById("markdown-details");
  var markdown = document.getElementById("markdown");
  var REASON_CAP = 200;
  var QUOTE_CAP = 50;
  var UNACCOUNTED_CAP = 50;

  function el(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = text;
    return node;
  }

  function isBidi(code) {
    return code === 0x061c || code === 0x200e || code === 0x200f ||
      (code >= 0x202a && code <= 0x202e) || (code >= 0x2066 && code <= 0x2069);
  }
  function isZeroWidth(code) {
    return (code >= 0x200b && code <= 0x200d) || code === 0x2060 || code === 0xfeff;
  }

  function visible(input, maxChars, singleLine) {
    if (typeof input !== "string") return "";
    if (maxChars === undefined) maxChars = 400;
    if (singleLine === undefined) singleLine = true;
    var pieces = [];
    for (var ch of input) {
      var code = ch.codePointAt(0);
      if (ch === "\n" || ch === "\t") {
        pieces.push(singleLine ? "\\u{" + code.toString(16).toUpperCase().padStart(2, "0") + "}" : ch);
        continue;
      }
      if (code <= 0x1f || (code >= 0x7f && code <= 0x9f)) {
        pieces.push("\\u{" + code.toString(16).toUpperCase().padStart(2, "0") + "}");
      } else if (isBidi(code) || isZeroWidth(code) || (code >= 0xe0000 && code <= 0xe007f) || (code >= 0xfe00 && code <= 0xfe0f)) {
        pieces.push("\\u{" + code.toString(16).toUpperCase().padStart(code <= 0xffff ? 4 : 1, "0") + "}");
      } else {
        pieces.push(ch);
      }
    }
    var total = 0;
    pieces.forEach(function (piece) { total += Array.from(piece).length; });
    if (total <= maxChars) return pieces.join("");
    var kept = "";
    var keptChars = 0;
    for (var i = 0; i < pieces.length; i++) {
      var length = Array.from(pieces[i]).length;
      if (keptChars + length > maxChars) break;
      kept += pieces[i];
      keptChars += length;
    }
    return kept + "…[+" + (total - keptChars) + " chars]";
  }

  function verdictLabel(verdict) {
    return verdict === "NOT_RUN" ? "NOT RUN" : String(verdict || "NOT RUN");
  }

  function citationBlock(label, checked, fileIndex) {
    var wrap = el("div", "citation");
    var citation = checked.citation || {};
    var entry = (fileIndex || []).find(function (file) { return file.id === citation.file; });
    var path = entry ? entry.path : (citation.file || "?");
    var lineStart = Number(citation.line_start) || 0;
    var lineEnd = Number(citation.line_end) || 0;
    wrap.appendChild(el("p", "citation-head", label + ": " + visible(path, 120) + ":" + lineStart + "-" + lineEnd));
    if (citation.quote) {
      wrap.appendChild(el("pre", "quote", visible(citation.quote, 400, false)));
    }
    var check = checked.check;
    if (check && !check.ok) {
      var list = el("ul", "check-reasons");
      (check.reasons || []).forEach(function (reason) {
        list.appendChild(el("li", null, visible(reason, 300)));
      });
      wrap.appendChild(list);
    }
    return wrap;
  }

  function renderItem(item, fileIndex) {
    var article = el("article", "item");
    article.appendChild(el("h3", null, "[" + visible(item.id, 80) + "] " + visible(item.subject, 200)));
    var verdictText = "Verdict: " + verdictLabel(item.final_verdict);
    if (item.downgraded) verdictText += " (downgraded from " + visible(item.original_verdict || "(missing)", 80) + ")";
    article.appendChild(el("p", "verdict", verdictText));
    if (item.downgraded) {
      article.appendChild(el("p", null, "Savant said " + visible(item.original_verdict || "(missing)", 80) + "; citation check failed:"));
      var reasons = el("ul");
      (item.downgrade_reasons || []).forEach(function (reason) {
        reasons.appendChild(el("li", null, visible(reason, 300)));
      });
      article.appendChild(reasons);
    }
    if (item.source) article.appendChild(citationBlock("Source", item.source, fileIndex));
    (item.evidence || []).forEach(function (checked, index) {
      article.appendChild(citationBlock("Evidence " + (index + 1), checked, fileIndex));
    });
    if (item.explanation) {
      article.appendChild(el("p", null, "Explanation: " + visible(item.explanation, 400)));
    }
    return article;
  }

  function render(report, markdownText) {
    root.textContent = "";
    var totals = report.totals || {};
    root.appendChild(el("p", "counts",
      (totals.verified || 0) + " verified · " + (totals.contradicted || 0) + " contradicted · " +
      (totals.not_run || 0) + " not run · " + (totals.downgraded || 0) + " downgraded · " +
      (totals.repaired || 0) + " repaired"));
    root.appendChild(el("p", "status", "Run status: " + (report.status === "COMPLETE" ? "COMPLETE" : "INCOMPLETE")));
    if (report.status !== "COMPLETE") {
      var banner = el("div", "banner");
      banner.setAttribute("role", "alert");
      banner.appendChild(el("p", "banner-title", "INCOMPLETE"));
      var list = el("ul");
      (report.incomplete_reasons || []).forEach(function (reason) {
        list.appendChild(el("li", null, visible(reason, 300)));
      });
      banner.appendChild(list);
      root.appendChild(banner);
    }
    [["CONTRADICTED", "CONTRADICTED"], ["NOT_RUN", "NOT RUN"], ["VERIFIED", "VERIFIED"]].forEach(function (group) {
      var items = (report.items || []).filter(function (item) { return item.final_verdict === group[0]; });
      if (items.length === 0) return;
      var section = el("section");
      section.appendChild(el("h2", null, group[1] + " (" + items.length + ")"));
      items.forEach(function (item) { section.appendChild(renderItem(item, report.file_index || [])); });
      root.appendChild(section);
    });
    if (markdownText) {
      markdownDetails.hidden = false;
      markdown.textContent = markdownText;
    }
  }

  // Absence: every sentence comes from the core's view model. This only lays
  // it out, with textContent, capped lists and a DocumentFragment.
  function listOf(value) {
    return Array.isArray(value) ? value : [];
  }

  function absenceLabel(claim) {
    return claim && claim.verdict_label ? claim.verdict_label : "NOT RUN";
  }

  function seeAll(view) {
    return view && view.see_all ? view.see_all : "see the JSON for all";
  }

  function appendCapped(parent, tag, items, cap, maxChars, view) {
    var frag = document.createDocumentFragment();
    items.slice(0, cap).forEach(function (entry) {
      frag.appendChild(el(tag, null, visible(entry, maxChars)));
    });
    parent.appendChild(frag);
    if (items.length > cap) {
      parent.appendChild(el(tag, "more", "and " + (items.length - cap) + " more (" + visible(seeAll(view), 200) + ")"));
    }
  }

  function renderAbsenceClaim(claim, view) {
    var card = el("section", "item absence-card");
    var heading = el("h3", "absence-heading");
    heading.appendChild(el("span", "verdict-chip", visible(absenceLabel(claim), 20)));
    heading.appendChild(document.createTextNode(" [" + visible(claim.id, 80) + "] " + visible(claim.statement, 300)));
    card.appendChild(heading);

    if (claim.headline) card.appendChild(el("p", "absence-sentence", visible(claim.headline, 2000)));
    if (claim.warning) card.appendChild(el("p", "warning", visible(claim.warning, 300)));
    if (claim.accounting) card.appendChild(el("p", "accounting", visible(claim.accounting, 120)));

    var terms = listOf(claim.terms);
    if (terms.length > 0) {
      var termsLine = el("p", "terms");
      termsLine.appendChild(el("strong", null, "Terms: "));
      terms.forEach(function (term, index) {
        if (index > 0) termsLine.appendChild(document.createTextNode(", "));
        termsLine.appendChild(el("code", null, visible(term, 80)));
      });
      card.appendChild(termsLine);
    }

    var reasons = listOf(claim.reasons);
    if (reasons.length > 0) {
      card.appendChild(el("h4", null, "Why it is NOT RUN"));
      var reasonsList = el("ul", "absence-reasons");
      appendCapped(reasonsList, "li", reasons, REASON_CAP, 2000, view);
      card.appendChild(reasonsList);
    }

    listOf(claim.groups).forEach(function (group) {
      var items = listOf(group.items);
      if (items.length === 0) return;
      card.appendChild(el("h4", null, visible(group.title, 80) + " (" + items.length + ")"));
      var frag = document.createDocumentFragment();
      items.slice(0, QUOTE_CAP).forEach(function (item) {
        var quote = el("blockquote", "absence-quote");
        var where = el("p", "where");
        if (item.stance) where.appendChild(el("span", "stance", visible(item.stance, 40) + " "));
        where.appendChild(document.createTextNode(visible(item.place, 240)));
        quote.appendChild(where);
        if (item.note) quote.appendChild(el("p", "mention-note", visible(item.note, 400)));
        if (item.quote) quote.appendChild(el("pre", "quote", visible(item.quote, 600, false)));
        var problems =        var problems = listOf(item.problems);
        if (problems.length > 0) {
          var problemList = el("ul", "check-reasons");
          appendCapped(problemList, "li", problems, REASON_CAP, 600, view);
          quote.appendChild(problemList);
        }
        frag.appendChild(quote);
      });
      card.appendChild(frag);
      if (items.length > QUOTE_CAP) {
        card.appendChild(el("p", "more", "and " + (items.length - QUOTE_CAP) + " more (" + visible(seeAll(view), 200) + ")"));
      }
    });

    var unaccounted = listOf(claim.unaccounted);
    if (unaccounted.length > 0) {
      card.appendChild(el("h4", null, "Places not explained by a checked quote (" + unaccounted.length + ")"));
      var unaccountedList = el("ul");
      appendCapped(unaccountedList, "li", unaccounted, UNACCOUNTED_CAP, 240, view);
      card.appendChild(unaccountedList);
    }

    if (claim.searched_for) card.appendChild(el("p", null, visible(claim.searched_for, 500)));
    if (claim.explanation) card.appendChild(el("p", null, visible(claim.explanation, 500)));

    var history = listOf(claim.history);
    if (history.length > 0) {
      var historyDetails = el("details");
      historyDetails.appendChild(el("summary", null, "History (" + history.length + " rounds)"));
      var historyList = el("ul");
      appendCapped(historyList, "li", history, REASON_CAP, 600, view);
      historyDetails.appendChild(historyList);
      card.appendChild(historyDetails);
    }

    if (claim.caveat) card.appendChild(el("p", "caveat", visible(claim.caveat, 200)));
    return card;
  }

  function renderAbsence(view, markdownText) {
    root.textContent = "";
    if (!view || typeof view !== "object") {
      root.appendChild(el("p", null, "This report could not be shown here. The Markdown below has it."));
    } else {
      root.appendChild(el("p", "counts", visible(view.summary, 400)));
      root.appendChild(el("p", "status", "Run status: " + visible(view.status, 20)));
      if (!view.complete) {
        var banner = el("div", "banner");
        banner.setAttribute("role", "alert");
        banner.appendChild(el("p", "banner-title", "INCOMPLETE"));
        var incomplete = listOf(view.incomplete_reasons);
        if (incomplete.length > 0) {
          var incompleteList = el("ul");
          appendCapped(incompleteList, "li", incomplete, REASON_CAP, 500, view);
          banner.appendChild(incompleteList);
        }
        root.appendChild(banner);
      }
      if (view.scope) root.appendChild(el("p", null, visible(view.scope, 600)));
      if (view.beyond_terms) root.appendChild(el("p", null, visible(view.beyond_terms, 300)));

      var claims = listOf(view.claims);
      root.appendChild(el("h2", null, "Claims (" + claims.length + ")"));
      var claimFrag = document.createDocumentFragment();
      claims.forEach(function (claim) { claimFrag.appendChild(renderAbsenceClaim(claim, view)); });
      root.appendChild(claimFrag);

      var passes = listOf(view.passes);
      if (passes.length > 0) {
        root.appendChild(el("h2", null, "Repair passes"));
        var passList = el("ul");
        appendCapped(passList, "li", passes, REASON_CAP, 600, view);
        root.appendChild(passList);
      }

      if (view.coverage_notes) root.appendChild(el("p", null, visible(view.coverage_notes, 500)));

      var runNotes = listOf(view.run_notes);
      if (runNotes.length > 0) {
        root.appendChild(el("h2", null, "Run notes"));
        var notesList = el("ul");
        appendCapped(notesList, "li", runNotes, REASON_CAP, 500, view);
        root.appendChild(notesList);
      }

      var skipped = listOf(view.skipped);
      if (skipped.length > 0) {
        root.appendChild(el("h2", null, "Skipped paths (" + skipped.length + ")"));
        var skippedList = el("ul");
        appendCapped(skippedList, "li", skipped, REASON_CAP, 400, view);
        root.appendChild(skippedList);
      }

      if (view.what_this_proves) {
        root.appendChild(el("h2", null, "What this proves"));
        root.appendChild(el("p", null, visible(view.what_this_proves, 1000)));
      }
    }
    if (markdownText) {
      markdownDetails.hidden = false;
      markdown.textContent = markdownText;
    }
  }

  window.addEventListener("message", function (event) {
    var message = event.data;
    if (!message) return;
    if (message.type === "report") render(message.report, message.markdown);
    if (message.type === "absence") renderAbsence(message.view, message.markdown);
  });

  vscode.postMessage({ type: "ready" });
})();
</script>
</body>
</html>`;
}

// ---------------------------------------------------------------------------
// Saving and replaying runs

async function offerSaveRun(bundleJson, responseJson, report, repairDocuments = [], summary = null) {
  const totals = report.totals || {};
  const line =
    summary ||
    `${totals.verified} verified, ${totals.contradicted} contradicted, ${totals.not_run} not run`;
  const choice = await vscode.window.showInformationMessage(
    `Savant Verify: ${line}. Save this run?`,
    "Save run",
    "Not now"
  );
  if (choice !== "Save run") return;

  const folders = await vscode.window.showOpenDialog({
    canSelectFiles: false,
    canSelectFolders: true,
    canSelectMany: false,
    openLabel: "Save the run into this folder",
  });
  if (!folders || !folders[0]) return;

  await vscode.workspace.fs.writeFile(
    vscode.Uri.joinPath(folders[0], "bundle.json"),
    Buffer.from(bundleJson, "utf8")
  );
  await vscode.workspace.fs.writeFile(
    vscode.Uri.joinPath(folders[0], "response.json"),
    Buffer.from(responseJson, "utf8")
  );
  for (const [name, document] of repairDocuments) {
    await vscode.workspace.fs.writeFile(
      vscode.Uri.joinPath(folders[0], name),
      Buffer.from(JSON.stringify(document, null, 2), "utf8")
    );
  }
  vscode.window.showInformationMessage(`Savant Verify: saved the run to ${folders[0].fsPath}.`);
}

async function replayRun(context) {
  const folders = await vscode.window.showOpenDialog({
    canSelectFiles: false,
    canSelectFolders: true,
    canSelectMany: false,
    openLabel: "Open a saved run folder",
    defaultUri: vscode.workspace.workspaceFolders && vscode.workspace.workspaceFolders[0].uri,
  });
  if (!folders || !folders[0]) return;

  try {
    const folder = folders[0];
    const bundleText = Buffer.from(
      await vscode.workspace.fs.readFile(vscode.Uri.joinPath(folder, "bundle.json"))
    ).toString("utf8");
    const responseText = Buffer.from(
      await vscode.workspace.fs.readFile(vscode.Uri.joinPath(folder, "response.json"))
    ).toString("utf8");

    const entries = await vscode.workspace.fs.readDirectory(folder);
    const repairFiles = [];
    for (const [name, type] of entries) {
      const match = /^repair-(\d+)\.json$/.exec(name);
      if (!match || type !== vscode.FileType.File) continue;
      repairFiles.push({ number: Number(match[1]), name });
    }
    repairFiles.sort((left, right) => left.number - right.number);

    const repairs = [];
    for (const entry of repairFiles) {
      const text = Buffer.from(
        await vscode.workspace.fs.readFile(vscode.Uri.joinPath(folder, entry.name))
      ).toString("utf8");
      repairs.push(JSON.parse(text));
    }

    let bundle = null;
    try {
      bundle = JSON.parse(bundleText);
    } catch {
      bundle = null;
    }

    // An absence run has its own reply shape, so the general replay refuses
    // it (review fix R41). Its saved occurrence cap is in response.json.
    if (bundle && bundle.mode === "absence") {
      const maxOccurrences = savedMaxOccurrences(responseText);
      const reportJson = core().absence_replay_run(
        bundleText,
        responseText,
        JSON.stringify(repairs),
        maxOccurrences
      );
      const report = JSON.parse(reportJson);
      await mapReplayedFiles(bundle);
      const claimsFile = (bundle.files || []).find((file) => file.role === "claims");
      showAbsenceReportPanel(context, reportJson);
      if (claimsFile) {
        publishAbsenceDiagnostics(report, {
          path: claimsFile.path,
          text: claimsFile.text || "",
        });
      }
      return;
    }

    const reportJson = core().replay_run(bundleText, responseText, JSON.stringify(repairs));
    const report = JSON.parse(reportJson);
    await mapReplayedFiles(bundle || JSON.parse(bundleText));
    showReportPanel(context, reportJson, report);
    publishDiagnostics(report);
  } catch (error) {
    vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(error)}`);
  }
}

module.exports = { activate, deactivate };

=== END FILE ===

=== FILE: vscode/package.json ===
{
  "name": "savant-verify",
  "displayName": "Savant Verify",
  "description": "Audit claims against evidence with Savant, then check every citation with deterministic code.",
  "version": "0.1.0",
  "publisher": "wardeo",
  "license": "Apache-2.0",
  "repository": {
    "type": "git",
    "url": "https://github.com/Wardeo/savant-verify"
  },
  "engines": {
    "vscode": "^1.90.0"
  },
  "categories": [
    "Other"
  ],
  "activationEvents": [
    "onStartupFinished",
    "onCommand:savantVerify.setKey",
    "onCommand:savantVerify.audit",
    "onCommand:savantVerify.replay",
    "onCommand:savantVerify.clear"
  ],
  "main": "./extension.js",
  "files": [
    "extension.js",
    "wasm/**"
  ],
  "contributes": {
    "commands": [
      {
        "command": "savantVerify.setKey",
        "title": "Savant Verify: Set SubQ API Key"
      },
      {
        "command": "savantVerify.audit",
        "title": "Savant Verify: Audit\u2026"
      },
      {
        "command": "savantVerify.replay",
        "title": "Savant Verify: Open Saved Run\u2026"
      },
      {
        "command": "savantVerify.clear",
        "title": "Savant Verify: Clear Findings"
      },
      {
        "command": "savantVerify.menu",
        "title": "Savant Verify: Menu"
      }
    ],
    "configuration": {
      "title": "Savant Verify",
      "properties": {
        "savantVerify.model": {
          "type": "string",
          "default": "subq-savant-1.4",
          "description": "Model name sent to the SubQ API."
        },
        "savantVerify.effort": {
          "type": "string",
          "enum": [
            "low",
            "high",
            "max"
          ],
          "default": "high",
          "description": "Reasoning effort for the audit call."
        },
        "savantVerify.maxInputTokens": {
          "type": "number",
          "default": 3600000,
          "description": "Input token budget. The estimate is deliberately pessimistic: ceil(chars / 2)."
        },
        "savantVerify.repairRounds": {
          "type": "number",
          "default": 1,
          "minimum": 0,
          "maximum": 3,
          "description": "Repair rounds after the first audit (0 disables)."
        },
        "savantVerify.maxOccurrences": {
          "type": "number",
          "default": 300,
          "minimum": 1,
          "description": "Absence mode: the most places one claim's terms may occur before the claim is NOT RUN. Every occurrence is still listed in the JSON report."
        },
        "savantVerify.baseUrl": {
          "type": "string",
          "default": "https://api.subq.ai/v1",
          "description": "Base URL of the OpenAI-compatible API."
        }
      }
    }
  },
  "capabilities": {
    "untrustedWorkspaces": {
      "supported": true
    },
    "virtualWorkspaces": false
  }
}

=== END FILE ===

=== FILE: vscode/README.md ===
# Savant Verify

Audit claims against evidence with Savant, then let deterministic code check every citation. The trust rules come from `savant-verify-core`, compiled to WebAssembly; nothing is reimplemented in JavaScript.

## Commands

- **Savant Verify: Set SubQ API Key** — stores the key in VS Code Secret Storage (never in settings).
- **Savant Verify: Audit…** — pick a mode, claims files or folders, evidence files or folders, then run the audit.
- **Savant Verify: Open Saved Run…** — replay a saved `bundle.json` + `response.json` (and any `repair-N.json`) with no network call.
- **Savant Verify: Clear Findings** — clears the published diagnostics.

## Modes

- **transcript** — the agent transcript against git log, PR records and CI logs.
- **drift** — design docs, ADRs and README against the source code.
- **story** — the Definition of Done against PR diffs, reviews and CI logs.
- **absence** — negative claims over a whole record, such as "no document still calls ADR-0022 proposed".

## Absence mode

Audit… with **absence** asks for exactly one claims file, then for the evidence files or folders. A claims file is Markdown:

```
## A1 No document still calls ADR-0022 proposed
terms: ADR-0022 | Neo4j pivot
```

Each claim needs a `terms:` line right under its heading. Problems in the claims file are marked on their lines, with a message that says how to fix them; nothing is sent in that case.

The extension scans the evidence for those terms, sends the claims and the occurrence list to Savant, and then checks in code that every occurrence is covered by a real quote. Savant gives no verdict: the code decides it.

- **FOUND** is shown as an error: at least one checked quote says the thing is there.
- **CONTESTED** and **NOT RUN** are warnings. CONTESTED means the record both asserts and denies it; NOT RUN is never a pass.
- **PROVEN ABSENT** is shown as information.

Each verdict is a squiggle on the claim's `## <ID>` heading. If the claims file in your workspace is not exactly the text Savant read (for example, a run made elsewhere), the findings go on a read-only copy of the text instead.

A file that cannot be read (too large, binary, not UTF-8, unreadable or a symlink) stops the run before any call: an absence proof needs the whole record. Fix it, leave it out, or pick fewer files. The same goes for a record over the token budget: there is no truncation offer, because a cut record proves nothing.

**Open Saved Run…** replays an absence run too, using the occurrence cap saved with the run.

## Settings

- `savantVerify.model` (default `subq-savant-1.4`)
- `savantVerify.effort` (`low`, `high`, `max`; default `high`)
- `savantVerify.maxInputTokens` (default `3600000`)
- `savantVerify.repairRounds` (default `1`, `0` disables)
- `savantVerify.maxOccurrences` (default `300`, minimum `1`) — in absence mode, the most places one claim's terms may occur before that claim is NOT RUN. Every occurrence is still listed in the JSON report.
- `savantVerify.baseUrl` (default `https://api.subq.ai/v1`)

## Build

The extension needs the WebAssembly core next to it:

```
wasm-pack build crates/web --target nodejs --out-dir ../../vscode/wasm
```

No telemetry. No remote scripts. The API key is sent only to the configured SubQ endpoint.

=== END FILE ===
