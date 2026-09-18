//! `agentgrid --json` — the versioned public NDJSON state stream
//! (`tasks/2026-09-18-agentgrid-json-state-stream.requirements.md` R6).
//! [`dto`] owns the public wire types and the pure mapping function that
//! builds them from the crate's existing classified state (T01); [`sink`]
//! owns stdout and the M1 one-shot event-loop skeleton that calls it from
//! real `SessionEvent`s (T02, `tasks/2026-09-18-agentgrid-json-state-
//! stream/contracts/T02-json-cli-wiring-and-first-snapshot.md`). Repeated
//! emission on semantic state change (M2) and the error/shutdown record
//! lifecycle (M3) are later milestones' jobs.
//!
//! CONTRACT: json_stream (requirements R2-R4, R6, R7, R13-R15, R17-R31,
//! R40, R45, R50)
//!
//! GUARANTEES:
//!   - Every public type in [`dto`] derives `Serialize` only, never
//!     `Deserialize` (R14 — "consumers must ignore unknown fields" is a
//!     consumer-side contract this crate does not implement).
//!   - The DTO types structurally exclude every R31-forbidden category:
//!     prompts, transcript bodies, tool payloads, raw upstream events,
//!     token/quota details, absolute project paths, geometry, coordinates,
//!     colors, and internal lease fields never appear as a field on any
//!     type in [`dto`].
//!   - [`dto::build_snapshot`] never reimplements classification or layout
//!     ordering (R41): it calls `crate::shell::reclassify::reclassify`,
//!     `crate::mosaic::view::build_projects`,
//!     `crate::mosaic::compute_header_counts` (made `pub(crate)` for this —
//!     see that function's own doc comment; a one-line visibility change,
//!     no logic touched), and `crate::health::HealthSnapshot::derive` (the
//!     last already computed by the caller, only mapped here) for every
//!     judgment those functions already make. `layout.counts` (R29) is
//!     `compute_header_counts`'s own output, converted field-by-field
//!     (`dto::CountsDto`'s `From<HeaderCounts>` impl) — never re-derived.
//!     `inventory.counts` (R28) is the one aggregate-counting exception:
//!     `compute_header_counts` only ever tallies `ProjectView.sessions`,
//!     never `.subs`, so it structurally cannot count an idle subagent
//!     `build_projects` already dropped from its tree — `dto`'s own
//!     `fold_counts` re-applies the identical three-bucket rule (running /
//!     needs_you / idle-or-stale) to the wider raw-session input that count
//!     needs. This is the one aggregate-counting exception, not a second
//!     attention/layout classifier.
//!   - [`sink::run`] writes exactly one JSON line to stdout, flushed
//!     immediately (R4), and nothing else ever reaches stdout (R2, R45) —
//!     see `sink`'s own CONTRACT block.
//!   - `main.rs`'s `--json` flag routes to [`sink::run`] instead of
//!     `dashboard::shell::run` through the exact same opencode2 pairing
//!     and adapter setup as the TUI path — no separate discovery
//!     mechanism — and TUI behavior without the flag is unchanged (R50).
//!
//! EXPECTS:
//!   - Callers pass `sessions` already drained from `LiveState` (or
//!     equivalent) — not yet reclassified; [`dto::build_snapshot`] runs
//!     `reclassify` itself so every caller gets the same window/liveness
//!     demotion exactly once.
//!   - `naming` has already claimed every session in `sessions`
//!     (`shell::live::LiveState::apply_events`'s claim-batch wiring) — a
//!     session with no claimed nickname degrades to the same truncated-id
//!     fallback the TUI itself falls back to, it does not panic.

pub(crate) mod change_detect;
pub(crate) mod comparable;
pub mod dto;
pub mod sink;

pub use dto::build_snapshot;
pub use sink::run;
