use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use savant_verify::replay_from_dir;
use savant_verify_core::bundle::{Bundle, Role};
use savant_verify_core::mode::Mode;
use savant_verify_core::render::render_text;
use savant_verify_core::verify::Verdict;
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
            "savant-verify-replay-{}-{}-{}",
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
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn bundle() -> Bundle {
    Bundle::new(
        Mode::Transcript,
        "0123456789ab".to_string(),
        vec![
            (
                Role::Claims,
                "claims.md".to_string(),
                "agent says done\nAll 48 tests pass".to_string(),
            ),
            (
                Role::Evidence,
                "ci.log".to_string(),
                "test result: FAILED. 46 passed; 2 failed".to_string(),
            ),
        ],
    )
}

fn reply_content(evidence_quote: &str) -> String {
    json!({
        "items": [
            {
                "id": "C1",
                "subject": "The agent says the tests pass",
                "source": {
                    "file": "F1",
                    "line_start": 2,
                    "line_end": 2,
                    "quote": "All 48 tests pass"
                },
                "verdict": "VERIFIED",
                "evidence": [
                    {
                        "file": "F2",
                        "line_start": 1,
                        "line_end": 1,
                        "quote": evidence_quote
                    }
                ],
                "explanation": "Checked against the CI log."
            }
        ],
        "coverage_notes": null
    })
    .to_string()
}

fn response(content: &str, finish_reason: &str) -> Value {
    json!({
        "choices": [
            {
                "message": {
                    "content": content
                },
                "finish_reason": finish_reason
            }
        ],
        "usage": {
            "prompt_tokens": 10,
            "completion_tokens": 5,
            "total_tokens": 15
        },
        "meta": {
            "model": "test-model",
            "effort": "high",
            "http_status": 200,
            "elapsed_seconds": 0.01,
            "version": "0.1.0"
        }
    })
}

fn error_response() -> Value {
    json!({
        "error": "boom",
        "meta": {
            "model": "test-model",
            "effort": "high",
            "http_status": 500,
            "elapsed_seconds": 0.01,
            "version": "0.1.0"
        }
    })
}

fn write_run(dir: &TempDir, bundle: &Bundle, response: &Value) {
    let bundle_text = serde_json::to_string_pretty(bundle).expect("serialize bundle");
    fs::write(dir.path().join("bundle.json"), bundle_text).expect("write bundle");

    let response_text = serde_json::to_string_pretty(response).expect("serialize response");
    fs::write(dir.path().join("response.json"), response_text).expect("write response");
}

#[test]
fn correct_citation_stays_verified() {
    let dir = TempDir::new();
    let content = reply_content("test result: FAILED. 46 passed; 2 failed");
    write_run(&dir, &bundle(), &response(&content, "stop"));

    let outcome = replay_from_dir(dir.path()).expect("replay");
    let report = outcome.report;

    assert_eq!(report.items[0].final_verdict, Verdict::Verified);
    assert!(!report.items[0].downgraded);
    assert_eq!(report.exit_code(), 0);
}

#[test]
fn tampered_quote_is_downgraded() {
    let dir = TempDir::new();
    let content = reply_content("test result: OK. all tests passed");
    write_run(&dir, &bundle(), &response(&content, "stop"));

    let outcome = replay_from_dir(dir.path()).expect("replay");
    let report = outcome.report;
    let text = render_text(&report);

    assert_eq!(report.items[0].final_verdict, Verdict::NotRun);
    assert!(text.contains("downgraded"), "text was:\n{text}");
    assert_eq!(report.exit_code(), 1);
}

#[test]
fn finish_reason_length_gives_exit_two() {
    let dir = TempDir::new();
    let content = reply_content("test result: FAILED. 46 passed; 2 failed");
    write_run(&dir, &bundle(), &response(&content, "length"));

    let outcome = replay_from_dir(dir.path()).expect("replay");
    let report = outcome.report;

    assert_eq!(report.exit_code(), 2);
}

#[test]
fn error_response_gives_exit_two_and_shows_the_error() {
    let dir = TempDir::new();
    write_run(&dir, &bundle(), &error_response());

    let outcome = replay_from_dir(dir.path()).expect("replay");
    let report = outcome.report;
    let text = render_text(&report);

    assert_eq!(report.exit_code(), 2);
    assert!(text.contains("boom"), "text was:\n{text}");
}
