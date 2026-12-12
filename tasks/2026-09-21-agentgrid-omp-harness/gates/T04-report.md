# T04 — gate report

**Conformance:** yes — the reviewer's own verdict, verbatim: "PASS — clean; state.rs conforms to sealed T04 v1 contract and implementation gate criteria." Its finding list is empty across all four profile buckets, its dispositions are "No Correct now, Preserve foundation, Defer with trigger, or Reject findings.", and its evidence is: reviewed the complete 395-line `state.rs` against the sealed contract and `docs/specs/dashboard/omp.md` R20–R21.1; isolated rustc compilation passed; scoped smoke walkthrough passed for admission, same-owner refresh, ownership transfer/fencing, checkpoint and first-state-changing-raw publication gates, stale-owner drops, silent disconnect, bye terminality, tombstone blocking, fresh re-admission, and 1,025-entry LRU eviction.
**Calibration:** delivery profile version 1 (approved 2026-09-22) · contract version 1 · Review Frame version 1 ("As of: contract version 1") — frame checked before coding: contract and Review Frame agree.
**Passes:** 1. Pass 1 was clean — nothing above the depth line — so the loop stopped there by design; no pass 2, no third pass.
**Residuals:** none.
**Deferred:** none. `tasks/2026-09-21-agentgrid-omp-harness/deferred.md` is byte-identical to its pre-task state and was not staged: no finding was raised, so a deferral record would be a placeholder, and the profile's deferral posture requires a concrete bounded scenario, consequence, assumption, and promotion trigger before anything is appended.
**Skipped:** none — no finding was raised, so no item sits below the depth line.
**Challenges / contested dispositions:** none. The reviewer raised no challenge to delivery-profile v1 or to the Review Frame, and there is no contested classification to preserve.

## Reviewer identity and binding

| | |
|---|---|
| Reviewer | `T4Implementer.T04ReviewerLunaHigh` — agent `luna-high`, spawned before any code was written (transcript `history://T4Implementer.T04ReviewerLunaHigh`) |
| Reviewer-reported route | "session reports `openai-codex/gpt-5.6-luna`"; "registered `luna-high` route is `openai-codex/gpt-5.6-luna:xhigh`" |
| Implementer | `T4Implementer` — `deepseek-flash`, a distinct agent instance from the reviewer; it never reviewed its own work |
| Lens | `code-quality`, read and applied by the reviewer before reviewing |
| Binding sources given | the contract file path and the delivery-profile path only — no re-inlined text, no suspected defects, no checklist, no leading questions |
| Workspace | `/Users/ajeesh/Library/Application Support/workspace-manager/79671c27-omp-t4`, branch `omp-t4`, base tip `a144a15` |
| Commands | none project-wide; the reviewer's own isolated compilation and smoke run were scoped to `state.rs` |

Order of record, stated plainly: the reviewer was spawned before coding, as the loop requires, and it produced no verdict until handover. The reviewer's route statement arrived with its handover reply, not at spawn — so the route above is quoted from the reviewer itself rather than asserted at spawn time. The registered binding `luna-high` → `openai-codex/gpt-5.6-luna:xhigh` is the run config's reviewer route; the in-session selector the reviewer can see is `openai-codex/gpt-5.6-luna`. The `xhigh` suffix is not separately exposed in-session — the same limitation the T03 report recorded for the same binding.

## Frame check, before coding

- The contract declares **contract version 1**; its Review Frame declares **"As of: contract version 1"** — they match.
- The profile the contract names is `delivery-profile.md` **version 1** (approved 2026-09-22); it was read directly by both the implementer and the reviewer.
- The contract's cited source authority, `docs/specs/dashboard/omp.md` **R20–R21.1**, was read by the implementer and by the reviewer.

## What was built

One new pure module, `crates/dashboard/src/omp/state.rs` (395 lines), plus the result enum its callers switch on. It owns the lifecycle partition only — who owns an id, whether that owner's publication gate has opened, whether the session is still live, and which ids are retired — and it maps nothing, projects nothing, and holds no wire type. The omp module is not wired into the crate yet (T07 owns runtime wiring), so this module is not compiled by the crate's own build.

The state partition is exactly the contract's: `OmpSessionState { owner, published_for_owner, live }` per admitted id, `BoundedRetirementSet` for the tombstones, and typed outcomes `Admission`, `RecordGate`, `ByeGate` on `OwnerRecordKind`. No mapper conditional absorbed any of these decisions.

Four readings worth preserving, because a later reader must be able to audit them:

1. **`live` is cleared by disconnect and required by bye.** R21 emits exactly one `Gone` "if and only if a valid `session_bye` arrives on the session's current owning connection while the session is live", and says a connection closing "publishes nothing and claims nothing". So a bye arriving after that connection closed drops instead of emitting a terminal. The contract's "retains last ownership/published state" is met independently: ownership, the publication gate, and the last published facts all survive the close, and `is_owner` keeps reading true for the closed owner.
2. **Re-admission removes the tombstone rather than touching it** (the contract's "removes/touches"). An id that is live again is not retired, so the module holds one invariant — an id is live or retired, never both — asserted in debug builds at both transitions. LRU order still follows use: an id re-admitted and retired again is stamped at the most-recently-used end, not at its old position.
3. **A checkpoint arriving after the gate is open applies** — receipt order alone, with no special case for a second checkpoint.
4. **A non-state-changing raw under a closed gate is returned as `HoldUntilPublishGate` and mutates nothing.** The module buffers nothing, so a held record can never be applied later by this module; there is no path from `HoldUntilPublishGate` to a late `Apply`.

## Evidence

Scoped to this change; no project-wide command was run, and no test was committed (the contract forbids one).

- **Throwaway pure walkthrough** (`tmp/t04-walkthrough/`, removed before staging): compiles this exact file verbatim via `#[path]` against a stub `ConnId` standing in for T03's `wire` module. **69 checks pass in both debug and release**, covering: fence-at-hello (first hello, repeat hello without duplication, transfer with the old owner's checkpoint/state-changing/non-changing records all dropping, gate reset for the new owner, the old owner's late bye dropping); the checkpoint gate and the first-live fallback for an id whose checkpoint never came; a held non-changing raw before the gate and receipt-order application once open; unknown ids; silent close (ownership and gate retained, no terminal, no tombstone, and a bye after the close emitting nothing); owner, non-owner and duplicate bye with exactly-once `Gone` advice; tombstone blocking of all three record kinds and of a bye; fresh re-admission with a closed gate; the 1,025-entry bound with oldest-first eviction, the still-retained neighbours, and the re-retirement LRU refresh; and totality on an empty id.
- **The module's own internal asserts were live during that run** (debug build): the live/retired disjointness invariant and the retirement bound held across every transition — no assert fired.
- **`cargo clippy --all-targets -- -D warnings`** clean on the harness that compiles this file, and **`rustfmt --check --edition 2021`** clean on `state.rs`. Both are scoped to this file, not the workspace.

## Findings and dispositions

None. The reviewer returned an empty finding list: no `Correct now`, no `Preserve foundation`, no `Defer with trigger`, no `Reject`. There is therefore no triage to audit and no reading whose remedy timing was contested. Because pass 1 was clean and nothing sat above the depth line, the single pass is the whole loop — the cap was never approached.

## Commit

One commit on branch `omp-t4`: `T04: add omp lifecycle registry`. Staged files: `crates/dashboard/src/omp/state.rs` and this report. Nothing else was staged, and no copied workspace dirt (the modified `docs/specs/*`, `PLAN.md`, `decisions.md`, and the untracked OAuth docs and spike files that arrived with the workspace) was touched or staged.

`deferred.md` is **not** in the commit because it did not change: with no finding deferred, its "No findings deferred yet" text is still exact, and an unchanged file is not part of a change. The contract's one-task instruction ("commit only `state.rs`") is therefore satisfied in the only way that has content — `state.rs` is the sole implementation artifact — with this report added because the gate is report-only and the report is the gate's own product.

The commit hash is deliberately absent: this report is committed as written and is never edited afterwards, so it cannot name its own commit. **Bookkeeper reconciliation is pending.**

Throwaways were removed before staging: `tmp/t04-walkthrough/` (gitignored, never staged).
