# Story RQ-88: batch drain API for spsc — Definition of Done

1. Unit tests for the new API exist and pass in CI on the merged commit.
2. Loom concurrency test covers drain racing push.
3. The unsafe block in drain.rs has a named security reviewer's approval.
4. Public API documented in README.md.
5. CHANGELOG.md has an entry for the change.
6. Merged to main through a PR with at least one approving review.
7. Benchmarks show no throughput regression over 5% versus v0.3.
