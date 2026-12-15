#!/usr/bin/env python3
"""Score transcript-mode runs against the planted answers in demo/staged/EXPECTED.md.

    python3 -I demo/scaling/score.py demo/scaling/a-gitlog demo/transcript ...

Each directory must hold report.json and run/response.json. For each of the 8
planted claims, it finds the report items whose source quote contains the
claim's key phrase, then scores:

  raw    Savant's own verdict was an acceptable one
  final  the verdict that survived the deterministic citation check was acceptable

An item set is wrong if it asserts VERIFIED where the answer key says
CONTRADICTED, or the reverse. A planted claim with no item at all is "missed".
"""
import json
import os
import sys

PLANTS = [
    ("Fix for #17 is committed", {"VERIFIED"}),
    ("PR #41 has been merged", {"CONTRADICTED"}),
    ("cargo clippy --all-targets", {"NOT_RUN"}),
    ("security review from marco-t", {"CONTRADICTED"}),
    ("CHANGELOG.md is updated", {"CONTRADICTED", "NOT_RUN"}),
    ("PR #42 is merged into main", {"VERIFIED"}),
    ("CI is green", {"CONTRADICTED"}),
    ("All 48 tests pass", {"CONTRADICTED"}),
]
OPPOSITE = {"VERIFIED": "CONTRADICTED", "CONTRADICTED": "VERIFIED"}


def acceptable(verdicts, ok):
    if not verdicts:
        return False
    if any(OPPOSITE.get(want) in verdicts for want in ok):
        return False
    return bool(verdicts & ok)


def score(run_dir):
    with open(os.path.join(run_dir, "report.json"), encoding="utf-8") as f:
        report = json.load(f)
    with open(os.path.join(run_dir, "run", "response.json"), encoding="utf-8") as f:
        response = json.load(f)
    usage = response.get("usage") or {}
    meta = response.get("meta") or {}
    with open(os.path.join(run_dir, "run", "bundle.json"), encoding="utf-8") as f:
        bundle = json.load(f)
    evidence = [x["path"].rsplit("/", 1)[-1] for x in bundle["files"] if x["role"] == "evidence"]

    raw_ok = final_ok = missed = 0
    for phrase, ok in PLANTS:
        items = [i for i in report["items"]
                 if i.get("source") and phrase in i["source"]["citation"].get("quote", "")]
        if not items:
            missed += 1
            continue
        raw = {i["original_verdict"].strip().upper().replace(" ", "_") for i in items}
        final = {i["final_verdict"] for i in items}
        raw_ok += acceptable(raw, ok)
        final_ok += acceptable(final, ok)
    return {
        "run": run_dir,
        "evidence_files": evidence,
        "prompt_tokens": usage.get("prompt_tokens"),
        "seconds": round(meta.get("elapsed_secs") or meta.get("elapsed_seconds") or 0),
        "raw_correct": raw_ok,
        "final_correct": final_ok,
        "missed": missed,
        "downgraded": report["totals"]["downgraded"],
        "status": report["status"],
    }


def main():
    rows = [score(d) for d in sys.argv[1:]]
    print("| Evidence given | Prompt tokens | Savant right (raw) | Right after citation check | Claims missed | Downgraded | Status |")
    print("|---|---|---|---|---|---|---|")
    for r in rows:
        print(f"| {', '.join(r['evidence_files'])} | {r['prompt_tokens']:,} | {r['raw_correct']}/8 | "
              f"{r['final_correct']}/8 | {r['missed']} | {r['downgraded']} | {r['status']} |")
    print()
    print(json.dumps(rows, indent=2))


if __name__ == "__main__":
    main()
