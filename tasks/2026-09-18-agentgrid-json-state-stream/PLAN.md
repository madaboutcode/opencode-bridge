# Agentgrid JSON State Stream — PLAN

status: done
touches: crates/dashboard (session-state, classification, layout, TUI adapters).
Working tree and this base branch's history are shared with two other active
conductor runs — `tasks/2026-09-10-liveness-lease/` (stage: execution, last
session 2026-09-10, its commits already sit in this branch's history) and
`tasks/2026-09-18-agentgrid-e2e-certification/` (stage: escalation, last
session 2026-09-18, an uncommitted Makefile edit and `dev/e2e/` script belong
to its paused T01). No known overlapping *write* surface with this run's
scope; coexistence relies on explicit-path commits only (no `git add -A`,
no `git commit -a`).
operates in: source
source requirements: `tasks/2026-09-18-agentgrid-json-state-stream.requirements.md`
(R1-R50, status COMPLETE — the advisor already resolved open questions; this
run does not reopen the requirements doc, only turns it into a design,
delivery profile, and implementation).

## Run configuration

- **Advisor:** `advisor` — persistent, `ask_opus` (strongest reasoning
  available in this environment; Claude Code default per the advisor skill,
  no user pick needed).
- **Runner:** `coder` — executes the refine loop per reviewed task, owns the
  task gate report and the task's commit.
- **Implementer:** `coder` — fresh spawn per task.
- **Reviewer:** `ask_opus` — fresh spawn per task, always a different agent
  instance from that task's implementer.
- **Bookkeeper:** `clerk` — persistent, named `bookkeeper`.
- **Branch:** `feat/agentgrid-json-state-stream`, created off
  `feat/agentgrid-e2e-80-20`@`bfa600b` (current tip at run start) so this run
  builds on the already-landed session-state/classification/liveness work that
  R41 requires reusing.
- **Environment note:** the concurrent e2e-certification run hit a subagent
  nesting depth limit today when its runner tried to spawn implementer and
  reviewer as its own children. To avoid repeating that failure, the
  conductor spawns each reviewed task's implementer and reviewer as top-level
  sibling agents (not as the runner's children); the runner still owns the
  refine-loop's report and commit.
- **Commit policy:** runner commits its task's contract owns-list plus the
  gate report at loop-pass; bare tasks and milestone artifacts are committed
  by the bookkeeper from explicit paths and message. No broad staging.

## Delivery profile

`tasks/2026-09-18-agentgrid-json-state-stream/delivery-profile.md` — drafted
by the advisor once scoping starts.

## Milestones

Full detail, gate evidence, and review depth per milestone:
`delivery-profile.md` (v1, user-approved). Summary:

- **M1 — Correct one-shot snapshot.** Public DTO types, `build_snapshot`
  mapping function reusing the five existing pure functions (`LiveState`,
  `reclassify`, `build_projects`, `compute_header_counts`,
  `HealthSnapshot::derive`), CLI `--json` wiring, minimal SIGINT exit (0, no
  shutdown record yet). R1-R4, R7, R13-R15, R17-R31, R40-R43, R50.
- **M2 — Emission semantics.** Change-detection engine (structural `PartialEq`
  on a volatile-field-free `StreamState`), event-loop wiring, window-boundary
  wake cadence, one required process-level wiring test. R32-R39.
- **M3 — Lifecycle and failure contract.** Startup/runtime error records,
  degradation-stays-in-health (not error), SIGINT/SIGTERM shutdown record,
  abrupt-kill tolerance, failure-injection test infrastructure. R8-R12, R49.

## Decomposition

### M1 — Correct one-shot snapshot

| id | task | depends on | topology | gate |
|---|---|---|---|---|
| T01 | Public JSON DTO types + snapshot-mapping function | none | pipeline start | gated (d137880) |
| T02 | `--json` CLI wiring, one-shot emission, process-level proof | T01 | pipeline, consumes T01 | gated (76ab7e6) |

Contracts: `contracts/T01-json-dto-and-mapping.md`,
`contracts/T02-json-cli-wiring-and-first-snapshot.md`. Both sealed,
Review Frames placed (contract version 1 each). M1 signed off, see
`gates/M1-milestone.md`.

### M2 — Emission semantics

| id | task | depends on | topology | gate |
|---|---|---|---|---|
| T03 | Split `dto.rs` into a comparable core + volatile decoration | none | pipeline start | gated (b5e7431) |
| T04 | Change-detection engine (structural PartialEq comparison) | T03 | pipeline, consumes T03 | gated (a56ea50) |
| T05 | Wire the engine into the event loop, process-level proof | T04 | pipeline, consumes T04 | gated (7ad4414) |

Contracts: `contracts/T03-comparable-core-refactor.md`,
`contracts/T04-change-detection-engine.md`,
`contracts/T05-emission-loop-wiring.md`. T03 exists because implementation
evidence (T01's DTOs already bake volatile fields into the wire types)
contradicted the profile's assumption that a comparable core was separable
for free — advisor-approved design, see `decisions.md` 2026-09-18 M2 entry.
M2 signed off, see `gates/M2-milestone.md`.

### M3 — Lifecycle and failure contract

| id | task | depends on | topology | gate |
|---|---|---|---|---|
| T06 | Failure-injection infrastructure + startup/runtime error records | none | pipeline start | gated (72c89c1) |
| T07 | Shutdown record + SIGTERM handling | T06 | pipeline, consumes T06 (sequencing only — both add a struct to dto.rs, no functional dependency) | gated (e03d13b) |

Contracts: `contracts/T06-failure-injection-and-error-records.md`,
`contracts/T07-shutdown-record-and-sigterm.md`. Both sealed, Review Frames
placed (contract version 1 each, advisor-approved as drafted). Pipeline, not
fan-out: T06 and T07 both add a new struct to `dto.rs`, a shared write
surface team-lead's scheduling rule treats as "one worker, serially." T07
also edits the exact `sink.rs` signal-handling block the T05 escalation
fixed — Conventions and Acceptance carry that fix's pattern forward
(pinned future held across the loop, 20+ consecutive clean stress runs at
gate) per the advisor's escalation close-out. M3 signed off, see
`gates/M3-milestone.md`. **This was the run's last milestone — run status
below is now `done`.**

## Run log

| date | event | stage | milestone | session |
|------|-------|-------|-----------|---------|
| 2026-09-18 | session start | scoping | | 1 |
| 2026-09-18 | decision: delivery profile approved | scoping | | 1 |
| 2026-09-18 | decision: advisor scoping sign-off | decomposition | | 1 |
| 2026-09-18 | rebuild: M1 tasks cut | execution | M1 | 1 |
| 2026-09-18 | gate T01 PASS | execution | M1 | 1 |
| 2026-09-18 | gate T02 PASS | milestone | M1 | 1 |
| 2026-09-18 | milestone M1 signed off | decomposition | M1 | 1 |
| 2026-09-18 | rebuild: M2 tasks cut | execution | M2 | 1 |
| 2026-09-18 | gate T03 PASS | execution | M2 | 1 |
| 2026-09-18 | gate T04 PASS | execution | M2 | 1 |
| 2026-09-19 | rebuild: session resumed, T05 re-executed (prior session's unwritten claims discarded) | execution | M2 | 2 |
| 2026-09-19 | gate T05 PASS | milestone | M2 | 2 |
| 2026-09-19 | milestone M2 signed off | decomposition | M2 | 2 |
| 2026-09-19 | escalation-T05: SIGINT signal-loss race, correct now, fixed (5d4c057) | escalation | M2 | 2 |
| 2026-09-19 | rebuild: M3 tasks cut (T06, T07), advisor Review Frames placed | decomposition | M3 | 2 |
| 2026-09-19 | gate T06 PASS | execution | M3 | 2 |
| 2026-09-19 | gate T07 PASS | milestone | M3 | 2 |
| 2026-09-19 | milestone M3 signed off — run complete | done | M3 | 2 |
