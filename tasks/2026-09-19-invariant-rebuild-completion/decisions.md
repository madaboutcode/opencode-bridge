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

## 2026-09-19 — APPROVAL: fix is_running() live defect in this run; M4a keeps narrow permission-only backstop

APPROVAL: Ajeesh approved (2026-09-19), verbatim: "yes fix it and go" — in response to two items presented together: (1) fix the live is_running() defect (mod.rs:792, mapper.rs:2162 — always evaluates true on the actual running opencode2 server, beta-17823, because outcome/time.idle never populate there) as part of this run, not filed separately; (2) proceed with Milestone 4a's design as: reconnect-triggered full resync (replace state wholesale, matching cold start, per Ajeesh's own stated constraint) for staleness+admission, using a message-level completion check instead of the unreliable outcome/time.idle fields, plus a narrow periodic backstop retained specifically for permission-lane reconciliation (T09 inconclusive on whether permission events can be silently dropped on a healthy connection; this project's own bridge component already keeps an analogous backstop for the same class of risk).

Considered: Whether to defer the is_running() fix to a separate future task, and whether to chase true zero-polling for permission reconciliation given T09's inconclusive finding.

Chosen: Fix is_running() now, in this run. Keep a narrow permission-only backstop rather than pursuing zero-polling for that one path.

Why: is_running() sits in the exact subsystem (OpenCode REST-observation → ObservedTurn construction) this run is already rebuilding, and its current behavior directly violates this run's own non-deferrable release bar ("no false state"). For permission reconciliation, T09 could not establish the failure mode is impossible, and this codebase's own bridge component already made the same call (reconnect-triggered check plus an independent backstop) for the same reason — precedent, not new caution.

Limitations: The permission-lane backstop is a real, if narrow, exception to "zero sweeps" — Milestone 4a will not fully eliminate periodic REST calls, only shrink their scope to the one job with no reactive alternative.

Reversal: If a future investigation proves permission events cannot be silently dropped on a healthy connection (resolving T09's open question), the permission backstop can be removed and Invariant 4 achieves true zero-sweeps.

## 2026-09-19 — T11 contract amendment: epoch-reset requirement corrected

Considered: T11's v1 acceptance criterion required resetting a resynced session's turn_epoch to 0, reasoning by analogy with cold start.

Chosen: Amended to v2: preserve epoch for already-tracked sessions across resync; only newly-admitted sessions start at 0.

Why: The shared state machine's current_turn_epoch only ever advances (T05's design). Resetting the adapter-local counter below it after a resync would make every subsequent real event for that session evaluate as stale and get silently rejected — a false negative on all future activity, not a safety improvement. The serialization invariant (T11's core property: REST resync fully completes before the new SSE subscription begins) already eliminates the race a reset would have been defending against, so no reset is needed.

Limitations: Caught during T11's implementation, before any code was written against the wrong requirement — the implementer flagged the inconsistency and consulted the advisor directly rather than building it as specified. No rework cost incurred.

Reversal: None — this is a correctness correction, not a provisional choice.

## 2026-09-19 — T11 escalation: frame's serialization proof was incomplete (third mutating writer)

Considered: whether T11's Review Frame's serialization argument ("REST resync completes before the new SSE subscription begins", therefore wholesale replacement is safe without fencing) holds while `run_reconcile_sweep` keeps mutating state on its 60s timer until T13/T14. Raised by the refine-loop's pass-1 reviewer; T11's implementer fixed the gap in code (independent response generation invalidating pre-resync sweep baselines, regression test, separate fence-owner notes) and stopped without commit per the frame-challenge rule.

Chosen: Contract-ambiguous disposition. The frame over-claimed: serialization excludes concurrent old-SSE/new-SSE overlap, but does not by itself exclude independent writers. Standing rule adopted for the rest of this run: every retained writer must either share the resync's ordering or have its pre-resync baseline explicitly invalidated. The implemented fix is the correct-now disposal for T11; T11 commits once workspace criterion 7 passes. T12's sealed frame is refreshed before dispatch to require a complete mutating-writer inventory (permission loop versus reconnect resync, live SSE, SSE detail refresh, still-running sweep) and explicit overlap reasoning. T13 may demote the sweep only after it is truly non-mutating, and may remove sweep-owned mutation protection by named owner only; T14 removes the sweep plus any generation/fence used solely by it, preserving the independently owned detail-supersession guarantee (the SSE detail lane owns `begin_detail_refresh_at`/`can_commit_detail`, not the sweep).

Why: the sweep is the last mutating REST writer other than the resync until T14, so leaving its baseline validation unaware of a resync is exactly the class of silent stale write this whole invariant rebuild exists to remove. The generation-based fix keeps the sweep out of the reconnect serialization path — cheaper than making the sweep participate in it, and it does not reintroduce the fencing the task is retiring.

Limitations: the fix protects ordering between resync and sweep only; it does not make the sweep non-mutating (T13/T14's job) and does not address the deferred single-session fetch-failure scenario. The frame amendment is prospective for T12-T14; T11's own contract stays v3 with this entry as its disposition record.

Reversal: reopens if T13's demotion work shows a second retained writer with the same baseline-validation shape, or if the generation mechanism turns out to be consumed by more than the resync/sweep pair.

## 2026-09-19 — T11 gate report corrected: the sweep is not truth-preserving for a selectively failing session

Considered: whether T11's committed gate report may stand with the claim "the still-active periodic sweep preserves state truth at T11" after T13a's evidence.

Chosen: append a correction note to gates/T11-report.md (advisor-directed) and record this entry. Corrected statement: the sweep preserves last committed state during failed reconnect attempts and periodically corrects healthy sessions, but a session whose message fetch fails or is omitted is treated as running (Failed/NotRequested → ObservedTurn::OpenNow), so a finished session can render as Running while its endpoint fails.

Why: durable evidence must not retain a known false premise for later tasks — T13's checker design and the meaning of the observation window both depend on it. The correction is to the claim only; T11's code, acceptance and commit stand.

Limitations: the false-Running behavior is pre-existing sweep/mapper behavior, not introduced by T11; it is owned by a separate pre-T13 task, T13c, not by T11's remediation.

Reversal: none — this restates evidence, not a provisional choice.

## APPROVAL: 2026-09-19 — Ajeesh's ruling on unavailable-observation behavior (T13c profile challenge)

Considered: what a session should display when its message observation is unavailable (fetch failed or omitted) while session listing and SSE remain healthy. Current code infers running-ness from the absence (`ObservedTurn::OpenNow`), which can show a finished session as Running; `client.md` R4's own rule ("a failed response changes nothing") instead preserves prior state, which can show a running session as its stale prior state, typically Idle. The advisor withheld T13c's Review Frame as a profile challenge: both "No false state" and "No lost attention signal" are non-deferrable in delivery-profile v1, and neither existing behavior satisfies both.

Chosen (Ajeesh, 2026-09-19, explicit): introduce an observable unknown/degraded per-session state that neither fabricates Running nor hides the session as an ordinary Idle row. Material posture change: adds user-visible scope (session state model, TUI card rendering, `--json` DTO, specs naming the new state) and amends the delivery profile's treatment of an unavailable observation.

Why: it is the only posture that satisfies both non-deferrable bars at once; the alternatives each knowingly violate one — preserve-prior-state can hide a session that is actually running, and conservative assume-running reports a finished session as busy.

Limitations: T13c's scope grows beyond the mapper/mod ownership originally drafted (owned now: state/snapshot model, render path, JSON DTO, specs). The per-session marker must remain distinct from the existing global connection-health marker (`◐ opencode-degraded`). Entry and exit conditions are the contract's business, not this entry's.

Reversal: reopens if the marker proves indistinguishable from Idle in practice (missable the same way), or if rendering it disturbs the existing attention badges' meaning.

## 2026-09-19 — T12 frame challenge accepted: read-side watermark coupling on permission fetches

Considered: the refine-loop reviewer's challenge that T12's Review Frame — which mandates reusing an existing ordering owner and forbids a competing generation — forces the class-agnostic REST response watermark onto permission fetches, so a status/metadata or detail commit can reject an in-flight permission reconcile response.

Chosen: accept the coupling, with the write-side half removed. Permission commits no longer advance the shared watermark (pass-1 finding, fixed and verified), leaving a read-side-only coupling; a rejected in-flight permission response is retried by the loop on its next 60-second pass.

Why: the alternative — a permission-specific generation — is exactly what the frame prohibits, and the coupling is self-healing at the loop's cadence rather than lossy. Removing the write side was still required: it was silently defeating the sweep's remaining status/absence roles, which criterion 4 says stay structurally intact until T13/T14.

Limitations: permission-lane truth can be up to one interval stale after a concurrent status/metadata commit; that is the same window the backstop already accepts for dropped permission frames.

Reversal: reopens if T13/T14's fence retirement work shows the read-side coupling blocking a needed cleanup, or if a permission-lane staleness incident is observed.

## 2026-09-19 — T13c boundary re-cut (conductor): producers must distinguish unavailable from known-running

Considered: T13c's sealed contract claimed the mapper's failed-observation handling while forbidding changes to `run_reconcile_sweep`, where the distinguishing fact is produced. The implementer and its independent reviewer each reproduced, before any code was written, that `NotRequested` carries two meanings — known-running (probe succeeded and proved the turn open) and genuinely unavailable (probe failure dropped, so no entry reaches the mapper) — collapsed at the sweep's probe loop (`mod.rs:319-340`). Criterion 1 could therefore not be met either way within the boundary: remapping `NotRequested` to unknown would regress every genuinely running sweep-observed session, and leaving it as `OpenNow` leaves the primary defect unfixed.

Chosen: re-cut T13c to contract v2 — a conductor decomposition correction. The owns list gains the observation-outcome plumbing in both producers (sweep probe loop, detail path) as plumbing only; required behavior 9 names the producer distinction; a counter-falsification acceptance criterion protects known-running; the must-not-touch clause is narrowed to forbid restructuring the sweep or touching its deletion. The advisor's Review Frame is unchanged and remains in force. This matches the advisor's recorded intent that the failed-observation truthfulness behavior belongs to T13c and must not be absorbed by a neighbouring boundary.

Why: the alternatives were to ship a contract that cannot implement its own primary acceptance criterion, or to stall the milestone on an unavailable model. The independent reviewer had already recommended the same amendment, no acceptance criterion was loosened, and the artifact is still judged by an independent reviewer.

Limitations: the amendment adds write surface on code whose deletion is already scheduled (T14); the plumbing is deliberately minimal and the sweep's structure is untouched. The advisor has not confirmed this correction in its own voice — it is tabled for the next milestone review and its verdict there supersedes.

Reversal: if the advisor rejects the re-cut at the milestone review, T13c returns to v1 semantics and the direction-A acceptance is re-scoped to the detail and resync paths only.

## 2026-09-19 — T13c pass-1 dispositions: duration withholding, marker clearing set, cross-run JSON spec amendment and schema_version bump

Considered: four pass-1 findings from T13c's independent reviewer — (1) P1: the Unknown card renders a fabricated `0s` elapsed duration because `resolve_state`'s Unavailable branch returns `basis_is_exact = true` with a now-basis; (2) the marker is not cleared by `ToolFinished`/`ToolProgressed` although a live tool event establishes the session is running; (3) the new `unknown` state and `counts.unknown` are not named in the governing `--json` requirements (R22 and the counts requirements, in the closed `agentgrid-json-state-stream` run's task dir) and `SCHEMA_VERSION` remains 1; (4) no negative test that a permission event leaves the marker intact.

Chosen: (1) fix by withholding — return `basis_is_exact = false` so the existing duration-withholding path applies, and strengthen the render test to assert the absence of a duration rather than only the state value; (2) clear the marker on `ToolFinished` and `ToolProgressed` as well, since any successfully mapped tool event establishes that the session is running; (3) amend the governing JSON requirements to name `unknown` (with a dated note recording this run's amendment) and bump `SCHEMA_VERSION` from 1 to 2 under that document's own R15 rule — a documented enumeration gaining a value is a semantic change for an exhaustive consumer — updating every test that pins 1; (4) add the permission-event negative test.

Why: finding (1) is the exact defect class this run exists to remove — an unknowable number presented as known — and would have shipped a fabricated `0s` on every unknown card. Findings (2) and (4) close acceptance criterion 3's positive direction and its negative guard. Finding (3) is a cross-run amendment: the owning run is closed (`status: done`), so this is a living-spec update rather than a collision with an active run, and the bump follows that document's own rule instead of a preference.

Limitations: the schema_version bump changes a public `--json` surface; a consumer pinning version 1 must be updated deliberately (that is the signal's purpose). The amended requirement lives in the closed run's task dir, so this entry is the durable pointer to why it changed.

Reversal: if the JSON-state-stream contract is later revived with a newer version that enumerates the state set differently, this amendment defers to it.

## 2026-09-19 — Advisor confirmed the T13c v2 boundary re-cut

Considered: whether the conductor's v1→v2 re-cut of T13c's contract — extending the owns list to the producers' observation-outcome plumbing so the task could implement its own entry semantics, with the advisor's Review Frame left unchanged — should stand or be reverted.

Chosen: CONFIRMED — a correct-now boundary correction, not a decomposition change. No acceptance criterion was weakened; the entry seam T13c needed is the seam the re-cut assigns it.

Why: the record showed `NotRequested` collapsing known-running and unavailable at the producer, which made the task's primary acceptance criterion unmeetable under v1's boundary; the minimal plumbing addition is what its entry semantics require.

Limitations: none outstanding. The re-cut's own decision entry stands as final.

Reversal: none.

## 2026-09-19 — T13 escalation: the demotion deleted cold-start admission (contract v2; health simplified)

Considered: T13's pass-1 review found that demoting `run_reconcile_sweep` removed the adapter's only cold-start enumeration-and-admission path — the sweep's immediate first pass was cold-start population, the read-only checker cannot admit, and `run_sse_loop` sets `reconnecting = false` before the first connection so no resync ran at startup. A session already waiting on the user before `agentgrid` launched would never appear, hitting the "No lost attention signal" bar. The reviewer's fix lay in `run_sse_loop`, outside the contract's boundary, so it was escalated. Secondary: with the checker forbidden to write health, `note_sweep_ok` lost its only production caller, `sweep_fresh` became permanently false, and `SseReconnecting`/`SweepOnly` became unreachable.

Chosen (advisor): (1) T13 gains `run_sse_loop`'s initial-connect branch, which runs the **same** resync the reconnect path runs before opening the first SSE subscription — one serialized resync, reusing T11's mechanism and T13b's failure policy, never a second cold-start implementation; (2) `SseReconnecting` is derived from the reconnect flag alone, `SweepOnly` and the sweep-freshness plumbing (`last_sweep_ok`, `note_sweep_ok`) are removed with their dead branches and the tests that manufacture sweep health, and `Unavailable` applies only when the adapter is neither connected nor actively reconnecting; (3) the Review Frame is replaced for v2 and the reactive-path prohibition narrowed to "no change beyond invoking the existing resync on initial connection".

Why: the sweep's write provided cold-start population as a product behavior, not an implementation detail, so a behavior-preserving demotion had to restore it; and leaving health states unreachable after their sole producer was removed would violate the run's clean-cutover rule rather than being deferrable cleanup.

Limitations: cold start now pays one full enumeration-plus-message pass per launch — the same cost the sweep's first pass already paid. The health reduction means the TUI and `--json` no longer distinguish "sweep-covered" from "unavailable"; that vocabulary is obsolete once no sweep refreshes state.

Reversal: reopens if cold-start resync proves too slow on the real server for interactive startup, or if a consumer depended on the removed health states.

## 2026-09-19 — T13 pass-2 escalation closed: the checker waits for the initial resync's baseline (shape 1)

Considered: at pass 2 the reviewer found the divergence checker's first comparison could run before the initial resync established a baseline (concurrent spawn, empty registry, resync admitting only after probing every listed session), classifying every pre-existing running session as `UNDER-REPORT` — the class that blocks T14 — so every launch would flood the observation window's record with phantom blockers.

Chosen (advisor): correct-now and in scope; the checker must not begin its loop or issue its first REST comparison until the initial resync reaches the baseline-established point that permits the first SSE subscription. One gate, both sides: a global `list_sessions()` failure keeps SSE and the checker waiting; a selective per-session failure establishes the partial baseline T13b/T13c define (healthy sessions committed, failed tracked sessions marked Unknown) and then releases both. After release the checker runs independently. Pre-baseline samples must never be encoded as `SUPERSEDED`/incomparable — that class is for an established baseline that changes during an observation, not for missing initialization — and `shared.sse_ready` must not be reused as this gate, since it is also false during reconnects. Verification is a targeted pass, not a new full loop; the v2 frame is unchanged.

Why: a checker whose first output is a phantom blocker would corrupt the only evidence that may authorize deleting the last mutating fallback — stalling the milestone on a false positive while a real one hides among phantoms nobody trusts. Ordering is the structural fix; making missing initialization a data-classification convention would weaken trust in the first sample.

Limitations: the checker's first observation is delayed by the cold-start resync already on the launch path; the delay scales with session count, bounded by this product's declared envelope.

Reversal: reopens if the gate cannot be expressed without contorting the control flow, or if the checker later must sample during reconnect windows.

## 2026-09-19 — Milestone 4b step one sealed (T16): identity provenance, probe classes, and the lease-value erratum

Considered: T15's inventory established that no process identity crosses the Claude hook boundary, that `kill(pid, 0)` alone is unsound against a recycled pid, and that the implementation's lease is ten minutes rather than the design documents' 45. The conductor's draft T16 treated process existence and turn freshness as one comparable "liveness conclusion" with an `AGREE` class.

Chosen (advisor): (1) every delivered hook binds its own route to the exact `(pid, birth identity)` tuple its own hook observed — never inherited from the logical parent route, never derived from `agent_id`; identical tuples may form one identity group and a death action may affect only that group; a contradictory tuple is `IDENTITY_CHANGED` and incomparable, not a silent rebind. (2) Capture uses the hook binary's OS parent query plus an immediate birth-identity sample, with the TOCTOU window guarded conservatively; unsupported parent shapes (including a shell-pipeline hook) are explicit unknown/incomparable, never ancestor-walked; command name is corroboration only. (3) Wire semantics split: an intentional capture failure is a bounded explicit `Unknown(reason)`, while a malformed or out-of-bounds identity is an invalid envelope rather than normalized into unknown. (4) The probe outcome is exactly one of `PID_ALIVE`/`PID_DEAD`/`RECYCLED_PID`/`INCOMPARABLE` (with `IDENTITY_CHANGED` as an incomparable reason) and there is no `AGREE`; the raw lease category is logged separately, coverage is reported over the probe × lease cross-product, `PID_DEAD_WHILE_ATTENTION_BEARING` is the named class that blocks the deletion step, and `PID_ALIVE_WHILE_EXPIRED_OR_STALE` is evidence about time expiry rather than proof of running. (5) Late-envelope-after-death ordering is a blocking T17 acceptance item, not a deferral. (6) Both source design documents receive a dated erratum recording the verified ten-minute lease.

Why: a merged "liveness conclusion" would let a live-but-idle Claude process read as a match for an expired lease, and an existence-only probe would let a recycled pid read as a running session — the same class of false statement this run exists to remove. Per-hook identity provenance is what lets one process's death close exactly the routes it owned and nothing else.

Limitations: the pipeline hook shape remains unsupported and classified incomparable; identity provenance is only as good as the hook's parent query at capture time; the deletion step's ordering questions remain open by design.

Reversal: reopens if T16's fixtures show the exact-tuple grouping is too coarse in practice (for example two concurrent sessions sharing one Claude process), or if the hook binary cannot sample a birth identity reliably on this host.

## 2026-09-19 — T16 escalation closed: the blocking predicate is confirmed original-process death × attention-bearing lease (contract v2)

Considered: T16's cross-product marked only `PID_DEAD` × attention-bearing lease as blocking the deletion step (T17), while `RECYCLED_PID` × attention-bearing — where the captured pid now belongs to an unrelated process — landed in `RECORDED_ONLY`. Since the observation window's permission condition is what authorizes deleting Claude's lease, a blocking safety case could sit unflagged in the record. The pass-1 reviewer raised it as a contract gap the conductor had authored.

Chosen (advisor): the blocking predicate is **confirmed original-process death × attention-bearing lease**, satisfied by either dead class. `RECYCLED_PID_WHILE_ATTENTION_BEARING` becomes its own named blocking finding alongside `PID_DEAD_WHILE_ATTENTION_BEARING`, deliberately not folded together so the record preserves "process gone, pid free" versus "process gone, pid reused". A `RECYCLED_PID` sample with a non-attention-bearing lease category stays recorded in its own cross-product cell and is not promoted merely by pid reuse. The window's permission condition requires adequate comparable coverage and zero findings of either blocking class — a window containing a recycled-pid blocking finding cannot authorize T17 regardless of its other comparisons. Contract bumped to v2 with a re-issued frame; the v1 frame had wrongly grouped recycled-pid cases with incomparable ones (the advisor's own wording error, conflicting with the four-class model it approved).

Why: `RECYCLED_PID` is strictly stronger evidence than `PID_DEAD` — it proves the original process is gone and that the pid now belongs to something else — so excluding it from the blocking class would have made the deletion gate blind to the hazard the four-class model exists to catch.

Limitations: the predicate is defined over the lease's raw category, so its force depends on the lease still existing during the window — which is precisely the window's regime, since T17 removes it.

Reversal: reopens if the window shows the attention-bearing categorisation itself is the weak link (cases where the lease would not have called a route attention-bearing while the product displayed one).

## 2026-09-19 — Milestone 4b step two sealed (T17): the probe becomes the reaper, the lease machinery goes

Considered: with T16's read-only checker proven and gated, how step two should remove Claude's lease and synthetic heartbeat — in particular whether the checker lane survives, how death and late envelopes are ordered, and how much of the shared lease/publication machinery is genuinely dead.

Chosen (advisor): (1) the lease-comparison checker, its cross-product/coverage accounting and its routine comparison logging are deleted, but the PID probe lane survives as the **authoritative reaper** — a matching-live probe is publication-silent and never refreshes activity, `PID_DEAD` and `RECYCLED_PID` drive the single terminal transition, and incomparable/unknown never retires. (2) The terminal is exactly one `SessionGone`-class route retirement, never a fabricated turn completion; before applying a dead result the route must still be bound to the probed identity generation, and the exact dead `(pid, birth identity)` incarnation is tombstoned — the same tuple cannot revive it, while a different newly verified tuple may establish a new incarnation, which is not resurrection. (3) Incomparable identity becomes visibly Unknown by reusing T13c's per-session marker (the approved unavailable-evidence amendment), preserving detail, clearing only on verified matching identity or establishing harness evidence, and never emitting `Gone`. (4) A matching-live probe may preserve an already-open turn's active-window/render eligibility but must not advance `last_updated`, emit a snapshot, open a turn, or change `Idle`/`NeedsYou`. (5) A hypothetical future adapter is not an owner: with Claude the only current lease caller and OpenCode opted out, `MAX_LIFETIME_MILLIS`, the lease category/eligibility code, the heartbeat scheduler and its corrective publication, their APIs and tests are deleted unless a **named, existing** runtime caller is found and stated.

Why: keeping a permanent evidence instrument earns nothing after the gate — the product needs the probe, not the comparison log — while leaving unverifiable routes silently in their prior state would recreate exactly the false-current defect the lease removal is meant to end. Tombstoning the dead incarnation is what stops a late envelope from resurrecting a retired route without also blocking a genuinely new incarnation.

Limitations: the incomparable-identity display inherits T13c's accepted tradeoff (a genuinely running session can be visibly Unknown while its identity cannot be verified); the deletion is irreversible in behaviour and bounded by the same rollback trigger as 4a.

Reversal: reopens on any instance of a live process's route being retired or demoted (the rollback trigger), or if the tombstone rule proves to block legitimate re-admission in practice.

## 2026-09-19 — T14 sealed: deletion gate ruled report-only, and the no-sweep invariant stated precisely

Considered: whether the small second half of Milestone 4a's removal — deleting the opencode sweep and its divergence checker after Ajeesh's window authorizes it — still warrants a full refine-loop under the standing "safety-net removal always gets a reviewer" constraint, and how the deletion's post-condition should be phrased.

Chosen (advisor): report-only refine-loop — the constraint holds. The observation window proves the *replacement* under observation; it does not review the deletion diff, the owner accounting, or accidental disturbance of the now-authoritative reactive path, and T13's reviews covered the checker as an instrument rather than the correctness of removing its shared state. Smallness narrows reviewer depth; it does not remove the reviewer. The contract's post-condition was also corrected from "no timer-driven enumeration" to the precise invariant: **no periodic `list_sessions` or session-message reconciliation sweep remains, with the permission backstop as the only remaining periodic REST reconciliation lane** — transport keepalive, request timeouts and reconnect-backoff timers are explicitly out of scope, and the proof is a current-caller inventory plus reactive-behaviour tests rather than a brittle source-text assertion. Scope split confirmed: the residual periodic-sweep wording in `client.md` R4/R1.7 goes with this change (the delivery profile requires spec sync alongside behaviour), while Milestone 6 remains the cross-spec audit, not the first point at which a deleted mechanism stops being normative. `initial_resync_done` and sweep-only fences are removed only if the current-caller inventory proves no remaining owner; every named detail/resync/permission owner is preserved.

Why: an evidence-gated deletion is still a deletion — the window cannot see an accidentally removed owner or a disturbed reactive path, which is exactly the class a reviewer exists to catch.

Limitations: a false "no remaining owner" call in the inventory would delete live machinery; the reviewer's job in this task is to falsify that inventory, not to re-derive the reactive design.

Reversal: reopens if the window's record later shows the deleted machinery was load-bearing, or if the inventory's ownership claims are contested at review.

## 2026-09-21 — T18 resumed as inherit-and-finish, not discard-and-restart
**Considered:** (a) discard evidence/T18-wip-unreviewed.diff and re-dispatch T18 from sealed contract v3; (b) have a fresh implementer inherit the cancelled loop's snapshot as untrusted direction, audit every logical hunk against v3, complete the known gaps and gate normally.
**Chosen:** (b), with a reset gate, on the advisor's verdict of 2026-09-21.
**Why:** v3 is now precise and the snapshot bounded and legible, so inheritance is cheaper than reconstruction; the veto over the snapshot is per-hunk and the whole refine-loop restarts, so nothing inherits correctness, review or evidence credit. Two provenance risks are named up front (the ~46 unowned json_stream/change_detect.rs lines; the unmodified claude/mapper_tests.rs, i.e. a possibly untested Claude producer migration) rather than left for the reviewer to discover.
**Limitations:** the cancelled loop's reasoning is unrecoverable, so hunk-level justification must be re-derived from v3; if provenance turns out too entangled to account for reliably, the affected file or the whole snapshot is discarded and v3 reconstructed from scratch. The gate is not lowered, and the live cold-start proof remains mandatory.
**Reversal:** any logical hunk that cannot be justified from a v3 requirement, a permitted documentation update or a necessary caller migration is discarded; evidence/T18-wip-unreviewed.diff is superseded wholesale if reconstruction proves cleaner. Recorded in contract contracts/T18-source-time-truthfulness.md's 2026-09-21 addendum.

## 2026-09-21 — T18 gated PASS at 4976731
T18 gated PASS at 4976731 — REST observation freshness is the harness's own activity time, never receipt time. `CanonicalEvent::freshness_at()` now returns `Option<Timestamp>`; the metadata companion's fall-through to receipt time is removed at all three opencode REST sites and in the Claude producer; the two `SessionObservationUnavailable` sub-cases are implemented and pinned; the window classifier, JSON counts/classification/visibility and the machine's monotonic rule are unchanged. Gate: refine-loop report-only, 2 passes, no residuals, no challenges, no new deferrals. Considered: inherit-and-finish vs discard-and-restart (decided 2026-09-21, addendum); Chosen: inherit with a reset gate; Why: v3 precise, snapshot bounded, veto per-hunk, review restarted at pass 1 with zero inherited credit; Limitations: the cancelled loop's reasoning is unrecoverable so hunk justification was re-derived from v3, and the snapshot arrived non-compiling with both unavailable sub-cases missing; Reversal: any hunk unjustifiable from v3 is discarded — none was.

## 2026-09-21 — OpenCode synthetic heartbeat was unowned; T19 created and T17 recut to v2
**Considered:** (a) treat the live OpenCode caller of the 30-second heartbeat lane as a deliberate carve-out, on the same footing as the transport-timer exemption the advisor gave T14's post-condition, and defer it to Milestone 6; (b) treat it as an unowned residual and scope it now as its own task, with T17 recut so a remaining caller blocks rather than permits retention.
**Chosen:** (b), on the advisor's ruling of 2026-09-21: unowned residual, corrected now.
**Why:** the transport-timer exemption covers keepalive/request-timeout/reconnect-backoff timers, not a timer-driven synthetic publication; retaining the lane would leave Invariant 4 open and contradict the release bar, so Milestone 6 is too late. The residual was invisible because two different inventories were conflated: T15 correctly established Claude as the only `Some(lease)` caller, and the run generalized that into ownership of the shared heartbeat scheduler. A 30-second synthetic snapshot lane is also a different safety case from T14's negative-diff sweep deletion — a silently open turn must stay visible past the 15-minute window without advancing activity or publishing anything — so it is its own task (T19, Milestone 4a, blocking), not a clause hidden in T14. T17 v1→v2 makes T19 a prerequisite, replaces its 'delete the scheduler unless the inventory shows a named caller' escape with 'any remaining caller is an escalation/blocker — a discovered caller means the decomposition is incomplete', and requires the inventory to conclude no remaining runtime caller; T17 still must not touch the OpenCode adapter.
**Limitations:** T19's required behaviour is stated as an outcome (a genuinely open turn stays visible with no fabricated freshness) because the window classifier is shared by both projections and by Claude, so the mechanism — shared rule versus adapter-side visibility — is an implementation-time design decision under review, not something these records settle. T19 touches no observation window evidence; its falsification is a false negative in the render/model path.
**Reversal:** if a genuinely running OpenCode session is hidden or demoted by the new rule, T19's commit reverts (one instance, not a pattern); conversely a historical or closed session still rendering as current blocks the commit. If the shared-rule route proves to change Claude's behaviour outside T17's contract, T19 escalates rather than widening its boundary.

## 2026-09-21 — T19 mechanism settled in the W classifier, not in session_state
**Considered:** (a) express 'a turn with adapter-asserted current liveness is not erased by activity age' by extending LivenessBasis::category or the snapshot model; (b) implement a universal open-turn exemption in the W arm; (c) consult the existing liveness judgment from the W arm and defer age-demotion only for AttentionState::Running whose LivenessBasis still categorizes Running; (d) leave the choice to the implementer under the frame.
**Chosen:** (c), on the advisor's ruling of 2026-09-21.
**Why:** the distinguishing fact already exists in the snapshot — the lease is re-encoded privately in attention.liveness (UNTIMED for OpenCode, 600000 for Claude) and the one existing judgment over it, LivenessBasis::category(now), already returns Running for any age on an untimed basis — so no new session_state surface is needed and session_state/snapshot.rs can stay read-only as a settled boundary. Keeping the policy in the W arm avoids conflating the liveness judgment with the screen-presence/window judgment, avoids widening category's consumers, and leaves T17's ownership of the shared machinery undisturbed. It is harness-neutral (no source-name branch), reaches both projections through the one shared classifier, keeps displayed age truthful (no freshness write, no publication, activity_revision untouched), and is provably unreachable for lease-governed Claude before T17 because 10 min < W = 15 min. Option (b) was explicitly rejected as a universal exemption that could bypass Claude's lease; (d) was rejected by the advisor as leaving the boundary conflict to implementation taste.
**Limitations:** the rule's correctness for OpenCode rests on the untimed basis meaning 'trusted transport', so a turn left open by a dead transport stays visible until an authoritative per-session fact closes it — which is why the three resync outcomes (closed / cannot-observe / still-open) are pinned obligations rather than a menu. Process-global SSE health cannot substitute: it is not per-session and never reaches SessionSnapshot.
**Reversal:** a single instance of a genuinely running OpenCode session hidden by the new rule reverts the commit; a closed or historical session still rendering as current, or a fabricated close/Gone where the truth is unknown, blocks it. If the change proves to require any session_state or snapshot.rs surface, that is an escalation and a contract amendment, not an implementation choice.

## 2026-09-21 — T19 escalation closed: attention must not discard adapter-asserted liveness (T19 v2, T17 v3)
**Considered:** (a) exempt all NeedsYou from the window; (b) key the exemption on a bare boolean or a wait timestamp; (c) carry the existing LivenessBasis on AttentionState::NeedsYou so the shared classifier can ask the same question it already asks for Running; (d) defer, since the state predates this run.
**Chosen:** (c), the advisor's option 1, on its ruling of 2026-09-21: contract/decomposition incomplete, correct now.
**Why:** the refine loop's deterministic probe falsified T19 v1 on two counts — its equivalence claim (the removed heartbeat did NOT cover only Running: heartbeat_eligible never inspects the human wait, so it covered a permission-waiting session with an open turn/tool) and its session_state read-only boundary. machine.attention() returns NeedsYou twice — from the active-wait branch before liveness is ever computed (machine.rs:1478-1482) and from a closed Phase::Idle verdict (machine.rs:1493-1499) — and NeedsYou carried only kind and turn_ended, so no consumer could tell a live wait from a historical verdict. With the lane gone an unmet permission wait aged out to Idle/hidden at W, losing the product's primary attention signal, which the delivery profile names non-deferrable. A blanket exemption was rejected because it would keep closed verdicts current; a boolean was rejected as unsound for timed sessions (a decision frozen at machine time cannot honour an expired lease at render time); a timestamp was rejected because a new age bound is a new threshold, which the task forbids. The advisor ruled the root cause a modelling gap, not wording: AttentionState collapsed presentation precedence and liveness. v2 states the general invariant — every attention state that can be age-demoted while masking an open turn must retain the adapter-asserted liveness basis; presentation precedence may not erase it — migrates every constructor explicitly, and requires the four proofs v1 could not make (untimed active wait past W stays needs-you and visible; closed verdict demotes; timed lease visible-then-demotes; Running case unchanged), both projections, no JSON wire change. T17 was amended to v3: behavior 5 now covers every attention backed by an open turn/tool including an active-human-wait NeedsYou, consumes T19's shared surface rather than a second predicate, and its frame names attention-bearing waits as load-bearing. The stopped v1 pass earned the reproduction, not review credit; v2's review is a fresh full pass.
**Limitations:** the amended rule keeps a wait-bearing OpenCode turn visible until an authoritative per-session fact closes it, which is why all three resync outcomes (closed / cannot-observe / still-open) remain pinned obligations. A correlated tool finishing Failed does not clear its wait (machine.rs:1249 clears only on Succeeded) — pre-existing, unchanged by the amended rule, and recorded in deferred.md rather than fixed here, because whether failure terminates the human request is not established and changing it could itself lose attention.
**Reversal:** a single instance of a running session or live attention-bearing wait hidden by the amended rule reverts the commit; a closed verdict or historical session rendering as current, a fabricated close/Gone where the truth is unknown, or any constructor that discards the basis blocks it. If a third attention state is found that can be age-demoted while masking an open turn, the invariant applies to it by construction and the omission is a defect in that state's construction, not a new contract.

## 2026-09-21 — T19 gated PASS at 9feda68
T19 gated PASS at 9feda68 — OpenCode's synthetic heartbeat is removed and attention keeps its liveness basis. The general invariant is now structural: every attention state that can be age-demoted while masking an open turn carries the adapter-asserted `LivenessBasis`, so presentation precedence can no longer erase it. `AttentionState::NeedsYou` gained the basis, both producers populate it, every constructor was migrated explicitly, and the shared `W` arm defers age-demotion only for attention whose basis still categorizes it live — so a live permission wait stays visible while a closed verdict and an expired lease still demote. No boolean, timestamp, threshold, harness branch, JSON wire field, default or silent fill. Gate: refine-loop report-only, 2 passes, no residuals, no challenges. Considered: a Running-only exemption, a blanket NeedsYou exemption, a boolean/timestamp marker, and deferring the finding; Chosen: the advisor's option 1 (carry the existing basis); Why: the probe showed the removed lane covered wait-bearing open turns while NeedsYou could not express it, a blanket exemption would keep closed verdicts current, a boolean cannot be re-evaluated at render time and a timestamp would need a new threshold; Limitations: the rule keeps a wait-bearing turn visible until an authoritative per-session fact closes it, hence the three pinned resync outcomes, and a correlated tool finishing Failed still does not clear its wait (deferred); Reversal: a running session or live wait hidden by the rule reverts the commit; a closed verdict rendering as current, a fabricated close, or a constructor that discards the basis blocks it.

## 2026-09-21 — PID liveness is process evidence, not turn evidence: T17 recut to v4
**Considered:** (a) admit Claude untimed after the lease's deletion (the same shape OpenCode uses for its trusted SSE transport), so a matching-live pid keeps an open turn running indefinitely; (b) delete the lease and heartbeat but surface prolonged silent ambiguity as the existing visible Unknown state past W, with a matching-live pid preserving visibility rather than proving the turn open; (c) keep a named residual risk with a trigger; (d) use transcript-derived terminal evidence instead.
**Chosen:** (b), on the advisor's ruling of 2026-09-21, raised by Ajeesh's question about Claude's sparse event stream ("while the model is generating output, nothing at all happens in terms of events").
**Why:** (a) was rejected because it trades a bounded false negative for an unbounded false positive — a lost Stop is unobservable on a push-only transport, so a live pid would show a finished session as running until process exit, failing the same no-false-state bar the lease's removal must meet. PID liveness proves the process exists, never that the last turn is still open, and long generation and a lost terminal are observationally indistinguishable. (b) replaces the lease's truthfulness function rather than only deleting it: an ordinary open turn with no new hook evidence past W becomes the existing visible Unknown/degraded state, so the uncertainty is stated instead of papered over; a new authoritative hook clears it; a matching-live pid keeps the route and its attention visible; dead or recycled pids retire once; incomparable identity is Unknown immediately; and no timer-driven publication or refreshed freshness exists anywhere in the path. (d) was rejected as inadequate: transcript-derived terminal evidence is not guaranteed to run after the lost event and risks reintroducing polling, so it stays out unless a separate design proves a reactive authoritative trigger. The ruling also required the Claude/OpenCode difference to be modelled harness-neutrally — OpenCode's SSE transport has loss detection plus reconnect-authoritative resync, Claude's push-only hooks do not — so the basis must be able to say which kind of liveness authority it carries, T17 owning that shared-model surface, with an escalation if the model cannot express it. Additionally recorded: the heartbeat did not cover Ajeesh's case even before this change, because heartbeat eligibility is itself lease-bounded, so a Claude turn silent for more than ten minutes was already demoted while its process was alive. Attention is the exception and stays load-bearing: an active human wait remains NeedsYou and visible past W while the identity matches, while a closed-verdict NeedsYou still ages out.
**Limitations:** the model must gain a liveness-authority distinction the implementation designs; the seven required directions are proven by deterministic fake-clock tests on both projections rather than a live window, because the falsification is a render/model false negative, not a reconciliation divergence. The existing T16/T17 observation window still governs pid safety.
**Reversal:** a single instance of a live-but-silent session being hidden rather than shown as Unknown reverts the commit; a dead process left Running, a finished session shown as running indefinitely, a hidden or downgraded unresolved permission wait, or a second visibility predicate beside T19's shared surface blocks it.
