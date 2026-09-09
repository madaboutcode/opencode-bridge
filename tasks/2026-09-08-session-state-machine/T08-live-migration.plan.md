# T08 — live adapter migration implementation plan

## 1. Purpose

Replace the compiled Claude and OpenCode adapter-side reducers with the
capture-backed mappers plus the shared `SessionRegistry` and publication
handoff. Preserve the existing `HarnessAdapter`/`SessionEvent` boundary,
project identity, parent/child display behavior, reconnect/reconcile behavior,
and sink-failure lifecycle while removing the superseded per-adapter state
paths.

This plan assumes the sealed T05/T06 mapper contracts and T07 handoff are the
only semantic authorities. T08 is orchestration and migration, not a place to
repair mapper correlation, OpenCode ordering, reducer rules, or approved
deferrals.

## 2. File tree

Primary integration surfaces:

```text
crates/dashboard/src/claude/mod.rs          # Claude runtime migration
crates/dashboard/src/claude/mod_tests.rs   # shared-machine adapter coverage
crates/dashboard/src/claude/state.rs       # remove superseded reducer
crates/dashboard/src/claude/state_tests.rs  # remove superseded tests
crates/dashboard/src/opencode/mod.rs       # OpenCode runtime migration
crates/dashboard/src/opencode/mod_tests.rs # shared-machine adapter coverage
crates/dashboard/src/opencode/reconcile.rs # remove superseded projection path
crates/dashboard/src/opencode/session_state.rs # remove superseded reducer
docs/specs/dashboard/                       # final behavior sync
```

The exact test-file split may follow the existing module layout, but no new
shared reducer or mapper semantics may be introduced.

## 3. Data models and API contracts

### Claude runtime state

- One task-local `SessionRegistry`.
- One `ClaudeIngressMapper` holding native route, identity, and tool-binding
  state.
- One `PublicationShell` using the T07 identified handoff callback.
- One `ProjectIdentityCache<GitDirResolver>` for route admission identity.
- One caller-owned `SessionKey` per top-level or child route generation.

The runtime derives the top-level/child route from the typed `ClaudeEvent`,
allocates and admits the key before mapping, binds the native route and
`SessionId`/parent/`ProjectId`, then calls `map_and_publish` exactly once.

### OpenCode runtime state

- One mutex-serialized runtime state containing `OpenCodeIngressMapper`,
  `SessionRegistry`, `PublicationShell`, and project identity cache.
- Native route → key and key → `SessionId`/parent/`ProjectId` remain in the
  mapper; runtime-owned admission supplies fresh keys.
- A shared pending-output/stop boundary ensures sweep, SSE, detail refresh, and
  heartbeat publication cannot overtake a failed T07 handoff.

### Core boundary

Both runtimes enqueue only `SessionEvent::Snapshot` or `SessionEvent::Gone`.
No `CanonicalEvent`, `PublicationOutput`, wire record, SSE token, route
generation, or raw identity metadata crosses into the dashboard core channel.

## 4. Orchestration

### Claude

```text
receive validated envelope
→ ensure top-level route and any explicit agent route are admitted/bound
→ resolve project/parent identity
→ call ClaudeIngressMapper::map_and_publish once
→ enqueue the identified SessionEvent through the supplied callback
→ commit mapper bindings only from the successful receipt
```

Run a 30-second heartbeat select branch against the same task-local state.
Close cleanly when input closes; stop on `SinkClosed` without allowing later
input to overtake pending publication.

### OpenCode

```text
start fenced sweep/detail/SSE operation under the runtime mutex
→ perform network I/O outside the mutex
→ re-enter the mutex and map only the still-current typed response/frame
→ admit/bind discovered routes before mapping their current observations
→ process MapperOutput through OpenCodeIngressMapper::publish_output
→ enqueue identified snapshots/Gone through the one serialized callback
```

The SSE path admits an unknown native route only after a current REST detail
fetch supplies identity. A sweep admits newly listed routes before mapping,
and processes REST-proven re-admission with a fresh key and identity lifecycle.
Detail refreshes requested by a forward SSE gap or quarantine are performed by
the runtime and re-enter the same serialized commit lane. A 30-second
heartbeat task calls the mapper's identified heartbeat handoff.

The supervisor cancels sibling tasks when a sink closes or the runtime's
serialized handoff becomes unusable. Network/parse failures remain the typed
mapper refusal paths and do not fabricate snapshots or Gone events.

## 5. Boundaries

### IN SCOPE

- Wire both adapters' existing tasks to T05/T06 mapper APIs and T07's
  authoritative publication handoff.
- Own runtime admission, project/parent identity binding, heartbeat scheduling,
  REST/SSE task coordination, and sink cancellation.
- Remove the compiled legacy Claude and OpenCode reducers/projection builders.
- Replace old adapter tests with shared-machine integration/regression tests.
- Synchronize dashboard specs with the final migrated behavior.

### OUT OF SCOPE

- New canonical event variants or reducer semantics.
- Changes to Claude prompt/tool correlation or OpenCode sequence/fence rules.
- Persistence, replay, multiple-wait UI, failure/cancellation inference, or
  speculative eviction/TTL behavior.
- A redesign of parent/child display promotion or shell layout.

### MUST NOT CHANGE

- `session_state/events.rs` and `session_state/machine.rs`.
- T05/T06 mapper-private semantics except integration call sites required by
  their sealed APIs.
- `crates/dashboard/src/adapter.rs`, `snapshot.rs`, and the core event shape.
- The approved delivery profile or any existing deferral without advisor/user
  disposition.

### MUST FOLLOW

- Runtime callers use only Claude `map_and_publish` and OpenCode
  `publish_output`; no direct registry apply, generic output resolution, or
  diagnostic-based acceptance inference.
- Admission is caller-owned, keys are fresh per route generation, and identity
  is bound before publication.
- All runtime state mutations and publication callbacks are serialized per
  adapter; sink failure stops the runtime and does not permit later output to
  overtake pending output.
- Run `make build && make test && make clippy && make fmt` before the gate.

## 6. Pre-decisions

**Decision: unknown OpenCode SSE route**  
**Choice:** fetch current REST detail before admission and SSE mapping.  
**Rationale:** SSE supplies no project/parent identity contract; admitting from
an incomplete frame would violate the identity lifecycle.

**Decision: unknown OpenCode sweep route**  
**Choice:** admit and bind listed active routes before passing the sweep to the
mapper; let the mapper's generation fence govern the resulting observation.  
**Rationale:** the sweep itself is the current authoritative list and must not
emit an `AdmissionRequired` event that has no way to be published yet.

**Decision: sink failure**  
**Choice:** stop the adapter supervisor, preserve mapper/shell pending output
inside the task state, and do not process later input.  
**Rationale:** T07's retry state prevents double application, while the
existing unbounded sink has no useful downstream acknowledgement after close.

**Decision: legacy tests during removal**  
**Choice:** retain behavior assertions at the adapter boundary and shared
mapper/reducer integration tests, but remove tests that exclusively specify the
superseded reducer's private representation.  
**Rationale:** migration must prove user-visible behavior, not preserve two
semantic owners.

## 7. Testing strategy

- **Feature tests:** Claude channel lifecycle through the real adapter task;
  OpenCode runtime helpers for sweep/SSE/detail admission and publication;
  both prove `SessionEvent` output, identity, parent, project, Gone, and
  heartbeat behavior through the T07 handoff.
- **Integration tests:** concurrent OpenCode sweep/SSE state coordination,
  current-route discovery, quarantined re-admission, sink closure, and no
  later-output overtaking; Claude top-level/child route admission and channel
  shutdown.
- **Regression tests:** retain existing W, naming, layout, parent/child,
  project identity, decoder, mapper, reducer, and publication suites.
- **No network in pure runtime tests:** use typed client seams or existing
  fixture/test helpers; real network/process I/O remains outside unit tests.
- **Required feature verification:** at least one new test would fail if the
  runtime still called the old `ClaudeState`/`TrackedSession` reducer instead
  of the shared mapper/publication handoff.

## 8. Verification checkpoints

| After step | Verify by | Failure action |
|---|---|---|
| Claude runtime wiring | Claude adapter integration tests | Fix route admission/publication before OpenCode changes |
| OpenCode runtime wiring | OpenCode orchestration and handoff tests | Fix serialization/identity lifecycle before removing old modules |
| Legacy removal | compile plus grep/module enrollment review | Restore only the necessary integration ownership; do not duplicate semantics |
| Spec sync | focused spec diff review | Align docs with observed final behavior |
| Full migration | `make build`, `make test`, `make clippy`, `make fmt` | No gate until all pass |

## 9. Migration and rollback

**Code migration:** replace each adapter's runtime call path in one reviewed
task. The old reducer modules are removed from compilation only after the new
runtime integration tests pass. No persistent data migration exists.

**Rollback:** the run branch remains before T08 until its gate. If the
migration fails review, retain the landed T05/T06/T07 foundation and return to
T08 decomposition; do not revive a second semantic owner by silently mixing
old and new paths.

## 10. Acceptance criteria

- [ ] Claude adapter emits its existing `SessionEvent` lifecycle through the
  shared mapper/reducer/publication path, including child identity and
  heartbeats.
- [ ] OpenCode SSE, REST detail, sweep, quarantine, re-admission, and heartbeat
  paths use the shared machine and T07 handoff with serialized publication.
- [ ] Sink failure stops each adapter without false cleanup or overtaking
  pending output.
- [ ] Superseded per-adapter reducers/projection builders are no longer
  compiled or used.
- [ ] Existing core-visible identity, project, parent/child, W, naming, layout,
  and rendering behavior has regression coverage.
- [ ] `docs/specs/` reflects final behavior.
- [ ] Required build, test, clippy, and fmt commands pass.

## 11. Task breakdown

### Task 1: Implement the integrated migration

- **What:** Wire both adapter runtimes to T05/T06/T07, remove superseded state
  paths, add feature/regression coverage, and sync specs as one serialized
  reviewed checkpoint.
- **Files:** Claude/OpenCode runtime modules and tests, removal of superseded
  modules, and task-owned `docs/specs/` updates identified by the sealed T08
  contract.
- **Depends on:** M3 sign-off; T05, T06, and T07 commits.
- **Agent:** `luna-high` implementer, then fresh `luna-high` reviewer.
- **Verify:** focused adapter integration tests followed by all required make
  checks.
