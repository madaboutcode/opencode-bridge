# Implementation Plan: Turn-Boundary Fence Race Fix

**Status:** Implemented and reviewed. The source tree passes the full test suite;
the repository-wide clippy/format gates still report unrelated pre-existing
health/UI worktree edits.

## 1. Purpose

Prevent stale OpenCode REST responses from overwriting newer live SSE state.
The confirmed race exists in detail refresh, full sweep, and permission
reconcile paths: the current code snapshots freshness after the network await,
so events received during that await are invisible to the commit fence.

## 2. File Tree

- `crates/dashboard/src/opencode/mapper.rs` — capture pre-fetch watermarks and
  embed them in detail/sweep/permission tokens.
- `crates/dashboard/src/opencode/mod.rs` — snapshot before each REST await and
  pass snapshots through to token construction.
- `crates/dashboard/src/opencode/mapper_tests.rs` — update signatures and add
  detail/sweep/permission stale-response coverage.
- `crates/dashboard/src/opencode/mod_tests.rs` — make the runtime detail race
  regression green.

## 3. Data Models and Contracts

- Detail token freshness fields represent the `(input_watermark,
  sweep_watermark)` observed before the associated REST fetch, not the values
  current when the token is minted.
- Sweep baselines carry the same per-session pre-fetch watermarks.
- Permission reconcile tokens carry the permission generation observed before
  the associated permission fetch, plus the existing route identity fence.
- A sweep snapshot also carries the mapper's pre-fetch route-operation
  watermark. A route absent from the pre-fetch baselines is accepted only if it
  was already present at that watermark; a route admitted or changed while the
  list fetch was in flight is conservatively rejected for this sweep.
- Snapshot operations are read-only and consume no operation sequence,
  generation, or tombstone state.

## 4. Orchestration

### Detail refresh

1. Under the runtime mutex, read the target route's pre-fetch detail and
   permission snapshots; release the mutex.
2. Perform the session, message, and permission REST requests.
3. Reacquire the mutex and mint the existing commit tokens using the captured
   snapshots.
4. Let existing `can_commit_*` checks reject stale results; emit no retry.

### Sweep

1. Under the runtime mutex, capture per-session pre-fetch watermarks and
   permission generations; release the mutex.
2. Perform the session list, message, and permission REST requests.
3. Reacquire the mutex and mint the sweep/baseline tokens using the captured
   values and the pre-fetch route-operation watermark.
4. Let baseline checks reject sessions changed during the fetch, including
   listed routes that had no pre-fetch baseline but appeared after the snapshot.

### Permission reconcile

1. Capture route identity and permission generation before its REST request.
2. Fetch permissions without holding the runtime mutex.
3. Apply the result with the pre-fetch generation; stale lane mutations are
   discarded by the existing outcome handling.

## 5. Boundaries

### In scope

- All three known stale-fetch paths.
- Read-only snapshot APIs and plumbing through the existing token types.
- Regression coverage for detail, sweep, and permission reconcile.
- Updating the existing runtime regression to pass.

### Out of scope

- Retry/backoff for stale responses.
- Global atomic epochs.
- Changes to Claude, shared session-state, renderer, or client wire models.
- Permission-detection behavior beyond stale reconcile protection.

### Must not change

- Existing `can_commit_detail`, `can_apply_sweep_route`, and permission stale
  semantics except for the freshness values they compare.
- The single-mutex concurrency model.
- The user-authored unrelated dirty changes in the worktree.

### Must follow

- No `.await` while holding the runtime mutex.
- Reject stale work and drop it; do not retry from inside the fence.
- Keep token operation/generation minting semantics unchanged unless required
  to carry the pre-fetch values.
- Use behavior-focused tests; private fields may be exercised only through the
  existing mapper/runtime test seams.

## 6. Pre-Decisions

- **Snapshot timing:** immediately before each REST sequence, under a brief
  lock. This distinguishes events during the fetch without registering an
  operation prematurely.
- **Sweep unknowns:** a route absent from the pre-fetch snapshot is not allowed
  to become sweep evidence if it appears or changes during the fetch. Drop it
  this pass and let the next sweep observe it with a stable baseline; avoiding a
  false current observation is more important than same-pass admission.
- **Stale outcome:** empty output and no retry. SSE is the newer source of truth;
  the periodic sweep remains the recovery path for REST-only facts.
- **Scope:** all three paths. The same structural defect exists in each and the
  implementation is shared plumbing, so detail-only would knowingly leave two
  copies unfixed.
- **Regression granularity:** at least one test per path. The detail test uses
  the controlled runtime HTTP fixture; sweep and permission tests use
  deterministic mapper-level stale snapshots.

## 7. Testing Strategy

- Feature test: the existing runtime detail race test must pass and prove the
  final published snapshot remains `Running`.
- Detail mapper test: a pre-fetch snapshot followed by newer SSE must reject the
  stale detail response.
- Sweep mapper test: a pre-fetch baseline followed by newer SSE must reject the
  stale sweep observation/tombstone; a listed route admitted after the
  pre-fetch snapshot must also be rejected for that sweep.
- Permission mapper test: a pre-fetch permission generation followed by a live
  permission mutation must reject the stale reconcile result.
- Run focused tests first, then `cargo test --all` and
  `cargo clippy --all-targets -- -D warnings`.

## 8. Verification Checkpoints

| After | Verify | Failure action |
|---|---|---|
| Token/snapshot API changes | `cargo test -p dashboard --lib opencode::tests` compiles | Fix signatures and invariants before wiring callers |
| Each path wired | Its focused regression passes | Inspect the captured-vs-current watermark at that boundary |
| Full implementation | `cargo test --all` and clippy pass | Fix regressions; do not weaken stale assertions |
| Review refinement | Sol reports no blocking findings | Luna fixes only real findings, then reruns focused/full gates |

## 9. Acceptance Criteria

- [ ] A live SSE event during a detail fetch makes the stale detail response
      drop instead of closing the newer turn.
- [ ] A live SSE event during a sweep makes the affected stale sweep result
      drop instead of publishing stale state or a tombstone.
- [ ] A live permission mutation during reconcile is not overwritten by the
      stale permission response.
- [ ] No retry is introduced for stale results.
- [ ] Existing full test and clippy gates pass.
- [ ] Only the planned OpenCode implementation/test files change beyond the
      pre-existing user work.

## 10. Task Breakdown

### Task 1: Implement pre-fetch fence snapshots and plumbing

- **Files:** `mapper.rs`, `mod.rs`
- **Agent:** Luna
- **Depends on:** none
- **Verify:** focused OpenCode tests compile; stale detail test passes.

### Task 2: Add/update regression coverage for all paths

- **Files:** `mapper_tests.rs`, `mod_tests.rs`
- **Agent:** Luna
- **Depends on:** Task 1
- **Verify:** detail, sweep, and permission stale-response tests pass.

### Task 3: Independent review

- **Files:** implementation and test diff
- **Agent:** Sol
- **Depends on:** Tasks 1–2
- **Verify:** findings ranked by severity; no silent scope expansion.

### Task 4: Refinement and final sign-off

- **Files:** only reviewed OpenCode files
- **Agent:** Luna, then Sol
- **Depends on:** Task 3
- **Verify:** focused/full gates pass and Sol gives explicit clean sign-off;
  stop after two review passes and escalate any remaining blocker.
