# T12 — Final repository verification

**Contract version** — 2

**Context** — goal: issue the final G8 verdict after all code, tests, smoke, and prose are integrated · who uses it: conductor/release decision · scale: full workspace plus complete R18–R24.1 checklist · criticality: final release gate, no owned files

**Source authority** — corrected `PLAN.md` §§10–14, especially T4A/T12/G3A/G8/acceptance; accepted T00 QA plan; current T1–T11 plus T4A gate evidence; `docs/specs/dashboard/omp.md` R18–R24.1; delivery profile v1.

**Production reference** — fully integrated T11 repository. Verification observes actual commands/artifacts; it does not modify them.

**Delivery profile** — run `delivery-profile.md` version 1

**Boundaries** — owns no files and performs no edits. Conductor writes the separate run gate record outside this worker's task branch according to orchestration policy.

**Conventions** — run repository commands exactly from root; formatting check is read-only; failure is reported, never auto-fixed in verification task; claims match observed outputs.

**Skills to read and apply** — `code-quality`

**Gate** — artifact-read (bare final evidence)

**Dependencies** — T11 and all prior integrations/gates

## File tree

```text
# none
```

## Ordered procedure

1. Confirm integration contains one accepted commit for every task T00–T12 plus stable T04A in dependency order and no unresolved gate residual.
2. Run `make build` and record exit/result.
3. Run `make test` and record exit/result, including focused omp suites.
4. Run `make clippy` and record exit/result.
5. Run `make fmt` (read-only check per repository command) and record exit/result.
6. Audit `omp/DESIGN.md` CONTRACT/component claims against implemented omp module CONTRACT blocks and T4A's provider-neutral checkpoint CONTRACT, plus R18–R24.1; audit PROTOCOL four-class/recovery contract against relay/wire.
7. Walk every PLAN §14 checkbox with specific prior/current evidence: R18; R19; R20–20.1; R21–21.1; T4A/G3A atomic receipt-freshness; R22–22.2; R23 bound ownership/isolation; R24–24.1; clean cutover.
8. Verify ownership invariants: T4A changed only existing provider-neutral shared test files and no publication API; only T9 added committed omp-specific tests/test files; T6/T7 main hunks are distinct/serialized; T10 throwaways absent; T11 prose-only; no frozen spec/historical diagram changes.
9. Issue explicit G8 PASS only if every command and checklist row passes; otherwise FAIL with exact failing evidence and owner, without modifying files.

## Behavioral contract

- Commands execute against the same fully integrated tree and all must exit successfully.
- CONTRACT/spec audit must find no behavior beyond or below R18–R24.1, no raw harness leakage, no adapter freshness override, and only the approved T4A atomic checkpoint extension to shared reducer behavior.
- Acceptance must preserve exact recovery distinction: folded current state restored, missed history not replayed; current-turn file loss; process-scoped tombstone limitation.
- Any non-deferrable defect from delivery profile is failure. A documented accepted limitation is not failure unless implementation exceeds its stated loss/consequence.
- T12 never repairs, formats, stages, commits file content, or weakens a check.

## Expected failures

Any command nonzero, dirty formatting, missing/failed focused suite, CONTRACT/spec mismatch, ownership overlap, leftover throwaway, frozen-spec edit, fabricated behavior, or unresolved consequential gate finding yields G8 FAIL. Report first and all discovered failures; do not rerun to mask them after edits because edits are forbidden.

## Must not

- No file ownership, edits, generated artifacts retained, fixups, format-fix, dependency changes, spec changes, or new tests.
- Do not claim live scenarios beyond T10 evidence or green checks not actually run.
- Do not reduce the acceptance checklist or accept a partial pass.

## Acceptance evidence

Final evidence contains command invocations/exits, focused suite inclusion, CONTRACT↔spec matrix, completed PLAN §14 checklist, ownership audit, and explicit G8 PASS/FAIL. Repository remains byte-for-byte unchanged by T12 aside from transient ignored build outputs.

## One-task commit instruction

T12 owns no files. If conductor policy requires one commit per accepted task, create a single gated **empty** T12 verification commit only after explicit G8 PASS; never stage build output or reports on the worker branch.

## Review Frame

**As of:** contract version 2

**Context:** Final no-edit repository and acceptance gate.

**Expectations:** Require all four root commands green, complete CONTRACT/spec and PLAN §14 evidence, T4A and ownership audits, accepted-limit fidelity, no residual findings or throwaways, and an explicit honest PASS/FAIL without repairs.

**Depth:** Exhaustive release review because any missed non-deferrable or ungrounded green claim invalidates delivery.

## Implementation gate criteria

- Exact full command set and complete checklist.
- Evidence-backed explicit verdict.
- Zero owned-file changes.
