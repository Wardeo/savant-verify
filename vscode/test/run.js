// Launch a real VS Code with the packaged extension and run suite.js inside it.
//
//   EXT_DIR    the unpacked vsix's `extension/` folder (what users install)
//   WORKSPACE  the repository root (demo/ paths in saved runs are relative to it)
//   SHOT_DIR   optional: where screenshots and a screen recording go
const fs = require("fs");
const path = require("path");
const { runTests } = require("@vscode/test-electron");

async function main() {
  const extensionDir = process.env.EXT_DIR;
  const workspace = process.env.WORKSPACE || "/work";
  if (!extensionDir) throw new Error("EXT_DIR is not set");

  // The suite must live inside the extension folder: VS Code hands each
  // extension its own `vscode` API object, and the suite needs the same one
  // the extension uses so it can stand in for the native folder picker.
  const suite = path.join(extensionDir, "e2e-suite.js");
  fs.copyFileSync(path.join(__dirname, "suite.js"), suite);

  const userData = "/tmp/vscode-e2e-user";
  fs.mkdirSync(path.join(userData, "User"), { recursive: true });
  fs.writeFileSync(
    path.join(userData, "User", "settings.json"),
    JSON.stringify(
      {
        "workbench.colorTheme": "Default Dark Modern",
        "workbench.startupEditor": "none",
        "workbench.tips.enabled": false,
        // Native title bar under Xvfb (no window manager) means no title bar
        // at all, so test-mode labels stay out of the screenshots.
        "window.titleBarStyle": "native",
        "git.enabled": false,
        "scm.diffDecorations": "none",
        "files.exclude": { "**/scratch*": true, "target": true, "submission": true },
        "workbench.editor.enablePreview": false,
        "window.commandCenter": false,
        "security.workspace.trust.enabled": false,
        "telemetry.telemetryLevel": "off",
        "update.mode": "none",
        "editor.fontSize": 15,
        "window.zoomLevel": 1,
        "editor.minimap.enabled": false,
        "chat.disableAIFeatures": true,
      },
      null,
      2
    )
  );

  await runTests({
    version: process.env.VSCODE_VERSION || "stable",
    extensionDevelopmentPath: extensionDir,
    extensionTestsPath: suite,
    launchArgs: [
      workspace,
      `--user-data-dir=${userData}`,
      "--disable-extensions",
      "--disable-gpu",
      "--no-sandbox",
      "--skip-welcome",
      "--skip-release-notes",
      "--disable-workspace-trust",
    ],
  });
}

main().catch((error) => {
  console.error(`E2E FAILED: ${error && error.message ? error.message : error}`);
  process.exit(1);
});
