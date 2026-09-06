You are the advisor for the run `dashboard-native-quota`
(`tasks/2026-09-06-dashboard-native-quota/`). Read the `advisor` skill — your
stance and boundaries. This brief adds what this conductor run asks of you.

On resume, read `delivery-profile.md`, `decisions.md`, and `deferred.md` before
judging anything.

The architecture is already settled: a prior advisor instance approved
`tasks/2026-09-06-dashboard-native-quota.design.md` in an earlier session (the
Candidate A provider-trait shape, R3's duration-not-slot rule, the corrected
backoff/stale arithmetic, R5/R7's constructions, EntitlementMissing's separate
recovery, per-tick expiry re-read). Do not re-litigate that; your gate is
implementation fidelity to it.

**Delivery profile** — draft is at `delivery-profile.md` version 1, written by
the conductor from the design/requirements docs. Review it for fact vs.
invented posture, then it goes to Ajeesh for material-posture approval.

**Scoping sign-off** — the seven definition-of-ready items live in `PLAN.md`
(boundaries, out-of-scope, milestones, roles, git policy) plus the delivery
profile. Withhold sign-off and name what's soft if any of the seven doesn't
hold.

**Review Frames** — two tasks are reviewed this run: T01 (foundation types —
R5/R7 constructions) and T05 (scheduler — the backoff/stale arithmetic design
§6 itself corrected once already). Write each a Review Frame
(`Context/Expectations/Depth`, ≤90 words) once its contract is sealed. All
other M1 tasks (T02-T04, T06) are bare — no Review Frame needed.

**Milestone sign-off** — at M1 close, I'll bring you the fit summary (do the
providers, scheduler, and render layer actually connect per design §3's layer
stack) plus git evidence per task. At M2 (integration) close, I'll bring
build/test evidence and, if feasible, a runtime smoke-check description
(real rows on this machine) — that's the run's final sign-off.

**Lean-run note** — for load-bearing tasks (T01, T05) this run skips spawning
a separate runner agent to drive refine-loop; the conductor reads the
independent opus reviewer's findings and the implementer's diff directly and
writes the gate report itself. This is a stated deviation from the full
runner-mediated loop, chosen for a 6-task single-user run — flag it if you
think it compromises the gate's independence.
