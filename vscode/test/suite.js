// Runs inside VS Code's extension host (copied into the extension folder by
// run.js). Replays every recorded demo through the extension's own command and
// checks what the editor shows against the CLI's committed report.json.
const vscode = require("vscode");
const fs = require("fs");
const os = require("os");
const path = require("path");
const { execFileSync, spawn } = require("child_process");

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const results = [];

function check(name, ok, detail) {
  results.push({ name, ok });
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `  (${detail})` : ""}`);
}

// Raw control, bidi and zero-width characters must never reach the editor.
const UNSAFE = /[\u0000-\u0008\u000B\u000C\u000E-\u001F\u007F؜​-‏‪-‮⁠⁦-⁩﻿]/u;

function ours() {
  return vscode.languages
    .getDiagnostics()
    .flatMap(([uri, list]) =>
      list.filter((d) => d.source === "savant-verify").map((d) => ({ uri, d }))
    );
}

async function replay(folder) {
  const original = vscode.window.showOpenDialog;
  vscode.window.showOpenDialog = async () => [vscode.Uri.file(folder)];
  try {
    await vscode.commands.executeCommand("savantVerify.clear");
    await vscode.commands.executeCommand("savantVerify.replay");
  } finally {
    vscode.window.showOpenDialog = original;
  }
  for (let i = 0; i < 100 && ours().length === 0; i += 1) await sleep(100);
  return ours();
}

// What report.json says the editor should show: one finding per item whose
// source line is in a claims file, coloured by final verdict.
function expected(report) {
  const claims = new Set(
    (report.file_index || []).filter((f) => f.role === "claims").map((f) => f.id)
  );
  const counts = { error: 0, warning: 0, info: 0, repaired: 0, lines: [] };
  for (const item of report.items) {
    const citation = item.source && item.source.citation;
    if (!citation || !claims.has(citation.file)) continue;
    if (item.final_verdict === "CONTRADICTED") counts.error += 1;
    else if (item.final_verdict === "NOT_RUN") counts.warning += 1;
    else counts.info += 1;
    if (item.round > 1 && item.final_verdict !== "NOT_RUN") counts.repaired += 1;
    counts.lines.push(citation.line_start);
  }
  return counts;
}

function actual(found) {
  const S = vscode.DiagnosticSeverity;
  return {
    error: found.filter((x) => x.d.severity === S.Error).length,
    warning: found.filter((x) => x.d.severity === S.Warning).length,
    info: found.filter((x) => x.d.severity === S.Information).length,
    repaired: found.filter((x) => /\(repaired in round \d+\)/.test(x.d.message)).length,
  };
}

function screenshot(name) {
  const dir = process.env.SHOT_DIR;
  if (!dir) return;
  vscode.commands.executeCommand("notifications.clearAll");
  execFileSync("ffmpeg", [
    "-loglevel", "error", "-y", "-f", "x11grab", "-video_size", "1920x1080",
    "-i", process.env.DISPLAY, "-frames:v", "1", path.join(dir, `${name}.png`),
  ]);
}

function fitWindow() {
  try {
    const ids = execFileSync("xdotool", ["search", "--name", "Visual Studio Code"])
      .toString()
      .trim()
      .split("\n");
    for (const id of ids) {
      execFileSync("xdotool", ["windowmove", id, "0", "0"]);
      execFileSync("xdotool", ["windowsize", id, "1920", "1080"]);
    }
  } catch (error) {
    console.log(`note: could not resize the window (${error.message})`);
  }
}

async function demoChecks(workspace, demo) {
  const runDir = path.join(workspace, "demo", demo, "run");
  const report = JSON.parse(fs.readFileSync(path.join(workspace, "demo", demo, "report.json"), "utf8"));
  const want = expected(report);
  const found = await replay(runDir);
  const got = actual(found);

  check(`${demo}: red squiggles = CONTRADICTED`, got.error === want.error, `${got.error} vs ${want.error}`);
  check(`${demo}: yellow squiggles = NOT RUN`, got.warning === want.warning, `${got.warning} vs ${want.warning}`);
  check(`${demo}: blue squiggles = VERIFIED`, got.info === want.info, `${got.info} vs ${want.info}`);
  check(`${demo}: repaired findings say so`, got.repaired === want.repaired, `${got.repaired} vs ${want.repaired}`);

  const lines = found.map((x) => x.d.range.start.line + 1).sort((a, b) => a - b);
  const wantLines = [...want.lines].sort((a, b) => a - b);
  check(`${demo}: each finding sits on its cited line`, JSON.stringify(lines) === JSON.stringify(wantLines));

  // Transcript and story inputs live in this repository, so their findings
  // must land on the real files. Drift runs read a ripgrep checkout that is
  // not this workspace, so their findings must land on read-only copies of
  // the bundled text, never on a same-named file here (review fix R9).
  const onWorkspace = found.filter((x) => x.uri.scheme === "file" && fs.existsSync(x.uri.fsPath));
  const onCopies = found.filter((x) => x.uri.scheme === "savant-verify-bundle");
  if (demo.startsWith("drift")) {
    check(`${demo}: findings go on bundled copies, not this workspace`, onCopies.length === found.length && onWorkspace.length === 0, `${onCopies.length} copies, ${onWorkspace.length} on workspace files`);
    const sample = onCopies[0];
    if (sample) {
      const doc = await vscode.workspace.openTextDocument(sample.uri);
      const lineText = doc.lineAt(sample.d.range.start.line).text;
      check(`${demo}: the bundled copy shows the cited text`, lineText.trim().length > 0, JSON.stringify(lineText.slice(0, 60)));
    }
  } else {
    check(`${demo}: findings land on the real workspace files`, onWorkspace.length === found.length, `${onWorkspace.length} of ${found.length}`);
  }

  const escapedBreaks = found.filter((x) => x.d.message.includes("\\u{0A}"));
  check(`${demo}: line breaks in quotes read as ↵, not \\u{0A}`, escapedBreaks.length === 0, `${escapedBreaks.length} with \\u{0A}`);
  const unsafe = found.filter((x) => UNSAFE.test(x.d.message));
  check(`${demo}: no raw control/bidi characters in messages`, unsafe.length === 0, `${unsafe.length} unsafe`);

  const hasPanel = () =>
    vscode.window.tabGroups.all
      .flatMap((group) => group.tabs)
      .some((tab) => tab.input instanceof vscode.TabInputWebview);
  for (let i = 0; i < 50 && !hasPanel(); i += 1) await sleep(100);
  const panel = hasPanel();
  check(`${demo}: report panel opened`, panel);
  return report;
}

// Absence mode: one finding per claim, on the claim's `## <ID>` heading in the
// claims file, coloured by verdict: FOUND red, CONTESTED and NOT RUN yellow,
// PROVEN ABSENT blue. Checked against the committed report.json.
async function absenceChecks(workspace) {
  const demoDir = path.join(workspace, "demo", "absence");
  const report = JSON.parse(fs.readFileSync(path.join(demoDir, "report.json"), "utf8"));
  const claimsPath = path.join(workspace, report.claims_file);
  const claimsLines = fs.readFileSync(claimsPath, "utf8").split("\n");
  const headingLine = (id) =>
    claimsLines.findIndex((line) => line.startsWith("## ") && line.slice(3).trim().split(/\s+/)[0] === id) + 1;

  await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  const found = await replay(path.join(demoDir, "run"));
  const S = vscode.DiagnosticSeverity;
  const count = (verdicts) => report.claims.filter((c) => verdicts.includes(c.verdict)).length;

  check("absence: one finding per claim", found.length === report.claims.length, `${found.length} vs ${report.claims.length}`);
  const red = found.filter((x) => x.d.severity === S.Error).length;
  const yellow = found.filter((x) => x.d.severity === S.Warning).length;
  const blue = found.filter((x) => x.d.severity === S.Information).length;
  check("absence: red squiggles = FOUND", red === count(["FOUND"]), `${red} vs ${count(["FOUND"])}`);
  check("absence: yellow squiggles = CONTESTED or NOT RUN", yellow === count(["CONTESTED", "NOT_RUN"]), `${yellow} vs ${count(["CONTESTED", "NOT_RUN"])}`);
  check("absence: blue squiggles = PROVEN ABSENT", blue === count(["PROVEN_ABSENT"]), `${blue} vs ${count(["PROVEN_ABSENT"])}`);

  const label = { FOUND: "FOUND", CONTESTED: "CONTESTED", NOT_RUN: "NOT RUN", PROVEN_ABSENT: "PROVEN ABSENT" };
  const placed = report.claims.every((claim) =>
    found.some(
      (x) =>
        x.d.range.start.line + 1 === headingLine(claim.id) &&
        x.d.message.startsWith(`${label[claim.verdict]}: ${claim.statement}`)
    )
  );
  check("absence: each verdict sits on its claim's heading line", placed);
  const repaired = found.filter((x) => /\(repaired in round \d+\)/.test(x.d.message)).length;
  check("absence: repaired verdicts say so", repaired === report.totals.repaired, `${repaired} vs ${report.totals.repaired}`);

  // claims.md in this repository is the exact text Savant read, so the
  // findings go on the real file (review fix R9).
  const onFile = found.filter((x) => x.uri.scheme === "file" && x.uri.fsPath === claimsPath);
  check("absence: findings land on the real claims file", onFile.length === found.length, `${onFile.length} of ${found.length}`);
  check("absence: line breaks read as ↵, not \\u{0A}", found.every((x) => !x.d.message.includes("\\u{0A}")));
  check("absence: no raw control/bidi characters in messages", found.every((x) => !UNSAFE.test(x.d.message)));

  const hasPanel = () =>
    vscode.window.tabGroups.all.flatMap((group) => group.tabs).some((tab) => tab.input instanceof vscode.TabInputWebview);
  for (let i = 0; i < 50 && !hasPanel(); i += 1) await sleep(100);
  check("absence: report panel opened", hasPanel());

  // A changed claims file is not the text Savant read: the findings move to a
  // read-only copy of the bundled text instead (R9).
  const copy = fs.mkdtempSync(path.join(os.tmpdir(), "absence-moved-"));
  for (const name of fs.readdirSync(path.join(demoDir, "run"))) {
    fs.copyFileSync(path.join(demoDir, "run", name), path.join(copy, name));
  }
  const bundlePath = path.join(copy, "bundle.json");
  const bundle = JSON.parse(fs.readFileSync(bundlePath, "utf8"));
  bundle.files.find((f) => f.role === "claims").path = "demo/absence/not-here.md";
  fs.writeFileSync(bundlePath, JSON.stringify(bundle));
  const moved = await replay(copy);
  check(
    "absence: a claims file not in the workspace shows on the bundled copy",
    moved.length === report.claims.length && moved.every((x) => x.uri.scheme === "savant-verify-bundle")
  );
}

// The Audit… flow up to the API call, with no key stored: the core checks
// the claims file and the record before anything is sent.
async function absenceAuditChecks() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "absence-audit-"));
  const evidence = path.join(dir, "evidence");
  fs.mkdirSync(evidence);
  fs.writeFileSync(path.join(evidence, "notes.md"), "The daemon binds to 127.0.0.1 only.\n");
  const badClaims = path.join(dir, "bad.md");
  fs.writeFileSync(badClaims, "# Claims\n\n## A1 Nothing binds to 0.0.0.0\n\n## A1 Again\nterms: x\n");
  const goodClaims = path.join(dir, "good.md");
  fs.writeFileSync(goodClaims, "## A1 Nothing binds to 0.0.0.0\nterms: 0.0.0.0\n");

  const window = vscode.window;
  const saved = {
    pick: window.showQuickPick,
    open: window.showOpenDialog,
    error: window.showErrorMessage,
    warn: window.showWarningMessage,
  };
  const shown = [];
  async function audit(claims, evidenceDir) {
    const dialogs = [[vscode.Uri.file(claims)], [vscode.Uri.file(evidenceDir)]];
    window.showQuickPick = async (items) => (await items).find((item) => item.label === "absence");
    window.showOpenDialog = async () => dialogs.shift();
    window.showErrorMessage = async (message) => { shown.push(["error", message]); };
    window.showWarningMessage = async (message) => { shown.push(["warning", message]); };
    try {
      await vscode.commands.executeCommand("savantVerify.clear");
      await vscode.commands.executeCommand("savantVerify.audit");
    } finally {
      window.showQuickPick = saved.pick;
      window.showOpenDialog = saved.open;
      window.showErrorMessage = saved.error;
      window.showWarningMessage = saved.warn;
    }
  }

  await audit(badClaims, evidence);
  const problems = ours().filter((x) => x.uri.fsPath === badClaims && x.d.message.startsWith("Claims file:"));
  // bad.md: line 3 is a claim whose next line (5) is another heading, not
  // `terms:`; line 5 repeats id A1; line 6's term is one character.
  check(
    "absence audit: claims-file problems are marked on their lines",
    problems.length === 3 &&
      problems.some((x) => x.d.range.start.line + 1 === 5 && /no `terms:` line/.test(x.d.message)) &&
      problems.some((x) => x.d.range.start.line + 1 === 5 && /more than once/.test(x.d.message)) &&
      problems.some((x) => x.d.range.start.line + 1 === 6 && /1 character/.test(x.d.message)),
    problems.map((x) => `${x.d.range.start.line + 1}: ${x.d.message.slice(0, 60)}`).join(" | ")
  );

  shown.length = 0;
  fs.writeFileSync(path.join(evidence, "blob.bin"), Buffer.from([0x61, 0x00, 0x62]));
  await audit(goodClaims, evidence);
  check(
    "absence audit: a file that cannot be read stops the run before any call",
    shown.some(([kind, message]) => kind === "error" && /could not be read/.test(message) && /Savant was not called/.test(message)),
    shown.map(([kind, message]) => `${kind}: ${message.slice(0, 80)}`).join(" | ")
  );

  shown.length = 0;
  fs.unlinkSync(path.join(evidence, "blob.bin"));
  await audit(goodClaims, evidence);
  check(
    "absence audit: a sound run gets as far as asking for the key",
    shown.some(([kind, message]) => kind === "warning" && /no SubQ API key/.test(message)) &&
      !shown.some(([kind]) => kind === "error"),
    shown.map(([kind, message]) => `${kind}: ${message.slice(0, 80)}`).join(" | ")
  );
}

// A quote altered after the fact must be caught by the same check, offline.
async function tamperCheck(workspace) {
  const source = path.join(workspace, "demo", "transcript", "run");
  const copy = fs.mkdtempSync(path.join(os.tmpdir(), "tampered-"));
  for (const name of fs.readdirSync(source)) fs.copyFileSync(path.join(source, name), path.join(copy, name));
  const responsePath = path.join(copy, "response.json");
  const text = fs.readFileSync(responsePath, "utf8");
  const real = "46 passed; 2 failed";
  check("tamper: the real CI quote is in the saved reply", text.includes(real));
  fs.writeFileSync(responsePath, text.split(real).join("48 passed; 0 failed"));

  const found = await replay(copy);
  const downgraded = found.filter((x) => x.d.message.startsWith("NOT RUN (downgraded)"));
  check(
    "tamper: a forged quote is downgraded to NOT RUN",
    downgraded.some((x) => /48 tests pass/.test(x.d.message)),
    `${downgraded.length} downgraded`
  );
}

// ---------------------------------------------------------------------------
// Judge path (call 016). These acceptance checks were written by Claude before
// the Savant call, as the target the call had to meet.

const DEMOS = ["transcript", "story", "drift", "drift-max", "absence"];
const webviewTabs = () =>
  vscode.window.tabGroups.all.flatMap((group) => group.tabs).filter((tab) => tab.input instanceof vscode.TabInputWebview);

// Stand in for VS Code's own dialogs and pickers for the length of `fn`,
// recording what the extension asked.
async function withStubs(stubs, fn) {
  const window = vscode.window;
  const saved = {};
  for (const name of Object.keys(stubs)) {
    saved[name] = window[name];
    window[name] = stubs[name];
  }
  try {
    return await fn();
  } finally {
    for (const name of Object.keys(saved)) window[name] = saved[name];
  }
}

async function waitForFindings() {
  for (let i = 0; i < 100 && ours().length === 0; i += 1) await sleep(100);
  return ours();
}

function absenceExpected(report) {
  return {
    error: report.claims.filter((c) => c.verdict === "FOUND").length,
    warning: report.claims.filter((c) => c.verdict === "CONTESTED" || c.verdict === "NOT_RUN").length,
    info: report.claims.filter((c) => c.verdict === "PROVEN_ABSENT").length,
  };
}

async function judgeChecks(workspace, extension) {
  const extDir = extension.extensionPath;
  const contributed = (extension.packageJSON.contributes.commands || []).map((c) => c.command);
  check("judge: command savantVerify.demo is in the Command Palette", contributed.includes("savantVerify.demo"));
  const commands = await vscode.commands.getCommands(true);
  check("judge: command savantVerify.demo is registered", commands.includes("savantVerify.demo"));

  // The five recorded runs ship inside the extension, byte for byte.
  for (const demo of DEMOS) {
    const shipped = path.join(extDir, "demos", demo);
    const source = path.join(workspace, "demo", demo, "run");
    const want = fs.readdirSync(source).sort();
    const have = fs.existsSync(shipped) ? fs.readdirSync(shipped).sort() : [];
    const same =
      JSON.stringify(have) === JSON.stringify(want) &&
      want.every((name) => fs.readFileSync(path.join(shipped, name)).equals(fs.readFileSync(path.join(source, name))));
    check(`judge: ${demo} run ships in the extension, byte-identical`, same, `${have.length} vs ${want.length} files`);
  }

  // Each demo opens from the extension with no folder dialog and no key, and
  // shows the same findings as the committed report.
  await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  const dialogs = [];
  for (const demo of DEMOS) {
    const report = JSON.parse(fs.readFileSync(path.join(workspace, "demo", demo, "report.json"), "utf8"));
    await vscode.commands.executeCommand("savantVerify.clear");
    const found = await withStubs(
      { showOpenDialog: async (options) => { dialogs.push(options); return undefined; } },
      async () => {
        await vscode.commands.executeCommand("savantVerify.demo", demo);
        return waitForFindings();
      }
    );
    const want = demo === "absence" ? absenceExpected(report) : expected(report);
    const got = actual(found);
    check(
      `judge: ${demo} demo opens with no dialog and matches report.json`,
      got.error === want.error && got.warning === want.warning && got.info === want.info && found.length > 0,
      `${got.error}/${got.warning}/${got.info} vs ${want.error}/${want.warning}/${want.info}`
    );
  }
  check("judge: no demo asked for a folder", dialogs.length === 0, `${dialogs.length} dialogs`);

  // One report panel, reused, and its title names the run it shows.
  // A retitle reaches the tab model asynchronously, so give it a moment.
  for (let i = 0; i < 30 && !(webviewTabs().length === 1 && /absence/i.test(webviewTabs()[0].label)); i += 1) {
    await sleep(100);
  }
  const tabs = webviewTabs();
  check("judge: one report panel after five demos", tabs.length === 1, `${tabs.length} panels`);
  check(
    "judge: the panel title names the last demo",
    tabs.length === 1 && /absence/i.test(tabs[0].label),
    tabs.map((t) => t.label).join(" | ")
  );

  // With no argument, the command offers the five demos in a picker.
  let offered = [];
  await vscode.commands.executeCommand("savantVerify.clear");
  await withStubs(
    {
      showQuickPick: async (items) => {
        offered = await items;
        return offered.find((item) => /story/i.test(item.label));
      },
    },
    async () => {
      await vscode.commands.executeCommand("savantVerify.demo");
      await waitForFindings();
    }
  );
  check(
    "judge: the demo picker lists the five demos, each with a description",
    offered.length === 5 &&
      DEMOS.every((demo) => offered.some((item) => item.label.toLowerCase().includes(demo))) &&
      offered.every((item) => (item.description || item.detail || "").trim().length > 0),
    offered.map((item) => item.label).join(" | ")
  );
  check("judge: picking a demo in the picker opens it", ours().length > 0);

  // The status-bar menu leads with the demos.
  let menu = [];
  await withStubs(
    { showQuickPick: async (items) => { menu = await items; return undefined; } },
    () => vscode.commands.executeCommand("savantVerify.menu")
  );
  check(
    "judge: the menu's first action opens a recorded demo",
    menu.length > 0 && menu[0].command === "savantVerify.demo" && /demo/i.test(menu[0].label),
    menu.map((item) => item.label).join(" | ")
  );

  // A folder that is not a saved run gets a plain message, not a raw error.
  const errors = [];
  await withStubs(
    {
      showOpenDialog: async () => [vscode.Uri.file(path.join(workspace, "demo", "transcript"))],
      showErrorMessage: async (message) => { errors.push(message); return undefined; },
    },
    () => vscode.commands.executeCommand("savantVerify.replay")
  );
  const plain = errors[0] || "";
  check(
    "judge: a folder with no saved run says what to pick instead",
    errors.length === 1 &&
      /bundle\.json/.test(plain) &&
      /recorded demo/i.test(plain) &&
      !/ENOENT|EntryNotFound|FileSystemError|Error:|\/work\//.test(plain),
    plain.slice(0, 160)
  );

  // No key: Audit... offers the recorded demos, and taking that offer works.
  const warnings = [];
  const inputs = path.join(workspace, "demo", "transcript", "inputs");
  await vscode.commands.executeCommand("savantVerify.clear");
  await withStubs(
    {
      showQuickPick: async (items) => (await items).find((item) => /transcript/i.test(item.label)),
      showOpenDialog: async () => [vscode.Uri.file(inputs)],
      showWarningMessage: async (message, ...buttons) => {
        warnings.push([message, buttons]);
        return buttons.find((button) => /recorded demo/i.test(String(button)));
      },
    },
    async () => {
      await vscode.commands.executeCommand("savantVerify.audit");
      await waitForFindings();
    }
  );
  check(
    "judge: with no key, Audit... offers a recorded demo",
    warnings.length > 0 && warnings[0][1].some((button) => /recorded demo/i.test(String(button))),
    JSON.stringify(warnings[0] || [])
  );
  check("judge: taking that offer opens the demo", ours().length > 0);

  // Getting Started: a walkthrough whose steps reach the demo command, with
  // every media file it names shipped in the extension.
  const walkthroughs = extension.packageJSON.contributes.walkthroughs || [];
  const steps = walkthroughs.flatMap((w) => w.steps || []);
  const media = steps.flatMap((s) => Object.values(s.media || {})).filter((v) => typeof v === "string" && !/^(\w+:|#)/.test(v));
  check(
    "judge: a Getting Started walkthrough links to the recorded demos",
    steps.some((s) => /command:savantVerify\.demo/.test(s.description || "")),
    `${walkthroughs.length} walkthrough(s), ${steps.length} step(s)`
  );
  check(
    "judge: every walkthrough media file ships in the extension",
    media.every((file) => fs.existsSync(path.join(extDir, file))),
    media.join(", ")
  );

  // Hover and Problems link each finding to its evidence lines.
  await vscode.commands.executeCommand("savantVerify.demo", "transcript");
  const transcript = await waitForFindings();
  const merged = transcript.find((x) => /PR #41 was merged/.test(x.d.message));
  const related = (merged && merged.d.relatedInformation) || [];
  check(
    "judge: a finding links to its evidence lines (pull-requests.json:403)",
    related.some((r) => r.location.uri.path.endsWith("pull-requests.json") && r.location.range.start.line + 1 === 403),
    related.map((r) => `${r.location.uri.path.split("/").pop()}:${r.location.range.start.line + 1}`).join(", ")
  );
  await vscode.commands.executeCommand("savantVerify.demo", "drift-max");
  const drift = await waitForFindings();
  const driftRelated = drift.flatMap((x) => x.d.relatedInformation || []);
  check(
    "judge: drift evidence links go to read-only bundled copies",
    driftRelated.length > 0 && driftRelated.every((r) => r.location.uri.scheme === "savant-verify-bundle"),
    `${driftRelated.length} links`
  );
  const unsafeRelated = [...transcript, ...drift]
    .flatMap((x) => x.d.relatedInformation || [])
    .filter((r) => UNSAFE.test(r.message));
  check("judge: no raw control/bidi characters in evidence links", unsafeRelated.length === 0, `${unsafeRelated.length} unsafe`);
}

// ---------------------------------------------------------------------------
// Quote marks (call 017). These acceptance checks were written by Claude
// before the Savant call, as the target the call had to meet.

// Rust's char::is_whitespace and normalize_whitespace (crates/core/src/verify.rs),
// written out here independently of the extension's own copy.
const RUST_WS = /[\t\n\u000B\f\r \u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000]+/gu;
const norm = (text) => String(text).replace(RUST_WS, " ").trim();
const stripNumbers = (quote) =>
  String(quote)
    .split("\n")
    .map((line) => {
      const tab = line.indexOf("\t");
      return tab > 0 && /^[0-9]+$/.test(line.slice(0, tab)) ? line.slice(tab + 1) : line;
    })
    .join("\n");

function citationsOf(item) {
  return [...(item.source ? [item.source] : []), ...(item.evidence || [])];
}

// Capture what the extension posts to a newly created report panel.
async function capturePanel(fn) {
  await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  const window = vscode.window;
  const original = window.createWebviewPanel;
  const posted = [];
  window.createWebviewPanel = (...args) => {
    const panel = original.apply(window, args);
    const webview = new Proxy(panel.webview, {
      get(target, prop) {
        if (prop === "postMessage") {
          return (message) => {
            posted.push(message);
            return target.postMessage(message);
          };
        }
        const value = Reflect.get(target, prop);
        return typeof value === "function" ? value.bind(target) : value;
      },
      set(target, prop, value) {
        return Reflect.set(target, prop, value);
      },
    });
    return new Proxy(panel, {
      get(target, prop) {
        if (prop === "webview") return webview;
        const value = Reflect.get(target, prop);
        return typeof value === "function" ? value.bind(target) : value;
      },
      set(target, prop, value) {
        return Reflect.set(target, prop, value);
      },
    });
  };
  try {
    await fn();
    for (let i = 0; i < 50 && posted.length === 0; i += 1) await sleep(100);
  } finally {
    window.createWebviewPanel = original;
  }
  return posted;
}

function blockSegments(block) {
  return (block && Array.isArray(block.lines) ? block.lines : []).flatMap((line) => line.segments || []);
}

async function quoteMarkChecks(workspace, extension) {
  const modulePath = path.join(extension.extensionPath, "quote-marks.js");
  check("marks: quote-marks.js ships in the extension", fs.existsSync(modulePath));
  if (!fs.existsSync(modulePath)) return;
  const marks = require(modulePath);
  check(
    "marks: quote-marks.js exports markRanges, splitLines and citedBlock",
    ["markRanges", "splitLines", "citedBlock"].every((name) => typeof marks[name] === "function")
  );

  // Rust's str::lines and the token-boundary rule, on small cases.
  check(
    "marks: splitLines matches Rust's str::lines",
    JSON.stringify(marks.splitLines("a\r\nb\n\nc\n")) === JSON.stringify(["a", "b", "", "c"]) &&
      JSON.stringify(marks.splitLines("")) === "[]" &&
      JSON.stringify(marks.splitLines("x\ry")) === JSON.stringify(["x\ry"])
  );
  check(
    "marks: a match must sit on token boundaries",
    marks.markRanges("cargo test --all", "test").length === 1 &&
      marks.markRanges("contest", "test").length === 0 &&
      JSON.stringify(marks.markRanges("a  b\n  c", "b c")) === JSON.stringify([[3, 8]])
  );

  // Parity with the web page (PR #9): every citation the core passes in the
  // four audit demos is marked, and the marked words are exactly the quote;
  // none of the citations the core failed is marked.
  let passed = 0;
  let exact = 0;
  let failed = 0;
  let failedMarked = 0;
  const misses = [];
  for (const demo of ["transcript", "story", "drift", "drift-max"]) {
    const report = JSON.parse(fs.readFileSync(path.join(workspace, "demo", demo, "report.json"), "utf8"));
    const bundle = JSON.parse(fs.readFileSync(path.join(workspace, "demo", demo, "run", "bundle.json"), "utf8"));
    const text = new Map(bundle.files.map((file) => [file.id, file.text]));
    for (const item of report.items) {
      for (const checked of citationsOf(item)) {
        const c = checked.citation || {};
        if (!checked.check) continue;
        const block = marks.citedBlock(
          text.get(c.file) || "",
          c.line_start,
          c.line_end,
          c.quote || "",
          Boolean(checked.check.stripped_line_numbers)
        );
        const markedText = blockSegments(block)
          .filter((segment) => segment.marked)
          .map((segment) => segment.text)
          .join(" ");
        if (checked.check.ok) {
          passed += 1;
          const want = norm(checked.check.stripped_line_numbers ? stripNumbers(c.quote) : c.quote);
          if (block && block.marked && norm(markedText) === want) exact += 1;
          else if (misses.length < 3) misses.push(`${demo} ${item.id} ${c.file}:${c.line_start}`);
        } else {
          failed += 1;
          if (block && block.marked) failedMarked += 1;
        }
      }
    }
  }
  check("marks: all 179 passing citations are marked exactly", passed === 179 && exact === 179, `${exact} of ${passed}; ${misses.join(", ")}`);
  check("marks: none of the 4 failed citations is marked", failed === 4 && failedMarked === 0, `${failedMarked} of ${failed}`);

  // Real line numbers, and the block is capped at 41 lines.
  const tReport = JSON.parse(fs.readFileSync(path.join(workspace, "demo", "transcript", "report.json"), "utf8"));
  const tBundle = JSON.parse(fs.readFileSync(path.join(workspace, "demo", "transcript", "run", "bundle.json"), "utf8"));
  const pr41 = tReport.items.find((item) => /PR #41 was merged/.test(item.subject));
  const ev = pr41.evidence[0].citation;
  const evText = tBundle.files.find((file) => file.id === ev.file).text;
  const evBlock = marks.citedBlock(evText, ev.line_start, ev.line_end, ev.quote, false);
  check(
    "marks: cited lines carry their real line numbers",
    evBlock && evBlock.lines.length === ev.line_end - ev.line_start + 1 &&
      evBlock.lines.every((line, index) => line.number === ev.line_start + index),
    evBlock ? evBlock.lines.map((line) => line.number).join(",") : "no block"
  );
  check(
    "marks: an impossible range gives no block",
    marks.citedBlock(evText, 5, 4, "x", false) === null &&
      marks.citedBlock(evText, 1, 100, "x", false) === null &&
      marks.citedBlock("one line", 3, 3, "x", false) === null
  );

  // The panel receives the marked lines with the report, already sanitized.
  const posted = await capturePanel(() => vscode.commands.executeCommand("savantVerify.demo", "transcript"));
  const message = posted.find((m) => m && m.type === "report");
  const cited = message && Array.isArray(message.cited) ? message.cited : [];
  check(
    "marks: the panel gets one cited entry per report item",
    Boolean(message) && cited.length === message.report.items.length,
    `${cited.length} entries`
  );
  const index = message ? message.report.items.findIndex((item) => /PR #41 was merged/.test(item.subject)) : -1;
  const entry = cited[index] || {};
  const sourceMarked = blockSegments(entry.source).filter((s) => s.marked).map((s) => s.text).join(" ");
  check(
    "marks: the panel marks the claim's words in its real line (session.md:9151)",
    entry.source && entry.source.lines[0].number === 9151 && /PR #41 has been merged into main/.test(sourceMarked),
    JSON.stringify(sourceMarked).slice(0, 100)
  );
  const evidenceMarked = blockSegments((entry.evidence || [])[0]).filter((s) => s.marked).length;
  check("marks: the panel marks the evidence quote too", evidenceMarked > 0, `${evidenceMarked} marked segments`);
  const allSegments = cited.flatMap((c) => [c.source, ...(c.evidence || [])]).flatMap(blockSegments);
  check(
    "marks: no raw control/bidi characters reach the panel",
    allSegments.length > 0 && allSegments.every((s) => typeof s.text === "string" && !UNSAFE.test(s.text.replace(/\n/g, ""))),
    `${allSegments.length} segments`
  );

  // Absence: each checked mention's place becomes a link to its lines.
  const aReport = JSON.parse(fs.readFileSync(path.join(workspace, "demo", "absence", "report.json"), "utf8"));
  const aPosted = await capturePanel(() => vscode.commands.executeCommand("savantVerify.demo", "absence"));
  const aMessage = aPosted.find((m) => m && m.type === "absence");
  const links = (aMessage && aMessage.links) || {};
  const ids = new Set(aReport.file_index.map((f) => f.id));
  const linkValues = Object.values(links);
  const viewPlaces = ((aMessage && aMessage.view && aMessage.view.claims) || [])
    .flatMap((claim) => claim.groups || [])
    .flatMap((group) => group.items || [])
    .map((item) => item.place);
  const linked = viewPlaces.filter((place) => Object.prototype.hasOwnProperty.call(links, place)).length;
  check(
    "absence marks: every quoted place in the panel is a link",
    viewPlaces.length > 0 && linked === viewPlaces.length,
    `${linked} of ${viewPlaces.length}`
  );
  check(
    "absence marks: each link names a file in the report and sane lines",
    linkValues.length > 0 &&
      linkValues.every((l) => ids.has(l.file) && Number.isInteger(l.line_start) && Number.isInteger(l.line_end) && l.line_start >= 1 && l.line_end >= l.line_start)
  );
}

async function showcase(workspace) {
  if (!process.env.SHOT_DIR) return;
  const report = JSON.parse(fs.readFileSync(path.join(workspace, "demo", "transcript", "report.json"), "utf8"));
  const item = report.items.find((i) => /48 tests pass/.test(i.subject));
  const claimsFile = report.file_index.find((f) => f.role === "claims");

  await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  await vscode.commands.executeCommand("notifications.clearAll");
  const recorder = spawn("ffmpeg", [
    "-loglevel", "error", "-y", "-f", "x11grab", "-framerate", "30", "-video_size", "1920x1080",
    "-i", process.env.DISPLAY, "-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p",
    path.join(process.env.SHOT_DIR, "vscode-flow.mp4"),
  ], { stdio: ["pipe", "ignore", "inherit"] });
  await sleep(1500);

  await replay(path.join(workspace, "demo", "transcript", "run"));
  await sleep(3500);
  screenshot("vscode-report");

  const doc = await vscode.workspace.openTextDocument(path.join(workspace, claimsFile.path));
  const editor = await vscode.window.showTextDocument(doc, vscode.ViewColumn.One);
  const line = item.source.citation.line_start - 1;
  const position = new vscode.Position(line, 4);
  editor.selection = new vscode.Selection(position, position);
  editor.revealRange(new vscode.Range(position, position), vscode.TextEditorRevealType.InCenter);
  await sleep(1500);
  await vscode.commands.executeCommand("workbench.actions.view.problems");
  await sleep(1500);
  await vscode.window.showTextDocument(doc, vscode.ViewColumn.One);
  await vscode.commands.executeCommand("editor.action.showHover");
  await sleep(3000);
  screenshot("vscode-hover");
  await sleep(2500);

  // drift-max: a finding about ripgrep's docs, shown on the bundled copy of
  // GUIDE.md because ripgrep is not this workspace.
  await vscode.commands.executeCommand("workbench.action.closePanel");
  const driftFound = await replay(path.join(workspace, "demo", "drift-max", "run"));
  await sleep(2500);
  await vscode.commands.executeCommand("notifications.clearAll");
  const wordFinding = driftFound.find((x) => /word-regexp/.test(x.d.message));
  if (wordFinding) {
    const driftDoc = await vscode.workspace.openTextDocument(wordFinding.uri);
    const driftEditor = await vscode.window.showTextDocument(driftDoc, vscode.ViewColumn.One);
    const at = new vscode.Position(wordFinding.d.range.start.line, 4);
    driftEditor.selection = new vscode.Selection(at, at);
    driftEditor.revealRange(new vscode.Range(at, at), vscode.TextEditorRevealType.InCenter);
    await sleep(1200);
    await vscode.commands.executeCommand("editor.action.showHover");
    await sleep(3000);
    screenshot("vscode-drift-hover");
    await sleep(2000);
  }

  recorder.stdin.write("q");
  await new Promise((resolve) => recorder.on("close", resolve));
}

async function run() {
  const workspace = vscode.workspace.workspaceFolders[0].uri.fsPath;
  fitWindow();
  await sleep(2000);

  const extension = vscode.extensions.all.find((e) => e.id.toLowerCase() === "wardeo.savant-verify");
  check("extension is installed", Boolean(extension));
  const contributed = ((extension && extension.packageJSON.contributes.commands) || []).map((c) => c.command);
  for (const id of ["savantVerify.setKey", "savantVerify.audit", "savantVerify.replay", "savantVerify.clear", "savantVerify.menu"]) {
    check(`command ${id} is in the Command Palette`, contributed.includes(id));
  }
  await extension.activate();
  const commands = await vscode.commands.getCommands(true);
  for (const id of ["savantVerify.setKey", "savantVerify.audit", "savantVerify.replay", "savantVerify.clear", "savantVerify.menu"]) {
    check(`command ${id} is registered after activation`, commands.includes(id));
  }

  for (const demo of ["transcript", "story", "drift", "drift-max"]) await demoChecks(workspace, demo);
  await absenceChecks(workspace);
  await absenceAuditChecks();

  await vscode.commands.executeCommand("savantVerify.clear");
  check("Clear Findings removes every finding", ours().length === 0);

  await tamperCheck(workspace);
  await judgeChecks(workspace, extension);
  await quoteMarkChecks(workspace, extension);
  await showcase(workspace);

  const failed = results.filter((r) => !r.ok).length;
  console.log(`\n=== VS Code e2e: ${results.length - failed} passed, ${failed} failed ===`);
  if (failed > 0) throw new Error(`${failed} check(s) failed`);
}

module.exports = { run };
