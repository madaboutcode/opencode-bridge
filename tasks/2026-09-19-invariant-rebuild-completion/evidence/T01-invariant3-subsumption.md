# T01 — Invariant 3 subsumption check

**Verdict: YES, fully subsumed. No gap.**

Invariant 3's scope, per `PLAN.md:65-66` and the source design
(`tmp/state-tracking-invariants-design.md:145-159`), is specifically:
"open_tools is empty after a REST terminal observation" — not display/history
fields.

## Code path proving the verdict

- `crates/dashboard/src/session_state/machine.rs:344-362` — `open_tools`
  exists only inside `Phase::Running` (type-enforced containment, Invariant
  1). It cannot survive a transition to `Phase::Idle` — the compiler forbids
  it.
- `crates/dashboard/src/session_state/machine.rs:997-1015` —
  `apply_observed_turn`'s `ObservedTurn::ClosedNow` arm unconditionally
  overwrites `self.state.phase = Phase::Idle { verdict: new_verdict }`
  whenever the session wasn't already Idle with an identical verdict
  (dropping `open_tools`, `last_activity_at`, `turn_basis` with it), and
  unconditionally clears `active_human_wait` via `.take()` regardless.
  Confirmed by direct read — matches exactly.
- `crates/dashboard/src/opencode/mapper.rs:2016-2074` (`observation_kind`)
  constructs `ObservedTurn::ClosedNow` from REST `SessionInfo`; both REST
  call sites (`map_detail` at `mapper.rs:1701`, sweep path at
  `mapper.rs:1812`) route through it identically.
- `on_session_observed` (`machine.rs:943-964`) is the handler that invokes
  `apply_observed_turn` for the REST/`ExternalObservation` path.

## Test evidence (read-only `cargo test -p dashboard`, confirmed passing)

- `closed_now_drops_tools` (`machine_tests.rs:1981`)
- `observed_terminal_closes_the_turn_and_drops_open_tools` (`machine_tests.rs:715`)
- `closed_now_clears_waits` (`machine_tests.rs:2055`)

Function names and line numbers confirmed by direct grep — match exactly.

## Recommendation

Skip Milestone 3 (Authoritative Resync) as already subsumed — recorded in
`decisions.md` and `PLAN.md`'s Milestone 3 entry.

## Flagged, out of this task's boundary (not a gap)

Display/history fields (`current_action`, `recent_actions`, `files_touched`)
are not cleared by the `ClosedNow` transition. Not "tool activity" in the
invariant's sense, so not a gap — but worth a check during Milestone 1's
spec sync to confirm `client.md` doesn't over-claim about these fields.
