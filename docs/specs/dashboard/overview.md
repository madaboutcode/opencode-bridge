# Agentgrid — Overview

## Purpose

What agentgrid is, its scope, and the conventions every sibling
spec in this tree builds on. Source: `tasks/2026-09-01-opencode-dashboard.requirements.md`.

## Contents

- [File map](#file-map) — which R-numbers live in which sibling file
- [Scope](#scope) — R1-R2
- [Data & active window](#data--active-window) — R3-R3.4
- [Real usage scale](#real-usage-scale) — R5.8
- [Non-goals (V1)](#non-goals-v1) — R10

Sibling spec files: [`client.md`](client.md), [`layout.md`](layout.md),
[`visuals.md`](visuals.md), [`interactions.md`](interactions.md),
[`claude.md`](claude.md) — see the File map table below for what each one
covers.

## File map

This spec tree covers agentgrid in six files. Start here; follow the
pointers below for detail this file doesn't carry.

| File | Covers |
|---|---|
| `overview.md` (this file) | R1, R1.1, R1.2, R1.3 (summary only), R2, R3-R3.4, R5.8, R10 |
| `client.md` | R1.3 (full contract), R1.4-R1.8, R4, R6.4-R6.6 |
| `layout.md` | R5-R5.11, R9-R9.2 |
| `visuals.md` | R6, R6.1-R6.3, R6.7, R6.8 |
| `interactions.md` | R7-R7.2, R8-R8.2 |
| `claude.md` | R11-R17 (the opt-in Claude-monitoring capability: hook ingress, privacy boundary, local socket, and the adapter's lifecycle mapping — listener wired into startup with T04; opt-in and experimental pending T05) |

## Scope

- **R1** — Agentgrid is its own program, `agentgrid`, separate from the
  existing `opencode-mcp` binary. The two share one library for talking to
  the opencode server (authentication, plus the session-list, session-message,
  and event-stream calls) so that logic isn't duplicated between them.

  Scenario: Given the repo is built, when you look at its output binaries,
  then both `agentgrid` and the existing MCP binary exist independently, and
  both link the same shared client library rather than each having its own
  copy of the server-talking code.

- **R1.1** — The shared client library carries no TUI code and no MCP code.
  Only agentgrid binary carries the TUI dependencies; only the MCP binary
  carries the MCP dependencies. This keeps each binary's dependency footprint
  to what it actually needs.

  Scenario: Given the shared client library's own dependency list, when you
  inspect it, then it contains neither a TUI toolkit nor an MCP toolkit —
  those appear only in agentgrid's and the MCP binary's own dependency
  lists, respectively.

- **R1.2** — Agentgrid talks to the opencode server directly, using the
  same local password file the server itself writes. It does not need the
  MCP process running to work. If session metadata happens to show the
  session was started via MCP, agentgrid shows a small "via MCP" tag as
  a bonus — but its absence changes nothing else about how a session is
  shown.

  Scenario: Given the MCP process is stopped, when you start agentgrid,
  then it still connects to the opencode server and shows live session data;
  no session shows a "via MCP" tag, since there's no MCP metadata to read.

- **R1.3 (summary)** — Agentgrid's core — everything that tracks session
  state or decides what to render — does not talk to the opencode server's
  wire format directly. It sits behind a boundary called the `HarnessAdapter`:
  each coding-agent tool agentgrid can watch ("harness") gets its own
  adapter, and only the adapter knows how that harness's wire protocol works.
  V1 ships the opencode adapter; a second, **opt-in** Claude hook adapter
  (`claude.md` R11-R17) is implemented on the same boundary with its Unix
  listener wired into agentgrid startup (T04); it remains opt-in and
  experimental pending T05's authenticated evidence. The core is
  written so any harness can be added without changing how the core works.
  The full contract for this boundary — what an adapter must
  produce, how sessions and projects are identified, how staleness is
  handled — lives in `client.md` (R1.3 full, R1.4-R1.8). This file only
  establishes that the boundary exists.

  Scenario: Given a session snapshot arriving from the opencode adapter, when
  agentgrid's core processes it, then the core reads only the shared
  snapshot shape (title, status, current action, etc.) and never touches an
  opencode-specific field (like a raw SSE event or tool name) directly — see
  `client.md` for what that shared shape contains.

  [REVIEW: T04 wires the Unix listener into agentgrid startup; Claude
  monitoring is still opt-in (active only after the user configures hooks,
  `claude.md` R11-R12), and T05 retains the final stale-session policy
  (`client.md` R1.7) and the authenticated Claude lifecycle evidence
  (`claude.md` R17).]

- **R2** — Agentgrid follows standard terminal-app engineering practice:
  it takes over the full terminal screen while running and always restores
  the terminal (cursor, screen mode) on exit, even if it crashes; it reacts
  to terminal resize; and it responds to keyboard input within about 250ms
  without busy-waiting the CPU.

  Scenario: Given agentgrid is running full-screen, when the process
  exits normally, is killed, or panics, then the terminal is left in the
  same state it was before agentgrid started (cursor visible, normal
  screen buffer, normal input mode) — not stuck in raw/alternate-screen mode.

## Data & active window

- **R3** — A session counts as "active" from its latest evidenced freshness:
  source-authoritative activity time for a state observation, local receipt
  time for a real harness event, or firing time for an eligible synthetic
  heartbeat. Merely listing, reconciling, or enqueueing an old session is not
  activity and does not refresh it. A session is active if that freshness is
  within a configurable window, `W` — or while its adapter is still vouching
  for it in the terms R3.4 sets out, which keeps a session active however old
  its last real update is. Every surface that reports a session's current
  classification or counts applies this same freshness window.

  Scenario: Given a session's last update arrived 5 minutes ago and `W` is
  10 minutes, when agentgrid evaluates that session for the TUI and JSON
  output, then both classify it active.

- **R3.1** — `W` defaults to 15 minutes and can be changed from the keyboard
  while agentgrid is running (keys specified in `interactions.md` R8).
  Raised from an earlier 10-minute default (2026-09-04): at real usage scale
  (`layout.md` R5.1) a project's region weight now depends on which sessions
  are inside `W`, not on lifetime history, so a slightly wider default window
  better matches how long a session realistically sits in `needs-you` before
  the user gets back to it.

  Scenario: Given agentgrid has just started with no window change made,
  when you check the active window, then it reads 15 minutes; when you then
  press a window-control key, then the window changes accordingly.

- **R3.2** — A session outside window `W` is "idle," not gone — it still
  exists on the server. An idle session is never silently dropped from view
  if its project has at least one active session; it's shown as context
  instead (exact presentation is `layout.md`'s concern, R5.2/R5.6).

  Scenario: Given a project with one active session and one session last
  updated 25 minutes ago (`W` = 10 minutes), when agentgrid renders that
  project, then the idle session is still visible somewhere in that
  project's display, not hidden.

- **R3.3** — A top-level session with a subagent active inside `W` is never
  classified idle, even when the top-level session's own most recent update
  is far outside `W` — a recent update to any of its subagents counts as an
  update to it for R3's active/idle decision. This matters because an idle
  top-level session is excluded from active display entirely
  (`layout.md` R5.1/R5.2): without this rule, a session with real ongoing
  work happening inside it could be hidden from view along with that work.
  The top-level session's own displayed age and last-updated time are
  unaffected by this rule — they always reflect only its own activity,
  never a subagent's. The reverse does not hold: a subagent's own
  active/idle classification is judged only by its own last-received
  update, never by its parent's (subagents cannot themselves have
  subagents, R10, so this never needs to apply more than one level).

  Attention also rolls up from a child to its parent, and the
  rollup can only preserve or weaken a child's certainty — never strengthen
  it. A parent whose child is a currently-attested open turn is shown
  `running`. A parent whose child's current-turn observation is **uncertain
  or expired** — the explicit unknown state (`visuals.md` R6.10) while that
  child's evidence is inside `W` — is shown
  that visible `unknown` state, and is **never** promoted to `running`: a
  child the dashboard cannot establish as running must not make its parent
  claim to be. A child whose uncertainty has itself aged past `W` is ordinary
  `idle` and contributes nothing to its parent at all (2026-09-22, T21 — the
  delivery profile carries the approved amendment), so uncertainty can only
  reach a parent from a child that is still inside the window. The rollup can
  only replace a parent that would otherwise be ordinary `idle`; it never
  overwrites the parent's own current attention
  (its own `running`, its own `needs-you` verdict, or its own lease-derived
  `stale`). (`layout.md`'s trailing "Unknown observation tiles" section states
  the never-promotes half from the layout side.)

  Scenario: Given a parent session with one child whose only open-turn
  evidence is a REST observation whose own evidence is still inside `W` and
  which has not established the turn, when agentgrid renders the
  parent, then the parent shows the visible `unknown` state — never
  `running` — while a parent with a child still attesting an open turn is
  shown `running`; given the same uncertain child once its evidence has aged
  past `W`, then the child is ordinary `idle` and the parent is neither
  promoted nor shown as unknown.

  Scenario: Given a top-level session last updated 88 minutes ago (`W` = 15
  minutes) with one subagent last updated 3 minutes ago, when agentgrid
  evaluates that top-level session, then it is classified active — not
  idle — because its subagent's update counts as an update to it; the
  top-level session's own displayed age still reads 88 minutes, not 3.

- **R3.4** — `W` is the screen-presence and current-classification authority
  for any session its adapter is no longer vouching for. A session's
  attention — `Running`, `NeedsYou` of any kind, or `Idle` — is a badge the
  adapter proposes, never a claim on screen presence or current counts: a
  session renders as a tile and is reported as current only while a snapshot
  update for it (or, R3.3, for one of its subagents) is younger than `W`,
  except for the one fact below. That exception is the adapter's own current
  liveness judgement over an open turn or open tool call — a live claim about
  the present outranks a rule about the past — and it applies only while the
  claim is **currently attested**. Such a session stays `Running`/`NeedsYou`
  and stays visible past `W` with no new activity of any kind, while its
  displayed age keeps advancing truthfully — visibility never depends on that
  age. Nothing else an adapter reports exempts a session from `W`, and
  everything else ages through it exactly as before, including a `NeedsYou`
  that is only a finished turn's terminal verdict (nothing is open behind it)
  and a lease-governed session whose lease has stopped vouching. JSON
  classification, visibility, and aggregate counts use the same post-window
  result as the TUI.

  How long that exception lasts depends on what attests it, and the difference
  is visible to you:
  - A turn attested by a **real event** on a channel that reports every
    completion is a standing claim: it stays current until its terminal
    arrives, even if that terminal is lost, and only a transport break (which
    triggers an authoritative re-check) or the terminal itself ends it.
  - A turn a source **observation** merely reported open is that reading and
    nothing more. It is current while the reading's own evidence is inside
    `W`; past `W` with nothing newer attesting it, the reading is retired —
    and, from 2026-09-22 (T21), a session with nothing attesting its turn is
    **`idle`**: hidden from the active display and counted idle, exactly like
    any other session that has aged out, never rendered as `unknown` and never
    left looking current. The delivery profile carries that approved amendment,
    its accepted false-negative risk (an unattested session that is genuinely
    active past `W` is demoted and hidden) and its reversal trigger.
  - A reading that could not establish the turn's state at all is **never**
    read as an open turn. "Cannot establish" is its own outcome, at any age,
    however recently it was taken — what changes with age is only what the
    session is reported *as*: the explicit `unknown` state (`visuals.md`
    R6.10) inside `W`, ordinary `idle` at and outside it.

  Scenario: Given a session whose adapter still vouches for an open turn or
  tool call — including one showing `NeedsYou` because a question or
  permission prompt is waiting on you — when more than `W` passes with no new
  activity, then it is still classified `running`/`needs-you` and still
  visible in the TUI and the JSON output, its recorded activity time is still
  its last real activity, and its displayed age keeps counting; given instead
  a session whose adapter has stopped vouching for it and whose last update is
  older than `W`, then it is `idle` and out of view as before; given a session
  whose only evidence that a turn is open is a source reading at or beyond
  `W`, then it is `idle` and out of view until newer evidence attests it
  again.

  A REST observation that reports a turn open is itself an adapter
  observation of an open turn, so it vouches like any other; what it cannot do
  is fabricate freshness — it preserves the source's own update time until a
  real turn/tool event arrives, so an old incomplete record never becomes
  perpetually *fresh* on startup.

  For a session whose adapter keeps that vouching alive by periodic updates,
  agentgrid republishes a complete synthetic snapshot every 30 seconds, at
  most once per eligible session per interval. The event that first makes the
  session eligible publishes normally; the first synthetic update is due 30
  seconds after that actual publication. Delayed scheduling produces no
  catch-up burst. These updates are a bounded, state-derived lease, not a
  claim that the harness emitted new activity or proof that execution
  continues. They refresh the snapshot timestamp that `W` evaluates; they are
  one way an adapter keeps vouching, never a bypass of `W`.

  A question or permission wait correlated to an open human-blocking tool is
  still an open tool, so it stays vouched-for and visible past `W` while it
  waits (and, where the adapter uses them, receives those synthetic updates).
  An uncorrelated notification or permission wait creates no such eligibility
  by itself and therefore ages through `W` when no turn/tool is open. When the
  final open turn/tool receives its own terminal, vouching stops and the
  session ages through `W` like any other quiet session; where no terminal is
  ever delivered and the adapter keeps vouching, the session may remain
  visible indefinitely. User dismissal remains available and is not undone by
  synthetic updates (`interactions.md` R7.2).

  Scenario: Given a session has one open tool, when 30 seconds pass after its
  last publication, then agentgrid publishes at most one complete synthetic
  snapshot and `W` is measured from that publication; given the tool then
  receives its matching terminal and no turn remains open, when another 30
  seconds pass, then no synthetic snapshot is published and the session
  eventually demotes under `W` like any other quiet session.

## Real usage scale

- **R5.8** — Real usage is small: typically 2 sessions per project, up to 4
  projects at a time (around 8 sessions total). This is the scale every
  layout and interaction tradeoff in this spec tree is actually designed
  for — not the 10-50+ session case some earlier exploratory designs assumed.
  Agentgrid must not break badly at larger scale, but larger scale is a
  secondary check, not the design target. Full layout consequences are in
  `layout.md` (R5.1, R5.6).

  Scenario: Given 4 projects open with 2 sessions each (8 sessions total),
  when agentgrid lays out the screen, then this is the scale its design
  is validated against — not a stress case treated as secondary.

## Non-goals (V1)

- **R10** — The following are out of scope for V1: cost/token analytics, git
  diff or history views, pagination beyond the live window, subagent nesting
  more than one level deep, animated (as opposed to instant) layout reflow,
  and any interaction that requires a mouse. Sizing tiles by status (e.g.
  making a stalled session's tile bigger than a running one) is a V2 idea,
  not built now.

  Scenario: Given agentgrid running in V1, when you look for token/cost
  totals, a diff view, or any control that only works with a mouse, then
  none of these exist — every agentgrid action is reachable from the
  keyboard alone (see `interactions.md`).
