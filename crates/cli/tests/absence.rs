use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use savant_verify::replay_absence_from_dir;
use savant_verify_core::absence::AbsenceVerdict;
use savant_verify_core::absence_render::{
    render_absence_json, render_absence_markdown, render_absence_text,
};
use savant_verify_core::bundle::{Bundle, Role};
use savant_verify_core::mode::Mode;
use serde_json::{json, Value};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new() -> Self {
        let unique = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "savant-verify-absence-{}-{}-{}",
            std::process::id(),
            unique,
            nanos
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.path.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(&path, text).expect("write file");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn binary() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_savant-verify"));
    command.env_remove("SUBQ_API_KEY");
    command.env_remove("SUBQ_BASE_URL");
    command
}

#[test]
fn absence_dry_run_needs_no_key_and_prints_occurrences() {
    let dir = TempDir::new();
    let claims = dir.write("claims.md", "## A1 No daemon\nterms: daemon\n");
    let evidence = dir.path().join("evidence");
    fs::create_dir_all(&evidence).expect("evidence dir");
    fs::write(evidence.join("daemon.log"), "daemon binds\n").expect("evidence file");

    let output = binary()
        .arg("absence")
        .arg("--claims")
        .arg(&claims)
        .arg("--evidence")
        .arg(&evidence)
        .arg("--dry-run")
        .output()
        .expect("run");

    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("A1  No daemon\n"), "{stdout}");
    assert!(stdout.contains("  1 occurrence in 1 file:"), "{stdout}");
    assert!(stdout.contains("daemon.log (F2): 1"), "{stdout}");
    // UX 4: the answer first, then the budget and the next step.
    let budget = stdout.find("Budget: ").expect("budget line");
    let next = stdout
        .find("Next: run again without --dry-run (needs SUBQ_API_KEY).")
        .expect("next line");
    let index = stdout.find("Index: 2 files").expect("index line");
    assert!(budget < next && next < index, "{stdout}");
    assert!(stdout.contains(" tokens. OK."), "{stdout}");
}

#[test]
fn absence_refuses_two_claims_files() {
    let dir = TempDir::new();
    let one = dir.write("one.md", "## A1 No daemon\nterms: daemon\n");
    let two = dir.write("two.md", "## A2 No listener\nterms: listener\n");
    let evidence = dir.write("evidence.log", "daemon binds\n");

    let output = binary()
        .arg("absence")
        .arg("--claims")
        .arg(&one)
        .arg("--claims")
        .arg(&two)
        .arg("--evidence")
        .arg(&evidence)
        .output()
        .expect("run");

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Only one --claims file is allowed; got "),
        "{stderr}"
    );
    assert!(stderr.contains("Merge them into one file."), "{stderr}");
    assert!(!stderr.contains("SUBQ_API_KEY"), "{stderr}");
}

#[test]
fn absence_claims_errors_exit_2_before_any_call() {
    let dir = TempDir::new();
    let claims = dir.write("claims.md", "## A1 This claim has no terms line\n");
    let evidence = dir.write("evidence.log", "daemon binds\n");

    let output = binary()
        .arg("absence")
        .arg("--claims")
        .arg(&claims)
        .arg("--evidence")
        .arg(&evidence)
        .output()
        .expect("run");

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("claims.md line 1: "), "{stderr}");
    assert!(stderr.contains("terms:"), "{stderr}");
    assert!(stderr.contains("1 problem:"), "{stderr}");
    assert!(!stderr.contains("SUBQ_API_KEY"), "{stderr}");
}

fn response(content: &str) -> Value {
    json!({
        "choices": [{
            "message": {"content": content},
            "finish_reason": "stop"
        }],
        "usage": {"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15},
        "meta": {
            "model": "test-model",
            "finish_reason": "stop",
            "max_occurrences": 300
        }
    })
}

#[test]
fn absence_replay_is_byte_identical() {
    let dir = TempDir::new();
    let bundle = Bundle::new(
        Mode::Absence,
        "0123456789ab".to_string(),
        vec![
            (
                Role::Claims,
                "claims.md".to_string(),
                "## A1 No daemon\nterms: daemon\n".to_string(),
            ),
            (
                Role::Evidence,
                "daemon.log".to_string(),
                "daemon binds\n".to_string(),
            ),
        ],
    );
    fs::write(
        dir.path().join("bundle.json"),
        serde_json::to_string_pretty(&bundle).expect("bundle json"),
    )
    .expect("write bundle");

    let first_reply = json!({
        "claims": [{
            "id": "A1",
            "mentions": [{
                "file": "F2",
                "line_start": 1,
                "line_end": 1,
                "quote": "wrong quote",
                "stance": "unrelated",
                "note": "first try"
            }],
            "searched_for": "daemon",
            "explanation": "First try."
        }],
        "coverage_notes": null
    })
    .to_string();
    fs::write(
        dir.path().join("response.json"),
        serde_json::to_string_pretty(&response(&first_reply)).expect("response json"),
    )
    .expect("write response");

    let repair_reply = json!({
        "claims": [{
            "id": "A1",
            "mentions": [{
                "file": "F2",
                "line_start": 1,
                "line_end": 1,
                "quote": "daemon binds",
                "stance": "unrelated",
                "note": "second try"
            }],
            "searched_for": "daemon",
            "explanation": "Second try."
        }],
        "coverage_notes": null
    })
    .to_string();
    let repair = json!({
        "round": 2,
        "messages_tail": [{"role": "user", "content": "repair feedback"}],
        "response": response(&repair_reply),
        "meta": {"model": "test-model", "finish_reason": "stop"}
    });
    fs::write(
        dir.path().join("repair-2.json"),
        serde_json::to_string_pretty(&repair).expect("repair json"),
    )
    .expect("write repair");

    let first = replay_absence_from_dir(dir.path())
        .expect("first replay")
        .report;
    let second = replay_absence_from_dir(dir.path())
        .expect("second replay")
        .report;

    assert_eq!(first.claims[0].verdict, AbsenceVerdict::ProvenAbsent);
    assert_eq!(render_absence_text(&first), render_absence_text(&second));
    assert_eq!(
        render_absence_markdown(&first),
        render_absence_markdown(&second)
    );
    assert_eq!(render_absence_json(&first), render_absence_json(&second));
}

fn stderr_of(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn missing_key_is_reported_before_any_budget_line() {
    // UX 5.
    let dir = TempDir::new();
    let claims = dir.write("claims.md", "## A1 No daemon\nterms: daemon\n");
    let evidence = dir.write("evidence.log", "daemon binds\n");
    let output = binary()
        .args(["absence", "--claims"])
        .arg(&claims)
        .arg("--evidence")
        .arg(&evidence)
        .output()
        .expect("run");
    assert_eq!(output.status.code(), Some(2));
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("SUBQ_API_KEY is not set, so Savant was not called. Set it (export SUBQ_API_KEY=...) and run again, or add --dry-run"),
        "{stderr}"
    );
    assert!(!stderr.contains("Budget"), "{stderr}");
    assert!(!stderr.contains("files: 2"), "{stderr}");
}

#[test]
fn missing_paths_name_the_flag_they_came_from() {
    // UX 6 and 7.
    let dir = TempDir::new();
    let claims = dir.write("claims.md", "## A1 No daemon\nterms: daemon\n");
    let output = binary()
        .args(["absence", "--claims"])
        .arg(&claims)
        .args(["--evidence", "/nope-not-here"])
        .output()
        .expect("run");
    assert_eq!(output.status.code(), Some(2));
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("--evidence /nope-not-here does not exist. Check the path (inside Docker, is it mounted?)."),
        "{stderr}"
    );

    let output = binary()
        .args(["absence", "--evidence"])
        .arg(dir.path())
        .output()
        .expect("run");
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr_of(&output).contains("--claims is required: point it at your claims Markdown file"),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn allow_truncate_is_refused_before_calling_savant() {
    // UX 13.
    let dir = TempDir::new();
    let claims = dir.write("claims.md", "## A1 No daemon\nterms: daemon\n");
    let evidence = dir.write("evidence.log", "daemon binds\n");
    let output = binary()
        .env("SUBQ_API_KEY", "test-key-not-real")
        .args(["absence", "--claims"])
        .arg(&claims)
        .arg("--evidence")
        .arg(&evidence)
        .args(["--max-input-tokens", "1", "--allow-truncate"])
        .output()
        .expect("run");
    assert_eq!(output.status.code(), Some(2));
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains(
            "Evidence must be cut to fit, so every claim would be NOT RUN. Not calling Savant."
        ),
        "{stderr}"
    );
    assert!(!stderr.contains("Calling Savant"), "{stderr}");
}

#[cfg(unix)]
#[test]
fn unreadable_paths_are_refused_before_calling_savant() {
    // Review fix R38: the run could only be NOT RUN, so no tokens are spent.
    let dir = TempDir::new();
    let claims = dir.write("claims.md", "## A1 No daemon\nterms: daemon\n");
    let evidence = dir.path().join("evidence");
    fs::create_dir_all(&evidence).expect("evidence dir");
    fs::write(evidence.join("guide.md"), "daemon is local\n").expect("guide");
    std::os::unix::fs::symlink(evidence.join("guide.md"), evidence.join("link.md"))
        .expect("symlink");
    let output = binary()
        .env("SUBQ_API_KEY", "test-key-not-real")
        .args(["absence", "--claims"])
        .arg(&claims)
        .arg("--evidence")
        .arg(&evidence)
        .output()
        .expect("run");
    assert_eq!(output.status.code(), Some(2));
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains(
            "1 path could not be read, so every claim would be NOT RUN. Not calling Savant."
        ),
        "{stderr}"
    );
    assert!(stderr.contains("evidence/link.md (symlink)"), "{stderr}");
    assert!(!stderr.contains("Calling Savant"), "{stderr}");

    // Leaving the path out on purpose is a scope choice, so the run may go on
    // (it stops later, at the fake key, which is all this test needs).
    let excluded = binary()
        .env("SUBQ_API_KEY", "test-key-not-real")
        .env("SUBQ_BASE_URL", "http://127.0.0.1:9")
        .args(["absence", "--claims"])
        .arg(&claims)
        .arg("--evidence")
        .arg(&evidence)
        .args(["--exclude", "link.md"])
        .output()
        .expect("run");
    let stderr = stderr_of(&excluded);
    assert!(!stderr.contains("could not be read"), "{stderr}");
    assert!(stderr.contains("Calling Savant"), "{stderr}");
}

#[test]
fn claims_errors_never_print_raw_control_characters() {
    // Review fix M5.
    let dir = TempDir::new();
    let claims = dir.write("claims.md", "## A\u{1b}[2J1 x\nterms: \u{202e}a\n");
    let evidence = dir.write("evidence.log", "daemon binds\n");
    let output = binary()
        .args(["absence", "--claims"])
        .arg(&claims)
        .arg("--evidence")
        .arg(&evidence)
        .output()
        .expect("run");
    assert_eq!(output.status.code(), Some(2));
    let stderr = stderr_of(&output);
    assert!(!stderr.contains('\u{1b}'), "{stderr:?}");
    assert!(!stderr.contains('\u{202e}'), "{stderr:?}");
    assert!(stderr.contains("\\u{1B}"), "{stderr}");
}

#[test]
fn absence_help_explains_its_flags_and_takes_no_max_items() {
    // UX 8.
    let output = binary().args(["absence", "--help"]).output().expect("run");
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(!help.contains("--max-items"), "{help}");
    for flag in [
        "--claims",
        "--evidence",
        "--dry-run",
        "--max-occurrences",
        "--verbose",
    ] {
        assert!(help.contains(flag), "{flag} missing:\n{help}");
    }
    assert!(help.contains("Examples:"), "{help}");

    let output = binary()
        .args(["absence", "--max-items", "5", "--dry-run"])
        .output()
        .expect("run");
    assert_eq!(output.status.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn dry_run_lists_unreadable_paths_in_full_and_near_misses() {
    // Review fix H1 (dry-run side) and UX 4, UX 16.
    let dir = TempDir::new();
    let claims = dir.write(
        "claims.md",
        "## A3 Nothing says ripgrep follows symbolic links\nterms: symbolic link\n",
    );
    let evidence = dir.path().join("evidence");
    fs::create_dir_all(&evidence).expect("evidence dir");
    fs::write(
        evidence.join("guide.md"),
        "Symbolic links are not followed.\n",
    )
    .expect("guide");
    fs::write(evidence.join("logo.png"), "png").expect("png");
    std::os::unix::fs::symlink(evidence.join("guide.md"), evidence.join("link.md"))
        .expect("symlink");

    let output = binary()
        .args(["absence", "--claims"])
        .arg(&claims)
        .arg("--evidence")
        .arg(&evidence)
        .args(["--ext", "md", "--dry-run"])
        .output()
        .expect("run");
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("A3 term \"symbolic link\": 0 whole-word matches; 1 more inside longer words (\"symbolic links\"). Add those forms as terms if they should count."),
        "{stdout}"
    );
    assert!(stdout.contains("1 path could not be read"), "{stdout}");
    assert!(stdout.contains("evidence/link.md (symlink)"), "{stdout}");
    assert!(
        stdout.contains("Skipped 2 paths (1 by --ext, 1 symlink); add --verbose to list them."),
        "{stdout}"
    );
    assert!(!stdout.contains("Files ("), "{stdout}");

    let verbose = binary()
        .args(["absence", "--claims"])
        .arg(&claims)
        .arg("--evidence")
        .arg(&evidence)
        .args(["--ext", "md", "--dry-run", "--verbose"])
        .output()
        .expect("run");
    let stdout = String::from_utf8_lossy(&verbose.stdout);
    assert!(stdout.contains("Files (2):"), "{stdout}");
    assert!(stdout.contains("Skipped paths (2):"), "{stdout}");
}

#[test]
fn replay_of_a_bundle_with_an_unreadable_path_is_incomplete() {
    // Review fix H1: bundle.json carries the skip, so replay blocks too.
    use savant_verify_core::bundle::{SkipCause, SkippedPath};
    let dir = TempDir::new();
    let mut bundle = Bundle::new(
        Mode::Absence,
        "0123456789ab".to_string(),
        vec![
            (
                Role::Claims,
                "claims.md".to_string(),
                "## A1 No zzz\nterms: zzzz\n".to_string(),
            ),
            (Role::Evidence, "a.log".to_string(), "nothing\n".to_string()),
        ],
    );
    bundle.skipped.push(SkippedPath {
        path: "evidence/blob.bin".to_string(),
        reason: "contains a NUL byte in the first 8 KiB".to_string(),
        kind: SkipCause::NulByte.kind(),
        cause: SkipCause::NulByte,
    });
    fs::write(
        dir.path().join("bundle.json"),
        serde_json::to_string_pretty(&bundle).expect("bundle json"),
    )
    .expect("write bundle");
    let reply = json!({"claims": [{"id": "A1", "mentions": []}]}).to_string();
    fs::write(
        dir.path().join("response.json"),
        serde_json::to_string_pretty(&response(&reply)).expect("response json"),
    )
    .expect("write response");

    let report = replay_absence_from_dir(dir.path()).expect("replay").report;
    assert_eq!(report.exit_code(), 2);
    assert_eq!(report.claims[0].verdict, AbsenceVerdict::NotRun);
    let text = render_absence_text(&report);
    assert!(text.contains("evidence/blob.bin was not read"), "{text}");
}

#[cfg(unix)]
#[test]
fn dry_run_paths_are_escaped() {
    // Review fix M5: a hostile file name cannot write to the terminal.
    let dir = TempDir::new();
    let claims = dir.write("claims.md", "## A1 No daemon\nterms: daemon\n");
    let evidence = dir.path().join("evidence");
    fs::create_dir_all(&evidence).expect("evidence dir");
    fs::write(evidence.join("bad\u{1b}[2Jname.log"), "daemon binds\n").expect("evidence file");
    let output = binary()
        .args(["absence", "--claims"])
        .arg(&claims)
        .arg("--evidence")
        .arg(&evidence)
        .arg("--dry-run")
        .output()
        .expect("run");
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!stdout.contains('\u{1b}'), "{stdout:?}");
    assert!(stdout.contains("bad\\u{1B}[2Jname.log"), "{stdout}");
}
