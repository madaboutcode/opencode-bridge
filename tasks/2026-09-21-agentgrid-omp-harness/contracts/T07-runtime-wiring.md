# T07 — Runtime listener wiring and shutdown

**Contract version** — 2

**Context** — goal: start omp listener/adapter before opencode work and tear it down deterministically · who uses it: agentgrid TUI and JSON runtime · scale: one listener plus adapter task · criticality: omp failure must degrade only omp

**Source authority** — `PLAN.md` §§7–9, 11 T7, 12 G5, 13–14; `docs/specs/dashboard/omp.md` R18, R23–R24.

**Production reference** — `crates/dashboard/src/main.rs:39-207` (`start_claude_listener` and shutdown pattern), `lib.rs:1-50`; revision `00dc226048ca2f072f10b3dcf1fe49edb2fa7aed`.

**Delivery profile** — run `delivery-profile.md` version 1

**Boundaries** — owns: `main.rs` omp wiring/startup/shutdown hunk and `lib.rs` one omp module/doc line. Starts only after T6 lands. Must not alter T6's health destructuring hunk except consuming its `omp_reporter` binding.

**Conventions** — thin binary; all protocol/domain logic stays `omp`; stderr only for TUI startup diagnostics; stdout protocol untouched; failure is category-only and other harnesses continue. Preserve the existing core channel type: `tokio::sync::mpsc::UnboundedSender<SessionEvent>` from `HarnessAdapter`; omp's listener ingress is the distinct bounded `tokio::sync::mpsc::Sender<ReceivedRecord>` returned by T05.

**Skills to read and apply** — `code-quality`

**Gate** — report-only (refine-loop)

**Dependencies** — T06, strictly serialized; never parallel with T6

## File tree

```text
crates/dashboard/src/main.rs # start/call/handle/shutdown hunk only
crates/dashboard/src/lib.rs  # one `pub mod omp` line plus module-map prose adjustment
```

## Skeleton

```rust
fn start_omp_listener(
  rt: &tokio::runtime::Runtime,
  core_sink: tokio::sync::mpsc::UnboundedSender<dashboard::SessionEvent>,
  reporter: dashboard::health::OmpReporter,
  handles: &mut Vec<tokio::task::JoinHandle<()>>,
) -> Result<(), dashboard::omp::listener::ListenerError> {
  // 1. Enter runtime and bind user-scoped OmpListener.
  // 2. Report bound only after successful bind.
  // 3. `let (ingress_tx, adapter) = OmpAdapter::channel();`
  //    ingress_tx is bounded `mpsc::Sender<ReceivedRecord>` with capacity 32;
  //    adapter owns the matching bounded Receiver.
  // 4. Spawn `Box::new(adapter).run(core_sink)` where core_sink remains the
  //    existing unbounded HarnessAdapter SessionEvent sink.
  // 5. Spawn listener with ingress_tx + reporter; retain both abort handles.
}

fn main() -> ExitCode {
  // existing startup unchanged
  // call start_omp_listener after channels/health exist and before opencode adapter work
  // on error print category-only omp-unavailable stderr and continue
  // pass same sink/health receiver to JSON or TUI paths
  // abort omp handles during shutdown before runtime drop
}
```

## Behavioral contract

- Successful start binds T2 path, sets omp bound, creates exactly one T05 32-slot bounded ingress sender/receiver pair, starts the adapter with a clone of the existing unbounded core `SessionEvent` sender, starts the accept loop with the bounded ingress sender, and retains both handles. Listener backpressure belongs to T03/T05; core sink closure handling belongs to T05. T07 creates no extra channel, queue, capacity, bridge task, or sink wrapper.
- Startup order: logging/Claude command special-case/pairing behavior unchanged; omp listener+adapter start before opencode adapter work and before shell/JSON run. No omp configuration is read/written.
- Bind/path/start failure reports only fixed category through stderr on TUI path, leaves omp `Unavailable`/`omp-off`, and proceeds with Claude/opencode/shell/JSON. Never print path, payload, or raw OS error.
- Shutdown aborts/stops omp listener and adapter before runtime drop so owned socket cleanup runs; it does not fabricate `Gone` for active sessions.
- `lib.rs` exposes `pub mod omp` and describes it as a harness-specific opt-in adapter; no re-export beyond what runtime actually needs.

## Expected failures

Listener bind unavailable is normal omp-only degradation. Bounded ingress receiver closure ends listener delivery; existing unbounded core sender failure means its receiver closed and stops the adapter per T05. Adapter/listener task ending clears alive through the T6/T3 lifecycle seam. Runtime creation/pairing behavior stays pre-existing. Abort/cleanup is best effort and cannot convert normal exit to failure.

## Must not

- Do not touch T6's health model/caller fixtures, T8 mosaic, omp protocol/mapping logic, specs, or tests.
- Do not change Claude/opencode startup semantics, JSON stdout, terminal lifecycle, or add retry/config installation.
- Do not replace the existing unbounded core `HarnessAdapter` sink with a bounded channel or call it saturation-capable; do not replace omp's bounded ingress with an unbounded queue.
- `main.rs` edits are limited to imports if required, omp handles/start call/shutdown, and `start_omp_listener`; no unrelated refactor.

## Acceptance evidence

Scoped inspection/smoke: force omp bind failure and observe omp-off/category-only stderr while other harness setup continues; normal bind creates socket and shutdown removes only owned socket. Do not run project-wide suite.

## One-task commit instruction

After runtime-half G5 review passes, commit only the specified `main.rs` hunk and `lib.rs` module/doc line in one T07 commit.

## Review Frame

**As of:** contract version 2

**Context:** Runtime startup, channel wiring, degradation, and shutdown.

**Expectations:** Verify bounded ingress versus existing unbounded core sink, startup order, omp-only category failure, retained task handles, cleanup before runtime drop, no fabricated Gone, and strict separation from T6/T8 and other harness behavior.

**Depth:** Deep integration review because channel confusion or lifecycle drift can damage the process or unrelated harnesses.

## Implementation gate criteria

- Exact startup/shutdown skeleton and shared sink.
- T6/T7 `main.rs` serialization respected.
- Omp-only degradation and no other-harness drift.
