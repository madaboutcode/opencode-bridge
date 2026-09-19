# T01 — Public JSON DTO types and the snapshot-mapping function

**Contract version** — 1

**Context** — goal: define the versioned public JSON DTOs (envelope,
inventory, layout, health) for `agentgrid --json`, plus the pure mapping
function that builds them from the crate's existing internal types,
enforcing the public schema's field inclusion/exclusion rules by
construction rather than by runtime discipline · who uses it: T02's CLI/
event-loop wiring in this same milestone (immediate consumer), and,
transitively, any external `agentgrid --json` consumer once T02-T05 land
(testing/debug tooling first, a possible alternative grid UI later) · scale:
dozens of sessions/projects per process — not a distributed-system
concern · criticality: this is the versioned public wire contract
(requirements R6). A missing or wrongly-shaped field here is the most
expensive mistake in this run to catch late — fixing it after a version-1
consumer depends on it forces a `schema_version` bump.

**Delivery profile** — `../delivery-profile.md` version 1.1 · task override: none

**Boundaries** — owns: `crates/dashboard/src/json_stream/dto.rs` (new),
`crates/dashboard/src/json_stream/mod.rs` (new — `pub mod dto;` plus
re-exports and the module's `CONTRACT`/`GUARANTEES`/`EXPECTS` doc block; do
not add a `sink`/`run` submodule or any event-loop code here, that's T02),
one new `pub mod json_stream;` line plus a matching doc-comment bullet in
`crates/dashboard/src/lib.rs` (follow the existing per-module bullet style
at the top of the file — see how `naming`/`mosaic`/`quota` are introduced).
Must not touch: `main.rs`, `shell/*`, `mosaic/*`, `health.rs`, `snapshot.rs`,
`session_state/*`, `adapter.rs` — all of these are read-only inputs to the
mapping function; this task consumes their public types and functions, it
does not modify them.

**Conventions** — Build: `cargo build --workspace` (or `make build`). Test:
`cargo test --all` (or `make test`). Lint: `cargo clippy --all-targets --
-D warnings` (or `make clippy`) — must pass, zero warnings. Format:
`cargo fmt` before done. Spec R-numbers are stable identifiers — cite the
relevant ones (R6, R13-R15, R17-R31, R40) directly in doc comments on the
new DTO types and the mapping function, the same way `snapshot.rs`/
`adapter.rs` already cite `client.md`'s R-numbers inline. This crate's
convention (see `session_state/events.rs`, `claude/mod.rs`, `logging/mod.rs`
for precedent) is a module-level `//! CONTRACT: <module path>` doc comment
with `GUARANTEES:`/`EXPECTS:` lists — add one to `json_stream/mod.rs` (or
`dto.rs`) following that shape; there is no `DESIGN.md` for this new module
(none exists yet, and this run's `delivery-profile.md` is the applicable
design source per repo convention for a new cross-cutting feature) so the
`CONTRACT` doc block is the durable record, not a separate design file.

**Skills to read and apply** — `code-quality` (encapsulation: this module
must not leak `mosaic`'s geometry/color vocabulary or `snapshot.rs`'s
forbidden fields), `writing-unit-tests`.

**Acceptance — done when**
- `crates/dashboard/src/json_stream/dto.rs` defines: the common record
  envelope (`schema_version: 1`, `type`, `sequence`, `emitted_at`,
  `agentgrid_version` — R13); a `snapshot` record body with `window`
  (R18), `inventory.projects`/`inventory.sessions`/`inventory.counts`
  (R19-R22, R28) including every discovered session (hidden/idle/subagent
  included, R20), stable opaque identity fields, source, project/parent
  relationships, generated display name, source activity time/age or null,
  lifecycle, and classification with visibility + state
  (`running`/`needs_you`/`idle`/`stale`) plus aggregate-compatible booleans
  (R21-R23); `layout.projects` preserving TUI project/session order and
  generated names, nested visible subagents in TUI display order, hidden
  records excluded (R24-R27); `layout.counts` matching TUI aggregate
  semantics (R29); health with derived OpenCode/Claude state plus nullable
  latest-observation timestamps/ages (R30). All derive `Serialize` only
  (never `Deserialize` — R14 "consumers must ignore unknown fields" is a
  consumer-side contract, not a producer-side one).
- The DTO types structurally exclude every R31-forbidden category: no
  prompts, transcript bodies, tool payloads, raw upstream events, token/
  quota details, absolute project paths, geometry, coordinates, colors, or
  internal lease fields. `files_touched` is excluded entirely per the
  delivery profile's fixed decision (not included, not even redacted).
- A pure function (name and exact signature are this task's call — e.g.
  `build_snapshot`) takes the existing `LiveState`'s session slice (or
  equivalent), the active `Window`, and a `HealthSnapshot`, plus `now`, and
  produces the DTO tree by calling the crate's existing reused logic —
  `shell::reclassify::reclassify`, `mosaic::view::build_projects`,
  `mosaic::compute_header_counts`, `health::HealthSnapshot::derive` (already
  computed by the caller, just mapped) — never reimplementing
  classification or layout ordering (R41).
- Unit tests construct `SessionSnapshot`/`ProjectView`/`HealthSnapshot`
  fixtures by hand (the same pattern `shell::live`'s existing tests use) and
  assert: the mapping is faithful for a representative multi-project,
  multi-subagent fixture; every R31-forbidden field name is absent from the
  serialized JSON output (a test that documents the structural guarantee,
  not just relies on the type system); `schema_version` serializes as `1`.
- `cargo build --workspace`, `cargo test --all`, `cargo clippy --all-targets
  -- -D warnings`, `cargo fmt --check` all pass.
- No other file changed except the ones named in Boundaries.

**Gate** — report-only (refine-loop)

**Dependencies** — none

## Review Frame

**As of** — contract version 1

**Context** — Versioned public DTOs — the wire contract (R6). Risk axis 2
(DTO field selection, R31 exclusion) rated MEDIUM-HIGH in profile v1.1; a
field mistake here forces a schema_version bump post-release.

**Expectations** — Verify every DTO field against R21-R31. Confirm
R31-forbidden categories are structurally absent from types, not filtered
at runtime. Confirm the mapping function calls existing
reclassify/build_projects/compute_header_counts without reimplementing
(R41). Unit tests must cover a multi-project multi-subagent fixture and
assert forbidden field names absent from serialized JSON.

**Depth** — HIGH. R46 (one snapshot tells all) and R48 (layout renderable
from snapshot alone) depend on field completeness. R45 (valid NDJSON)
depends on serialization correctness.
