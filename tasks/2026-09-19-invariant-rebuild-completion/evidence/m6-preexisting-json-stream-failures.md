---
# M6 prerequisite — the two "pre-existing" `json_stream_state_change.rs` failures (diagnosed 2026-09-21)

**What the run's handoff carried:** two pre-existing failures in `crates/dashboard/tests/json_stream_state_change.rs`, found at the Milestone 0 → `main` merge and reported (via `git stash`) to predate this run. Milestone 6 sign-off requires them adjudicated.

**Finding — no current reproduction.** At HEAD `14163ee` (T18's `4976731` plus the record commit) the exact targeted run passes both tests: `cargo test -p dashboard --test json_stream_state_change -- --nocapture` → **2 passed, 0 failed** (`a_real_claude_session_start_drives_sequence_2_with_the_new_session_visible`, `idling_through_a_wake_interval_with_no_change_emits_no_second_line`). The working tree contained no stash.

**Historical cause, from repository evidence:** the archived failure was `agentgrid --json did not exit within 10s of SIGINT`, with a leaked child — the pre-fix sink loop recreated `ctrl_c()` inside `tokio::select!`, so a SIGINT landing between iterations was missed and shutdown never resolved. The current sink pins the handler once (`crates/dashboard/src/json_stream/sink.rs:103-116`) and selects `&mut sigint` at `:166-170`. The positive-case test shares the same `sigint_and_wait_exit_zero` shutdown helper (`tests/json_stream_state_change.rs:181-207`), so it was exposed to the same intermittent race; no separately archived positive-case failure output was found, so that half is inference from a shared helper, not from a recorded failure.

**Overlap verdict:** none with T14, T17 or T18. `git log --oneline c5e5a74..HEAD -- crates/dashboard/tests/json_stream_state_change.rs` returns nothing; T18 changed freshness/mappers/session-event semantics, not this process-level path; T14's sweep/divergence deletion and T17's lease/heartbeat deletion do not own the JSON sink, Claude listener, hook ingress or shutdown handling (T14 may only affect startup health settling). Repair ownership, if a repro ever returns, is the JSON `--json` shutdown path (T05/T07 lineage), not any task in this run.

**Consequence for Milestone 6:** the obligation is discharged as *not currently failing*; the residual risk is an intermittent SIGINT-timing flake in the `--json` shutdown path, recorded here but not promoted to `deferred.md` because the failure is unreproducible at HEAD and no consumer has hit it since.
---
