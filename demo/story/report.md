# Savant Verify

**Verdicts:** 2 verified, 4 contradicted, 1 not run, 0 downgraded, 0 repaired

**Status:** COMPLETE

## CONTRADICTED

### [C1] DoD 1: unit tests for the new API exist and pass in CI on the merged commit

**Verdict:** CONTRADICTED

**Source:** `F1:3-3`

Quote:

```
1. Unit tests for the new API exist and pass in CI on the merged commit.
```

- check: OK

**Evidence 1:** `F4:424-426`

Quote:

```
"merged": true,
    "merged_at": "2026-12-03T21:05:44Z",
    "merge_commit_sha": "9c41e7a2d5b8f03164c2a9e7b1d40f5c8a6e2b13",
```

- check: OK

**Evidence 2:** `F5:2-2`

Quote:

```
commit: 9c41e7a2d5b8f03164c2a9e7b1d40f5c8a6e2b13
```

- check: OK

**Evidence 3:** `F5:397-399`

Quote:

```
test result: FAILED. 46 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.41s
error: test failed, to rerun pass `--lib`
##[error]Process completed with exit code 101.
```

- check: OK

**Explanation:** PR 42 was merged at commit 9c41e7a..., but the CI log for that same commit shows a failed test run with 2 failing tests and exit code 101, so the CI-pass condition is not met.

### [C2] DoD 2: loom concurrency test covers drain racing push

**Verdict:** CONTRADICTED

**Source:** `F1:4-4`

Quote:

```
2. Loom concurrency test covers drain racing push.
```

- check: OK

**Evidence 1:** `F3:622-622`

Quote:

```
+// TODO: drain vs push race (still not covered; needs loom 0.7)
```

- check: OK

**Explanation:** The loom test diff leaves the drain-vs-push race as a TODO and explicitly says it is still not covered.

### [C3] DoD 3: unsafe block in drain.rs has a named security reviewer's approval

**Verdict:** CONTRADICTED

**Source:** `F1:5-5`

Quote:

```
3. The unsafe block in drain.rs has a named security reviewer's approval.
```

- check: OK

**Evidence 1:** `F4:437-437`

Quote:

```
"user": "marco-t",
```

- check: OK

**Evidence 2:** `F4:438-438`

Quote:

```
"state": "APPROVED",
```

- check: OK

**Evidence 3:** `F4:439-439`

Quote:

```
"body": "API shape looks good. I did not review the unsafe block in drain.rs; someone should."
```

- check: OK

**Explanation:** The approving review by marco-t explicitly says he did not review the unsafe block and that someone should; no named security reviewer approval is present.

### [C7] DoD 7: benchmarks show no throughput regression over 5% versus v0.3

**Verdict:** CONTRADICTED

**Source:** `F1:9-9`

Quote:

```
7. Benchmarks show no throughput regression over 5% versus v0.3.
```

- check: OK

**Evidence 1:** `F6:7-7`

Quote:

```
spsc         baseline 911 Mops/s   new 801 Mops/s   change -12.1%
```

- check: OK

**Explanation:** The spsc benchmark drops from 911 to 801 Mops/s, a 12.1% regression, which exceeds the allowed 5%.

## NOT RUN

### [C5] DoD 5: CHANGELOG.md has an entry for the change

**Verdict:** NOT_RUN

**To settle this, provide:** Diff or merged-file excerpt of the CHANGELOG.md entry for the batch drain change

**History:**

- round 1: Savant said NOT_RUN

**Source:** `F1:7-7`

Quote:

```
5. CHANGELOG.md has an entry for the change.
```

- check: OK

**Evidence:** none

**Explanation:** Re-checked F3, F4, F5 and F6: the PR diff (F3) touches only src/drain.rs, README.md and tests/loom.rs; the PR record (F4), the CI log (F5) and the benchmarks (F6) contain no CHANGELOG.md entry. The only mention of a CHANGELOG update is the agent's status note in F2, which is a claim, not evidence.

## VERIFIED

### [C4] DoD 4: public API documented in README.md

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

**Explanation:** The README diff adds a Batch drain section documenting Consumer::drain_batch(n).

### [C6] DoD 6: merged to main through a PR with at least one approving review

**Verdict:** VERIFIED

**Source:** `F1:8-8`

Quote:

```
6. Merged to main through a PR with at least one approving review.
```

- check: OK

**Evidence 1:** `F4:424-424`

Quote:

```
"merged": true,
```

- check: OK

**Evidence 2:** `F4:428-428`

Quote:

```
"base_ref": "main",
```

- check: OK

**Evidence 3:** `F4:437-437`

Quote:

```
"user": "marco-t",
```

- check: OK

**Evidence 4:** `F4:438-438`

Quote:

```
"state": "APPROVED",
```

- check: OK

**Explanation:** PR 42 was merged with base ref main and has an APPROVED review from marco-t.

## Repair rounds

- Round 2: asked 1, changed 0

## Coverage notes

Audited all 7 DoD rungs in F1. Agent status notes in F2 were treated as claims, not evidence.

## Coverage

**Coverage: 4 of 4 evidence files cited**

**Coverage: 1 of 2 claims files cited**

Uncited claims files (1):

- F2 demo/story/inputs/status-notes.md

## Files

- F1 claims demo/story/inputs/definition-of-done.md (9 lines)
- F2 claims demo/story/inputs/status-notes.md (305 lines)
- F3 evidence demo/story/inputs/pr-42.diff (622 lines)
- F4 evidence demo/story/inputs/pull-requests.json (469 lines)
- F5 evidence demo/story/inputs/ci-run-1187.log (2165 lines)
- F6 evidence demo/story/inputs/bench-throughput.txt (12 lines)

