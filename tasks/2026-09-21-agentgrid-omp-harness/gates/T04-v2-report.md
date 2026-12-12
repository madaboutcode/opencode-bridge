# T04 v2 — gate report

**Conformance:** yes — the reviewer's own verdict, verbatim: "PASS — clean; state.rs conforms to sealed T04 v2 acceptance criteria." Its acceptance verdict was "YES — conforms to the sealed T04 v2 acceptance criteria.", its `findings` list is empty, and its four profile buckets (`correct_now`, `preserve_foundation`, `defer_with_trigger`, `reject`) are all empty. Its recorded evidence: re-read the complete final `state.rs`; confirmed lifecycle state is limited to owner, publication gate, and bounded retired-id membership/order; confirmed no physical-liveness field and no `on_disconnect` or `is_owner` API; inspected fence-at-hello, checkpoint/first-state-changing-raw publication gating, stale-owner fencing, current-owner/tombstone bye terminality, silent-close behavior, fresh re-admission, and 1,025-entry LRU eviction; ran an independent isolated `rustc` walkthrough covering those transitions and oldest-entry eviction, which passed.
**Calibration:** delivery profile version 1 (approved 2026-09-22) · contract version 2 · Review Frame version 2 ("As of: contract version 2") — frame checked before coding: contract and Review Frame agree.
**Passes:** 1. Pass 1 was clean — nothing above the depth line — so the loop stopped there by design; no pass 2, no third pass.
**Residuals:** none.
**Deferred:** none. `tasks/2026-09-21-agentgrid-omp-harness/deferred.md` is byte-identical to its pre-task state and was not staged: no finding was raised, so a deferral record would be a placeholder, and the profile's deferral posture requires a concrete bounded scenario, consequence, assumption, and promotion trigger before anything is appended.
**Skipped:** none — no finding was raised, so no item sits below the depth line.
**Challenges / contested dispositions:** none. The reviewer raised no challenge to delivery-profile v1 or to the Review Frame, and there is no contested classification to preserve.

## Reviewer identity and binding

| | |
|---|---|
| Reviewer | `T4V2Implementer.T04V2Reviewer` — agent `luna-high`, spawned before any edit was made (transcript `history://T4V2Implementer.T04V2Reviewer`) |
| Reviewer route, confirmed before editing | registered `luna-high` binding resolves to `openai-codex/gpt-5.6-luna:xhigh` — read directly from the run config (`~/.omp/agent/config.yml`, `luna: openai-codex/gpt-5.6-luna:xhigh`) against the agent definition (`~/.omp/agent/agents/luna-high.md`, `model: "@luna"`, `thinking-level: high`) before the first edit |
| Implementer | `T4V2Implementer` — `deepseek-flash`, a distinct agent instance from the reviewer; it never reviewed its own work |
| Lens | `code-quality`, read and applied by the reviewer before reviewing |
| Binding sources given | the contract file path, the delivery-profile path, and the escalation record path — no re-inlined text, no suspected defects, no checklist, no leading questions |
| Workspace | `/Users/ajeesh/Library/Application Support/workspace-manager/79671c27-omp-t4v2`, branch `omp-t4v2`, base tip `b0cb547` |
| Commands | none project-wide; the implementer's compile, clippy, and walkthrough runs were scoped to the `dashboard` library, and the reviewer's own compilation and walkthrough were scoped to `state.rs` |

Order of record, stated plainly: the reviewer was spawned before coding, as the loop requires, and it produced no verdict until handover. It went ahead and read `state.rs` on its own before the formal handover; the handover then asked it to re-read the final file from disk, which it did — its verdict names the "complete final" file. The `xhigh` suffix is confirmed from the run config, not from an in-session selector: the registered binding is `openai-codex/gpt-5.6-luna:xhigh` and the agent resolves through it.

## Frame check, before coding

- The contract declares **contract version 2**; its Review Frame declares **"As of: contract version 2"** — they match.
- The contract's version-2 text is present in the workspace as sealed source dirt (modified relative to `b0cb547`, uncommitted, and never staged or altered by this task).
- The profile the contract names is `delivery-profile.md` **version 1** (approved 2026-09-22); it was read directly by both the implementer and the reviewer.
- The escalation whose disposition drives this correction, `escalation-T04-disconnect.md`, was read by the implementer and by the reviewer: disposition **DECOMPOSITION FLAW, correct now by removing unreachable T04 physical-liveness state/API**.
- The contract's cited source authority, `docs/specs/dashboard/omp.md` **R20–R21.1**, was read by the implementer and by the reviewer.

## What was built

One superseding correction commit on `crates/dashboard/src/omp/state.rs` (32 insertions, 60 deletions; 395 → 367 lines). The prior T04 commit remains history; this commit removes only the unreachable physical-liveness state and API and adjusts the bye semantics and documentation to match.

Removed, exactly and only:

1. **`OmpSessionState::live`** — the field, its three write sites in `on_hello`, and the doc that described the disconnect transition. The struct is now `{ owner, published_for_owner }`, with a doc stating that physical connection liveness is deliberately not modeled because a silent close never reaches this module.
2. **`OmpLifecycle::on_disconnect`** — the whole method. Nothing in T03 or T05 ever called it: T03 emits only decoded `OmpIngressRecord` values and no connection-close signal, and T05 consumes only those records.
3. **`OmpLifecycle::is_owner`** — the whole method. It duplicated ownership decisions already returned by `on_hello`/`gate_record`/`on_bye` and had no caller.

Adjusted, because the removal changes what the bye test means:

- **`on_bye`** now decides on the ownership entry alone (`session.owner != owner` → `Drop`), and the doc reads "only the recorded current owner may retire the id". The exactly-once `Gone` guarantee is unchanged and still rests on owner + tombstone: the current owner's bye tombstones the id and removes the lifecycle in one step, so a duplicate, non-owner, unknown, or tombstoned bye still drops without a second terminal.
- **Module GUARANTEES** — the bye bullet drops "live" and "post-disconnect"; the former disconnect bullet is replaced by a silent-close bullet stating that a silent close reaches this module as nothing at all, because the module has no disconnect entry point, and that ownership, gate, and last published facts survive for the reconnect.
- **Documentation only** — the module header's ownership list, the `CONTRACT` citation (`hello/record gate/bye/silent close/retirement set`), the `FAILURE BEHAVIOR` "leave every session's owner and gate untouched", `Admission::NewOwner`'s "an owner that has published nothing yet", and `ByeGate::Drop`'s "an already-tombstoned id".

Two readings worth preserving, because a later reader must be able to audit them:

1. **Silent close is now the absence of a call, not a modeled state.** The approved stale-on-silence posture is met structurally: with no disconnect entry point, a closed connection cannot clear, retire, or otherwise mutate any session it owned. Ownership, the publication gate, and the last published facts persist for the reconnect that re-owns the id, and no terminal, tombstone, or timer is created. This is the smallest truthful implementation — no dead API and no fabricated event.
2. **The old-owner fence is unchanged and still exact.** A hello from another connection transfers ownership at receipt and closes the gate for the new owner; the old owner's records — including a checkpoint — drop until the new owner's own checkpoint or first state-changing raw opens it. Removing `live` did not touch this path: fencing was always decided by `owner`, and `live` only ever gated the bye.

The `live`-flavoured wording that remains in `state.rs` ("a live id is never also retired", "Live sessions and tombstones are disjoint") is the contract's own vocabulary for an admitted id, not physical liveness, and is left in sync with the contract's retirement-set bullet.

## Evidence

Scoped to this change; no project-wide command was run, and no test was committed (the contract forbids one).

- **Dead-code gate, A/B, with T07-style wiring.** `pub mod omp;` was added to `crates/dashboard/src/lib.rs` temporarily (reverted before staging; the tree shows only `state.rs` modified).
  - Control — pre-correction `state.rs`: `cargo clippy -p dashboard --lib -- -D warnings` **fails**, `error: could not compile 'dashboard' (lib) due to 1 previous error`, pointing at `dead-code` on `on_disconnect` (`state.rs:370`) and `is_owner` (`state.rs:384`). `cargo check -p dashboard --lib` reports the same as `warning: methods 'on_disconnect' and 'is_owner' are never used`.
  - Corrected — final `state.rs`: both `cargo clippy -p dashboard --lib -- -D warnings` and `cargo check -p dashboard --lib` are **clean, zero warnings**. The dead-code analysis demonstrably fires on this module under this wiring, so the clean result is evidence rather than a vacuous pass.
- **Throwaway pure walkthrough** (`crates/dashboard/src/omp/state_tests.rs` plus three stub modules for the sibling `mod.rs` test declarations; all removed before staging, never committed). `cargo test -p dashboard --lib omp::state_tests` → **5 passed; 0 failed**, and `cargo test -p dashboard --release --lib omp::state_tests` → **5 passed; 0 failed**. Coverage, all through the public API: fence-at-hello and the old-owner line (fresh admit with a closed gate; non-changing raw holds twice without mutation; checkpoint applies and opens; non-changing and state-changing apply once open; same-owner repeat refreshes membership and leaves the gate open; transfer closes the gate; the old owner's checkpoint drops after transfer; the new owner's checkpoint applies; the old owner's late state-changing raw still drops); the first-state-changing-raw fallback with no checkpoint; current-owner/non-owner/unknown/duplicate bye with exactly-once `Gone`; tombstone blocking of records and of a bye; fresh re-admission with a closed gate and no claim from the retired owner; the 1,025-entry bound with oldest-first eviction and retained neighbours; and re-retirement refreshing LRU order so the touched id survives the next eviction while the true LRU is evicted.
- **`rustfmt --check --edition 2021 crates/dashboard/src/omp/state.rs`** clean.
- **Structural confirmation.** The public surface of `state.rs` is exactly `MAX_RETIRED_IDS`, `Admission`, `RecordGate`, `ByeGate`, `OwnerRecordKind`, and `OmpLifecycle::{new, on_hello, gate_record, on_bye}`. No `live` field, no `on_disconnect`, no `is_owner` — so there is no silent-close transition left to exercise, and T03's no-close-record boundary is the evidence that silence causes no T04 call or mutation.

## Findings and dispositions

None. The reviewer returned an empty finding list: no `Correct now`, no `Preserve foundation`, no `Defer with trigger`, no `Reject`. There is therefore no triage to audit and no reading whose remedy timing was contested. Because pass 1 was clean and nothing sat above the depth line, the single pass is the whole loop — the two-pass cap was never approached. The reviewer made no changes to the file.

## Commit

One commit on branch `omp-t4v2`: `T04: remove unreachable disconnect seam`. Staged files: `crates/dashboard/src/omp/state.rs` and this report. Nothing else was staged, and no copied workspace dirt (the modified `docs/specs/*`, `PLAN.md`, `decisions.md`, `decomposition.md`, and the sealed `contracts/T04-lifecycle.md` v2 text that arrived with the workspace) was touched or staged.

`deferred.md` is **not** in the commit because it did not change: with no finding deferred, an unchanged file is not part of a change.

The commit hash is deliberately absent: this report is committed as written and is never edited afterwards, so it cannot name its own commit. **Bookkeeper reconciliation is pending.**

Throwaways were removed before staging: the temporary `pub mod omp;` line in `lib.rs`, `crates/dashboard/src/omp/state_tests.rs`, and the three stub test modules. `git status --porcelain crates/` after cleanup shows only ` M crates/dashboard/src/omp/state.rs`.

## Observation outside this boundary

`crates/dashboard/src/omp/mod.rs` declares `#[cfg(test)] mod mapper_tests; path_tests; state_tests; wire_tests;` and none of those four files exists in the tree (verified: they were never committed in any commit on any branch). Once T07 wires `pub mod omp;`, the crate's test target will not compile until those files exist. This is a T03/T05/T07-owned gap, outside T04's sealed boundary and outside this correction's scope, so it was neither fixed nor staged — recorded here only so it is not rediscovered.
