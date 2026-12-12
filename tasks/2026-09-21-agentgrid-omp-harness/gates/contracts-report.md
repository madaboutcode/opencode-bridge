# Contract Review Gate — agentgrid omp harness

**Gate** — contract authoring/review before advisor Review Frames  
**Reviewer** — `Architect.ContractReviewerLunaHigh` (distinct `luna-high` binding)  
**Architect** — `Architect` (`sol-high` role)  
**Delivery profile** — version 1  
**Review scope** — document and production-structure inspection only; no build, test, formatter, linter, runtime, or source-execution claim  
**Passes used** — 3 full-set passes plus 1 fresh superseding T04-v2 review
**Final verdict** — **PASS**

## Reviewed authority

- `tasks/2026-09-21-agentgrid-omp-harness/{decomposition.md,PLAN.md,spec-delta.md,decisions.md,delivery-profile.md}` including the approved stable T4A correction.
- Repository and dashboard `CLAUDE.md` conventions.
- `docs/specs/dashboard/omp.md` R18–R24.1 and referenced `overview.md`, `client.md`, `visuals.md`, `layout.md`, `interactions.md`, and `claude.md` precedent.
- Relevant production structure: relay/protocol evidence; Claude listener/adapter precedents; `adapter.rs`; `health.rs`; `main.rs`; `mosaic/mod.rs`; project identity; and `session_state/{events,machine,registry,publication}.rs` plus focused existing tests.

## Current contract versions

| Contract | Version | Current review verdict |
|---|---:|---|
| T00 — QA plan | 1 | PASS |
| T01 — relay fold/checkpoint/raw | 2 | PASS |
| T02 — socket path/safety | 1 | PASS |
| T03 — ingress/wire | 3 | PASS |
| T04 — lifecycle/tombstones | 2 | PASS — superseding narrow review |
| T04A — atomic shared checkpoint | 2 | PASS |
| T05 — mapper/adapter | 3 | PASS |
| T06 — health | 2 | PASS |
| T07 — runtime wiring | 2 | PASS |
| T08 — header | 1 | PASS |
| T09 — committed omp tests | 3 | PASS |
| T10 — live smoke | 2 | PASS |
| T11 — design/protocol prose | 2 | PASS |
| T12 — final verification | 2 | PASS |

All non-T04 contracts retain their recorded advisor seals. T04 v2 has passed the fresh independent contract review, but its untouched Review Frame still says version 1 and awaits advisor replacement/explicit v2 sealing.

## Pass 1 findings and dispositions

### F1 — HIGH — checkpoint freshness and atomic publication seam

**Finding** — T05 v1 required an unchanged checkpoint to advance receipt freshness with `EventCause::ExternalObservation`, but the existing shared canonical event/reducer contract did not support that behavior and T05 could not alter shared core. Its `Vec<CanonicalEvent>` shape also lacked one atomic checkpoint publication boundary.

**Disposition** — **Correct now.** Escalated under PLAN's spec-conflict rule. The advisor rejected an adapter-side freshness override. The conductor recorded and approved stable T4A in `decisions.md`, corrected PLAN/decomposition boundaries and dependencies, and retained core-only W/Stale/Unknown ownership. T04A v1 now specifies one provider-neutral `SessionCheckpointObserved` event with explicit receipt freshness, atomic neutral-field replacement/file clear, existing bounds, and unchanged `PublicationShell`. T05 v2 maps each checkpoint to exactly that one event and has no Vec/partial handoff or second freshness model.

**Pass-2 result** — corrected; no residual.

### F2 — MEDIUM — hello model optionality mismatch

**Finding** — T03 v1 declared `OmpHello.model: Option<String>` while authoritative PLAN/T01 wire state requires `String`.

**Disposition** — **Correct now.** T03 v2 uses required `String`, aligning relay, decoder, and mapper semantics.

**Pass-2 result** — corrected; no residual.

### F3 — MEDIUM — ingress/core channel seam ambiguity

**Finding** — T03 named a bounded listener sender while T05/T07 did not fully state its type or distinguish it from `HarnessAdapter`'s existing unbounded core sink.

**Disposition** — **Correct now.** T03/T05/T07 v2 define a separate 32-slot bounded Tokio `mpsc::Sender/Receiver<ReceivedRecord>` for listener backpressure and retain the exact existing `UnboundedSender<SessionEvent>` core sink. The contracts explicitly state that the current core sink reports receiver closure, not saturation, and forbid an extra queue or invented bounded core seam.

**Pass-2 result** — corrected; no residual.

## Additional authority-alignment corrections

- **T01 v2** — relay owns large-body stripping only; it forwards every observed open-tool fact and does not enforce/claim the shared 64-open-tool capacity. T04A/shared `SessionMachine` owns 65th-tool refusal; T05 revalidates content.
- **T06 v2** — omp health is internal to the TUI header for this run. Existing `agentgrid --json` DTO/comparable schema, enum text, serialization, and update behavior remain unchanged; fixture edits are construction-only.
- **T09 v3/T10/T11/T12 v2** — dependencies/evidence/audits include stable T4A and preserve sole omp-test ownership, honest Rust-receiver versus T01/G1 TypeScript-producer proof boundaries, live atomic-checkpoint evidence, as-built prose traceability, and final G3A/G8 checks.

## Coverage verdicts

### Boundaries — PASS

- Fourteen contracts exist because corrected authority inserted stable T4A without renumbering T00–T12.
- Exclusive write trees do not overlap semantically.
- T09 alone creates new committed omp-specific tests/test files.
- T04A changes only existing provider-neutral shared-core files/tests and changes no publication API.
- T06 owns only the `main.rs` health-channel destructuring hunk; T07 follows serially and owns only runtime wiring/shutdown plus the `lib.rs` module line.
- T08 is limited to the mosaic header hunk.
- T10 removes all throwaways and leaves no owned files.
- T11 is prose-only in exactly two Markdown files.
- T12 owns no files.

### Dependencies and gates — PASS

The corrected graph is acyclic and complete: T00/T01 entry; T02→T03→T04; T00→T04A; T04+T04A+G0→T05; T00→T06→T07/T08; T03/T04/T04A/T05/T07/T08→T09; integration→T10→T11→T12. G0–G8 plus G3A evidence is named by its owning contract. T06/T07 `main.rs` ownership is strictly serialized.

### Behavior — PASS

The contracts collectively and self-containedly assign R18–R24.1: opt-in/off behavior; socket precedence/safety; four-class bounded ingress with required open-turn/tool start facts and no timestamp synthesis; hello admission and owner fencing; checkpoint gate; silent disconnect/owner-only exactly-once Gone; tombstones/LRU/fresh re-admission; one atomic T4A checkpoint with exact owned-field replacement/clear semantics, receipt freshness, file clear, and unrelated-state preservation; T05 checkpoint→hello model/title resolution; full raw mapping/drop/no-fabrication/no-linkage matrix; bound ownership; independent health/header behavior; restart/reconnect/late-attach exact recovery/loss limits; honest producer/receiver evidence boundaries; real TUI evidence; prose audit; and final toolchain gate.

### Implementability — PASS

Pass 3 found the current contracts behaviorally self-contained for an implementer receiving its contract plus delivery profile v1 and repository source. Skeletons/procedures identify required symbols, ownership, failures, must-not rules, focused evidence, and one-task commit instructions. T00/T10/T11/T12 use ordered document/verification procedures rather than fake code skeletons.

## Pass 2

The same independent reviewer re-read the corrected authority and all current contracts, verified every pass-1 correction, and performed one fresh structural scan. It reported **PASS for every contract**, no dependency cycle, no boundary overlap, complete R18–R24.1/T4A coverage, and **no new consequential finding**.

## Advisor-requested bounded corrections and Pass 3

After Pass 2, the advisor withheld sealing for three bounded corrections:

1. **T03 v3** now requires every checkpoint tool's start fact, requires a turn start when `turn_open=true`, drops an invalid checkpoint whole/category-only, and forbids synthesized start timestamps.
2. **T04A v2 / T05 v3** now define exact checkpoint-owned replacement: empty tools/actions clear stale collections; absent prompt/final text clear; model/title resolve checkpoint first then admitted hello (required hello model; no title anywhere clears); owned facts never use `Keep`; routing/identity/attention/unrelated state is preserved.
3. **T09 v3** limits Rust suites to receiver gating/handling and cites accepted T01/G1 capture—not a Rust fixture—as proof of TypeScript initial/reconnect hello→exactly-one-checkpoint emission.

The same `Architect.ContractReviewerLunaHigh` instance re-read these four corrected contracts in all-14-contract context. Pass 3 reported no finding, **PASS for every contract and overall PASS**, and confirmed prior boundary/dependency/R18–R24.1/T4A coverage remains valid.

## Superseding T04 v2 disconnect-seam review

**Authority correction** — `decisions.md` records the advisor's DECOMPOSITION FLAW disposition: remove T04's unreachable physical-liveness state/API because T03 emits no connection-close record and T05 has no disconnect consumer. Silent close therefore makes no T04 call or mutation; current-owner bye is determined by ownership plus tombstone state.

**Contract correction** — T04 v2 removes the `live` field, `on_disconnect`, and `is_owner`; preserves hello admission/fence, checkpoint/first-state-changing publication gate, old-owner drops, owner-only exactly-once Gone, fresh re-admission, 1,024-retired-id LRU/no age cap, and capacity separation; forbids a hidden/fifth disconnect ingress seam. The existing version-1 Review Frame text remains untouched pending advisor replacement, as instructed.

**Fresh reviewer** — `Architect.T04V2ContractReviewer`, registered `luna-high`, exact binding `openai-codex/gpt-5.6-luna:xhigh`; static contract/relevant-structure review only.

**Reviewer result** — **PASS**, no findings and no correction pass required. The reviewer confirmed no physical-liveness or duplicate owner-query API remains; silent close has no record/call/mutation/terminal/timer; core alone ages prior publication; bye terminality uses owner+tombstone state; all retained T04 boundaries, dependencies, transitions, capacities, evidence, and one-task commit instruction conform.

**Unresolved contract risk** — none. A future internal disconnect control record would cross T03/T04/T05 and require a coordinated authority/contract revision; current authority explicitly forbids that seam. No execution validation was performed, by scope.

## Deferred, skipped, residual, and contested findings

- **Deferred** — none.
- **Skipped below depth line** — none recorded.
- **Residual above depth line** — none.
- **Contested disposition/profile challenge** — none after the advisor-approved T4A correction.

## Gate decision

**PASS — current contract versions listed above have no unresolved consequential contract-review finding.** Review is limited to document and production-structure inspection. T04 v2 remains intentionally unsealed only because its version-1 Review Frame awaits advisor replacement and explicit v2 sealing; this is not a contract-review defect.
