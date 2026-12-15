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

  await vscode.commands.executeCommand("savantVerify.clear");
  check("Clear Findings removes every finding", ours().length === 0);

  await tamperCheck(workspace);
  await showcase(workspace);

  const failed = results.filter((r) => !r.ok).length;
  console.log(`\n=== VS Code e2e: ${results.length - failed} passed, ${failed} failed ===`);
  if (failed > 0) throw new Error(`${failed} check(s) failed`);
}

module.exports = { run };
