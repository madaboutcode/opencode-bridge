# Implementation Plan: Agentgrid Source Freshness

## Purpose

Prevent a cold Agentgrid launch from making historical OpenCode sessions active merely because they were reconciled and published now. Preserve the distinction between source activity, observation receipt, successful publication, and synthetic heartbeat timing across the complete adapter-to-render path.

## File Tree

- `crates/dashboard/src/session_state/events.rs` — carry authoritative freshness on state observations.
- `crates/dashboard/src/session_state/machine.rs` — distinguish observed-open turns from event-evidenced heartbeat leases.
- `crates/dashboard/src/session_state/publication.rs` — publish source/event freshness without replacing it at enqueue time.
- `crates/dashboard/src/opencode/mapper.rs` — map `SessionInfo.time.updated` into canonical freshness.
- `crates/dashboard/src/adapter_identity.rs` — materialize freshness as `SessionSnapshot.last_updated`.
- `crates/dashboard/src/opencode/mod_tests.rs` and state-machine tests — cold-start and lease regression coverage.
- `docs/specs/dashboard/{overview,client}.md` and module contracts — synchronize the timestamp contract.

## Data Models

`CanonicalEventKind::SessionObserved` gains:

- `source_updated_at: Timestamp` — the source-authoritative time represented by the observation.

`PublicationOutput::Snapshot` carries:

- `freshness_at: Timestamp` — the timestamp the active window must evaluate.

`SessionSnapshot.last_updated` remains the stable core field, but its contract becomes “latest evidenced source activity or eligible synthetic lease refresh,” not generic enqueue time.

## Orchestration

1. OpenCode REST returns `SessionInfo.time.updated`.
2. The OpenCode mapper places it on `SessionObserved.source_updated_at` while retaining receipt time as `CanonicalEvent.observed_at`.
3. Publication derives snapshot freshness from the canonical event: source freshness for observations, receipt time for real events.
4. Successful materialization writes that value to `SessionSnapshot.last_updated`.
5. Heartbeats use their firing time, but only event-evidenced open turns or open tools are eligible.
6. The shell continues applying `W` to `SessionSnapshot.last_updated` without harness knowledge.

## Boundaries

### In Scope

- Correct OpenCode cold-start freshness.
- Correct retry/publication timestamp semantics.
- Prevent stale REST-only open records from acquiring perpetual heartbeat leases.
- Preserve heartbeat behavior for real turn/tool events.
- Update affected contracts and tests.

### Out of Scope

- Changing OpenCode session-list scope or retention.
- Inferring terminals for incomplete OpenCode records.
- Implementing general stale-session eviction.
- Changing layout or window controls.

### Must Not Change

- The whole-snapshot `SessionEvent` core boundary.
- Harness-neutral window classification.
- Heartbeat cadence or real-event activity revision behavior.

### Must Follow

- Harness wire fields stay in the OpenCode mapper.
- Shared state receives only source-neutral canonical facts.
- Failed enqueue does not advance heartbeat scheduling.
- Existing CONTRACT blocks and dashboard specs remain synchronized.

## Pre-Decisions

**Decision: source versus publication freshness**  
**Choice:** source/event evidence controls `last_updated`; enqueue time only controls delivery and the next heartbeat deadline.  
**Rationale:** reconciliation is observation, not activity. Treating startup enqueue as activity creates the reported 91-session false-live state.

**Decision: REST-observed open turns and heartbeat**  
**Choice:** `FirstObservedOpen` alone is not heartbeat-eligible; `EventStarted` and open tools remain eligible.  
**Rationale:** old incomplete records commonly remain `outcome=None`. A REST observation cannot prove continuing execution, while a real turn/tool event can establish the bounded lease.

**Decision: backward compatibility**  
**Choice:** retain `SessionSnapshot.last_updated` and change its clarified semantics rather than adding a second core timestamp.  
**Rationale:** the renderer needs one visibility timestamp; publication scheduling already has monotonic internal state and does not need to leak into snapshots.

## Testing Strategy

- **Feature test:** cold-start an old closed REST session, publish it, and assert `snapshot.last_updated == SessionInfo.time.updated`, so a 15-minute window demotes it immediately.
- Verify a newer observation receipt does not replace source freshness.
- Verify REST-only `OpenNow` is not heartbeat-eligible.
- Verify real `TurnStarted` and open tools remain heartbeat-eligible.
- Verify heartbeat output still advances snapshot freshness without activity revision.
- Run dashboard tests, clippy, formatting, and the raw session-list observation used to establish the bug.

## Verification Checkpoints

| After | Verify By | Fail Action |
|---|---|---|
| Canonical timestamp path | Mapper/unit tests assert source timestamp survives | Fix before runtime wiring |
| Lease distinction | Machine/publication tests cover observed vs event-started turns | Fix before integration test |
| Runtime publication | Cold-start integration test asserts old source timestamp | Trace mapper → shell → materializer |
| Full change | Dashboard test, clippy, and fmt commands pass | Resolve all regressions |

## Migration Notes

No persisted data migration is required. Agentgrid reconstructs snapshots on each launch. Rollback is a code revert; no stored format changes.

## Acceptance Criteria

- [x] Starting Agentgrid does not refresh historical OpenCode sessions into the active window.
- [x] OpenCode REST `time.updated` reaches `SessionSnapshot.last_updated` unchanged.
- [x] Real SSE/hook events remain fresh at receipt time.
- [x] Eligible synthetic heartbeats still refresh visibility.
- [x] A stale REST-only open record cannot heartbeat itself alive indefinitely.
- [x] Specs and module contracts describe the implemented timestamp authority.
- [x] Dashboard tests, clippy, and formatting pass.

## Tasks

### Task 1: Add canonical source freshness
- **What:** Extend observed-session facts and map OpenCode's source timestamp.
- **Files:** `session_state/events.rs`, `opencode/mapper.rs`, mapper tests.
- **Depends on:** none.
- **Agent:** you.
- **Verify:** mapper tests assert `time.updated` is preserved.

### Task 2: Correct publication freshness
- **What:** Derive real-event/observation freshness before materialization and preserve it through retries.
- **Files:** `session_state/publication.rs`, `adapter_identity.rs`, publication tests.
- **Depends on:** Task 1.
- **Agent:** you.
- **Verify:** publication and cold-start integration tests pass.

### Task 3: Bound heartbeat authority
- **What:** Exclude REST-only observed-open turns while retaining event-start/tool leases.
- **Files:** `session_state/machine.rs`, machine/registry/runtime tests.
- **Depends on:** Task 1.
- **Agent:** you.
- **Verify:** eligibility tests distinguish both turn bases.

### Task 4: Synchronize contracts
- **What:** Update specs and module comments to distinguish activity freshness from enqueue timing.
- **Files:** `docs/specs/dashboard/overview.md`, `docs/specs/dashboard/client.md`, affected Rust module docs.
- **Depends on:** Tasks 1–3.
- **Agent:** you.
- **Verify:** contract text matches tests and implementation.

### Task 5: Full verification
- **What:** Run focused tests, full dashboard suite, clippy, and formatting.
- **Files:** none.
- **Depends on:** Tasks 1–4.
- **Agent:** you.
- **Verify:** all required commands pass.
