# Session State Machine — Conductor Plan

Status: **MILESTONE M4** — T08 and corrective T09 both gated and landed on
the run branch (`a66d201`); awaiting Sol's M4 sign-off, the run's final
milestone.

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
sweep tokens) pass their private tests; the corrective T07 runtime handoff
seam passes independent review; and a fresh M3 fit review signs off the
integrated T05/T06/T07 boundary. T05/T06 remain individually green and closed.

- T05: `claude/mapper.rs` — ID/no-ID tool correlation, duplicate-signal
  coalescing, question-tool completion — reviewed, depends on T02 + T03/T04.
- T06: `opencode/mapper.rs` — SSE fence, REST fence, typed observations —
  reviewed, depends on T03/T04. Independent write surface from T05; may run
  in parallel with it once T03/T04 land.
- T07: corrective adapter-runtime handoff — exactly-once canonical
  apply/publication, receipt-driven Claude binding, caller-supplied key
  lifecycle, and bidirectional identity bindings — reviewed, high depth,
  depends on T04 + T05 + T06. M3 fit review signed off after T07; it is not a
  migration task.

### M4 — Integration, migration, regression

Exit: both adapters run on the shared machine end-to-end; old per-adapter
state logic is removed; `docs/specs/` reflects final behavior; no regression
in W, naming, parent/child projection, layout, or rendering.

- T08: wire both adapters into the shared machine, remove superseded
  per-adapter state code, integrated regression pass, spec sync — reviewed,
  milestone-gate task; depends on the fresh M3 sign-off and T07.

No later milestone's implementation is authorized until its own contract is
sealed; T08 decomposition is now authorized by the M3 sign-off.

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

## Decomposition — M3

| id | task | gate | depends on |
|---|---|---|---|
| T05 | `claude/mapper.rs` (+ narrow prompt_id/module/state compatibility additions) | reviewed v4 | T03, T04 |
| T06 | `opencode/mapper.rs` (+ route/quarantine fence refinements) | reviewed v3 | T03, T04 |
| T07 | corrective adapter-runtime handoff seam | reviewed, high depth | T04, T05, T06 |

T05 and T06 have independent write surfaces and run in parallel. Contracts:
`contracts/T05-claude-mapper.md`, `contracts/T06-opencode-mapper.md`. Both
sealed with Review Frame (advisor, 2026-09-08). T07 was serial after both were
landed; its contract was sealed before implementation. The fresh M3 fit review
and milestone sign-off are recorded in `gates/M3-fit-review.md` and
`gates/M3-report.md`.

## Decomposition — M4

| id | task | gate | depends on |
|---|---|---|---|
| T08 | wire both adapters onto T05–T07, remove superseded reducers, regression, spec sync | reviewed, milestone-gate | T05, T06, T07 |
| T09 | corrective: OpenCode sweep-completeness predicate fix | reviewed | T06; independent of T08 (disjoint files, lands first) |

Both gated and landed: T09 `d5f972a`, T08 `a66d201` (original `64130e3` +
post-T09-rebase test fix). See `gates/T09-report.md`, `gates/T08-report.md`.

Contracts: `contracts/T08-live-adapter-migration.md`, sealed v1 with Review
Frame (advisor `sol`, 2026-09-09). It owns live adapter migration, removal of
superseded reducers, integrated regression coverage, and final spec sync.
`contracts/T09-sweep-completeness-fix.md`, sealed v1 with Review Frame
(advisor `sol`, 2026-09-09) — corrective task discovered while wiring T08:
T06's sealed `map_sweep` checked the requested `limit` value instead of the
returned `sessions.len()`, permanently disabling sweep-driven absence `Gone`
in production. T08's own diff is complete and independently reviewed clean
(PASS, all 8 acceptance criteria), but its gate and M4 sign-off wait on T09
closing first (advisor ruling, 2026-09-09).

## Run Configuration

The user has explicitly overridden the earlier environment binding for the
remaining run:

- Advisor: `sol`, persistent for the run (spawned, named `advisor`) — judgment
  role, not per-task loop mechanics. Agent type: `coder`.
- Runner: the conductor session — reads and applies `refine-loop`, drives each
  implement/review pass, writes `gates/T##-report.md`, and commits at
  loop-pass. The harness limitation means no separate runner agent is used.
- Implementer: agent type `coder` for every remaining reviewed task.
- Reviewer: a fresh Opus agent (`ask_opus`), never the implementing agent, for
  every remaining reviewed task.
- Bare/mechanical tasks: agent type `clerk`.
- Per-task review mechanism: `refine-loop` only; the conductor preserves the
  independent reviewer boundary and the one-to-two-pass cap.
- 2026-09-09 correction: prior agent names (`luna-high`) did not exist in this
  session's environment. User-directed binding for the rest of the run:
  reviewer is Opus, every other role is `coder` or `clerk` only.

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
 - **Parallel-task landing:** T05 and T06 may implement in parallel, but their
   workspaces share the M2 base and cannot both fast-forward the run branch.
   After the first task passes its gate, land that workspace. Before the other
   task's final gate/landing, merge the updated run branch into its isolated
   workspace, resolve only task-local integration effects, rerun the full
   required verification, and obtain the fresh independent review against the
   corrected contract. Only then fast-forward the run branch with the second
   task. If the second workspace cannot fast-forward, send it back to its
   owner for rebase/merge and retest; the conductor does not hand-resolve its
   task branch.

## Current Gate

M2 signed off by the advisor (2026-09-08) — see `gates/M2-report.md`. T03
`7895e50`, T04 `779532f` both verified on the run branch in correct
dependency order. M3 execution is authorized after the advisor's v2
correction: T05/T06 contracts and Review Frames are version 2, each owns only
its narrow module declaration for compilation enrollment, and parallel work
lands serially with rebase/merge and full verification before the second
fast-forward. T05's contract must state two constraints confirmed at M2
sign-off: (1) `hook.rs` must decode `prompt_id` for the `prompt_id +
tool_name` correlation join; (2) the mapper must not emit
`ToolFinished(Succeeded)` for a failed `AskUserQuestion` — T03's reducer
clears a human wait only on `Succeeded`, not `Failed`.

T05 v2 was blocked before implementation: adding the required `prompt_id`
fields makes the still-compiled legacy `state.rs` exhaustive matches fail.
The advisor adjudicated this as a decomposition flaw and authorized T05 v3
to make only semantic-no-op compatibility pattern/test updates in
`state.rs`/`state_tests.rs`; legacy behavior and the deferred clobber gap
remain T07/out of scope.

T06 v2 review found non-deferrable fence/lifecycle ambiguity. The advisor
re-cut T06 to contract/Review Frame v3: one operation order spans SSE,
detail, sweep, and route generations; sweep baselines are admission- and
generation-bound; tombstones retain quarantine state; only current REST proof
re-admits with fresh identity/watermarks/fragments; old tokens cannot cross
the boundary.

T05 v3 review's profile challenge is resolved by correcting the question-tool
spike: raw 2026-09-08 receipts contain the same prompt_id across PreToolUse,
no-ID PermissionRequest, Notification, and PostToolUse. No delivery-profile
change or user approval is required. T05 is recut to v4 for two correct-now
items: accepted retained tools keep bindings even when OverlappingHumanWait
rejects a second wait, and successful AskUserQuestion completion must be
proven through the local reducer with binding cleanup. Concurrent-wait UI and
multiple-wait representation remain deferred.

M3's initial fit review was withheld by `gates/M3-escalation.md`, not because
either individual mapper gate failed. Corrective T07 established the
exactly-once apply/publication handoff, receipt-driven Claude binding,
caller-supplied key lifecycle, and native/key/core-identity bindings. The fresh
fit review found no residuals; Sol signed off M3 on 2026-09-09. T08
decomposition is authorized with the boundary recorded in
`gates/M3-fit-review.md` and `gates/M3-report.md`.

T08's own diff gated clean (independent reviewer PASS, all 8 acceptance
criteria), but while wiring it live the implementer surfaced a real
production defect in T06's sealed `map_sweep`: it checked the requested
`limit` value instead of the returned `sessions.len()`, permanently
disabling sweep-driven absence `Gone`. Sol ruled it non-deferrable and
authorized corrective T09 (scoped to `opencode/mapper.rs`'s completeness
predicate and a T06 contract wording fix) ahead of T08's landing — see
`decisions.md`'s 2026-09-09 entry for the full adjudication, including a
provenance correction (an initial server-source claim was retracted; the
actual basis is this run's own pre-existing design doc). T09 gated clean and
landed first (`d5f972a`); merging it into T08's workspace before landing
surfaced one more test that had gamed the old broken predicate
(`admit_route_completes_a_rest_proven_re_admission_with_a_fresh_key`),
fixed test-only (`a66d201`). Both are landed on the run branch. M4 is now
ready for milestone review.
