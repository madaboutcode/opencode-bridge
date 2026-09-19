# T06 — Failure-injection infrastructure + startup/runtime error records

**Contract version** — 1

**Context** — goal: give `agentgrid --json` a structured `error` record for
the two failure paths the requirements name (fatal startup/pairing failure,
unrecoverable runtime failure), and resolve the delivery profile's flagged
known gap — no mock/injectable failure point exists yet, so R8/R9/R10 are
untestable from outside the process · who uses it: a test/debug consumer of
`--json` that needs to see why the stream ended, and this task's own
process-level tests · scale: one process per invocation, one error record
per fatal event · criticality: a missing or malformed error record leaves a
consumer with only a closed stdout and no reason why — this is the failure
path's entire observability contract (R49).

**Delivery profile** — `../delivery-profile.md` version 1.1 · task override:
none

**Boundaries** — owns: `crates/dashboard/src/json_stream/dto.rs` (add a new
`ErrorRecord` struct, additive only — do not modify any existing struct in
this file), `crates/dashboard/src/main.rs` (the startup/pairing failure
branch around `connect()`'s `Err` arm — gate the new stdout error-record
behavior on `is_json_command()`; the TUI path's existing stderr-only
behavior must not change, R50), `crates/dashboard/src/json_stream/sink.rs`
(add runtime-failure detection inside `run`'s loop — may add code, must not
modify the existing SIGINT signal-handling block, the pinned `sigint`
future, or R32-R39 emission logic already there), and a new test file
`crates/dashboard/tests/json_stream_failure.rs`. A failure-injection
mechanism (see Acceptance) is part of this task's scope, most likely a new
narrowly-scoped env var following the `DASHBOARD_DISABLE_QUOTA` precedent
already in this codebase (`crates/dashboard/src/quota/mod.rs`).

Must not touch: `json_stream/change_detect.rs`, `json_stream/comparable.rs`
(T03/T04 internals), `mosaic/*`, `shell/*`, `health.rs`, `snapshot.rs`, any
existing struct in `dto.rs`, the SIGINT handling code in `sink.rs`.
`crates/opencode-client/` is out of bounds for this task version — if no
clean runtime-failure injection point exists without touching it, stop and
report that as a finding rather than editing that crate (delivery profile
already flags this as a possible escalation candidate).

**Conventions** — Build: `cargo build --workspace`. Test: `cargo test
--all`. Lint: `cargo clippy --all-targets -- -D warnings`. Format: `cargo
fmt --check`. Same `CONTRACT`/`GUARANTEES`/`EXPECTS` doc-block convention as
prior tasks. Env vars in this crate follow the `DASHBOARD_*` prefix
convention (`crates/dashboard/CLAUDE.md`).

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Acceptance — done when**
- A new `ErrorRecord` DTO exists conforming to the R13 envelope
  (`schema_version`, `type: "error"`, `sequence`, `emitted_at`,
  `agentgrid_version`) plus whatever minimal error-description field(s) the
  implementer judges necessary (a message string is sufficient; no
  structured error taxonomy is required by the requirements).
- R8: when `--json` is passed and the startup/pairing step (`connect()` in
  `main.rs`) fails, exactly one `ErrorRecord` is written and flushed to
  stdout before the process exits nonzero. The existing TUI-path behavior
  (stderr message, no stdout write) is unchanged when `--json` is absent
  (R50).
- R9: an unrecoverable runtime failure — the implementer identifies and
  documents the concrete failure condition this task treats as
  "unrecoverable" (e.g., the adapter's event channel closing) — while
  stdout remains writable produces exactly one `ErrorRecord`, then the
  process exits nonzero. State the chosen condition explicitly in the gate
  report; if none exists cleanly, say so as a finding rather than inventing
  an artificial one.
- R10: a harness source degrading (exercised via the injection point) is
  reflected as a health-status change in the next `snapshot` record, never
  as an `error` record. If existing M1/M2 code already satisfies this with
  no production change needed, a test proving it is sufficient — do not
  touch `health.rs` or `shell/*` to "improve" this without a fresh
  decision.
- A failure-injection mechanism exists, is documented (doc comment +
  `crates/dashboard/CLAUDE.md` one-liner, same style as
  `DASHBOARD_DISABLE_QUOTA`), and is narrow: it must not change any
  production code path's behavior when unset.
- Stdout discipline holds under both failure paths: the error record is the
  only content written to stdout, and it is valid JSON (R45).
- Process-level tests for R8 and R9 (using the injection point) and R10
  (health-not-error) exist in `json_stream_failure.rs`.
- `cargo build --workspace`, `cargo test --all`, `cargo clippy
  --all-targets -- -D warnings`, `cargo fmt --check` all pass.
- No file changed except the ones named in Boundaries.

**Gate** — report-only (refine-loop)

**Dependencies** — none (M2 already gated)

## Review Frame

**As of** — contract version 1

**Context** — First M3 task; resolves the delivery profile's flagged
known-gap (no failure-injection point exists yet) while wiring R8/R9's error
record and R10's health-not-error boundary.

**Expectations** — Error record conforms to the R13 envelope. Stdout carries
only the error record on the R8/R9 paths (R45). The R9/R10 boundary
(unrecoverable failure vs. source degradation) is drawn where the
requirements draw it, not wherever is easiest to test. Injection mechanism
is narrow and production-inert when unset.

**Depth** — MEDIUM. Signal/error-record shape is a well-understood pattern;
focus review on the R9/R10 boundary judgment and on whether the injection
point is a clean, bounded fixture or a scope creep into
`crates/opencode-client/` that should have been escalated instead.
