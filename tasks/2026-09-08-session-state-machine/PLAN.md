# Session State Machine — Conductor Plan

Status: **DECOMPOSITION M3** — M2 signed off (`gates/M2-report.md`); T03 `7895e50`, T04 `779532f`

## Goal

Build one generic per-session state machine that consumes bounded canonical
events from Claude and OpenCode adapters and becomes the single owner of
session semantics: turn/tool lifecycle, attention, action/content fields,
activity revision, and snapshot publication policy.

Harness wire parsing, event assembly, source-specific ordering, tool-name
classification, native identity, and network/process I/O remain private to
each adapter. The dashboard core continues to receive only complete
`SessionSnapshot` or `Gone` values.

## Authoritative Inputs

- Problem brief: `tasks/2026-09-08-session-state-machine.design-problem.md`
- Proposed design: `tasks/2026-09-08-session-state-machine.design.md`
- Proposed diagram: `tasks/2026-09-08-session-state-proposed-design.excalidraw`
- Current implementation: `docs/design/session-state-current.md`
- Question-tool capture: `tasks/spikes/2026-09-08-question-tool-events.md`
- Sol preflight review: `tasks/2026-09-08-session-state-machine/sol-preflight-review.md`
- Product specifications: `docs/specs/dashboard/`
- Project rules and commands: root and directory-local `CLAUDE.md` files

The proposed design and capture report supersede wire-shape assumptions in the
older problem brief. Scoping must reconcile those differences explicitly.

## Scoping Boundaries to Confirm

### Intended in scope

- Verification of the applied specification amendments before implementation.
- Correct Claude decoding for captured payload shapes.
- Adapter-private conversion from actual wire records to canonical events.
- OpenCode-private SSE/REST ordering and stale-response rejection.
- Generic event dispatch and one state machine per admitted session.
- ID-specific ordinary tool lifecycle and captured question-tool completion.
- State-derived heartbeat publication and activity-revision dismissal rules.
- Migration of both adapters and integrated regression coverage.

### Intended out of scope

- A canonical event bus in the dashboard core.
- Harness-specific branches or raw wire types in the shared machine.
- Base-class/override transition machinery.
- Multiple simultaneous human waits or UI for them.
- Inferred failure, cancellation, or permission-resolution behavior without
  captured evidence.
- Persistence or replay of canonical events.
- Redesign of parent/child display promotion.

## Milestones

Each milestone is an integration point with a testable exit. Rough task
count/ordering below is for Scoping sign-off only — full contracts are
written in Decomposition, one milestone at a time.

### M1 — Spec amendments and decoder corrections (deliverable, not review)

Exit: the seven design §10 spec amendments are applied to `docs/specs/`,
reviewed, and committed; the three captured-but-dropped Claude payload shapes
(no-ID `PermissionRequest.tool_use_id`, `Notification.message`, object-valued
`PostToolUse.tool_response`) are accepted by the decoder with fixture tests;
`make build && make test && make clippy && make fmt` pass on the run branch.

The working tree already carries uncommitted spec/doc edits from the prior
design session (`docs/specs/dashboard/*.md`, `docs/specs/CLAUDE.md`,
`docs/specs/README.md`, `crates/dashboard/src/claude/{DESIGN.md,state.rs}`,
plus new design docs under `docs/design/` and `tasks/`). These are prose/spec
alignment, not the functional decoder fix. They are user work until a sealed
M1 contract takes explicit ownership of them — no task resets, stashes, or
silently absorbs them before that.

- T01: review and commit the existing spec-amendment diff (design §10, seven
  items) — bare or reviewed per Decomposition's call.
- T02: Claude decoder corrections for the three dropped shapes, with fixture
  tests from the capture — reviewed (load-bearing for every later Claude task).

### M2 — Shared canonical model and reducer

Exit: `session_state/{events,machine}.rs` and `session_state/{registry,
publication}.rs` pass contract tests for every rule in design §5 and every
scenario in design §11.1–§11.2. No adapter wiring yet.

- T03: `events.rs` (closed `CanonicalEvent` union, `SessionKey`/`ToolId`) +
  `machine.rs` (`SessionMachine`/reducer: turn/tool lifecycle, attention
  precedence, activity/publication markers) — reviewed, load-bearing.
- T04: `registry.rs` (dispatch, admission bounds, §5.5) + `publication.rs`
  (heartbeat scheduler, dismissal interaction, §6) — reviewed, depends on T03.

### M3 — Adapters behind the shared machine

Exit: both mappers convert wire records to `CanonicalEvent` and produce
correct session state under the supported workflows in the delivery profile;
adapter-private ordering fences (OpenCode `durable.seq`, operation/detail/
sweep tokens) pass their private tests.

- T05: `claude/mapper.rs` — ID/no-ID tool correlation, duplicate-signal
  coalescing, question-tool completion — reviewed, depends on T02 + T03/T04.
- T06: `opencode/mapper.rs` — SSE fence, REST fence, typed observations —
  reviewed, depends on T03/T04. Independent write surface from T05; may run
  in parallel with it once T03/T04 land.

### M4 — Integration, migration, regression

Exit: both adapters run on the shared machine end-to-end; old per-adapter
state logic is removed; `docs/specs/` reflects final behavior; no regression
in W, naming, parent/child projection, layout, or rendering.

- T07: wire both adapters into the shared machine, remove superseded
  per-adapter state code, integrated regression pass, spec sync — reviewed,
  milestone-gate task; depends on T05 + T06.

No task decomposition or contracts are authorized until the Scoping gate.

## Decomposition — M1

| id | task | gate | depends on |
|---|---|---|---|
| T01 | verify + commit spec-amendment diff | bare | none |
| T02 | Claude decoder corrections (3 dropped shapes) | reviewed | T01 |

Contracts: `contracts/T01-spec-amendments.md`, `contracts/T02-claude-decoder-corrections.md`.

## Decomposition — M2

| id | task | gate | depends on |
|---|---|---|---|
| T03 | `session_state/events.rs` + `machine.rs` (canonical union, reducer) | reviewed | none |
| T04 | `session_state/registry.rs` + `publication.rs` (dispatch, heartbeat) | reviewed | T03 |

Contracts: `contracts/T03-events-and-machine.md`, `contracts/T04-registry-and-publication.md`. Both sealed with Review Frame (advisor, 2026-09-08).

## Run Configuration

This environment's Agent tool offers `ask_haiku`/`ask_sonnet`/`ask_opus`
(model-tier askers), `coder` (Sonnet, implementation-focused), and other
named specialists — no `luna`/`luna-high` tiers exist here, so roles bind to
concrete agent types instead:

- Advisor: `ask_opus`, persistent for the run (spawned, named `advisor`) —
  judgment role, not per-task loop mechanics; unaffected by the T04+ cost
  correction below.
- Runner: `coder`, **from T04 onward** — reads the `refine-loop` skill and
  the task contract, spawns and drives the implementer/reviewer loop for
  that task, writes the gate report to `gates/T##-report.md`, and commits at
  loop-pass per the git policy below. One fresh runner spawn per reviewed
  task; it does not implement or review itself. T03's runner was already
  running as `ask_opus` when this correction landed and finished the task
  under that binding (user's explicit choice, see `decisions.md`); T04
  onward uses `coder`.
- Implementer: `coder` by default; `ask_opus` for a task the contract flags
  as unusually hard to get right on one pass — the runner's call, stated in
  the gate report if it deviates from `coder`.
- Reviewer: a fresh `coder` agent, **from T04 onward**, never the
  implementing agent — reviews inside the runner's refine-loop per that
  task's Review Frame. T03's reviewer was already spawned as `ask_opus`
  under the prior binding.
- Per-task review mechanism: `refine-loop` only.

The new conductor must show these bindings to the user during Scoping and
record any change in `decisions.md`.

## Git Policy

- Run branch: `feature/session-state-machine`, created from current `HEAD` on
  `main` with `git checkout -b` — this changes only the branch ref, not the
  working tree or index, so the worktree's existing uncommitted changes
  (spec/doc edits, new design docs — see M1 above) carry onto the new branch
  unmodified. Nothing on `main` is reset, stashed, or touched.
  `main`'s dirty files remain exactly as they are on `main` too, since
  creating a branch does not remove them from the branch you started on.
- Ownership: those carried-over files are user work until T01's sealed
  contract takes explicit ownership of the spec/doc subset; the new
  `docs/design/` and `tasks/` files stay outside any contract's owns list
  and are never committed by a task runner.
- Commit protocol: the runner commits its task's owned files plus its gate
  report at loop-pass (message `T##: <goal one-liner>`) — no commit for a
  failed gate, mid-rework task, or open escalation. The conductor commits
  bare tasks at their gate and milestone sign-off artifacts. No force-push,
  no rewrite of this branch's history.
- **Worktree isolation (standing rule from T03 onward):** every reviewed
  task's runner, and anything it spawns (implementer, reviewer, or any
  further review pass), works in an isolated `workspace-manager` worktree,
  never the shared working tree directly. T02 ran without this and a
  runner-spawned agent's `git reset --soft` collided with the conductor's
  own concurrent commit work on the shared branch — no data was lost
  (recovered via reflog and a verified re-commit, `ae17e18`; see
  `decisions.md`), but this is now mandatory, not a per-task judgment call.
  The runner's spawn brief must include the worktree path and confirm the
  runner integrates back to `feature/session-state-machine` as a
  fast-forward at loop-pass, per `workspace-manager`'s own protocol.
- Merge expectation: the branch merges to `main` by fast-forward or ordinary
  merge once M4 (the final milestone) receives its sign-off; no merge before
  then. The user performs or explicitly authorizes the merge — it is not a
  task runner action.

## Current Gate

M2 signed off by the advisor (2026-09-08) — see `gates/M2-report.md`. T03
`7895e50`, T04 `779532f` both verified on the run branch in correct
dependency order. Entering Decomposition for M3 (T05 claude/mapper.rs, T06
opencode/mapper.rs). T05's contract must state two constraints confirmed at
M2 sign-off: (1) `hook.rs` must decode `prompt_id` for the `prompt_id +
tool_name` correlation join; (2) the mapper must not emit
`ToolFinished(Succeeded)` for a failed `AskUserQuestion` — T03's reducer
clears a human wait only on `Succeeded`, not `Failed`.
