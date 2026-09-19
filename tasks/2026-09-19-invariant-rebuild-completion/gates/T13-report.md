# T13 — gate report

**Conformance:** yes — targeted verification confirmed the initial-resync gate, baseline-safe first comparison, cold-start behavior, health cutover, checker classifications, coverage, no-write proof, and the injected stderr logging seam against contract v2.
**Calibration:** delivery profile version 1 (including the approved unavailable-observation amendment) · contract / Review Frame version 2
**Passes:**
- **Pass 1:** found and fixed the v1 boundary findings by v2 re-cut: restored cold-start through the existing serialized `run_reconnect_resync` before the first SSE subscription; removed SweepOnly and sweep-freshness health plumbing; removed sweep-age JSON fields and bumped schema version 2 → 3; added cold-start, health, classification, persistence, no-write, and race coverage.
- **Pass 2:** verified the v2 lifecycle and health changes; found the first-pass checker/initial-resync race.
- **Targeted verification:** added `initial_resync_done` as a one-shot gate shared by initial resync and checker startup, proved no checker request before baseline, proved a running baseline produces no phantom `UNDER-REPORT`, added the new watch to the no-write inventory, and corrected stale prose and clippy coverage.
- **Final test completions:** routed all checker lines and the coverage summary through one injected writer; production buffers and binds the complete output to stderr, while the test drives the same pass through a buffer and asserts both directional lines and the summary.
**Residuals:** none above the line.

**Challenges:** none.
**Contested:** none.

**Deferred:** The single production `eprint!("{}", …)` binding is inspection-only, not fd-captured, so an extra `println!` added alongside the sink write would not be caught — the emitters themselves are enforced. This is below the line; no further review round is opened.
**Rejected:** none.
**Skipped:** none.

## Verification

- Focused checker/opencode suite: `cargo test -p dashboard --lib opencode::tests` — 30 passed.
- Focused baseline proof: `cargo test -p dashboard --lib checker_first_pass_after_baseline_has_no_phantom_under_report` — 1 passed.
- Full dashboard library suite: `cargo test -p dashboard --lib` — 797 passed.
- Criterion 9 exact gate: `make build && make test && make clippy && make fmt` — clean, exit status 0; workspace build, all 797 dashboard library tests plus workspace targets, clippy with `-D warnings`, and format check completed successfully.
- Final targeted reviewer verification: gate waits for initial resync, global failure keeps checker/SSE waiting, selective failure releases both, no phantom first comparison, watch inventory includes `initial_resync_done`, stale prose is fixed, and injected logging output is enforced.
- **Commit:** `3033a0d` (`T13: demote the reconcile sweep to a non-mutating divergence checker, restoring cold-start population`).
