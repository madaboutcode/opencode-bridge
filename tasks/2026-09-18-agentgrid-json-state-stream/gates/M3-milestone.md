# M3 — Lifecycle and failure contract — milestone outcome

**Verdict:** signed off by the advisor 2026-09-19, against delivery-profile.md
v1.1. The advisor traced every M3 gate-evidence requirement (R8-R12, R45,
R49, the R13 envelope on both new record types) to the fit reviewer's direct
code tracing rather than the gate reports alone, confirmed the T06/T07
decomposition has no functional coupling, confirmed the delivery profile's
flagged failure-injection known gap was closed cleanly (stayed inside
`crates/dashboard/`, never touched `opencode-client`), and confirmed no
deferred item met its promotion trigger. This is the run's last milestone —
sign-off closes the run.

**Run branch:** `feat/agentgrid-json-state-stream`
**Gated tasks and commits:** T06 `72c89c1` (PASS, 1 pass), T07 `e03d13b` (PASS, 1 pass)

**Fit review:** a fresh reviewer with no prior context on T06/T07
(`M3-milestone-reviewer`) traced the integration seam directly against
`sink.rs`, `dto.rs`, and `main.rs`, not the task reports.

1. **Decomposition (T06 then T07) holds.** Different concerns (failure
   detection vs. graceful signal handling), no functional dependency — the
   T06-before-T07 ordering was scheduling-only (both add a struct to
   `dto.rs`).
2. **No duplicated responsibility that could diverge.** Four
   serialize+newline+flush helpers exist (`write_line`, `write_error_line`,
   `write_shutdown_line` in `sink.rs`; `write_startup_error_and_exit` in
   `main.rs`) — deliberate per-task duplication to avoid touching a
   protected function, not drift risk (3-line bodies, no logic to diverge).
   Signal handling shows no divergent idiom: `sigint` and `sigterm` are set
   up identically and both call the same `emit_shutdown_and_exit`.
3. **The pieces connect — verified directly in code, not from gate
   reports.** `sink.rs`'s loop has three mutually exclusive, correctly
   ordered exits: continue (a snapshot may be written first, R32-R39
   unaffected), R9's error exit (synchronous check, no signal can interrupt
   it, preempts `select!`), and R11's shutdown exit (`select!` picks one
   signal, calls `emit_shutdown_and_exit` once, the other signal's pinned
   future is simply dropped — no dual-record risk). A legitimate final
   snapshot is never dropped in favor of an error record on the same turn
   (sequence continues correctly across both).
4. **R8-R12 and R49 traced to code, not assumed:** R8 → `main.rs`'s
   startup-failure branch; R9 → `sink.rs`'s channel-disconnect check; R10 →
   structural separation of the R9 check (reads only the event channel)
   from health derivation (separate channel); R11 → both signals' shared
   `emit_shutdown_and_exit`; R12 → SIGKILL test documents absence, asserts
   nothing; R49 → process tests exist for all of the above plus schema/
   sequence unit tests. No gap.
5. **BrokenPipe fix (T07, in-scope) confirmed correctly scoped** — swallows
   only `BrokenPipe` on the post-signal stdout write, propagates every
   other IO error, cited to R11's actual contract (exit 0 on the signal,
   not guaranteed delivery to an already-hung-up reader). Fixed a real
   latent bug the T07 work itself exposed in T02's pre-existing SIGINT
   test.

**Build and test verification:** `cargo build --workspace`,
`cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` clean
(re-run independently by T06-runner and T07-runner, not just self-reported
by implementers). `cargo test --all` green at both gates (T06: 755 passed;
T07: full suite green plus the previously-broken T02 SIGINT test passing
again post-fix). Stress-run gate prerequisite from the T05 escalation
close-out — 20/20 consecutive clean runs, 0 leaked processes — independently
reproduced by T07-runner for both the SIGINT-with-shutdown-record test and
the new SIGTERM test, not taken on the implementer's word alone.

**Deferred items retained, not promoted:** T01's DefaultHasher stability;
T05's stale `#[allow(dead_code)]` comments in `change_detect.rs`; T06's
`channel_should_be_treated_as_disconnected` race window (LOW, self-healing,
reviewer explicitly did not request a fix); M2-milestone-reviewer's
double-classification-pass observation. M3-milestone-reviewer independently
re-checked all deferred items against M3's changes and confirmed no
promotion trigger was met by anything built in M3.

**Challenges/contests:** none, at task level or milestone level.

**This is M3 — the run's last milestone.** No further milestones remain if
this is signed off.
