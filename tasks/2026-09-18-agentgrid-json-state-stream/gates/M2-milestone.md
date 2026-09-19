# M2 — Emission semantics — milestone outcome

**Verdict:** signed off by the advisor 2026-09-19, against delivery-profile.md v1.1. The advisor independently re-verified test-name coverage against T04/T05 contracts, confirmed the M2 process-level test is real (not the contract's escape hatch), and ran build/clippy/fmt itself. It also caught a real defect outside M2's own contract scope: `cargo test --all` is flaky (reproduced 1-of-3) because the ad hoc quota fix's new `quota::disable_tests` mutate the process-global `DASHBOARD_DISABLE_QUOTA` env var with no synchronization under parallel test execution — a genuine race, not environmental noise. Does not touch any file T03/T04/T05 own, so it doesn't block this sign-off; tracked for a follow-up fix (see below).

**Run branch:** `feat/agentgrid-json-state-stream`
**Gated tasks and commits:** T03 `b5e7431` (PASS, 1 pass), T04 `a56ea50` (PASS, 1 pass), T05 `7ad4414` (PASS, 1 pass)

**Fit review:** a fresh reviewer with no prior context on T03/T04/T05 (`M2-milestone-reviewer`) traced both integration seams directly against the code, not the task reports.

1. **Seam 1 (T03 → T04):** clean. `change_detect::should_emit` takes T03's `SnapshotCore` directly; the comparison rule is `prev != next` on T03's derived `PartialEq` — no field-level reinterpretation, no adapter layer to drift.
2. **Seam 2 (T05 → T04):** clean. `sink.rs::build_turn` delegates the emit decision entirely to `change_detect::should_emit`, never comparing cores itself. `previous` is reassigned only inside the emit branch — tracks the last *emitted* core, matching `change_detect`'s EXPECTS.
3. **No duplicated responsibility** — the change-detection decision lives exclusively in `change_detect::should_emit`; `comparable.rs` defines what's comparable but never decides whether to emit.
4. **R32-R39 collectively covered** — each requirement traced to specific code (`should_emit(None, _)` for R32, structural `PartialEq` for R33/R37/R39, `WAKE_INTERVAL` for R34/R36, `WindowDto` field for R35, one-batch `drain` for R38) and a corresponding test.
5. **Stale `#[allow(dead_code)]` in `change_detect.rs`** (flagged independently by T04's report and T05's implementer) confirmed cosmetic — both annotated items are consumed by `sink.rs`; no behavior or compilation outcome changes if removed.

**Non-blocking observation (new, deferred below):** every emitting turn in `sink.rs::build_turn` runs the classification/layout pipeline twice — once via `comparable::build_snapshot_core` for the comparison, once inside `dto::build_snapshot` for the wire record. Not a correctness bug (identical inputs, identical results) and not a decomposition failure (fixing it means changing `dto::build_snapshot`'s signature, which is T03's file and outside T05's boundary). Negligible cost at M2's scale.

**Build and test verification:** `cargo build --workspace` clean, no warnings. `cargo test --all --package dashboard` — 749 passed, 0 failed. Full workspace (all crates) — 891 passed, 0 failed.

**Deferred items retained, not promoted:** T01's DefaultHasher stability (LOW, no new evidence). T05's stale `#[allow(dead_code)]` comments in `change_detect.rs` (cosmetic, out of any task's boundary until that file is next opened for another reason).

**Deferred item resolved outside this run's task process:** T02's quota-poller Keychain hang on the TUI path — the user hit this directly while testing and asked for a fix mid-session; addressed with a new `DASHBOARD_DISABLE_QUOTA` env var (`crates/dashboard/src/quota/mod.rs`) plus updates to the `json_stream_cli.rs` TUI-path test and the (out-of-run) `dev/e2e/historical_session.py` script that were also hitting it. Not part of any sealed contract in this run — done ad hoc at the user's request, still uncommitted as of this milestone.

**Challenges/contests:** none, at task level or milestone level.
