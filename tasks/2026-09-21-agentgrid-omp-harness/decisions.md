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
