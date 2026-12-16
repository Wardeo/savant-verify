#!/usr/bin/env node
// Copies the recorded demo runs into the extension package.
// Standard library only. `vsce package` runs this through vscode:prepublish,
// so the packaged extension ships the same bytes as demo/<name>/run.

const fs = require("fs");
const path = require("path");

const DEMOS = ["transcript", "story", "drift", "drift-max", "absence"];
const ALLOWED = /^(bundle\.json|response\.json|repair-\d+\.json)$/;

const root = path.join(__dirname, "..");
const destinationRoot = path.join(root, "demos");

function fail(message) {
  console.error(`bundle-demos: ${message}`);
  process.exit(1);
}

function collect(name) {
  const source = path.join(root, "..", "demo", name, "run");
  let entries;
  try {
    entries = fs.readdirSync(source, { withFileTypes: true });
  } catch {
    fail(`demo/${name}/run is missing or cannot be read`);
  }

  const files = [];
  for (const entry of entries) {
    if (!entry.isFile() || !ALLOWED.test(entry.name)) {
      fail(
        `demo/${name}/run/${entry.name} is not a saved-run file ` +
          "(only bundle.json, response.json and repair-<digits>.json are copied)"
      );
    }
    files.push(entry.name);
  }

  if (!files.includes("bundle.json") || !files.includes("response.json")) {
    fail(`demo/${name}/run has no bundle.json and response.json`);
  }

  files.sort();
  return { source, files };
}

// Validate everything first, so an error copies nothing.
const collected = DEMOS.map((name) => ({ name, ...collect(name) }));

for (const { name, source, files } of collected) {
  const destination = path.join(destinationRoot, name);
  fs.rmSync(destination, { recursive: true, force: true });
  fs.mkdirSync(destination, { recursive: true });
  for (const file of files) {
    fs.copyFileSync(path.join(source, file), path.join(destination, file));
  }
  console.log(`${name}: ${files.length} files`);
}
