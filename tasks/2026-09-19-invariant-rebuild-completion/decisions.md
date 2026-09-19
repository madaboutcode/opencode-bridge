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

## 2026-09-19 — Milestone 2 (Monotonic Epoch) blocking condition satisfied

Considered: whether Milestone 2 can enter Decomposition, per the advisor's scoping condition that Invariant 2's falsification observable and injection seam be named first (PLAN.md line 58-64).
Chosen: condition satisfied — T02 (`evidence/T02-epoch-and-seam.md`) names the observable per harness and confirms both adapters already expose a `pub(crate)` mapping function with test helpers that fully control the ordering-relevant field (`received_at` for Claude, `seq` for OpenCode). No new injection seam needs building.
Why: an adapter-local epoch is not just feasible but the only option — Claude's hook contract has no field an epoch could be read from (confirmed against the full R14 field table).
Limitations: the real OpenCode falsification case lives specifically in the un-seq-gated `permission.asked`/`permission.replied` lane, not in ordinary SSE reordering (already guarded by the existing fence) — Milestone 2's implementer should target that lane, not assume the existing fence needs strengthening generally. Both mappers' CONTRACT/KNOWN LIMITATIONS blocks need reconciling with the new epoch mechanism in the same change.
Reversal: reopens if Milestone 2's implementer finds the proposed `turn_epoch` counter placement (adapter router / `canonical()` helper for Claude) doesn't fit once actually implemented.

## 2026-09-19 — Milestone 5 fork point resolved: $PPID identifies Claude directly

Considered: whether Milestone 5 (Claude PID liveness via `kill(pid, 0)`) proceeds as designed, is redesigned around a different signal, or is descoped — per the advisor's scoping-sign-off contingency, gated on T03's live finding.
Chosen: proceed as designed. T03 (`evidence/T03-ppid-live-test.md`) found `$PPID` resolves directly to the Claude Code process itself, with no intermediary, confirmed across multiple trials and cross-checked against a live production session, including correct `kill(pid, 0)`/ESRCH semantics after both graceful exit and SIGKILL.
Why: the fork point named at scoping sign-off was explicitly conditional on a negative finding; the finding is positive.
Limitations: holds only for hook commands written as a single simple command (true of every hook definition in this codebase today). A shell-pipeline hook command was not tested and would force a persistent forked shell as parent — not a current blocker, but a named limitation if hook command syntax changes later.
Reversal: reopens if a future hook configuration introduces a pipeline or multi-command hook string, which would need its own liveness check design.

## 2026-09-19 — Standalone display fix and Milestone 0 record merged to main

Considered: whether to merge the run's branch to `main` now (mid-run, after Milestone 0 only) or wait until the run completes.
Chosen: merge now, per Ajeesh's explicit direction ("leave that liveness lease - get everything merged to main").
Why: the standalone `FirstObservedOpen` fix was already implemented and verified in an earlier session and had been sitting uncommitted; Milestone 0's investigation-only record (evidence/decisions/gates/contracts, all markdown) carries no build risk. Verified `make build/test/clippy/fmt` before merging — clean except two pre-existing, unrelated `json_stream_state_change.rs` test failures confirmed present with or without this session's changes (isolated via `git stash`).
Limitations: `tasks/2026-09-10-liveness-lease/` was explicitly left in place, not archived, per Ajeesh's direction — the plan's Deferral posture item about it needing "a named owner or it stays stale indefinitely" remains open. Unrelated in-progress work (e2e-certification's `Makefile` target, `dev/`, `raw_event_tap.rs`, two unrelated task dirs) was deliberately excluded from this merge — still sitting uncommitted in the working tree, untouched.
Reversal: none needed unless the two pre-existing test failures turn out to matter for this run's own release bar — worth a look before this run's own Milestone 6 final sign-off, not before.

## 2026-09-19 — Milestone 2 contract-calibration: field addition to shared struct

Considered: Whether T05's contract-scoping gap — the owns list didn't name `session_state/events.rs`, where `CanonicalEvent` is defined, even though the task's acceptance criteria required adding a field to it — should be treated as a defect requiring rework, or a contract-calibration lesson.

Chosen: Treat as a calibration lesson. Accept the implementer's committed fixup (the `events.rs` field addition plus 4 mechanical test-file updates) as necessary, in-scope work, not a contract violation.

Why: Adding a field to a struct used across shared core is a compilation-breaking change to every consumer; the mechanical fixups were not optional — leaving them uncommitted would have shipped a non-compiling commit, itself a failure of the contract's own acceptance criterion 6 (clean build/test/clippy/fmt). The implementer's judgment call to commit them alongside the named owns-list files was correct.

Limitations: Unlikely to recur for Milestones 4a/4b, which are deletions, not struct additions. General rule for any future contract in this run: when a task's acceptance criteria require a new field on a shared struct, name that struct's defining file in "owns" even when no acceptance criterion names it directly.

Reversal: None — forward-looking calibration for future contract drafting, not a decision with a trigger to undo.
