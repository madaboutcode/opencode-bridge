# Run Decisions — agentgrid-omp-harness

Append-only. Per-run decisions only.

## APPROVAL: 2026-09-22 — Agent role bindings

**Considered** — The original plan bound every delegated role to Muse; the live OMP environment also provides explicit model and reasoning-effort agent definitions.

**Chosen** — Advisor `sol-medium`; bookkeeper `mimo`; architect `sol-high`; implementer `deepseek-flash`; reviewer `luna-high`. Each role uses a distinct agent instance, and an implementer never reviews its own task.

**Why** — The user explicitly selected these bindings. OMP discovery launches for `sol-medium`, `sol-high`, and `luna-high` succeeded before the run record was updated.

**Limitations** — The binding selects configured OMP agents; actual provider availability remains an external runtime dependency. Review independence comes from separate instances and responsibilities, not different vendors.

**Reversal** — Revisit only if a selected agent cannot execute its assigned role or the user changes the binding. Record any replacement here before dependent work proceeds.

## APPROVAL: 2026-09-22 — delivery-profile.md v1

user approved delivery-profile.md v1 without revision on 2026-09-22.

## APPROVAL: 2026-09-22 — Definition-of-ready scoping sign-off

Advisor granted definition-of-ready SCOPING SIGN-OFF on 2026-09-22 after confirming every checklist item; no blockers remain. This is scoping only, not decomposition-plan approval.

## APPROVAL: 2026-09-22 — Decomposition plan (decomposition.md)

Advisor granted DECOMPOSITION-PLAN APPROVAL for `decomposition.md` on 2026-09-22; no blockers remain and architect contract authoring may proceed.

## DECISION: 2026-09-22 — Inserted task T4A approved

on 2026-09-22 the Advisor approved stable inserted task T4A, the provider-neutral atomic checkpoint event/reducer seam, with exact boundary/dependency/G3A corrections now in PLAN.md and decomposition.md; corrected decomposition remains approved for contract authoring.

## SEAL: 2026-09-22 — Contract versions T00–T12 + T4A

seal these exact advisor-approved contracts: T00 v1, T01 v2, T02 v1, T03 v3, T04 v1, T04A v2, T05 v3, T06 v2, T07 v2, T08 v1, T09 v3, T10 v2, T11 v2, T12 v2. Advisor supplied version-matched Review Frames and explicitly recommended sealing; architect's independent luna-high Pass 3 is overall PASS with no unresolved finding.

## APPROVAL: 2026-09-22 — Reviewer model binding (RV-1)

on 2026-09-22 the user approved RV-1: the reviewer role spawns as registered agent `luna-high` (raw model selectors are not valid spawn names); that registration now maps to exact model `openai-codex/gpt-5.6-luna:xhigh`, replacing the exhausted prior route to `openai-codex-2/gpt-5.6-luna` that failed with usage_limit_reached. Applies to the T3/T4A retry reviews and all remaining task reviewers; implementer remains deepseek-flash and reviewer instances remain distinct.

## DECISION: 2026-09-22 — T04 contract revised to v2 (T04/T03 disconnect escalation closed)

**Disposition** — Advisor: DECOMPOSITION FLAW. Correct now by removing unreachable T04 physical-liveness state/API.

**Chosen** — Revise the T04 contract to v2, touching `state.rs` only: remove `live`, `on_disconnect`, and `is_owner`; current-owner bye uses ownership+tombstone state; silent close emits no record and mutates nothing; preserve all fencing/publication/Gone/retirement/capacity behavior. T03/T05 gates remain valid. PLAN.md and decomposition.md authority wording already corrected.

**Rationale** — T04's physical-liveness transition (`on_disconnect` → `live=false`) has no landed caller: T03 emits only admitted wire records and no connection-close record, and T05 consumes only those records, so wiring the module produces dead_code warnings (T12 requires clippy with warnings denied) and an unreachable transition. Silent close publishes nothing and invents no closure, so removing the state/API is the smallest truthful correction; `is_owner` was unused and duplicated T04 gate ownership decisions.

**Escalation** — closed: `tasks/2026-09-21-agentgrid-omp-harness/escalation-T04-disconnect.md`; run log records the Escalation → Decomposition transition.

## SEAL: 2026-09-22 — T04 contract v2 (supersedes T04 v1)

Advisor approved and sealed T04 contract v2 with a version-matched Review Frame. T03 v3 and T05 v3 gates remain valid. The T04 v1 gate/commit d670f36559cda5555a24487e23f00c8494fb6bfb is superseded pending the narrow correction (remove unreachable disconnect state/API under sealed v2, re-gate, land one superseding T04 commit); its history stands and is not erased.
