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
} from "./pkg/savant_verify_web.js";

const API_URL = "https://api.subq.ai/v1/chat/completions";
const MODEL = "subq-savant-1.4";
const MAX_INPUT_TOKENS = 3_600_000;
const MAX_ITEMS = 60;
const MAX_FILE_BYTES = 4 * 1024 * 1024;

const MODE_HELP = {
  transcript: "Claims: the agent session transcript. Evidence: git log, PR records, CI logs.",
  drift: "Claims: design docs, ADRs, README. Evidence: the repository's source code.",
  story:
    "Claims: Definition of Done rungs and agents' status notes. Evidence: PR diffs, review comments, CI logs.",
};

const $ = (id) => document.getElementById(id);

const ui = {
  version: $("version"),
  mode: $("mode"),
  modeHelp: $("mode-help"),
  claimsFiles: $("claims-files"),
  claimsFolder: $("claims-folder"),
  evidenceFiles: $("evidence-files"),
  evidenceFolder: $("evidence-folder"),
  claimsCount: $("claims-count"),
  evidenceCount: $("evidence-count"),
  claimsSkipped: $("claims-skipped"),
  evidenceSkipped: $("evidence-skipped"),
  apiKey: $("api-key"),
  estimate: $("estimate"),
  allowTruncate: $("allow-truncate"),
  repairRounds: $("repair-rounds"),
  run: $("run"),
  cancel: $("cancel"),
  progress: $("progress"),
  summary: $("report-summary"),
  groups: $("report-groups"),
  notes: $("report-notes"),
  downloadMd: $("download-md"),
  downloadJson: $("download-json"),
  markdownDetails: $("markdown-details"),
  markdownOutput: $("markdown-output"),
  demo: $("demo"),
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
};

const skippedLog = { claims: [], evidence: [] };

let coreReady = false;
let estimateTimer = null;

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

function formatBytes(bytes) {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
  return `${bytes} B`;
}

function formatNumber(value) {
  return Number(value || 0).toLocaleString("en-US");
}

function safeLine(value) {
  const number = Number(value);
  return Number.isFinite(number) ? Math.trunc(number) : 0;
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
      skipped.push({ path, reason: `larger than 4 MiB (${formatBytes(file.size)})` });
      continue;
    }
    let text;
    try {
      text = await file.text();
    } catch (error) {
      skipped.push({ path, reason: `could not be read (${error.message})` });
      continue;
    }
    if (text.includes("\u0000")) {
      skipped.push({ path, reason: "contains a NUL byte (looks binary)" });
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
      : `${state.claims.length} claims file(s) loaded.`;
  ui.evidenceCount.textContent =
    state.evidence.length === 0
      ? "No evidence files loaded."
      : `${state.evidence.length} evidence file(s) loaded.`;
}

function inputsJson() {
  return JSON.stringify([
    ...state.claims.map((file) => ({ role: "claims", path: file.path, text: file.text })),
    ...state.evidence.map((file) => ({ role: "evidence", path: file.path, text: file.text })),
  ]);
}

// ---------------------------------------------------------------------------
// Budget estimate

function refreshEstimate() {
  if (estimateTimer) clearTimeout(estimateTimer);
  estimateTimer = setTimeout(computeEstimate, 150);
}

function computeEstimate() {
  if (!coreReady) return;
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
    const suffix = cuts > 0 ? ` ${cuts} evidence file(s) would be truncated.` : "";
    ui.estimate.textContent = `Estimated input: ${formatNumber(
      prepared.estimated_tokens
    )} tokens of ${formatNumber(MAX_INPUT_TOKENS)}.${suffix}`;
  } catch (error) {
    ui.estimate.textContent = `Cannot prepare this run: ${error.message}`;
  }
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
    return { error: error.message || String(error) };
  } finally {
    clearInterval(timer);
  }
}

function setRunning(running) {
  state.running = running;
  ui.run.disabled = running;
  ui.cancel.disabled = !running;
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
  if (state.claims.length === 0) {
    setProgress("Add at least one claims file.");
    return;
  }
  if (state.evidence.length === 0) {
    setProgress("Add at least one evidence file.");
    return;
  }

  let prepared;
  try {
    prepared = JSON.parse(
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
    setProgress(`Cannot prepare this run: ${error.message}`);
    return;
  }

  const bundleJson = JSON.stringify(prepared.bundle);
  state.controller = new AbortController();
  setRunning(true);
  setProgress("Calling Savant…");

  let messages = prepared.messages;
  let priorReplyContent = "";
  let reportJson = "";
  let cancelled = false;
  let endedEarly = false;

  try {
    const outcome = await streamCompletion(messages, state.controller.signal);
    if (outcome === null) {
      cancelled = true;
    } else {
      const apiResponse = outcome.error ? { error: outcome.error } : outcome.completion;
      try {
        reportJson = finish(bundleJson, JSON.stringify(apiResponse));
      } catch (error) {
        setProgress(`Could not build the report: ${error.message}`);
        endedEarly = true;
      }

      if (reportJson) {
        showReport(reportJson);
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
              request = JSON.parse(
                repair_request(
                  bundleJson,
                  JSON.stringify(messages),
                  priorReplyContent,
                  reportJson,
                  MAX_ITEMS
                )
              );
            } catch (error) {
              setProgress(`Repair round ${round}: ${error.message}`);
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
              reportJson = merge_repair(
                bundleJson,
                reportJson,
                round,
                JSON.stringify(repairApiResponse)
              );
            } catch (error) {
              setProgress(`Repair round ${round}: ${error.message}`);
              endedEarly = true;
              break;
            }
            showReport(reportJson);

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
  regenerateNonce();
  refreshEstimate();
}

// ---------------------------------------------------------------------------
// Report rendering (DOM APIs and textContent only)

function showReport(reportJson) {
  let report;
  try {
    report = JSON.parse(reportJson);
  } catch (error) {
    setProgress(`The report was not valid JSON: ${error.message}`);
    return;
  }

  state.report = report;
  state.reportJson = reportJson;
  try {
    state.markdown = render_markdown(reportJson);
  } catch {
    state.markdown = "";
  }

  renderSummary(report, reportJson);
  renderGroups(report);
  renderNotes(report);

  ui.downloadMd.disabled = state.markdown === "";
  ui.downloadJson.disabled = false;
  if (state.markdown) {
    ui.markdownOutput.textContent = state.markdown;
    ui.markdownDetails.hidden = false;
  }
}

function renderSummary(report, reportJson) {
  ui.summary.textContent = "";
  const bar = el("div", "summary");
  const totals = report.totals || {};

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

  try {
    bar.append(el("p", "exit-code", `Exit code: ${exit_code(reportJson)}`));
  } catch {
    // A malformed report simply has no exit code line.
  }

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
  if ((item.history || []).length > 0) {
    article.append(
      el("p", "history", `History: ${item.history.map(historyLine).join(" | ")}`)
    );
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
  return article;
}

function renderCitation(label, checked, fileIndex) {
  const wrap = el("div", "citation");
  const citation = checked.citation || {};
  const entry = (fileIndex || []).find((file) => file.id === citation.file);
  const path = entry ? entry.path : citation.file || "?";

  wrap.append(
    el(
      "p",
      "citation-head",
      `${label}: ${visible(path, 120)}:${safeLine(citation.line_start)}-${safeLine(
        citation.line_end
      )}`
    )
  );

  if (citation.quote) {
    const quote = el("pre", "quote");
    quote.textContent = visible(citation.quote, 400, false);
    wrap.append(quote);
  }

  const check = checked.check;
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

async function fetchOptionalText(url) {
  const response = await fetch(url, { cache: "no-cache" });
  if (response.status === 404) return null;
  if (!response.ok) throw new Error(`${url} returned HTTP ${response.status}`);
  return response.text();
}

async function loadDemo() {
  const name = ui.demo.value;
  if (!name) return;
  setProgress(`Loading the ${name} demo…`);
  try {
    const [bundleText, responseText] = await Promise.all([
      fetchText(`./demo/${name}/bundle.json`),
      fetchText(`./demo/${name}/response.json`),
    ]);
    const repairs = [];
    // Round 1 is the original audit (response.json); saved repair rounds are
    // numbered from 2, as the CLI writes them. Review fix R7: starting at 1
    // hit a 404 and silently replayed without any repair round.
    for (let number = 2; ; number += 1) {
      const text = await fetchOptionalText(`./demo/${name}/repair-${number}.json`);
      if (text === null) break;
      repairs.push(JSON.parse(text));
    }
    showReport(replay_run(bundleText, responseText, JSON.stringify(repairs)));
    setProgress(`Demo "${name}" replayed. No API call was made.`);
  } catch (error) {
    setProgress(`Could not load the ${name} demo: ${error.message}`);
  }
}

// ---------------------------------------------------------------------------
// Wiring

function updateModeHelp() {
  ui.modeHelp.textContent = MODE_HELP[state.mode] || "";
}

function wireEvents() {
  ui.mode.addEventListener("change", () => {
    state.mode = ui.mode.value;
    updateModeHelp();
    regenerateNonce();
    refreshEstimate();
  });

  ui.claimsFiles.addEventListener("change", () => importFiles("claims", ui.claimsFiles));
  ui.claimsFolder.addEventListener("change", () => importFiles("claims", ui.claimsFolder));
  ui.evidenceFiles.addEventListener("change", () => importFiles("evidence", ui.evidenceFiles));
  ui.evidenceFolder.addEventListener("change", () => importFiles("evidence", ui.evidenceFolder));

  ui.apiKey.addEventListener("input", () => {
    state.apiKey = ui.apiKey.value.trim();
  });

  ui.allowTruncate.addEventListener("change", refreshEstimate);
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

  ui.demo.addEventListener("change", loadDemo);
}

async function main() {
  wireEvents();
  updateModeHelp();
  renderFileCounts();

  try {
    await init();
    coreReady = true;
    ui.version.textContent = `v${version()}`;
    refreshEstimate();
  } catch (error) {
    setProgress(
      `Could not load the WebAssembly core: ${error.message}. ` +
        "Build it with: wasm-pack build crates/web --target web --out-dir ../../web/pkg"
    );
  }
}

main();
