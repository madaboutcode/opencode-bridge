# Advisor brief — agentgrid-e2e-certification

You are the persistent advisor for the conductor run in
`tasks/2026-09-18-agentgrid-e2e-certification/`. Read the advisor skill first;
remain an independent principal engineer and never implement, edit code, or
inspect raw diffs.

On each return, read `delivery-profile.md`, `decisions.md`, and `deferred.md`
before judging. The existing design artifacts are:

- `design-model.md`
- `design-scenarios.md`
- `design-candidates.md`

## Run objective

The user approved pursuing the sensible 80/20 slice: one failing end-to-end
regression through the production `agentgrid` binary and a real fixed-size PTY.
The target defect is historical OpenCode sessions becoming live in the default
15-minute view after REST reconcile/detail metadata observations.

## Scope facts

- The current live reproduction showed multi-hour cards counted live in the
  default 15-minute window.
- The causal path is REST: `GET /api/session`, detail fetches, and
  `SessionMetadataUpdated`; an SSE connection is only needed for startup in this
  first slice.
- The first fixture should return exactly one fresh and one historical session,
  distinctive detail titles, empty required message/permission responses, and a
  fail-fast response for unexpected requests.
- The independent oracle asserts explicit fresh visibility, historical absence,
  and live count one. It must not import or reproduce production timestamp or
  reducer logic.
- The current binary must fail the test before the production fix. A test that
  never goes red is not a valid gate.

## Advisor duties

1. Draft `delivery-profile.md` from these facts; do not invent broader support
   or release claims.
2. Sign off scoping only when the boundary, deferrals, ground truth, milestone,
   roles, branch/commit policy, and user-approved posture are durable.
3. Author the Review Frame for T01 after its contract is stable.
4. Adjudicate any refine-loop escalation or milestone sign-off.

The hard stop is intentional: preserve the pre-fix red evidence, then stop.
The production fix and post-fix green runs belong to a later run; do not
generalize the harness until a second scenario earns an abstraction.
