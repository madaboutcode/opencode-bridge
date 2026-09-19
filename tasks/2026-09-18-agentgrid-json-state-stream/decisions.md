# Decisions

## APPROVAL: 2026-09-18 — user approved the delivery profile

The user approved `delivery-profile.md` version 1 as drafted: the 3-milestone scope (M1 correct one-shot snapshot, M2 emission semantics, M3 lifecycle/failure contract), the fixed decisions table (files_touched excluded from v1, structural-PartialEq change detection, json_stream/ module boundary, minimal M1 SIGINT exit, unbounded v1 emission rate), and the known gap (no mock HarnessAdapter / failure-injection point yet, resolved at M3 task contract, flagged as a possible escalation if none is found). This authorizes moving to task-level decomposition against this profile. Reopen if a milestone's gate evidence contradicts a fixed decision above, or if the M3 failure-injection gap cannot be resolved cleanly.

## APPROVAL: 2026-09-18 — advisor scoping sign-off

The advisor granted scoping sign-off: all definition-of-ready items hold (boundaries, out-of-scope, project ground truth, real milestones in PLAN.md, roles bound and shown to the user, git policy set, delivery profile approved, bookkeeper spawned). No write-surface collision identified with the two other concurrent runs in this source tree. Two non-blocking annotations were applied to delivery-profile.md (now v1.1): the role-bindings table now separates runner from implementer correctly, and explicit milestone sequencing (M1 -> M2 -> M3, strictly sequential) was added. Execution may begin.

## 2026-09-19 — escalation-T05: SIGINT hang, correct now

**Considered:** correct now (targeted fix + re-verify) vs. contract-ambiguous vs. decomposition flaw vs. defer with trigger. Full case: `escalation-T05.md`.

**Chosen:** correct now, scope limited to `sink.rs`'s `run` signal-handling loop.

**Why:** T05's own required idle-case process-level test hung ~20% of runs — confirmed as a genuine indefinite hang (orphaned live process, not a slow-timeout) rather than a flaky-test artifact. Root cause: `tokio::signal::ctrl_c()` was reconstructed fresh inside `select!` every loop iteration; the losing `sleep` arm dropped that iteration's future, and a synchronous `build_turn()` call ran before the next one was built, leaving a gap where an arriving SIGINT could be missed. This directly violates R11 (SIGINT exits 0), a criterion both T02 and T05 were gated as meeting — the gate was wrong because the test's timing at gate time happened not to hit the gap. Not a contract ambiguity (the criterion is unqualified and clear); not a decomposition flaw (T03/T04 and the emission-semantics design are unaffected — this is signal-handling wiring inside one function).

**Fix:** hold one long-lived, pinned `ctrl_c()` future across all loop iterations (`std::pin::pin!`, select on `&mut sigint`) instead of reconstructing it inside `select!` each time. Touches only `crates/dashboard/src/json_stream/sink.rs`.

**Verification:** build/clippy/fmt clean. Both required process-level tests (idle-case and positive-case) run 30 consecutive times each post-fix — 0 failures, 0 leaked processes (advisor required ≥20 clean runs each; exceeded on both). Sibling T02 SIGINT test and full workspace suite re-verified clean.

**Limitations:** this authorizes exactly this fix shape (persistent signal future) for `sink.rs`'s `run` loop. It does not authorize touching `dto.rs`, `change_detect.rs`, `comparable.rs`, or any file outside T05's original boundary, and does not reopen T03/T04/M1's gates. M2's own sign-off stands unchanged — R11 was never in M2's gated scope (R32-R39).

**Reversal:** if a future signal-handling path in this codebase (M3's SIGTERM/shutdown-record work) needs a different idiom than "one pinned future held across a loop," treat that as a new decision, not an extension of this one. If the 30/30-clean evidence above is ever contradicted (a hang recurs), treat this fix as unproven, not as a settled precedent.

## 2026-09-18 — T01: mosaic visibility-widening precedent

**Finding:** T01's contract had an internal contradiction — Boundaries said "must not touch mosaic/*" while Acceptance required calling `mosaic::compute_header_counts` (private at the time) to satisfy R41 reuse.

**Chosen:** resolve narrowly with a one-line `fn` -> `pub(crate) fn` visibility change on the exact function needed, no logic touched, rather than reinterpreting the boundary broadly or duplicating the function's logic to avoid touching mosaic/ at all.

**Why:** R41 ("reuse... rather than implementing a second classifier/duplicate logic") outranks a boundary line that was never meant to forbid calling existing pure functions — it was meant to stop json_stream tasks from editing mosaic's rendering/geometry logic. A visibility bump is not a logic change and carries none of R31's geometry/color leakage risk. Duplicating the counting logic instead would have created exactly the drift risk R29 warns against.

**Limitations:** this precedent authorizes narrow, behavior-preserving visibility widening (private -> pub(crate)) on an existing pure function `json_stream` needs to call — it does not authorize editing mosaic's logic, adding new mosaic functions, or widening visibility beyond pub(crate) (i.e., never pub outside the crate) without a fresh decision.

**Reversal:** if a future task needs more than a visibility change (e.g., a mosaic function's behavior itself must change to serve json_stream), stop and bring it to the conductor/advisor rather than applying this precedent by extension.

## 2026-09-18 — T02: Cargo.toml boundary widened for SIGINT support

**Finding:** T02's acceptance requires exiting 0 on SIGINT. The only clean way to do that in this codebase's async setup is `tokio::signal::ctrl_c()`, but `crates/dashboard/Cargo.toml`'s tokio dependency doesn't enable the `"signal"` feature, and Cargo.toml wasn't in T02's v1 owns-list. The runner checked for an existing codebase idiom first (there isn't one — the TUI's Ctrl-C handling goes through ratatui raw-mode key events, not `tokio::signal`, and no `tokio::signal` use exists anywhere in this workspace yet) and escalated rather than deciding unilaterally, since this is a dependency-manifest change, not the T01 visibility-widening precedent.

**Chosen:** authorize a one-line `Cargo.toml` change — add `"signal"` to the existing tokio dependency's feature list. No new crate, no version bump. Contract bumped to v2 with Cargo.toml added to Boundaries.

**Why:** the change is additive to an already-present dependency, directly required by an acceptance criterion the advisor already signed off on at scoping (M1's minimal SIGINT exit). Cargo resolver 2 (this workspace's resolver) scopes feature unification per build unit, so it doesn't leak into `opencode-bridge`'s or `opencode-client`'s own tokio declarations — contained blast radius, satisfying CLAUDE.md's "don't add deps without justification" concern (no dep added, one feature flag enabled, justified by this exact task).

**Limitations:** this authorizes exactly one line — `"signal"` added to dashboard's tokio features. It does not authorize any other Cargo.toml edit, any new dependency, or any version bump without a fresh decision.

**Reversal:** if a future task needs a further Cargo.toml change to satisfy an acceptance criterion, treat it as a new decision, not an extension of this one.

## 2026-09-18 — M1 signed off

The advisor signed off M1 (Correct one-shot snapshot) against delivery-profile.md v1.1: decomposition held at the T01/T02 seam, no unjustified duplication, full R-number coverage traced to code and tests by a fresh fit reviewer, both mid-task Foundation workarounds (mosaic pub(crate) widening, quota-poller gating) confirmed sound in the assembled result. Confirmed post-sign-off: `crates/dashboard/tests/json_stream_cli.rs`'s two tests are plain `#[test]`, not `#[ignore]`d, discovered by `cargo test -p dashboard --test json_stream_cli -- --list`, and run under `cargo test --all` — this pattern is the precedent M2/M3's own process-level tests should follow. Two deferred items retained without promotion (DefaultHasher stability; quota-poller Keychain hang on the TUI path, outside this run's scope).
