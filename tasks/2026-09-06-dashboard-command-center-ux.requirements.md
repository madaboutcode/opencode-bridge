# Dashboard command-center UX — Requirements

Source: grill-me session, 2026-09-06 (triggered by live Claude hook proof
surfacing a real ❓ "question" tile whose signal the user questioned)
Status: PARTIAL — requirements captured; all visual/implementation design
(exact colors, glyphs, codepoints, animations, layout) is explicitly
deferred to a later design/spike pass, per direct instruction

## Cross-harness constraint

- R0: Every requirement below must be expressible on the shared,
  harness-agnostic core model (`SessionSnapshot`/`SessionEvent`/
  `AttentionState`, `crates/dashboard/src/snapshot.rs`/`adapter.rs`) — not
  hardcoded to Claude's specific wire events or fields. This has to work for
  OpenCode today and any harness added later without rework. Where a
  requirement below is stated using Claude's own event names, that names
  Claude's current mapping onto the shared model, not the requirement
  itself — the shared model is what the requirement is actually about.

## Attention state model (the tile's own badge)

- R1: A session's attention badge has, at minimum, these distinct states:
  Running, Blocked, NeedsYou, Idle.
- R2: Blocked means the session has an open, real, structural block on the
  user — a fact the harness's own adapter maps onto the shared model, not a
  Claude-only idea. Claude's current mapping: an unanswered
  `PermissionRequest`, an open `Elicitation`, or an attention-type
  `Notification` (`permission_prompt`/`agent_needs_input`/`idle_prompt` per
  `claude.md` R13). Blocked persists until the corresponding clearing event
  arrives (the existing wire-level clearing rule in `claude.md` R14) — it
  never times out or fades on its own.
- R3: NeedsYou means an ordinary `Stop` with no open structural block (a
  turn finished normally). Unlike Blocked, NeedsYou is allowed to decay to
  Idle over time (see R5).
- R4: The signal that drives Blocked vs. NeedsYou must be a fact the harness
  reports directly (an event type), not a guess from the assistant's own
  prose. For Claude, that fact is already available in the hook events (see
  R2). The current `looks_like_question` text heuristic — shared today by
  both the OpenCode and Claude adapters — must not be what decides this
  distinction where a real signal exists. Whether OpenCode's own wire
  protocol has an equivalent real signal, or has to keep relying on the text
  heuristic, is open (see Open Questions) — this requirement does not assume
  every harness can achieve it with full fidelity.
- R5: Idle means "nothing here needs you right now" — either the session
  just started with no prompt submitted yet, or a NeedsYou session has sat
  long enough to no longer be worth flagging. Both cases render identically;
  there is no separate visual state for "fresh" vs. "decayed."
- R6: A top-level session with an actively running subagent underneath it
  must show Running on its own badge — never NeedsYou, Blocked, or Idle —
  regardless of what its own last event was. This is a different mechanism
  from R3.3 (`overview.md`), which only controls whether a session stays in
  the visible/active area — R6 is about the badge itself, which R3.3 does
  not currently touch.
- R7: Failures (`StopFailure`, `PostToolUseFailure`) are not a distinct
  urgency tier in this version — they render the same as an ordinary
  NeedsYou/decays-to-idle case. Reason given: agents usually self-recover;
  not worth dedicated visual weight yet. Revisit if that stops being true.

## Visibility window (main area vs. footer)

- R8: The existing time-window rule (`overview.md` R3) applies uniformly to
  every state, including Blocked — there is no exemption for "still
  genuinely blocked." A session outside the window fades to the footer
  regardless of urgency; widening the window brings it back into view. The
  only existing exemption is R3.3 (an active subagent keeps the parent
  visible).

## Color and identity separation

- R9: Colors meaning "who" (subagent identity, project identity) must never
  overlap with colors meaning "urgency" (Running/Blocked/NeedsYou/Idle).
  **Correction, checked against the code after first writing this
  version:** there is no separate subagent-identity color system today to
  be colliding with the state colors. A subagent's line renders in
  `palette::tile_text(sub.state)` — literally the same function and colors
  a top-level tile's own state uses, by explicit design
  (`crates/dashboard/src/mosaic/ladder.rs:266-268`). So whatever read as
  "confusing red/yellow" wasn't two systems stepping on each other; it may
  be that a subagent showing an urgency color at all reads like a top-level
  alarm when it shouldn't, or something not yet identified. This
  requirement (identity and urgency colors must never overlap) still
  stands as a stated goal, but "confirmed current bug" was wrong — needs
  your clarification (see Open Questions) before a design can act on it.
- R10: Colors and icons overall should follow a "command-center/monitoring"
  aesthetic — used intentionally to draw the eye to what matters, not as
  decoration. Exact palette is out of scope here; this is the governing
  direction for whoever designs it.

## Harness identification

- R11: The harness tag is identification, not an urgency signal — its job is
  letting the user find the right tool/session to switch to and act on.
  Stated for Claude vs. OpenCode today, but must scale to any number of
  harnesses, not a hardcoded two-way choice. Because of that job, it must be
  prominently visible (icon + label), not a quiet/dim structural marker.
  This reverses
  `tasks/2026-09-05-dashboard-harness-tag.plan.md`'s existing pre-decision
  (always `palette::TEXT_DIM`, "same treatment as `connector_glyph()`") —
  that plan's color choice needs revisiting before it ships.

## Header summary

- R12: The header keeps one combined "needs attention" count — not split by
  tier (Blocked vs. NeedsYou). Further header/layout display decisions are
  explicitly deferred ("the design is something we will need to relook at").

## Subagent display (soft — a UX improvement goal, not a hard spec)

- R13: Subagent tiles should be identified using the harness's own agent
  name/description, not an auto-generated random nickname, wherever a
  harness has one to offer. Confirmed current behavior: subagent tiles use
  the same random-nickname system as top-level sessions
  (`nickname_or_fallback`, `crates/dashboard/src/mosaic/view.rs:254`) — the
  harness-provided `agent_type` is never used for display today. This needs
  a field on the shared model any adapter can populate (per R0) — Claude's
  own source for it would be `agent_type`, but the requirement is not
  Claude-specific. Explicitly not a hard requirement; to be spiked later.

## Session identification

- R14: Show which LLM model is powering a session, where available. Claude's
  `SessionStart` event already carries a `model` field on the wire
  (`claude.md` R14); whether it's rendered anywhere in the UI today is
  unconfirmed. Per R0, this needs a shared-model field any adapter can
  populate — whether OpenCode has an equivalent "which model" concept to
  feed it is open (see Open Questions).

## Tool-call / current-action display

- R15: The current tool-call text (e.g. "reading ...") is too long. Want a
  materially shorter representation — icon-based or a few characters — for
  what a session is currently doing. Exact form deferred to a design spike.

## Running-state animation

- R16: Running should have some kind of animated/moving indicator, not just
  a static glyph or color, so movement itself signals "this is actively
  happening." A braille-character spinner was floated as one candidate, not
  a locked decision.

## Open Questions

- [OPEN] Does Claude Code's `SubagentStart` hook payload carry a short
  human-readable description separate from `agent_type`/`agent_id`? Needs a
  real captured payload to confirm before R13 can be designed — same
  category of gap as `claude.md` R13's existing `TeammateIdle` open item.
- [OPEN] Does the `Agent`-tool-based subagent mechanism used within a Claude
  Code session (as opposed to the `Task` tool) fire `SubagentStart`/
  `SubagentStop` hooks at all, and under which `session_id`? Unverified —
  a live-proof gap, not a design question. Directly affects whether R6 is
  even observable for this specific spawn mechanism.
- [OPEN] `tasks/2026-09-05-claude-subagent-visibility.plan.md`'s own header
  says it was unblocked and partly folded into the M2 work that already
  shipped. Its current real status (fully done vs. partially done) has not
  been confirmed. Confirm before treating it as open or building on top of
  it.
- [OPEN] Is R14 (show the model) about the top-level session only, or also
  each subagent (whose model may differ from the parent's)?
- [OPEN] Does OpenCode's own wire protocol expose any real structural
  "blocked" signal equivalent to Claude's `PermissionRequest`/`Elicitation`,
  or does OpenCode have to keep relying on the text heuristic for the
  Blocked/NeedsYou split (R4)? If OpenCode has no such signal, the shared
  model must still express both states without OpenCode ever showing a
  guessed Blocked state it can't actually back up.
- [OPEN] Does OpenCode have an equivalent "which model is this session
  using" concept to populate R14, or is that concept Claude-only today?
- [OPEN] What exactly did the user see that read as "subagents with colors
  as red and yellow, same used for question/running states, confusing"?
  The code shows subagents rendering in their own state's color by design
  (see R9's correction) — not a separate identity palette. Get a concrete
  example before designing a fix for R9.

## Data model (shared core)

- `crates/dashboard/src/snapshot.rs` — the harness-agnostic types every
  adapter produces: `Timestamp` (epoch-ms newtype), `HarnessKind` (an open
  string newtype, not an enum, so a third harness needs no core-type
  change), `SessionId` (harness + native id), `ProjectId` (canonical
  repo/dir path), `AttentionState` — currently exactly three variants,
  `Running { turn_started }`, `NeedsYou { question, turn_ended }`,
  `Idle { last_update }`. **`Blocked` (R1/R2 above) does not exist in the
  code yet** — it would be a fourth variant, or some other shape; that's a
  design choice for the spike, not decided here. `SessionSnapshot` is one
  session's whole current state: `attention`, `current_action`,
  `wire_title`, `final_assistant_text`, `last_user_prompt`,
  `files_touched`, `recent_actions`, `created_at`, `last_updated`,
  `parent_id`.
- `crates/dashboard/src/adapter.rs` — the `HarnessAdapter` trait and
  `SessionEvent` (`Snapshot(Box<SessionSnapshot>)` or `Gone(SessionId)`).
  Every adapter pushes whole-state upserts onto one shared channel; there
  is no incremental/partial update.

## Claude adapter internals (today's implementation, for reference)

- `crates/dashboard/src/claude/state.rs` — Claude's mapping from hook
  events onto the shared model. Per-session tracked facts
  (`ClaudeTrackedSession`, ~line 156): `turn_started`, `turn_ended` (with
  the question bool), `idle_since`, `pending_tool_use_id`, `parent_id`. The
  question flag is set at ~line 417 via
  `looks_like_question(last_assistant_message)` — the exact call site R4
  says must stop deciding Blocked vs. NeedsYou. This file's own module doc
  (~lines 21-92) documents subagent routing by `agent_id` presence, and
  states a subagent's own `Stop` maps to `Idle`, never `NeedsYou` (~line
  86) — relevant background for R6 and the R9 correction above.
- `crates/dashboard/src/claude/hook.rs` — the allowlisted event types
  (`ClaudeEvent`) and fields, R13's 15 events. This is where
  `PermissionRequest`/`Elicitation`/`Notification` exist as distinct,
  structural signals from a plain `Stop`.
- `crates/dashboard/src/text.rs` — `looks_like_question`, the text
  heuristic both the OpenCode and Claude adapters currently call.

## Core-side reclassification (existing time-window / footer logic)

- `crates/dashboard/src/shell/reclassify.rs` — implements `overview.md`
  R3/R3.3, already harness-agnostic: demotes a stale `Running`/`NeedsYou`
  session to `Idle` for display purposes based on
  `SessionSnapshot::last_updated`, using the newer of a session's own
  `last_updated` and its freshest subagent's `last_updated` for that
  active/idle *decision* (R3.3) — it does not touch `last_updated` itself,
  and (confirmed) it does not touch the tile's own `AttentionState` badge.
  R6 in this document is a separate mechanism that doesn't exist yet.

## Rendering, colors, and glyphs

- `crates/dashboard/src/mosaic/palette.rs` — every color and glyph lives
  here. Current state colors: `STATUS_RUNNING` (blue, `0x7aa2f7`),
  `STATUS_QUESTION` (pink/red, `0xf7768e`), `STATUS_NEEDS_YOU` (amber,
  `0xe0af68`), `STATUS_IDLE` (`0x565f89`, byte-identical to `TEXT_DIM` —
  the exact gap `dashboard-color-meaning.plan.md` independently found).
  `PROJECT_COLORS` is a separate 6-color cycle (purple/green/cyan/orange/
  blue/teal) used only for the project-tag badge in the tag row — not used
  for subagent identity today.
- `crates/dashboard/src/mosaic/ladder.rs` — `subagent_line` (~line 273)
  renders a subagent's line in `palette::tile_text(sub.state)`, by
  explicit design comment (~lines 266-268) the same color a top-level
  tile's own state uses.
- `crates/dashboard/src/mosaic/view.rs` — `nickname_or_fallback` (the
  random-nickname call for subagent labels, line 254); `state_urgency`
  (~line 265) already ranks subagent lines most-urgent-first when a tile
  has to show more than one.

## Related documents

- `tasks/2026-09-05-dashboard-harness-tag.plan.md` — R11 above reverses its
  color pre-decision.
- `tasks/2026-09-05-dashboard-color-meaning.plan.md` — the idle-color /
  dead-`LIVE`-color / Powerline-separator audit R5/R10 relate to;
  `STATUS_IDLE == TEXT_DIM` was already found there independently.
- `tasks/2026-09-05-claude-subagent-visibility.plan.md` — status uncertain,
  see Open Questions.
- `docs/specs/dashboard/claude.md` R13/R14 — the hook event allowlist and
  field table R2/R4 reference.
- `docs/specs/dashboard/overview.md` R3/R3.1/R3.2/R3.3 — the existing
  time-window/footer rule R8 builds on.
- `crates/dashboard/examples/claude_snapshot_tap.rs` — a debug tool built
  this session: taps the real hook-to-adapter pipeline and prints each
  `SessionEvent` as one JSON line, for watching real Claude events without
  touching the running dashboard's own socket (see its own doc comment for
  how to point it at a scratch socket).

## Background (how this investigation started)

M1 (behavior fixes) and M2 (structural rewrites: turn facts, serde wire)
for Claude hook monitoring shipped and were advisor-signed off earlier
today (`tasks/2026-09-05-claude-dashboard-fable-fixes/`). The first-ever
live end-to-end proof ran right after: `~/.claude/claude-dashboard-beta/
settings.json` was found wiring only 3 of the 15 R13 events (fixed to all
15), the stale release binary was rebuilt, and real hook events were
confirmed flowing through to a rendered tile. That live proof is what
surfaced the ❓ tile whose signal triggered this document — a real `Stop`
event whose text merely contained a question mark got the same visual
weight as a genuine blocking prompt.

An advisor agent (Opus, named `advisor`, spawned this session and still
addressable) reviewed the framing and argued for collapsing Question/
NeedsYou into one tier ordered by time-since-stop, on the reasoning that
an accurate question-detector still wouldn't change what the user does.
The user's own answers here — a handful of tiles on screen, wanting
purposeful/attention-grabbing color, confirming Blocked and NeedsYou as
genuinely "different" — landed on a different resolution: keep them as
separate tiers, driven by the actual event type, not by prose-guessing or
by a duration-ordering scheme. Recorded here so the next agent doesn't
have to re-derive why this document's direction differs from what the
advisor's argument alone would suggest.

## Next Step

→ design/spike pass (explicitly deferred by the user — "we will spike all
this later"). Hand this file to whichever agent runs that pass; it should
not re-litigate the requirements above, only resolve the Open Questions and
the deferred visual/implementation choices.
