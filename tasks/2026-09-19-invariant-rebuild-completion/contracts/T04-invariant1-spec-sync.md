# T04 — Invariant 1 spec sync

**Contract version** — 1

**Context** — goal: bring the spec files up to date with Invariant 1
(Containment) behavior that already shipped on `main` — `76791fd` (`Phase`
enum: `open_tools` only exists under `Phase::Running`), `45612b5` (the
terminal verdict moved into the `Phase::Idle` transition), `06d1c65`
(partial spec sync: `client.md` R4 and `visuals.md` R6.9 were already
amended for this; this task covers what `06d1c65` did not reach) · who uses
it: this run's Milestone 1, independent of every other milestone · scale:
three files, no code changes · criticality: mechanical — the target
behavior is already landed and stable, this is a documentation-accuracy
task, not a design task.

**Delivery profile** — `tasks/2026-09-19-invariant-rebuild-completion/delivery-profile.md`
version 1 · task override: none. Release bar item "Spec conformance checked
before design, per task" and "Spec sync in the same change" both name this
class of gap directly.

**Boundaries** — owns: editing exactly these three files to describe the
landed `Phase`/`ClosedNow` behavior accurately:

- `docs/specs/dashboard/client.md` — R4's remainder (beyond what `06d1c65`
  already synced) and R1.7 in full.
- `docs/specs/dashboard/overview.md` — R3.4.
- `docs/specs/dashboard/claude.md` — R17.

For each, read the current landed behavior directly from
`crates/dashboard/src/session_state/machine.rs` (`Phase` enum, the
`SessionObserved(ClosedNow)` → `Phase::Idle` transition, and how
`open_tools` is scoped only inside `Phase::Running`) before touching the
spec text — do not infer the behavior from the spec's own prior wording or
from this contract's summary above. Where a requirement's existing prose
describes a flat `turn`/`open_tools` model Phase superseded, correct it.
Where a `[REVIEW: ...]` marker's question is now answered by landed code,
resolve it and say which commit answers it; where it is not, leave it
verbatim — do not silently resolve an open design question as a side effect
of a wording pass.

Out of scope for this task, do not touch even if adjacent text looks stale:
any description of the periodic REST reconcile sweep, the heartbeat loops,
or their planned removal (Invariant 4 territory — Milestone 4a/4b/6 own
that, not this task) — do not anticipate or foreshadow that work here.

must not touch: no code edits; no spec files other than the three named
above. If fixing one of the three breaks a cross-reference into
`layout.md`, `visuals.md`, or `interactions.md`, do not edit those files —
name the break in the evidence file instead.

**Conventions** — `docs/specs/CLAUDE.md` governs this directory: invoke the
`writing-specs` skill before making any edit. R-numbers are stable
identifiers — never renumber, even when correcting a requirement; if
superseded, say so in place. Keep the one-scenario-per-requirement format:
if a requirement's `Given/When/Then` no longer matches the corrected
prose, rewrite the scenario too, don't leave it describing the old
behavior next to corrected requirement text.

**Skills to read and apply** — `writing-specs` (mandatory per
`docs/specs/CLAUDE.md`).

**Acceptance — done when** — `evidence/T04-invariant1-spec-sync.md` states,
per file, per requirement:
1. What the prose said before (quote or cite line numbers) and what it says
   after.
2. The exact `crates/dashboard/src/session_state/machine.rs` file:line the
   corrected text is grounded in.
3. Whether any `[REVIEW: ...]` marker was resolved, and which commit
   resolves it — or confirmation that all pre-existing `[REVIEW: ...]`
   markers in the touched requirements were left untouched.
4. Confirmation that no text about the reconcile sweep, heartbeats, or
   their removal was added or changed.

**Gate** — artifact-read (bare)

**Dependencies** — none.
