# T04 — Lifecycle ownership and tombstones

**Contract version** — 2

**Context** — goal: decide admission, ownership, publication gating, terminality, and bounded re-admission without domain mapping · who uses it: T5 mapper/adapter · scale: up to shared 1,024 live sessions plus 1,024 retained relay ids · criticality: cross-session contamination/resurrection is non-deferrable

**Source authority** — corrected `PLAN.md` §§3, 6–9, 11 T4, 12 G3, 13–14; corrected `decomposition.md`; `decisions.md` T04 v2 disposition; `escalation-T04-disconnect.md`; `spec-delta.md` recovery-checkpoint amendment; `docs/specs/dashboard/omp.md` R20–R21.1, R22.1, R23–R24.1.

**Production reference** — new pure module; opaque per-session dispatch precedent `crates/dashboard/src/session_state/registry.rs:63-128,137-376`, but core registry semantics remain unchanged, revision `00dc226048ca2f072f10b3dcf1fe49edb2fa7aed`. The T04/T03 escalation establishes that T03 emits no connection-close ingress record and T05 has no disconnect consumer.

**Delivery profile** — run `delivery-profile.md` version 1

**Boundaries** — owns: new `crates/dashboard/src/omp/state.rs` only · must not touch reducer/registry/publication, mapper/wire/listener, specs, or tests

**Conventions** — pure deterministic state, receipt order only, assert internal invariants, typed category outcomes, no wall clock policy; CONTRACT block cites R20–R21.1.

**Skills to read and apply** — `code-quality`

**Gate** — report-only (refine-loop)

**Dependencies** — T03

## File tree

```text
crates/dashboard/src/omp/state.rs
```

## Skeleton

```rust
use std::collections::{HashMap, VecDeque};
use super::wire::ConnId;

pub const MAX_RETIRED_IDS: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission { NewOwner, SameOwnerRefresh, OwnershipTransferred, ReAdmittedFresh }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordGate { Drop, HoldUntilPublishGate, Apply }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByeGate { Drop, EmitGone }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerRecordKind { Checkpoint, StateChangingRaw, NonChangingRaw }

struct OmpSessionState { owner: ConnId, published_for_owner: bool }
struct BoundedRetirementSet { /* membership + LRU order, capacity 1024 */ }
pub struct OmpLifecycle { sessions: HashMap<String, OmpSessionState>, retired: BoundedRetirementSet }

impl OmpLifecycle {
  pub fn new() -> Self;
  pub fn on_hello(&mut self, relay_id: &str, owner: ConnId) -> Admission;
  pub fn gate_record(&mut self, relay_id: &str, owner: ConnId, kind: OwnerRecordKind) -> RecordGate;
  pub fn on_bye(&mut self, relay_id: &str, owner: ConnId) -> ByeGate;
}
```

Method names may vary only to integrate cleanly with T5; the state partition and explicit typed outcomes may not collapse into mapper conditionals.

## Behavioral contract

- **hello** — only valid hello calls enter here. Unknown/non-retired id records its owner but publishes nothing. Same-owner repeat refreshes membership without duplicate. Different-owner hello immediately transfers ownership/fences old owner and resets publication gate. Retired id hello removes/touches its tombstone and admits a fresh lifecycle with no old projection/mapping state.
- **record gate** — only the recorded current owner's records can apply. Before new owner's gate opens: checkpoint opens gate and applies atomically; first state-changing raw may open/apply only when checkpoint absent; non-state-changing raw does not publish/open. Once open, current-owner records apply in receipt order. Old owner, unknown id, and retained-tombstone records drop.
- **bye** — an admitted, non-tombstoned id emits exactly one `Gone` only when bye arrives from its recorded current owner; then remove the ownership/publication-gate entry and insert/touch its tombstone. Duplicate, unknown, non-owner, or post-retirement bye drops. No physical-liveness flag participates.
- **silent close** — T03 emits no connection-close ingress record, so a silent close does not call or mutate this lifecycle at all: no terminal, retirement, timer, or invented closure. Ownership and last published core state remain until a later valid hello transfers ownership; the core alone ages the publication.
- **retirement set** — membership is bounded to 1,024 process-lifetime ids; insertion/touch uses least-recently-used order; 1,025th evicts only oldest tombstone. No age eviction. Evicted id can later be admitted as new. Process restart naturally clears all state.
- **capacity separation** — this module owns only retired-id capacity. It neither reimplements nor bypasses shared `MAX_SESSION_MACHINES=1024` or `MAX_OPEN_TOOLS_PER_SESSION=64`.

## Expected failures

Unexpected owner/unknown/tombstoned/duplicate records produce `Drop`, no mutation outside permissible LRU touch, no panic, and no publication. A current-owner bye is determined solely from the ownership entry plus absence of a retained tombstone; no physical connection-liveness fact is consulted. Internal impossible mismatch should assert rather than guess. No error contains relay id.

## Must not

- No turn/tool/text/usage/checkpoint projection state, project identity, `SessionEvent`, timers, timestamps, freshness, Stale/Unavailable, physical-liveness flag, disconnect callback/control record, duplicate ownership query API, live/tool capacity, or second session model.
- Do not add a fifth/internal disconnect ingress class to T03/T05, fake a disconnect call, suppress dead code, add a dependency/committed test, or edit outside `state.rs`.

## Acceptance evidence

Throwaway pure walkthrough covers fence-at-hello, checkpoint gate, first-live-event fallback, old-owner late line, current/non-owner/duplicate bye, exactly-once Gone advice, tombstone block, fresh re-admission, and 1,025-entry LRU eviction. Structural inspection confirms there is no physical-liveness field or disconnect/duplicate-owner-query API and therefore no simulated silent-close transition to exercise; T03's no-close-record boundary is cited as the evidence that silence causes no T04 mutation. No project-wide command.

## One-task commit instruction

After G3 passes, commit only `state.rs` in one T04 commit; remove throwaways.

## Review Frame

**As of:** contract version 2

**Context:** Receipt-order ownership, publication gating, terminality, and bounded retirement without physical-liveness state.

**Expectations:** Verify fence-at-hello, checkpoint/first-live gate, owner-plus-tombstone exactly-once Gone, silent-close no-call/no-mutation behavior, fresh re-admission, LRU bounds, and absence of disconnect or duplicate-owner APIs.

**Depth:** Deep transition review because resurrection, stale-owner mutation, invented closure, or cross-session contamination is non-deferrable.

## Implementation gate criteria

- Lifecycle state only; mapper facts absent.
- Receipt-order and owner fence complete.
- Retirement capacity and failure transitions exact.
