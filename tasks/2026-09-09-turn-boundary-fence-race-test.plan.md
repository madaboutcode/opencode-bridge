# Plan: Permanent Turn-Boundary Fence-Race Regression Test

## Purpose

Add a permanent regression test for the confirmed OpenCode race in which a stale
REST detail response can close a newer live turn. This pass proves the expected
behavior before the production fence fix is implemented.

## File Tree

- `crates/dashboard/src/opencode/mod_tests.rs` — add the regression test and a
  narrowly-scoped controlled HTTP fixture.

## Orchestration

The test will exercise `handle_sse_frame_inner` with a controlled local HTTP
server. The initial live event creates the detail refresh and starts the REST
fetch; the fixture holds that fetch open while the test delivers newer live
turn-boundary events through the shared runtime. It then releases the original
response and asserts the stale observation is rejected.

The test will therefore model one native session whose specific earlier detail
refresh is in flight, then:

1. deliver a newer live turn boundary through SSE while that fetch is blocked;
2. resolve the response belonging to the earlier refresh;
3. assert that the stale response cannot overwrite the newer live turn.

## Boundaries

### In scope

- One focused detail-refresh regression test.
- A failing pre-fix assertion that captures the user-visible stale-state bug.

### Out of scope

- Production fence changes.
- Sweep and permission-reconcile tests; those follow after the detail test and
  approved fence design are implemented.
- Changes to existing user work in the dirty worktree.

### Must not change

- Any unrelated modified file.

### Must follow

- Use the existing runtime helpers and canonical event flow.
- Test behavior, not private watermark fields.
- The test is expected to fail against the current implementation; that failure
  is the evidence that it catches the unfixed race.

## Pre-decisions

- **Test level:** runtime-level, because the bug is in the orchestration that
  discards the refresh token and mints a replacement after the network await;
  a mapper-only test would duplicate the existing pre-token invalidation test
  and miss this call-site behavior.
- **Expected stale result:** the session remains heartbeat-eligible/running;
  stale REST must not emit a closed-turn observation after a newer live turn has
  opened.
- **Failure handling:** do not weaken the assertion or make the test pass by
  changing production code in this pass.

## Testing Strategy

- Feature verification test: the new test must fail before the fence fix and
  pass after it.
- Run the focused test with Cargo and record the pre-fix failure.
- Use a controlled local HTTP server only at the external network boundary;
  use the real `Client`, runtime, mapper, reducer, and publication path.

## Acceptance Criteria

- [ ] Exactly one focused regression test is added, plus only its local fixture
      helpers.
- [ ] The test exercises stale REST after a newer live SSE turn boundary.
- [ ] The test proves the response is associated with the earlier in-flight
      refresh by blocking the original HTTP request before delivering SSE.
- [ ] The test asserts the newer live turn remains running.
- [ ] Only `mod_tests.rs` changes in the agent's patch; all pre-existing
      unrelated changes remain byte-for-byte untouched.
- [ ] The focused test fails for the current implementation for the intended
      reason.

## Task Breakdown

### Task 1: Add the regression test

- **Files:** `crates/dashboard/src/opencode/mod_tests.rs`
- **Depends on:** none
- **Agent:** Luna
- **Verify:** focused Cargo test compiles and fails at the stale-output assertion.

### Task 2: Independent review

- **Files:** test diff only
- **Depends on:** Task 1
- **Agent:** Sol
- **Verify:** review confirms the test reproduces the real ordering and is not
  merely duplicating the existing pre-token SSE invalidation test.

### Task 3: Refine the test

- **What:** Luna addresses only blocking Sol findings that affect the stated
  behavioral contract; production code remains untouched.
- **Files:** `crates/dashboard/src/opencode/mod_tests.rs`
- **Depends on:** Task 2
- **Agent:** Luna
- **Verify:** the focused test still fails for the intended stale-commit reason,
  and no unrelated file changes appear in the patch.

### Task 4: Final Sol sign-off

- **What:** Sol re-reviews the refined test against the behavioral contract and
  confirms there are no blocking findings. If there are findings, return to
  Task 3; stop after the second review pass and escalate any residual blocker.
- **Files:** test diff only
- **Depends on:** Task 3
- **Agent:** Sol
- **Verify:** explicit clean/sign-off verdict, plus the focused test's expected
  pre-fix failure remains recorded.
