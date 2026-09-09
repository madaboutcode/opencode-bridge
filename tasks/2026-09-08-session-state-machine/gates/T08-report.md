# T08 — gate report

**Conformance:** yes — reviewer's explicit verdict: PASS, all 8 acceptance
criteria met, no blocking findings.
**Calibration:** delivery profile version 1 · contract / Review Frame version 1
**Passes:** 1 — implementer wired both Claude and OpenCode live adapter
runtimes onto T05/T06/T07, deleted the six superseded legacy files, added
feature/integration tests proving the shared-machine path (including one
regression test explicitly proving semantic divergence from the old private
reducer). Reviewer's independent pass found no findings — clean, no fixes
required, no pass 2.

**Residuals:** none.

**Challenges:** none — the sweep-completeness defect the implementer flagged
during this task went to Escalation as T09, not a challenge to T08's own
contract or frame; see `gates/T09-report.md` and `decisions.md`.
**Contested:** none.

**Foundation:** none.
**Deferred:** none.
**Rejected:** none.
**Skipped:** none.

## Sequencing note (T09 interposed before landing)

T08's own diff passed its gate (implementer + independent reviewer) before
T09 existed. Per the advisor's ruling, T08's landing/M4 sign-off waited for
T09 (the corrective sweep-completeness predicate fix) to close first, since
T09 touches `opencode/mapper.rs`, which T08's runtime calls. After T09
landed on the run branch, T08's workspace was merged with the updated run
branch (clean, no conflicts, merge commit `1798a83`) and full verification
was rerun there per the run's parallel-landing protocol. That rerun caught a
real integration failure: T08's own test
`admit_route_completes_a_rest_proven_re_admission_with_a_fresh_key` had used
`limit: 0, cursor: Some("test-cursor")` as a documented workaround to force
the *old, buggy* completeness predicate into its "complete" branch. Under
T09's corrected predicate this no longer proves completeness. Sent back to
the implementer with the root cause; fixed test-only (`a66d201`, one test's
fixture values and comment, no production code), confirmed against the
diff, full verification rerun independently by the conductor
(`make test`: 557/557 dashboard unit tests + 8/71/20/29 across other
binaries, 0 failures) before landing. No fresh independent-reviewer pass was
run for this follow-up: the fix is mechanical, test-only, root-caused firsthand
by the conductor before delegating, and the original reviewer's PASS already
covered 100% of the production-code diff this follow-up did not touch —
judged proportionate rather than double-paying for insurance already bought.

## Evidence

- Implementer: `64130e3` (original) + `a66d201` (post-T09 test fix) on
  workspace branch `t08`, merged with the run branch at `1798a83`, landed by
  fast-forward `d5f972a..a66d201`.
  Files: `crates/dashboard/src/claude/mod.rs`,
  `crates/dashboard/src/claude/mod_tests.rs` (new),
  `crates/dashboard/src/opencode/mod.rs`,
  `crates/dashboard/src/opencode/mod_tests.rs`; deleted:
  `claude/state.rs`, `claude/state_tests.rs`, `opencode/action_line.rs`,
  `opencode/reconcile.rs`, `opencode/reconcile_tests.rs`,
  `opencode/session_state.rs`.
- Independent reviewer (fresh `ask_opus`, `t08-review`): verified all 8
  acceptance criteria against the pre-T09 diff line-by-line, confirmed
  boundary compliance file-by-file against the must-not-touch list, verified
  exactly-once/no-overtaking/identity-ordering guarantees directly in code.
  Full report on file in this run's transcript; verdict PASS, no findings.
- `make build && make test && make clippy && make fmt` pass in the final
  merged/landed state (confirmed independently by the conductor after the
  implementer's own green report).

## Open follow-up for Milestone review

The advisor flagged, separate from T08's own gate: once T09 closed, check
whether T08's test suite needs an integration-level assertion that the real
wired OpenCode sweep path produces `SessionEvent::Gone` on absence — the
original T06 defect was invisible at the unit level, and that's the layer
that should catch a recurrence. Not resolved in this task; carrying to
Milestone (M4) for disposition.
