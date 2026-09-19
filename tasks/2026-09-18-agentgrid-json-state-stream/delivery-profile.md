# Delivery Profile — agentgrid-json-state-stream v1

Profile version: 1.1 (v1 approved by user 2026-09-18; v1.1 corrects the
role-bindings table and adds explicit milestone sequencing per the advisor's
non-blocking scoping-sign-off annotations — no scope or posture change)
Requirements baseline: R1-R50 (frozen, status COMPLETE)
Branch: `feat/agentgrid-json-state-stream`
Write surface: primarily `crates/dashboard/`; M3 test infrastructure may touch `crates/opencode-client/` if a failure-injection override is needed there (resolved at M3 task contract, not assumed now).

## Scope

A supported, versioned `agentgrid --json` mode: NDJSON state stream on stdout representing the same classified dashboard state as the ratatui TUI. Complete snapshots on semantic state change, plus structured error and shutdown records. First consumer: testing/debugging.

## Risk axes

**1. Change detection correctness (M2) — HIGH.**
R33 triggers emission on "public semantic state change." R37/R39 require non-emission on timestamp/age-only changes. The structural-PartialEq approach (volatile fields absent from the comparable struct by construction) substantially mitigates this. Residual risk: a field misclassified as volatile silently violates R33 (missed updates); one misclassified as comparable violates R37 (spurious emission). The boundary between comparable and volatile fields must be reviewed exhaustively at M2.

**2. DTO field selection and R31 exclusion (M1) — MEDIUM-HIGH.**
R40 mandates dedicated DTOs. R31 forbids specific categories (prompts, transcripts, token details, absolute paths, geometry, colors, internal lease fields). Enforced by construction: forbidden fields are absent from the DTO structs. Residual risk: the mapping function's field selection must be verified against R21-R31. A missing field violates R46; an extra forbidden field violates R31. Because DTO types are the public contract (R6), mistakes here force a schema-version bump — the cost of a post-release correction is high.

**3. Stdout discipline under failure (M3) — MODERATE.**
R2/R45 require stdout to contain only valid JSON. The sink owns stdout exclusively. Risk: panic handlers, library debug output, or error-path formatting could corrupt the stream. Mitigated by process-level tests under error conditions.

**4. Test infrastructure for failure injection (M3) — KNOWN GAP.**
No mock HarnessAdapter or env-var failure-injection point exists today. Needed for M3's startup-failure (R8) and degradation (R9/R10) tests. Resolution deferred to M3 task contract. Risk: if no clean injection point is found, M3's failure tests may be fragile or incomplete.

**5. Reuse fidelity (M1) — LOW but foundational.**
The five building blocks (LiveState, reclassify, build_projects, compute_header_counts, HealthSnapshot::derive) are proven separable from ratatui — confirmed by code reading and the existing mosaic_dump.rs example. The mapping function is new glue. Risk: glue introduces subtle behavioral differences from the TUI's use of the same functions (different input preparation, call order). M1's gate evidence must confirm equivalence.

## Fixed decisions

| Decision | Rationale |
|---|---|
| `files_touched` excluded from v1 DTO | R31 spirit ("don't leak filesystem details"); conservative avoids gray-area breaking change |
| Change detection via structural PartialEq | Volatile fields absent by construction; R37/R39 compliance is a compile-time property, not a runtime discipline |
| `json_stream/` module outside `mosaic` | Physical separation prevents geometry/color vocabulary leakage (R31) |
| M1 includes minimal SIGINT exit (exit 0, no shutdown record) | Clean milestone boundary; M3 adds the record and its tests |
| Emission rate unbounded in v1 | First consumer is testing/debugging; coalescing only within one event-loop turn per R38 |

## Milestones

### M1 — Correct one-shot snapshot

**Scope:** Public DTO types (`dto.rs`), mapping function `build_snapshot`, CLI `--json` flag wiring to `json_stream::run()`, minimal SIGINT handler (exit 0, no shutdown record).

**R-numbers:** R1-R4, R7, R13-R15, R17-R31, R40-R43, R50.

**Gate evidence required:**
- Process test: spawn `agentgrid --json`, parse first stdout line as JSON, assert envelope (schema_version=1, type="snapshot", sequence=1, emitted_at present, agentgrid_version present per R13), assert inventory/layout/health structure present and shaped per R17-R30, send SIGINT, assert exit 0.
- Unit tests: DTO construction from hand-built SessionSnapshot/ProjectView/HealthSnapshot fixtures; verify R31 exclusions (forbidden fields absent from serialized output — this is structural but a test documenting it is valuable).
- R50 negative test: binary without `--json` still launches TUI (process-level, not a TUI interaction test — just confirm it doesn't crash or emit JSON).

**Review depth: HIGH.** The DTO types are the versioned public contract. Reviewer must verify every field against R21-R31 and confirm the mapping function's field selection is complete (R46) and exclusive (R31). This is the review where a missed field is cheapest to catch and most expensive to miss.

### M2 — Emission semantics

**Scope:** Change detection engine (structural PartialEq on StreamState), event-loop wiring (sink connected to mpsc channel), wake cadence for time-driven recomputation (R34, health-from-elapsed-time), coalescing within one event-loop turn (R38).

**R-numbers:** R32-R39.

**Gate evidence required:**
- Unit tests with synthetic SessionEvent fixtures: emission on real semantic change (R33 — at least one test per trigger category: inventory membership, classification, layout ordering, counts, health), non-emission on timestamp-only change (R37), non-emission on TUI-tick-equivalent wake (R36), coalescing within one turn (R38), emitted_at/age excluded from comparison (R39 — verified structurally but tested behaviorally), window-boundary crossing triggers emission (R34/R35), sequence is monotonically increasing.
- Process-level test (required): spawn binary, confirm a real state change produces a second snapshot line, confirm a non-semantic interval does not produce one.

**Review depth: HIGH.** Highest-risk seam. Reviewer must verify: (a) the boundary between StreamState fields (comparable) and wire-serialization-only fields (volatile/sampled) is correctly drawn — every field classified, none ambiguous; (b) every R33 trigger category has at least one unit test; (c) wake cadence is coarse enough to satisfy R36 (not TUI-tick-driven) but fine enough to catch R34 boundary crossings within a reasonable latency.

### M3 — Lifecycle and failure contract

**Scope:** Error record emission (startup failure R8, runtime failure R9), degradation remains in snapshot health not error (R10), shutdown record on SIGINT/SIGTERM (R11), abrupt-kill tolerance (R12), test infrastructure for controlled failure injection.

**R-numbers:** R8-R12, R49.

**Gate evidence required:**
- Process tests: startup/pairing failure produces error record + nonzero exit (R8); SIGINT produces shutdown record + exit 0 (R11); SIGTERM produces shutdown record + exit 0 (R11); degradation produces health change in snapshot, not error record (R10).
- R12 negative case: SIGKILL — test documents that shutdown record may be absent, does not assert its presence.
- Error and shutdown records conform to envelope contract (R13): schema_version, type, sequence, emitted_at, agentgrid_version all present.
- Stdout discipline under failure: error record is valid JSON; no non-JSON data on stdout even when the error path fires (R45).
- Test infrastructure for failure injection resolved and documented (env-var override or fixture shim).

**Review depth: MEDIUM.** Signal handling and error formatting are well-understood patterns. Reviewer focus: (a) error record shape matches R13 envelope, (b) stdout discipline maintained under error conditions (R45), (c) the R9/R10 boundary (unrecoverable runtime failure vs. source degradation) is correctly drawn — this is a judgment call the implementer makes and the reviewer must validate against the requirements.

## Acceptance coverage map

| Acceptance R-number | Covered by milestone | How |
|---|---|---|
| R45 (valid NDJSON only) | M1 + M3 | M1 process test parses JSON; M3 verifies under error paths |
| R46 (one snapshot tells all) | M1 | DTO shape review + unit test |
| R47 (historical-session regression testable) | M1 + M2 | Inventory age/classification vs layout visibility |
| R48 (second client can render layout) | M1 | DTO shape — no Rust types or wire format needed |
| R49 (failure/shutdown/schema/sequence tested) | M1 + M2 + M3 union | Schema+sequence in M1; emission semantics in M2; failure+shutdown in M3 |
| R50 (TUI unchanged) | M1 | Negative process test |

## Deferred / known issues

- **Emission rate bounding / cross-turn debounce:** not designed for v1. Promotion trigger: a consumer or milestone review reports burst volume as a usability problem.
- **Mock HarnessAdapter:** resolved at M3 task contract. If no clean injection point exists, this is an escalation candidate.
- **`files_touched` in public DTO:** excluded in v1. Promotion trigger: a consumer requests it and justifies the schema-version bump.

## Out of scope

Per R44 and the brief: HTTP/WebSocket/daemon APIs, bidirectional control, general UI framework, schema negotiation/replay/resume/delta (R16). This run does not modify the bridge crate or opencode-client crate except potentially for M3 test infrastructure (see write surface above).

## Role bindings

| Role | Agent type | Lifecycle | Notes |
|---|---|---|---|
| Advisor | ask_opus | Persistent (this instance) | Scoping, review frames, escalation, milestone gates |
| Runner | coder | Per reviewed task | Owns the refine-loop report and the task's commit; does not write the implementation itself |
| Implementer | coder | Fresh per task | Writes the code, spawned as a top-level sibling by the conductor (not as the runner's child — see nesting-depth note in decisions.md) |
| Reviewer | ask_opus | Fresh per task | Never the same instance as that task's implementer; spawned as a top-level sibling by the conductor |
| Bookkeeper | clerk | Persistent (`bookkeeper`) | Communication through conductor only |

## Milestone sequencing

M1 → M2 → M3, strictly sequential, not parallel. M2's event-loop wiring depends on M1's DTO types and `build_snapshot` mapping function; M3's failure/shutdown handling depends on M2's event loop already existing. Do not start M2 or M3 tasks before the prior milestone is gated.

## Review-or-not defaults

Unless overridden at a specific task: M1 and M2 tasks get a code review (HIGH depth, public-contract and highest-risk-seam respectively). M3 tasks get a code review (MEDIUM depth). Mechanical wiring tasks (e.g., CLI flag addition if split from M1) are review-or-not candidates — bring them to the advisor for triage.
