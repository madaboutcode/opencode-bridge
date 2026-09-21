# T14 — Delete the opencode sweep and its divergence checker (Milestone 4a, step two)

**Contract version** — **2** (v1 sealed 2026-09-19; re-cut 2026-09-21 on the advisor's ruling after
the window exposed a defect in the checker — see Preconditions and "Why this task exists" in
`T13d-divergence-probe-attestation.md`). Dispatch is gated on (a) T13d gating and (b) a **fresh
post-fix** observation window permitting it.

**Review Frame (advisor, v2 — operative)** — Context: T14 removes the last OpenCode reconciliation
instrument after a fresh post-T13d window authorizes deletion; that window validates the
replacement, not this diff. Expectations: verify attested-coverage permission; delete
sweep/checker as one unit; trace every removed fence, gate, timer, and test to its sole owner;
preserve reconnect/cold-start resync, selective retry, permission backstop, Unknown semantics, and
T19 v4 provenance/expiry and rollup unchanged; remove obsolete specs. Depth: focused but full on
ownership and negative diff; reject behavior changes, dead scaffolding, or reliance on pre-fix
evidence.

**Review Frame (advisor, v1 — superseded by v2 above, kept for history)** — Context: T14 irreversibly removes the last
OpenCode reconciliation instrument after live evidence authorizes deletion; risk
lies in deleting a surviving owner or disturbing the now-authoritative reactive
path. Expectations: verify the window permission first; delete checker and sweep
as one unit; remove only state and fences with no current caller; preserve
cold-start/reconnect, selective retry, Unknown, detail ordering, and permission
backstop unchanged; eliminate periodic-sweep specs now. Depth: focused but full on
ownership and negative diff — trace every deletion to its sole owner and rerun
reactive behavior; reject behavior changes and dead scaffolding.

**Preconditions** — **T19 v4 landed and gated**: T14 deletes machinery while retaining the
attestation-aware classifier T19 v4 establishes, and the advisor ruled that T14 stays
**undispatched** until it gates. T14's gate report must confirm that T19 v4's regressions
(open-assertion provenance/expiry, visible `Unknown` for stale observation-only opens, the
active-wait rule, and the **attestation-aware R6 rollup**) are **unchanged** by the deletion — T14
preserves that rollup and does not redesign it.
T13 landed (8408434): the sweep is read-only, waits for the
initial resync's baseline, classifies five ways and accounts for coverage.
**T13d gates first** (`T13d-divergence-probe-attestation.md`): the checker's REST-side probe must
consume the same attestation rule as the ingest path, otherwise this task's permission clause is
unsatisfiable by construction — a stale probe manufactured eight persistent `UNRESOLVED`
classifications on the merged tip on 2026-09-21, for sessions whose newest message is a user message
or which have empty history.
Ajeesh's window — **a fresh one, taken after T13d's fix lands** — must show **zero `UNDER-REPORT`
divergence, at least some attested comparisons, and no `UNRESOLVED` persisting past T13b's maximum
retry interval**, where `UNRESOLVED` counts only comparisons carrying **attested** REST evidence
(`UNRESOLVED` is meaningless against unattested or unavailable evidence, which is `INCOMPARABLE`).
The evidence already captured on the unfixed build is **supporting only** and grants no permission:
its `under_report=0` is directionally conservative but was measured with the stale instrument, and
its `UNRESOLVED` result is invalid (advisor's 2026-09-21 ruling). PLAN's rollback triggers are
binding.

**Why this task exists** — step two of 4a. The checker existed to falsify the
reactive path while the old sweep was still available as a safety net; once the
window's record permits, both the sweep's remains and the checker go, and the
reactive path becomes authoritative on its own: reconnect resync (serialized,
with T13b's selective-failure isolation), cold-start resync through the same
mechanism, the permission backstop (Ajeesh's one approved periodic exception), and
the unavailable-observation display.

**Rollback trigger (binding)** — two triggers, distinguished by cause (advisor ruling, 2026-09-22,
after T21 amended the state-truth policy); one instance is enough for either:
1. **This task's trigger:** authoritative reactive evidence says an OpenCode session is running or
   attention-bearing, yet it shows `Idle` or vanishes because cold-start/reconnect/SSE maintenance
   failed after the sweep deletion → revert this commit before any forward repair.
2. **T21's posture trigger (not this task's failure):** a genuinely active or attention-bearing
   session is hidden specifically because its evidence is stale and unattested at `W` → revert
   T21's demotion for that class and restore visible `Unknown`; do not blame this deletion unless
   investigation also shows reactive evidence was lost.
The original single sentence ("any single post-deletion instance of a session showing `Idle` or
vanishing while genuinely running reverts this commit") is superseded: it would treat T21's
explicitly accepted false-negative risk as automatic evidence that the deletion failed.

**Boundaries** — owns:

- `crates/dashboard/src/opencode/mod.rs` — remove `run_reconcile_sweep`, the
  divergence checker loop, `RECONCILE_INTERVAL`, the checker's classification,
  coverage accounting and logging seam, and the module `CONTRACT` text that
  describes them.
- Shared state that existed only for the sweep/checker — the one-shot
  `initial_resync_done` gate, sweep baselines/snapshots, and any generation or
  fence used **solely** by them. Each removal must name the owner it is deleting
  for, per T13's retained-fencing note; anything with another owner stays, with
  that owner stated.
- Tests belonging to the checker; reactive-path tests stay untouched and passing.
- `docs/specs/dashboard/client.md` R4/R1.7 — remove the remaining
  periodic-sweep wording (T13 already described the checker as transitional;
  Milestone 6 does the final audit across all specs).

Required behavior:

1. **No periodic reconciliation sweep remains (precise invariant).** No periodic
   `list_sessions` or session-message reconciliation sweep remains on the opencode
   side; the permission backstop is the only remaining periodic REST
   reconciliation lane — Ajeesh's approved narrow exception, explicitly **not**
   touched here. Transport keepalive, request timeouts and reconnect-backoff
   timers are **not** in scope and may legitimately remain.
2. **The reactive path is complete and untouched**: reconnect resync with
   selective-failure isolation and its retry lane, cold-start resync, the
   permission loop and its ordering seam, and the unknown-state display.
3. **Only ownerless machinery is deleted.** Anything shared that still has a
   caller stays, with the caller named in the code.
4. **Specs stop describing a sweep** — no requirement left claiming a periodic
   reconcile, and no dangling reference to the deleted checker.

**must not touch** — the reactive path (`run_sse_loop`, `run_reconnect_resync`,
its retry lane, the permission reconcile loop or its seam, `is_running`, the epoch
handling, the unknown-marker semantics); the Claude adapter (T16/T17's); anything
in `session_state`.

**Conventions** — repo `CLAUDE.md`: adapter-local reasoning stays adapter-local;
`CONTRACT` blocks stay in sync; spec R-numbers cited, never renumbered;
`make build && make test && make clippy && make fmt` clean.

**Skills to read and apply** — `code-quality`.

**Acceptance — done when**:

1. `run_reconcile_sweep`, the checker loop, `RECONCILE_INTERVAL` and the
   checker's logging/coverage code are gone, proven by a **current-caller
   inventory** — every removed item traced to its sole owner — plus
   reactive-behaviour tests, not by a brittle source-text assertion. The
   permission backstop is the only periodic REST reconciliation lane left;
   transport keepalive, request timeouts and reconnect backoff are untouched and
   out of scope.
2. The reactive-path suite passes unchanged (reconnect, cold-start resync,
   selective failure, unknown display, permission backstop).
3. No fence or generation is removed while it has a caller; the retained-fencing
   note names every remaining owner, and the shared state (including
   `initial_resync_done` if nothing else consumes it) is either removed or has a
   named consumer.
4. `client.md` no longer describes a periodic sweep.
5. No change outside the opencode adapter and that spec.
6. `make build && make test && make clippy && make fmt` all clean.

**Gate** — report-only (refine-loop). Ruled by the advisor: the standing
safety-net-removal constraint holds — the observation window proves the
replacement under observation, but it does not review the deletion diff, the owner
accounting, or accidental disturbance of the reactive path. Smallness narrows
reviewer depth; it does not remove the reviewer.

**Dependencies** — after T13 (gated), **after T19 v3 (gated)**, and after Ajeesh's observation
window permits it. T17 (the Claude lease removal) is independent of this task, each on its own
window record.
Milestone 6 follows both.
