<!-- gates/T05-report.md. Written by the task's implementer; it is the conductor's entire
     gate and must stand alone. -->

# T05 — gate report

**Conformance:** yes — reviewer's explicit verdict: all 7 acceptance criteria satisfied, individually verified against the diff.
**Calibration:** delivery profile version 1 · contract / Review Frame version 1 (confirmed matching at spawn; no mismatch flagged).
**Passes:** 1 — reviewer (`ask_opus`) read the full diff (`crates/dashboard/src/session_state/events.rs`, `session_state/machine.rs` + `machine_tests.rs`, `claude/mapper.rs` + `mapper_tests.rs`, `opencode/mapper.rs` + `mapper_tests.rs`, plus 4 unrelated test files mechanically updated for the new `CanonicalEvent::turn_epoch` field) and found no findings at any severity. No fixes were needed; pass 2 not run (clean pass 1 → done, per refine-loop).
**Residuals:** none.

**Challenges:** none — reviewer did not contest the delivery profile or Review Frame.
**Contested:** none — no disagreement between reviewer and implementer on any disposition.

**Rejected:**
- Scenario: the SSE-lane `turn_epoch` computation in `opencode/mapper.rs::map_sse_kind` includes a `None => 0` fallback arm for `self.fence.sessions.get_mut(native_id)` returning `None`. Reviewer observed this branch is dead code — `accept_sse` (called earlier in `map_sse_fragment`) already guarantees the session exists by the time `map_sse_kind` runs, so `None` is unreachable under current invariants. Correction to reviewer's attribution: this line was introduced by this task (it did not exist before T05 added epoch stamping here), not pre-existing structure. Rejected as a defect: no behavioral impact, the fallback value (0) would be the correct value if the branch ever became reachable, and reviewer explicitly called this an observation rather than a finding. Not fixed, to avoid unreviewed scope beyond what pass 1 found.

## Acceptance criteria (contract, verbatim numbering)

1. Both adapters stamp a locally-incremented epoch onto every event before it reaches shared core; neither reads a wire-provided value — met. Claude: `ClaudeTargetRouter::turn_epochs` (a `HashMap<SessionKey, u64>`), advanced only when the mapped kind is `TurnStarted`. OpenCode: `SessionFence::turn_epoch`, advanced only when the SSE lane maps `session.execution.started`.
2. `SessionStateMachine::apply`/`reduce` rejects an event whose epoch is older than current — met. Check added at the top of `apply`, before `reduce` is ever called; early-returns `Publication::Silent` with `Diagnostic::StaleTurnEpoch`, no field mutated.
3. A falsification test per harness demonstrates a deliberately-injected stale event is rejected — met. Claude: `claude::mapper::tests::stale_turn_epoch_rejected_after_later_turn_started`. OpenCode: `opencode::mapper::tests::stale_permission_event_rejected_after_later_turn_started`, specifically exercising the permission lane (not the already-seq-gated SSE lane) — both hold a mapped-but-unapplied event aside from turn 1, drive a real turn 2 forward, then apply/publish the held-back event and assert rejection.
4. A shared-core test demonstrates the same rejection directly at the `apply`/`reduce` boundary with hand-built events — met: `session_state::machine::tests::stale_turn_epoch_is_rejected_at_ingress`, plus a same-epoch assertion proving no false positives.
5. Both mappers' CONTRACT/KNOWN LIMITATIONS blocks describe the landed mechanism, not the prior deferred-gap language — met. `claude/mapper.rs`'s KNOWN LIMITATIONS and `opencode/mapper.rs`'s GUARANTEES block both rewritten to name the epoch mechanism and its scope.
6. `make build && make test && make clippy && make fmt` all clean — clean except two pre-existing failures in `crates/dashboard/tests/json_stream_state_change.rs` (`a_real_claude_session_start_drives_sequence_2_with_the_new_session_visible`, `idling_through_a_wake_interval_with_no_change_emits_no_second_line`), confirmed via `git stash` to fail identically at this branch's tip before any T05 change — unrelated to this task, not introduced by it.
7. No line of the reconcile sweep or either heartbeat loop changed — met; diff touches only the files listed above.

## Verification evidence

- `cargo build --workspace`: clean.
- `cargo clippy --all-targets -- -D warnings`: clean.
- `cargo fmt --check`: clean.
- `cargo test --all --no-fail-fast`: all pass except the two pre-existing `json_stream_state_change` failures noted above (769/769 dashboard lib tests pass, including the 3 new falsification tests; all other test binaries across all 3 crates pass).

## Scope note (for the caller, not a finding)

The OpenCode permission lane cannot anchor a `permission.asked`/`permission.replied` event to its originating turn beyond "whatever `SessionFence::turn_epoch` is when the mapper processes it" — the module deliberately does not correlate a permission gate to its tool via `source.id` (a pre-existing, documented collision bug in `permission_correlation`). This means the epoch mechanism catches a stale permission event whose *delivery to the shared registry* lags a later-processed SSE turn boundary (the scenario the falsification test exercises, and the one T02's evidence names), but not a `permission.asked` itself arriving at the mapper late, after a new turn's SSE start was already processed — there is no earlier epoch to recover in that case. Reviewer agreed this is out of scope for T05 (contract requires rejecting an event whose already-stamped epoch is stale, not building a new correlation seam) and disposed it Reject, not a deferred item, since no bounded scenario/trigger applies beyond the pre-existing, already-documented correlation limitation.
