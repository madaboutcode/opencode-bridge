# T05 — Wire the change-detection engine into the event loop

**Contract version** — 1

**Context** — goal: replace T02's single-shot "emit once, then wait for
SIGINT" loop in `sink.rs` with the real M2 loop — wake on T04's cadence,
drain channel events (reusing the existing `drain` helper), rebuild the
snapshot, ask T04's engine whether to emit, emit and increment sequence
only on "yes" · who uses it: any real `agentgrid --json` invocation once
this lands; this task's own process-level test now · scale: one long-lived
process per invocation · criticality: this is M2's actual end-to-end proof
that the change-detection design (T03 + T04) holds when driven by a real
event loop, not just hand-built fixtures.

**Delivery profile** — `../delivery-profile.md` version 1.1 · task override: none

**Boundaries** — owns: `crates/dashboard/src/json_stream/sink.rs`
(rewrite `run`'s body from T02's one-shot version into the real loop;
`build_first_snapshot`, `write_line`, and `drain` may be reused/adapted),
and either extends `crates/dashboard/tests/json_stream_cli.rs` or adds a
new test file under `crates/dashboard/tests/` for M2's required
process-level test (your call). Must not touch: `json_stream/dto.rs`
(T03's), `json_stream/change_detect.rs` (T04's — call its public function,
never reimplement or inline its comparison logic here), `main.rs` (no CLI
surface change is needed for M2 — `--json` already routes to
`json_stream::run`), `shell/*`, `mosaic/*`, `health.rs`, `snapshot.rs`.

**Conventions** — Build: `cargo build --workspace`. Test: `cargo test
--all`. Lint: `cargo clippy --all-targets -- -D warnings`. Format: `cargo
fmt --check`. Same `CONTRACT`/`GUARANTEES`/`EXPECTS` doc-block convention
as prior tasks.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Acceptance — done when**
- `run` emits the first snapshot after initial classification (R32, same
  as T02 already does), then loops: on each wake (T04's cadence) or
  whenever new events arrive on the channel — whichever the implementation
  chooses, as long as a window-boundary crossing is caught within roughly
  T04's cadence even with zero new `SessionEvent`s (R34/R35) — drains
  whatever's on the channel in one batch (reusing `drain`, satisfying
  R38's "multiple changes in one turn coalesce into one snapshot" for
  free, since one drain-batch produces exactly one recomputed state), asks
  T04's engine whether the new state differs from the last emitted one,
  and if so, emits it with `sequence` incremented by exactly one and
  writes+flushes a new line (R4). If not, emits nothing and does not touch
  `sequence`.
- `sequence` starts at `1` for the first snapshot (unchanged from T02) and
  is monotonically increasing — never skips, never repeats, never
  decreases.
- SIGINT still exits 0 (R11's minimal-gap behavior from T02 is unchanged
  here — no shutdown record yet, still a later milestone's job).
- Stdout discipline is unchanged from T02: exactly the emitted JSON lines,
  nothing else, each flushed immediately.
- Process-level test (required by the delivery profile for M2's gate):
  spawn the real built `agentgrid --json` binary, drive at least one real
  state change (however this test can practically trigger one — e.g. a
  controllable fixture session source if one is available to you by this
  point, or the simplest real trigger this crate's existing test
  infrastructure allows) and assert a second snapshot line appears with
  `sequence=2` and content reflecting the change; separately assert that
  letting the process idle for a wake interval with no state change
  produces no second line. If no clean way exists to trigger a real state
  change from outside the process for this test, say so in the gate report
  as a finding rather than silently weakening the test's assertions.
- `cargo build --workspace`, `cargo test --all`, `cargo clippy
  --all-targets -- -D warnings`, `cargo fmt --check` all pass.
- No other file changed except the ones named in Boundaries.

**Gate** — report-only (refine-loop)

**Dependencies** — T04

## Review Frame

**As of** — contract version 1

**Context** — Replaces T02's one-shot loop with the real wake/drain/
compare/emit cycle. Profile v1.1 requires a process-level test for M2's
gate. Change-detection risk (HIGH, via T04) and reuse fidelity (LOW)
converge at this wiring boundary.

**Expectations** — Loop drains channel in one batch (R38 coalescing),
delegates comparison to T04's engine, emits only on "yes." Sequence is
monotonic — starts at 1, increments exactly on emit, never skips or
repeats. Process-level test: state change produces a second snapshot,
idle wake does not. Findings reported if the positive case is
unachievable.

**Depth** — MEDIUM. The logic risk lives in T04; this task proves the
wiring holds under real event-loop conditions.
