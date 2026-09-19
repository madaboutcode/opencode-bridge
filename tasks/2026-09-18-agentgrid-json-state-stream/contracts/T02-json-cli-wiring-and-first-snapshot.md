# T02 — `--json` CLI wiring, one-shot emission, and process-level proof

**Contract version** — 2 (v1 -> v2: Boundaries widened to include
`crates/dashboard/Cargo.toml`, one-line change only — enable tokio's
`"signal"` feature, already a workspace dependency, no new crate, no
version bump. The SIGINT acceptance criterion below requires
`tokio::signal::ctrl_c()`, which doesn't compile without it; no existing
codebase idiom avoids this (the TUI's own Ctrl-C handling goes through
ratatui raw-mode key events, not `tokio::signal`, and there's no prior
`tokio::signal` use anywhere in this workspace). Authorized by the
conductor 2026-09-18 — see `decisions.md`. Resolver 2 scopes feature
unification per build unit, so this does not add the feature to
`opencode-bridge`'s or `opencode-client`'s own tokio declarations.)

**Context** — goal: wire `agentgrid --json` end to end — a new CLI flag
routes to a new `json_stream::run()` entry point that reuses T01's DTO
mapping against the real discovered sessions, emits exactly one snapshot
record to stdout after initial classification, and exits 0 on SIGINT
without yet emitting a shutdown record (a later milestone's job) · who
uses it: this task's own process-level acceptance test now; any real
`agentgrid --json` invocation once later milestones complete the contract ·
scale: one long-lived process per invocation · criticality: this is the
milestone's actual end-to-end proof that reuse (not reimplementation) holds
against the real adapters — the delivery profile's "reuse fidelity" risk
axis, foundational despite its LOW severity rating.

**Delivery profile** — `../delivery-profile.md` version 1.1 · task override: none

**Boundaries** — owns: `crates/dashboard/src/main.rs` (one new hand-rolled
`--json` flag check, matching the existing `--icons=`/`claude-hook` style —
see `resolve_icon_mode`/`is_claude_hook_command` for precedent — routing to
`json_stream::run(...)` instead of `dashboard::shell::run(...)` when
present), `crates/dashboard/src/json_stream/sink.rs` (new — owns stdout,
wraps T01's DTO body in the record envelope, writes and flushes one line,
minimal SIGINT handler that exits 0), extending (not redefining)
`crates/dashboard/src/json_stream/mod.rs` with `pub mod sink;` and a
`pub fn run(...)` re-export, one new Cargo integration test file under
`crates/dashboard/tests/` (name is this task's call — follow the
`claude_ingress.rs`/`claude_adapter.rs`/`claude_runtime.rs` pattern: spawn
the real built binary, don't screen-scrape a PTY — that's a different,
unrelated in-flight task's approach), and (as of v2) exactly one line in
`crates/dashboard/Cargo.toml`: adding `"signal"` to the existing `tokio`
dependency's `features` list — no other Cargo.toml edit, no new
dependency, no version change. Must not touch: `json_stream/dto.rs`
(T01's — import and call its mapping function, never redefine a DTO type;
if you find a field bug, flag it in the gate report rather than silently
patching T01's file), `shell/*`, `mosaic/*`, `health.rs`, `snapshot.rs`.

**Conventions** — Build: `cargo build --workspace` (`make build`). Test:
`cargo test --all` (`make test`). Lint: `cargo clippy --all-targets -- -D
warnings` (`make clippy`). Format: `cargo fmt --check`. Same
`CONTRACT`/`GUARANTEES`/`EXPECTS` doc-block convention as T01 applies to
`sink.rs`.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Acceptance — done when**
- `agentgrid --json` routes to `json_stream::run(...)` instead of entering
  the TUI. Without the flag, behavior is byte-for-byte unchanged (R50).
- After the same opencode2 pairing/adapter setup `main.rs` already performs
  for the TUI path — no shortcut, no separate discovery mechanism —
  `json_stream::run` drains whatever `SessionEvent`s have arrived, builds
  one DTO tree via T01's mapping function, and writes exactly one JSON line
  to stdout: `schema_version=1`, `type="snapshot"`, `sequence=1`,
  `emitted_at` present, `agentgrid_version` present (R7, R13, R32),
  flushed immediately (R4). A zero-session snapshot is a valid, complete
  result (R7).
- Stdout carries only that one JSON line — no logs, no partial writes
  (R2, R45). All diagnostics go to stderr (R3).
- On SIGINT, the process exits with code 0. No shutdown record is emitted
  yet — this is a deliberate, profile-approved gap, not an oversight; do
  not add shutdown-record logic in this task.
- Integration test: spawn the real built `agentgrid --json` binary as a
  subprocess, parse the first stdout line as JSON, assert the envelope
  fields and the top-level `inventory`/`layout`/`health` keys are present,
  send SIGINT, assert exit code 0.
- `cargo build --workspace`, `cargo test --all`, `cargo clippy --all-targets
  -- -D warnings`, `cargo fmt --check` all pass.
- No other file changed except the ones named in Boundaries.

**Gate** — report-only (refine-loop). This is more than mechanical CLI-flag
addition — it's the event-loop skeleton and the real-adapter proof the
milestone's gate evidence depends on, and it carries the "reuse fidelity"
correctness risk the delivery profile flags. Set by the conductor per
team-lead's "decide gate mode at decomposition, don't defer it"; flagging
for the advisor in case it triages differently, since the profile
specifically invited that for a split-out wiring task.

**Dependencies** — T01

## Review Frame

**As of** — contract version 1

**Context** — CLI wiring plus one-shot emission plus the process-level proof
that reuse holds against real adapters. Risk axis 5 (reuse fidelity) rated
LOW but foundational in profile v1.1.

**Expectations** — Confirm `--json` routes to `json_stream::run` through the
same pairing/adapter setup as the TUI — no second discovery path. Stdout
carries exactly one flushed JSON line; all diagnostics to stderr.
Integration test spawns the real built binary, parses the first line,
asserts envelope and top-level structure, sends SIGINT, asserts exit 0. No
modification to T01's `dto.rs`.

**Depth** — MEDIUM. R45 (no non-JSON on stdout) and R50 (TUI unchanged
without flag) are the primary acceptance vectors. R49 coverage (schema
version, sequence) begins here.
