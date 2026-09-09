# T09 — OpenCode sweep-completeness predicate fix

**Contract version** — 1

**Context** — goal: correct T06's sealed `map_sweep` completeness check, which
currently checks the wrong field and permanently prevents sweep-driven
absence `Gone` in production · who uses it: the OpenCode adapter's sweep path
(via T08's live wiring), the only mechanism that detects a closed OpenCode
session when no terminal SSE frame arrives · scale: every OpenCode session,
ordinary ~8-session concurrency · criticality: silent, total, and permanent —
a closed session's tile never disappears via sweep; discovered as a real
regression while wiring T08, not a hypothetical.

**Delivery profile** — `tasks/2026-09-08-session-state-machine/delivery-profile.md` version 1 · task override: none

**Boundaries** — owns:

- `crates/dashboard/src/opencode/mapper.rs` — only the `map_sweep`
  completeness predicate (currently `capped_without_cursor = limit == 500 &&
  cursor.is_none()`) and directly adjacent code needed to compute it from
  `sessions.len()` instead of the requested `limit` value.
- `crates/dashboard/src/opencode/mapper_tests.rs` — new/updated tests for the
  corrected predicate.
- `tasks/2026-09-08-session-state-machine/contracts/T06-opencode-mapper.md` —
  wording-only correction to the completeness shorthand (§ around lines
  94-95, 123-124): replace the bare "`limit=500` with no cursor proof is
  capped/incomplete" with the precise `sessions.len() == limit` / `len <
  limit` formulation, citing `tasks/2026-09-08-session-state-machine.design.md`
  line 807-808's original `len == 500` wording as the source. This is a
  documentation-precision correction, not a contract renegotiation — no other
  T06 acceptance language changes.

Must not touch: any other part of `mapper.rs`'s sealed correlation, fencing,
or identity logic; `session_state/{events,machine,registry,publication}.rs`;
`claude/mapper.rs`; the T08 workspace or its files
(`claude/mod.rs`, `claude/mod_tests.rs`, `opencode/mod.rs`,
`opencode/mod_tests.rs`) — T09 and T08 have disjoint file ownership and land
independently, T09 first per the run's sequencing.

**Conventions** — `make build && make test && make clippy && make fmt` must
pass. The `RestObservation::Sweep` struct already carries both `limit: usize`
and `sessions: Result<Vec<SessionInfo>, RestFailure>` — the fix reads data
already present, no new field or client-layer change.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`

**Acceptance — done when**

1. `map_sweep`'s completeness predicate is `complete = sessions.len() <
   limit` (equivalently: `sessions.len() >= limit` ⇒ capped/incomplete),
   evaluated against the actual returned session count, not the requested
   `limit` value alone. The existing `cursor` field may be kept as a
   documented forward hook or removed — implementer's call, does not affect
   correctness.
2. A sweep whose returned list is shorter than the requested limit and is
   missing a previously-known route emits that route's absence tombstone
   (`Gone`), under the same newest-valid-complete-sweep and no-newer-input
   conditions T06 already enforces (unchanged).
3. A sweep whose returned list length equals the requested limit is still
   treated as capped/incomplete: listed sessions upsert, no absence tombstone
   is emitted for any missing route — this must not regress.
4. `contracts/T06-opencode-mapper.md`'s completeness wording is corrected to
   the precise `sessions.len()`-based formulation, citing the design doc as
   source.
5. All existing T06 fencing/quarantine/re-admission tests remain green
   unchanged in behavior — this task touches only the completeness predicate,
   not generation/operation fencing, quarantine transitions, or re-admission.
6. `make build && make test && make clippy && make fmt` pass in the isolated
   task workspace.

**Gate** — report-only (refine-loop)

**Dependencies** — T06 (`25027ba`); independent of T08 (disjoint files,
lands first per Sol's sequencing ruling)

## Review Frame

**As of** — contract version 1

**Context** — One-predicate correction to a sealed mapper's completeness
check; the design doc already specified the correct formulation (`len ==
500`), T06's implementation checked the wrong field.

**Expectations** — Trace to Acceptance 1–5: completeness now varies with the
actual returned count; the capped case (§3) must not regress; no other T06
fencing/quarantine/re-admission behavior changes.

**Depth** — Independent reviewer, same bar as T06's original review: this is
a silent-failure-mode predicate, not a size-based reason to shorten review.
No new deferrable concern classes are introduced by this task.
