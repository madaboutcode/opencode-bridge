# Milestone 2 — Monotonic Epoch — outcome

**Signed off:** 2026-09-19, advisor · approved.

**Run branch:** `feat/invariant-rebuild-completion` · task: T05, gated PASS, commit `f6fa8d6`.

**Fit findings:** single-task milestone; the integration surface is one
function. `SessionStateMachine::apply` rejects at the top, before `reduce`,
on `event.turn_epoch < current_turn_epoch`; no mutation on rejection;
`current_turn_epoch` only advances forward via `.max()`. Both adapters
stamp only on their own `TurnStarted` production, never a wire value —
consistent with T02's finding and the core-never-sees-raw-wire-format
rule. Conductor verified this diff directly (integration-seam reading,
permitted at milestone review); adapters' internals were not re-reviewed
(already reviewed at full depth by T05's own refine-loop reviewer).

**Challenges/contests:** none.

**Deferrals:** none added.

**Calibration finding (recorded to decisions.md):** T05's contract owns
list didn't name `session_state/events.rs`, where `CanonicalEvent` is
defined, even though the task's acceptance criteria required adding a
field to it. General lesson for this run's remaining contracts, not an
implementation defect.

**Next:** per PLAN.md's stated sequencing (Invariant 2 before either half
of Invariant 4), Milestone 4a (OpenCode reactive liveness) is next.
Milestone 3 stays skipped (T01: subsumed by Invariant 1). Milestone 4b's
contingency stays resolved (T03: `$PPID` identifies Claude directly).
Milestone 6 (final spec sync) stays whole, done after 4a and 4b both land.
