# T01 — Invariant 3 subsumption check

**Contract version** — 1

**Context** — goal: determine whether Invariant 1's landed `Phase::Idle` transition
(which drops `open_tools` by construction) already satisfies Invariant 3
(Authoritative Resync — a REST terminal observation closes all tool activity,
not just the turn) · who uses it: this run's Milestone 3 scoping decision
(execute it as its own milestone, or skip as already subsumed) · scale: one
gating decision · criticality: reversible research task, no code changes.

**Delivery profile** — `tasks/2026-09-19-invariant-rebuild-completion/delivery-profile.md`
version 1 · task override: none.

**Boundaries** — owns: read-only investigation of
`crates/dashboard/src/session_state/machine.rs` (`apply_observed_turn`,
`Phase::Idle` transition on `SessionObserved(ClosedNow)`),
`crates/dashboard/src/opencode/mapper.rs` (`map_rest_observation` /
`is_running` / `ObservedTurn::ClosedNow` construction),
`session_state/machine_tests.rs` (existing coverage); produces
`evidence/T01-invariant3-subsumption.md`. must not touch: no code edits, no
other files.

**Conventions** — read-only task; no build/test run required to answer this
question, though you may run `cargo test` read-only (no edits) if it helps
confirm current behavior.

**Skills to read and apply** — none (pure investigation).

**Acceptance — done when** — `evidence/T01-invariant3-subsumption.md` states,
with file:line citations, a clear yes/no verdict: does a REST `ClosedNow`
observation while `Phase::Running` already drop *all* open tool state
unconditionally today (matching Invariant 3's rule in full), or does a gap
remain (e.g., only the turn/phase closes, some tool-adjacent state survives)?
Cite the exact code path that proves the verdict either way.

**Gate** — artifact-read (bare)

**Dependencies** — none.
