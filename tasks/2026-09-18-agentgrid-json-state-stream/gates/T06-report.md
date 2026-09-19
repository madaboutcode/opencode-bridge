<!-- gates/T06-report.md. Written by the task's runner; it is the conductor's entire
     gate and must stand alone. -->

# T06 — gate report

**Conformance:** YES — reviewer's explicit verdict, criterion-by-criterion against the contract's Acceptance section (ErrorRecord/R13 envelope, R8, R9, R9/R10 boundary, injection mechanism, stdout discipline/R45, process-level tests, build/test/clippy/fmt, no file outside Boundaries).
**Calibration:** delivery profile version 1.1 · contract version 1 / Review Frame "as of contract version 1" (depth MEDIUM).
**Passes:** 1 — reviewer found one LOW-severity item (race window in `sink.rs`'s `channel_should_be_treated_as_disconnected`: an event arriving between `drain()` completing and the follow-up `try_recv()` check is silently consumed and discarded) and explicitly did not request a fix ("flagging for awareness"). No item was above the MEDIUM depth line. No pass 2 run — nothing to verify a fix against.

**Residuals:** none.

**Challenges:** none — reviewer did not contest the delivery profile or the contract's Review Frame.
**Contested:** none — reviewer and implementer's stated dispositions agreed on both judgment calls the Review Frame flagged (R9/R10 boundary, R10 test substitution); no disagreement to preserve.

**Deferred:** one line, appended to `deferred.md` — the `channel_should_be_treated_as_disconnected` race window (see deferred.md for full scenario/consequence/deferral-assumption/promotion-trigger). Source: T06 (found by reviewer, not requested as a fix).

## Review Frame questions — answered

- **R9 condition:** adapter event channel (`rx: UnboundedReceiver<SessionEvent>`) fully disconnected (every sender dropped), checked via a follow-up `rx.try_recv()` in `run()` after `build_turn` returns. Reviewer confirms this is a real, reachable production scenario (adapter task panics without the process dying) satisfying the "unrecoverable" requirement, not an artificial condition manufactured for testability.
- **R9/R10 boundary:** drawn correctly per reviewer — enforced structurally, not by runtime discipline. The R9 check reads only `rx` (`UnboundedReceiver<SessionEvent>`); harness health flows through the separate `health_rx` (`watch::Receiver<RawHealthObs>`). No harness degradation can reach the disconnect check; degradation only ever reaches `HealthDto` on the next snapshot.
- **Injection point:** clean and bounded per reviewer. Lives entirely in `sink.rs` (`DASHBOARD_JSON_INJECT_FAILURE=channel-closed`, OR'd into the real disconnect check), pure predicate split out to avoid env-var mutation races under `cargo test` parallelism. `opencode-client/` untouched — R8's test reuses that crate's pre-existing `OPENCODE2_BIN` override rather than adding a new injection point there.
- **R10 test substitution:** reviewer accepts the in-process approach (two unit tests: one exercising `build_turn` with degraded health via `sink.rs`'s real `health_channel()`, one exercising `build_snapshot` directly in `json_stream_failure.rs`) as adequate — no third subprocess test was written. Reviewer's rationale: the boundary is structural (separate channels), so a live-process reproduction adds no evidence a unit test doesn't already give. Contract's escape hatch applies cleanly.

## Verification evidence

Implementer-reported (reviewer did not independently re-run; re-run is the runner's responsibility — see below):
- `cargo build --workspace` — clean.
- `cargo test --all` — 755 passed, 0 failed, including the 3 new `json_stream_failure.rs` process tests (R8, R9, R10) and 26 `json_stream` unit tests (dto + sink, including the new `ErrorRecord`/injection/disconnect tests).
- `cargo clippy --all-targets -- -D warnings` — clean.
- `cargo fmt --check` — clean (after one `cargo fmt` pass to settle 4 formatting diffs, reverified clean).

Runner (T06-runner) independently confirmed file-level scope via `git diff --stat` before sending to review: only `crates/dashboard/src/json_stream/dto.rs` (+64), `crates/dashboard/src/json_stream/sink.rs` (+197/-4), `crates/dashboard/src/main.rs` (+34), `crates/dashboard/CLAUDE.md` (+2), and new `crates/dashboard/tests/json_stream_failure.rs` changed under this task. `crates/dashboard/src/quota/mod.rs`, `crates/dashboard/tests/json_stream_cli.rs`, and `crates/opencode-client/examples/raw_event_tap.rs` were already dirty/untracked at conversation start (pre-existing, unrelated work — matches the existing deferred.md entry for this coexistence) and were not further modified by T06.

## Findings not requiring action

- `write_error_line` (`sink.rs`) deliberately duplicates `write_line`'s serialize+newline+flush body rather than generalizing `write_line`'s signature, to avoid touching a function the contract protects. Reviewer: acceptable at this scale.
- `write_startup_error_and_exit` (`main.rs`) is a third instance of the same 3-line pattern, inlined because `main.rs` runs before the sink's stdout handle exists; stderr fallback on write failure is correct.
- Sequence numbering verified correct: hardcoded 1 for R8 (no prior stdout output), `sequence + 1` for R9 (after the last emitted snapshot).
- R9 check placement (after emit, before the `sigint`/sleep `select!`) ensures a legitimate final snapshot is never dropped in favor of the error record on the same turn — both are emitted if both conditions hold.
