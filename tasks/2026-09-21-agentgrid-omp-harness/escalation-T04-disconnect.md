# Escalation — T04/T03 disconnect seam

**Status:** closed — Advisor disposition: DECOMPOSITION FLAW, correct now by removing unreachable T04 physical-liveness state/API · **Stage:** Escalation → Decomposition · **Calibration:** delivery profile v1; T03 contract/Review Frame v3; T04 v1; T05 v3

## Files and area

- `crates/dashboard/src/omp/listener.rs` — T03 per-connection reader
- `crates/dashboard/src/omp/wire.rs` — T03 four admitted wire classes
- `crates/dashboard/src/omp/state.rs` — T04 lifecycle
- `crates/dashboard/src/omp/mod.rs` — T05 adapter/runtime
- T07 has not spawned; it will expose `omp` through `lib.rs` and start listener/adapter from `main.rs`.

## Finding

T04 implements public lifecycle methods `OmpLifecycle::on_disconnect` and `is_owner`. No landed caller exists. T03 sends only decoded `OmpIngressRecord` values through the bounded ingress channel and emits no internal connection-close signal. T05 consumes only those records, so it cannot call `on_disconnect`. `is_owner` duplicates ownership decisions already returned by T04 gate methods and is also unused.

With T07 wiring `pub mod omp`, Rust reports both methods as `dead_code`; T12 requires clippy with warnings denied. More importantly, T04's modeled `live=false` disconnect transition is unreachable.

## Evidence and consequence

- T05's scoped compile exposed the warnings once temporary T07-style module wiring was added.
- T05's independent luna-high reviewer confirmed this is real but outside T05's sealed boundary.
- T03 v3 and T05 v3 passed their behavior gates; neither contract authorizes a disconnect control message.
- A physically closed connection cannot later send a bye on that same `ConnId`. Existing T04 ownership, publication gate, and facts intentionally survive silence until a fresh hello transfers ownership. Therefore the unreachable `live=false` state does not currently create an observed false terminal, cross-session mutation, or data loss. It does create a guaranteed final lint failure and a contract/API that claims a transition the runtime cannot perform.
- Adding a disconnect signal later crosses T03, T04, and T05 boundaries. Removing the redundant state/API later also changes T04's sealed contract. Retrofit cost is bounded now and grows after T07/T09.

## Views

### Preserve the lifecycle transition

Add an adapter-internal ingress control value such as `Disconnected(ConnId)`. T03 emits it after a connection reader ends; T05 consumes it in channel order and calls T04 `on_disconnect`. This is not a fifth wire class, but it requires a contract/API correction across T03/T05 and focused disconnect ordering evidence. Remove `is_owner` unless an evidenced consumer exists.

Rationale: the reducer then represents physical liveness truth, and the T04 contract remains substantively meaningful. Risk: widening a currently sealed, reviewed transport boundary for a transition with no consumer-observable effect in the supported release.

### Remove unreachable state/API

Revise T04 to remove `live`, `on_disconnect`, and `is_owner`; current-owner bye remains exact-once through owner plus tombstone state. Silent close performs no lifecycle mutation, matching the approved stale-on-silence posture. T03/T05 remain unchanged.

Rationale: smallest truthful implementation; no dead API or fabricated event. Risk: the T04 contract currently treats disconnect and live-bye distinction as an invariant, so this is a contract correction rather than cleanup.

## Pass count

T03: substitute review plus definitive luna-high correction/pass. T04: one clean luna-high pass. T05: one continuous luna-high pass with ten corrected findings. This seam was discovered only when T05 temporarily compiled the landed modules together; it was not a repeated implementation failure.

## Conductor hypothesis

This is a decomposition/contract reconciliation miss: T04 modeled a connection lifecycle transition, while T03's sealed output boundary modeled only admitted wire records. No task owned the bridge between those models. The safe boring outcome is likely to remove the unreachable state/API because silent-close mutation has no supported observable effect and physical closure already prevents a late bye. If the advisor finds `live=false` semantically required despite that, the correction must be an explicit internal control seam owned across T03/T05 before T07, not a dead-code allowance or fake call.
