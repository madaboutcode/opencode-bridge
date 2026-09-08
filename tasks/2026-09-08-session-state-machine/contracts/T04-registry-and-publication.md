# T04 — session registry and heartbeat publication

**Contract version** — 1

**Context** — goal: the dispatcher that owns one `SessionMachine` per
admitted `SessionKey` (`session_state/registry.rs`) and the heartbeat/
publication handoff that turns reducer output into scheduled snapshot or
removal advice (`session_state/publication.rs`) · who uses it: both
adapters' private mappers, later (T05 claude, T06 opencode) · scale: same
as T03 — ordinary ~8 sessions, hard bound 1,024 machines · criticality:
load-bearing — the only path by which a canonical event reaches a machine
and by which a snapshot/removal reaches the existing core sink.

**Delivery profile** — `tasks/2026-09-08-session-state-machine/delivery-profile.md` version 1 · task override: none

**Boundaries** — owns: `crates/dashboard/src/session_state/registry.rs`,
`crates/dashboard/src/session_state/publication.rs`, their `*_tests.rs`
files, and additions to `session_state/mod.rs`'s existing module
declarations (adding `pub mod registry;` / `pub mod publication;` and any
new public re-exports these two files need — do not remove or restructure
anything T03 added there). Must not touch: `session_state/events.rs`,
`session_state/machine.rs` (T03's, already gated — extend their public
surface only if a genuine gap blocks this task, and if so stop and report
rather than editing T03's files directly), `crates/dashboard/src/claude/**`,
`crates/dashboard/src/opencode/**`, `crates/dashboard/src/adapter.rs`,
`crates/dashboard/src/snapshot.rs` — no adapter wiring in this task.

**Conventions** — `make build && make test && make clippy && make fmt` must
pass (project CLAUDE.md). Every module gets a `CONTRACT` doc block
(GUARANTEES / EXPECTS / FAILURE BEHAVIOR / DOES NOT / KNOWN LIMITATIONS),
matching T03's `events.rs`/`machine.rs` blocks and the existing
`crates/dashboard/src/claude/{hook.rs,wire.rs}` shape. Core/shared code
never sees raw harness wire format (project CLAUDE.md, "Constraints") —
`registry.rs`/`publication.rs` receive only `session_state::events`
canonical types and an opaque `SessionKey`, never harness wire types. Every
`GUARANTEE`, `EXPECTS` violation, and failure behavior gets a test (project
CLAUDE.md, "Testing").

**Skills to read and apply** — `software-design`, `code-quality`, `writing-unit-tests`

**Acceptance — done when**

1. `session_state::registry` maintains one `SessionMachine` per admitted
   `SessionKey` (§8.4), routes incoming canonical events by opaque key
   only (it cannot and does not inspect `SessionKey`'s internals), and
   serializes event application, heartbeat checks, and removal per
   session.
2. `MAX_SESSION_MACHINES = 1024` (§5.5) is enforced in `registry.rs`: a
   new-session admission at capacity is rejected without evicting an
   existing machine, emits a category-only bounded diagnostic, does not
   reserve the native identity (so a later admission attempt for the same
   session can retry once a slot frees), and a `Gone` transition removes
   its machine and frees exactly one slot.
3. The registry sends only complete `Snapshot` or `Gone` through the
   existing sink boundary (matching `adapter.rs::SessionEvent`'s existing
   shape/contract at `crates/dashboard/src/adapter.rs` — read, do not
   modify, that file to confirm the target shape). Adapter-only fragments,
   stale/replayed inputs it is handed, unsupported wire kinds, and failed
   admission never reach a machine and therefore never advance
   `activity_revision`.
4. `session_state::publication` implements the §8.6/§6.2 heartbeat policy:
   an eligibility-triggering event publishes its normal snapshot and sets
   `next_due` to committed publication time + 30s only after a successful
   sink enqueue; at each deadline it emits at most one synthetic complete
   snapshot per eligible session, re-bases from actual publication time,
   never catches up missed deadlines; a terminal that removes the final
   eligibility cancels `next_due`. A wait alone never creates heartbeat
   eligibility; a separate open turn/tool on the same session still
   heartbeats the complete projection.
5. Publication returns only a complete generic projection or removal
   advice — it does not itself know layout, dismissal, or wire/display
   details (§8.6 DOES NOT).
6. Sink-enqueue failure stops the adapter runtime without a partial
   output and without committing a false publication time; already-
   applied semantic state is never rolled back on a sink failure.
7. Every registry/publication-scope scenario in design §11.2 has a
   passing unit test: the 1025th machine admission is rejected without
   evicting existing machines and `Gone` frees a slot; heartbeat returns a
   complete snapshot and emits no canonical event; one scheduler pass
   emits at most one heartbeat per due session; failed sink enqueue does
   not advance publication freshness or `next_due` and stops the adapter
   runtime, successful enqueue commits both; session end returns `Gone`
   and the registry actually removes the machine (extending T03's
   Transition-level `Gone` test to the registry's removal behavior).
   (Explicitly out of this task's test scope: reducer-internal event
   rules — T03's `machine_tests.rs`; adapter wire parsing/correlation —
   T05/T06; OpenCode name-fragment bounds — T06-private.)
8. `make build && make test && make clippy && make fmt` pass on the run
   branch.

**Gate** — report-only (refine-loop)

**Dependencies** — T03 (`session_state::events::CanonicalEvent`,
`session_state::machine::SessionMachine`/`Transition` must exist and be
gated before this task starts)

## Review Frame

**Context:** Session registry (dispatch + admission bound) and heartbeat publication. The only path from canonical event to machine and from machine to core sink. Depends on T03's event/machine types.

**Expectations:** Registry routes by opaque key only — no `SessionKey` field inspection. 1,024-machine cap rejects without eviction; Gone frees exactly one slot. Heartbeat fires at most once per 30s per eligible session, re-bases from committed publication time, never catches up missed deadlines. Sink failure stops the runtime without false publication commit or semantic rollback. Section 11.2 registry/publication scenarios each have a test.

**Depth:** Medium. Narrower than T03 — two components with well-bounded contracts. Focus on: admission reject/free symmetry, heartbeat eligibility (open turn OR open tool, never wait-alone), enqueue-then-commit ordering, and sink-failure stop behavior. Do not expand into reducer internals (T03, already gated) or adapter wiring (T05/T06).
