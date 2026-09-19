# T04 — Change-detection engine

**Contract version** — 1

**Context** — goal: the comparison logic that decides whether a newly
built snapshot differs from the previous one in any way that must be
emitted (R33), using T03's comparable-core type so timestamp/age-only
churn structurally cannot trigger a false emission (R37, R39) · who uses
it: T05's event-loop wiring, which calls this engine once per wake · scale:
dozens of sessions per comparison, called roughly every few seconds ·
criticality: the profile's highest-risk axis in this run — a
misclassified field here either silently drops a real update (R33
violation) or spams a spurious one (R37 violation).

**Delivery profile** — `../delivery-profile.md` version 1.1 · task override: none

**Boundaries** — owns: a new module, e.g.
`crates/dashboard/src/json_stream/change_detect.rs` (name is this task's
call), plus the corresponding `pub mod` line in `json_stream/mod.rs`. Must
not touch: `json_stream/dto.rs` (T03's — import and call its comparable-
core seam, never redefine or restructure it further; if you find T03 left
a field misclassified, flag it in the gate report rather than silently
patching T03's file), `json_stream/sink.rs` (T02's — event-loop wiring is
T05's job, this task only produces the comparison function T05 will call),
`main.rs`, `shell/*`, `mosaic/*`, `health.rs`, `snapshot.rs`.

**Conventions** — Build: `cargo build --workspace`. Test: `cargo test
--all`. Lint: `cargo clippy --all-targets -- -D warnings`. Format: `cargo
fmt --check`. Same `CONTRACT`/`GUARANTEES`/`EXPECTS` doc-block convention
as prior tasks.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Acceptance — done when**
- A function or type exists that, given the previous comparable-core value
  (or `None` for "no previous snapshot yet") and a newly built one, decides
  emit-or-not via structural equality (`PartialEq`) on T03's core type —
  no dirty flags, no hashing, no manual field-by-field skip list.
- This module also names and documents the wake cadence M2's design calls
  for — a constant (exact value is this task's call; must be well under
  the 900-second default window granularity per the delivery profile's
  discussion, and must not be the TUI's 250ms/50ms tick, per R36) —
  documented with the reasoning, for T05 to consume when it wires the
  actual timer.
- Unit tests, using hand-built fixtures (same pattern as `shell::live`'s
  and T01's own tests — construct `SessionSnapshot`/comparable-core values
  directly, no channel or process needed), cover:
  - R33: at least one test per trigger category — inventory membership
    change, a session's classification change, a layout ordering/grouping
    change, an aggregate count change, a health-state change — each
    produces "emit."
  - R36/R37: a comparison where only a sampled/age field would differ (if
    it were present, which it structurally isn't on the core) produces "no
    emit" — i.e., two core values built moments apart from otherwise
    identical raw input compare equal.
  - R34/R35: a session crossing the active-window boundary (built via two
    core values from the same raw session but a `now`/`window` pair that
    puts the session on either side of the boundary) produces "emit."
  - R39: `emitted_at` and sampled age fields cannot appear in the
    comparison type at all — this is structural per T03, but add one test
    that documents it (e.g. asserting the core type's field set, or that
    two core values differing only in what would have been an age value
    compare equal because the field doesn't exist to differ).
  - Sequence discipline: this module's contract with T05 is that sequence
    only increments on an actual "emit" decision — document and test this
    as the function's return contract (e.g. it returns whether to emit,
    T05 owns the actual counter).
- `cargo build --workspace`, `cargo test --all`, `cargo clippy
  --all-targets -- -D warnings`, `cargo fmt --check` all pass.
- No other file changed except the ones named in Boundaries.

**Gate** — report-only (refine-loop)

**Dependencies** — T03

## Review Frame

**As of** — contract version 1

**Context** — Change-detection comparison logic — profile v1.1's
highest-risk axis (risk 1, HIGH). Structural PartialEq on T03's comparable
core. A misclassified field silently violates R33 (missed update) or R37
(spurious emission).

**Expectations** — Unit tests cover every R33 trigger category (inventory
membership, classification, layout ordering, counts, health). R36/R37
tests confirm age-only churn produces no emission. R34/R35 tests confirm
window-boundary crossing triggers emission. Wake cadence constant
documented with reasoning. Sequence contract (emit decision returned,
counter owned by caller) is tested.

**Depth** — HIGH. R45 and R49 depend on this engine's correctness. Every
trigger category must have a test.
