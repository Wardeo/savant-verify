Write the terminal CLI crate for `savant-verify`. The attached files are docs/DESIGN.md and the reviewed `savant-verify-core` crate. Use the core's public API as it actually is; do not change the core. If the core lacks something you need, write it in the CLI and say so in a note.

Write these files:

1. `crates/cli/Cargo.toml`: package `savant-verify` with binary `savant-verify`. Dependencies: `savant-verify-core = { path = "../core" }`, serde, serde_json (workspace), `clap = { version = "4", features = ["derive"] }`, `ureq = { version = "2", default-features = false, features = ["tls"] }` (rustls) and `getrandom = "0.2"`. Nothing else.
2. `crates/cli/src/main.rs` plus modules as you see fit:
   - Subcommands `transcript`, `drift` and `story`, which share these options:
     - `--claims PATH` and `--evidence PATH`, each repeatable. A PATH may be a file or a directory, walked recursively in sorted order.
     - Mode aliases: `--docs` means claims and `--code` means evidence for drift; `--dod` and `--notes` mean claims for story.
     - `--ext rs,md,...`: when given, only files with these extensions are taken from directories. Explicit file paths are always taken.
     - `--exclude SUBSTR`, repeatable.
     - `--model` (default `subq-savant-1.4`), `--effort low|high|max` (default high), `--max-input-tokens` (default 3600000), `--allow-truncate`, `--max-items` (default 60).
     - `--out FILE.md`, `--json FILE.json`, `--save-run DIR` and `--dry-run`. A dry run prints the file index, the token estimate and the budget decision, then makes no call.
   - Directory walking skips `.git`, `target` and `node_modules`, symlinks, files containing a NUL byte in the first 8 KiB, and files over 4 MiB. Every skip is counted and listed in a "skipped inputs" note, and those notes are added to the report's run notes. Paths in the bundle are relative to the directory given, prefixed with that directory's own name.
   - At least one claims file and one evidence file are required; otherwise exit 2 with a clear message.
   - The nonce is 12 hex chars from getrandom.
   - The API key comes only from env `SUBQ_API_KEY`, and the base URL from env `SUBQ_BASE_URL` (default `https://api.subq.ai/v1`). Never print, log or save the key. With no key and no `--dry-run`, exit 2 with "SUBQ_API_KEY is not set; no Savant call was made."
   - POST `{base}/chat/completions` with `{model, messages, reasoning_effort}`. Timeout 45 minutes. Read the body with a 64 MiB cap. On a transport error, a non-2xx status, an unparseable body or missing choices, build `Report::failed` with a sanitized reason (include the HTTP status and at most 300 chars of the error body) and still write every requested output.
   - Print progress to stderr: file count, token estimate, "calling Savant…", and elapsed seconds plus usage when done.
   - `--save-run DIR` writes `bundle.json` (the serialized Bundle) and `response.json`. The latter is the full raw API response, or `{"error": "..."}`, plus a `meta` object holding model, effort, HTTP status, elapsed seconds and the `savant-verify` version.
   - Subcommand `replay DIR [--out] [--json]` loads those two files, then parses, verifies and renders with no network call.
   - Print `render_text` to stdout. Exit with `report.exit_code()`.
3. `crates/cli/tests/replay.rs`: integration tests that build a tiny bundle in a temp dir (std only, no tempfile crate: use `std::env::temp_dir()` plus a unique name), write a fake `response.json` and run the `replay` logic through a library function (put the logic in `crates/cli/src/lib.rs` so it can be tested). Assert:
   - a correct citation stays VERIFIED;
   - a tampered quote is downgraded to NOT_RUN, the report text contains the word "downgraded", and the exit code is 1;
   - a response with `finish_reason: "length"` gives exit code 2;
   - an error response gives exit 2 with the error in the report.

Constraints: no `unsafe`, no `unwrap()` or `expect()` outside tests, and every error path has a clear message. Only write the files listed.
