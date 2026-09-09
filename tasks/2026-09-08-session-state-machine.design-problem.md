# Design problem — one generic session state machine (tool-call-aware) driving session state

Date: 2026-09-08
Status: **historical problem brief, amended after design and live capture.** This file records the
problem that led to the solution. Settled behavior is authoritative in
`tasks/2026-09-08-session-state-machine.design.md`, and live question-tool evidence is in
`tasks/spikes/2026-09-08-question-tool-events.md`. Where this brief asks a question those later
artifacts answer, the later artifact wins.

Repo root for every path below: `/Users/ajeesh/projects/madaboutcode/opencode-mcp`.

---

## 1. TL;DR / design problem statement

agentgrid is a full-screen TUI that watches coding-agent sessions across multiple *harnesses*
(Claude Code via opt-in command hooks, opencode via REST+SSE). Today each harness adapter keeps its
own bespoke per-session state and attention logic, and the two implementations overlap heavily yet
diverge in mechanism (one is event-driven, one is wire-timing-derived). A session that has an open
turn or tool can read as **Idle** because no complete snapshot refreshes its publication time while
that lifecycle remains open, and the core's only screen-presence rule is a staleness window, `W`.

**The problem to solve:** design **one generic, harness-agnostic session state machine** that is the
single driver of a session's state — attention badge, tool-call lifecycle, action/content fields, and
liveness/update policy — built from good software-engineering principles (composition over
duplication, proper abstractions, modular, composable, testable), where each harness plugs in only
its own *wire interpretation* (signal mapping + tool classification). It must work for Claude Code's
hooks and opencode's SSE alike. `W` remains the sole screen-presence authority: lifecycle state can
cause a fresh complete snapshot to be published, but no badge bypasses `W`.

---

## 2. Goal (as directed)

> Have the state machine drive the state of the session — and that too it should be able to be built
> out as generic as possible, and only use good software-engineering principles to avoid repetition
> and modular/composable with proper abstractions and composition.

Derived requirements for the eventual design:

- **One state machine concept**, not two divergent ad-hoc implementations (today: `claude/state.rs`
  vs the opencode adapter's `session_state.rs` + `reconcile.rs`).
- **Generic across harnesses**: the shared machine carries no Claude wire type and no opencode wire
  type; harness knowledge enters only through injectable/pluggable mapping points (signal mapping,
  tool classification). The precedent for this repo is `crate::text` (shared pure helpers both
  adapters call) and `snapshot.rs` (provider-neutral model).
- **DRY / composable**: the tool-call correlation, human-answer-tool classification, action-ring /
  current-action rotation, and attention projection each exist in exactly one place.
- **Testable**: a pure transition core (events in → state out) with fixture-driven tests, matching
  the repo's existing unit-test discipline.
- **Correct against the amended invariants in §4**, especially R3.4: no exemption from `W`, with
  bounded state-derived complete-snapshot heartbeats for open turns and tools.

---

## 3. System context

### 3.1 What agentgrid is

agentgrid is the dashboard binary of this repo (`crates/dashboard`, binary name `agentgrid`; crate
lib name `dashboard`). It renders live *sessions* (interactive coding-agent sessions) grouped by
*project* into tiles on a terminal, with an attention badge per session. See
[`CLAUDE.md`](CLAUDE.md) (Project Map), the architecture in
[`docs/specs/dashboard/overview.md`](docs/specs/dashboard/overview.md), and
[`docs/specs/dashboard/`](docs/specs/dashboard/) generally.

Harnesses today:
- **opencode** — always-on, watchable via REST (`GET /api/session`, `/api/event` SSE) through the
  shared `opencode_client` crate. Adapter:
  [`crates/dashboard/src/opencode/mod.rs`](crates/dashboard/src/opencode/mod.rs).
- **Claude Code** — opt-in and manual; the user registers Claude Code command hooks that invoke
  `agentgrid claude-hook`, which forwards a bounded allowlisted event envelope over a Unix socket to
  the dashboard. Spec: [`docs/specs/dashboard/claude.md`](docs/specs/dashboard/claude.md)
  (R11–R17). Adapter: [`crates/dashboard/src/claude/mod.rs`](crates/dashboard/src/claude/mod.rs),
  ingress [`claude/hook.rs`](crates/dashboard/src/claude/hook.rs).

### 3.2 The harness→core boundary (constrains where any state machine may live)

- **R1.3 / `adapter.rs`**: the core depends only on `HarnessAdapter`, `SessionEvent`, and
  `SessionSnapshot`. Core never sees a harness wire type. Adapters own all wire interpretation.
- **R1.4**: adapters push **whole-state snapshot upserts** or `Gone` tombstones — never fine-grained
  events. `client.md` R1.4 records that a normalized *event bus in the core* was explicitly
  **rejected** ("Why not a fine-grained event stream"): the adapter already holds per-session state
  to build snapshots, and a core-side event stream would duplicate it. **Implication:** the session
  state machine belongs *inside the adapter layer* (or as shared pure code that adapters call and
  fold into snapshots), not in the core's render loop.
- Core side: `shell/live.rs::LiveState` keeps the latest `SessionSnapshot` per `SessionId`;
  `shell/reclassify.rs` is the *only* place that turns stale sessions into `Idle` (the window rule);
  `shell/app.rs` drains → reclassify → render every frame.

### 3.3 The attention model

[`snapshot.rs`](crates/dashboard/src/snapshot.rs) defines the provider-neutral types:

```rust
pub enum AttentionState {
    Running { turn_started: Timestamp },
    NeedsYou { kind: NeedsKind, turn_ended: Timestamp }, // NeedsKind = Nudge | Question | Permission
    Idle    { last_update: Timestamp },
}
```

plus `SessionSnapshot` (attention, `current_action`, `recent_actions`, `files_touched`,
`final_assistant_text`, `last_user_prompt`, `wire_title`, `parent_id`, `created_at`, `last_updated`).
`AttentionState::Idle` is a **badge**, not an eviction: see §4.1 (R3.4).

### 3.4 Window + staleness today

- `overview.md` R3: active = last update within configurable window `W` (default 15m).
- R3.2/R3.3: outside-`W` sessions demote; a parent stays active while a child is active inside `W`.
- `shell/reclassify.rs::reclassify`: demotes **any** stale `Running`/`NeedsYou` to `Idle` and widens
  top-level sessions by freshest child; also promotes a parent with a `Running` child.
- R3.4 (new this session) states the invariant explicitly — full text in §4.1.

---

## 4. Invariants and hard constraints the design must respect

### 4.1 R3.4 — `W` is the sole screen-presence authority (historical wording)

> **R3.4** — `W` is the sole screen-presence authority, and no attention state overrides it. A
> session's attention — `Running`, `NeedsYou` of any kind, or `Idle` — is a badge the adapter
> proposes, never a claim on screen presence: a session renders as a tile only while a snapshot
> update for it (or, R3.3, for one of its subagents) is younger than `W`, regardless of what its
> latest badge says. Nothing an adapter reports exempts a session from `W` or keeps a tile visible
> past it. An in-flight tool call, an unanswered `AskUserQuestion`/`question`/permission prompt, and
> a plain `Running` badge all demote to idle exactly like a quietly finished turn once `W` elapses
> with no fresh update; the only on-screen remnant of a session outside `W` is its idle context chip
> (R3.2, `layout.md` R5.2). A harness that can prove a session is still working while no event
> arrives — the in-flight-tool-call case — expresses that proof as fresh updates (re-emitting a
> snapshot, or consuming the harness's own mid-flight progress signal), never as an exemption from
> `W`; the moment the provable work ends, the updates stop and `W` is measured from the last one.

`docs/specs/dashboard/overview.md` R3.4 (added this session, after R3.3).

**Amendment after design review:** R3.4 now permits a fixed 30-second synthetic complete-snapshot
heartbeat while a turn or tool remains open. This does not bypass `W`: it updates the timestamp that
`W` evaluates. It is a state-derived lease, not proof that the harness is still executing. A
correlated question wait remains an open human-blocking tool and therefore receives heartbeats; an
uncorrelated notification or permission wait does not. A missing terminal can consequently keep a
session fresh indefinitely; dismissal is the user recovery mechanism.

### 4.2 Other constraints

- **R1.3/R1.4** — no wire type in the core; whole-snapshot upserts only, including synthetic
  heartbeat snapshots; no core-side event bus.
- **`W` demotion is display/eviction; `AttentionState::Idle` is a badge.** Past wording in the Claude
  docs ("permission badge persists indefinitely", R4.1's "still running, indefinitely") described
  *adapter-internal* state or *wire* claims and has now been qualified to say so (see §5 history,
  §8 file map). A design must never reintroduce the ambiguity.
- **Evidence/no-inference discipline (Claude, `claude.md` R13/R14/R17)** — allowlisted events and
  fields only; never infer unobserved events; no completeness guarantee for Claude sessions (dropped
  events are expected: R16 rate drops, floods, listener gaps).
- **Cost/rate** — each Claude hook event is a short-lived process + one bounded socket write (R16);
  an opencode refresh is a REST round-trip; the reconcile sweep runs every 60s. Update-emission
  policy therefore has real cost and must be bounded/deliberate.
- **Privacy** — Claude hook content never leaves allowlisted fields; category-only logging.
- **Determinism/tests** — existing pure transition functions are unit-tested with fixtures; new
  shared machine must be too.
- **Specs are consumer-observable; R-numbers are stable identifiers.** Any spec change adds
  requirements; it never renumbers.

---

## 5. The concrete problem scenarios

### 5.1 A session reads **Idle** while a tool call is genuinely running (observed/bug)

Repro shape: a session starts a long-running tool call — a long `Bash`/`shell` command, a long
`subagent`/`Agent` delegation, a tool that waits on an external process. Between the tool-call
**start** signal and its **completion** signal, no further events arrive (or the arriving events are
not consumed). After `W` (default 15m; user can shrink it to 1m) with no update, `reclassify`
demotes the session to `Idle` and the tile disappears — while the call is still executing.

- Claude: `PreToolUse` fires at call start, `PostToolUse`/`PostToolUseFailure` only when it
  completes. A call running > `W` with no events is *indistinguishable from a hung session* at the
  hook layer (no mid-call hook event exists). See `claude.md` R13/R14 and the hooks lifecycle.
- opencode: the same shape, but mid-flight events **do** exist (`session.tool.progress`) and are not
  consumed by the adapter today (§6.2), so the window is the only thing that can demote it.
- Root cause framing: the current per-session logic is **turn-based and event-stamp-based**, not
  tool-call-aware. `AttentionState` tells you nothing about "a tool call is open right now", and
  there is no mechanism for "provably still working ⇒ keep producing fresh updates" (§4.1) — only
  for "received an event at time T".

### 5.2 Tools that block on the human must classify as waiting, not running

Some tool calls hand the turn to the human and cannot proceed without an answer:

- Claude Code: `AskUserQuestion` (only known instance; `claude/state.rs` `HUMAN_ANSWER_TOOL_NAMES`),
  plus permission gates (`PermissionRequest`/`Elicitation`), plus `Notification` sub-types
  (`permission_prompt`, `agent_needs_input`, `idle_prompt`).
- opencode: the built-in `question` tool (spec R4.1) — while it waits, the wire still reports the
  turn as running (`outcome` absent) *indefinitely*, so the adapter must override wire timing.

These must produce `NeedsYou { kind: Question|Permission }`, never `Running`. A wait correlated to
an open human-blocking tool receives the same 30-second state-derived heartbeat as any open tool. An
uncorrelated permission or notification wait creates no heartbeat eligibility
of its own and ages through `W` when no separate turn/tool remains open.

### 5.3 The current implementations duplicate each other yet diverge

Both adapters already implement fragments of the same machine in different bespoke shapes (§6.3):
tool-call start→Running, human-answer-tool → Question, id-keyed correlation, "clears on the next
relevant thing". This is the repetition the goal (§2) says to eliminate via one composable machine.

---

## 6. Harness signal inventory (the state machine's raw inputs)

### 6.1 Claude Code — command hooks (allowlisted 15-event contract, R13)

Hook events and the adapter's current role (`claude.md` R13/R14 table; `claude/hook.rs`
`ClaudeEvent`; registered by the user as command hooks invoking `agentgrid claude-hook`,
`claude/command.rs`):

| Claude hook event | Carries (R14) | Role for a session state machine |
|---|---|---|
| `SessionStart` | `source`, `model` | session born / resumed / cleared / compacted |
| `UserPromptSubmit` | `prompt` | new turn begins (human) |
| `PreToolUse` | `tool_name`, `tool_use_id`, `tool_input`, `agent_id` | **tool call starts** (fires before the call runs; also before permission check) |
| `PostToolUse` | `tool_name`, `tool_use_id`, `tool_input`, object-or-string `tool_response`, `agent_id` | **tool call completed successfully**; object response captured for `AskUserQuestion` |
| `PostToolUseFailure` | `tool_name`, `tool_use_id`, `tool_input`, `error`, `agent_id` | **tool call completed with failure** |
| `PermissionRequest` | `tool_name`, optional `tool_use_id`, `tool_input` | tool is gated on a human allow/deny; captured `AskUserQuestion` request had no ID |
| `PermissionDenied` | `tool_name`, `tool_use_id`, `denial_reason` | gate resolved (deny) |
| `Elicitation` | `tool_use_id`, `server_name`, `elicitation_request` | MCP tool asking the human a question mid-call |
| `ElicitationResult` | `tool_use_id`, `server_name`, `user_response` | human answered the elicitation |
| `Notification` | `notification_type`, `message` | `permission_prompt` / `agent_needs_input` / `idle_prompt` subtypes signal attention |
| `Stop` | `last_assistant_message`, `agent_id` | turn ended (top-level: NeedsYou; subagent: Idle) |
| `StopFailure` | `error_type` | turn ended via API error |
| `SubagentStart` / `SubagentStop` | `agent_id`, `agent_prompt` / `last_assistant_message`, `stop_reason` | child session born / gone (parent's `Task`/`Agent` tool call spans the child's life) |
| `SessionEnd` | `reason` | session gone (tombstone) |

Notes that constrain a design:
- `PreToolUse` for a given `tool_use_id` fires *before* its permission check — never "the next
  event" that clears a `PermissionRequest`. The adapter already handles this with a **generic
  rule**: any event carrying the same `tool_use_id` clears that pending state (`claude/state.rs`
  `clear_pending_tool_use`).
- Tool events carry `agent_id` when they happen inside a subagent; permission/elicitation events do
  not carry `agent_id` today (an asymmetry the code comments in `claude/state.rs` call out).
- Parallel tool calls exist in Claude Code; `PostToolBatch` fires after a batch resolves but is
  excluded from the allowlist on rate grounds (R13).
- No mid-call hook event exists. A >`W` silent call is indistinguishable from hung (R17: no
  completeness guarantee).
- Async hooks exist in Claude Code (the repo's own sessions can exercise them; see claude.md R17
  REVIEW) — relevant if the machine must handle async-hook timing.

### 6.2 opencode — SSE + REST (verified live, catalog 2026-09-01 + SPEC.md)

| opencode event | Carries | Role for a session state machine | Consumed by adapter today? |
|---|---|---|---|
| `session.execution.started` | `sessionID` | turn begins | yes (`handle_sse_event`) |
| `session.tool.input.started` | `id`, `name` (only event with the tool name) | tool call opens with name | yes |
| `session.tool.called` | `id`, `input` (no name) | tool call args available; join name by `id` | yes |
| `session.tool.input.ended` | `id`, `text` (raw JSON args) | (alternative args source) | **no** |
| `session.tool.success` | `id`, `content`, `metadata` | **tool call completed** | **no** |
| `session.tool.progress` | `id`, `metadata` | mid-flight heartbeat for long calls (shell, subagent) | **no** |
| `session.step.started/ended` | `sessionID`, `finish` ("stop"/"tool-calls")… | per-step outcome; closest thing to a per-tool failure signal | **no** |
| `session.execution.succeeded/failed/interrupted` | `sessionID` (+ error) | **turn terminal** — "went idle" | only as a refresh trigger; not modeled into attention |
| `session.text.started/delta/ended` | `sessionID`, `text` | final assistant text streaming | no |
| REST `GET /api/session/{id}` | `outcome`, `time.{created,updated,idle}` | source for `is_running` + `last_updated` | yes (sweep/refresh) |

Key facts:
- **No per-tool failure SSE event documented** — a failing tool surfaces at turn level
  (`execution.failed`) or via step finish. A design must decide how "tool failed" is represented.
- `is_running(info)` rule (SPEC.md §1; `opencode/reconcile.rs`): `outcome.is_none() ||
  idle < updated`. Turn-level, not tool-level.
- `question` tool: while unanswered, `outcome`/`idle` keep reporting the turn running (R4.1) — the
  adapter must classify it `NeedsYou{Question}` by tool name regardless of wire timing, and clearing
  today is "any subsequent tool call" (`session_state.rs`), not the question call's own completion.
- Wire `time.updated` and SSE events can be delayed/dropped; the 60s reconcile sweep is the
  correctness backstop.

### 6.3 Where the two harnesses already agree (candidate common core)

- Both classify a human-answer tool by **tool name** into `NeedsYou{Question}`: Claude
  `HUMAN_ANSWER_TOOL_NAMES = ["AskUserQuestion"]`; opencode `tool_name == "question"`.
- Both correlate tool calls by an **id** (`tool_use_id` vs SSE call `id`).
- Both captured question tools clear on a successful terminal carrying the same tool ID. Other
  clearing behavior remains source-specific or unsupported until evidenced.
- Both rotate a `current_action` line into a bounded `recent_actions` ring on each tool start and
  hold the latest line (`claude/state.rs` `RECENT_ACTIONS_CAP`=5; `opencode/session_state.rs`
  `RECENT_ACTIONS_CAP`=20 — a gratuitous difference).
- Both project `Running` from a turn-start basis and `NeedsYou` from a turn-end basis; both leave
  "no facts" as `Idle`.
- Divergence: Claude derives everything from **events** (full tool lifecycle available); opencode
  derives attention from **wire timing** + sparse SSE and only learns tool starts, never tool ends.

---

## 7. Current implementation seams (read these before designing)

### 7.1 Claude adapter (`crates/dashboard/src/claude/`)

- `hook.rs` — ingress boundary: 15-event `ClaudeEvent` enum, allowlist, bounds, envelope. The wire
  form arrives already typed/validated.
- `wire.rs` — decodes the versioned envelope (validates before `state` ever runs).
- `state.rs` — **the existing Claude session state machine.** `ClaudeTrackedSession` holds
  `turn_started`, `turn_ended: Option<(Timestamp, NeedsKind)>`, `idle_since`, `current_action`,
  `recent_actions`, `last_user_prompt`, `final_assistant_text`, `parent_id`,
  `pending_tool_use_id`. `ClaudeState::process(envelope)` maps every event kind to mutations; key
  pieces: `start_running`, `project_attention` (the Idle/Running/NeedsYou projection),
  `clear_pending_tool_use` (generic same-`tool_use_id` clear), `HUMAN_ANSWER_TOOL_NAMES`,
  `snapshot_event` (builds one full `SessionSnapshot` per event). Subagent sessions are separate
  map entries keyed `{top}:{agent_id}` with `parent_id`.
- `mod.rs` — `ClaudeAdapter` async loop (receives envelopes → `process` → sink).
- `action_line.rs` — renders `"verb: object"` from `tool_name` + `tool_input` JSON; separate
  `render_permission_text`.

### 7.2 opencode adapter (`crates/dashboard/src/opencode/`)

- `mod.rs` — `run_reconcile_sweep` (60s), `run_sse_loop`, `handle_sse_event` (the **only** place
  SSE frames become bookkeeping; consumed kinds listed in §6.2), `refresh_session`.
- `session_state.rs` — `TrackedSession`: `call_tracker`, `current_action`, `files_touched`,
  `recent_actions`, `turn_started`, `awaiting_question_since` (the question-tool wait marker).
- `action_line.rs` — `ToolCallTracker` (id→name join), `render_action_line`.
- `reconcile.rs` — `is_running`, `build_snapshot` (attention projection: question → `NeedsYou`,
  wire-running → `Running`, else `NeedsYou` Nudge/Question by text heuristic), `sweep`,
  `upsert_snapshot`.

### 7.3 Core display seam

- `shell/reclassify.rs` — `reclassify()` (window demotion; freshest-child widening; running-child
  promotion). The only consumer of `last_updated` + attention for presence. Keyed on snapshots only.
- `shell/live.rs` / `shell/app.rs` — apply events, render per frame.

### 7.4 Structural precedent for a shared pure module

- `crate::text` — shared pure helpers (`looks_like_question`, `basename`, `collapse_newlines`,
  truncation) called by *both* adapters' action-line modules. This is the repo's established answer
  to "shared logic that must stay harness-agnostic."

---

## 8. Original design questions and their disposition

Questions 1–9 below are retained as historical input. The proposed design resolves them with:
adapter-local mappers, a closed canonical event union, opaque session keys, one ID-keyed machine per
session, one active wait, ID-specific tool terminals, a typed publication decision, and a fixed
30-second state-derived heartbeat. OpenCode ordering remains entirely adapter-private. Only the
explicit evidence gaps in the design and capture report remain unresolved.

1. **Abstraction boundary.** Given R1.3/R1.4 (machine lives adapter-side; no core event bus), what
   is the right artifact: a shared pure `crate` module parameterized by a normalized, harness-free
   *event* type plus a small per-harness mapping/adapter (à la `text.rs`), or something else? What
   exactly crosses that boundary — the normalized event vocabulary, the tool classifier, the
   update-emission policy?

2. **Normalized event vocabulary.** What is the minimal closed set of generic events both harnesses
   map onto losslessly (e.g. `turn_started`, `tool_started(id, class)`, `tool_succeeded(id)`,
   `tool_failed(id)`, `awaiting_human(id, kind)`, `awaiting_human_resolved(id)`, `turn_ended(..)`,
   `session_gone`)? What *isn't* needed? Does the vocabulary need `id` at all, or is latest-wins
   enough given tool calls are effectively sequential per session? (Parallel calls and a parent's
   delegation tool spanning a subagent's life argue for at least an id-keyed open-set.)

3. **State.** What per-session state must the machine own to answer the UI's questions (badge,
   current action, recents, files, liveness) — and what belongs *outside* it (wire title, message
   fetch)? Does it track top-level and subagent sessions uniformly, or does parent/child (reclassify
   R6 promotion) stay core-side? How does `NeedsKind::{Nudge,Question,Permission}` compose in?

4. **Liveness/updates under R3.4.** How does "provably working ⇒ fresh updates, waiting ⇒ none"
   become a concrete policy per harness? Claude has **no mid-call event** (is a bounded, watchdog'd
   keepalive the only option, and what bounds/backoff make it cost-sane given R16?); opencode has
   `session.tool.progress`/`tool.success` (consume as refresh triggers). How is a **dropped
   completion** handled so a session is neither pinned `Running` forever nor falsely `Idle` mid-call?

5. **Human-answer classification.** Closed list (`HUMAN_ANSWER_TOOL_NAMES`) vs injectable
   classifier vs a table? Where do permission/elicitation fit (they are *also* "waiting on the
   human", with their own `NeedsKind`)? Is "tool that runs while the human watches" (e.g. a long
   Bash the human can interrupt) different from "tool that blocks on the human" — and does the
   machine need that third distinction?

6. **Composition / DRY.** How do the currently-duplicated fragments (id-keyed correlation,
   current-action rotation, human-answer classification, attention projection, subagent routing)
   collapse into one machine with harness-specific *mapping* injected, without forcing either
   harness to carry the other's semantics? Should the existing `action_line` rendering and the
   `recent_actions` ring (5 vs 20 cap) unify?

7. **Clearing/ordering guarantees.** Claude's documented invariant: a tool's own `PreToolUse` fires
   before its permission check, so clears must be generic (any same-id event), not "the next
   event". opencode's question-tool clear is "any subsequent tool call". What is the *single* clear
   rule the shared machine implements, and what per-harness facts (async hooks, dropped events,
   no-completeness R17) does each adapter bring to it?

8. **Update-emission as a first-class output.** Should the machine return, alongside state, an
   explicit *emit-now / stay-silent* decision (so snapshots are re-sent only when something
   changed or when a keepalive is due), keeping R1.4's whole-snapshot discipline intact? How does
   that compose with the 60s sweep and SSE fast-path already in the opencode adapter?

9. **Testing.** What are the must-have fixture tests for a generic machine (state table over
   normalized events; per-harness mapping tables; dropped-event/watchdog cases; R3.4 demotion
   interaction), given the repo's "every guarantee gets a test" rule?

### What a proposed design will be judged against

- Single source of truth for attention/content/liveness across ≥2 harnesses.
- No harness branch inside the shared machine except injectable mapping/classification points.
- R3.4 honored literally: no badge exemption from `W`; eligible open lifecycle state produces
  bounded complete-snapshot heartbeats, while uncorrelated waits do not.
- Missing terminals may keep eligible state fresh indefinitely; dismissal remains usable and is not
  undone by heartbeat or an unchanged observation.
- Duplication eliminated (the §7 seams collapse), not relocated.
- Pure, deterministic, fixture-testable transition core; small, well-named abstraction surface.
- Cost-aware: bounded update/keepalive/refresh policy consistent with R16 and the 60s sweep.

---

## 9. Related history (what already happened, don't relitigate)

- `tasks/2026-09-07-dashboard-permission-attention.requirements.md` and
  `tasks/2026-09-07-dashboard-permission-attention.handoff.md` — `NeedsKind` split
  (`Nudge/Question/Permission`), AskUserQuestion handling, notification-driven permissions. The
  handoff's known-limitation wording ("permission badge persists …") is what R3.4 + today's wording
  fixes qualify.
- `tasks/2026-09-05-claude-dashboard-fable-review-findings.md` and
  `tasks/2026-09-08-agentgrid-fable-review.md` — reviews of the Claude adapter/dashboard; findings on
  staleness being the only eviction mechanism (finding 5), 20Hz rerender, dropped-message handling.
- `tasks/2026-09-05-claude-dashboard-activity-capture.spec-delta.md` — the 15-event allowlist
  widening evidence.
- R3.4 and the "adapter-internal ≠ screen presence" clarifications were added **2026-09-08** in
  `docs/specs/dashboard/overview.md`, `client.md` (R4.1), `claude.md` (R14 retention paragraph),
  `crates/dashboard/src/claude/state.rs` (module doc), `crates/dashboard/src/claude/DESIGN.md`
  (Assumptions) — the invariant is settled, not open for redesign.

---

## 10. Reference index

| What | Where |
|---|---|
| Attention/snapshot model, `last_updated` | `crates/dashboard/src/snapshot.rs` |
| Adapter boundary (`HarnessAdapter`, `SessionEvent`) | `crates/dashboard/src/adapter.rs`; `docs/specs/dashboard/client.md` R1.3–R1.8 |
| Rejected core-side event bus rationale | `docs/specs/dashboard/client.md` R1.4 |
| Window rule + R3.4 invariant | `docs/specs/dashboard/overview.md` R3–R3.4; `crates/dashboard/src/shell/reclassify.rs` |
| Claude hooks spec (allowlist R13/R14, ingress R15–R16, no-completeness R17) | `docs/specs/dashboard/claude.md` |
| Claude ingress / events | `crates/dashboard/src/claude/hook.rs`, `wire.rs`, `command.rs` |
| Claude session state machine | `crates/dashboard/src/claude/state.rs` (+ its `DESIGN.md`) |
| Claude action-line rendering | `crates/dashboard/src/claude/action_line.rs` |
| opencode adapter loop / SSE consumption | `crates/dashboard/src/opencode/mod.rs` (`handle_sse_event`) |
| opencode tracked state | `crates/dashboard/src/opencode/session_state.rs` |
| opencode tool-call correlation | `crates/dashboard/src/opencode/action_line.rs` |
| opencode snapshot projection / `is_running` | `crates/dashboard/src/opencode/reconcile.rs` |
| opencode wire shapes | `crates/opencode-client/src/opencode.rs`, `sse.rs` |
| opencode SSE event catalog (live captures) | `docs/internal/opencode-sse-event-catalog-2026-09-01.md` |
| opencode session lifecycle / terminal events | `SPEC.md` §1 |
| Shared pure helpers precedent | `crates/dashboard/src/text.rs` (used by both adapters' action lines) |
| Core live state / render loop | `crates/dashboard/src/shell/live.rs`, `shell/app.rs`, `shell/reclassify.rs` |

---

## 11. Appendix — observing token/context/cost usage (transcript findings)

This section documents what a session JSONL transcript actually carries, verified against one real
file. It is raw data for whoever designs a token/context/cost-observation feature — not a design
recommendation.

### 11.1 Source inventory

Claude Code writes session transcripts as one-JSON-object-per-line files at:

```
~/.claude/projects/<project-path-slug>/<session-id>.jsonl
```

The file examined: `~/.claude/projects/-Users-ajeesh-projects-madaboutcode-opencode-mcp/467d7336-7b9a-4584-8f00-79d9f87ad4d1.jsonl`
(3.3 MB, 1,750 lines, Claude Code v2.1.260, 2026-09-08). **Private user data** — any feature using
transcripts must treat them as sensitive.

Line types observed and their counts:

| `type` | Count | Purpose |
|---|---|---|
| `attachment` | 658 | File/tool attachment metadata |
| `assistant` | 461 | Assistant message + per-request usage |
| `user` | 224 | User messages + tool results |
| `mode` | 70 | Mode changes |
| `permission-mode` | 70 | Permission mode changes |
| `atis-latch` | 70 | ATIS latch state |
| `last-prompt` | 70 | Last prompt tracking |
| `ai-title` | 69 | AI-generated session title |
| `queue-operation` | 18 | Queue operations |
| `system` | 15 | System/hook summaries |
| `file-history-delta` | 15 | File change deltas |
| `file-history-snapshot` | 8 | File state snapshots |
| `cost-state` | 2 | Cumulative session cost snapshots |

### 11.2 Per-request token data (`assistant` → `message.usage`)

Every `assistant` line (461/461, zero missing) carries a `message.usage` object. These are
**per-request snapshots** — one API call's token accounting — not running totals.

| Field path | Presence | Meaning | Sample values (from this session) |
|---|---|---|---|
| `input_tokens` | All 461 | Non-cached new input tokens | Always `2` (nearly all input is cached) |
| `cache_read_input_tokens` | All 461 | Cached prompt tokens read | `0`, `32848`, `303574`, `428434` (grows over session) |
| `cache_creation_input_tokens` | All 461 (absent → 0) | Newly cached tokens this request | `0`, `337`, `2451`, `32848` |
| `output_tokens` | All 461 | Response output tokens | `71`–`7909` (varies per turn) |
| `output_tokens_details.thinking_tokens` | Present when > 0 | Thinking/reasoning tokens | `0`, `448`, `909`, `1961` |
| `cache_creation.ephemeral_1h_input_tokens` | Mirrors `cache_creation_input_tokens` | Same, 1h TTL bucket | (same values) |
| `cache_creation.ephemeral_5m_input_tokens` | Always `0` | 5m TTL bucket (unused here) | `0` |
| `service_tier` | All 461 | API tier | `"standard"` |
| `speed` | All 461 | Speed class | `"standard"` |
| `server_tool_use.web_search_requests` | All 461 | Server-side tool usage | `0` |
| `server_tool_use.web_fetch_requests` | All 461 | Server-side tool usage | `0` |
| `iterations` | All 461 | Iteration list | `[]` (empty) |
| `inference_geo` | All 461 | Inference region | `"not_available"` |

Additionally, assistant lines carry `message.model` (all `claude-opus-4-8` — the API-side model
string), `effort` (`"high"`), and `requestId`.

**Observation:** `input_tokens` is always `2` because Claude Code sends the entire conversation
as a prompt-cache-eligible payload. The *real* per-request input cost is captured in
`cache_read_input_tokens` (pre-existing cached context) + `cache_creation_input_tokens` (new cache
write). 218 unique usage signatures across 461 lines; many consecutive lines share identical values
(multiple assistant lines per turn, e.g. streaming blocks).

### 11.3 Cumulative session cost (`cost-state`)

Two `cost-state` lines appear (lines 1748 and 1750 — both are near end-of-file). Their top-level
fields:

| Field | Value | Unit |
|---|---|---|
| `totalCostUSD` | `60.86` | US dollars |
| `totalAPIDuration` | `5,869,920` | ms (~98 min) |
| `totalAPIDurationWithoutRetries` | `5,866,452` | ms |
| `totalToolDuration` | `1,167,492` | ms |
| `totalDuration` | `7,446,096` | ms |
| `totalLinesAdded` | `1,007` | lines |
| `totalLinesRemoved` | `165` | lines |
| `startTime` | `1788850554181` | epoch ms |
| `hasUnknownModelCost` | `false` | boolean |

The `modelUsage` sub-object is a per-model cumulative rollup:

| Model key | inputTokens | outputTokens | thinkingTokens | cacheReadInputTokens | cacheCreationInputTokens | costUSD |
|---|---|---|---|---|---|---|
| `claude-opus-4-8[1m]` | 5,475 | 286,359 | 180,660 | 56,495,914 | 1,342,616 | 45.44 |
| `claude-fable-5-1` | 518 | 41,041 | 9,814 | 1,966,335 | 459,607 | 8.29 |
| `claude-opus-5[1m]` | 118 | 74,070 | 7,534 | 4,264,817 | 490,249 | 7.05 |
| `claude-haiku-4-5-20251001` | 948 | 5,162 | 3,668 | 49,742 | 37,501 | 0.08 |

Sum of per-model `costUSD` ≈ `60.86`, matching `totalCostUSD` — confirmed cumulative.

**Unverified:** the cadence at which `cost-state` lines appear mid-session. This sample has only
two (both at end). A live capture is needed to confirm whether `cost-state` is emitted per-turn, on
session end, or periodically.

### 11.4 Reconstructing current context fill

The `cache_read_input_tokens` field on the last assistant turn represents the full cached prompt
size — i.e., how much conversation context was sent to the model. This value is **monotonically
non-decreasing** across all 461 turns in this session (zero decrements), confirming it tracks
cumulative conversation growth.

**Formula for "tokens in context" at any assistant turn:**

```
context_tokens = cache_read_input_tokens + cache_creation_input_tokens + input_tokens
```

**At the last assistant turn (line 1739):**

| Field | Value |
|---|---|
| `cache_read_input_tokens` | 428,434 |
| `cache_creation_input_tokens` | 2,451 |
| `input_tokens` | 2 |
| **Total in context** | **≈ 430,887** |

**Context window limit is NOT in the transcript.** No field provides it. To compute %-fill, the
limit must be hardcoded per model. The `[1m]` suffix on `claude-opus-4-8[1m]` in the cost-state
keys indicates the 1M-context variant (base `claude-opus-4-8` has 200K); at 430K tokens, this
session is well past the base limit, consistent with running on the 1M variant.

### 11.5 Subagents

- The `isSidechain` field is present on `assistant`, `user`, `attachment`, and `system` lines. In
  this session, **all values are `false`** — no subagent activity was observed.
- No `Agent` or `Task` tool_use blocks were found in assistant content. No subagent-specific
  fields exist on user or system lines.
- Three `user` lines carry `toolUseResult.model` with short model aliases (`"fable"`, `"haiku"`,
  `"claude-opus-4-8[1m]"`), but these are tool-routing model switches, not subagent spawns.
- **Expected behavior if subagents were present:** `isSidechain=true` on subagent turns; the same
  `message.usage` shape; potentially separate cost attribution in a `cost-state` rollup. This
  hypothesis is unconfirmed.

### 11.6 Subagent hooks (Claude)

Two dedicated events carry subagent lifecycle, both matching on agent type:

| Event | Fires | Carries (beyond the common input fields) | Decision control |
|---|---|---|---|
| `SubagentStart` | When a subagent is spawned | `agent_id`, `agent_type` | Cannot block creation; can inject context into the subagent |
| `SubagentStop` | When a subagent finishes | `agent_id`, `agent_type`, `agent_transcript_path` (the subagent's own transcript, in a nested `subagents/` folder), `last_assistant_message`, `stop_hook_active`, plus `background_tasks`/`session_crons` arrays (scoped to the parent session) | Can keep the subagent running (`decision: "block"` / `additionalContext`, same format as `Stop`) |

**Tool events inside a subagent.** The same configured hooks fire inside subagents: a
`PreToolUse`/`PostToolUse`/`PermissionRequest`/… from a subagent's turn carries the common
`agent_id` (unique subagent identifier — "present only when the hook fires inside a subagent call")
and `agent_type` fields. This is the discriminator agentgrid's Claude adapter already uses to route
tool events to per-subagent sessions (`claude/state.rs` `target_of`/`parent_of`; subagent keyed
`{top}:{agent_id}`, `parent_id = Some(top)`). These events are already allowlisted (R13/R14); note
the documented asymmetry that `PermissionRequest`/`Elicitation` do not carry `agent_id` today.

**`agent_transcript_path`** appears in hook payloads (as does the main `transcript_path`); the repo
discards both by design (R14 never-forward list) — the same boundary as §11.7.

**Usage observability for subagents via hooks is thin.** The only usage numbers any hook can carry
about a subagent are in `PostToolUse` on the `Agent` tool (foreground subagent completion):
`totalTokens`, `usage` (per-type: input/output/cache), `totalDurationMs`, `totalToolUseCount`,
`modelsUsed`, `resolvedModel` — explicitly the subagent's **final request only, not the whole run**;
background subagents carry none. `SubagentStop` carries `last_assistant_message` but **no
usage/cost fields**. Whole-run per-subagent token/cost rollups require Claude Code's OTEL
token-and-cost counters filtered to `query_source: "subagent"` — not hooks. Transcript-side,
subagent turns are identifiable (`isSidechain: true`, same `message.usage` shape; §11.5), with
per-subagent transcripts in nested `subagents/` folders — but reading those crosses the R14/R17
boundary like the main transcript.

**Conclusion:** subagent *activity/lifecycle* observability via hooks is complete and already
implemented in agentgrid (`SubagentStart`/`SubagentStop` + `agent_id` routing). Subagent *usage*
via hooks is effectively limited to the `Agent`-tool `PostToolUse` final-request numbers — and only
if the repo ever allowlists a selective parse of `tool_response`, which R14 currently treats as
opaque text. Per-subagent or whole-run costs are not obtainable from hooks at all.

### 11.7 Tradeoff: transcript-derived usage vs the repo's privacy boundary

The dashboard's Claude adapter **deliberately never reads transcripts**:

- `claude.md` R17 (evidence/no-inference): the adapter operates on hook events only, never file
  scans.
- `claude.md` R14: `transcript_path` / `agent_transcript_path` are present in every hook payload
  but are never followed — an explicit design choice.

Reading transcripts to extract token/context/cost data **crosses this boundary.** It is a new
capability that would require:

1. A **spec change** (new R-number in `claude.md` or `client.md`) authorizing transcript reads.
2. **Sensitive-data handling** — transcripts contain full conversation content (private user data).
3. A **read-only, append-only** access pattern (tail the file; never seek or modify).

This is a spec/design decision, not an implementation detail.

### 11.8 Comparison: sources for token/context/cost observation

| Source | What it gives | Latency / liveness | Boundary implications | Caveats |
|---|---|---|---|---|
| **(a) Claude hooks** | `SessionStart` on resume/fork: `context_tokens` + `estimated_cache_write_usd` (v2.1.251+). `PostToolUse` on `Agent` final request: `usage`/`totalTokens` (that sub-request only, not whole run). `PreModelSwitch`: `context_tokens`. | Real-time, event-driven. Per-hook-latency bound by R16. | Within the allowlisted hook contract (R13/R14). No boundary crossing. | Sparse: only fires on specific lifecycle points. `Agent` usage is final-request-only, not the whole subagent run. No cumulative cost. No per-turn context fill. |
| **(b) Session JSONL transcripts** | Rich: per-request `message.usage` (all token fields) on every `assistant` turn + cumulative `cost-state` (total USD, per-model rollup). Reconstructible context fill via `cache_read + cache_creation + input`. | File is flushed asynchronously; tailing gives near-real-time. Append cadence unverified. | **Crosses the no-transcript boundary** (R14, R17). Requires spec authorization. Transcripts are full conversation content (sensitive). | Cost-state cadence unknown mid-session. No per-request dollar cost in `message.usage`. No context window limit in the file. Sample is one session; subagent behavior unconfirmed. |
| **(c) Quota API** (`quota/providers/claude`) | Usage percent (token consumption relative to plan limits), already wired in this repo. | Periodic (reconcile-sweep cadence). | None — public API, already authorized. | No context fill. No per-request tokens. No per-model breakdown. Latency limited by poll cadence. |

### 11.9 Caveats

- **Cost-state cadence unverified.** This session had two `cost-state` lines (both at end). Whether
  they appear periodically, per-turn, or on session end needs a live capture to confirm.
- **Append/flush cadence unknown for live tailing.** The JSONL file may be buffered; reading it
  concurrently with an active session requires confirming the append pattern (atomic line writes?
  partial-line risk?).
- **Context window hardcode required.** No transcript field provides the model's context limit;
  %-fill computation needs a hardcoded lookup table per model identifier.
- **No per-request dollar cost.** `message.usage` has zero cost fields; only `cost-state`
  `modelUsage` provides dollar amounts, and only as cumulative totals.
- **Single-session sample.** This investigation covers one session with no subagent activity and
  a single primary model (`claude-opus-4-8`). Cross-model and subagent cost attribution patterns
  may differ.
- **Subagent usage via hooks is minimal.** Only the `Agent`-tool `PostToolUse` final-request
  numbers survive the hook path (§11.6); per-subagent or whole-run costs need OTEL counters or
  transcripts.
- **Transcript examined:** `~/.claude/projects/-Users-ajeesh-projects-madaboutcode-opencode-mcp/467d7336-7b9a-4584-8f00-79d9f87ad4d1.jsonl` — private user data.
