# M1 — milestone outcome

**Milestone:** M1 — Spec amendments and decoder corrections
**Run branch:** `feature/session-state-machine`
**Verdict:** signed off by advisor, 2026-09-08

## Gated tasks

| id | task | gate | commit |
|---|---|---|---|
| T01 | verify + commit spec-amendment diff | bare | `c62721c` |
| T02 | Claude decoder corrections (3 dropped shapes) | reviewed | `ae17e18` (supersedes reflog-only `19eb58e`) |

## Fit review (fresh reviewer, m1-fit-review agent)

All three corrected shapes match field-for-field and semantics-for-semantics
between T01's spec text (`docs/specs/dashboard/claude.md` R14) and T02's code
(`hook.rs`/`wire.rs`/`state.rs`): `PermissionRequest.tool_use_id` optionality,
`Notification.message` field name, `PostToolUse.tool_response` object-or-string.
Coalescing directionality (PermissionRequest always wins, Notification only
fills when empty) matches spec lines 280-284. ID-correlation logic is
correctly out of T01/T02's scope — it's T05's territory per PLAN.md. All 6
`deferred.md` items checked against T02's code: none silently already-fixed,
none contradicted.

**Forward-looking gap for T05 (not an M1 defect):** `hook.rs` discards
`prompt_id` during parsing, but spec R14 lists `prompt_id` on
PreToolUse/PostToolUse/PermissionRequest/Notification, and T05's mapper needs
it for the `prompt_id + tool_name` join. T05's contract must scope carrying
`prompt_id` as a common decoded field. Advisor confirmed this is correctly
scoped to T05, not an M1 fit defect — M1's boundary is the decoder, not the
mapper.

## Challenges and contests (both closed before milestone review)

1. T02 contract re-cut v1→v2 — owns list wrongly named `wire.rs`; actual fix
   location is `hook.rs`. Conductor correction; advisor refreshed the Review
   Frame.
2. Escalation — runner-t02 committed against stale v1 calibration and
   disposed the `state.rs` clobber gap as covered by existing deferred item 2,
   contradicting the advisor's reasoning. Advisor adjudicated: distinct gap,
   own `deferred.md` entry, resolved via follow-up correction not revert.
   Carried out (`deferred.md` item 5, source T02).

## Coordination incident (process, not a fit or quality defect)

T02 ran without `workspace-manager` isolation; a runner-spawned agent ran
`git reset --soft` on the shared run branch while the conductor was
independently committing on top of it. No data lost (recovered via reflog).
User's explicit choice: keep T01/T02 as verified rather than redo. Standing
rule added to `PLAN.md`'s git policy: mandatory `workspace-manager` isolation
for every reviewed task's runner from T03 onward. Full account in
`decisions.md` ("Coordination incident: unauthorized git reset on the run
branch").

## Deferred log

6 items, all current and properly formed (scenario/consequence/assumption/
trigger). No promotions this milestone — item 5 (clobber) is deferred-by-
design pending T03, not pulled forward early.

## Carried into M2 decomposition

Per advisor's M2-planning observation and the standing reversal already
recorded in `decisions.md` ("T02 escalation..."): T03's runner brief must
include an explicit step — verify the contract version and Review Frame
version match before spawning the reviewer — before T03 spawns. T03 is the
heaviest remaining task; two process deviations already occurred on a
two-task milestone, so this is not optional.

## Advisor sign-off (verbatim summary)

Commits verified in correct dependency order. Deferred log verified — item 5
correctly distinguishes itself from item 2, cites source T02, names T03 as
the superseding fix. Fit: `prompt_id` gap is a real T05 dependency, correctly
scoped to T05's contract rather than an M1 defect. Challenges: both properly
closed, proportionate response. Coordination incident: documented,
root-caused, mitigated; the user's choice to keep verified work rather than
redo is reasonable since implementation quality was never in question. M1
signed off.
