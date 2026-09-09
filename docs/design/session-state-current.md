# Session state: current architecture

**Status:** current-state architecture record. This document describes the
implementation that exists in this worktree. It is not the design for the
proposed shared tool-call-aware state machine.

**Scope:** the session-state path from Claude Code hooks and OpenCode SSE/REST
through the adapter boundary, core live storage, `W` reclassification, render
projection, naming cleanup, and dismissal.

## Reading guide

The current-state diagram is the companion artifact for this document:

- [Current architecture diagram](../../tasks/2026-09-08-session-state-current-model.excalidraw)
  (editable Excalidraw source)
- [Current architecture preview](../../tasks/session-state-current-model-preview.png)

The most authoritative implementation links are collected in the [source and
authority index](#source-and-authority-index). Code links are intentionally
paired with `file::symbol` ownership labels so that a reader can distinguish a
wire fact from an adapter decision and from a core display rule.

## Evidence status

Claims in this document use one of these labels:

| Label | Meaning |
|---|---|
| **Captured payload** | Field or event was present in a saved live Claude or OpenCode capture. |
| **Test fixture** | Behavior is exercised by a repository unit/integration test or fixture. |
| **Parser type** | The Rust parser/decoder or adapter match arm accepts or represents it. This is not proof that the real harness emitted it. |
| **Project doc** | A repository specification, spike, or module contract states it. |
| **Inference** | A conclusion from the implementation's control flow or from combining other evidence; it is not a captured wire fact. |

The distinction matters most for Claude. The typed contract currently admits
fifteen event variants, but the available authenticated-looking live capture
does not conform to several of those parser shapes. “Accepted” below means
accepted by the current parser unless the table explicitly says “captured and
accepted.”

## 1. Architecture at a glance

There is no generic state machine shared by the two harnesses today. Each
adapter owns a different in-memory state representation and emits provider-
neutral whole snapshots. The core does not receive fine-grained lifecycle
events.

```mermaid
flowchart LR
  subgraph Claude[Claude Code lane]
    CH[command hooks]
    HP[hook.rs\nparse_hook_input\n15-variant allowlist]
    CW[Unix socket +\nwire.rs decode_envelope]
    CS[claude/state.rs\nClaudeState::process]
    CH --> HP --> CW --> CS
  end

  subgraph OC[OpenCode lane]
    OS[GET /api/event SSE]
    OR[GET /api/session\nGET /message REST]
    OM[opencode/mod.rs\nhandle_sse_event]
    OT[TrackedSession +\nToolCallTracker]
    OB[reconcile.rs\nbuild_snapshot]
    OS --> OM --> OT
    OR --> OB
    OT --> OB
  end

  CS --> E[SessionEvent\nSnapshot | Gone]
  OB --> E
  E --> L[shell/live.rs\nLiveState latest snapshot map]
  L --> R[shell/reclassify.rs\nW + child freshness]
  R --> V[mosaic/view.rs\nrender state]
  V --> M[mosaic/layout.rs + block.rs\nTUI]
  E --> N[naming/claim_map.rs\nclaim/release]
  A[shell/app.rs\ndismissal + activity] --> L
  L --> A
  R --> A
```

### Boundary invariant

`crates/dashboard/src/adapter.rs::SessionEvent` has exactly two variants:

- `Snapshot(Box<SessionSnapshot>)`: a complete replacement for one session;
- `Gone(SessionId)`: an explicit tombstone.

The core never sees Claude wire records, OpenCode `Event` values, raw tool
names, call IDs, or argument objects. `SessionSnapshot` is the only state
shape crossing the boundary. This is an implemented boundary, not merely an
intended layering rule. **Parser type / Project doc**

The state machine, insofar as one exists today, is therefore adapter-side:

- Claude folds one typed hook envelope at a time in
  `crates/dashboard/src/claude/state.rs::ClaudeState::process`.
- OpenCode combines a small SSE-derived `TrackedSession` with fresh REST
  `SessionInfo` in `crates/dashboard/src/opencode/reconcile.rs::build_snapshot`.
- `shell/app.rs` does not fold lifecycle events; it stores and reclassifies
  the already-built snapshot. **Parser type / Inference**

## 2. Provider-neutral state model

`crates/dashboard/src/snapshot.rs::SessionSnapshot` carries:

| Field | Current meaning and owner |
|---|---|
| `session_id` | `(HarnessKind, native_id)`, constructed by the adapter. |
| `project_id` | Canonical project identity resolved from the working directory by adapter-side project identity code. |
| `parent_id` | Optional parent session identity for a subagent. |
| `attention` | Adapter-proposed `Running`, `NeedsYou { kind, .. }`, or `Idle`; later copied and possibly reclassified for rendering. |
| `current_action` | Already-rendered action text; never a raw name/argument pair. |
| `wire_title` | Harness title when the harness supplies one. Claude leaves it `None`. |
| `final_assistant_text` | Last completed assistant text or a synthesized question/permission body where the adapter has one. |
| `last_user_prompt` | Most recent user prompt when the adapter can obtain it. |
| `files_touched` | Current-turn paths where the adapter has evidence. |
| `recent_actions` | Oldest-first bounded ring, excluding `current_action`. |
| `created_at` | Session creation/first-observation basis, depending on harness. |
| `last_updated` | The timestamp used by the core's active-window calculation. |

The attention enum has three adapter-facing variants:

```rust
Running { turn_started: Timestamp }
NeedsYou { kind: NeedsKind, turn_ended: Timestamp }
Idle { last_update: Timestamp }
```

`NeedsKind` is `Nudge`, `Question`, or `Permission`. The timestamp inside the
badge is for the badge's elapsed-time display. It is **not** the presence
timestamp. Presence is based only on `SessionSnapshot::last_updated`, as
described in [the `W` boundary](#5-w-is-the-only-screen-presence-authority).

## 3. Claude Code lane

### 3.1 Ingress and validation

Ownership is split deliberately:

1. `crates/dashboard/src/claude/hook.rs::parse_hook_input` receives one raw
   command-hook JSON payload, checks the event name, extracts only allowlisted
   fields, bounds content, and attaches local `ReceivedAt` time.
2. `crates/dashboard/src/claude/hook.rs::serialize_envelope` writes a bounded,
   version-1 newline-delimited envelope to the user-scoped Unix socket.
3. `crates/dashboard/src/claude/wire.rs::decode_envelope` validates one socket
   line and constructs the typed `ClaudeIpcEnvelope`.
4. `crates/dashboard/src/claude/mod.rs::ClaudeAdapter::run` serially feeds
   valid envelopes to `ClaudeState::process` and sends its resulting
   `SessionEvent`s.

Unknown events, malformed fields, bounds violations, missing listeners, and
delivery failures are handled at the ingress boundary. A rejected event does
not create partial session state. **Parser type / Project doc**

### 3.2 Accepted event inventory

The current parser and wire decoder enumerate exactly these fifteen event
variants. `ClaudeState::process` has a match arm for all fifteen. The final
column records current evidence and the state effect.

| Claude hook event | Current typed fields | Ingress status | `ClaudeState::process` effect | Evidence status |
|---|---|---|---|---|
| `SessionStart` | optional `source`, `model` | Accepted by parser/type | Ensure top-level session; new or non-`Resume`/`Compact` source resets to adapter `Idle`; `Resume` and `Compact` preserve existing attention; emit snapshot. | **Captured payload**, **Parser type**, **Test fixture**; captured before the successful question flow |
| `UserPromptSubmit` | bounded `prompt` | Accepted by parser/type | Set `turn_started`; clear turn-end, idle, pending marker, and prior final text; store prompt; emit snapshot. | **Captured payload**, **Parser type**, **Test fixture**; captured before the successful question tool |
| `PreToolUse` | `tool_name`, `tool_use_id`, serialized `tool_input`, optional `agent_id`/`agent_type` | Accepted by parser/type; captured `Read` and `AskUserQuestion` records fit | Route by `agent_id`; clear matching pending marker; classify `AskUserQuestion` as `Question`, otherwise start `Running`; rotate action ring and set current action; emit snapshot. | **Captured payload** for real `Read` and `AskUserQuestion` calls; **Parser type**, **Test fixture** |
| `PostToolUse` | `tool_name`, `tool_use_id`, serialized `tool_input`, **string** `tool_response`, optional agent fields | Typed parser requires `tool_response` to be a string | Route by agent; clear matching pending marker; restore `Running`; does not change action/ring; emit snapshot. | **Parser type**, **Test fixture**; real capture has incompatible object response |
| `PostToolUseFailure` | tool fields, bounded `error`, optional `error_type` and agent fields | Accepted by parser/type | Same route/clear/`Running` projection as successful post-tool; no action/ring change; emit snapshot. | **Parser type**, **Test fixture**; no captured real tool failure |
| `PermissionRequest` | `tool_name`, `tool_use_id`, serialized `tool_input` | Typed parser requires `tool_use_id` | Top-level only in the current type; set one pending ID, `NeedsYou::Permission`, and synthesized `allow: ...` text; emit snapshot. | **Parser type**, **Test fixture**; **Captured payload** lacks `tool_use_id`, so current parser drops the real request |
| `PermissionDenied` | `tool_name`, `tool_use_id`, optional `denial_reason` | Accepted by parser/type | Clear only when the ID matches the one pending marker; emit snapshot. | **Parser type**, **Test fixture**; no captured matching decision |
| `Elicitation` | `tool_use_id`, `server_name`, bounded request | Accepted by parser/type | Top-level only in the current type; set one pending ID, `NeedsYou::Question`, and request text; emit snapshot. | **Parser type**, **Test fixture**; no captured elicitation |
| `ElicitationResult` | `tool_use_id`, `server_name`, bounded response | Accepted by parser/type | Clear matching pending ID and synthesized text; emit snapshot. | **Parser type**, **Test fixture**; no captured elicitation result |
| `Notification` | optional `notification_type`, **`notification_message`** | Typed parser requires `notification_message` | `idle_prompt` → `Nudge` and clears turn start; `permission_prompt` → `Permission`; `agent_needs_input` → `Question`; other subtype only advances `last_updated`; emit snapshot. | **Parser type**, **Test fixture**; **Captured payload** uses `message`, so current parser drops it |
| `Stop` | bounded `last_assistant_message`, optional agent fields | Accepted by parser/type | Top level → `Nudge` or `Question` by shared text heuristic; subagent target → `Idle`; save final text; clear turn start; emit snapshot. | **Captured payload**, **Parser type**, **Test fixture**; captured after successful question completion, not cancellation |
| `StopFailure` | optional `error_type` | Accepted by parser/type | Set top-level `NeedsYou::Nudge`; emit snapshot. | **Parser type**, **Test fixture**; unauthenticated failure evidence exists, not a real turn cancellation proof |
| `SubagentStart` | `agent_id`, optional type, bounded prompt | Accepted by parser/type | Create/ensure child `{top}:{agent_id}`, set it `Running`, store prompt and parent; emit child snapshot. | **Parser type**, **Test fixture**; no captured Claude subagent lifecycle |
| `SubagentStop` | `agent_id`, optional type, final text, optional stop reason | Accepted by parser/type | Remove targeted child and emit exactly one child `Gone`, including if unseen previously. | **Parser type**, **Test fixture**; no captured Claude subagent lifecycle |
| `SessionEnd` | optional closed-set `reason` | Accepted by parser/type | Remove top-level session and emit exactly one `Gone`, including if unseen previously. | **Parser type**, **Test fixture**, **Captured payload**; captured after normal `/exit` in the successful question run |

The parser's event-name allowlist and the state match are different facts: the
former says what the implementation can type, while the latter says what it
does after typing. Neither supplies evidence that Claude emits every variant
in a successful authenticated session. **Inference**

### 3.3 Live Claude capture versus the parser

The saved permission-flow captures are especially important because their
payload shapes disagree with the current typed contract:

| Captured event | Actual field | Current parser expectation | Current result |
|---|---|---|---|
| `PreToolUse` | `tool_input` is an object and `tool_use_id` is present | object serialized to bounded text; ID required | **Accepted** by current parser shape |
| `PermissionRequest` | no `tool_use_id` in the captured payload; it has `permission_suggestions` | required `tool_use_id` | **Dropped as malformed** |
| `Notification` | message field is named `message`; `notification_type` is present | required `notification_message` | **Dropped as malformed** |
| `PostToolUse` | `tool_response` is an object | required string `tool_response` | **Dropped as malformed** |

Therefore, in the available real permission capture, only `PreToolUse` reaches
the current parser. This is not a claim that Claude never emits the other
events; it is a claim about the current parser against the captured payloads.
**Captured payload / Inference**

There is no captured proof for the following Claude behaviors:

- cancellation or interrupt ordering;
- parallel tool-call ordering, including whether snapshots arrive in a useful
  completion order;
- subagent lifecycle and parent/child routing in a real authenticated run;
- `AskUserQuestion` cancellation/failure ordering;
- `Elicitation` and `ElicitationResult` shapes or ordering.

The repository has parser types and fixture tests for several of these, but a
fixture is not live wire evidence. **Test fixture / Captured payload**

### 3.4 Claude tracked state and transitions

`crates/dashboard/src/claude/state.rs::ClaudeTrackedSession` stores one record
for each top-level or routed subagent session:

```text
project_id
created_at
turn_started: Option<Timestamp>
turn_ended: Option<(Timestamp, NeedsKind)>
idle_since: Option<Timestamp>
current_action
recent_actions
last_user_prompt
final_assistant_text
parent_id
pending_tool_use_id: Option<String>
```

The important current properties are:

- There is **one** `pending_tool_use_id`, not a set of open tool calls.
- `PreToolUse`, `PostToolUse`, and `PostToolUseFailure` route to a child when
  they carry `agent_id`; permission and elicitation events are top-level only
  in the current type because they carry no `agent_id`.
- A pending permission/question clears only when an accepted event carries the
  same ID. The clear is generic across `PermissionDenied`,
  `ElicitationResult`, `PostToolUse`, `PostToolUseFailure`, and any other typed
  event exposing that ID. It is not “the next event clears it.”
- For subagent tool events, the current code also tries to clear the top-level
  pending marker. That workaround depends on the present no-`agent_id` shape of
  permission/elicitation events.
- `current_action` and `recent_actions` change only on `PreToolUse`; post-tool
  events do not rotate them.
- `RECENT_ACTIONS_CAP` is 5 for Claude.
- `wire_title` is always `None` and `files_touched` is always empty because the
  accepted Claude field set has no evidence-backed source for them.

The effective Claude projection follows precedence in
`project_attention`: `turn_ended` wins over `turn_started`, then `turn_started`
produces `Running`, otherwise `idle_since`/the receipt produces `Idle`.

### 3.5 Claude timestamps and emission

The hook helper attaches `ReceivedAt::now()` before delivery. The adapter turns
that into `Timestamp` and uses it for the current event:

- first accepted observation becomes `created_at`;
- every accepted event becomes `last_updated`;
- turn-start and turn-end badge timestamps use the event receipt time.

Every accepted typed event except `SubagentStop` and `SessionEnd` emits exactly
one complete snapshot. Those two events emit one `Gone` instead. There is no
Claude timer, reconcile sweep, heartbeat, or expiry/removal task in the current
adapter. **Parser type / Test fixture**

An accepted event can therefore refresh `last_updated` even when its semantic
mapping changes nothing. For example, an unrecognized `Notification` subtype
emits a snapshot whose main observable change is its receipt timestamp.

The adapter may retain a pending marker when no matching later event arrives;
that is an in-memory retention gap, not a current guarantee that a Claude turn
remains open forever. It does not produce keepalive snapshots and cannot exempt
the session from `W`. **Inference**

## 4. OpenCode lane

### 4.1 Two input mechanisms

`crates/dashboard/src/opencode/mod.rs::OpencodeAdapter::run` starts two
independent tasks sharing `AdapterState` behind a mutex:

- a 60-second `run_reconcile_sweep` using `GET /api/session`, and
- a reconnecting `run_sse_loop` using `GET /api/event`.

SSE is a fast-path trigger. It does not build snapshots from SSE fields alone:
`refresh_session` fetches current `SessionInfo` and, for a non-running turn,
message history; `reconcile::upsert_snapshot` then builds the snapshot. The
full sweep also calls `reconcile::sweep`, which upserts every listed session
and tombstones previously tracked IDs no longer in the list. **Parser type /
Project doc**

The OpenCode client transport (`crates/opencode-client/src/sse.rs::EventStream`)
parses the outer event type, `data.sessionID`, and `durable.seq`. Domain meaning
belongs to the dashboard adapter; parsing an SSE frame does not mean the
dashboard consumes it. **Parser type**

### 4.2 Exact SSE consumption inventory

This is the current `handle_sse_event` decision table. “Refresh” means an
immediate REST refresh is requested; it does not mean that the SSE event itself
is projected into the snapshot.

| SSE event | Current bookkeeping | Refresh | Evidence status |
|---|---|---:|---|
| `session.tool.input.started` | If `/data/id` and `/data/name` are strings, store `id → name` in `ToolCallTracker`. | No | **Captured payload**, **Parser type** |
| `session.tool.called` | If the ID joins a stored name, render the action line, record it, and update `current_action`/`recent_actions`; unmatched IDs are ignored. | Yes only on a successful join | **Captured payload**, **Test fixture**, **Parser type** |
| `session.execution.started` | Set `TrackedSession::turn_started` to local `Timestamp::now()` and clear current-turn files. | Yes | **Project doc**, **Parser type**; documented/captured separately, not in the 2026-09-01 catalog window |
| `session.execution.succeeded` | No direct state mutation. | Yes | **Project doc / Parser type** |
| `session.execution.failed` | No direct state mutation. | Yes | **Project doc / Parser type** |
| `session.execution.interrupted` | No direct state mutation. | Yes | **Project doc / Parser type** |
| `session.tool.input.ended` | Ignored by dashboard bookkeeping. | No | **Captured payload**, **Parser type** |
| `session.tool.success` | Ignored; no tool completion is recorded. | No | **Captured payload**, **Parser type** |
| `session.tool.progress` | Ignored; no mid-flight refresh or liveness update. | No | **Captured payload**, **Parser type** |
| `session.step.started` / `session.step.ended` | Ignored; step finish/cost/tokens do not affect dashboard state. | No | **Captured payload**, **Parser type** |
| `session.reasoning.started/delta/ended` | Ignored. | No | **Captured payload**, **Parser type** |
| `session.text.started/delta/ended` | Ignored by this adapter. | No | **Captured payload** / **Parser type** |
| `session.usage.updated` | Ignored; cost/token fields are not part of current session snapshots. | No | **Captured payload**, **Parser type** |
| `shell.created/exited/deleted` | Ignored; shell lifecycle is not tracked separately from the tool call. | No | **Captured payload**, **Parser type** |
| `session.created` | Ignored. | No | **Captured payload / Project doc** |
| Any other event, or an event without `data.sessionID` | The SSE loop skips it before adapter bookkeeping, or `handle_sse_event` returns false. | No | **Parser type** |

The current implementation thus has OpenCode call-ID/name correlation, but it
does not have a current open-call set or a tool completion state. The live
catalog proves that `session.tool.progress` and `session.tool.success` exist;
the dashboard deliberately does nothing with them today. **Captured payload /
Inference**

### 4.3 OpenCode REST projection

`crates/dashboard/src/opencode/reconcile.rs` owns the REST-to-snapshot
projection.

`is_running(info)` is:

```text
info.outcome is absent
OR info.time.idle is absent
OR info.time.idle < info.time.updated
```

This is a turn/session-level rule. `GET /api/session/{id}` supplies
`outcome`, `time.created`, `time.updated`, and sometimes `time.idle`; it does
not provide a dashboard-consumable per-tool success/failure/cancel result.
The message model currently extracts final assistant text and user text, but
does not model the embedded tool state as per-tool lifecycle state. REST can
therefore establish whether a turn/session is running or terminal, not the
outcome of every tool call. **Captured payload / Parser type**

Attention projection has this precedence:

1. `awaiting_question_since` is present → `NeedsYou::Question`.
2. `is_running(info)` → `Running`, with `turn_started` or `info.time.updated`
   as the basis.
3. Otherwise fetchable message history is inspected with
   `looks_like_question`; a question gives `NeedsYou::Question`, otherwise
   `NeedsYou::Nudge`.

The built-in `question` tool is detected in
`session_state.rs::TrackedSession::record_action`. It records a local
`awaiting_question_since` when a matched call is recorded. That marker is
cleared whenever **any other tool call** is recorded. It is not cleared by a
matching question-call completion event, because the current adapter does not
consume `session.tool.success`. A live capture now proves that
`session.tool.success` carries the same call ID after `form.replied`; the
current implementation simply ignores that evidence. **Captured payload /
Parser type**

When a turn is not running, the adapter fetches message history and derives
`final_assistant_text` and `last_user_prompt`. Running sessions do not pay for
that message fetch, so those fields are `None` in a running refresh. **Project
doc / Parser type**

### 4.4 OpenCode tracked state and action lines

`crates/dashboard/src/opencode/session_state.rs::TrackedSession` stores:

```text
call_tracker: ToolCallTracker
current_action
files_touched
recent_actions
turn_started
awaiting_question_since
```

`crates/dashboard/src/opencode/action_line.rs::ToolCallTracker` keeps a
per-session `call_id → name` map. `input.started` inserts the name;
`tool.called` removes the name and renders the action line. If the join is
missing because an event was dropped or reordered, no new action is rendered
and the previous action remains. **Test fixture / Parser type**

OpenCode's recent-action cap is 20, versus Claude's 5. `edit` and `write` paths
are recorded once in `files_touched`; the current-turn list is cleared on
`session.execution.started`. The current action renderer has explicit rules
for `shell`, `edit`, and `question`, with `running: <name>` for other tools.
The captured catalog confirms the name/argument split and the separate
`session.tool.success` result, but current dashboard state stops at the action
recording step. **Captured payload / Test fixture**

### 4.5 OpenCode subagents

The OpenCode wire evidence shows child sessions with distinct `sessionID`s,
`parentID`, their own messages, and interleaved global SSE events. The current
adapter creates snapshots keyed by each native session ID and carries
`SessionInfo.parent_id` into `SessionSnapshot.parent_id`; it does not merge
child messages into the parent. **Captured payload / Parser type**

The current SSE bookkeeping does not derive a parent transition from a child
tool event. Parent visibility and badge promotion happen later in core
`reclassify`, based on the child snapshot's `last_updated` and displayed
attention. **Parser type / Inference**

## 5. `W` is the only screen-presence authority

`docs/specs/dashboard/overview.md::R3-R3.4` and
`crates/dashboard/src/shell/reclassify.rs::reclassify` make a strict
distinction between an adapter's attention badge and whether a tile is on
screen.

### 5.1 Stored state versus render-time state

`crates/dashboard/src/shell/live.rs::LiveState` stores the latest snapshot per
`SessionId`. Its `snapshots()` method clones the map values. Reclassification
mutates those render-time clones, not the stored adapter snapshot.

For `Window::Minutes(w)`:

1. A top-level session's effective freshness is the newer of its own
   `last_updated` and the freshest immediate child's `last_updated`.
2. A session whose effective age is greater than the window is copied with
   `AttentionState::Idle { last_update: own last_updated }`.
3. After demotion, a parent with an in-window `Running` child is copied back to
   `Running`, using the earliest running child's `turn_started`.
4. `Window::All` skips this demotion pass.

The child freshness widening only changes the active/idle decision. It does not
rewrite the parent's own `last_updated`, own age, or stored snapshot. A stale
child cannot promote its parent because the child is demoted before promotion.
**Test fixture / Parser type**

### 5.2 What “Idle” means now

`AttentionState::Idle` is a badge and a render classification, not an adapter
tombstone. A stale `Running` or `NeedsYou` session is still in `LiveState`.
`mosaic/view.rs::build_projects` resolves the copied attention into a render
state. Idle sessions contribute no tile weight; they are retained as context
only when their project has another in-window session. A project with only idle
sessions has no active region. **Parser type / Project doc**

Consequently, all of these are treated identically once their snapshot updates
age beyond `W` with no newer update:

- an adapter-proposed `Running` badge;
- `NeedsYou::Question`;
- `NeedsYou::Permission`;
- `NeedsYou::Nudge`; and
- an adapter-proposed `Idle` badge.

An in-flight tool call is not a presence exemption. The only current way it can
remain visible is for its adapter to emit another fresh snapshot. The current
Claude adapter has no mid-call hook heartbeat, and the current OpenCode adapter
does not consume `session.tool.progress`; neither current lane has an active
keepalive policy. **Project doc / Parser type**

This document does not assert an indefinite heartbeat, an indefinitely open
turn, or a tool that currently outlives its turn. It records the opposite:
there is no current heartbeat, no current open-tool set, and no state machine
rule that keeps a quiet session visible past `W`. **Inference**

### 5.3 Render-time state and elapsed labels

`crates/dashboard/src/mosaic/view.rs::resolve_state` maps the reclassified
attention to the five render states:

| Snapshot attention | Render state | Elapsed basis |
|---|---|---|
| `Running` | `Running` | `turn_started` |
| `NeedsYou::Question` | `Question` | `turn_ended` |
| `NeedsYou::Permission` | `Permission` | `turn_ended` |
| `NeedsYou::Nudge` | `NeedsYou` | `turn_ended` |
| `Idle` | `Idle` | `last_update` |

Elapsed strings are recomputed each render. The renderer does not use
`last_updated` as the visible badge age when a running or needs-you timestamp
exists. `last_updated` remains the sole active-window input. **Parser type**

## 6. Core application, naming, and dismissal

### 6.1 Applying snapshots and tombstones

`crates/dashboard/src/shell/app.rs::App::apply_events` first compares incoming
snapshots with the stored snapshot, ignoring only `last_updated` for activity
counting. It then passes the complete event batch to
`LiveState::apply_events`.

`LiveState::apply_events`:

- inserts/replaces the complete snapshot;
- identifies newly seen sessions, including subagents;
- claims names for new sessions in one deterministic batch; and
- on `Gone`, releases the naming claim and removes the stored snapshot.

`Gone` is therefore the explicit removal path. `W` demotion does not remove a
session, release its name, or clear adapter state. `NamingClaimMap::release_session`
is wired to `Gone`, not to a staleness threshold. **Test fixture / Parser type**

### 6.2 Render grouping

`mosaic/view.rs::build_projects` groups top-level snapshots by project and folds
child snapshots into the parent's `subs` list. Idle subagents are omitted from
the visible subagent lines; top-level idle sessions remain context candidates.
`mosaic/layout.rs::layout_body` excludes idle sessions from active tile weight,
uses the `Running`/needs-you weights for active content, and applies the
project and per-project tile limits.

This is render projection, not new session state. It does not write back to
`LiveState` and does not tell either adapter that a session became idle.
**Parser type**

### 6.3 Dismissal

Dismissal is an in-memory shell concern owned by
`crates/dashboard/src/shell/app.rs::App`:

1. `x` resolves the selected tile to its stable `SessionId` through the last
   frame's `tile_sessions` map and inserts that ID into `dismissed`.
2. The next render filters the dismissed session and a child whose parent is
   dismissed. This is a render filter, not deletion from `LiveState`.
3. A new snapshot for a previously unseen session, or a snapshot whose content
   differs while ignoring `last_updated`, removes that ID from `dismissed`.
4. `Gone` also clears dismissal as it removes the session.
5. Nothing is persisted across process restarts.

An unchanged periodic OpenCode snapshot does not undismiss a session merely
because `last_updated` changed. **Test fixture / Parser type**

## 7. Current state transitions

These are the implemented transitions at each layer, not a proposed common
state machine.

### 7.1 Claude transition projection

```text
No tracked facts
  ├─ SessionStart/new ───────────────> Idle
  ├─ UserPromptSubmit ───────────────> Running
  ├─ ordinary PreToolUse ────────────> Running
  ├─ AskUserQuestion PreToolUse ────> NeedsYou(Question)
  ├─ PermissionRequest ──────────────> NeedsYou(Permission)
  ├─ Elicitation ────────────────────> NeedsYou(Question)
  ├─ Notification(idle_prompt) ──────> NeedsYou(Nudge)
  └─ Stop/StopFailure ───────────────> NeedsYou(Nudge|Question)

Running or NeedsYou
  ├─ matching tool-id event ─────────> Running (then event-specific mapping)
  ├─ Notification permission/input ──> NeedsYou(Permission|Question)
  ├─ Stop ───────────────────────────> NeedsYou(Nudge|Question), top level
  ├─ Stop ───────────────────────────> Idle, subagent target
  ├─ SessionStart reset ─────────────> Idle
  └─ SessionEnd ─────────────────────> Gone

Subagent session
  ├─ SubagentStart ──────────────────> Running child snapshot
  └─ SubagentStop ───────────────────> Gone child
```

The implementation stores `turn_started` and `turn_ended` facts rather than
an enum state. `project_attention` computes the badge from their precedence.
That detail explains why a stale `turn_started` can be cleared by
`idle_prompt`, while `permission_prompt` and `agent_needs_input` leave it
untouched. **Parser type**

### 7.2 OpenCode transition projection

```text
TrackedSession initially has no turn/action facts
  ├─ execution.started ─────────────> local turn_started; REST refresh
  ├─ input.started + matching called > current action/ring; REST refresh
  ├─ input.started only ─────────────> name correlation only; no refresh
  ├─ matched question call ──────────> awaiting_question_since; REST refresh
  ├─ another matched tool call ─────> clears question marker; REST refresh
  └─ terminal execution event ───────> REST refresh only

REST build_snapshot
  ├─ awaiting_question_since present > NeedsYou(Question)
  ├─ is_running(info) ───────────────> Running
  └─ terminal wire state ────────────> NeedsYou(Nudge|Question) by text
```

`session.tool.success`, progress, input-ended, step outcomes, reasoning, and
text events do not appear in this transition path because the dashboard's
handler returns without mutating `TrackedSession` for them. **Parser type /
Captured payload**

### 7.3 Core display transition

```text
latest stored snapshot
  └─ clone for frame
      ├─ Window::All ─────────────────> unchanged attention
      └─ Window::Minutes(W)
          ├─ own/child effective age <= W > unchanged attention
          ├─ effective age > W ────────> copied Idle badge
          └─ in-window Running child -> copied parent Running badge
      └─ mosaic projection/layout ----> tile, context, or omitted active tile
```

No branch in this display transition emits a `Gone`. Only adapter tombstones
and the OpenCode sweep's absence diff remove a session from `LiveState`.
**Parser type**

## 8. Divergences and confirmed gaps

### 8.1 Claude contract versus real payloads

The current 15-event Claude contract is broader than the captured parser-
compatible input. Specifically:

- real `PermissionRequest` lacks the current required `tool_use_id` and is
  dropped;
- real `Notification` supplies `message`, while the parser requires
  `notification_message`, and is dropped;
- real `PostToolUse.tool_response` is an object, while the parser requires a
  string, and is dropped;
- in the saved real permission flow, only `PreToolUse` is accepted by the
  current parser.

This means current source-level transition tests do not demonstrate that the
intended permission, notification, or post-tool transitions occur on the
actual captured wire. **Captured payload / Test fixture**

### 8.2 Claude evidence boundary

There is now live authenticated proof for the `AskUserQuestion` input and
successful completion shapes. There is still no live proof for cancellation,
parallel ordering, subagents, or elicitation. The implementation has
branches for all of them, but the evidence status remains parser/type or test
fixture. The hook contract also explicitly permits dropped events and has no
replay or completeness guarantee. **Project doc / Captured payload**

### 8.3 OpenCode tool lifecycle is incomplete in the dashboard

The wire produces enough information to correlate a name from
`session.tool.input.started` with arguments from `session.tool.called`, and
live captures contain `session.tool.progress` and `session.tool.success`.
Current dashboard bookkeeping consumes neither progress nor success. It has:

- no per-tool completion transition;
- no dashboard-side progress refresh;
- no captured OpenCode per-tool failure or cancellation event;
- a captured matching question completion that it currently ignores; and
- only turn/session terminal outcome from REST and execution events.

`session.step.ended.finish` is the closest captured/documented per-step outcome
signal, but the dashboard currently ignores it too. **Captured payload /
Parser type**

### 8.4 Different correlation and retention shapes

Claude has a singular `pending_tool_use_id`, generic same-ID clearing, and a
five-entry action ring. OpenCode has a transient `id → name` join,
`awaiting_question_since` cleared by any other tool call, and a twenty-entry
ring. Neither implementation maintains one generic id-keyed open-tool set.
These are structurally similar responsibilities implemented with different
facts and different clearing rules. **Parser type / Inference**

### 8.5 Time and transport differences

| Concern | Claude | OpenCode |
|---|---|---|
| Update clock | Hook receipt time, local `ReceivedAt` | REST `time.updated` for snapshots |
| Turn-start clock | Hook receipt time on prompt/tool/start facts | Local `now` on SSE `execution.started`; fallback to REST updated if first seen by sweep |
| Needs-you clock | Hook receipt time on notification/permission/stop | Local `now` when question action is recorded; REST `time.idle` for terminal turn |
| Recovery | No adapter sweep or replay | 60-second full REST sweep plus SSE fast path |
| Terminal removal | Claude `SessionEnd`/`SubagentStop` tombstones | Sweep absence tombstones sessions |
| Event order | Claude adapter channel order; live hook ordering not proven | SSE and REST tasks are concurrent; no generation protection |

The same provider-neutral timestamp fields therefore carry different
observation bases. **Parser type / Captured payload / Inference**

### 8.6 No explicit SSE/REST generation protection

The OpenCode SSE handler updates `TrackedSession` under the mutex, then
`refresh_session` performs network calls outside that state lock. A second SSE
event can update the state and start another refresh while the first refresh is
still in flight. When the first request completes, it can build and send a
snapshot after newer state has already been observed. There is no sequence,
generation, or compare-and-swap check at the snapshot emission boundary.

The SSE transport exposes `durable.seq`, but the dashboard handler does not use
it for ordering or freshness. This is an implementation-derived race risk,
not a captured failure report. **Parser type / Inference**

### 8.7 Presence is intentionally separate from these gaps

None of the gaps above changes R3.4. A current `Running` badge, a pending
question, a permission marker, a missed completion, or a stale action line does
not pin a tile. Without a fresh snapshot, `W` eventually demotes the render
copy. Conversely, `W` cannot prove that a quiet tool is still working; only a
new snapshot can keep the session active. **Project doc / Parser type**

## 9. Pressure motivating redesign

This section records why a shared state-machine design is being considered. It
does not specify that redesign.

1. **Long tools fall through the same window as finished turns.** Claude has no
   mid-call hook event in the current ingress, and OpenCode has a captured
   progress event that the dashboard ignores. A tool running longer than `W`
   can therefore be displayed as idle unless fresh updates are deliberately
   produced. This is the observed problem shape, not a current keepalive
   behavior.

2. **The two adapters duplicate lifecycle concepts.** Both have action rotation,
   tool-ID correlation, human-answer classification, turn-start facts, and
   needs-you projection, but they store and clear those facts differently.
   The duplication is split between `claude/state.rs` and
   `opencode/session_state.rs`/`reconcile.rs`, not centralized.

3. **The current open-tool model is incomplete.** Claude tracks only one
   pending human-blocking ID and OpenCode tracks only names waiting for the
   `tool.called` join. Neither current state owns a general set of parallel,
   open, completed, failed, or interrupted tool calls. The absence is
   especially consequential because parallel Claude ordering is not captured.

4. **Wire evidence and typed contracts have drifted.** Several real Claude
   payloads are dropped before state processing due to field-name/type
   mismatches. The intended state transitions exist in code and fixtures but
   are not reached by those captured payloads.

5. **OpenCode has useful signals outside the consumed set.** Progress,
   success, step finish, reasoning, text, shell, and usage events are observed
   or documented, yet only tool-start joins and execution-triggered REST
   refreshes affect dashboard state. The resulting model is turn-aware but not
   tool-outcome-aware.

6. **The two liveness clocks are not composable today.** Claude snapshots are
   receipt-stamped; OpenCode snapshots are REST-updated. Local observation
   timestamps are mixed with harness timestamps for turn and wait badges. A
   future shared model would need to preserve these evidence distinctions
   rather than silently treat them as the same clock.

7. **Concurrent OpenCode refreshes have no freshness fence.** The 60-second
   sweep and SSE fast path are independently healthy, but an older REST result
   has no generation check preventing it from arriving after a newer result.

8. **Retention and presence are easy to conflate.** Claude can retain a
   pending marker or content in adapter memory when no terminal event arrives,
   while the core independently demotes its render copy at `W`. Any redesign
   must keep adapter retention, attention badges, tombstones, and screen
   presence as separate concepts because the current system already depends on
   that separation.

9. **Human-blocking semantics differ.** Claude has permission and elicitation
   events plus the `AskUserQuestion` name classification; OpenCode has the
   built-in `question` tool and a text heuristic for ordinary completed turns.
   The current implementations have no common representation of “waiting on a
   person,” and several Claude paths are not live-verified.

10. **Update cost is real.** Claude starts a short-lived hook process and sends
    a bounded socket frame per accepted event. OpenCode refreshes REST state,
    and its full sweep runs every 60 seconds. Any future freshness policy must
    be bounded and intentional; the current code has no indefinite heartbeat
    to hide that cost.

## 10. Source and authority index

| Concern | Owner / authority |
|---|---|
| Provider-neutral timestamps, IDs, attention, snapshot fields | [`crates/dashboard/src/snapshot.rs`](../../crates/dashboard/src/snapshot.rs) — `Timestamp`, `SessionId`, `AttentionState`, `NeedsKind`, `SessionSnapshot` |
| Adapter event boundary | [`crates/dashboard/src/adapter.rs`](../../crates/dashboard/src/adapter.rs) — `SessionEvent`, `HarnessAdapter`; [`docs/specs/dashboard/client.md`](../specs/dashboard/client.md) R1.3–R1.8 |
| Claude raw payload parsing and 15-event allowlist | [`crates/dashboard/src/claude/hook.rs`](../../crates/dashboard/src/claude/hook.rs) — `ClaudeEvent`, `parse_hook_input`; [`docs/specs/dashboard/claude.md`](../specs/dashboard/claude.md) R13–R16 |
| Claude envelope decoder | [`crates/dashboard/src/claude/wire.rs`](../../crates/dashboard/src/claude/wire.rs) — `decode_envelope` |
| Claude adapter loop | [`crates/dashboard/src/claude/mod.rs`](../../crates/dashboard/src/claude/mod.rs) — `ClaudeAdapter::run` |
| Claude state transitions and projection | [`crates/dashboard/src/claude/state.rs`](../../crates/dashboard/src/claude/state.rs) — `ClaudeState::process`, `clear_pending_tool_use`, `project_attention` |
| Claude action rendering | [`crates/dashboard/src/claude/action_line.rs`](../../crates/dashboard/src/claude/action_line.rs) — `render_action_line`, `render_permission_text` |
| OpenCode SSE/REST task orchestration | [`crates/dashboard/src/opencode/mod.rs`](../../crates/dashboard/src/opencode/mod.rs) — `run_reconcile_sweep`, `run_sse_loop`, `handle_sse_event`, `refresh_session` |
| OpenCode tracked state | [`crates/dashboard/src/opencode/session_state.rs`](../../crates/dashboard/src/opencode/session_state.rs) — `TrackedSession::record_action`, `start_turn` |
| OpenCode call-ID/name join and rendering | [`crates/dashboard/src/opencode/action_line.rs`](../../crates/dashboard/src/opencode/action_line.rs) — `ToolCallTracker`, `render_action_line` |
| OpenCode running/attention/snapshot projection | [`crates/dashboard/src/opencode/reconcile.rs`](../../crates/dashboard/src/opencode/reconcile.rs) — `is_running`, `build_snapshot`, `sweep`, `upsert_snapshot` |
| OpenCode wire event envelope | [`crates/opencode-client/src/sse.rs`](../../crates/opencode-client/src/sse.rs) — `Event`, `EventStream` |
| OpenCode REST session/message shapes | [`crates/opencode-client/src/opencode.rs`](../../crates/opencode-client/src/opencode.rs) — `SessionInfo`, `Message`, `latest_assistant_text` |
| Shared event-driven text heuristic | [`crates/dashboard/src/text.rs`](../../crates/dashboard/src/text.rs) — `looks_like_question` |
| Latest-snapshot storage and claim lifecycle | [`crates/dashboard/src/shell/live.rs`](../../crates/dashboard/src/shell/live.rs) — `LiveState::apply_events`, `snapshots`; [`crates/dashboard/src/naming/claim_map.rs`](../../crates/dashboard/src/naming/claim_map.rs) — `release_session` |
| `W` and parent/child display reclassification | [`crates/dashboard/src/shell/reclassify.rs`](../../crates/dashboard/src/shell/reclassify.rs) — `reclassify`; [`docs/specs/dashboard/overview.md`](../specs/dashboard/overview.md) R3–R3.4 |
| Render-state and session grouping | [`crates/dashboard/src/mosaic/view.rs`](../../crates/dashboard/src/mosaic/view.rs) — `resolve_state`, `build_projects` |
| Tile inclusion/weight/layout | [`crates/dashboard/src/mosaic/layout.rs`](../../crates/dashboard/src/mosaic/layout.rs) — `layout_body`, `project_weight`, `tile_weight` |
| Session block rendering | [`crates/dashboard/src/mosaic/block.rs`](../../crates/dashboard/src/mosaic/block.rs) — `render`, `resolve_bucket`, state-specific content |
| Dismissal and frame loop | [`crates/dashboard/src/shell/app.rs`](../../crates/dashboard/src/shell/app.rs) — `apply_events`, `handle_action`, `render`, `run` |
| OpenCode live SSE inventory | [`docs/internal/opencode-sse-event-catalog-2026-09-01.md`](../internal/opencode-sse-event-catalog-2026-09-01.md) |
| OpenCode signal consumption status | [`tasks/spikes/2026-09-01-status-signals.md`](../../tasks/spikes/2026-09-01-status-signals.md) |
| OpenCode session and subagent wire behavior | [`docs/internal/opencode-wire-behavior-2026-08-27.md`](../internal/opencode-wire-behavior-2026-08-27.md), [`tasks/spikes/2026-09-01-session-shape.md`](../../tasks/spikes/2026-09-01-session-shape.md) |
| Claude evidence boundary and unknowns | [`tasks/spikes/2026-09-03-claude-dashboard-support/EVIDENCE.md`](../../tasks/spikes/2026-09-03-claude-dashboard-support/EVIDENCE.md), [`redacted-schemas.md`](../../tasks/spikes/2026-09-03-claude-dashboard-support/redacted-schemas.md) |
| Real Claude permission-flow payloads | [`tmp/permission-capture/events-interactive-full.jsonl`](../../tmp/permission-capture/events-interactive-full.jsonl), [`events-interactive-blocked.jsonl`](../../tmp/permission-capture/events-interactive-blocked.jsonl) |
| Scope, settled invariants, and redesign pressure | [`tasks/2026-09-08-session-state-machine.design-problem.md`](../../tasks/2026-09-08-session-state-machine.design-problem.md) |

## 11. Current-state summary

Today, Claude and OpenCode each build snapshots in their own adapter-side
state, and the core stores only the latest complete snapshot. Claude has a
typed fifteen-event path but several captured real payloads are dropped;
OpenCode has a REST-backed turn projection plus sparse SSE bookkeeping but
ignores most tool lifecycle signals. `W` is the only screen-presence authority:
it reclassifies render-time copies from `last_updated`, while `Gone` alone
removes stored state and releases names. Dismissal is another render-time,
in-memory filter. The proposed generic state machine is motivated by these
duplications, evidence gaps, tool-lifecycle omissions, timestamp differences,
and refresh-order risks; it is not implemented in the architecture described
here.
