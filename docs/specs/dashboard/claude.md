# Agentgrid — Claude Monitoring (Hook Ingress)

## Purpose

How agentgrid monitors Claude Code as a second, opt-in, read-only
harness. Claude is the only harness in this spec tree that agentgrid
cannot poll: the integration seam is a command hook the user adds to their
own Claude settings, which forwards a strict, bounded lifecycle-and-activity
envelope over a local Unix socket — the tool being called, its arguments and
result, the prompt and final assistant text, and subagent identity, each
individually size-bounded, never the raw transcript. This file specifies
what a user observes when they configure, use, and remove that capability,
what agentgrid will and will not claim about Claude sessions, and the
exact boundary on what may cross from a hook into agentgrid. It is
the sixth agentgrid spec file; the other five (`overview.md`, `client.md`,
`layout.md`, `visuals.md`, `interactions.md`) describe the shared
agentgrid those sessions render into (`docs/specs/CLAUDE.md`'s File
organization table).

Source: `tasks/2026-09-03-claude-dashboard-support.plan.md` (Claude sections),
evidence baseline `tasks/spikes/2026-09-03-claude-dashboard-support/`
(EVIDENCE.md, redacted-schemas.md), and the T01 deferrals in
`tasks/2026-09-03-claude-dashboard-support/deferred.md`. R13/R14/R15/R17 were
revised on 2026-09-05 against the published Claude Code hooks reference
(https://code.claude.com/docs/en/hooks, fetched 2026-09-05) and a live capture
from this repository's own Claude session, which resolves the R13 `[REVIEW]`
question the T01c baseline could not: every field this spec now allowlists
is a documented field on the named event's hook payload, not an inference.

## Contents

- [Scope](#scope) — what this file covers and what it explicitly does not
- [Manual opt-in hook configuration](#manual-opt-in-hook-configuration) — R11
- [Removal and deactivation](#removal-and-deactivation) — R12
- [Event allowlist](#event-allowlist) — R13
- [Bounded activity fields](#bounded-activity-fields) — R14
- [Bounded versioned local socket ingress](#bounded-versioned-local-socket-ingress) — R15
- [One complete bounded envelope per event](#one-complete-bounded-envelope-per-event) — R15.1
- [Best-effort degraded delivery](#best-effort-degraded-delivery) — R16
- [Completeness boundary and the authenticated end-to-end gate](#completeness-boundary-and-the-authenticated-end-to-end-gate) — R17

No child spec files — this is a leaf file; see `docs/specs/CLAUDE.md`'s
File organization table for the full six-file map.

## Scope

Covered: what the user must do for Claude monitoring to exist at all
(R11), how it is turned off (R12), which Claude hook events are accepted
(R13), what data may cross from Claude into agentgrid and what may
never (R14), the local socket and envelope contract (R15-R15.1), behavior
when agentgrid is absent or overwhelmed (R16), and the documented
completeness limits pending the authenticated end-to-end gate (R17).

Not covered: how Claude sessions are turned into agentgrid tiles or
attention states after they cross the boundary — that is the adapter's
mapping, fed only identity, project, and the bounded activity fields this
file's R13/R14 allow through, with presentation following the shared rules
(see dashboard/visuals.md R6) and (see dashboard/layout.md R5.3); the
operation of agentgrid's own listener process; and anything about the
  authenticated, real-session Claude flow beyond the captured successful
  question path (see R17).

## Manual opt-in hook configuration

- **R11** — Claude monitoring is opt-in and manual: agentgrid shows a
  Claude session only after the user configures Claude Code's command hooks
  to run agentgrid's hook helper on Claude lifecycle events. The helper
  is the standalone command `agentgrid claude-hook`: each hook entry binds
  one supported event (R13) to that command, and Claude runs the command
  with that event's payload on stdin whenever the event fires. The user
  chooses the scope — Claude Code's user-level or project-level hook
  settings — and nothing in the system ever installs, writes, edits, or
  registers those entries; neither starting nor running agentgrid
  creates, modifies, or reads any Claude settings file. In normal mode agentgrid
  opens the listener the helper writes to (R15-R16) before its
  adapters start, so a configured hook's events reach agentgrid. With
  no hooks configured, agentgrid is a pure OpenCode agentgrid: no Claude
  session ever appears in it and nothing about Claude is touched.

  Scenario: Given a user has never configured Claude hooks, when they start
  agentgrid and use Claude Code normally, then agentgrid shows only
  OpenCode sessions and no Claude configuration file is created or modified
  — the hooks are the sole switch, and they are off.

  **Permission-prompt coverage needs two hook entries, not one (added
  2026-09-07).** A session blocked at a permission prompt (`visuals.md`
  R6.7's permission sub-state) is reported to Claude Code's hook system by
  two different events, not one, and a hook configuration that wires only
  one of them misses whatever the other alone would have reported:
  - `PermissionRequest` fires immediately, the moment Claude requests the
    user's approval, and carries the tool name and its argument detail
    (R13/R14).
  - `Notification` with `notification_type: permission_prompt` fires only
    as a fallback, roughly six seconds later, and carries just Claude's own
    generic prompt text, not the tool detail `PermissionRequest` carries
    (R13/R14).
  Both must have their own hook entry bound to `agentgrid claude-hook`
  (R13's allowlist already accepts both) for a permission-blocked session
  to reliably show its permission badge — this was the exact configuration
  gap behind a real session that sat at a permission prompt without ever
  showing as needing attention. Wiring only `PermissionRequest` leaves a
  session's permission badge dependent on that one event alone ever firing
  for every kind of permission prompt Claude can raise; wiring only
  `Notification` gives every permission-blocked session a badge, but always
  the slower, less detailed one, never the immediate, detailed one
  `PermissionRequest` would have given it. Without both hook entries
  configured, the permission-badge capability does not work reliably — this
  remains opt-in, manual configuration exactly as stated above, not
  something agentgrid enables or wires for the user.

  Scenario: Given a user has wired only `PermissionRequest` to `agentgrid
  claude-hook` and their Claude session hits a permission prompt, when that
  prompt's `PermissionRequest` event is dropped or never fires for that
  prompt type, then agentgrid never shows the session's permission badge —
  not until `Notification` is also wired to the same command as a fallback.

## Removal and deactivation

- **R12** — Removing the hook entries a user added (or uninstalling agentgrid) disables Claude monitoring completely and permanently for that
  user's configuration. Because agentgrid never wrote those entries,
  the only user action is deleting them: with no entry invoking
  `agentgrid claude-hook` (R11), no event is ever forwarded, there is no
  cleanup step and no repair, and no leftover setting silently re-enables
  forwarding later. When agentgrid stops, it closes its listener and
  removes the listener's socket (R16), so a removed capability also leaves
  no stale socket behind.

  Scenario: Given a user has configured hooks and then deletes them from
  their Claude settings, when they continue using Claude Code, then agentgrid
  receives no Claude events — nothing is forwarded, nothing is
  retained to replay later, and no file exists that could re-enable
  monitoring by itself.

## Event allowlist

- **R13** — An event is accepted only if it answers one of three questions a
  session tile exists to answer: **is it alive and what is it doing**
  (`SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`,
  `SubagentStart`), **does it need me, and has that cleared**
  (`PermissionRequest`, `PermissionDenied`, `Elicitation`,
  `ElicitationResult`, `Notification`), or **did it finish, and how**
  (`Stop`, `StopFailure`, `SessionEnd`, `SubagentStop`,
  `PostToolUseFailure`). That is **fifteen events**. `Notification` sits in
  the second bucket because its documented `notification_type` values
  include attention-worthy states (`agent_needs_input`, `permission_prompt`,
  `idle_prompt`) even though its own sub-type set overlaps the dedicated
  permission/elicitation events above — R14 admits the label for that
  reason. The adapter maps `idle_prompt` to a plain needs-you nudge,
  `permission_prompt` to the needs-you permission sub-state, and
  `agent_needs_input` to the needs-you question sub-state (widened
  2026-09-07 from a single question/not-question flag to the three
  sub-states `visuals.md` R6.7 now names). A `PreToolUse` for a small,
  named set of Claude Code tools that hand the whole turn to a human
  directly (`AskUserQuestion` as of 2026-09-07) is mapped to the same needs-you
  question sub-state, for
  the same reason — the adapter's only signal for these tools is the tool
  call itself, and this mapping is adapter-owned, outside this file's
  implementation scope, exactly like the other mappings in this paragraph.
  An absent or unrecognized subtype
  leaves the session's existing attention state unchanged; the mapping remains
  adapter-owned, outside this file's implementation scope (see Scope above).
  Every other
  event name is ignored as a no-op: not forwarded, not retained, nothing
  about agentgrid's view changes. Excluded events fail the same three
  questions, not an unstated one:

  - `CwdChanged` — redundant, not missing. Every accepted event already
    carries the session's current `cwd` (R14); a change is observable on
    the next event of any kind without a dedicated one. (Project-region
    grouping must re-derive from each event's own `cwd`, never freeze on
    the first-seen value, or this redundancy argument does not hold.)
  - `MessageDisplay`, `PostToolBatch`, `FileChanged` — excluded by a rate
    rule, not a semantic one: R16's cost model assumes one hook process per
    discrete lifecycle moment. A per-token or per-batch event would change
    the process-spawn rate by an order of magnitude and break that model.
    Any future event that fires more than once per tool call or turn is
    excluded on this same rate ground before its semantics are even
    considered.
  - `UserPromptExpansion`, `TaskCreated`/`TaskCompleted`, `ConfigChange`,
    `InstructionsLoaded`, `DirectoryAdded`, `WorktreeCreate`/
    `WorktreeRemove`, `PreCompact`/`PostCompact`, `PreModelSwitch`/
    `PostModelSwitch`, `Setup` — none answers any of the three questions:
    they describe environment or configuration state, not session activity
    or attention.
  - `TeammateIdle` — **[REVIEW: OPEN]** this is the needs-you signal for
    Claude's agent-team/teammate model, which this repository's own Claude
    sessions actually use, so excluding it risks missing that case
    entirely. Not decided here because the published hooks reference does
    not state whether a teammate fires under its own `session_id` or the
    lead's (everything in R15 keys on `session_id`; if teammates share the
    lead's id there is no slot to hold separate teammate state). Deferred
    to the live-proof phase (R17) to observe directly rather than guess.

  Scenario: Given a configured hook fires a `PreToolUse` event, when the
  hook helper processes it, then an envelope carrying that tool's name and
  bounded argument preview is forwarded — see R14.

  Scenario: Given a configured hook fires a `Notification` event with
  `notification_type: permission_prompt`, when the hook helper processes it,
  then the session is represented as needing the user's attention with the
  permission sub-state (`visuals.md` R6.7) — distinct from the question
  sub-state a plain `agent_needs_input` produces; an absent or unrecognized
  subtype leaves its existing attention state unchanged.

  Scenario: Given a configured hook fires a `WorktreeCreate` event, when the
  hook helper processes it, then nothing is sent over the socket and agentgrid's
  view of that session is unchanged — the event is a silent
  no-op.

  Scenario: Given `PreToolUse` starts `AskUserQuestion` with a tool-use ID,
  when a matching successful `PostToolUse` arrives after the user answers,
  then agentgrid closes that tool and clears its correlated question wait.

## Bounded activity fields

- **R14** — From an accepted event, the following may cross from the hook
  into agentgrid, by exact field — every field named here is a
  documented field on that event's own hook payload (see the Source note
  above); nothing here is inferred:

  | Event | Fields carried |
  |---|---|
  | `SessionStart` | `source` (closed set), `model` (label) |
  | `UserPromptSubmit` | `prompt` (bounded) |
  | `PreToolUse` | `tool_name` (label), `tool_use_id` (label), `tool_input` (bounded, serialized), optional `prompt_id` (label), `agent_id` (label), `agent_type` (label) |
  | `PostToolUse` | `tool_name`, `tool_use_id`, `tool_input` (bounded), `tool_response` (bounded JSON value: object or string), optional `prompt_id`, `agent_id`, `agent_type` |
  | `PostToolUseFailure` | `tool_name`, `tool_use_id`, `tool_input` (bounded), `error` (bounded), `error_type` (label), `agent_id`, `agent_type` |
  | `PermissionRequest` | `tool_name` (label), `tool_input` (bounded), optional `prompt_id` (label), optional `tool_use_id` (label when present) |
  | `PermissionDenied` | `tool_name` (label), `tool_use_id` (label), `denial_reason` (bounded) |
  | `Notification` | `notification_type` (label), `message` (bounded), `prompt_id` (label when present) |
  | `Stop` | `last_assistant_message` (bounded), `agent_id` (label), `agent_type` (label) |
  | `StopFailure` | `error_type` (label) |
  | `SubagentStart` | `agent_id` (label), `agent_type` (label), `agent_prompt` (bounded) |
  | `SubagentStop` | `agent_id` (label), `agent_type` (label), `last_assistant_message` (bounded), `stop_reason` (label) |
  | `Elicitation` | `tool_use_id` (label), `server_name` (label), `elicitation_request` (bounded) |
  | `ElicitationResult` | `tool_use_id` (label), `server_name` (label), `user_response` (bounded) |
  | `SessionEnd` | `reason` (closed set) |

  Correlation is used only when the payload supplies it. A successful
  `PostToolUse` closes the open tool carrying the same `tool_use_id` and clears
  an active human wait only when that wait is related to that same ID. This is
  captured for `AskUserQuestion`. `PermissionRequest` is accepted without a
  tool ID. The Claude adapter privately joins it to an accepted open tool only
  when `prompt_id + tool_name` identifies exactly one candidate. A notification
  is joined only when its `prompt_id` identifies exactly one open tool. These
  private joins attach that real tool ID before shared session reduction;
  the private binding also carries the top-level/subagent session that owns the
  tool. An attention event without `agent_id` therefore reaches that owning
  session only when the binding is exact. Ambiguity remains top-level and
  uncorrelated, with no “most recent tool” or child guess.

  Multiple signals carrying or safely joined to the same tool ID describe one
  wait, not simultaneous waits. The first primary request kind remains
  authoritative; detailed request/tool text may replace generic notification
  text, while generic notification text never overwrites detailed text. Thus
  the captured `AskUserQuestion` stays a question even though it is followed by
  a permission request and generic permission notification. An uncorrelated permission or
  notification wait is not cleared by an unrelated tool terminal. Permission
  resolution clears a correlated wait only when an accepted `PermissionDenied`
  or `ElicitationResult` carries the same tool ID. That resolution does not by
  itself claim the underlying tool finished. No-ID permission resolution,
  question failure, and question cancellation remain unsupported until their
  actual payload relationships are captured. Agentgrid models one active human
  wait per session in this release; a second simultaneous wait does not replace
  the first or create a second UI item. A new ID-correlated wait does replace a
  prior uncorrelated wait because it is the more precise current blocker. A new
  user turn or an explicit turn end retires an uncorrelated wait, but neither
  closes any tool. Unrelated tool progress does not clear it. A generic
  notification not joined to a tool never downgrades or restarts a completed
  turn's terminal verdict of equal or stronger kind: an `idle_prompt` arriving
  after a turn that ended on a question leaves the question badge and its
  clock unchanged. A detailed request (`PermissionRequest`, `Elicitation`,
  `AskUserQuestion`) still replaces it.

  Scenario: Given a turn ended with a question badge, when an `idle_prompt`
  `Notification` arrives 60 seconds later, then the question badge and its
  "waiting for" clock remain unchanged — the weaker nudge does not
  downgrade or restart the stronger question verdict.

  Scenario: Given an uncorrelated permission notification remains active, when
  the user begins a new turn, then the old wait clears before the new turn is
  shown; given instead only an unrelated parallel tool progresses, then the
  wait does not clear from that ambiguous evidence.

  Scenario: Given an `Elicitation` wait is correlated to tool ID `c10`, when an
  accepted `ElicitationResult` for `c10` arrives, then the human wait clears but
  tool `c10` remains open until its own terminal; a result for another ID or a
  no-ID wait clears nothing.

  `Notification`'s `message` field is consumed rather than
  discarded once forwarded (2026-09-07): for `permission_prompt` and
  `agent_needs_input`, it fills the permission/question tile's body text
  (`layout.md` R5.3's needs-you/question elastic block) — but **only when
  that text is not already showing something more detailed**.
  `PermissionRequest`'s own tool-name-and-argument text always wins over
  this plainer fallback for the same permission prompt, regardless of which
  of the two events arrives first, because a real permission prompt fires
  both. `idle_prompt` never fills tile body text from
  `message` this way — a plain nudge's tile shows only the
  wire title.

  Every event also carries `session_id`, `cwd`, the event name
  (`hook_event_name`), `prompt_id` when present, and `received_at` — the local time agentgrid
  received the event, never a Claude timestamp. `transcript_path` and
  `agent_transcript_path` are never read by name and never cross this
  boundary under any event — agentgrid does not follow them to the
  transcript (see R17). Any field not named in the table above, and any
  unrecognized field on a named event, is discarded before anything leaves
  the hook helper and never appears in the delivered envelope, in any log
  line, in retained state, or anywhere Claude's output could surface it.

  A field marked "(bounded)" is UTF-8 byte-capped per R15 rather than
  dropped whole: content past the cap is cut at a valid UTF-8 boundary and
  the field carries a trailing truncation marker. `tool_input` and a
  non-string `tool_response` are serialized to compact JSON text before the
  same cap applies; a string `tool_response` is bounded directly. Inside the
  Claude adapter only, already-bounded `tool_input` may be parsed transiently
  to extract allowlisted action/permission display fields. Invalid or
  truncation-broken JSON falls back to the generic tool-name display. The
  parsed value is never retained, logged, included in shared session state, or
  sent to the dashboard core. `tool_response` is not treated as a general
  source from which uncaptured lifecycle semantics may be inferred.

  Scenario: Given a bounded `Bash` input contains valid JSON with a `command`,
  when the Claude adapter renders its action, then it may parse that bounded
  input and retain only the rendered command text; given truncation made the
  JSON invalid, then it uses the generic `running: Bash` fallback and exposes
  no raw or partially parsed JSON.

  A field marked "(label)" (`tool_name`, `tool_use_id`, `prompt_id`, `agent_id`,
  `agent_type`, `notification_type`, `error_type`, `stop_reason`,
  `server_name`, `model`) is an opaque, open-ended value validated only
  against the R15 length bound, never against a fixed value set, because
  tool and agent names come from an open, user-extensible set (an MCP tool
  name, for example) and a documented "e.g." example list is not a closed
  one. `denial_reason` is "(bounded)" free text, not a label — it is
  Claude's own explanation of why a tool was denied, not a short opaque
  code. Only `source`
  (`SessionStart`) and `reason` (`SessionEnd`) are closed sets, validated
  against the specific documented values already listed under R13's
  history; every other label is length-only. A label over its length bound
  drops the whole event, the same as an invalid `session_id` or `cwd`
  (R15); a bounded free-text field over its length is truncated, never
  dropped (above).

  Allowlisted content — every field in the table above, once it has
  crossed the boundary — is treated as sensitive for as long as agentgrid
  holds it, and that "as long as" is bounded: it exists only in
  memory, only for the lifetime of the tracked session it belongs to.
  `SessionEnd`/`SubagentStop` (R13) already remove that session's tracked
  state as a tombstone (no separate retention step is needed or added by
  this requirement); the session's content does not outlive that removal.
  This bound has a known gap, not a hidden one: if `SessionEnd` is never
  observed — the Claude process crashes, or the event is one of the ones
  R16's rate paragraph drops under load — that session's content is held
  for as long as agentgrid keeps running, the same discovery-less gap
  R17 already claims for the session's existence generally. No independent
  time- or idle-based eviction exists for Claude content today. This
  retention is in-memory adapter state only. Screen presence remains
  core-owned and `W`-bounded (`overview.md` R3.4), but an open turn or tool
  produces state-derived heartbeat snapshots; if its terminal is missing,
  those updates and the retained content can continue for the lifetime of
  agentgrid. This is not evidence of continued Claude execution.
  While tracked, it is never written to a log line (the existing
  category-only logging discipline applies to accepted content exactly as
  it already applies to rejected content), never persisted to disk, and
  never included in a crash report or panic message — this is a claim
  about agentgrid's behavior that a QA pass should confirm directly
  (grep for any state-dump/snapshot-to-disk path and prove Claude content
  is excluded from it) rather than take on the strength of this sentence
  alone. This replaces the previous "metadata-only" guarantee, which is no
  longer this file's privacy position — content now crosses by design —
  but the fields that still never cross under any event are unchanged:
  `transcript_path` and `agent_transcript_path` are never read by name and
  never appear anywhere in agentgrid (see below), and any field not
  named in the table above is discarded the same way it always was.

  Scenario: Given a `PostToolUse` payload whose `tool_response` is 40 KiB of
  file content, when the hook helper parses and forwards the event, then
  the delivered envelope carries the tool name and a `tool_response` field
  truncated to the R15 per-field bound with a truncation marker — the event
  is still forwarded, not dropped.

  Scenario: Given the captured `AskUserQuestion` sequence contains a
  `PermissionRequest` with no `tool_use_id`, a `Notification` whose text field
  is `message`, and a `PostToolUse` whose `tool_response` is an object, when the
  helper processes those records, then all three are accepted and bounded
  without inventing a permission correlation.

  Scenario: Given `PreToolUse` has admitted one open `AskUserQuestion` tool for
  prompt `p1`, when the captured no-ID `PermissionRequest` with the same `p1`
  and tool name and the later generic notification arrive, then all three
  signals remain one ID-correlated question wait and its detailed question text
  is not replaced; given two matching open candidates instead, no ID is guessed.

  Scenario: Given a `SessionStart` payload contains a `transcript_path` and
  an unknown field, when the hook helper parses and forwards the event,
  then the delivered envelope contains `source`/`model` plus the common
  fields, and neither the transcript path nor the unknown field appears in
  the envelope, in logs, or in anything agentgrid retains.

## Bounded versioned local socket ingress

- **R15** — Each accepted event is forwarded as one envelope: a single
  newline-delimited JSON object carrying a protocol version (`1` in this
  release) plus the allowlisted record, and the socket it is sent to is a
  Unix socket scoped to the same user — an explicit per-user path, or a
  per-user location such as the user's runtime directory or home — never a
  shared, system-wide fallback. Two different kinds of limit apply, and
  they never both reject the same oversized content:

  - **Whole-event drops** (nothing sent): a hook payload larger than 2 MiB
    (raised from 64 KiB, then 256 KiB — a bounded field's *raw*, untruncated
    size can legitimately be several hundred KiB, e.g. a `Read` of a large
    file, and the parser must be able to read a payload that big before it
    can truncate anything out of it); a session id longer than 128 UTF-8
    bytes; a working directory longer than 4096 UTF-8 bytes; or any R14
    "(label)" field over 256 UTF-8 bytes. Above 2 MiB is a residual, rare
    case (a very large minified file or JSON tool result), not the common
    path R14's truncation is designed for; the tile's behavior when this
    drop happens is the same as any other dropped event under R16's rate
    paragraph below — accepted publications remain complete, but the tile may
    miss an action or retain an open lifecycle whose terminal was dropped.
  - **Truncation, not a drop** (event still sent): any R14 "(bounded)" field
    is capped at 4096 UTF-8 bytes, cut at that boundary with a truncation
    marker — this is the *only* thing the 2 MiB raw-payload limit and the
    24 KiB envelope limit (raised from 8 KiB — the largest event,
    `PostToolUse`, carries two bounded fields plus labels) exist to make
    room for. A payload's raw content field being oversized is never by
    itself a reason the event is dropped whole.

  Nothing partial is ever sent for a whole-event drop.

  Scenario: Given a hook payload whose session id is longer than the
  128-UTF-8-byte bound, when the hook helper parses it, then the entire
  event is dropped and nothing is written to the socket.

  Scenario: Given a `PostToolUse` payload whose raw, undelivered
  `tool_response` is 300 KiB (well under the 2 MiB whole-payload limit, well
  over the 4096-byte field cap), when the hook helper parses it, then the
  event is accepted and forwarded with `tool_response` truncated to 4096
  bytes — the 300 KiB size alone never triggers a whole-event drop.

### One complete bounded envelope per event

- **R15.1** — A valid payload (all of R15's bounds satisfied) arrives as
  exactly one complete envelope: the listener receives exactly one line — a
  versioned JSON envelope ending in a newline and within the R15 size bound —
  never a partial write, never a truncated line, and never a second line.
  Nothing about the envelope's one-per-event shape depends on which
  allowlisted event it carries.

  Scenario: Given a valid hook payload, when the hook helper sends it, then
  the listener receives exactly one line: a versioned JSON envelope ending
  in a newline.

## Best-effort degraded delivery

- **R16** — The hook helper never delays, blocks, or fails Claude. If agentgrid's
  listener is absent, unreachable, busy, or full, the helper
  finishes successfully without sending, and Claude continues exactly as if
  the hook had not fired. The entire delivery attempt — from resolving the
  user-scoped socket path through checking the socket file to connecting
  and writing — runs on a single deadline of at most half a second, and the
  helper gives up as soon as that budget expires, so a hook never waits
  more than half a second for delivery and no part of the attempt (metadata
  checks included) can run past it. A malformed event, an unknown event, or
  a dropped record has the same effect: success, silence, no impact.
  Concurrent short-lived hooks are independent — one slow or failing helper
  cannot affect another session's delivery.

  The listener side is equally non-blocking and bounded. Normal agentgrid
  startup binds the listener before any adapter starts; if no user-scoped
  socket path can be established (R15) or binding fails, Claude monitoring
  is simply unavailable and the OpenCode agentgrid continues normally. The
  listener serves short-lived concurrent hook connections up to a fixed
  bound; a connection that is malformed, carries an unknown version or
  event, is out of bounds, oversized, unterminated, silent past its read
  deadline, or carries more than one frame is dropped without affecting any
  later connection. When agentgrid stops, the listener is shut down and
  its socket is removed (best effort), so a later agentgrid takes the path
  over cleanly.

  Scenario: Given agentgrid is not running when a configured hook
  fires, when the hook helper runs, then it exits successfully and quickly
  and the user's Claude session proceeds with no error and no delay —
  nothing about the absence is visible to the user.

  **Rate.** R13's allowlist (`PreToolUse`/`PostToolUse` per tool call) means
  a session doing many small tool calls in quick succession — a bulk edit
  run, for example — forks one hook process per event, each opening a
  connection to the listener. The listener accepts at most 8 connections at
  once; a connection beyond that bound waits for a free slot within the
  same per-hook delivery deadline above, and if none frees up in time it is
  dropped exactly like an absent listener — same outcome, same harmlessness
  to Claude. This is where the "never delays... Claude continues exactly as
  if the hook had not fired" language above stops being the typical case:
  a hook caught behind a full bound can wait close to the full half-second
  deadline before giving up, not near-zero time — still within the stated
  bound, but the flood path is measurably slower than the ordinary one, not
  identical to it. On agentgrid side, a burst that drops some events never
  creates a partial core update: every publication is a complete snapshot.
  The visible consequence can be missing recent activity, a lagging current
  action, or an open turn/tool that remains state-derived-heartbeat-fresh
  because its terminal was dropped. Agentgrid does not infer the missing
  event.

  Scenario: Given a session fires 20 `PreToolUse`/`PostToolUse` events
  within one second, when more than 8 of their hook processes are
  connecting at once, then the excess wait for a slot and the slowest are
  dropped after the delivery deadline — later accepted publications remain
  complete snapshots, but agentgrid does not reconstruct any dropped event.

## Completeness boundary and the authenticated end-to-end gate

- **R17** — Agentgrid claims no completeness for Claude sessions: it
  shows only sessions the configured hooks delivered while agentgrid
  was running. A session that started before agentgrid, or while agentgrid
  was down, is absent until a later observed event for it
  arrives — and if none ever arrives, it never appears. Agentgrid never
  scans transcripts, history, or session lists to fill that gap, and never
  opens `transcript_path`/`agent_transcript_path` even though every event
  carries it (R14) — activity comes from the hook payload only, never from
  reading the session's own recorded output. Wiring the listener into
  agentgrid startup changes none of this: the capability remains
  discovery-less and replay-less.

  Open turns and tools still receive the shared 30-second state-derived
  heartbeat (`overview.md` R3.4), without any new Claude I/O. Because delivery
  is incomplete, a dropped terminal may leave such state open and fresh
  indefinitely. This is not a completeness or execution claim. Dismissing the
  tile hides it across those heartbeats until the next accepted real event
  (`interactions.md` R7.2).

  [REVIEW: the R13 event/field set and successful interactive
  `AskUserQuestion` path are now evidence-backed by a real registered-hook
  capture (`tasks/spikes/2026-09-08-question-tool-events.md`). It confirms an
  ID-bearing `PreToolUse`, a no-ID `PermissionRequest`, `Notification.message`,
  and matching object-valued `PostToolUse`. What remains open is permission
  resolution, question failure/cancellation, general authenticated lifecycle
  ordering, startup-gap/foreground discovery, async-hook viability,
  exit-path reliability, and
  whether `TeammateIdle` (R13) fires under a teammate's own `session_id` or
  the lead's — undocumented, and this repository's own sessions can
  exercise it directly. Closing this REVIEW requires registering the hook
  against a real session and recording that evidence — tracked as the
  live-proof step of the 2026-09-05 revision, not a further schema spike.]

  Scenario: Given a Claude session starts while agentgrid is not
  running, when agentgrid starts later, then that session does not
  appear until a later observed hook event for it arrives — and if no such
  event ever arrives, it never appears, with no transcript or history scan
  ever performed.
