# T08 — live adapter migration and regression

**Contract version** — 1

**Context** — goal: replace the compiled Claude/OpenCode per-adapter reducers
with the sealed T05/T06 mappers and T07 runtime handoff, remove the duplicate
semantic owners, and preserve the existing dashboard boundary · who uses it:
the live `HarnessAdapter` tasks and dashboard core · scale: both harnesses at
ordinary ~8-session concurrency, with OpenCode SSE/reconcile overlap and
Claude top-level/child routes · criticality: final migration seam; a mistake
can drop live sessions, publish wrong identities, or leave two reducers
disagreeing about one session.

**Delivery profile** — `tasks/2026-09-08-session-state-machine/delivery-profile.md` version 1 · task override: none

**Boundaries** — owns the live integration and removal of superseded paths:

- `crates/dashboard/src/claude/mod.rs` and its adapter integration tests;
  removal of the compiled legacy `claude/state.rs` and `state_tests.rs` path;
- `crates/dashboard/src/opencode/mod.rs` and its adapter integration tests;
  removal of the compiled legacy `opencode/reconcile.rs`,
  `reconcile_tests.rs`, `session_state.rs`, `session_state_tests.rs`, and
  `action_line.rs` paths when no longer referenced;
- task-owned final behavior updates to
  `docs/specs/dashboard/{client.md,claude.md,overview.md}` only where the
  migration changes an externally observable contract;
- new integration tests in the above adapter test modules when needed to
  prove the real runtime call path.

Must not touch: `session_state/events.rs`, `session_state/machine.rs`, the
settled private semantics in `claude/mapper.rs` or `opencode/mapper.rs`,
`session_state/registry.rs`, `session_state/publication.rs`,
`crates/dashboard/src/adapter.rs`, `snapshot.rs`, `project_identity.rs`,
`claude/hook.rs`, `claude/wire.rs`, `claude/action_line.rs`, or unrelated
spec/design/user-work files such as `crates/dashboard/src/claude/DESIGN.md`.
Do not revive direct registry application, generic `PublicationOutput`
resolution, or diagnostic-based acceptance inference. If the sealed T05/T06/
T07 APIs are insufficient for live wiring, stop and report rather than changing
their semantics inside T08.

**Conventions** — `make build && make test && make clippy && make fmt` must
pass. Core receives only complete `SessionEvent` values. Runtime admission,
identity binding, mapper calls, publication callbacks, and OpenCode pending
output are serialized according to `T08-live-migration.plan.md`. Preserve
category-only failure logging and the project's no-raw-wire/no-raw-JSON core
boundary. Every migration guarantee has a feature or regression test; tests
must exercise the new shared-machine path rather than merely preserving old
private reducer tests.

**Skills to read and apply** — `software-design`, `code-quality`,
`writing-unit-tests`, `writing-specs`

**Acceptance — done when**

1. Claude's live `HarnessAdapter::run` admits caller-owned fresh keys for
   top-level and explicit child routes, binds `SessionId`/parent/`ProjectId`,
   and processes each validated envelope through `ClaudeIngressMapper::map_and_publish`.
   It emits the same complete `SessionEvent` boundary as before, including
   ordinary lifecycle, successful question completion, child/no-ID attention,
   identified Gone, and state-derived heartbeats. It never calls the old
   `ClaudeState` reducer.
2. OpenCode's live supervisor uses one serialized runtime state for
   `OpenCodeIngressMapper`, `SessionRegistry`, `PublicationShell`, identity,
   SSE, REST detail, sweep, and heartbeat paths. Unknown routes obtain current
   REST identity before admission; sweep-listed routes are admitted before
   current observation mapping; quarantined routes re-admit only with a fresh
   key after current proof. Every output uses `publish_output` and the
   identified heartbeat handoff; no old `TrackedSession`, `reconcile`, or
   adapter action-line reducer remains in the compiled path.
3. OpenCode `durable.seq`, operation/detail/sweep fences, fragment joins,
   absence quarantine, and fresh-key re-admission remain governed by T06;
   T08 only schedules I/O and serializes mapper outputs. REST/message failure,
   stale response, malformed input, and unknown route refusal produce no
   fabricated core event.
4. Sink closure is a typed stop condition for both adapters. No later input or
   concurrent OpenCode task overtakes pending T07 output; semantic state and
   identity remain available for the handoff's retry semantics, and no false
   Gone cleanup occurs.
5. Superseded Claude/OpenCode state and projection modules are removed from
   module enrollment and deleted when their only ownership is the old path.
   There is one semantic owner per adapter event: mapper → shared reducer →
   identified publication → `SessionEvent`.
6. Feature and regression tests prove Claude channel lifecycle, child identity,
   heartbeat/Gone behavior, OpenCode current-route discovery, SSE/detail/sweep
   coordination, quarantine re-admission, sink failure, and no-overlap of
   pending output. Existing W, naming, project identity, parent/child, layout,
   decoder, mapper, reducer, and publication tests remain green.
7. `docs/specs/` reflects final externally observable migration behavior without
   inventing unsupported cancellation, concurrency, or eviction semantics.
8. `make build && make test && make clippy && make fmt` pass in the isolated
   task workspace.

**Gate** — report-only (refine-loop), milestone-gate task

**Dependencies** — M3 signed off; T05 `7885caf`, T06 `25027ba`, T07 `d4fda6a`

## Review Frame

**As of** — contract version 1

**Context** — Final M4 milestone-gate task: wires both adapters onto
T05–T07 and retires legacy reducers.

**Expectations** — Trace to Acceptance 1–8: sole authoritative handoffs,
runtime-owned admission/identity binding before dispatch, serialized OpenCode
publication with no overtaking after sink failure, identity-handoff
heartbeats, and legacy-reducer removal with replacement wiring plus
regression evidence.

**Depth** — The five approved deferrals remain out of budget: each already
has a scenario, consequence, and promotion trigger, none fired. The
`state.rs` clobber item resolves via Acceptance §5's removal itself. Yield to
evidence a trigger has fired.

Sealed by `sol`, 2026-09-09. Entry conditions from `gates/M3-fit-review.md`
confirmed present with no drift in Boundaries/Acceptance §1–6.
