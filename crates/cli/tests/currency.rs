//! `--superseded` / `--current` flags: parsing, precedence and recording.

use clap::Parser;
use savant_verify::{currency_overrides, Cli, Command, CommonRunArgs};
use savant_verify_core::bundle::{Bundle, Currency, Role};
use savant_verify_core::mode::Mode;

fn common_from(args: &[&str]) -> CommonRunArgs {
    let mut argv = vec!["savant-verify", "drift", "--docs", "d", "--code", "c"];
    argv.extend_from_slice(args);
    let cli = Cli::try_parse_from(argv).expect("parses");
    match cli.command {
        Command::Drift(args) => args.common,
        other => panic!("unexpected command {other:?}"),
    }
}

fn bundle() -> Bundle {
    Bundle::new(
        Mode::Drift,
        "n".to_string(),
        vec![
            (
                Role::Evidence,
                "docs/adr-0007.md".to_string(),
                "Status: Accepted".to_string(),
            ),
            (
                Role::Evidence,
                "docs/adr-0022.md".to_string(),
                "Status: Superseded".to_string(),
            ),
            (
                Role::Evidence,
                "src/lib.rs".to_string(),
                "fn x() {}".to_string(),
            ),
        ],
    )
}

#[test]
fn override_flags_are_repeatable_and_beat_detection() {
    let common = common_from(&[
        "--superseded",
        "adr-0007",
        "--current",
        "adr-0022",
        "--current",
        "src/",
    ]);
    let overrides = currency_overrides(&common).expect("valid");
    assert_eq!(overrides.len(), 3);

    let mut bundle = bundle();
    assert_eq!(bundle.files[0].currency, Currency::Current);
    assert_eq!(bundle.files[1].currency, Currency::Superseded);
    bundle.apply_currency_overrides(overrides);

    assert_eq!(bundle.files[0].currency, Currency::Superseded);
    assert_eq!(bundle.files[1].currency, Currency::Current);
    assert_eq!(bundle.files[2].currency, Currency::Current);
}

#[test]
fn overrides_are_recorded_in_the_saved_bundle_json() {
    let common = common_from(&["--superseded", "adr-0007"]);
    let mut bundle = bundle();
    bundle.apply_currency_overrides(currency_overrides(&common).expect("valid"));

    let saved = serde_json::to_value(&bundle).expect("serialize");
    assert_eq!(
        saved["currency_overrides"],
        serde_json::json!([{"path_substr": "adr-0007", "currency": "superseded"}])
    );
    assert_eq!(saved["files"][0]["currency"], "superseded");

    let loaded: Bundle = serde_json::from_value(saved).expect("reload");
    assert_eq!(loaded, bundle);
}

#[test]
fn empty_override_substring_is_refused() {
    let common = common_from(&["--superseded", ""]);
    let error = currency_overrides(&common).expect_err("refused");
    assert!(error.contains("--superseded"));
}

/// The committed demo runs were saved before currency existed. Replaying them
/// must give the same totals and verdicts as their committed report.json:
/// every file loads as `unknown`, and unknown never changes a verdict.
#[test]
fn committed_demo_replays_are_unchanged_by_currency() {
    use savant_verify::replay_from_dir;
    use savant_verify_core::verify::{Report, Verdict};
    use std::path::Path;

    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../demo");
    for name in ["drift", "drift-max", "story", "transcript"] {
        let outcome = replay_from_dir(&demo.join(name).join("run")).expect("replay");
        let committed: Report = serde_json::from_str(
            &std::fs::read_to_string(demo.join(name).join("report.json")).expect("report.json"),
        )
        .expect("committed report parses");

        assert_eq!(outcome.report.totals, committed.totals, "{name}");
        let verdicts = |report: &Report| -> Vec<(String, Verdict)> {
            report
                .items
                .iter()
                .map(|item| (item.id.clone(), item.final_verdict))
                .collect()
        };
        assert_eq!(verdicts(&outcome.report), verdicts(&committed), "{name}");
        assert!(outcome
            .report
            .items
            .iter()
            .all(|item| item.superseded_sources.is_empty()));
        let files_sent: usize = outcome.report.coverage.iter().map(|c| c.files_sent).sum();
        assert_eq!(files_sent, outcome.report.file_index.len(), "{name}");
    }
}
