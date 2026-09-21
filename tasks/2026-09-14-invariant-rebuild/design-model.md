# Invariant rebuild — problem model

Provenance: `tmp/state-tracking-invariants-design.md` (proposed solution),
`crates/dashboard/src/session_state/machine.rs` (current implementation),
fact-checks 1–3 (2026-09-14 session).

## Problem

The dashboard tracks session lifecycle (idle/running/needs-attention) across
two harnesses with fundamentally different observability. When an event is
lost, reordered, or the harness process crashes, the in-memory model can
diverge from reality. The system must either prevent divergence or bound its
duration.

## Actors

| Actor | Can do |
|---|---|
| OpenCode server | Hold session state, stream SSE events, serve REST queries |
| Claude Code CLI | Run interactively, spawn hook processes on lifecycle events |
| Dashboard | Observe both via adapters, compute display state, render TUI |
| User | Read the dashboard, act on badges (e.g. answer a blocked prompt) |

## Entities and states

**Real session** (in harness): idle, executing a turn (tools running),
waiting for human input. Ground truth lives in the harness process.

**Dashboard model** (`SessionMachine`): a per-session reducer that receives
`CanonicalEvent`s and maintains `SessionState`. Currently a flat struct with
independent `turn: Turn` and `open_tools: HashMap<ToolId, OpenTool>` fields.
These fields can disagree — `turn = NoTurn` with non-empty `open_tools` is
representable but physically impossible.

**Transport**: OpenCode uses a persistent SSE stream (push) plus REST (pull).
Claude uses fire-and-forget hook processes (push only, no pull).

## The current failure mode

A missed `ToolFinished` event leaves an entry in `open_tools`. When
`TurnEnded` or a REST `ClosedNow` observation arrives, the current code sets
`turn = NoTurn` but does not clear `open_tools` (spec R4 line 464 forbade
it). The orphan tool makes the session heartbeat-eligible. The 30s heartbeat
loop continuously stamps `last_updated = now`, keeping the session displayed
as `Running` indefinitely (bounded to 45 min by Design A's lease).

## Transport asymmetry

| | OpenCode | Claude Code |
|---|---|---|
| Push channel | SSE stream (single, persistent, ordered within connection) | Hook processes (independent, concurrent, unordered) |
| Pull channel | REST (`list_sessions`, `list_messages`, per-session detail) | None |
| Crash detection | TCP close → SSE drops → adapter knows immediately | No transport to monitor; must probe OS process |
| Reconnect recovery | REST query rebuilds authoritative state | No recovery — state lost until next hook fires |

## Facts table

| # | Statement | Status | Method | Date |
|---|---|---|---|---|
| F1 | No harness payload carries a turn-scoped epoch | Verified | Fact-check #1: inspected `sse.rs` Event struct, `ClaudeHookRecord`, `mapper.rs` Fence logic | 2026-09-14 |
| F2 | OpenCode SSE carries `durable.seq` (event-scoped, not turn-scoped) | Verified | Fact-check #1: `sse.rs:28,89`, mapper watermark at `mapper.rs:860` | 2026-09-14 |
| F3 | Claude hooks carry no sequential field | Verified | Fact-check #1: `ClaudeHookRecord` in `hook.rs:442-447` | 2026-09-14 |
| F4 | `GET /api/session/active` exists in opencode2 route table | Verified | Fact-check #2: binary string table inspection | 2026-09-14 |
| F5 | No `get_active_sessions` method in `opencode-client` yet | Verified | Fact-check #2: inspected `opencode.rs` | 2026-09-14 |
| F6 | Response shape of `/api/session/active` unknown | Assumed | Design doc claims `{"data": {}}` when idle; no live verification | 2026-09-14 |
| F7 | Claude hook payload carries no PID field | Verified | Fact-check #3: inspected `ClaudeHookRecord` and CLI parsing | 2026-09-14 |
| F8 | `$PPID` in shell-form hook identifies `sh`, not Claude; `sh` dies with Claude | Verified | Fact-check #3: process-tree analysis | 2026-09-14 |
| F9 | PID recycling is rare but nonzero risk on macOS (99999 PID space) | Verified | Fact-check #3: OS knowledge | 2026-09-14 |
| F10 | `opencode2` clears all tool state on reconnect/replay (`s.tools.clear()`) | Verified | `tmp/opencode-vs-dashboard-resync-analysis.md` §2: binary inspection | 2026-09-10 |
| F11 | Current `apply_observed_turn(ClosedNow)` never touches `open_tools` | Verified | `machine.rs:813-829` direct inspection | 2026-09-14 |
| F12 | `NeedsAttention` coexists with `Running` — a session can have tools executing and a human wait active simultaneously | Verified | `machine.rs:1155-1181`: `attention()` checks `active_human_wait` first (→ NeedsYou), then Running, independently | 2026-09-14 |
| F13 | Tools can exist without an open turn in the current model (`Turn::NoTurn` + non-empty `open_tools`) | Verified | `machine.rs:312-316`: independent fields | 2026-09-14 |

## Open questions

None remaining — fact-checks 1–3 resolved the three advisor-flagged gaps.
Design questions below are candidates-stage decisions, not unknowns.
