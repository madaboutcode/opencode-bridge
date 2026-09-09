# Proposed design — canonical session state machine

**Date:** 2026-09-08<br>
**Status:** proposed design; not an implementation record<br>
**Scope:** Claude Code hook sessions and OpenCode SSE/REST sessions in
`crates/dashboard`.

This document is distinct from the [current implementation design](../docs/design/session-state-current.md)
and the [design problem brief](./2026-09-08-session-state-machine.design-problem.md).
The [corrected proposed architecture diagram](./2026-09-08-session-state-proposed-design.excalidraw)
and [preview](./session-state-proposed-design-preview.png) are companion artifacts.

## Decision summary

The proposed decomposition is **adapter-local wire mappers + a closed,
harness-free canonical event model + one shared per-session reducer**.

The existing core boundary does not change:

```text
adapter runtime
  raw harness input
    -> harness-local decoder / assembler / reconciliation / mapper
    -> canonical events (internal to the adapter runtime)
    -> shared SessionRegistry / SessionMachine
    -> complete SessionEvent::Snapshot or SessionEvent::Gone(SessionId)

dashboard core
  SessionEvent::Snapshot(SessionId) | SessionEvent::Gone(SessionId)
    -> LiveState -> W reclassification -> render and dismissal filter
```

The canonical stream is **not a core event bus**. It is an internal,
adapter-side handoff to shared code that folds events immediately into a
complete projection. The core never receives a canonical event, a raw hook
record, an OpenCode SSE frame, a REST response, a generation number, a raw
tool name, a call ID, or an argument object.

The design makes these boundaries non-negotiable:

* Shared code receives an independently allocated opaque `SessionKey` only.
  Each adapter privately admits and namespaces its core identity, allocates a
  fresh key, and keeps the key-to-core binding outside shared code. There is no
  shared identity table.
* Claude raw decoding, bounded-shape acceptance, target routing, action
  rendering, special-tool classification, and Claude reconciliation stay in
  the Claude adapter.
* OpenCode SSE/REST ordering, request tokens, native IDs, fragmented-event
  assembly, target routing, action rendering, question classification,
  superseded-response checks, sweeps, absence/tombstone eligibility, and stale
  response protection stay in the OpenCode adapter.
* **Shared code knows nothing about SSE, REST, `durable.seq`, refreshes,
  generations, OpenCode, Claude, or tool names.** This is a contract, not a
  convention.
* A `SessionMachine` stores semantic state for one session and returns a
  typed `Transition` containing a publication decision and a complete snapshot
  projection. It does not publish a second lifecycle bus.
* Composition is used at the mapper boundary. There is no inheritance tree,
  base reducer, or harness override hook.

The design intentionally allows an open turn or tool to remain lease-fresh
until terminal removal. This is a state-derived lease policy; not proof of
continued execution.

## Evidence discipline

Every source claim in this document uses one of these labels:

| Label | Meaning |
|---|---|
| **Captured payload** | A field or event appeared in a saved live capture. |
| **Parser type** | Repository code accepts or represents the shape; this does not prove live emission. |
| **Test fixture** | A repository test exercises the behavior or shape. |
| **Project doc** | A repository specification, module contract, or spike records it. |
| **Inference** | A conclusion from implementation control flow; not a wire fact. |
| **Design choice** | A proposed behavior in this document, not a source claim. |
| **Unresolved** | A consequential fact intentionally not chosen until capture or review exists. |

The evidence baseline is the [current-state design](../docs/design/session-state-current.md),
especially its [source and authority index](../docs/design/session-state-current.md#10-source-and-authority-index).
Where this proposal differs from current behavior, it says so directly.

## 1. Problem model

Today each adapter folds its own state and emits complete snapshots:

* Claude uses `claude/state.rs::ClaudeState::process` and has one pending
  `tool_use_id`, a Claude-specific action ring, and receipt-stamped snapshots.
  **Parser type / Test fixture.**
* OpenCode uses `opencode/session_state.rs::TrackedSession` plus
  `opencode/reconcile.rs::build_snapshot`. It joins `input.started` and
  `tool.called`, but currently does not retain an open-tool set or consume
  `tool.success`/`tool.progress`. **Captured payload / Parser type.**
* The core stores only the latest complete snapshot. `adapter.rs::SessionEvent`
  has exactly `Snapshot` and `Gone`; the core does not fold lifecycle events.
  **Parser type / Project doc.**

The pressure for a shared reducer is real but bounded:

1. A long-running tool can outlive `W` without an update. Claude has no
   captured mid-call hook signal; OpenCode has captured
   `session.tool.progress` but the current adapter ignores it. **Captured
   payload / Parser type.**
2. Both lanes have action rotation, ID correlation, human-attention mapping,
   and turn facts, but the facts and clearing rules differ. **Parser type /
   Inference.**
3. Parallel ordinary calls require an ID-keyed open set. The current code has
   no such shared set, and Claude parallel ordering is not captured.
   **Project doc / Inference.**
4. The current Claude decoder rejects captured records before state processing:
   `PermissionRequest` has no `tool_use_id`, `Notification` uses `message`,
   and `PostToolUse.tool_response` is an object. **Captured payload / Parser
   type.**
5. OpenCode has a captured question-tool ID chain through `input.started`,
   `called`, and `success`, plus separate captured `progress` signals, but no
   captured per-tool failed/cancelled event. REST supplies turn/session
   observations, not per-tool outcomes. **Captured payload / Parser type.**

The target is not to make unsupported source facts appear generic. It is to
centralize only semantic state that the two adapters can actually express,
while leaving interpretation and evidence gaps at the adapter edge.

## 2. Discovery memo

### 2.1 Volatility map

| Surface | Expected volatility | Owner in the proposal |
|---|---|---|
| Claude hook names, aliases, optional fields, bounds | High; the allowlist widened from 3 to 15 events | `claude/hook.rs`, `claude/wire.rs`, `claude/mapper.rs` |
| OpenCode SSE event names and nested payloads | High; event shapes and tool names are wire-specific | `opencode/mod.rs`, `opencode/mapper.rs`, `opencode/action_line.rs` |
| OpenCode SSE/REST ordering and stale response fences | High; two asynchronous sources race by construction | OpenCode adapter only |
| Special tool names (`AskUserQuestion`, `question`) | Harness-specific and likely to grow | Mapper classifier tables only |
| Canonical lifecycle facts and reducer invariants | Lower; closed and evidence-labelled | `session_state/events.rs`, `machine.rs` |
| `SessionSnapshot`/`SessionEvent` core boundary | Existing stable consumer contract | `snapshot.rs`, `adapter.rs` |
| W, parent/child render reclassification, naming, dismissal | Core/UI policy | `shell/reclassify.rs`, `shell/live.rs`, `shell/app.rs` |

The reducer must not absorb a volatile surface merely because both adapters
currently have a similar-looking branch. A mapper turns a supported wire fact
into a closed canonical fact; it does not turn an unknown into a default.

### 2.2 Core versus shell

The pure core of the proposal is canonical event validation, the
`SessionMachine::apply` transition, attention derivation, complete snapshot
projection, and heartbeat eligibility. The shell is raw transport and ingress,
adapter-local assembly and REST fencing, the adapter-side dispatcher, the
heartbeat timer, and sink delivery. The existing `LiveState`, W reclassifier,
and TUI remain core/render shell.

The shared reducer is adapter-side pure code called by the shell. It is not
called from the render loop and does not replace `LiveState`.

### 2.3 Failure domains

| Failure | Containment and output |
|---|---|
| Malformed Claude hook or envelope | Category-only ingress drop; no canonical event or partial snapshot. **Project doc / Parser type.** |
| Captured Claude shape rejected by the old parser | Correct the decoder first; until then no semantic claim is made from a dropped record. **Captured payload / Parser type.** |
| Missing Claude event | The machine cannot infer it; no replay or completeness guarantee. **Project doc.** |
| Incomplete OpenCode SSE fragment | Retain only adapter-local fragments; emit no tool event until the required join exists. **Captured payload / Parser type.** |
| OpenCode REST failure | No observation from that response; SSE and future sweep continue. **Design choice.** |
| Stale OpenCode REST response | OpenCode-local generation fence discards it before canonical mapping. Shared code never sees the response or fence. **Inference / Design choice.** |
| REST turn terminal while tool IDs remain open | Apply turn observation only; do not close any tool without its own terminal. **Captured payload / Design choice.** |
| Unknown tool ID | Do not fabricate an open tool or close another ID. An accepted external event still advances `activity_revision`. **Design choice.** |
| Two human waits | Preserve the first active wait, do not merge or fabricate a second, and emit a bounded diagnostic. No concurrent-wait UI is designed. **Design choice / Known limitation.** |
| Project identity failure | Preserve the existing per-session degraded identity fallback. **Project doc / Parser type.** |

### 2.4 Data lifecycle

```text
raw hook JSON / raw SSE frame / REST response
  -> adapter-local bounded decode
  -> adapter-local target routing and fragment/reconciliation state
  -> adapter-local action rendering and special-tool classification
  -> CanonicalEvent { opaque SessionKey, observed_at, cause, kind }
  -> SessionRegistry routes and serializes by SessionKey
  -> SessionMachine::apply
  -> Transition { state facts, attention, publication }
  -> complete generic projection or removal advice
  -> adapter-private publication shell
  -> complete SessionSnapshot or Gone
  -> core LiveState -> W -> render-time dismissal filter
```

Synthetic heartbeat publication is separate:

```text
timer -> SessionRegistry::heartbeat_due(now)
      -> per-session SessionMachine::heartbeat_due(now)
      -> SessionMachine::heartbeat(now)
      -> complete generic projection (if eligible) or Silent
      -> adapter-private publication shell
```

A heartbeat is not a canonical event, does not alter semantic state, and does
not represent an external event or observation.

### 2.5 State responsibility

* **Adapter-local ingress:** raw wire facts, wire ordering, fragment joins,
  transport observation state, request tokens, native IDs, response
  generations, sweeps, absence/tombstone eligibility, target routing, action
  rendering, special-tool classification, and source-specific reconciliation.
* **Shared adapter runtime:** canonical routing, one serialized machine per
  opaque `SessionKey`, and the heartbeat timer. `SessionKey` is
  hash/equality/routing-only; no other fields are available to the registry.
* **Adapter-private publication shell:** the key binding, parent metadata,
  conversion of a generic projection to the existing core output, and sink
  delivery.
* **`SessionMachine`:** turn state, ID-keyed open tools, one active human wait,
  actions, files, prompts, text, metadata, timestamps, attention, and
  publication advice.
* **Core:** latest complete snapshots, naming claims, W, parent/child render
  promotion, layout, and dismissal.

No row permits a lower layer to reach upward. In particular, shared code does
not own transport or source-reconciliation state, and core does not own
canonical events.

## 3. Architecture and layer stack

The companion artifact is the [proposed architecture diagram](./2026-09-08-session-state-proposed-design.excalidraw).

```mermaid
flowchart LR
  CRAW[Claude hook JSON / local envelope]
  ORAW[OpenCode SSE + REST]
  CM[Claude mapper\nprivate core identity + fresh SessionKey\nactual bounded shapes + classifier]
  OM[OpenCode-private mapper\nprivate core identity + fresh SessionKey\nprivate fence + fragments + sweeps]
  CE[CanonicalEvent\nopaque key + cause\nclosed union, bounded facts]
  D[SessionRegistry / dispatcher\nopaque-key routing\nserialize events, heartbeats, removal\nno source or transport checks]
  M[SessionMachine\nopen tools + one wait\nactivity revision + projection]
  H[Heartbeat scheduler /\n30s best-effort next_due\nno W, mode, or I/O]
  PUB[Adapter publication shell\nSessionKey → SessionId\ncomplete Snapshot / Gone]
  SE[SessionEvent\nSnapshot(SessionId) | Gone(SessionId)]
  L[LiveState]
  W[W reclassification + render\nparent/child display]
  U[UI dismissal filter\n(SessionId, dismissed_revision)]
  CRAW --> CM --> CE
  ORAW --> OM --> CE
  CE --> D --> M --> H --> PUB --> SE --> L --> W --> U
  M --> H
```

The layer stack is:

1. Existing transport and ingress.
2. Harness adapter decoders/mappers.
3. Closed canonical event model.
4. Adapter-side `SessionRegistry` dispatch.
5. Per-session `SessionMachine` reduction.
6. Heartbeat/publication shell.
7. Existing `SessionEvent` sink, core storage, W, render, and dismissal.

The canonical model and registry are shared **inside the adapter runtime**, not
between `SessionEvent` and `LiveState`. There is no second core event bus.

## 4. Evidence-backed canonical vocabulary

The union is canonical, not universal. An adapter emits only variants for
which it has a supported fact. A missing variant is not replaced with a guess.

All events carry an opaque `target: SessionKey`, `observed_at: Timestamp`, and
a provider-neutral `cause`: `ExternalEvent` or `ExternalObservation`.
`ExternalEvent` means a validated canonical event committed to an already-
admitted machine on its serialized lane. It always counts as real activity,
even when application preserves semantic state. It does **not** mean every raw
wire record: malformed/unsupported input, stale replay, adapter-only fragments,
and failed session admission never reach this boundary. `ExternalObservation`
means a current bounded external state observation and counts as real activity
only when applying it changes semantic or lifecycle state. The cause is not a
transport or source protocol leak; it lets the existing Snapshot/Gone boundary
preserve dismissal semantics.

```text
CanonicalEvent {
    target: SessionKey,
    observed_at: Timestamp,
    cause: ExternalEvent | ExternalObservation,
    kind: CanonicalEventKind,
}

CanonicalEventKind =
    SessionStarted { descriptor }
  | SessionObserved { descriptor, turn, content }
  | TurnStarted
  | TurnEnded { outcome: Option<TurnOutcome>, attention: Option<NeedsKind>, text }
  | ToolStarted { id: ToolId, behavior: ToolBehavior, action, file }
  | ToolProgressed { id: ToolId }
  | ToolFinished { id: ToolId, outcome: ToolOutcome }
  | HumanAttentionRequested { kind, related_tool: Option<ToolId>, text, detail: Primary | Fallback }
  | HumanAttentionResolved { related_tool: ToolId }
  | SessionEnded
```

This is pseudocode, not a committed Rust API. `SessionKey` is an independently
allocated opaque equality/hash/routing token with no `Deref` or `Serialize`; its
allocation is outside the shared module and has no additional fields.
`ToolId` is opaque and scoped to a key; no synthetic ID is generated.
`ToolBehavior` is `Ordinary` or
`RequiresHumanInput(NeedsKind)` and contains no tool name. Action, file, and
text fields are bounded/rendered facts. Attention detail is source-neutral:
`Primary` is the actual request/tool text and `Fallback` is a generic nudge.

`TurnOutcome` contains only `Succeeded`, `Failed`, and `Interrupted`; the last
is emitted only for an explicit turn-level interruption signal. `ToolOutcome`
contains only `Succeeded` and `Failed`, and a mapper emits either only when an
exact per-tool source signal supports it. There is no generic `Cancelled` or
`Unknown` outcome. `HumanAttentionResolved` is narrower than a tool terminal:
it requires an explicit source event carrying the related tool ID, clears only
the wait with that same ID, and never closes the tool. `TurnEnded::attention`
is mapper output; the machine does not run a text heuristic. Missing outcome
and missing correlation remain absent.

### 4.1 External observation shape

`SessionObserved` is a typed merge contract, not a bag of optional fields:

```text
ObservedField<T> = Keep | Set(T) | Clear

ObservedTurn =
    NoTurnFact
  | OpenNow { observed_open_at }
  | ClosedNow { status_since, outcome, attention }

SessionObserved {
    source_updated_at: Timestamp,
    descriptor: DescriptorObservation<ObservedField<_>>,
    turn: ObservedTurn,
    content: ContentObservation<ObservedField<_>>,
}
```

`Keep` means the source did not establish a fact, including a failed dependent
message fetch. `Clear` means a successful current response explicitly
established absence. `Set` supplies a bounded value. Adapters must not encode
unknown as `Clear`.

`OpenNow` means only that the turn was observed open at `observed_open_at`. If
an event-started turn is already open, the machine preserves its exact start
basis. If no turn is open, it creates an observed-open turn whose display basis
is the first accepted observation time; later identical open observations do
not restart that clock. `ClosedNow` closes an open turn and records the
provided terminal facts, but never closes a tool. Repeating the same current
observation is idempotent. A current open observation after a closed state
opens a new observed turn; a current closed observation after an open state
closes it. Adapter-local fences decide whether the observation is current
before it reaches this contract.

The state therefore distinguishes:

```text
turn = NoTurn
     | OpenTurn { basis: EventStarted(at) | FirstObservedOpen(at) }
```

The existing snapshot field may temporarily carry either timestamp for
compatibility, but UI/spec language must call it an activity basis, not claim
that a first-observed time is the actual turn start.

### 4.2 Identity boundary

The existing core identity remains the collision-safe:

```text
SessionId { harness: HarnessKind, native_id: NativeId }
```

`SessionKey` is an independent opaque shared token, illustrated as a private
monotonically allocated `SessionKey(u64)`. It has no `Deref` and no
`Serialize` implementation. Generic shared code may hash, compare, route, and
carry the token; it cannot import or mention `SessionId`, inspect source
identity, or recover the token's allocation context.

The adapter-private lifecycle is exact:

1. Admit a native route and perform duplicate-native admission checks inside the
   adapter.
2. Construct the namespaced core `SessionId` privately.
3. Allocate a fresh `SessionKey`, with no key reuse during the runtime.
4. Store a publication-shell binding containing `SessionKey -> SessionId` and
   the parent `Option<SessionId>` metadata.
5. Admit the key to the generic registry. On `Gone`, publish the complete core
   removal first, then remove the machine and binding; the retired key is not
   reused during that runtime.

The publication shell converts the generic projection into the existing
`SessionSnapshot` or `SessionEvent::Gone(SessionId)`. Snapshots, Gone, core
state, and dismissal therefore continue to use `SessionId`. Parent/child
projection is a publication-shell and core concern; the shared reducer never
interprets parent metadata or performs display promotion.

The current Claude `{top}:{agent}` native encoding is known to be non-injective
when used as an identity string. This proposal records that existing issue but
does not change the encoding.

### 4.3 Producer/evidence matrix

| Variant | Claude producer | OpenCode producer | Evidence maturity / limitation |
|---|---|---|---|
| `SessionStarted` | `SessionStart` | Not required; REST discovery uses `SessionObserved` | Captured in the successful interactive question run, plus parser/type and fixtures. **Captured payload / Parser type / Test fixture.** |
| `SessionObserved` | Optional descriptor refresh | REST session/message observation | `outcome`, `time.*`, title, location, and parent shapes are captured/parser/project-doc facts. REST remains turn/session-only. **Captured payload / Parser type.** |
| `TurnStarted` | `UserPromptSubmit` | `session.execution.started` | Claude `UserPromptSubmit` before the captured question tool is live-captured; this does not prove all successful-turn ordering. OpenCode lifecycle is parser/project-doc and captured in the 2026-08-27 spike. **Captured payload / Parser type / Project doc.** |
| `TurnEnded` | `Stop`/`StopFailure` | OpenCode execution terminal or REST terminal observation | Claude `Stop` after successful question completion is captured; `StopFailure` remains parser/fixture evidence. OpenCode variants are documented/parser and captured in cited spikes. **Captured payload / Parser type / Project doc / Test fixture.** |
| `ToolStarted` | `PreToolUse` | `input.started` + `called` join | Claude `AskUserQuestion` and OpenCode `question` starts are now captured with structured input and stable call IDs. **Captured payload / Parser type / Test fixture.** |
| `ToolProgressed` | None in supported set | `session.tool.progress` | Captured live for OpenCode. **Captured payload / Parser type.** |
| `ToolFinished` | Corrected `PostToolUse` or `PostToolUseFailure` | `session.tool.success`; no per-tool failure/cancel signal | OpenCode success and Claude object response are captured; old Claude parser drops the latter. Claude failure is parser/fixture-supported but not live-captured. **Captured payload / Parser type / Test fixture / Unresolved.** |
| `HumanAttentionRequested` | Permission/Elicitation/Notification, correlated only when the payload or unique private prompt join proves it | No current separate producer | Question-tool waits are created atomically by `ToolStarted { behavior: RequiresHumanInput }`, not by a second event. Claude permission/notification shapes are captured but the old decoder drops them. **Captured payload / Parser type / Project doc.** |
| `HumanAttentionResolved` | ID-bearing `PermissionDenied` or `ElicitationResult` | No current producer | The accepted Claude events explicitly report denial/result and carry a tool ID in the published/parser contract. No-ID resolution is not fabricated. **Project doc / Parser type / Test fixture.** |
| `SessionEnded` | `SessionEnd`/`SubagentStop` | Full REST list absence may become removal evidence | Normal Claude `/exit` `SessionEnd` is captured after the successful question run; `SubagentStop` remains parser/fixture evidence. OpenCode absence is current sweep authority. **Parser type / Project doc / Captured payload / Test fixture.** |

The matrix is an evidence ledger. A new producer needs a capture, parser
change, fixture, or project-doc authority before addition.

## 5. State machine and reduction rules

### 5.1 Machine state

One `SessionMachine` exists for one `SessionKey`:

```text
SessionState {
    descriptor,
    turn: NoTurn | OpenTurn { basis: EventStarted(at) | FirstObservedOpen(at) },
    open_tools: Map<ToolId, OpenTool>,
    active_human_wait: Option<HumanWait>,
    terminal_attention: Option<(NeedsKind, Timestamp)>,
    current_action: Option<RenderedAction>,
    recent_actions: bounded ring of RenderedAction,
    files_touched, last_user_prompt, final_assistant_text,
    activity_revision,
    last_semantic_change_at,
    last_emitted_update_at,
    next_heartbeat_due: Option<MonotonicInstant>,
}

OpenTool { id, behavior, started_at, action }
HumanWait { kind, related_tool: Option<ToolId>, since, text, detail }
```

Ordinary calls remain ID-keyed and may be parallel. A terminal for `a`
removes only `a`; it cannot close `b`, and a whole-turn terminal cannot close
either. **Design choice**, required by the settled requirements.

There is exactly one active human wait. A human-blocking tool is represented as
an open tool plus a wait when the mapper provides real correlation. An
uncorrelated permission/notification wait has `related_tool: None`; it does
not acquire a synthetic ID or create heartbeat eligibility. A second
simultaneous wait is unsupported in v1: the reducer retains the existing wait,
does not apply a second wait, returns a bounded diagnostic, and creates no
collection or additional UI state. A new correlated wait is the one exception:
it supersedes an existing uncorrelated wait as the more precise current
blocker. If the input is an accepted `ExternalEvent`, its
`activity_revision` still advances.

### 5.2 Attention precedence

The proposed projection order is:

1. active human attention -> `NeedsYou`;
2. otherwise any open tool -> `Running`;
3. otherwise an open turn -> `Running`;
4. otherwise stored terminal attention or existing `Idle` projection.

The first rule is supported in the narrower current mapped cases: an explicit
human-attention fact wins over ordinary running projection. **Parser type /
Project doc.** The generalized open-tool precedence, parallel open-set
behavior, and exact terminal-attention interaction are settled design choices;
acceptance tests and UI review validate them rather than reopen them.

The machine does not inspect a tool name. `NeedsKind` comes from a mapper.
`NeedsYou` is a badge, not a presence exemption.

### 5.3 Event rules

* `SessionStarted` establishes provider-neutral facts. `SessionObserved`
  applies only explicit `Keep`/`Set`/`Clear` descriptor and content operations.
  `OpenNow` preserves an existing exact event-start basis or creates one
  first-observed-open basis; `ClosedNow` closes only the turn. It never infers
  a tool terminal from a turn state or missing data. Repeating an identical
  observation is a semantic no-op.
* `TurnStarted` opens the turn, clears current-turn files, and retires an
  uncorrelated human wait from the prior lifecycle because the new user action
  is direct evidence that the old wait is no longer the current blocker. It
  does not clear open tools from earlier evidence or a correlated wait.
* `ToolStarted` inserts the actual ID, rotates the prior rendered action into
  the bounded ring, records mapper-provided file facts, and creates the one
  active wait atomically when its behavior requires human input. One raw
  question-tool start therefore produces one canonical event, one transition,
  and one revision increment—not a separate attention event.
* `ToolProgressed` refreshes real-activity time but does not invent or mutate a
  missing tool.
* `ToolFinished` removes only its actual ID. A successful terminal also clears
  the active human wait when, and only when, that wait carries the same tool
  ID. This is captured for Claude `AskUserQuestion` and OpenCode `question`.
  It never clears an uncorrelated permission/notification wait. If
  it removes the final open tool and the turn is closed, it cancels
  `next_heartbeat_due`. It does not clear or rewrite `current_action`.
* `HumanAttentionRequested` sets the one wait, preserving optional correlation
  and bounded text. If the active wait and request carry the same tool ID, the
  request is coalesced into that wait rather than treated as a second wait. The
  first primary kind remains authoritative; primary text may replace fallback
  text, while fallback evidence never replaces primary text. Exact duplicate
  evidence is a semantic no-op. A request with a different ID, or a no-ID
  request that cannot be proven identical, is a second simultaneous wait and
  is rejected as unsupported in v1 with a bounded diagnostic. The one
  exception is a new correlated request replacing an existing uncorrelated
  wait: the exact actionable request supersedes the vague wait rather than
  being discarded.
* `HumanAttentionResolved` clears the active wait only when the wait and event
  carry the same tool ID. It never closes the related tool. A missing or
  mismatched wait is a semantic no-op; as an accepted external event it still
  advances `activity_revision` and publishes the unchanged complete snapshot.
  There is no no-ID form and no ordering-based fallback.
* `TurnEnded` closes only the open turn, retires any uncorrelated mid-turn wait,
  and records mapper-supplied terminal attention/text. It **never** closes open
  tools or a correlated wait. If no tool remains open, it cancels
  `next_heartbeat_due`. It does not clear or rewrite `current_action`.
* `SessionEnded` returns `Gone`, cancels `next_heartbeat_due`, and removes the
  machine. W and dismissal never remove machine state.

### 5.4 Activity and publication markers

The machine keeps:

1. `activity_revision`: a per-session monotonic `u64`. An `ExternalEvent`
   always increments it. An `ExternalObservation` increments it only when
   applying the observation changes semantic or lifecycle state. Heartbeats
   never increment it, and an unchanged observation never increments it.
2. `last_semantic_change_at`: most recent event that changed semantic facts;
   source-freshness-only polls and heartbeats do not update it.
3. `last_emitted_update_at`: last complete snapshot publication, real or
   synthetic, retained as delivery bookkeeping rather than source activity.

`SessionSnapshot::last_updated` maps to source-authoritative activity for an
external observation, receipt time for a real event, or firing time for an
eligible synthetic heartbeat. It does not map generic reconciliation/enqueue
time to activity. A complete snapshot also carries `activity_revision`. The core stores
`(SessionId, dismissed_activity_revision)` for a dismissed tile and reopens
only when the snapshot revision is greater than the stored revision. `Gone`
clears the stored dismissal. This exposes freshness and real-activity
progression without exposing wire details.

OpenCode REST maps `time.updated` to `SessionObserved.source_updated_at`;
Claude real events use their receipt bases. **Parser type / Design choice.**
Required spec amendments are in §10.

### 5.5 Safety bounds and admission

These are technical safeguards for bounded in-memory state, not alternate
semantic behavior:

* `MAX_OPEN_TOOLS_PER_SESSION = 64`. A start beyond the bound rejects the
  newest excess start, never evicts an existing open tool, records a bounded
  diagnostic, and continues accepting terminals for retained IDs. Because the
  canonical external event reached the machine, this refusal still increments
  `activity_revision` and publishes the unchanged complete semantic projection.
  `Gone`
  clears all retained tools. An open turn still supplies heartbeat eligibility;
  the untracked excess tool does not.
* `MAX_SESSION_MACHINES = 1024`. The registry never evicts an existing
  machine. It rejects a new session admission while full, and a `Gone` removes
  the machine and frees the slot. Rejection emits a category-only bounded
  diagnostic and does not reserve the native identity, so a later event may
  retry admission after a slot becomes free. Because state is in-memory only,
  restarting agentgrid clears all machines. No automatic stale eviction is
  introduced: doing so would reverse the settled missing-terminal and
  no-eviction decisions.
* The OpenCode-private name-fragment map is bounded by
  `MAX_TOOL_NAME_FRAGMENTS_PER_SESSION = 256` and a global maximum of `8192`.
  It retains only the observed/current join direction
  `input.started` name -> `tool.called`. It does not retain reverse/called
  fragments or speculate about out-of-order support. The newest excess
  fragment is dropped, existing fragments remain, and no `ToolStarted` is
  fabricated.
* Canonical action, file, prompt, text, diagnostic, and metadata fields use
  the existing project bounds. Raw arbitrary JSON is decoded and bounded at
  the adapter edge; it is never retained in shared state.

## 6. Publication and heartbeat policy

### 6.1 `Transition`

```text
Transition {
    target: SessionKey,
    activity_revision: u64,
    activity_advanced: bool,
    semantic_change: bool,
    publication: Silent | Snapshot(complete projection) | Gone,
}
```

The projection is complete whenever present. Every accepted `ExternalEvent`
advances `activity_revision` exactly once and publishes a snapshot even when
`semantic_change` is false or the semantic operation is refused by a bound or
one-wait invariant. An `ExternalObservation` advances the revision and
publishes when applying it changes semantic/lifecycle state or advances
authoritative source freshness. A freshness-only observation does not advance
the revision; an observation with unchanged semantics and unchanged source
freshness is silent. “Rejected input” here means failure before
canonical commit—invalid canonical shape, unknown target, or failed machine
admission—not a valid current external event whose semantic effect is a no-op
or refused. Pre-commit rejection produces no transition and cannot mutate a
machine. The shared transition carries only the opaque key;
the adapter publication shell resolves it through its private identity binding
to emit the existing complete core snapshot or removal event at the core
boundary.

### 6.2 Synthetic heartbeat

The shared scheduler asks machines whether a snapshot is due. It knows only
`SessionKey`, machine state, and the fixed interval; it has no W knowledge, no
`WindowMode` input, and performs no input I/O.

```text
HEARTBEAT_INTERVAL = 30 seconds (fixed best effort)

eligible if an event-started turn exists OR an open tool exists
```

Publication is a two-step handoff. The machine prepares a complete projection;
the publication shell derives freshness from canonical source/event evidence
(or heartbeat firing time) and enqueues it. Only successful enqueue commits
`last_emitted_update_at` and `next_due`. Semantic event state is already accepted and is not rolled back if
the output sink fails; sink failure terminates that adapter runtime instead of
pretending a snapshot was published.

An eligibility-triggering canonical event publishes its normal complete
snapshot and, after successful enqueue, sets `next_due` to that committed
publication time plus 30 seconds; no duplicate immediate synthetic heartbeat
is emitted. At each deadline, an eligible session emits at most one synthetic
complete snapshot, then sets `next_due` from the successful publication time
plus 30 seconds. Missed deadlines produce no catch-up bursts. A normal complete
publication while still eligible likewise re-bases `next_due` from its
committed publication time.

An observed-open turn (`FirstObservedOpen`) does not establish a lease by
itself: REST state at an old source timestamp is not proof of execution now.
An active wait attached to an open human-blocking tool therefore keeps
`NeedsYou` fresh. A human wait by itself never creates heartbeat eligibility;
an uncorrelated wait ages through W only when no separate turn or tool remains
open. If another lifecycle is open, that lifecycle's heartbeat republishes the
whole snapshot, including the wait, until an explicit retirement rule applies.

A heartbeat returns a complete `Snapshot` with a new
`last_emitted_update_at`, while leaving semantic state,
`activity_revision`, and `last_semantic_change_at` unchanged. `last_updated`
therefore advances while `activity_revision` does not. It is not a canonical
event and does not reopen a dismissed tile. The cadence continues under
`Window::All`; no `WindowMode` input is sent into the adapter runtime, and the
scheduler performs no harness I/O.

This is a state-derived lease policy; not proof of continued execution. Its
synthetic publication upper bound is `<= 2N` per minute for N
eligible sessions: at roughly eight sessions it is `<= 16` per minute, and at
the configured maximum of 1024 sessions it is `<= 2048` per minute. A terminal
event that removes final eligibility cancels `next_due`. One scheduler pass
enqueues at most one heartbeat per due session, so simultaneous deadlines form
a bounded maximum burst of 1,024 snapshots rather than a catch-up loop.

### 6.3 Dismissal interaction

Dismissal remains a UI render filter in `shell/app.rs`:

```text
UI close -> store (SessionId, dismissed_activity_revision); retain LiveState and machine
heartbeat -> revision unchanged; do not reopen
unchanged external observation -> revision unchanged; do not reopen
next accepted ExternalEvent, even semantic no-op -> revision increases; reopen
changed external observation -> revision increases; reopen
Gone -> clear dismissal while removing the session
```

The implementation compares the complete snapshot's `activity_revision`, not
semantic content or publication freshness alone. This keeps heartbeat and
unchanged-observation snapshots hidden while reopening on an accepted external
event that leaves the semantic projection unchanged.

## 7. Chosen decomposition

These are proposed stable paths/symbols, not claims that the files already
exist:

```text
crates/dashboard/src/session_state/events.rs
  SessionKey, ToolId, CanonicalEvent, CanonicalEventKind,
  ToolBehavior, ToolOutcome, SessionObservation, TurnOutcome,
  ExternalEvent, ExternalObservation
crates/dashboard/src/session_state/machine.rs
  SessionMachine, SessionState, Transition, Publication
crates/dashboard/src/session_state/registry.rs
  SessionRegistry, dispatch, remove
crates/dashboard/src/session_state/publication.rs
  HeartbeatScheduler, PublicationShell
crates/dashboard/src/claude/mapper.rs
  ClaudeIngressMapper, map_envelope, ClaudeTargetRouter
crates/dashboard/src/opencode/mapper.rs
  OpenCodeIngressMapper, OpenCodeRefreshFence,
  map_sse_fragment, map_rest_observation
```

### 7.1 Claude mapper

```text
hook JSON
  -> corrected bounded parser / versioned envelope
  -> ClaudeTargetRouter + private prompt/tool correlation
  -> bounded JSON parse for adapter-local action/permission rendering
  -> mapper-only special-tool classifier
  -> CanonicalEvent
```

Decoder correction is prerequisite:

* `PermissionRequest.tool_use_id` is optional because the captured record has
  no such field. `related_tool` remains `None`; no ID is inferred from order.
* `Notification` accepts captured `message` and maps bounded text.
* `PostToolUse.tool_response` accepts the captured object as well as a string,
  serializing/bounding it before mapping.
* Captured optional `prompt_id` is retained, when present, as a bounded
  adapter-private correlation label and never enters a canonical event or core
  snapshot.

The Claude adapter records native `tool_use_id -> (SessionKey, ToolId,
prompt_id, tool_name)` after, and only after, the registry accepts the
corresponding `ToolStarted`.
A no-ID `PermissionRequest` is correlated only when that pair identifies
exactly one open tool. A `Notification` is correlated only when its `prompt_id`
identifies exactly one open tool. Ambiguity remains uncorrelated; there is no
“latest tool” fallback. Matching `PermissionRequest`/`Notification` facts are
then coalesced with the existing same-ID wait. The binding is removed on that
tool's terminal or session removal and is bounded by the 64 accepted open tools
per session.

This binding also supplies target routing for ID-bearing attention events that
omit `agent_id`, such as elicitation records. A uniquely matched no-ID
permission/notification uses the bound tool's target. If no unique binding
exists, the event follows the documented top-level uncorrelated fallback; the
adapter never guesses a child target.

These are **Captured payload / Parser type / Design choice** claims. The captured
`AskUserQuestion` input is `questions[]` with `question`, `header`, `options`,
and `multiSelect`; its matching `PostToolUse` carries the selected answer in an
object-valued response. Claude `agent_id` routing remains adapter-local;
permission/elicitation records without it use an exact private tool binding
when available and otherwise target the top-level key uncorrelated.

The bounded serialized `tool_input` may be parsed inside the Claude mapper for
the existing allowlisted action and permission renderers. Parse failure,
including truncation in the middle of JSON, produces the documented generic
tool-name fallback. The parsed value is temporary: it is not retained, logged,
placed in a canonical event, or sent to the dashboard core. `tool_response` is
accepted and bounded for lifecycle/content handling but is not made a generic
source of inferred semantics.

### 7.2 OpenCode mapper/reconciliation — OpenCode-private

```text
OpenCode SSE frame
  -> private outer decode and sessionID demux
  -> input.started {id,name} fragment map
  -> called {id,input} join and action rendering
  -> progress/success ID mapping
  -> OpenCode-private commit path
  -> canonical event, only after acceptance

OpenCode REST detail/list response
  -> private operation/generation/token fence
  -> descriptor/turn observation mapping only
  -> OpenCode-private commit path
  -> canonical SessionObserved, or private absence-tombstone decision
```

The OpenCode fence is entirely private and no private fence type enters a
shared API. Each valid session-scoped SSE envelope must carry OpenCode's
captured `durable.seq`; the adapter retains the greatest accepted source
sequence per admitted native session and rejects any frame whose sequence is
less than or equal to that watermark before fragment or canonical mutation.
Every valid session-scoped frame advances the watermark even when its event
kind is not otherwise consumed, so a later-arriving older lifecycle frame
cannot cross it. A forward gap is accepted without inventing missing events
and triggers a fenced detail refresh.

Separately, OpenCode assigns one private monotonic `operation_seq` to local
SSE commits, detail requests, and sweep/list operations. For each session it
retains the source sequence watermark, an input operation watermark, a detail
generation, a `latest_detail_token`, and a sweep generation/token. A response
is eligible only when its private token is still newest and its operation is
otherwise valid. Source sequence and local operation order solve different
problems: replay/out-of-order SSE versus concurrent REST response races.

The ordering rules are exact:

1. An SSE frame with missing `durable.seq`, or `seq <= last_source_seq`, emits
   no fragment, canonical event, snapshot, or refresh side effect. A sequence
   gap accepts the newer frame and schedules a fenced detail refresh.
2. A newer per-session SSE input operation watermark invalidates every older detail
   response for that session.
3. Starting a newer detail request invalidates every prior detail response.
4. A newer sweep invalidates every older sweep/list response.
5. The accepted response and its canonical enqueue happen on one
   OpenCode-owned serialized commit path. A rejected, superseded, failed, or
   malformed response emits no canonical event, no absence tombstone, and no
   state mutation.

Message-fetch failure leaves existing assistant text unchanged. A sweep may
   emit an absence tombstone only when it is the newest valid sweep, complete,
   and no newer SSE input or detail response exists for that session. The
   current `limit=500` has no cursor proof: `len == 500` is capped/incomplete,
   so listed records are upserted but no absence tombstones are emitted.

A late SSE after an absence tombstone does not directly re-admit the session.
Until that proof arrives, it may only trigger a new fenced detail fetch; it
cannot enqueue a session/tool event. Only a successful current REST response
that proves existence may re-admit it. Re-admission does not wait solely for a
later sweep.

The source-sequence watermark is cleared only when the adapter validly removes
that native session and allocates a fresh key on REST-proven re-admission. A
sequence reset for a still-admitted native session is unsupported rather than
silently treated as a new epoch; capture evidence is required before adding an
epoch heuristic.

An eligible private absence tombstone becomes `SessionEvent::Gone(SessionId)`
at the adapter publication boundary; it is not a canonical shared event.

REST list/detail owns descriptor and turn-level observed facts only. Accepted
tool/action/open-tool state remains sourced from exact joined tool events.
REST never fabricates `ToolFinished` and never clears tool-backed human wait.
The captured `question` flow ends with `session.tool.success` carrying the same
call ID, which maps to `ToolFinished(Succeeded)` and clears only the correlated
wait. Question cancellation remains unresolved.

## 8. Component contracts

### 8.1 Claude ingress mapper — `claude/mapper.rs`

**GUARANTEES**

* Emits only corrected, bounded Claude-derived canonical facts with fresh
  opaque `SessionKey` targets.
* Keeps raw decoding, field aliases, target routing, action rendering, and
  special-tool classification inside Claude.
* Parses only already-bounded serialized input, only inside Claude, and retains
  only the bounded rendered semantic result.
* Preserves optional permission correlation and never invents an ID.
* Uses captured `prompt_id` plus tool name to attach a missing permission ID
  only when exactly one accepted open tool matches; notification correlation
  likewise requires exactly one open tool for the prompt.
* Retains the owning `SessionKey` in the private open-tool binding so an
  ID-correlated event without `agent_id` reaches the tool's actual machine;
  absent/ambiguous binding uses the top-level uncorrelated fallback.
* Marks actual request/tool text primary and generic notification text fallback
  so same-ID duplicate signals coalesce without downgrading the wait.
* Maps ID-bearing `PermissionDenied` and `ElicitationResult` to exact
  wait-resolution facts without treating them as tool terminals.

**EXPECTS**

* A version-validated corrected envelope and delivery-order input; Claude has
  no completeness/replay guarantee.

**FAILURE BEHAVIOR**

* Malformed/unsupported input produces no canonical event and category-only
  diagnostics. Missing or ambiguous correlation stays missing; no latest-tool
  guess is made. Project failure uses the documented degraded identity.

**DOES NOT**

* Read transcripts, infer dropped events or permission resolution, inspect
  OpenCode, retain parsed arbitrary JSON, or pass Claude wire types to shared
  code.

**KNOWN LIMITATIONS**

* Parallel ordering, AskUserQuestion cancellation/failure, and resolution of a
  permission that cannot be uniquely correlated are not captured.

### 8.2 OpenCode ingress/reconciliation mapper — `opencode/mapper.rs`

**GUARANTEES**

* Owns all SSE/REST decoding, session demux, fragment assembly, action
  rendering, question classification, message extraction, request tokens,
  superseded-response checks, native IDs, sweeps, absence/tombstone
  eligibility, and stale fences.
* Emits only after an SSE join or REST response passes the local fence.
* Uses actual IDs; progress/success affect only their own IDs.
* Emits REST turn/session facts without fabricating per-tool outcomes.
* Maps successful current REST data to typed keep/set/clear field operations
  and `NoTurnFact`/`OpenNow`/`ClosedNow`; a dependent fetch failure maps to
  `Keep`, never `Clear`.
* Uses one private monotonic operation sequence plus per-session input
  watermarks, generations, and latest-detail/sweep tokens. Accepted response
  commit and canonical enqueue are one serialized OpenCode path.
* Rejects missing, duplicate, and out-of-order `durable.seq` values before
  fragment/canonical mutation; accepts forward gaps without reconstructing
  missing events and requests fenced REST reconciliation.
* A rejected, superseded, failed, or malformed response emits no canonical
  event, no absence tombstone, and cannot mutate shared state.
* A sweep emits absence only when newest, complete, and not superseded by a
  newer event/detail; `limit=500` with no cursor proof is capped/incomplete.

**EXPECTS**

* `input.started` supplies name, `called` supplies input, and the shared ID is
  the join key. **Captured payload / Parser type.**

**FAILURE BEHAVIOR**

* Unmatched fragments emit no action/tool event; stale or failed responses emit
  no canonical event and mutate nothing; message-fetch failure leaves existing
  assistant text intact; failed REST leaves prior machine state intact.
* A duplicate canonical tool start for an already-open ID is idempotent when
  its facts match and rejected when they conflict. A terminal for an ID that is
  no longer open is a semantic no-op. Neither case mutates another tool.

**DOES NOT**

* Expose SSE, REST, `seq`, generations, refreshes, raw names, or raw arguments
  or private fence types to shared code; treat REST terminal/absence as
  per-tool outcome.

**KNOWN LIMITATIONS**

* No captured per-tool failure/cancel exists. Successful question completion
  is captured through matching `session.tool.success`; the private REST/SSE
  authority rules above remain adapter-test obligations.
* A durable sequence reset within one still-admitted native session is
  unsupported; valid removal and REST-proven re-admission create a fresh key
  and watermark.

### 8.3 Canonical event model — `session_state/events.rs`

**GUARANTEES**

* Contains only provider-neutral IDs, bounded/rendered content, explicit
  `NeedsKind`, actual tool IDs, and optional facts.
* Is a closed union with an evidence entry for every variant.
* Applies existing field bounds and retains no raw arbitrary JSON.
* Missing IDs, terminals, and resolutions remain absent. Its envelope carries
  only an opaque key and the source-neutral `ExternalEvent` or
  `ExternalObservation` cause.
* Represents observations with explicit keep/set/clear field operations and a
  closed observed-turn union; absent knowledge cannot masquerade as absence.

**EXPECTS**

* A mapper has interpreted/validated wire data and assigned the correct key.

**FAILURE BEHAVIOR**

* Failed canonical validation is rejected before dispatch; no partial state.

**DOES NOT**

* Parse wire data, inspect source-specific names, own transport/order state, or
  publish to core.

**KNOWN LIMITATIONS**

* Per-tool failure is available only where an adapter has an exact supported
  signal; no-ID and otherwise missing attention-resolution facts remain absent.

### 8.4 Dispatcher/SessionRegistry — `session_state/registry.rs`

**GUARANTEES**

* Maintains one machine per admitted key, routes by opaque key, and serializes
  application per session.
* Receives only bounded canonical events with an opaque `SessionKey`.
* Serializes event application, heartbeat checks, and removal per session.
* Enforces `MAX_SESSION_MACHINES = 1024` without evicting existing machines.
* `Gone` removes its machine and frees an admission slot.
* Performs no source, stale-input, or transport checks.
* Sends only complete `Snapshot` or `Gone` through the existing sink.

**EXPECTS**

* Mapper-completed target routing and a session-admission request.

**FAILURE BEHAVIOR**

* A new admission at capacity is rejected without eviction; invalid canonical
  input does not mutate a machine; an orphan tool event cannot create invented
  metadata. Capacity rejection is category-only diagnosable and retryable
  after a slot is freed; process restart clears the in-memory registry.
* Adapter-only fragments, stale/replayed inputs, unsupported wire kinds, and
  failed admission do not advance activity revision because no canonical event
  reaches a machine.

**DOES NOT**

* Become a core bus, inspect wire data, apply transport/staleness policy, or
  route by any fields other than the opaque key. It cannot inspect
  `SessionKey`'s internals.

**KNOWN LIMITATIONS**

* In-memory and replay-less; ordering is per key, not global.
* If 1,024 machines are retained because removal evidence never arrives, new
  sessions remain untracked until `Gone` frees a slot or agentgrid restarts.

### 8.5 SessionMachine/reducer — `session_state/machine.rs`

**GUARANTEES**

* Owns one-session semantic state and returns typed `Transition` plus a
  complete projection.
* Supports parallel ordinary ID-keyed tools and ID-specific terminal closure.
* Enforces `MAX_OPEN_TOOLS_PER_SESSION = 64` by rejecting the newest excess
  start without evicting an existing tool.
* Whole-turn terminal never closes open tools; attention has no wire/name
  checks; activity revision, semantic-change time, and publication freshness
  stay distinct.

**EXPECTS**

* Serialized canonical events containing mapper-rendered actions, behaviors,
  IDs, bounded content, and descriptors.

**FAILURE BEHAVIOR**

* Unknown IDs do not close/create unrelated tools. Excess starts produce a
  bounded diagnostic and no partial snapshot; terminals for retained IDs still
  apply. A second wait preserves the first and returns a bounded overlap
  diagnostic. Invalid transitions produce no partial snapshot.
* A mismatched wait-resolution ID changes no semantic state and cannot clear or
  close another tool or wait.
* A duplicate start for an open ID with identical facts is a semantic no-op; a
  conflicting duplicate is rejected without mutation. A repeated terminal for
  an already-closed ID is a semantic no-op. Each remains one accepted external
  event and therefore advances activity revision once.

**DOES NOT**

* Know wire formats, source-specific names, transport/order metadata, or infer
  missing terminals, cancellations, answers, or correlations.

**KNOWN LIMITATIONS**

* One active wait only; an open record may remain lease-fresh until terminal
  removal; generalized open-tool precedence needs acceptance tests.

### 8.6 Heartbeat policy and publication handoff — `session_state/publication.rs`

**GUARANTEES**

* An eligibility-triggering event publishes its normal snapshot and sets
  `next_due` only after successful enqueue, to committed publication time plus
  30 seconds. At each deadline it emits at
  most one synthetic complete snapshot per eligible session, re-bases from
  actual publication time, and never catches up missed deadlines. A terminal
  removing final eligibility cancels `next_due`.
* It is a state-derived lease policy; not proof of continued execution. It
  changes `last_updated`/publication freshness without changing semantic state
  or `activity_revision`. A wait alone never creates eligibility; any separate
  open turn/tool still heartbeats the complete session projection.
* Returns only a complete generic projection or removal advice to the
  adapter-private publication shell; that shell alone converts it to the
  existing core boundary.

**EXPECTS**

* The fixed best-effort 30-second interval and serial machine calls; it has no
  W knowledge and receives no `WindowMode` input.

**FAILURE BEHAVIOR**

* Missed deadlines invent no wire events and produce no catch-up bursts; sink
  closure stops this runtime without partial output or a false publication
  commit. Already-applied semantic state is not rolled back.

**DOES NOT**

* Know wire data, layout, dismissal, or completion semantics.

**KNOWN LIMITATIONS**

* An eligible open record may keep the state-derived lease fresh until
  terminal removal; the bound is `<= 2N` synthetic publications per minute,
  `<= 16` at roughly eight sessions, and `<= 2048` at 1024 sessions.

### 8.7 Existing adapter output — `adapter.rs::SessionEvent`

**GUARANTEES**

* Remains exactly `Snapshot(Box<SessionSnapshot>)` or `Gone(SessionId)`.
* Every snapshot is a complete replacement; `Gone` remains explicit removal.
* Carries machine-owned `activity_revision` alongside publication freshness.
* Keeps `SessionId` and `parent: Option<SessionId>` at the core identity
  boundary; parent/child display remains core-side.

**EXPECTS**

* A complete provider-neutral projection with already-rendered action text and
  publication freshness.

**FAILURE BEHAVIOR**

* No partial/incremental event is sent; failed transition retains prior state.

**DOES NOT**

* Fold canonical events, run W, promote parents, or resolve dismissal.

**KNOWN LIMITATIONS**

* The open-tool set and semantic-change timestamp remain machine-internal;
  publication freshness and `activity_revision` cross the boundary.

### 8.8 UI dismissal — `shell/app.rs::App`

**GUARANTEES**

* Dismissal hides a stable ID as a render filter, not Gone, machine removal,
  external cancellation, or external acknowledgement.
* Dismissal stores `(SessionId, dismissed_activity_revision)`. Heartbeats and
  unchanged observations do not reopen it; an accepted external event or a
  changed observation does, even if the semantic projection is unchanged;
  `Gone` clears it while removing the session.

**EXPECTS**

* Stable tile-to-ID selection and the complete snapshot's
  `activity_revision`.

**FAILURE BEHAVIOR**

* Stale/synthetic/unchanged updates cannot clear dismissal; missing selection
  is a no-op.

**DOES NOT**

* Send cancellation, mutate a machine, or bypass W.

**KNOWN LIMITATIONS**

* In-memory only. The revision comparison and `Gone` cleanup need explicit
  tests.

## 9. Candidate comparison

### A — adapter-local mappers + closed canonical reducer (**chosen**)

Each adapter owns decoding, assembly, routing, action rendering,
classification, and OpenCode reconciliation; both call one closed reducer
through a shared per-session registry.

This fits the evidence: the two lanes genuinely share ID lifecycle, action
rotation, attention, and timestamp responsibilities, while their wire facts
are not interchangeable. It centralizes parallel ID-specific terminals,
one-wait semantics, timestamp distinctions, and heartbeat eligibility without
moving SSE/REST or tool-name knowledge into shared code. The main risk—a union
  becoming a disguised wire model—is controlled by the closed union and §4.3
evidence matrix.

### B — base reducer with harness overrides

Rejected because the exceptions are the source boundaries themselves: Claude's
optional permission correlation and target asymmetry, and OpenCode's
fragmented SSE/REST generation race. Override hooks would either leak raw
source conditions into the base or force harness branches, violating the
settled requirement that shared code know nothing about SSE, REST, generations,
refreshes, OpenCode, Claude, or names. This rejection is based on the evidenced
failure domains, not a generic anti-inheritance rule.

### C — two adapter reducers plus shared helpers

Rejected because the current implementation already demonstrates the
duplication: singular Claude pending ID versus OpenCode question marker,
different ring caps, no common open-tool set, and different clearing clocks.
Helpers would not centralize parallel terminals, heartbeat eligibility,
three-clock semantics, or one-wait behavior. The known wire differences still
belong in the mappers, but the semantic state should not remain duplicated.

## 10. Specification amendments

The earlier evidence-based wording was not consistent with synthetic
heartbeats. The following amendments were applied to the dashboard specs on
2026-09-08. They remain implementation prerequisites, not unresolved design
decisions; the 30-second lease, identity boundary, activity revision, and
private fence are settled here.

1. **`docs/specs/dashboard/overview.md` R3.4:** retain W as sole authority,
   but explicitly permit a fixed 30-second synthetic complete-snapshot lease
   while an open turn/tool remains evidenced, including immediate publication
   on eligibility; permit a correlated human-blocking open tool to keep
   `NeedsYou` fresh; state that a wait alone creates no heartbeat eligibility
   and that none of this bypasses W.
2. **`docs/specs/dashboard/visuals.md` R6.7 and layout text:** change
   “needs-you means the turn has ended” to include a mid-turn human-blocking
   tool wait and document precedence `NeedsYou > open tool Running > open
   turn Running > terminal/Idle`. Do not add concurrent waits or UI.
3. **`docs/specs/dashboard/client.md` R1.4/R1.7:** include synthetic whole
   snapshots, define `last_updated` as source/event/heartbeat freshness, and
   document that a missing terminal may keep adapter-owned state fresh while
   `Gone` remains the only core removal message.
4. **`docs/specs/dashboard/claude.md` R13/R14/R17:** correct the raw shapes
   (`PermissionRequest.tool_use_id` optional, `Notification.message`, and
   object-or-string `PostToolUse.tool_response`), preserve missing correlation,
   and add the missing-terminal heartbeat consequence without claiming replay
   or completeness.
5. **OpenCode R4/R6.4 contract in `client.md`:** document the adapter-private
   operation sequence, input/detail/sweep invalidation rules, serialized
   response commit, complete-sweep/`limit=500` tombstone eligibility, late-SSE
   re-admission rule, canonical ID-specific progress/success, REST's inability
   to fabricate per-tool outcomes, and captured ID-specific question success.
6. **Snapshot/activity contract:** add generic evidenced freshness and the
   machine-owned `activity_revision`; define dismissal as revision comparison;
   keep `last_semantic_change_at` exposure optional diagnostic work; treat
   `Running { turn_started }` naming as non-blocking; never call an external
   observation the actual turn start without a turn-start fact.
7. **Dismissal requirement:** specify that heartbeat/unchanged polls do not
   reopen a dismissal while the next accepted real event does, even when its
   semantic projection is unchanged.

Implementation must conform to these amended specifications. Their completion
does not reopen the settled design decisions above.

## 11. Validation and failure scenarios

### 11.1 Ingress and mapper tests

* Captured Claude `PermissionRequest` without ID is accepted with
  `related_tool: None`; no synthetic ID appears.
* Captured `Notification.message` is accepted and bounded; object-valued
  captured `PostToolUse.tool_response` is accepted after bounded serialization.
* Transcript paths and non-allowlisted raw fields never reach canonical state.
* Valid bounded Claude tool input renders allowlisted action/permission text;
  truncated or invalid JSON falls back to the generic tool-name rendering
  without panic, retention, or raw JSON crossing into shared state.
* Claude `agent_id` routes a child. A no-`agent_id` attention event routes to a
  child only through an exact private open-tool binding; without that proof it
  remains top-level and uncorrelated.
* OpenCode `input.started` + `called` joins only on the same session-scoped
  ID; unmatched `called` emits no `ToolStarted`.
* OpenCode progress/success affect only the actual ID; REST never emits a
  per-tool terminal.
* A newer SSE input invalidates an older detail response; a newer detail
  invalidates prior detail; a newer sweep invalidates older sweep/list work.
* OpenCode rejects missing, duplicate, or decreasing `durable.seq` before
  fragment mutation. A forward gap accepts the current event, invents no
  missing lifecycle facts, and triggers only a fenced REST detail refresh.
* Reconnect replay cannot reopen a completed tool. Identical duplicate starts
  and repeated terminals are idempotent; a conflicting duplicate start mutates
  nothing.
* Rejected, failed, or malformed OpenCode responses emit no canonical event,
  tombstone, or mutation; message-fetch failure preserves existing text.
* A capped `limit=500` list upserts listed records but emits no absence
  tombstone; late SSE after a tombstone requires a current successful detail
  proof before re-admission.

### 11.2 Reducer tests

* Parallel ordinary tools `a` and `b`: terminal `a` leaves `b` open and
  `Running`; whole-turn terminal closes neither.
* A human tool creates one open tool plus one wait and projects `NeedsYou`.
* An uncorrelated attention request alone has no heartbeat and ages through W;
  a separate open lifecycle still heartbeats the complete projection.
* `TurnStarted` and `TurnEnded` retire an uncorrelated wait without closing any
  tool; a new correlated request supersedes an existing uncorrelated wait.
* Same-ID question/permission/notification evidence coalesces into one wait;
  primary kind/text is not downgraded by fallback notification text. A truly
  different or unprovable second wait preserves the first and returns overlap
  diagnostics.
* Claude prompt correlation attaches a no-ID permission only for one exact
  `prompt_id + tool_name` candidate and a notification only for one exact
  prompt candidate; ambiguous parallel candidates remain uncorrelated.
* `ToolFinished` closes only its own tool. A successful finish clears the one
  human wait only when its related tool ID matches; uncorrelated waits remain.
* An observed-open turn preserves an existing event-start basis and does not
  restart on identical polls; an observed terminal closes only the turn. A
  failed/unknown observed field keeps prior state, while explicit absence may
  clear it.
* An explicit `HumanAttentionResolved(a)` clears only a wait correlated to
  `a`, leaves tool `a` open, and is a semantic no-op for a mismatched or
  uncorrelated wait.
* Each accepted external event advances `activity_revision`; only a changed
  external observation does so; only semantic change updates change time; only
  publication updates emitted freshness.
* Raw malformed/unsupported input, stale replay, an incomplete OpenCode name
  fragment, and failed session admission produce no canonical commit and no
  revision. A canonical unknown terminal, duplicate, second wait, or 65th tool
  start advances revision once while preserving/refusing semantic state.
* Heartbeat returns a complete snapshot and no canonical event.
* Failed sink enqueue does not advance publication freshness or `next_due` and
  stops the adapter runtime; successful enqueue commits both. One scheduler
  pass emits at most one heartbeat per due session.
* Session end returns Gone and removes the machine.
* Tool/turn terminals leave the latest current action visible; the next tool
  start rotates it into recents and replaces it.
* The 65th open-tool start is rejected without evicting earlier tools; a
  retained-ID terminal still applies, and an open turn still heartbeats.
* The 1025th machine admission is rejected without evicting existing machines;
  Gone frees a slot.
* OpenCode fragment bounds reject newest excess fragments in both the per-
  session and global cases without creating a speculative tool.

### 11.3 Core/UI tests

* Open work remains visible only while heartbeat snapshots are younger than W;
  stopping them lets W demote it.
* Correlated human waiting is still W-governed; uncorrelated waiting alone
  creates no heartbeat eligibility.
* Dismissal survives heartbeat and unchanged poll, reopens on the next
  accepted real event (including a semantic no-op), and clears on Gone.
* Parent/child W promotion remains in snapshot-only `shell/reclassify.rs`;
  no canonical event reaches render.
* Same native ID across harnesses creates distinct `SessionId`s and keys; core
  dismissal stores `(SessionId, dismissed_activity_revision)`.

### 11.4 Evidence-gate tests

Keep these marked unresolved rather than inventing fixtures: uncorrelated
permission resolution, AskUserQuestion failure/cancellation, OpenCode question
cancellation, OpenCode per-tool failure/cancel, and Claude parallel ordinary-
tool ordering. Successful AskUserQuestion and OpenCode question completion are
captured in `tasks/spikes/2026-09-08-question-tool-events.md`. Overlapping human waits are not a
deferred feature: v1 rejects a second simultaneous wait.

## 12. Assumptions, out of scope, and open questions

### Assumptions

* `SessionId { harness, native_id }` remains the collision-safe core identity;
  adapters allocate fresh opaque `SessionKey` tokens and retain the private
  publication bindings for shared routing.
  Project identity fallback remains as documented.
* Adapters can provide local observation time; dashboard remains in-memory and
  replay-less.
* Existing snapshot fields suffice for current UI; an open-tool list need not
  cross the core boundary.

### Out of scope

* Concurrent human-wait structures/UI; a third harness; cross-harness merging;
  generic tool-name registries; unsupported failure/cancellation inference;
  source-independent REST reconciliation; transcript reading; and changing
  parent/child render responsibility.

### Deferred evidence and non-blocking follow-ups

1. Should `Running { turn_started }` become a neutral activity-start field?
   This is non-blocking naming work.
2. What capture establishes Claude no-ID permission resolution without an
   invented relationship? Until then, no resolution guarantee is made.
3. What capture establishes OpenCode question cancellation or failure? The
   successful answer/completion path is captured and resolved by matching
   `session.tool.success`; other terminals remain unsupported.
4. Should `last_semantic_change_at` cross the Snapshot/Gone boundary for
   diagnostics, or remain machine-internal? This is non-blocking diagnostic
   exposure work; `activity_revision` is the settled dismissal field.

## 13. References

* [Current architecture](../docs/design/session-state-current.md)
* [Problem brief](./2026-09-08-session-state-machine.design-problem.md)
* [Proposed diagram](./2026-09-08-session-state-proposed-design.excalidraw)
* [`adapter.rs`](../crates/dashboard/src/adapter.rs) and [`snapshot.rs`](../crates/dashboard/src/snapshot.rs)
* [`shell/live.rs`](../crates/dashboard/src/shell/live.rs), [`shell/reclassify.rs`](../crates/dashboard/src/shell/reclassify.rs), and [`shell/app.rs`](../crates/dashboard/src/shell/app.rs)
* [`client.md` R1.3/R1.4/R4/R6.4](../docs/specs/dashboard/client.md)
* [`overview.md` R3–R3.4](../docs/specs/dashboard/overview.md) and [`visuals.md` R6.7](../docs/specs/dashboard/visuals.md)
* [`claude/hook.rs`](../crates/dashboard/src/claude/hook.rs), [`claude/wire.rs`](../crates/dashboard/src/claude/wire.rs), [`claude/state.rs`](../crates/dashboard/src/claude/state.rs), and [`claude/DESIGN.md`](../crates/dashboard/src/claude/DESIGN.md)
* [`claude.md` R13–R17](../docs/specs/dashboard/claude.md), [Claude evidence](../tasks/spikes/2026-09-03-claude-dashboard-support/EVIDENCE.md), [redacted schemas](../tasks/spikes/2026-09-03-claude-dashboard-support/redacted-schemas.md), and [captured permission flow](../tmp/permission-capture/events-interactive-full.jsonl)
* Claude fixture/test authorities: [`hook_tests.rs`](../crates/dashboard/src/claude/hook_tests.rs), [`wire_tests.rs`](../crates/dashboard/src/claude/wire_tests.rs), [`state_tests.rs`](../crates/dashboard/src/claude/state_tests.rs), and [`claude_ingress.rs`](../crates/dashboard/tests/claude_ingress.rs)
* [`opencode/mod.rs`](../crates/dashboard/src/opencode/mod.rs), [`reconcile.rs`](../crates/dashboard/src/opencode/reconcile.rs), [`session_state.rs`](../crates/dashboard/src/opencode/session_state.rs), and [`action_line.rs`](../crates/dashboard/src/opencode/action_line.rs)
* OpenCode fixture/test authorities: [`mod_tests.rs`](../crates/dashboard/src/opencode/mod_tests.rs) and [`reconcile_tests.rs`](../crates/dashboard/src/opencode/reconcile_tests.rs)
* [`opencode-client` SSE/REST types](../crates/opencode-client/src/sse.rs), [`opencode.rs`](../crates/opencode-client/src/opencode.rs), [live SSE catalog](../docs/internal/opencode-sse-event-catalog-2026-09-01.md), [wire behavior spike](../docs/internal/opencode-wire-behavior-2026-08-27.md), and [status signals](../tasks/spikes/2026-09-01-status-signals.md)
