# T07 — adapter-runtime apply/publication handoff

**Contract version** — 1

**Context** — goal: repair the seam between the shared registry/publication
shell and the two standalone mappers so T08 can migrate live adapters without
double-applying canonical events or duplicating identity state · who uses it:
Claude/OpenCode adapter runtimes and the existing `SessionEvent` sink · scale:
both harnesses, roughly eight ordinary concurrent sessions and up to the
existing 1,024 admitted machines · criticality: load-bearing correctness seam;
an error can duplicate activity revisions, publish a snapshot under the wrong
identity, or silently lose Claude tool correlation.

**Delivery profile** — `tasks/2026-09-08-session-state-machine/delivery-profile.md` version 1 · task override: none

**Boundaries** — owns: `crates/dashboard/src/session_state/registry.rs` and
`registry_tests.rs`; `crates/dashboard/src/session_state/publication.rs` and
`publication_tests.rs`; the integration-facing API portions and tests of
`crates/dashboard/src/claude/mapper.rs` and
`crates/dashboard/src/opencode/mapper.rs`; and any newly named private handoff
module required to keep the receipt/publication and identity-binding logic
coherent, together with its tests and narrow module enrollment. The new API
surface may be implemented in the existing mapper modules instead of adding a
new file when that is clearer.

The task may adjust existing T04 tests whose assertions describe the old
double-entry or pre-publication Gone ordering, but must preserve T03 reducer
semantics and T05/T06 wire correlation/order behavior.

Must not touch: `session_state/events.rs` or `machine.rs`; Claude hook/wire
decoding, action rendering, or legacy `claude/state.rs` behavior; OpenCode SSE,
REST, fragment, or fence semantics; `crates/dashboard/src/adapter.rs`,
`snapshot.rs`, `project_identity.rs`, existing adapter run loops, or the old
per-adapter state modules. T08 owns live migration and removal of those old
paths. If the seam cannot be implemented within this boundary, stop and report
instead of widening the task.

**Conventions** — `make build && make test && make clippy && make fmt` must
pass. Every changed module retains a `CONTRACT` block with explicit
GUARANTEES / EXPECTS / FAILURE BEHAVIOR / DOES NOT / KNOWN LIMITATIONS.
Shared session-state code remains opaque-key-only and receives no harness wire
or core identity types. Adapter-private code may translate a key to
`SessionId`, parent, and `ProjectId` only at the publication handoff. Every
guarantee and failure behavior below needs a focused test; use assertions and
typed receipts rather than inferring acceptance from diagnostics at call sites.

**Skills to read and apply** — `software-design`, `code-quality`,
`writing-unit-tests`

**Acceptance — done when**

1. There is one authoritative handoff for a canonical event: it dispatches the
   event to exactly one admitted machine, publishes that resulting transition
   without applying the event a second time, and returns a typed result to the
   adapter caller. A committed `ExternalEvent` advances `activity_revision`
   exactly once; a heartbeat reuses the cached projection and never applies a
   canonical event.
2. The typed result distinguishes publication outcome and includes a typed
   proof when a `ToolStarted` was accepted and retained. The proof is present
   for an idempotent retained start and for a retained tool whose second human
   wait receives `OverlappingHumanWait`; it is absent for capacity/conflict or
   other genuinely rejected starts. Claude commits its private native binding
   only from this successful handoff receipt, never from mapping or a raw
   diagnostic. A rejected start or sink failure creates no binding receipt.
3. Session admission/allocation is caller-owned for both adapters. Mappers do
   not call the registry's allocator internally or mint inaccessible keys.
   Their integration-facing APIs accept a freshly allocated opaque
   `SessionKey`, expose a typed request/route state when a native route needs
   admission, and support binding/rebinding that key before canonical events
   are dispatched. A stale key cannot alias a later native route.
4. Each adapter maintains one identity lifecycle with both directions:
   native route → current `SessionKey`, and `SessionKey` → core
   `SessionId`, optional parent `SessionId`, and `ProjectId`. Ordinary
   snapshots, heartbeat snapshots, child-routed/no-ID Claude attention, and
   OpenCode route refreshes resolve through those bindings rather than guessed
   or duplicated state. A fresh OpenCode re-admission uses a fresh key and
   identity/watermark lifecycle.
5. A `Gone` transition resolves its current identity and is enqueued as
   `SessionEvent::Gone` before the corresponding identity binding and registry
   machine are removed. A failed Gone enqueue does not claim successful
   publication or fabricate a later identity; the runtime stops according to
   the sink-failure rule. After successful Gone, old key/route lookups are
   absent and a later admission can use a fresh key.
6. Heartbeat publication uses the same identity binding as an event-triggered
   snapshot, emits a complete `SessionSnapshot` with the correct
   `SessionId`/parent/project, advances neither activity revision nor mapper
   correlation state, and does not re-apply the cached event.
7. Sink failure is observable as a typed error. It commits no publication
   bookkeeping and returns no successful Claude binding receipt, while already
   applied semantic state follows the established no-rollback rule. The
   failure path neither double-applies on retry nor silently removes identity
   state before a Gone publication succeeds.
8. Focused integration tests cover: exactly-once revision advancement;
   accepted/retained, rejected, and overlapping-human-wait tool starts;
   Claude receipt-driven binding and terminal cleanup; caller-supplied common
   admission for both mappers; child/no-ID routing; correct identity on event
   and heartbeat snapshots; Gone publication-before-removal ordering; sink
   failure; stale-key rejection; and OpenCode fresh-key re-admission. Existing
   T05/T06 private tests remain green without changes to their settled wire or
   fence semantics.
9. `make build && make test && make clippy && make fmt` pass in the isolated
   task workspace.

**Gate** — report-only (refine-loop)

**Dependencies** — T04, T05, T06 (all individually gated; consumes their
public surfaces and integration-facing mapper behavior)

## Review Frame

**As of** — contract version 1

**Context** — Review T07’s load-bearing adapter/runtime seam against contract v1, delivery profile v1, and the M3 withholding ruling.

**Expectations** — Prove exactly-once canonical apply/publication; post-enqueue bookkeeping; typed accepted-and-retained `ToolStarted` receipts before Claude binding; caller-supplied opaque keys for both adapters; bidirectional native-route/key and key/identity metadata; correct heartbeat, child, Gone, rejection, and sink-failure behavior; preserve T03/T05/T06 semantics.

**Depth** — High. Exhaust non-deferrable lifecycle, identity, and corruption risks. Cap only documented deferrable concern classes; severe evidence overrides the cap.
