# Delivery Profile — agentgrid-e2e-certification

**Status** — user-approved · version: 2 · approved: 2026-09-18 / user

**Source facts** — `advisor-brief.md`, `PLAN.md`, `design-model.md`,
`design-scenarios.md`, `design-candidates.md`, the confirmed 2026-09-18 live
reproduction, and the user-approved 80/20 posture. The reproduced defect is that
REST reconcile/detail observations can make multi-hour OpenCode sessions appear
live in agentgrid's default 15-minute view. The causal path is `GET /api/session`
followed by `GET /api/session/{id}` detail observations mapped to
`SessionMetadataUpdated`; SSE is required only for startup connectivity in this
run.

**Release context** — stage: targeted regression hardening · users and scale:
agentgrid users of the default 15-minute OpenCode view; this run makes no scale
claim beyond its exact two-session fixture · purpose: establish one durable,
release-blocking failing regression through the shipped binary and visible TUI
before investing in a broader certification system.

**Supported workflows** — The production `agentgrid` binary starts with isolated
state against a literal minimal OpenCode fixture in a fixed-size PTY. The fixture
supports the startup SSE connection, returns exactly one fresh and one historical
session from `GET /api/session`, returns distinctive metadata from each required
`GET /api/session/{id}` detail request, supplies empty required message/permission
responses, and fails fast on unexpected requests. After one completed reconcile
sweep, a visible fresh-detail marker proves that the detail path reached the TUI.
The independent oracle requires the fresh session to be visible, the historical
session to be absent, and the live count to be exactly one. The runner then shuts
down and removes every process, PTY, port, temporary file, and isolated state
resource it owns. `make e2e-historical` is the single manual entry point and
must return nonzero when the current binary exhibits the known failure.

**Release bar** — The slice is accepted only when all of the following hold:

- The normal production binary and production REST reconcile/detail path are
  exercised; no test-only application path or production virtual clock is used.
- The checked-in scenario fails on the current broken binary for the reproduced
  reason. A test that never goes red is not ready for review or release gating.
- Literal fixture stimuli preserve a clearly fresh source timestamp and a clearly
  historical source timestamp. Expected visibility and count are authored
  independently and are not calculated through production mapper, reducer,
  timestamp, publication, or classification code.
- Fixture evidence proves both detail responses were served, and the PTY's fresh
  detail marker proves the metadata-only detail path was processed before final
  assertions run.
- Final PTY evidence shows the fresh session, excludes the historical session,
  and reports exactly one live session in the default 15-minute view.
- Synchronization uses observable barriers and bounded deadlines. A timeout,
  unexpected request, process failure, assertion failure, or cleanup failure is
  a test failure.
- The runner never reads or modifies the user's live OpenCode or Claude state,
  settings, sessions, sockets, ports, or credentials.
- Durable pre-fix red evidence is retained. This run intentionally stops before
  the production fix; a later fix run owns the green proof and three-clean-run
  confirmation. No harness generalization is included without a second scenario
  that earns it.

**Deferral posture** — Everything outside the exact historical-session workflow
is deferred. This run does not certify real OpenCode wire compatibility, automate
a real isolated OpenCode server, pin upstream versions, or certify Claude. It
does not add permission/needs-you behavior, subagents, terminal/completed state,
running-to-completed transitions, heartbeat leases or expiry, replay/order or
duplicate-event matrices, metadata-after-completion, REST/SSE failure and
recovery, service restart, source-process death, boundary equality, metadata
display accuracy beyond the processing marker, large inventories, screenshots,
SIGTERM behavior, cross-platform PTYs, a scenario DSL, a shared fixture library,
or a broad evidence/report schema. The existing real-service reproduction remains
incident evidence, not an automated release claim. Re-enter real compatibility
work when the release intends to claim a pinned OpenCode or Claude integration;
re-enter shared harness design only when a second valuable scenario demonstrates
a concrete common abstraction. The Makefile command is manual release gating,
not new CI infrastructure.

## Run Controls

- **Milestone:** M1 — one release-blocking regression slice.
- **Advisor:** `sol`, persistent session `ses_f4c36b2ddffenAx9K2WC3CNGwC`.
- **Runner:** `coder`, owner of the refine loop and task gate report.
- **Implementer:** `muse`, limited to the bounded runner and literal fixture.
- **Reviewer:** `luna-high`, independent from implementation.
- **Bookkeeper:** `clerk`, owner of persistent run records and commit verification.
- **Branch:** `feat/agentgrid-e2e-80-20`.
- **Commit policy:** after a passing gate, the runner commits only the contract
  owns-list, gate report, and deferred record; no broad staging.
- **Milestone exit:** the regression test has durable pre-fix red evidence, the
  manual Makefile command is executable, its reviewed commit is present on the
  run branch, and the advisor signs off. The harness task does not combine the
  production freshness fix or post-fix green proof into this run.

## Finding Disposition

- **Correct now** — any defect that prevents the current binary from reproducing
  the known failure, allows the historical session to appear or count as live
  after detail processing, permits the oracle to derive truth from production
  logic, touches user state, leaves owned resources behind, or adds unapproved
  scope.
- **Preserve foundation** — retain only the minimal seams required for literal
  fixture responses, observable request/render barriers, independent assertions,
  fixed-PTY capture, bounded failure, and cleanup. Do not generalize them into a
  framework.
- **Defer with trigger** — record a bounded concern in `deferred.md` only when it
  names the scenario, consequence, current assumption, and the release claim or
  second scenario that would promote it.
- **Reject** — reject broad certification infrastructure, speculative protocol
  coverage, alternate architecture preferences, and scenario-free hardening that
  do not affect this regression slice.

Frequency alone does not change disposition. Evidence that the literal fixture
cannot satisfy the production client's minimal supported startup/reconcile wire
shape is a scoping escalation, not permission to build a general OpenCode
simulator.

**Amendment** — Material changes to the supported workflow, release-blocking
oracle, isolation posture, red-before-green requirement, milestone boundary, or
deferrals require user approval and a `decisions.md` entry naming affected tasks
and deferrals.
