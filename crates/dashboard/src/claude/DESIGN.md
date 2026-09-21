# Claude Adapter Design (T03, widened 2026-09-05)

Promoted from `tasks/2026-09-03-claude-dashboard-t03-adapter.design.md`
(contract version 1). Source of truth for the implementation in this
module: `mod.rs`, `state.rs`, `wire.rs`, `hook.rs`.

Widened 2026-09-05 (`tasks/2026-09-05-claude-dashboard-activity-capture.
spec-delta.md`, rounds 1 and 2): the allowlist grew from the original three
lifecycle-only events (`SessionStart`, `StopFailure`, `SessionEnd`) to
round 1's twelve-event activity contract, then to round 2's fifteen-event
contract (advisor review) in `docs/specs/dashboard/claude.md` R13/R14 — tool
calls, results, prompts, assistant text, subagent identity, and permission/
elicitation exit paths, each individually bounded. This file describes the
current, widened contract; where a design note below says "unchanged," it
means unchanged since the cited revision.

Widened again 2026-09-07 (`tasks/2026-09-07-dashboard-permission-attention.
requirements.md`): `AttentionState::NeedsYou`'s `question: bool` flag split
into `NeedsKind { Nudge, Question, Permission }` (`snapshot::NeedsKind`), so
a permission prompt renders as its own distinct sub-state rather than
sharing the question badge. No event, field, or clearing rule changed —
only how many distinct `NeedsYou` sub-states one `bool` vs. one enum can
express.

Widened again 2026-09-16 (T2, `tasks/2026-09-16-session-metadata/design.md`
P2, amending `docs/specs/dashboard/claude.md` R14/R17): `transcript_path`
now crosses on `SessionStart`/`SubagentStart` (`hook::ClaudeEvent`'s two
"(path)" fields), and `ClaudeIngressMapper` may open the file it names to
learn three facts — title, model, token usage — folded into a
harness-neutral `CanonicalEventKind::SessionMetadataUpdated` companion event
alongside whatever the envelope's own primary event already was. This does
not touch the fifteen-event allowlist, R14's per-event field table, or the
`ClaudeEvent`/wire schema's existing shape beyond adding the one field to
two variants — see `hook.rs`'s and `wire.rs`'s own CONTRACT blocks. Three
new modules split the work per the task design's "keep the two mechanisms
separable" requirement — see their Component Contracts below.

## Problem Model

`hook` produces a typed, versioned `ClaudeIpcEnvelope` containing exactly the
R14-allowlisted fields for whichever of the fifteen R13 events fired. `state`
turns those envelopes into the existing provider-neutral `SessionEvent`
stream without allowing Claude wire types, raw hook payloads, or transcript
data into the core.

Invariants: every Claude identity (top-level or subagent) uses
`HarnessKind("claude")`; every event other than `SubagentStop`/`SessionEnd`
produces one complete snapshot for the session it targets; `SubagentStop`/
`SessionEnd` each produce one `Gone` event and remove the targeted session;
snapshot content is exactly what R14's per-event field table allows; and a
malformed or unsupported wire envelope cannot kill the adapter or emit a
partial state.

## Discovery Memo

### Volatility Map

Claude event names and their allowlisted fields are the likely changing
surface — the 2026-09-05 widening from three to twelve to fifteen events is
exactly this kind of change. `hook.rs` owns extraction and truncation/label
validation, `wire.rs` owns the versioned local envelope's decode side,
containing that volatility before it reaches the shared snapshot model. The
core `SessionEvent`/`SessionSnapshot` shapes are stable and carry no Claude
fields.

### Core And Shell

Pure logic is envelope validation (`wire.rs`) and the event-to-session-state
transition (`state.rs`). The shell is the Tokio receiver loop in `mod.rs`
and project identity resolution through the existing filesystem/git cache.
Snapshot construction is the single output boundary between them.

### Failure Domains

Malformed or unsupported envelopes are category-only drops. A project
directory that cannot be resolved falls back to the existing uncanonicalized
project identity behavior (FALLBACK-OK, same as
`opencode/reconcile.rs::resolve_project_id`) so one bad session cannot stop
other sessions or the adapter. A closed consumer channel ends the adapter
task. No failure may affect Claude execution.

### Data Lifecycle

Typed envelope -> protocol validation -> target session identity (top-level,
or a subagent when the event carries `agent_id`) -> project resolution
(shared from an already-tracked parent, or resolved independently) ->
attention/content state transition -> complete provider-neutral snapshot or
tombstone.

### State Ownership

The adapter owns only live, in-memory Claude session state and its
project-identity cache. The dashboard core owns the shared snapshot store and
nickname claims. No state is persisted and no history is replayed.

## Layer Stack

```text
listener/command boundary
  -> hook types and local envelope
  -> wire decoder and Claude state transition
  -> provider-neutral SessionEvent
  -> dashboard core LiveState and rendering
```

This module does not open the socket or start the process listener; the
runtime supplies typed envelopes through the adapter channel after decoding
bytes with the public wire decoder.

## Candidate Decompositions

- **Candidate A: One Claude Module** — receiver loop, wire decoder, state
  map, and snapshot mapping all in `mod.rs`. Simple initially, but transport
  decoding and state policy change for different reasons.
- **Candidate B: Adapter, Wire, And State Layers** — `mod.rs` owns the
  `HarnessAdapter` and channel loop, `wire.rs` owns versioned envelope
  decoding, `state.rs` owns pure session transitions and snapshot
  construction. Contains Claude protocol changes, makes state tests
  fixture-only, keeps the public surface small.
- **Candidate C: Listener-Owned Mapping** — the listener updates shared
  state directly; leaks Claude lifecycle semantics into runtime wiring and
  makes the adapter boundary untestable without the listener.

**Chosen: Candidate B.** Simplest decomposition preserving the real trust
boundary: wire decoding and Claude lifecycle knowledge stay inside the
Claude module, pure transitions are independently testable, and the runtime
only needs a sender plus a decoder. Round 1 added nine event kinds and
subagent routing without changing this shape — every new field lives inside
`hook`'s allowlisted `ClaudeEvent` variants, `wire` mirrors them 1:1, and
`state` gained a routing step (top-level vs. subagent target) ahead of the
same "ensure tracked, mutate, snapshot" flow. Round 2 added three more event
kinds (`PermissionDenied`, `Elicitation`, `ElicitationResult`) and one new
cross-cutting step in that same flow — a generic `tool_use_id`-based clear
that runs before an event's own mapping (see `claude::state` below) — again
without changing the layer shape.

## Component Contracts (as implemented)

### `claude::wire` — `wire.rs`

- Guards the exact protocol version (1), the exact allowlisted fields for
  whichever of the fifteen R13 event kinds the line carries, and the bounded
  required fields, before constructing a typed envelope.
- Expects one newline-delimited JSON envelope from the listener.
- Drops malformed, unknown-version, unknown-event, and out-of-bounds input
  with a category-only `DecodeError` that never carries rejected values or
  raw JSON.
- Does not retain raw JSON or expose rejected fields; does not re-validate
  "(bounded)" text fields' length (the overall envelope size bound already
  gates total wire size) but does re-validate label length, matching
  `hook`'s own discipline.

### `claude::state` — `state.rs`

- Guarantees `HarnessKind("claude")` for every session (top-level and
  subagent); every event but `SubagentStop`/`SessionEnd` yields exactly one
  complete snapshot for the session it targets; `SubagentStop`/`SessionEnd`
  each yield exactly one `Gone` tombstone (also for never-seen ids).
- A subagent session is keyed `"{top_native_id}:{agent_id}"`, carries
  `parent_id = Some(top)`, and shares the parent's already-resolved
  `project_id` when the parent is tracked (resolved independently from the
  event's own `cwd` otherwise — event ordering is not guaranteed, R17).
- A tracked session's `pending_tool_use_id` (set by `PermissionRequest`,
  alongside `NeedsYou { kind: Permission }`, or by `Elicitation`, alongside
  `NeedsYou { kind: Question }` — widened 2026-09-07 from a `question: bool`
  flag, `snapshot::NeedsKind`) clears on any
  subsequent accepted event whose own `tool_use_id` (`ClaudeEvent::
  tool_use_id`) matches it — `PermissionDenied`, `ElicitationResult`,
  `PostToolUse`, and `PostToolUseFailure` all qualify, whichever arrives
  first. This is a generic rule keyed on `tool_use_id` equality, not a
  per-event-pair mapping: round 1's bug was assuming a *specific* next event
  clears a specific prior one, which breaks the moment ordering isn't what
  was assumed (a tool's own `PreToolUse` for a given `tool_use_id` fires
  *before* the permission check, never after, so it is never "the next"
  event a naive pairing would wait for). The clearing step (`state.rs`'s
  `clear_pending_tool_use`) runs before the triggering event's own specific
  mapping, so one event can both clear the pending state and carry its own
  effect in the same step.
- Expects a validated envelope in receipt order.
- On project resolution failure, uses the existing documented degraded
  identity fallback and continues processing.
- Does not read transcripts, infer unobserved events, or emit raw hook data;
  does not implement adapter-side expiry (final staleness policy remains
  deferred, R17).

Implementation note vs. the original three-event data model:
`ClaudeTrackedSession` now stores `attention`, `turn_started`,
`current_action`, `recent_actions`, `last_user_prompt`,
`final_assistant_text`, `parent_id`, and (round 2) `pending_tool_use_id` in
addition to `project_id`/`created_at` — the widened event set maps each
event to a specific mutation of this state rather than a constant snapshot,
so there is real state to carry between events (e.g. a tool event's
`Running{turn_started}` reuses whatever `UserPromptSubmit`/`SubagentStart`
last set; `pending_tool_use_id` is the one round-2 field, read and cleared by
`clear_pending_tool_use` before an event's own mapping runs). `last_updated`
is still never stored: it is always the current event's own receipt time,
passed straight to snapshot construction.

### `claude::transcript_tail` — `transcript_tail.rs` (T2, 2026-09-16)

- Reads forward over one transcript file and detects that it was rewritten
  underneath the reader (inode change, or a length shorter than what was
  already consumed), resyncing from byte zero when it was. A question about
  bytes only — no JSON, no session, no Claude concept enters this file, which
  is what makes `transcript_tail_tests.rs`'s real-file rewrite tests (design
  acceptance criterion 4) exercise this in isolation from everything else.
- Does not parse a line, retain more than one pending partial line, or
  decide what to do about an I/O error — that is `transcript_state.rs`'s
  call.
- Compaction, unverified at design time, is now verified (real
  twice-compacted transcript): it appends an `isCompactSummary` line and
  continues the same file, never rewriting it. This module's rewrite
  detection defends against other causes (an external process replacing or
  truncating the file), not against anything compaction does — see
  `transcript_tail.rs`'s own module doc.

### `claude::transcript_decode` — `transcript_decode.rs` (T2, 2026-09-16)

- A pure function, one transcript line in, `Option<TranscriptFact>` out:
  `assistant` lines yield `message.id`/`model`/`usage`, `ai-title` lines
  yield the title, everything else (including a line this design has no
  evidenced need to read at all) decodes to `None`.
- Does not read a file, fold anything across lines, or know what session or
  subagent the line belongs to.

### `claude::transcript_state` — `transcript_state.rs` (T2, 2026-09-16)

- Combines the two mechanisms above per session: keys usage by
  `message.id`, never sums per line (design rule 3 — a message split across
  several content-block lines is stamped with the same whole-call usage on
  each), and computes a session's `usage_for` as its own fold plus every
  child's last-known usage recorded under it, retained past that child's
  `forget_child_reader` (design rule 5) — a session with no children reduces
  to its own fold alone, so `mapper.rs` calls this the same way for a
  top-level session and a parent.
- Does not decide *when* to refresh, derive a subagent's transcript/sidecar
  path, or read the sidecar itself — all `mapper.rs`'s job, since a path
  derivation formula and a one-shot JSON read are Claude-specific wiring
  details this module has no need to know.

### `ClaudeIngressMapper` — `mapper.rs` (T2 addition, 2026-09-16)

`mapper.rs`'s own CONTRACT block is authoritative; in brief, its
`map_and_publish` (the runtime's sole entry point, per the Layer Stack above)
performs the T2 transcript step immediately after the envelope's primary
`CanonicalEvent` is confirmed applied: register a reader on
`SessionStart`/`SubagentStart`, derive a subagent's own transcript/sidecar
paths from its parent's crossed path, refresh, and emit up to two
`SessionMetadataUpdated` companions (the target's own, and — for a
subagent — its parent's usage rollup), each tagged `EventCause::
ExternalObservation` and gated on `ClaudeTranscriptState::is_tracked` so a
session with no transcript involvement never gets a companion at all. These
transcript companions carry explicit no-activity evidence: a file re-read
receipt is transport timing, not proof of harness activity, so it never
advances active-window freshness. Skips entirely on
`SubagentStop`/`SessionEnd` (design rule 4).

### `ClaudeAdapter` — `mod.rs`

- Guarantees serialized receipt-order processing from its input channel and
  provider-neutral events on the shared sink; `HarnessKind("claude")`.
- Expects the runtime to provide a typed envelope channel
  (`ClaudeAdapter::channel`) and to own socket listening and startup order.
- Stops cleanly when its input channel closes; a bad decoded record (a
  non-version-1 protocol, which the decoder makes unreachable from the wire)
  is a category-only drop that cannot panic the task or emit partial state.
- T16 retains each route's own hook-observed `ProcessIdentity`, including
  child routes, and marks a contradictory tuple `IDENTITY_CHANGED` without
  rebinding it.
- The non-mutating checker classifies exactly `PID_ALIVE`, `PID_DEAD`,
  `RECYCLED_PID`, or `INCOMPARABLE`; raw lease category is a separate
  cross-product dimension. It only logs to stderr and leaves the lease,
  heartbeat, publication, registry, and health surfaces untouched.
- `PID_DEAD` and `RECYCLED_PID` paired with an attention-bearing lease are
  distinct blocking findings (`PID_DEAD_WHILE_ATTENTION_BEARING` and
  `RECYCLED_PID_WHILE_ATTENTION_BEARING`); recycled PID evidence is recorded
  separately from a free PID and never folded into incomparable evidence.
- Does not own the listener, configuration, persistence, session control, or
  authenticated completeness claims.

## Assumptions And Fallbacks

- `hook`'s public envelope types remain the sole wire model. Protocol
  changes update the decoder and tests, not shared snapshots.
- `ProjectIdentityCache<GitDirResolver>` is the correct project resolver. If
  a session directory disappears, its documented degraded identity is used
  rather than terminating the adapter (`FALLBACK-OK` cited at the call sites
  in `state.rs`).
- The five-minute staleness recommendation from the original spike is
  provisional. Primary hook events use their local receipt time as activity
  evidence, while transcript metadata companions carry no activity evidence;
  active-window reclassification remains owned by the core. This module does
  not invent adapter-side expiry or removal. Final policy remains deferred
  (R17).
- `Notification`'s three attention-worthy sub-types (`idle_prompt`,
  `permission_prompt`, `agent_needs_input`) are mapped to distinct
  `NeedsKind` values — `Nudge`, `Permission`, and `Question` respectively
  (widened 2026-09-07, `claude.md` R13/R14; `snapshot::NeedsKind`). Every
  other sub-type (`None`, or anything not in this list) still advances only
  `last_updated`, unchanged from the original design. `permission_prompt`/
  `agent_needs_input` also fill the tile's body text from
  `notification_message`, but only when it is currently unset:
  `PermissionRequest`'s own unconditionally-written tool-name-and-argument
  text always wins over this plainer `Notification` fallback for the same
  prompt, regardless of which of the two events arrives first (see
  `state.rs`'s `Notification`/`PermissionRequest` match arms and their doc
  comments for the exact directionality rule). A future need to distinguish
  the remaining, still-unmapped sub-types is a new mapping decision, not a
  bug in this one.
- A `Notification`-driven `NeedsYou` carries no `tool_use_id` to correlate a
  clear against, unlike `PermissionRequest`/`Elicitation` (see `state.rs`'s
  module doc, "`Notification` attention mapping"), so it clears only on the
  next `UserPromptSubmit` (new turn) or `Stop` (turn end); an unrelated
  tool event never clears it (`claude.md` R14: "Unrelated tool progress
  does not clear it"), and a generic `Notification` never downgrades or
  restarts a completed turn's terminal verdict of equal or stronger kind.
  **Known limitation:** if the user rejects
  or aborts a permission prompt whose only observed event was `Notification`
  (no `PermissionRequest`/`PermissionDenied` ever arrived for it) and no
  further event of any kind ever arrives for that session afterward, that
  pending state stays in adapter memory indefinitely — there is nothing
  left to clear it against. This is adapter-internal only and invisible: it
  cannot keep the session's tile on screen, since screen presence is
  core-owned and `W`-bounded (`overview.md` R3.4). Closing the underlying
  retention falls inside the adapter-side staleness/expiry domain
  `claude.md` R17 already defers, not a bug in this mapping; it is not
  fixed here.
- `wire_title` is sourced from `SubagentStart`'s `agent_type` for subagent
  sessions — set at admission time in `ensure_route` when SubagentStart is
  the first event for the child route. When a tool event carrying `agent_id`
  arrives before `SubagentStart` (R17's no-ordering guarantee), the route is
  admitted defensively with `Descriptor::default()` and the later
  `SubagentStart`'s `agent_type` is not applied (existing R17 degradation
  pattern, same as `project_id` sharing). `files_touched` has no
  evidence-backed source and stays empty.
- `PermissionDenied`/`ElicitationResult` have no defined effect beyond the
  generic `pending_tool_use_id` clear — no attention/content mapping of
  their own is invented for them, matching the same "don't map what isn't
  evidenced" discipline applied to `Notification`.
- `PreToolUse` for a tool name in the small, named `HUMAN_ANSWER_TOOL_NAMES`
  list (currently `AskUserQuestion` only, `state.rs`) sets
  `pending_tool_use_id`/`NeedsYou { kind: Question }` instead of `Running`,
  reusing the same generic `tool_use_id` clearing `PermissionRequest`/
  `Elicitation` already use (2026-09-07). This list is not audited against
  Claude Code's full tool set — it reflects only what has been directly
  observed or reasoned about for tools that hand the whole turn to a human
  directly. The captured `AskUserQuestion` flow also emits a no-ID
  `PermissionRequest` and a generic notification; those are duplicate
  attention signals, not evidence that the question tool lacks its own stable
  ID. A future tool
  found to have the same shape belongs in the list, not a new `PreToolUse`
  match arm.
- **Tracked implementation gap:** today the tile shows the
  `NeedsYou { kind: Question }` badge from the mapping above next to
  `current_action = "running: AskUserQuestion"` text — `action_line.rs`'s
  generic fallback. The real `AskUserQuestion` capture now confirms
  `tool_input.questions[].question`; implementation still needs an
  `action_line.rs` case rendering `"asking: {question text}"`. Badge and text
  disagree until that capture-backed case is implemented.

## Validation Scenarios (all covered by tests)

- A real envelope delivered through a test Unix socket is decoded, admitted
  by the adapter, and yields a Claude snapshot with canonical project
  identity (`tests/claude_adapter.rs` feature test).
- Each of the fifteen R13 events round-trips its own R14 fields end to end:
  `hook::parse_hook_input` -> `serialize_envelope` -> `wire::decode_envelope`
  (`hook.rs`/`wire.rs` unit tests), and into a snapshot's attention/content
  fields (`state.rs` unit tests).
- A bounded field longer than `MAX_FIELD_BYTES` is truncated with a marker,
  not dropped; a label longer than `MAX_LABEL_LEN`, or missing where
  required, drops the whole event (`hook.rs` unit tests).
- A large-but-under-cap raw payload (e.g. a 1.5 MiB `PostToolUse` with a
  large `tool_response`) is accepted and truncated, not whole-dropped
  (`hook.rs` unit test, round 2).
- The generic `tool_use_id` exit path clears on both the approval path
  (`PermissionRequest` then a matching `PostToolUse`) and the denial path
  (`PermissionRequest` then a matching `PermissionDenied`), and a mismatched
  `tool_use_id` does not clear an unrelated pending permission (`state.rs`
  unit tests, round 2).
- `agent_transcript_path` never survives any event kind. `transcript_path`
  survives only on `SessionStart`/`SubagentStart` (amended 2026-09-16, T2)
  and is dropped exactly as before on the other thirteen; any field not
  named in R14's table is discarded even on a known event (`hook.rs`/
  `wire.rs` unit tests, `tests/claude_ingress.rs`).
- A tool event carrying `agent_id` creates and updates a distinct subagent
  session, sharing the parent's project identity; `SubagentStop` tombstones
  it independently of the parent; a subagent tool event that arrives before
  `SubagentStart` creates the subagent defensively with `Descriptor::default()`
  — wire_title from a later `SubagentStart` is not applied in this case
  (`state.rs` unit tests).
- A `StopFailure`/`SessionEnd` on the top-level session behaves exactly as
  before this widening (`state.rs` unit tests + integration).
- Malformed, unknown-version, and unknown-event wire input emits no event
  and does not terminate the adapter (wire unit tests + adapter integration).
- A missing project directory degrades one snapshot without stopping the
  task (fixture resolver in `state.rs`; real resolver in integration).
- Same native id across Claude and OpenCode stays distinct.
- T2 (2026-09-16): a top-level session's tile shows its real `ai-title` and
  a `message.id`-keyed usage fold, not a naive per-line sum
  (`mapper_tests.rs`); a subagent's tile shows its sidecar title
  (`description` -> `name` -> `agentType`) and model while still running,
  established at `SubagentStart` (`mapper_tests.rs`); a parent's usage rolls
  up a live and a tombstoned child's last-known usage
  (`transcript_state_tests.rs`); a real file truncate, shorter-file replace,
  and inode swap all recover correct totals (`transcript_tail_tests.rs`);
  and a child's usage growing that does not change the `message.id`-keyed
  fold, or a rollup update carrying the identical total, does not renew a
  session's liveness lease, while a genuine change does
  (`mapper_tests.rs::parent_rollup_renews_liveness_on_real_change_but_not_
  on_an_unchanged_reread`).

## Open Questions

Operational proof — authenticated lifecycle ordering under a real registered
hook, startup-gap/foreground discovery, async-hook viability for successful
sessions, and exit-path reliability — remains open per `claude.md` R17's
`[REVIEW]`; the event/field schema itself is now evidence-backed and is not
part of that remaining gap.
