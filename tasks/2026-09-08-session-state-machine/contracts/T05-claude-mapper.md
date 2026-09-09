# T05 — Claude ingress mapper

**Contract version** — 4

**Context** — goal: `claude/mapper.rs` (`ClaudeIngressMapper`, `map_envelope`,
`ClaudeTargetRouter`) — converts T02's corrected, bounded Claude hook
envelopes into `session_state::events::CanonicalEvent`, privately owning
ID/no-ID tool correlation, duplicate-signal coalescing, and question-tool
completion mapping · who uses it: feeds T04's `session_state::registry`;
live wiring into the running `ClaudeAdapter` is T07's job (M4), not this
task's — T05 delivers a standalone, fully tested mapper · scale: every
Claude session's event stream, ordinary ~8 concurrent · criticality: the
only place Claude wire facts become canonical facts — a correlation error
here either loses a genuine wait (silent) or corrupts an unrelated one
(worse, see T02's logged clobber gap this replaces).

**Delivery profile** — `tasks/2026-09-08-session-state-machine/delivery-profile.md` version 1 · task override: none

**Boundaries** — owns: `crates/dashboard/src/claude/mapper.rs` and
`mapper_tests.rs` (new files). Also owns the narrow `mod mapper;` declaration
in `claude/mod.rs` required to enroll this new private mapper; do not
otherwise change `mod.rs`. It owns two **narrow, explicit** additions
to already-gated T02 files, confirmed necessary at M2 sign-off — nothing
else in either file:
- `hook.rs`/`hook_tests.rs`: decode the captured optional `prompt_id` as a
  bounded label onto the event variants design §7.1 lists it on
  (`PermissionRequest`, `Notification`, `PreToolUse`, `PostToolUse` — verify
  against the capture at `tasks/spikes/2026-09-08-question-tool-events.md`
  and design §4.3's producer/evidence matrix). Do not otherwise change
  `hook.rs`'s parsing logic.
- `wire.rs`/`wire_tests.rs`: add `prompt_id`'s bound validation to
   `validate_bounds`, following the existing `tool_use_id`-as-label pattern.
   Do not otherwise change `wire.rs`.

Because T02's `ClaudeEvent` enum is still consumed by the legacy reducer until
T07, T05 also owns a **compatibility-only** adjustment to
`claude/state.rs`/`state_tests.rs`: affected exhaustive matches may ignore the
new `prompt_id` field through structural `..` patterns or equivalent explicit
ignored bindings; tests may receive only constructor/pattern compatibility
updates plus a regression assertion that legacy behavior is unchanged. T05
must not store, interpret, correlate, or otherwise use `prompt_id` in legacy
state, must not alter legacy transitions, and must not fix the deferred
clobber behavior there. If another production consumer fails from the enum
shape change, stop and report rather than widening this owns list.

**Must not touch:** `crates/dashboard/src/claude/{action_line.rs,command.rs,listener.rs}`,
or any legacy state behavior beyond the compatibility-only exception above
(the existing per-adapter state is superseded later, in T07, not this task's
job),
`crates/dashboard/src/opencode/**` (T06's independent write surface),
`crates/dashboard/src/session_state/{events.rs,machine.rs,registry.rs,publication.rs}`
(T03/T04, already gated — read their public surface, don't edit them; a
genuine gap is a stop-and-report, not a silent edit), `crates/dashboard/src/adapter.rs`,
`crates/dashboard/src/snapshot.rs`.

**Conventions** — `make build && make test && make clippy && make fmt` must
pass (project CLAUDE.md). Module gets a `CONTRACT` doc block (GUARANTEES /
EXPECTS / FAILURE BEHAVIOR / DOES NOT / KNOWN LIMITATIONS) matching
`hook.rs`/`wire.rs`/`session_state`'s existing shape. Core never sees raw
harness wire format (project CLAUDE.md) — this mapper is exactly the
boundary where that interpretation happens; `session_state::events` types
it emits must carry no Claude-specific types or raw JSON. Every
`GUARANTEE`, `EXPECTS` violation, and failure behavior gets a test (project
CLAUDE.md, "Testing").

**Skills to read and apply** — `software-design`, `code-quality`, `writing-unit-tests`

**Acceptance — done when**

1. `map_envelope` converts a corrected `ClaudeIpcEnvelope`/`ClaudeEvent`
   (T02's decoder output) into zero or one `CanonicalEvent` per design
   §7.1/§8.1: raw decoding, field aliases, target routing, action
   rendering, and special-tool classification stay inside this module;
   only corrected, bounded, provider-neutral facts cross into
   `session_state::events`.
 2. `ClaudeTargetRouter` privately binds every native `tool_use_id` whose
    `ToolStarted` the registry accepts and retains to `(SessionKey, ToolId,
    prompt_id, tool_name)` **after, and only after,** that acceptance — not
    before. A diagnostic is not automatically dispatch rejection:
    `OverlappingHumanWait` rejects the second wait, not an otherwise accepted
    tool start, so the accepted open tool still receives a binding. A
    genuinely rejected or unretained start receives no binding. The binding
    is removed on that tool's terminal or session removal, bounded by the
    64-open-tool cap T03 already enforces.
3. A no-ID `PermissionRequest` is correlated only when `(prompt_id,
   tool_name)` identifies exactly one open tool; a `Notification` is
   correlated only when `prompt_id` identifies exactly one open tool.
   Ambiguity — zero or multiple candidates — remains uncorrelated; there is
   no latest-tool fallback, no order-based guess. `related_tool` is `None`
   and no synthetic ID is ever invented.
4. Same-ID coalescing: a correlated `PermissionRequest`/`Notification`
   matching an existing same-ID wait produces `HumanAttentionRequested`
   that the reducer coalesces (T03's job) — the mapper's contribution is
   emitting the coalescable event with primary/fallback text marked
   correctly (actual request/tool text primary, generic notification text
   fallback), never downgrading primary text.
5. **`ToolFinished` outcome mapping respects T03's constraint (confirmed at
   M2 sign-off):** the mapper must not emit `ToolFinished(Succeeded)` for a
   failed `AskUserQuestion` (or any tool). A failed/cancelled captured
   terminal maps to `ToolFinished(Failed)`, which T03's reducer does not
   use to clear a human wait — getting this outcome mapping wrong would
   silently clear a wait that should remain open.
6. Bounded serialized `tool_input`/`tool_response` may be transiently
   parsed inside this mapper only, for the existing allowlisted
   action/permission renderers and the captured `AskUserQuestion` shape
   (`questions[]` with `question`/`header`/`options`/`multiSelect`, and its
   `PostToolUse` object-valued answer). Parse failure — including
   mid-truncation — falls back to the generic tool-name rendering without
   panic, retention, or raw/structured JSON crossing into
   `session_state::events` or core.
7. `agent_id` routes a child target. An ID-bearing attention event without
   `agent_id` (e.g. elicitation) routes via the exact private tool binding
   from item 2 when available; without that proof it uses the documented
   top-level uncorrelated fallback — the mapper never guesses a child
   target.
8. `prompt_id` is decoded (item in Boundaries above), retained only as a
   bounded adapter-private correlation label inside this mapper's private
   binding table, and never enters a `CanonicalEvent` or core snapshot.
9. Design §11.1's Claude-relevant scenarios and the correlation-specific
   part of §11.2 have passing tests: no-ID `PermissionRequest` accepted
   with `related_tool: None`; transcript paths/non-allowlisted raw fields
   never reach canonical state; valid bounded tool input renders
   allowlisted text, truncated/invalid JSON falls back without panic;
   `agent_id` child routing and no-`agent_id` exact-binding-only routing;
   `prompt_id + tool_name` unique-match correlation for permission,
   unique-`prompt_id` match for notification; ambiguous parallel
   candidates remain uncorrelated; `ToolFinished(Succeeded)` for
    `AskUserQuestion` clears the correlated wait via the reducer, closes the
    matching tool, and removes the private binding (an integration-style test
    constructing a local T03/T04 registry+machine to observe the resulting
    projection, not live-adapter wiring).
 10. The compatibility-only `state.rs`/`state_tests.rs` changes compile and
     preserve the legacy reducer's behavior; no legacy state transition or
     deferred clobber behavior changes, and `prompt_id` is not retained there.
 11. `make build && make test && make clippy && make fmt` pass on the run
     branch.

**Gate** — report-only (refine-loop)

**Dependencies** — T03, T04 (both gated; consumes their public types
read-only)

## Review Frame

**Context:** Claude mapper — the only place Claude wire facts become canonical facts. Replaces the correlation logic whose absence caused T02's clobber gap. Load-bearing for delivery-profile workflows 1, 3, 9. T02's still-compiled legacy reducer needs a compatibility-only pattern adjustment until T07 removes it. (Frame v4; contract v4.)

**Expectations:** Correlation uses exact prompt_id+tool_name uniqueness for permission, exact prompt_id for notification — no latest-tool fallback, no order-based guess. A diagnostic is not automatically dispatch rejection: every accepted and retained ToolStarted receives a binding, including a tool whose second human wait is rejected with OverlappingHumanWait; only a genuinely rejected/unretained start receives no binding. The binding is created only after ToolStarted acceptance, removed on terminal/session removal, and never remains available for stale correlation. ToolFinished(Succeeded) only for real success; Failed does not clear a human wait (T03 constraint). prompt_id stays adapter-private — never in a CanonicalEvent or core snapshot and never enters legacy state semantics. The `state.rs`/`state_tests.rs` edits are compatibility-only ignored-field patterns and unchanged-behavior assertions; they do not alter legacy transitions or repair the deferred clobber gap. Deferred item 3 excludes representing multiple waits and UI semantics only; it does not waive accepted-tool routing, binding, ID isolation, or cleanup. Deferred items 1 and 2, and 4, remain outside acceptance.

**Depth:** High. The correlation logic and binding lifecycle are T05's most consequential properties — they are what the old state.rs lacked. Focus review on: accepted/retained-tool binding separate from wait admission, OverlappingHumanWait preserving the first wait while retaining the second tool binding, terminal/session-removal cleanup, stale-binding exclusion, the successful AskUserQuestion reducer integration proof and binding cleanup, unique-match-only correlation, ambiguity remaining uncorrelated, primary-text-never-downgraded coalescing, outcome mapping fidelity, agent_id/no-agent_id routing, and proof that the legacy compatibility edits are semantically inert. Cap depth on action-rendering style and non-correlation concerns.
