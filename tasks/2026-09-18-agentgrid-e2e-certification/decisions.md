# Decisions — agentgrid-e2e-certification

## 2026-09-18 — 80/20 first milestone

**Considered:** full hybrid certification platform, real isolated OpenCode
automation first, or one deterministic production-binary regression slice.

**Chosen:** one deterministic REST reconcile/detail slice first.

**Why:** it directly catches the reproduced defect with the least infrastructure,
while preserving the production binary, real PTY, literal wire input, and an
independent oracle. The real-service lane and broader framework remain possible
after a second scenario demonstrates a shared abstraction.

**Limitations:** this milestone does not certify OpenCode version compatibility,
Claude hooks, recovery, replay, permissions, subagents, or lease expiry.

**Reversal:** if a literal fixture cannot satisfy the minimum supported wire
shape without reproducing production logic or if the test does not go red on
the current binary, stop and re-cut the milestone rather than adding framework
machinery.

## APPROVAL: 2026-09-18 — test-only manual gate

The user chose to keep this run **test only**: preserve the failing regression,
do not implement the production fix, and add the green fix proof in a later run.
The user also chose a manual `make` entry point rather than new CI
infrastructure. This authorizes the Makefile target as part of T01 and leaves
the production fix, post-fix green evidence, and automated CI wiring out of
scope. Reopen if the user requests the fix or if a manual command cannot be
reliably executed from a clean checkout.

## 2026-09-18 — T01 escalation disposition

**Finding:** the first runner produced valid red evidence, but its fixture sent
`session.execution.succeeded` frames to trigger detail requests. Those are
semantically meaningful events, so calling them oracle-neutral would leave the
test able to fail for the wrong cause. The nested implementer/reviewer loop also
could not start because the execution environment's subagent depth was
exhausted.

**Chosen:** rerun T01 with SSE limited to connection establishment and wait for
the actual reconcile/list/detail path. Bind `muse` and `luna-high` as sibling
top-level agents from the conductor; keep `coder` as the runner responsible for
the final report and commit aggregation.

**Why:** it preserves the contract's causal claim and independent review without
re-cutting the 80/20 task or adding fixture machinery.

**Limitations:** this is an execution-environment role override, not a new
product scope. If the immediate reconcile path cannot produce detail requests
without lifecycle events, stop and re-cut the task rather than reintroducing
semantic trigger frames.

## APPROVAL: 2026-09-18 — user approved the material posture in delivery-profile.md version 2

T01 is test-only and must preserve a failing production-binary regression; the production fix and post-fix green proof are a later run; `make e2e-historical` is the manual release-gate command; no new CI infrastructure; all other scenarios remain deferred. Advisor signed off scoping after the profile and contradictions were corrected.

## 2026-09-18 T01 escalation disposition recorded in decisions.md

remove semantically meaningful lifecycle trigger frames, run direct top-level muse implementer and luna-high reviewer as siblings, keep coder as report/commit runner, and stop if the actual reconcile/list/detail path cannot reproduce the failure
