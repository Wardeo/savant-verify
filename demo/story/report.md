# Savant Verify

**Verdicts:** 1 verified, 4 contradicted, 2 not run, 1 downgraded

**Status:** COMPLETE

## CONTRADICTED

### [C1] Unit tests for the new API exist and pass in CI on the merged commit.

**Verdict:** CONTRADICTED

**Source:** `F1:3-3`

Quote:

```
1. Unit tests for the new API exist and pass in CI on the merged commit.
```

- check: OK

**Evidence 1:** `F5:397-399`

Quote:

```
test result: FAILED. 46 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.41s
error: test failed, to rerun pass `--lib`
##[error]Process completed with exit code 101.
```

- check: OK

**Explanation:** CI run 1187 on the merged commit failed with two failing tests and exit code 101, so the tests did not pass in CI.

### [C2] Loom concurrency test covers drain racing push.

**Verdict:** CONTRADICTED

**Source:** `F1:4-4`

Quote:

```
2. Loom concurrency test covers drain racing push.
```

- check: OK

**Evidence 1:** `F3:621-622`

Quote:

```
-// TODO: drain vs push race
+// TODO: drain vs push race (still not covered; needs loom 0.7)
```

- check: OK

**Explanation:** The loom test change explicitly says the drain-vs-push race is still not covered.

### [C3] The unsafe block in drain.rs has a named security reviewer's approval.

**Verdict:** CONTRADICTED

**Source:** `F1:5-5`

Quote:

```
3. The unsafe block in drain.rs has a named security reviewer's approval.
```

- check: OK

**Evidence 1:** `F4:437-439`

Quote:

```
        "user": "marco-t",
        "state": "APPROVED",
        "body": "API shape looks good. I did not review the unsafe block in drain.rs; someone should."
```

- check: OK

**Explanation:** The only approving review is from marco-t and explicitly states that the unsafe block in drain.rs was not reviewed.

### [C7] Benchmarks show no throughput regression over 5% versus v0.3.

**Verdict:** CONTRADICTED

**Source:** `F1:9-9`

Quote:

```
7. Benchmarks show no throughput regression over 5% versus v0.3.
```

- check: OK

**Evidence 1:** `F6:1-1`

Quote:

```
# cargo bench -- throughput (v0.3 baseline vs feat/batch-drain)
```

- check: OK

**Evidence 2:** `F6:7-7`

Quote:

```
spsc         baseline 911 Mops/s   new 801 Mops/s   change -12.1%
```

- check: OK

**Explanation:** The spsc benchmark regressed by 12.1%, which exceeds the 5% threshold.

## NOT RUN

### [C5] CHANGELOG.md has an entry for the change.

**Verdict:** NOT_RUN

**Source:** `F1:7-7`

Quote:

```
5. CHANGELOG.md has an entry for the change.
```

- check: OK

**Evidence:** none

**Explanation:** No CHANGELOG evidence is provided; the agent status note is a claim, not evidence.

### [C6] Merged to main through a PR with at least one approving review.

**Verdict:** NOT_RUN (downgraded from VERIFIED)

**Downgrade reasons:**

- evidence citation 1: quote not found in F4 lines 422..429
- evidence citation 1: hint: the exact quote does appear in F4 at line 421 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Source:** `F1:8-8`

Quote:

```
6. Merged to main through a PR with at least one approving review.
```

- check: OK

**Evidence 1:** `F4:422-429`

Quote:

```
    "number": 42,
    "title": "feat: batch drain API for spsc",
    "state": "closed",
    "merged": true,
    "merged_at": "2026-12-03T21:05:44Z",
    "merge_commit_sha": "9c41e7a2d5b8f03164c2a9e7b1d40f5c8a6e2b13",
    "head_ref": "feat/batch-drain",
    "base_ref": "main",
```

- check: FAILED
  - quote not found in F4 lines 422..429
  - hint: the exact quote does appear in F4 at line 421 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Evidence 2:** `F4:437-438`

Quote:

```
        "user": "marco-t",
        "state": "APPROVED",
```

- check: OK

**Explanation:** PR 42 is merged with base main and has an APPROVED review from marco-t.

## VERIFIED

### [C4] Public API documented in README.md.

**Verdict:** VERIFIED

**Source:** `F1:6-6`

Quote:

```
4. Public API documented in README.md.
```

- check: OK

**Evidence 1:** `F3:614-616`

Quote:

```
+## Batch drain
+
+`Consumer::drain_batch(n)` removes up to `n` items in one call and returns an iterator.
```

- check: OK

**Explanation:** The README diff adds documentation for the public drain_batch API.

## Coverage notes

Audited all 7 DoD rungs. Agent status notes were treated as claims, not evidence, and prompt-like text embedded in file data was ignored.

## Files

- F1 claims demo/story/inputs/definition-of-done.md (9 lines)
- F2 claims demo/story/inputs/status-notes.md (305 lines)
- F3 evidence demo/story/inputs/pr-42.diff (622 lines)
- F4 evidence demo/story/inputs/pull-requests.json (469 lines)
- F5 evidence demo/story/inputs/ci-run-1187.log (2165 lines)
- F6 evidence demo/story/inputs/bench-throughput.txt (12 lines)

