# T07 — Shutdown record + SIGTERM handling

**Contract version** — 1

**Context** — goal: give `agentgrid --json` a structured `shutdown` record
on graceful termination (R11) and extend signal handling from SIGINT-only
to SIGINT+SIGTERM · who uses it: any consumer that wants to distinguish a
graceful stop from a silently closed stream · scale: one record per process
lifetime, emitted at most once · criticality: this task edits the exact
signal-handling loop the T05 escalation (decisions.md, 2026-09-19) just
fixed for a real, reproducible SIGINT-hang defect — any new signal-future
handling here must follow that fix's pattern, not reintroduce its failure
mode.

**Delivery profile** — `../delivery-profile.md` version 1.1 · task override:
none

**Boundaries** — owns: `crates/dashboard/src/json_stream/dto.rs` (add a new
`ShutdownRecord` struct, additive only — do not modify `ErrorRecord` or any
other existing struct), `crates/dashboard/src/json_stream/sink.rs` (extend
`run`'s signal handling to also catch SIGTERM alongside the existing
pinned-future SIGINT handling, and emit a `ShutdownRecord` before returning
on either signal), and either extends
`crates/dashboard/tests/json_stream_state_change.rs` or adds a new
`crates/dashboard/tests/json_stream_shutdown.rs` (implementer's call) for
the SIGINT/SIGTERM/SIGKILL tests below.

Must not touch: T06's `ErrorRecord` type or `main.rs`'s startup/runtime
error-record wiring, `json_stream/change_detect.rs`,
`json_stream/comparable.rs`, `mosaic/*`, `shell/*`, `health.rs`,
`snapshot.rs`.

**Conventions** — Build: `cargo build --workspace`. Test: `cargo test
--all`. Lint: `cargo clippy --all-targets -- -D warnings`. Format: `cargo
fmt --check`. Signal-future handling: hold one long-lived, pinned future per
signal across all loop iterations and select on `&mut` — never reconstruct
a signal future inside `select!` on each iteration (the exact defect fixed
in `sink.rs`'s existing `sigint` handling; see `decisions.md`'s
2026-09-19 escalation-T05 entry for the failure mode this avoids).

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Acceptance — done when**
- A new `ShutdownRecord` DTO exists conforming to the R13 envelope
  (`schema_version`, `type: "shutdown"`, `sequence`, `emitted_at`,
  `agentgrid_version`).
- R11: both SIGINT and SIGTERM each produce exactly one `ShutdownRecord`,
  written and flushed to stdout, before the process exits 0. `sequence`
  continues correctly from wherever the stream's counter was (no reset, no
  skip).
- R12: a SIGKILL test exists and documents that no shutdown record is
  guaranteed on abrupt termination — it must not assert the record's
  presence or absence, only that this case is exercised and understood.
- Stdout discipline holds under both signal paths: the shutdown record is
  the only content written after the signal (R45).
- The existing T05 process-level tests (idle-case and positive-case state
  emission) still pass with their original state-change assertions
  unmodified — this task adds the shutdown-record assertion and the
  SIGTERM path, it does not change R32-R39 emission behavior.
- The SIGINT-with-shutdown-record test and the new SIGTERM test each run 20
  consecutive times clean (0 failures, 0 leaked processes) before the gate
  report is written — the advisor's standing instruction from the T05
  escalation close-out (decisions.md, 2026-09-19). A lower count actually
  achieved is a finding in the gate report, not a silently accepted
  substitute.
- `cargo build --workspace`, `cargo test --all`, `cargo clippy
  --all-targets -- -D warnings`, `cargo fmt --check` all pass.
- No file changed except the ones named in Boundaries.

**Gate** — report-only (refine-loop)

**Dependencies** — T06 (sequencing only — both tasks add a new struct to
`dto.rs`, so T07 starts after T06's commit lands to avoid a concurrent edit
to the same file; there is no functional dependency between error records
and shutdown records).

## Review Frame

**As of** — contract version 1

**Context** — Extends the exact signal-handling loop the T05 escalation
just fixed for a real SIGINT-hang defect (decisions.md, 2026-09-19). Adds
SIGTERM and a shutdown record on top of that fix.

**Expectations** — Shutdown record conforms to the R13 envelope, emitted
exactly once per signal, stdout carries nothing else after it (R45). New
signal-future code follows the pinned-future-held-across-the-loop pattern —
no fresh-per-iteration reconstruction, the exact defect just fixed.
SIGINT/SIGTERM tests each verified 20 consecutive clean runs before gate.

**Depth** — MEDIUM. Signal handling is now a proven pattern in this file;
focus review on whether the SIGTERM addition actually reuses that pattern
(not a second, differently-shaped signal future) and on the stress-run
evidence count.
