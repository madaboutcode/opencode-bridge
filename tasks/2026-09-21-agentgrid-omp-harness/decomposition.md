# Decomposition — agentgrid-omp-harness

**Status:** advisor-approved; contracts sealed · **Stage:** Execution-ready · **Authority:** `PLAN.md` §§1–14, `spec-delta.md`, approved `delivery-profile.md` v1

## Execution invariant

The conductor releases only sealed task contracts. Every implementation task uses `deepseek-flash`; every review uses a distinct `luna-high` instance. Editing workers use isolated `workspace-manager` workspaces. Each accepted task branch contains one gated commit and integrates into `conductor/agentgrid-omp-harness` by fast-forward, one branch at a time. After integration, the conductor writes the gate report and obtains bookkeeper acknowledgment before spawning any dependent. No worker runs workspace-wide validation while siblings are active. Builders never edit `docs/specs/**`.

## Task contracts to author

|Task|Deliverable and exclusive write boundary|Depends on|Acceptance owner|
|---|---|---|---|
|T0|Regenerated requirement-traceable `qa-plan-omp.md`; no spec edits|—|G0: checkpoint/recovery, exact loss, no-fabrication, no-linkage cases complete|
|T1|Relay fold reshaped to hello → one checkpoint → bounded raw; `agentgrid-relay.ts` only|—|G1: reconnect sequence, 10 s retry, no replay/heartbeat/badge/progress stream|
|T2|Socket resolution and safe endpoint prepare/cleanup; `omp/path.rs` only|T0|Part of G2: precedence and non-socket refusal/removal safety|
|T3|Long-lived listener and four-class bounded decoder; `omp/listener.rs`, `omp/wire.rs`|T0, T1, T2|G2: hello gating and transport-bound/isolation matrix|
|T4|Lifecycle owner registry and retired-id LRU; `omp/state.rs`; silent close has no ingress record or lifecycle mutation|T3|G3: fencing, checkpoint-gated publish, exact-once Gone, tombstones, no dead disconnect seam|
|T4A|Provider-neutral atomic checkpoint event and shared reducer handling; existing `session_state/events.rs`, `events_tests.rs`, `machine.rs`, `machine_tests.rs`, and `publication_tests.rs` only if existing handoff proof needs it; no publication API change|T0|G3A: exact atomic replacement/file clear, explicit receipt freshness, one Snapshot unchanged, existing bounds, no unrelated-state synthesis|
|T5|Single checkpoint/raw mapper plus adapter shell; `omp/mapper.rs`, `omp/mod.rs`; each checkpoint maps to exactly one T4A event|T4, T4A, G0|G4: complete mapping/drop matrix, epoch/freshness, content bounds, no fabrication|
|T6|Independent omp health model; `crates/dashboard/src/health.rs` plus every audit-found signature caller, with `main.rs` limited to its health-channel hunk and serialized before T7; mechanical fixture fixes only|T0|Health half of G5; compile proof and complete caller audit|
|T7|Runtime listener/adapter wiring and shutdown; `main.rs` wiring hunk, `lib.rs` module line|T6|Runtime half of G5; omp-only degradation and clean shutdown|
|T8|Atomic `omp`/`omp-off` header pair; mosaic header hunk only|T6|UI half of G5; on/off rendering and narrow omission|
|T9|All new committed omp tests; `tests/omp_*.rs`, `src/omp/*_tests.rs`|T3, T4, T4A, T5, T7, T8|G6: focused suites green; conductor separately proves pre-integration fail-half|
|T10|Live real-TUI/socket scenarios; throwaway scripts removed|Integrated T1–T9|G7: fold restore, no history replay, fencing, stale/bye, loss limits, independent sessions, header widths|
|T11|As-built CONTRACT design and four-class relay protocol; only `crates/dashboard/src/omp/DESIGN.md` and `dev/omp-extension/PROTOCOL.md`; prose only|T10|Prose/spec audit; zero Rust or relay-logic changes|
|T12|Final repository verification; no owned files|T11|G8: build, test, clippy, format, CONTRACT/spec audit, full acceptance checklist|

## Release topology

```text
T0 ──> T2 ─┐
T1 ────────┴─> T3 ─> T4 ──────────┐
T0 ──> T4A ────────────────────────┴─> T5 ─┐
T0 ──> T6 ─┬─> T7 ────────────────────────┼─> T9 ─> integrate ─> T10 ─> T11 ─> T12
            └─> T8 ────────────────────────┘
T1 ───────────────────────────────────────────> integrate (live checkpoint/raw source)
```
T0 and T1 are the only initial parallel release. After T0, T2, T4A, and T6 may proceed subject to sealed contracts and disjoint-workspace rules. T4A adds the sole provider-neutral atomic checkpoint/freshness seam; T5 consumes it and must not invent an adapter override or generic receipt fallback. T7 and T8 may run in parallel after T6 because their write sets are disjoint. T6 and T7 are strictly serialized around `main.rs`. T5 remains one omp contract because checkpoint, epoch, fragment, and content-bound state share one mapper boundary. T9 alone creates committed omp-specific tests or test files; T4A updates only existing provider-neutral shared-core tests.

## Contract authoring and review
The `sol-high` architect authors 14 structural contracts: T0–T12 plus stable inserted task T4A, from this decomposition and the cited run documents. Each contract must name: source authorities; exact write boundary; required symbols/signatures or prose shape; guarantees and expected failures; dependency/gate evidence; focused verification; one-task commit instruction; and explicit non-goals. The architect may inspect production patterns but may not implement.

The persistent advisor reviews every contract for behavioral traceability, boundary conflicts, missing failure behavior, and realistic verification, then appends a versioned Review Frame (`Context`, `Expectations`, motivated `Depth`, at most 90 words). A contract seals only after every required correction is applied and the advisor explicitly approves its current version.
