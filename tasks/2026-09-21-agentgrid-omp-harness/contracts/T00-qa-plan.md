# T00 — Regenerate omp QA plan

**Contract version** — 1

**Context** — goal: replace the run-local QA plan with requirement-traceable functional cases for the recovery-checkpoint-plus-raw contract · who uses it: T2–T9 implementers/reviewers and G0/G6/G8 gate owners · scale: all R18–R24.1 ordinary, boundary, and failure scenarios · criticality: release-gating, reversible prose only

**Source authority** — `tasks/2026-09-21-agentgrid-omp-harness/PLAN.md` §§1–3, 11 T0, 12 G0, 14; `tasks/2026-09-21-agentgrid-omp-harness/spec-delta.md` recovery-checkpoint amendment; `docs/specs/dashboard/omp.md` R18–R24.1. Earlier thin-relay text and the historical diagram are superseded.

**Production reference** — document-only task; expected terms and shared behavior align with `docs/specs/dashboard/{overview,client,visuals,layout,interactions}.md` at revision `00dc226048ca2f072f10b3dcf1fe49edb2fa7aed`.

**Delivery profile** — `tasks/2026-09-21-agentgrid-omp-harness/delivery-profile.md` version 1

**Boundaries** — owns: `tasks/2026-09-21-agentgrid-omp-harness/qa-plan-omp.md` in full · must not touch: specs, plan/decomposition/profile, production, tests, contracts, or any other run document

**Conventions** — apply `skill://writing-qa-plan`: cases state externally observable setup/action/outcome, use stable requirement IDs, cover boundaries and failures without prescribing implementation. R-numbers are stable and must not be renumbered.

**Skills to read and apply** — `writing-qa-plan`, `code-quality`

**Gate** — report-only (refine-loop)

**Dependencies** — none

## File tree

```text
tasks/2026-09-21-agentgrid-omp-harness/qa-plan-omp.md
```

## Ordered procedure

1. Overwrite any prior QA plan; state recovery-checkpoint amendment authority and a requirement-to-case index for every R18–R24.1.
2. Define fixtures for extension absent, one/two relay invocations, owning/fenced connections, restart, tombstone, malformed/oversized/slow clients, narrow/wide terminal, and shared other-harness activity.
3. Specify cases for all four line classes and every mapped and dropped raw kind.
4. Specify admission, ownership, disconnect/bye, tombstone/re-admission, bounds/isolation, health/header, restart/reconnect/late-attach, child independence, and exact-loss scenarios.
5. For each case identify the owning requirement and observable acceptance evidence; do not encode Rust/TypeScript function names or test-framework mechanics.
6. End with a coverage matrix showing no uncovered R-number or PLAN §14 clause.

## Behavioral contract

- **R18** — prove no-extension means no omp session, `omp-off`, unchanged other harnesses, and no omp configuration writes.
- **R19** — cover identical relay/listener path precedence; no implicit `/tmp`; UTF-8 JSONL; multiplex isolation; hello → exactly one neutral checkpoint immediately → live raw → owner bye; disconnected folding; 10-second retry; no queue, replay, backfill, periodic snapshot, heartbeat, attention, or display rendering.
- **R20/R20.1** — empty/oversized/missing identity fields and pre-hello checkpoint/raw/bye are category-only drops; receipt order wins; later hello fences old owner immediately; hello alone publishes nothing; checkpoint, or first state-changing live event when absent, is one whole-state upsert; same-owner repeat hello does not duplicate.
- **R21/R21.1** — silent close emits no `Gone`; current-owner valid bye emits exactly one; wrong-owner/duplicate/unknown/post-tombstone lines do nothing; retained tombstone blocks checkpoint/raw/bye; new hello re-admits fresh and remains gated; 1,024-retired LRU/no age cap; restart clears tombstones and a still-live extension restores its fold.
- **R22/R22.1** — checkpoint restores open turn/tools, 16 actions, usage, prompt, text, model/title, establishes epoch, advances receipt freshness even if visibly unchanged, carries no files; raw cases cover `turn_start`, `turn_end`, `message_start`, `message_end`, `before_agent_start`, `input`, `tool_call` fragment join, `tool_execution_start`, `tool_execution_end`, `before_provider_request` model-only; source timestamps never order; core alone ages silence.
- **R22.2** — approval events, null-id agent lifecycle, `message_update`, `tool_execution_update`, bodies, costs, thinking, signatures, images, system prompts, and unknown kinds never change visible state or create Permission/Question/subagent identity. Assert parent field absence, not null; children are independent tiles; `task` is generic call/action/close only.
- **R23** — exercise exact 64 KiB line, 30-second per-line idle, 32-connection, 128-byte relay-id, 4096-byte cwd, 500-character, 16-action (17th drops oldest), one-primary-file-per-turn, 64-open-tool and 1,024-live-session boundaries and specified reject/drop/close behavior; one bad client and omp failure do not damage peers/process/other harnesses; non-socket endpoint is never removed.
- **R24/R24.1** — cover independent `omp`/`omp-off` pair and atomic narrow omission; reconnect/restart/late attach restore folded current state but never history; current-turn file observations may be lost while folded usage/prompt/text/actions/tools restore; tombstone eviction/process restart can re-admit with no continuity.

## Expected failures

- Missing required case or untraceable requirement is a G0 failure.
- Any expected result that fabricates attention, approval, identity, parentage, completion, replay, or history is a release failure.
- Any case that treats accepted limitations as promised recovery is invalid and must be corrected.

## Must not

- Do not edit `docs/specs/**`, production, test files, or other run documents.
- Do not use the superseded thin-relay amendment or historical diagram as current authority.
- Do not prescribe implementation APIs, add unsupported behavior, or claim execution evidence.
- Do not create committed tests; T9 is sole owner.

## Acceptance evidence

- Document inspection shows a traceability row for every R18–R24.1 and PLAN §14 item.
- Cases explicitly include initial/reconnect/restart checkpoint restore, no history replay, mid-turn file loss limit, no-fabrication, and no-linkage.
- `git diff --name-only` for the task lists only `qa-plan-omp.md`; no test/build command is required for this prose task.

## One-task commit instruction

After its reviewer gate passes, commit only `qa-plan-omp.md` in the single T00 commit; do not include contracts, gate reports, or unrelated changes.

## Review Frame

**As of:** contract version 1

**Context:** Functional authority for all later implementation and gates.

**Expectations:** Trace every R18–R24.1 and PLAN §14 behavior, boundary, failure, recovery/loss limit, no-fabrication rule, and no-linkage rule to observable cases without prescribing internals.

**Depth:** Deep document review because an omitted or superseded case would weaken every downstream gate.

## Implementation gate criteria

- **Procedure conformance** — output follows the ordered procedure and owns exactly one file.
- **Behavioral completeness** — every listed scenario and failure is represented, not merely cited.
- **No structural additions** — no production/test/spec changes.
- **Evidence honesty** — review is document inspection only; no source execution claim.
