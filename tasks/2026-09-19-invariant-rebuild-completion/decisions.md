## 2026-09-19 — Scoping approved: invariant-rebuild-completion delivery profile and definition-of-ready

APPROVAL: Ajeesh approved delivery-profile.md v1 (supported workflows, release bar, deferral posture) on 2026-09-19, after three mechanical corrections (fold-in reference, falsification-test resolution note, advisor's-note resolution) were applied to reflect scoping-loop outcomes already recorded in PLAN.md. Advisor granted scoping sign-off the same day: all seven definition-of-ready items hold (boundaries, out-of-scope, ground truth, milestones 0-6, roles, git policy, delivery profile).

Considered: proceeding to Decomposition now vs. holding for further scoping refinement.
Chosen: proceed to Decomposition; scope is ready per advisor's item-by-item verdict.
Why: all soft items from the v1 draft (falsification tests, verification posture, rollback triggers) were closed by the scoping loop already recorded in PLAN.md's Boundaries and Verification posture sections; no open questions remained.
Limitations: Milestone 5 (Claude PID liveness) is gated on Milestone 0's `$PPID` finding; if that finding is negative (PID resolves to a shell/tmux intermediary, not Claude itself), Milestone 5 needs an explicit redesign-or-descope decision before it can enter Decomposition — flagged by advisor at sign-off, not yet a blocker. Recorded in PLAN.md's Milestone 5 section as a contingency note.
Reversal: reopens if Milestone 0 finds Invariant 3 not subsumed by Invariant 1 in a way that invalidates the current milestone boundaries, or if the `$PPID` finding forces the Milestone 5 fork noted above.

## 2026-09-19 — Message.time.created as a future FirstObservedOpen precision upgrade

Considered: using `Message.time.created` (`crates/opencode-client/src/opencode.rs:129-131`, a real per-message harness timestamp) now as a more accurate `FirstObservedOpen` basis than REST-observation-time or the current withheld-duration display.
Chosen: do not use it now. R4 deliberately doesn't use it; the standalone display fix (withhold duration) ships as-is.
Why: withholding the duration already removes the reported harm (cross-session clustering on identical values); the extra REST call's cost isn't justified until that judgment changes.
Limitations: this is a real, available, more-precise signal being deliberately left unused for now — not an oversight if raised later.
Reversal (promotion trigger): revisit if a future case shows withholding/qualifying the duration is judged insufficient and real precision is worth the extra REST call.

## 2026-09-19 — Milestone 3 (Authoritative Resync) skipped: subsumed by Invariant 1

Considered: execute Milestone 3 as its own task vs. skip it.
Chosen: skip — T01's investigation (`evidence/T01-invariant3-subsumption.md`) confirms Invariant 1's landed `Phase::Idle` transition on `SessionObserved(ClosedNow)` already satisfies Invariant 3's rule unconditionally, on both REST paths, with existing passing tests covering the exact scenario.
Why: PLAN.md's own Milestone 3 boundary said "only if Reconciliation finds it not subsumed" — Reconciliation found it subsumed.
Limitations: T01 flagged (out of its own boundary) that display/history fields (`current_action`, `recent_actions`, `files_touched`) aren't cleared by `ClosedNow` — not a gap in Invariant 3 itself, but worth checking during Milestone 1's spec sync so `client.md` doesn't over-claim about those fields.
Reversal: reopens if Milestone 1's spec sync or later work finds a REST-observed-closed session retaining open tool state through a path T01 didn't examine.
