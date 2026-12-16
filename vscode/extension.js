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
// Absence mode lists at most this many places per claim (the CLI default).
const DEFAULT_MAX_OCCURRENCES = 300;
const SECRET_KEY = "savantVerify.apiKey";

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

// `skips`, when given, collects every file that could not be read as
// `{ path, reason, cause }`. Absence mode puts them in the bundle, because a
// proof of absence over a record with holes in it is no proof: the run is
// INCOMPLETE, exactly as in the CLI and the browser. Absence mode also refuses
// text that is not valid UTF-8 instead of repairing it, as the CLI does.
async function collectFiles(uris, role, uriMap, skips = null) {
  const files = [];
  for (const uri of uris) {
    let stat;
    try {
      stat = await vscode.workspace.fs.stat(uri);
    } catch (error) {
      noteSkip(skips, vscode.workspace.asRelativePath(uri, false), role, `could not be read (${errorMessage(error)})`, "unreadable");
      continue;
    }
    if (stat.type === vscode.FileType.Directory) {
      await walkDirectory(uri, role, files, uriMap, skips);
    } else if (stat.type === vscode.FileType.File) {
      await addFile(uri, role, files, uriMap, skips);
    }
  }
  return dedupe(files);
}

function noteSkip(skips, path, role, reason, cause) {
  output.appendLine(`Skipped ${path} (${role}): ${reason}.`);
  if (skips) skips.push({ path, reason, cause });
}

async function walkDirectory(uri, role, files, uriMap, skips) {
  let entries;
  try {
    entries = await vscode.workspace.fs.readDirectory(uri);
  } catch (error) {
    noteSkip(skips, vscode.workspace.asRelativePath(uri, false), role, `folder could not be read (${errorMessage(error)})`, "unreadable");
    return;
  }
  for (const [name, type] of entries) {
    const child = vscode.Uri.joinPath(uri, name);
    if (type === vscode.FileType.Directory) {
      await walkDirectory(child, role, files, uriMap, skips);
    } else if (type === vscode.FileType.File) {
      await addFile(child, role, files, uriMap, skips);
    }
  }
}

async function addFile(uri, role, files, uriMap, skips) {
  const relative = vscode.workspace.asRelativePath(uri, false);
  let stat;
  let bytes;
  try {
    stat = await vscode.workspace.fs.stat(uri);
    if (stat.size > MAX_FILE_BYTES) {
      noteSkip(skips, relative, role, "larger than 4 MiB", "too-large");
      return;
    }
    bytes = await vscode.workspace.fs.readFile(uri);
  } catch (error) {
    noteSkip(skips, relative, role, `could not be read (${errorMessage(error)})`, "unreadable");
    return;
  }
  if (bytes.includes(0)) {
    noteSkip(skips, relative, role, "contains a NUL byte (looks binary)", "nul-byte");
    return;
  }

  let text;
  if (skips) {
    try {
      text = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
    } catch (_) {
      noteSkip(skips, relative, role, "is not valid UTF-8", "not-utf8");
      return;
    }
  } else {
    text = Buffer.from(bytes).toString("utf8");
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
      { label: "absence", description: "Prove that something appears nowhere in the record" },
    ],
    { placeHolder: "Audit mode" }
  );
  if (!modePick) return;
  if (modePick.label === "absence") {
    await auditAbsence(context);
    return;
  }

  const claimsUris = await vscode.window.showOpenDialog({
    canSelectFiles: true,
    canSelectFolders: true,
    canSelectMany: true,
    openLabel: "Select claims files or folders",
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
  const claims = await collectFiles(claimsUris, "claims", uriByPath);
  const evidence = await collectFiles(evidenceUris, "evidence", uriByPath);
  output.appendLine(`Loaded ${claims.length} claims file(s) and ${evidence.length} evidence file(s).`);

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
  await offerSaveRun(
    bundleJson,
    responseJson,
    `${report.totals.verified} verified, ${report.totals.contradicted} contradicted, ${report.totals.not_run} not run`,
    repairDocuments
  );
}


// ---------------------------------------------------------------------------
// Absence mode: prove that something appears nowhere in the record.
//
// The core does all of it (claims parsing, the term scan, the prompt, checking
// every quote, the verdicts and every sentence of the report); this only moves
// bytes. Runs that can only end NOT RUN are refused before any call, as in the
// CLI (R32, R38) and the browser (R40).

function maxOccurrencesSetting() {
  const value = Math.trunc(Number(
    vscode.workspace.getConfiguration("savantVerify").get("maxOccurrences", DEFAULT_MAX_OCCURRENCES)
  ));
  return Number.isFinite(value) && value >= 1 ? value : DEFAULT_MAX_OCCURRENCES;
}

async function auditAbsence(context) {
  const claimsUris = await vscode.window.showOpenDialog({
    canSelectFiles: true,
    canSelectFolders: false,
    canSelectMany: false,
    openLabel: "Select the claims file",
    filters: { "Claims (Markdown or text)": ["md", "markdown", "txt"], "All files": ["*"] },
  });
  if (!claimsUris || claimsUris.length === 0) return;

  const evidenceUris = await vscode.window.showOpenDialog({
    canSelectFiles: true,
    canSelectFolders: true,
    canSelectMany: true,
    openLabel: "Select the whole record: evidence files or folders",
  });
  if (!evidenceUris || evidenceUris.length === 0) return;

  uriByPath = new Map();
  bundledText.clear();
  diagnostics.clear();
  output.appendLine("--- Audit (absence) ---");
  const skips = [];
  const claims = await collectFiles(claimsUris, "claims", uriByPath, skips);
  const evidence = await collectFiles(evidenceUris, "evidence", uriByPath, skips);
  output.appendLine(
    `Loaded ${claims.length} claims file(s) and ${evidence.length} evidence file(s); ${skips.length} not read.`
  );
  if (claims.length !== 1) {
    vscode.window.showErrorMessage("Savant Verify: the claims file could not be read; see the Savant Verify output.");
    return;
  }
  if (evidence.length === 0) {
    vscode.window.showErrorMessage("Savant Verify: no evidence file could be read.");
    return;
  }

  const config = vscode.workspace.getConfiguration("savantVerify");
  const model = String(config.get("model", MODEL));
  const effort = String(config.get("effort", "high"));
  const maxTokens = Number(config.get("maxInputTokens", 3600000)) || 3600000;
  const repairRounds = clampRounds(config.get("repairRounds", 1));
  const baseUrl = String(config.get("baseUrl", "https://api.subq.ai/v1")).replace(/\/+$/, "");
  const maxOccurrences = maxOccurrencesSetting();

  const inputsJson = JSON.stringify([
    ...claims.map((file) => ({ role: "claims", path: file.path, text: file.text })),
    ...evidence.map((file) => ({ role: "evidence", path: file.path, text: file.text })),
  ]);
  const nonce = nodeCrypto.randomBytes(6).toString("hex");

  let prepared;
  try {
    prepared = JSON.parse(
      core().absence_prepare(inputsJson, JSON.stringify(skips), nonce, maxTokens, false, maxOccurrences)
    );
  } catch (error) {
    // Over budget. Truncation is not offered: a cut record can only give
    // NOT RUN, so no call is spent on it (R32/R40).
    vscode.window.showErrorMessage(
      `Savant Verify: ${visible(errorMessage(error), 300)} An absence proof needs the whole record, so choose fewer or smaller files.`
    );
    return;
  }

  // Claims-file problems go on their lines, each with how to fix it.
  const claimsErrors = prepared.claims_errors || [];
  if (claimsErrors.length > 0) {
    const uri = uriByPath.get(claims[0].path);
    if (uri) {
      diagnostics.set(
        uri,
        claimsErrors.map((problem) => {
          const line = Math.max(1, Number(problem.line) || 1) - 1;
          const diagnostic = new vscode.Diagnostic(
            new vscode.Range(line, 0, line, 200),
            `Claims file: ${visible(problem.message, 300)}`,
            vscode.DiagnosticSeverity.Error
          );
          diagnostic.source = "savant-verify";
          return diagnostic;
        })
      );
    }
    vscode.window.showErrorMessage(
      `Savant Verify: the claims file has ${claimsErrors.length} problem(s); they are marked on its lines. Savant was not called.`
    );
    return;
  }

  // Every skip here is a file that could not be read (the extension has no
  // scope flags), so the record has holes.
  const notRead = skips;
  if (notRead.length > 0) {
    // As in the CLI (R38) and the browser (R40): files that could not be read
    // make every claim NOT RUN, so no call is spent on them.
    vscode.window.showErrorMessage(
      `Savant Verify: ${notRead.length} file(s) could not be read (${notRead
        .slice(0, 3)
        .map((skip) => visible(skip.path, 80))
        .join(", ")}${notRead.length > 3 ? ", …" : ""}). Savant was not called: leave them out and try again.`
    );
    return;
  }

  output.appendLine(
    `Bundle: ${prepared.bundle.files.length} file(s), ~${prepared.estimated_tokens} tokens, ${prepared.claims.length} claim(s).`
  );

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
  const version = extensionVersion(context);
  const call = (messages, title) => {
    const controller = new AbortController();
    return vscode.window.withProgress(
      { location: vscode.ProgressLocation.Notification, title, cancellable: true },
      (progress, token) => {
        token.onCancellationRequested(() => controller.abort());
        return streamCompletion(baseUrl, apiKey, model, effort, messages, controller.signal, progress, nonce);
      }
    );
  };

  let outcome;
  try {
    outcome = await call(prepared.messages, "Savant is searching the whole record…");
  } catch (error) {
    vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(error)}`);
    return;
  }
  if (outcome === null) {
    output.appendLine("Cancelled.");
    return;
  }

  // The saved response carries the cap, so a replay checks with the same one.
  const meta = { model, effort, version, max_occurrences: maxOccurrences };
  const responseJson = JSON.stringify(
    outcome.error ? { error: outcome.error, meta } : { ...outcome.completion, meta }
  );

  let reportJson;
  try {
    reportJson = core().absence_finish(bundleJson, responseJson, maxOccurrences);
  } catch (error) {
    vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(error)}`);
    return;
  }

  let messages = prepared.messages;
  let priorReplyContent = outcome.error ? "" : completionContent(outcome.completion);
  const repairDocuments = [];
  if (outcome.error) output.appendLine(`The call failed: ${outcome.error}`);

  for (let offset = 0; !outcome.error && offset < repairRounds; offset += 1) {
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
      output.appendLine(`Repair round ${round}: nothing left to ask.`);
      break;
    }
    messages = request.messages;
    const feedback = messages[messages.length - 1];

    let repairOutcome;
    try {
      repairOutcome = await call(messages, `Savant is re-checking (round ${round})…`);
    } catch (error) {
      output.appendLine(`Repair round ${round}: ${errorMessage(error)}`);
      break;
    }
    if (repairOutcome === null) {
      output.appendLine(`Repair round ${round}: cancelled.`);
      break;
    }
    const repairResponse = repairOutcome.error ? { error: repairOutcome.error } : repairOutcome.completion;
    try {
      reportJson = core().absence_merge_round(
        bundleJson,
        reportJson,
        round,
        JSON.stringify(repairResponse),
        maxOccurrences
      );
    } catch (error) {
      output.appendLine(`Repair round ${round}: ${errorMessage(error)}`);
      break;
    }
    repairDocuments.push([
      `repair-${round}.json`,
      {
        round,
        messages_tail: feedback ? [feedback] : [],
        response: repairResponse,
        meta: repairMeta(model, effort, version, repairOutcome.completion),
      },
    ]);
    if (repairOutcome.error) {
      output.appendLine(`Repair round ${round} failed: ${repairOutcome.error}`);
      break;
    }
    priorReplyContent = completionContent(repairOutcome.completion);
  }

  const shown = showAbsence(context, reportJson, prepared.bundle);
  if (!shown) return;
  vscode.window.showInformationMessage(`Savant Verify: ${visible(shown.view.summary, 300)}`);
  await offerSaveRun(bundleJson, responseJson, absenceCounts(shown.report), repairDocuments);
}

function absenceCounts(report) {
  const totals = report.totals || {};
  return `${totals.proven_absent || 0} proven absent, ${totals.found || 0} found, ` +
    `${totals.contested || 0} contested, ${totals.not_run || 0} not run`;
}

// Panel plus diagnostics for an absence report. Returns null after showing
// the error if the core cannot read the report.
function showAbsence(context, reportJson, bundle) {
  let report;
  let view;
  let markdown = "";
  try {
    report = JSON.parse(reportJson);
    view = JSON.parse(core().absence_view(reportJson, null));
  } catch (error) {
    vscode.window.showErrorMessage(`Savant Verify: could not show the absence report: ${errorMessage(error)}`);
    return null;
  }
  try {
    markdown = core().absence_render_markdown(reportJson);
  } catch {
    markdown = "";
  }
  openPanel(context, { type: "absence", view, markdown });
  publishAbsenceDiagnostics(report, view, bundle);
  return { report, view };
}

// The line of `## <ID> …` in the claims text Savant read: the same rule the
// core's claims parser uses, so the finding sits on the claim's heading.
function headingLines(text) {
  const lines = new Map();
  String(text || "")
    .split("\n")
    .forEach((line, index) => {
      if (!line.startsWith("## ")) return;
      const id = line.slice(3).trim().split(/\s+/)[0];
      if (id && !lines.has(id)) lines.set(id, index);
    });
  return lines;
}

function publishAbsenceDiagnostics(report, view, bundle) {
  diagnostics.clear();
  const claimsFile = (bundle.files || []).find((file) => file.role === "claims");
  if (!claimsFile) return;
  const uri = resolveUri(claimsFile.path);
  if (!uri) return;
  const lines = headingLines(claimsFile.text);
  const byId = new Map((report.claims || []).map((claim) => [claim.id, claim]));

  const list = [];
  for (const claim of view.claims || []) {
    const line = lines.has(claim.id) ? lines.get(claim.id) : 0;
    const severity =
      claim.verdict === "FOUND"
        ? vscode.DiagnosticSeverity.Error
        : claim.verdict === "PROVEN_ABSENT"
          ? vscode.DiagnosticSeverity.Information
          : vscode.DiagnosticSeverity.Warning;
    // View strings are already sanitized by the core; visible() also puts
    // them on one line (R10).
    let message = `${visible(claim.verdict_label, 40)}: ${visible(claim.statement, 200)} — ${visible(claim.headline, 400)}`;
    if (claim.accounting) message += ` (${visible(claim.accounting, 120)})`;
    const raw = byId.get(claim.id);
    if (raw && raw.round > 1 && claim.verdict !== "NOT_RUN") {
      message += ` (repaired in round ${raw.round})`;
    }
    const diagnostic = new vscode.Diagnostic(new vscode.Range(line, 0, line, 200), message, severity);
    diagnostic.source = "savant-verify";
    list.push(diagnostic);
  }
  diagnostics.set(uri, list);
  output.appendLine(`Published ${list.length} absence finding(s).`);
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

// ---------------------------------------------------------------------------
// Report webview

function showReportPanel(context, reportJson, report) {
  let markdown = "";
  try {
    markdown = core().render_markdown(reportJson);
  } catch {
    markdown = "";
  }
  openPanel(context, { type: "report", report, markdown });
}

function openPanel(context, message) {
  const panel = vscode.window.createWebviewPanel(
    "savantVerifyReport",
    "Savant Verify Report",
    vscode.ViewColumn.Active,
    { enableScripts: true, retainContextWhenHidden: true }
  );
  context.subscriptions.push(panel);

  const nonce = nodeCrypto.randomBytes(16).toString("base64");
  panel.webview.html = webviewHtml(nonce);

  const listener = panel.webview.onDidReceiveMessage((reply) => {
    if (reply && reply.type === "ready") panel.webview.postMessage(message);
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
  .chip { display: inline-block; font-weight: bold; font-size: 0.8rem; letter-spacing: 0.04em; padding: 0.05rem 0.45rem; border-radius: 3px; border: 1px solid currentColor; margin-right: 0.5rem; }
  .chip-found { color: var(--vscode-errorForeground); }
  .chip-contested, .chip-not-run { color: var(--vscode-editorWarning-foreground); }
  .chip-proven-absent { color: var(--vscode-testing-iconPassed, var(--vscode-foreground)); }
  .item.verdict-found { border-left-color: var(--vscode-errorForeground); }
  .item.verdict-contested, .item.verdict-not-run { border-left-color: var(--vscode-editorWarning-foreground); }
  .item.verdict-proven-absent { border-left-color: var(--vscode-testing-iconPassed, var(--vscode-panel-border)); }
  .headline { font-weight: bold; }
  .muted { opacity: 0.8; }
  .place { font-family: var(--vscode-editor-font-family); }
  .not-counted { opacity: 0.75; }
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

  // Absence reports: every string comes from the core's view model
  // (absence_view), already sanitized; visible() is a second layer.
  var LIST_CAP = 50;

  function verdictClass(verdict) {
    return String(verdict || "NOT_RUN").toLowerCase().replace(/_/g, "-");
  }

  function capped(list, seeAll, render, parent) {
    list.slice(0, LIST_CAP).forEach(function (entry) { parent.appendChild(render(entry)); });
    if (list.length > LIST_CAP) {
      parent.appendChild(el("li", "muted", "…and " + (list.length - LIST_CAP) + " more. " + visible(seeAll, 300)));
    }
  }

  function renderAbsenceClaim(claim, seeAll) {
    var vclass = verdictClass(claim.verdict);
    var card = el("article", "item verdict-" + vclass);
    var heading = el("h3");
    heading.appendChild(el("span", "chip chip-" + vclass, visible(claim.verdict_label, 40)));
    heading.appendChild(document.createTextNode("[" + visible(claim.id, 40) + "] " + visible(claim.statement, 300)));
    card.appendChild(heading);
    card.appendChild(el("p", "headline", visible(claim.headline, 1000)));
    if ((claim.reasons || []).length > 0) {
      var reasons = el("ul", "check-reasons");
      claim.reasons.forEach(function (reason) { reasons.appendChild(el("li", null, visible(reason, 400))); });
      card.appendChild(reasons);
    }
    if (claim.warning) card.appendChild(el("p", "check-reasons", visible(claim.warning, 400)));
    var facts = [];
    if (claim.accounting) facts.push(visible(claim.accounting, 200));
    if ((claim.terms || []).length > 0) {
      facts.push("Terms: " + claim.terms.map(function (term) { return visible(term, 80); }).join(" | "));
    }
    if (facts.length > 0) card.appendChild(el("p", "muted", facts.join(" · ")));

    (claim.groups || []).forEach(function (group) {
      if ((group.items || []).length === 0) return;
      card.appendChild(el("h4", null, visible(group.title, 200) + " (" + group.items.length + ")"));
      var list = el("ul");
      capped(group.items, seeAll, function (quote) {
        var li = el("li", quote.counted ? null : "not-counted");
        var head = visible(quote.place, 200);
        if (quote.stance) head += " — " + visible(quote.stance, 60);
        li.appendChild(el("p", "place", head));
        if (quote.quote) li.appendChild(el("pre", "quote", visible(quote.quote, 600, false)));
        if (quote.note) li.appendChild(el("p", "muted", visible(quote.note, 400)));
        if ((quote.problems || []).length > 0) {
          var problems = el("ul", "check-reasons");
          quote.problems.forEach(function (problem) { problems.appendChild(el("li", null, visible(problem, 300))); });
          li.appendChild(problems);
        }
        return li;
      }, list);
      card.appendChild(list);
    });

    if ((claim.unaccounted || []).length > 0) {
      card.appendChild(el("h4", null, "Not read or explained (" + claim.unaccounted.length + ")"));
      var places = el("ul", "place");
      capped(claim.unaccounted, seeAll, function (place) { return el("li", null, visible(place, 200)); }, places);
      card.appendChild(places);
    }
    if (claim.searched_for) card.appendChild(el("p", "muted", visible(claim.searched_for, 400)));
    if (claim.explanation) card.appendChild(el("p", null, visible(claim.explanation, 1000)));
    if (claim.caveat) card.appendChild(el("p", "muted", visible(claim.caveat, 400)));
    if ((claim.history || []).length > 0) {
      var details = el("details");
      details.appendChild(el("summary", null, "Earlier rounds"));
      var history = el("ul");
      claim.history.forEach(function (line) { history.appendChild(el("li", null, visible(line, 400))); });
      details.appendChild(history);
      card.appendChild(details);
    }
    return card;
  }

  function renderAbsence(view, markdownText) {
    root.textContent = "";
    root.appendChild(el("p", "counts", visible(view.summary, 400)));
    root.appendChild(el("p", "status", "Run status: " + (view.complete ? "COMPLETE" : "INCOMPLETE")));
    if (!view.complete) {
      var banner = el("div", "banner");
      banner.appendChild(el("p", "banner-title", "INCOMPLETE"));
      var list = el("ul");
      (view.incomplete_reasons || []).forEach(function (reason) { list.appendChild(el("li", null, visible(reason, 400))); });
      banner.appendChild(list);
      root.appendChild(banner);
    }
    if (view.scope) root.appendChild(el("p", "muted", visible(view.scope, 400)));
    if (view.beyond_terms) root.appendChild(el("p", "muted", visible(view.beyond_terms, 400)));
    (view.passes || []).forEach(function (line) { root.appendChild(el("p", "muted", visible(line, 400))); });

    var order = [["FOUND", "FOUND"], ["CONTESTED", "CONTESTED"], ["NOT_RUN", "NOT RUN"], ["PROVEN_ABSENT", "PROVEN ABSENT"]];
    order.forEach(function (group) {
      var claims = (view.claims || []).filter(function (claim) { return claim.verdict === group[0]; });
      if (claims.length === 0) return;
      var section = el("section");
      section.appendChild(el("h2", null, group[1] + " (" + claims.length + ")"));
      claims.forEach(function (claim) { section.appendChild(renderAbsenceClaim(claim, view.see_all)); });
      root.appendChild(section);
    });

    if (view.coverage_notes) root.appendChild(el("p", null, visible(view.coverage_notes, 1000)));
    (view.run_notes || []).forEach(function (line) { root.appendChild(el("p", "muted", visible(line, 400))); });
    if ((view.skipped || []).length > 0) {
      var skipped = el("details");
      skipped.appendChild(el("summary", null, "Skipped paths (" + view.skipped.length + ")"));
      var skippedList = el("ul", "place");
      view.skipped.forEach(function (line) { skippedList.appendChild(el("li", null, visible(line, 300))); });
      skipped.appendChild(skippedList);
      root.appendChild(skipped);
    }
    if (view.what_this_proves) root.appendChild(el("p", "muted", visible(view.what_this_proves, 1000)));
    if (markdownText) {
      markdownDetails.hidden = false;
      markdown.textContent = markdownText;
    }
  }

  window.addEventListener("message", function (event) {
    var message = event.data;
    if (!message) return;
    if (message.type === "report") render(message.report, message.markdown);
    else if (message.type === "absence") renderAbsence(message.view, message.markdown);
  });

  vscode.postMessage({ type: "ready" });
})();
</script>
</body>
</html>`;
}

// ---------------------------------------------------------------------------
// Saving and replaying runs

async function offerSaveRun(bundleJson, responseJson, summary, repairDocuments = []) {
  const choice = await vscode.window.showInformationMessage(
    `Savant Verify: ${summary}. Save this run?`,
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

    const bundle = JSON.parse(bundleText);
    if (bundle && bundle.mode === "absence") {
      // Replay with the cap the run was made with (saved in response.json).
      let maxOccurrences = DEFAULT_MAX_OCCURRENCES;
      try {
        const saved = JSON.parse(responseText);
        const value = Math.trunc(Number(saved && saved.meta ? saved.meta.max_occurrences : NaN));
        if (Number.isFinite(value) && value >= 1) maxOccurrences = value;
      } catch {
        // The core reports a bad saved response; the default cap is fine.
      }
      const reportJson = core().absence_replay_run(
        bundleText,
        responseText,
        JSON.stringify(repairs),
        maxOccurrences
      );
      await mapReplayedFiles(bundle);
      showAbsence(context, reportJson, bundle);
      return;
    }

    const reportJson = core().replay_run(
      bundleText,
      responseText,
      JSON.stringify(repairs)
    );
    const report = JSON.parse(reportJson);
    await mapReplayedFiles(bundle);
    showReportPanel(context, reportJson, report);
    publishDiagnostics(report);
  } catch (error) {
    vscode.window.showErrorMessage(`Savant Verify: ${errorMessage(error)}`);
  }
}

module.exports = { activate, deactivate };
