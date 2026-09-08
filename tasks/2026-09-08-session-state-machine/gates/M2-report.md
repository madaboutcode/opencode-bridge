# M2 — milestone outcome

**Milestone:** M2 — Shared canonical model and reducer
**Run branch:** `feature/session-state-machine`
**Verdict:** signed off by advisor, 2026-09-08

## Gated tasks

| id | task | gate | commit |
|---|---|---|---|
| T03 | `session_state/events.rs` + `machine.rs` (canonical union, reducer) | reviewed | `7895e50` |
| T04 | `session_state/registry.rs` + `publication.rs` (dispatch, heartbeat) | reviewed | `779532f` |

Both: 2-pass refine-loop, real findings fixed in pass 1, clean pass 2, no
residuals, no contested dispositions, no new deferrals.

## Fit review (fresh reviewer, m2-fit-review agent)

T04 consumes T03's public surface exactly as intended: 4 imported types
(`CanonicalEvent`, `Descriptor`, `SessionKey`, `Publication`/
`SessionMachine`/`SessionProjection`/`Transition`), no reimplemented reducer
logic, no reach into `machine.rs` internals. Dependency is strictly
one-way — T03 has no imports from T04.

The cached-projection heartbeat invariant (T04's most consequential
judgment call: `registry.rs` caches the last `Publication::Snapshot`
instead of calling back into `machine.rs`'s private `project()`/
`attention()`) was verified true by direct code trace, not trusting the
gate report's prose — every reducer path that flips heartbeat eligibility
false→true also sets `semantic_change: true`, which always yields a fresh
`Snapshot`.

Every design §11.2 scenario is either covered by T03 or T04, or correctly
deferred to T05/T06 (Claude prompt correlation, OpenCode fragment bounds).
No scenario fell into a gap between the two tasks.

**Carried forward for T05 (reconfirmed unchanged, not an M2 defect):**
1. `hook.rs` still doesn't decode `prompt_id` (grep-verified, no matches) —
   T05's mapper needs it for the `prompt_id + tool_name` correlation join.
2. T03 judgment call — `ToolFinished(Failed)` does not clear a matching
   human wait, only `Succeeded` does (machine.rs:649). Advisor: T05's
   mapper must not emit `ToolFinished(Succeeded)` for a failed
   `AskUserQuestion`, or it will incorrectly clear the wait. T05's contract
   must state this constraint explicitly.

## Challenges and contests

None on either gate. No profile/frame challenges, no contested
dispositions.

## Process items (both closed, not escalations)

1. **Cost correction** — user flagged Runner/Reviewer on `ask_opus` as
   unnecessary expense mid-T03-execution. Both roles moved to `coder` from
   T04 onward; Advisor stays `ask_opus` (judgment role only). T03 finished
   under `ask_opus` by explicit user choice. `decisions.md`.
2. **Minor contained workspace-isolation slip (T04)** — a byte-identical
   stray copy of `gates/T04-report.md` leaked into the shared source tree
   (no code touched, no git mutation). Deleted, logged, not escalated —
   materially milder than T02's incident, immediate and complete
   containment, not a repeat on the same agent. `decisions.md`.

## Deferred log

6 items, unchanged since M1 — T03 and T04 added no new deferrals. No
promotions this milestone; correct, since the shared reducer/registry are
pure infrastructure that doesn't encounter the deferred scenarios directly.

## Advisor sign-off (verbatim summary)

Commits verified in correct dependency order, building on the M1 chain.
Fit: clean one-way dependency, cached-projection invariant correctly
verified by code trace rather than prose — "the right level of scrutiny
for a correctness property that, if wrong, would silently produce stale
heartbeat snapshots." ToolFinished(Failed) judgment call named explicitly
as a T05 constraint. Deferred log correctly unchanged. Process: clean
milestone, cost correction is a reasonable calibration, workspace-isolation
slip materially different from T02's incident. M2 signed off. Proceed to
M3 decomposition.
