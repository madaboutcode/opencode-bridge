# T03 — Split `dto.rs` into a comparable core and volatile decoration

**Contract version** — 1

**Context** — goal: restructure `json_stream/dto.rs` internally so a
"comparable core" — the subset of snapshot state that changes only on a
real semantic event — is a distinct type that structurally cannot hold any
sampled/derived-at-emission-time field, while the public wire shape
(`SnapshotRecord` and everything it contains) stays byte-for-byte
unchanged. This is the prerequisite M2's change-detection engine (T04) and
event-loop wiring (T05) both depend on · who uses it: T04 imports the core
type/builder directly; T05 uses it transitively via T04 · scale: same as
T01/T02 (dozens of sessions per process) · criticality: this is an internal
restructuring of the already-gated, already-shipped public wire contract
(R6) — the wire shape must not move, but the internal split is what makes
R37/R39 compliance a compile-time property instead of a runtime discipline
for every later task in this milestone.

**Delivery profile** — `../delivery-profile.md` version 1.1 · task override:
this task exists because implementation evidence (T01's actual DTOs bake
volatile fields directly into the wire types) contradicted the profile's
assumption that a comparable core was already separable "for free." Advisor
confirmed this design and its three conditions below before this contract
was cut — see `decisions.md`, 2026-09-18 M2 design entry.

**Boundaries** — owns: `crates/dashboard/src/json_stream/dto.rs` (may
restructure internals freely; may also create a new file, e.g.
`crates/dashboard/src/json_stream/comparable.rs`, for the core types if
that's clearer than keeping everything in `dto.rs` — your call), and the
`json_stream/mod.rs` re-export list if a new file is created. Must not
touch: `crates/dashboard/src/json_stream/sink.rs`, `main.rs`, `shell/*`,
`mosaic/*`, `health.rs`, `snapshot.rs` — none of T02's wiring changes in
this task.

**Conventions** — Build: `cargo build --workspace`. Test: `cargo test
--all`. Lint: `cargo clippy --all-targets -- -D warnings`. Format: `cargo
fmt --check`. Same `CONTRACT`/`GUARANTEES`/`EXPECTS` doc-block convention
as T01/T02.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Acceptance — done when**
- The following fields are identified as volatile (sampled/derived at
  emission time, must never participate in state comparison) and moved out
  of whatever type ends up being the comparable core: `SnapshotRecord.
  sequence`, `SnapshotRecord.emitted_at`, `InventorySessionDto.
  last_activity_age_secs`, `OpencodeHealthDto.frame_age_secs`,
  `OpencodeHealthDto.frame_at`, `OpencodeHealthDto.sweep_age_secs`,
  `OpencodeHealthDto.sweep_at`, `ClaudeHealthDto.envelope_age_secs`,
  `ClaudeHealthDto.envelope_at`. Note `frame_at`/`sweep_at`/`envelope_at`
  are themselves derived (`now - Duration`, recomputed from a live
  `Instant` read on every call per their own doc comments) even though
  they look like stored timestamps — treat them as volatile, not
  comparable, for the same reason as their paired `*_age_secs` field.
  `InventorySessionDto.last_activity_at` and `.created_at` are real stored
  facts (`SessionSnapshot::last_updated`/`created_at`), not derived at
  emission time — these stay in the comparable core.
- A comparable-core type (or set of types) exists that has no field
  capable of holding any of the above — structurally impossible, not
  merely unused. It derives `PartialEq` (and `Eq` where every field
  supports it — check before dropping `Eq` for a field that could support
  it).
- `build_snapshot`'s existing public signature, behavior, and every
  existing field's value are unchanged. Building the wire `SnapshotRecord`
  now composes the comparable core plus the volatile fields (computed at
  the same call site as before) — however that composition is implemented
  (a `#[serde(flatten)]` field, manual struct construction from core +
  extras, or another approach), the **serialized JSON output for a given
  input must be identical to what it was before this task** — same fields,
  same names, same types, same nesting, same values.
- T01's existing `dto.rs` unit tests (`mapping_is_faithful_for_multi_
  project_multi_subagent_fixture`, the `r31_forbidden_fields_are_absent_
  from_serialized_output` test, and all others in that `#[cfg(test)] mod
  tests` block) pass **without modification**. T02's `sink.rs` tests and
  the `tests/json_stream_cli.rs` process-level tests also pass without
  modification (they call `build_snapshot`/`json_stream::run` and assert on
  serialized JSON — if the wire shape truly hasn't moved, these need no
  changes). If any existing test needs to change to make this task pass,
  stop and report it as an escalation in the gate report rather than
  editing the test to fit — that's the regression signal this task is
  built to protect.
- The comparable core (or a function that builds it from the same raw
  inputs `build_snapshot` takes) is exposed via a `pub` or `pub(crate)`
  seam that T04 can call without reaching into `dto.rs` internals beyond
  that seam. `build_snapshot` computes the core via this same seam — one
  mapping pass, not two (R41's "reuse, don't duplicate" applies here to
  the core/wire split itself, not just to the original reclassify/
  build_projects/compute_header_counts reuse).
- `cargo build --workspace`, `cargo test --all`, `cargo clippy
  --all-targets -- -D warnings`, `cargo fmt --check` all pass.
- No other file changed except the ones named in Boundaries.

**Gate** — report-only (refine-loop)

**Dependencies** — none (T01/T02 already landed and gated; this task
restructures T01's file but doesn't depend on any M2 task)

## Review Frame

**As of** — contract version 1

**Context** — Internal restructuring of gated M1 DTOs — separates
comparable core from volatile decoration so R37/R39 compliance becomes a
compile-time property. Wire shape must not move. Profile v1.1 fixed
decision, advisor-confirmed with three conditions.

**Expectations** — Verify every volatile field (9 enumerated in
Acceptance) is absent from the comparable core type. Verify
`last_activity_at` and `created_at` remain in the core. Confirm
`build_snapshot`'s serialized output is unchanged — T01's unit tests must
pass without modification. One mapping pass producing the core, not two
parallel mappings.

**Depth** — HIGH. A misclassified field here propagates silently into
T04's comparison — R33 or R37 violation with no local symptom.
