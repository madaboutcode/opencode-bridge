<!-- gates/T07-report.md. Written by the task's runner; it is the conductor's entire
     gate and must stand alone. -->

# T07 — gate report

**Conformance:** yes — reviewer's explicit verdict, walked through every acceptance criterion in contract v1 (ShutdownRecord/R13 envelope, R11 SIGINT+SIGTERM exit-0-with-one-record, R12 SIGKILL negative case, R45 stdout discipline, T05 tests unmodified, stress evidence, file boundary) and marked each Pass.

**Calibration:** delivery profile version 1.1 · contract version 1 / Review Frame "as of" contract version 1 (verified matching before the loop started).

**Passes:** 1 — implementer built `ShutdownRecord`/`build_shutdown` (dto.rs, additive only), a SIGTERM pinned-future signal handler reusing the exact shape of the existing SIGINT pinned future (sink.rs), and a shared `emit_shutdown_and_exit` helper so both signals emit identically. Reviewer found no findings above the depth line — pass 1 clean, no fixes needed, no pass 2.

**Residuals:** none.

**Challenges:** none — no profile or Review Frame challenge raised by the reviewer.

**Contested:** none.

## Evidence inspected by the runner (not just reported)

- **Signal-future pattern.** Read the sink.rs diff directly: SIGTERM registers `tokio::signal::unix::signal(SignalKind::terminate())` once before the loop, pins its one `.recv()` future once via `std::pin::pin!`, and `select!` borrows it as `&mut sigterm` — never reconstructed per iteration. Structurally identical to the existing `sigint` future the T05 escalation fix established (decisions.md, 2026-09-19 entry; escalation-T05.md). Both `select!` arms call one shared `emit_shutdown_and_exit`, so SIGINT and SIGTERM cannot diverge in shape.
- **Stress-run evidence — independently reproduced, not taken on the implementer's word.** This was flagged as a hard gate prerequisite (advisor's standing instruction from the T05 escalation close-out), so I ran it myself rather than accepting the self-report: `sigint_produces_exactly_one_shutdown_record_as_the_last_line_and_exits_zero` 20/20 clean, and `sigterm_produces_exactly_one_shutdown_record_as_the_last_line_and_exits_zero` 20/20 clean, each run single-threaded against the real binary. `pgrep -fl "agentgrid --json"` after each batch showed zero leaked processes both times.
- **Build/test/lint.** `cargo build --workspace`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` all clean, run directly by the runner. Full `cargo test --all` was run by the implementer (reported all-green, 1 pre-existing unrelated ignore) and spot-checked via the isolated `json_stream_shutdown` test file and 40 stress runs above; not independently re-run in full by the runner since no code changed after the implementer's report.
- **File boundary.** `git diff --stat` confirms exactly `dto.rs` and `sink.rs` changed under `src/json_stream/`, plus new `tests/json_stream_shutdown.rs`. `git status` also shows `Makefile`, `crates/dashboard/src/quota/mod.rs`, and `crates/dashboard/tests/json_stream_cli.rs` as modified — these were already dirty in the working tree before this task started (pre-existing, unrelated work; confirmed against the session's initial git-status snapshot) and were not touched further by the T07 implementer except for one line already present before T07 began. None of these three files are staged or committed as part of this gate.
- **BrokenPipe fix (in-scope, implementer-initiated).** Writing the shutdown record after the signal exposed a latent bug: the pre-existing T02 SIGINT test in `json_stream_cli.rs` reads one line then closes its reader, and before T07 nothing was ever written to stdout after a signal, so this pipe state was never exercised. The implementer's fix — `emit_shutdown_and_exit` swallows only `io::ErrorKind::BrokenPipe` on the shutdown-record write, propagating every other error — is confined to `sink.rs` (an owned file), carries a specific FALLBACK-OK citation to R11 ("exits 0 on the signal," not "guarantees delivery to a reader that already hung up"), and was verified by both the implementer and reviewer not to mask any other write-error class. Reviewer confirmed the T02 test passes again post-fix.

## Informational (reviewer, not findings)

- `sink.rs`'s `run` now unconditionally uses `tokio::signal::unix::signal`, making it non-Unix-only at the type level (test file already carries `#![cfg(unix)]`). Consistent with this crate's existing Unix-only signal dependency (`ctrl_c()`); not a T07 concern.
- Simultaneous SIGINT+SIGTERM arrival: `select!` picks one at random, calls `emit_shutdown_and_exit` once, returns — correct, no dual-record risk.

No deferrals were logged — nothing was found real-but-out-of-scale.
