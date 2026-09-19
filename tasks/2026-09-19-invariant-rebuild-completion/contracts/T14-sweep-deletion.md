# T14 — Delete the opencode sweep and its divergence checker (Milestone 4a, step two)

**Contract version** — 1 (draft pending the advisor's Review Frame and gate-mode
ruling; dispatch is additionally gated on Ajeesh's observation window permitting
it)

**Review Frame** — _(advisor's, pending)_

**Preconditions** — T13 landed (8408434): the sweep is read-only, waits for the
initial resync's baseline, classifies five ways and accounts for coverage.
Ajeesh's window must show **zero `UNDER-REPORT` divergence, at least some
successful comparisons, and no `UNRESOLVED` persisting past T13b's maximum retry
interval** (PLAN's rollback triggers, binding).

**Why this task exists** — step two of 4a. The checker existed to falsify the
reactive path while the old sweep was still available as a safety net; once the
window's record permits, both the sweep's remains and the checker go, and the
reactive path becomes authoritative on its own: reconnect resync (serialized,
with T13b's selective-failure isolation), cold-start resync through the same
mechanism, the permission backstop (Ajeesh's one approved periodic exception), and
the unavailable-observation display.

**Rollback trigger (binding)** — any single post-deletion instance of a session
showing `Idle` or vanishing while genuinely running reverts this commit. One
instance, not a pattern: the bar is a lost attention signal.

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

1. **No timer-driven enumeration remains.** Nothing enumerates sessions on a
   schedule after this change except the permission backstop — Ajeesh's approved
   narrow exception, which is explicitly **not** touched here.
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
   checker's logging/coverage code are gone; a test or equivalent proof shows the
   only remaining timer on the opencode side is the permission backstop's.
2. The reactive-path suite passes unchanged (reconnect, cold-start resync,
   selective failure, unknown display, permission backstop).
3. No fence or generation is removed while it has a caller; the retained-fencing
   note names every remaining owner, and the shared state (including
   `initial_resync_done` if nothing else consumes it) is either removed or has a
   named consumer.
4. `client.md` no longer describes a periodic sweep.
5. No change outside the opencode adapter and that spec.
6. `make build && make test && make clippy && make fmt` all clean.

**Gate** — report-only or bare: **to be ruled by the advisor** (the standing
constraint is that safety-net removal always gets a reviewer; this is the small
second half of a removal whose evidence is the window's record, so the conductor
is asking whether it still warrants a full refine-loop or a bare gate with
conductor-read evidence).

**Dependencies** — after T13 (gated) and after Ajeesh's observation window permits
it. T17 (the Claude lease removal) is independent, each on its own window record.
Milestone 6 follows both.
