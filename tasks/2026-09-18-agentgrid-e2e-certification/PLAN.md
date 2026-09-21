# Agentgrid E2E 80/20 Certification

status: active
touches: none (temporary local processes, ports, PTYs, and files owned by the runner)
operates in: source

## Goal

Check in one failing production-binary certification test for the historical
session regression. The test must exercise the actual OpenCode REST reconcile /
detail path, observe the production TUI in a fixed PTY, and use an independent
oracle to prove that metadata observation cannot make an old session live.

## Run configuration

- **Advisor:** `sol` — persistent session `ses_f4c36b2ddffenAx9K2WC3CNGwC`.
- **Runner:** `coder` — executes the refine loop and owns the task gate report.
- **Implementer:** `muse` — focused implementation of the bounded runner/fixture.
- **Reviewer:** `luna-high` — independent review; never the implementer.
- **Bookkeeper:** `clerk` — persistent record/state/commit verifier.
- **Branch:** `feat/agentgrid-e2e-80-20`.
- **Commit policy:** reviewed task runner commits only the contract owns-list,
  gate report, and deferred record on pass; no broad staging.

## Delivery profile

`tasks/2026-09-18-agentgrid-e2e-certification/delivery-profile.md`, version 2.
The profile is drafted by the advisor from the supplied design and requires no
new external integration claim beyond the exact regression scenario.

## Milestones

### M1 — One release-blocking regression slice

Deliver one standalone runner and literal fixture plus a `make e2e-historical`
manual entry point. It launches the production
binary in a fixed-size PTY with isolated state, serves the minimum OpenCode
REST/SSE wire, proves the detail response was rendered, and asserts fresh
visibility, historical absence, and live count. The current broken binary must
fail before any fix; the task is not complete if it only passes.

**Milestone exit:** T01 is gated, its commit is present on this branch, the red
pre-fix evidence is durable, the Makefile command is executable, and Sol signs
off. The production fix and green proof are explicitly outside this run.

## Decomposition

| id | task | depends on | topology | gate |
|---|---|---|---|---|
| T01 | Add the failing production-binary certification gate and manual Makefile command | none | single pipeline task | report-only refine-loop, max 2 passes |

## Out of scope for this run

- Full hybrid certification framework or scenario DSL.
- Real isolated OpenCode server automation and version matrix.
- Claude hooks, permissions, subagents, replay/order matrices, restart/fault
  recovery, lease-expiry timing, boundary-equality testing, screenshots, and
  broad evidence/report schemas.
- Fixing the production freshness bug; a later run owns the green proof.

## Run log

| Date | Event | Stage | Milestone | Session |
|---|---|---|---|---|
| 2026-09-18 | Run initialized; source branch created; scoping started | scoping | M1 | current |
| 2026-09-18 | Session started; bindings verified | scoping | M1 | current |
| 2026-09-18 | User approved delivery profile v2; advisor signed off scoping | decomposition | M1 | current |
| 2026-09-18 | State rebuilt; T01 execution beginning | execution | M1 | current |
| 2026-09-18 | Escalation T01 opened; brief recorded in gates/T01-report.md | escalation | M1 | current |
| 2026-09-18 | Escalation T01 closed; rerun with different binding | execution | M1 | current |
| 2026-09-18 | Escalation T01 opened; causal-path brief recorded in gates/T01-causal-escalation.md | escalation | M1 | current |

## Next action

Send advisor the causal-path brief.
