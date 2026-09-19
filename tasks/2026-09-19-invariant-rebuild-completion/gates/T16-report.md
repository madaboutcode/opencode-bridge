# T16 — gate report

**Conformance:** yes — the reviewer’s explicit pass-2 verdict against sealed contract v2 is criteria 1–9 PASS; criterion 10 is clean after the final workspace gate.
**Calibration:** delivery profile version 1 · contract / Review Frame version 2
**Passes:**
- **Pass 1:** found and fixed missing T17 deletion-gate obligations, missing cadence/lifecycle justification, untested Darwin errno-to-observation mapping, a tautological no-write fixture, and a weak boolean assertion. The implementation now records the T17 obligations in the Claude adapter CONTRACT, documents the 30-second cadence and its cost, adds a deterministic `kill_zero`/`map_kill_result` seam covering `ESRCH`, `EPERM`, other errors, and TOCTOU sampling, snapshots real mapper/registry/publication state around a checker pass, and asserts both v2 blocking findings plus recorded-only recycled-PID cells.
- **Pass 2:** verified all five pass-1 fixes and performed a fresh scan. It found a format-gate defect (two double-blank-line locations); those were fixed and `cargo fmt --check` was rerun clean. No above-the-line residuals remained. A below-the-line misleading test name was also corrected.

**Residuals:** none above the line.

**Challenges:** The pass-1 reviewer challenged the v1 Review Frame’s treatment of `RECYCLED_PID × attention_bearing` as recorded-only: a different birth token proves the original process is dead, so it is the same deletion hazard as `PID_DEAD × attention_bearing`. The advisor accepted that frame challenge and sealed contract / Review Frame v2, which defines `RECYCLED_PID_WHILE_ATTENTION_BEARING` as a separate blocking finding and requires zero findings of either blocking class before T17. The v2 frame is implemented and tested; no profile challenge remains.
**Contested:** Reviewer’s v1 classification: recycled-PID attention samples were recorded-only because v1 named only the PID-dead cell; implementer’s disposition: held the change for the advisor rather than inventing a competing contract rule; advisor’s v2 disposition: the challenge is correct, preserve both names and make both cells `BLOCKS_T17`. Pass 2 found no remaining contested classification.

**Foundation:** This is step one and remains a non-mutating instrument. The existing Claude ten-minute lease (`MAX_LIFETIME_MILLIS`, verified by T15) and 30-second synthetic heartbeat remain authoritative; no lease, heartbeat, publication, display, or health behavior was removed or weakened. T17’s deletion gate must resolve death-versus-late-envelope ordering, ensure a late hook after a death observation cannot resurrect the route, and guarantee exactly one terminal publication. T17 must cite T15’s verified ten-minute lease, not the stale design-document figure. These are blocking acceptance items, not deferrals.
**Deferred:** none added by T16.
**Rejected:** none.

## Verification

- Scoped Claude regression suite after the final code changes: `cargo test -p dashboard claude::` — 181 passed.
- Criterion 10 exact gate: `make build && make test && make clippy && make fmt` — clean, exit status 0. This ran `cargo build --workspace`, `cargo test --all` (805 tests passed), `cargo clippy --all-targets -- -D warnings`, and `cargo fmt --check`.
- Deterministic-only process proof: no Claude process was started, signalled, or killed. Probe cases use fixtures and the pure `kill_zero`/birth-sample mapping seam; the runtime checker remains read-only.
