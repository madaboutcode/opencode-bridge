# T02 — Invariant 2 preconditions: epoch feasibility + falsification seam

## 1. Epoch feasibility on Claude's side: feasible, and must be adapter-local

Claude's complete hook field table (`docs/specs/dashboard/CLAUDE.md:231-247`) has no sequence number, per-event counter, or turn identifier in any of its fifteen events. The only cross-event fields are `session_id`, `cwd`, event kind, and `received_at` — explicitly documented as "the local time agentgrid received the event, never a Claude timestamp" (`docs/specs/dashboard/CLAUDE.md:310-314`; struct at `crates/dashboard/src/claude/hook.rs:479-484`). Nothing Claude emits could seed a wire-derived epoch — an adapter-local epoch (per the source design) isn't a design preference here, it's the only option.

Natural implementation shape:
- Turn-start event: `ClaudeEvent::UserPromptSubmit` is the only event mapped to `CanonicalEventKind::TurnStarted` (`crates/dashboard/src/claude/mapper.rs:472-477`).
- Per-session adapter state already exists to hold a counter: `ClaudeIngressMapper`'s router (`crates/dashboard/src/claude/mapper.rs`), mirroring `SessionFence::source_seq` on the OpenCode side.
- Stamp/discard point: the `canonical()` helper (`crates/dashboard/src/claude/mapper.rs:1034-1044`), which runs inside the adapter before anything reaches shared core (`session_state::machine`).

Confirmed: no ordering defense exists at the shared-core boundary today. `SessionStateMachine::apply`/`reduce` (`crates/dashboard/src/session_state/machine.rs:767`, `884-897`) applies every `CanonicalEvent` unconditionally in call order — `observed_at` is stamped into state but never checked against a prior event to reject staleness. Matches the design doc's own admission: "Epoch is optional defense-in-depth — not implemented in this work" (`tasks/2026-09-14-invariant-rebuild/design.md:32`).

## 2. Per-harness falsification observable

**Claude**: a stale `UserPromptSubmit`/`PreToolUse` arriving after the real `Stop`/`SessionEnd` transiently re-opens `Phase::Running` or fabricates a tool — visible as a tile flipping back to "running" for one refresh cycle with no real activity, self-correcting on the next real event today (scenario S13/S14). This is real, not hypothetical: each hook fires as a separate subprocess connecting to a Unix-socket listener that processes up to `MAX_CONCURRENT_CONNECTIONS = 8` (`crates/dashboard/src/claude/listener.rs:82`) connections concurrently via independent spawned tasks (`listener.rs:275-280`) — nothing preserves true firing order. The mapper's own CONTRACT already names this as deferred (`crates/dashboard/src/claude/mapper.rs:97-100`).

**OpenCode**: same phenomenon, different gap. `SessionFence::accept_sse` already rejects true reordering within the SSE stream for seq-bearing kinds (`crates/dashboard/src/opencode/mapper.rs:852-861`, gated at `1195-1210`). But `permission.asked`/`permission.replied` are explicitly carved out of the seq gate and carry no seq at all (`opencode/mapper.rs:1188-1191`), and REST-derived observations use a separate watermark mechanism (`operation_seq`, `773`, `803-816`, `890-910`) independent of `durable.seq`. Falsification observable: a REST/permission-lane fact applied after a chronologically later SSE-derived `TurnEnded` re-opens or contaminates state the SSE lane had already closed — reachable only through these un-seq-gated lanes.

## 3. Injection seam per adapter — both already exist, no new code needed

**Claude**: `ClaudeIngressMapper::map_envelope` is `pub(crate)` (`crates/dashboard/src/claude/mapper.rs:447-452`), with an existing test-only envelope constructor (`mapper_tests.rs:16`) giving full control over `received_at` ordering.

**OpenCode**: `map_sse_fragment` is `pub(crate)` (`crates/dashboard/src/opencode/mapper.rs:1163-1167`), with existing hand-built `Event` constructors giving explicit `seq` control (`mapper_tests.rs:33-64`, `125`, `145`) — including the un-seq-gated permission lane, which is exactly where the real gap (point 2) lives.

**Shared-core seam**: `SessionStateMachine::apply` (`machine.rs:767`) is already directly tested with hand-built `CanonicalEvent`s and explicit `observed_at` (`machine_tests.rs:28-35` and equivalents elsewhere). Proves containment/self-correction today; becomes the place to assert rejection-at-ingress once Invariant 2 adds the epoch field.

**Net**: no new injection seam needs building for either adapter. What's missing is the epoch mechanism itself (a counter + a stamp/check), not a way to feed a test an out-of-order event.

## Flagged for Milestone 2's implementer (not acted on — read-only task)

Both mappers' CONTRACT/KNOWN LIMITATIONS blocks (`claude/mapper.rs:97-100`, `opencode/mapper.rs:23-25`) already name pieces of this gap in their own vocabulary. Reconcile those doc comments with the new epoch mechanism in the same change, per this repo's CONTRACT-sync convention.
