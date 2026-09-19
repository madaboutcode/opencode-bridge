# T05 — Invariant 2: Monotonic Epoch

**Contract version** — 1 (sealed)

**Review Frame (advisor, v1)** — Context: new correctness-critical
rejection logic on the event ingestion path, both harnesses + shared core;
the real gap is the un-seq-gated lanes (OpenCode permission + REST/
`operation_seq`; Claude's unordered hook connections) — the existing SSE
seq gate must not be weakened. Expectations: (1) all three OpenCode lanes
and Claude's single lane stamp the same epoch before reaching shared core;
(2) rejection at apply/reduce has no false positives — same-epoch events
pass; (3) falsification tests inject genuinely stale events through the
un-gated lanes specifically, not only the already-defended SSE path; (4)
CONTRACT blocks describe landed behavior; (5) no reconcile-sweep or
heartbeat-loop lines changed. Depth: full — every acceptance criterion
checked against the diff; falsification tests read for what they actually
assert, not just that they exist.

**Context** — goal: give every session an adapter-local turn counter,
stamped onto each event before it reaches shared core, so an event from an
older turn can never overwrite state a newer turn already produced · who
uses it: closes the reordering gap `evidence/T02-epoch-and-seam.md`
confirmed is real today on both harnesses (Claude: concurrent hook
connections have no preserved firing order; OpenCode: the permission lane
and the REST/`operation_seq` watermark both bypass the SSE `durable.seq`
gate) · scale: one shared-core check plus one stamp point per adapter,
both harnesses in this single task (advisor ruling, `PLAN.md` Boundaries:
splitting by harness would force shared core to tolerate stamped and
unstamped events concurrently — a worse seam than the one being removed)
· criticality: non-deferrable per `delivery-profile.md`'s release bar
("No false state", "No lost attention signal") — this is new
correctness-critical logic, not a refactor of existing behavior. Today a
stale event self-corrects on the next real event (T02, point 2); this task
must reject the stale event at ingress, and must not weaken or remove that
existing self-correction for anything outside its own scope.

**Delivery profile** — `tasks/2026-09-19-invariant-rebuild-completion/delivery-profile.md`
version 1 · task override: none.

**Boundaries** — owns:

- `crates/dashboard/src/session_state/machine.rs` — add an epoch value the
  state machine can compare, and a check in `SessionStateMachine::apply`/
  `reduce` (`machine.rs:767`, `884-897`) that rejects an incoming event
  whose epoch is older than the session's currently-recorded epoch instead
  of applying it unconditionally (today's confirmed gap, T02 point 1).
- `crates/dashboard/src/claude/mapper.rs` — stamp the epoch inside the
  `canonical()` helper (`1034-1044`), incrementing it on
  `CanonicalEventKind::TurnStarted` (produced only by `UserPromptSubmit`,
  `472-477`). Reconcile the CONTRACT/KNOWN LIMITATIONS block at `97-100`,
  which already names this gap in its own words, to describe the landed
  mechanism instead of the deferred one.
- `crates/dashboard/src/opencode/mapper.rs` — stamp the epoch in
  `map_sse_fragment` (`1163-1167`) for the SSE lane, **and** in the
  permission lane (`1188-1191`, carved out of the `durable.seq` gate,
  T02's actual OpenCode falsification case) and the REST/`operation_seq`
  watermark path (`773`, `803-816`, `890-910`), so all three lanes feed
  the same epoch check, not just the SSE one that already has its own
  sequence gate. Reconcile the CONTRACT/KNOWN LIMITATIONS block at `23-25`
  the same way as Claude's.
- Falsification tests, one per harness, using the seams T02 confirmed
  already exist (no new seam to build):
  - Claude: `map_envelope`'s existing test-only envelope constructor
    (`mapper_tests.rs:16`) to feed a stale-`received_at` event and assert
    rejection.
  - OpenCode: the existing hand-built `Event` constructors with explicit
    `seq` control (`mapper_tests.rs:33-64`, `125`, `145`) — specifically
    exercising the permission lane, since that's where the real,
    un-seq-gated gap lives.
  - Shared core: a `machine_tests.rs`-level test using hand-built
    `CanonicalEvent`s (style: `machine_tests.rs:28-35`) asserting rejection
    directly at the `apply`/`reduce` boundary, independent of either
    adapter.

must not touch: the reconcile sweep or either heartbeat loop
(`opencode/mod.rs`'s `run_reconcile_sweep`/`run_heartbeat_loop`,
`claude`'s heartbeat) — that removal is Milestone 4a/4b, not this task.
Do not change self-correction behavior for anything the epoch check
doesn't cover.

**Conventions** — repo `CLAUDE.md`: core never sees raw harness wire
format (the epoch is adapter-local and is stamped before an event reaches
`session_state::machine` — consistent with, not an exception to, this
rule); don't add dependencies; keep `CONTRACT` blocks in sync with the
behavior they describe (this task's own reconciliation obligation above);
every `GUARANTEE`/`EXPECTS` violation gets a test; `make build && make
test && make clippy && make fmt` must pass before this gates.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Acceptance — done when**:
1. Both adapters stamp a locally-incremented epoch onto every event before
   it reaches shared core; neither reads a wire-provided value for it (T02
   confirmed Claude's full 15-event field table has nothing to read).
2. `SessionStateMachine::apply`/`reduce` rejects an event stamped with an
   epoch older than the session's current one instead of applying it.
3. A falsification test per harness demonstrates a deliberately-injected
   stale event is rejected, not applied — the OpenCode test specifically
   covers the permission lane, not only the already-seq-gated SSE lane.
4. A shared-core test demonstrates the same rejection directly at the
   `apply`/`reduce` boundary with hand-built events, independent of either
   adapter's wiring.
5. Both mappers' CONTRACT/KNOWN LIMITATIONS blocks describe the landed
   mechanism, not the prior deferred-gap language.
6. `make build && make test && make clippy && make fmt` all clean.
7. No line of the reconcile sweep or either heartbeat loop changed.

**Gate** — report-only (refine-loop) — correctness-critical, both
harnesses, non-deferrable release-bar item.

**Dependencies** — none blocking. Sequencing note carried from `PLAN.md`
(not a task dependency, a run-ordering fact for later milestones):
Invariant 2 must land before either half of Invariant 4, since Invariant 4
replaces steady SSE trickle with reconnect-triggered bursts where
reordering risk is highest.
