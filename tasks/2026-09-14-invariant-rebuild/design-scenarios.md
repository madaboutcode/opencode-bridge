# Invariant rebuild — scenarios

Decision tree: `design-scenarios-tree.md` (exported from
`tmp/dtree/20260914-session-state-tracking-what-must-the-sys.tree.json`).
186 nodes, 4 unknowns resolved, 0 pruned.

The tables below are the support envelope derived from the tree. The tree
itself is the evidence; this file is the summary.

## 1. Normal operation

| # | Scenario | System must |
|---|---|---|
| S1 | Turn starts → tools run → tools finish → turn ends | Transition Idle→Running→Idle; display badges follow phase |
| S2 | Tool needs human input during a turn | Display NeedsYou while Running state and tools persist (both are true simultaneously) |
| S3 | Multiple concurrent tools within one turn | Track each by ID; close individually; turn closes only on TurnEnded |
| S4 | REST observation while session is running (OpenCode) | Preserve Running phase; update descriptor/content facts |
| S5 | REST observation confirms session idle (OpenCode) | Transition to Idle; all open tools become irrelevant |

## 2. Event loss

| # | Scenario | System must |
|---|---|---|
| S6 | `ToolFinished` lost — orphan tool remains | Turn-end or REST ClosedNow must clear the orphan; no indefinite Running |
| S7 | `TurnEnded` lost — orphan turn remains | Next TurnStarted replaces the turn; REST ClosedNow clears it; Claude PID-dead clears it |
| S8 | `ToolStarted` lost — `ToolFinished` for unknown ID | No-op (already handled: `machine.rs:938` returns unchanged) |
| S9 | `TurnStarted` lost — tools arrive with no turn context | Tools must still create Running activity (a tool is evidence of execution) |
| S10 | Both `ToolFinished` AND `TurnEnded` lost — session appears Running, real session is idle | Must recover within bounded time. OpenCode: next REST observation or reconnect handshake. Claude: PID liveness check |

## 3. Event reordering

| # | Scenario | System must |
|---|---|---|
| S11 | `ToolFinished` arrives before `ToolStarted` (same tool) | No-op for ToolFinished (unknown ID); ToolStarted creates a new tool normally |
| S12 | `TurnEnded` arrives before `ToolFinished` | Turn closes; if containment holds, orphan tool is dropped. If not, orphan persists (the original bug) |
| S13 | Stale `TurnStarted` from old turn arrives after new `TurnEnded` | Could re-open a Running phase for a session that is really idle. Without epoch: temporarily incorrect, self-corrects on next event. With epoch: rejected at ingress |
| S14 | Stale `ToolStarted` from old turn arrives during new turn | Creates a spurious tool in the current turn. Containment: drops at next turn-end. Epoch: rejects at ingress |
| S15 | Claude: `PreToolUse` hook arrives before `UserPromptSubmit` (concurrent processes) | Tool must create Running state even without a preceding TurnStarted |

## 4. Harness process crash

| # | Scenario | System must |
|---|---|---|
| S16 | OpenCode server killed → SSE drops | Adapter detects TCP close; reconnect + REST handshake resolves all sessions |
| S17 | Claude CLI killed (kill -9) → no Stop hook fires | Must detect within bounded time. PID check (kill(pid,0) == ESRCH) → emit SessionEnded |
| S18 | Claude CLI killed — PID recycled to unrelated process | PID check returns alive for wrong process. Backstop timeout (2–5 min) required |
| S19 | Dashboard restarts → all in-memory state lost | OpenCode: rebuilds from SSE + REST on reconnect. Claude: sessions lost until next hook fires — inherent to push-only |

## 5. Transport issues

| # | Scenario | System must |
|---|---|---|
| S20 | SSE connection drops silently (no TCP RST) | SSE keepalive timeout → reconnect → handshake. Bounded by keepalive interval |
| S21 | SSE reconnects → potential duplicate/stale events | Existing `durable.seq` watermark (F2) handles event-level dedup |
| S22 | Claude hook process hangs indefinitely | Session stays Running. PID check still shows Claude alive (correct). Session is genuinely waiting for the hook to complete — Running is honest |
| S23 | Multiple rapid reconnects (OpenCode flapping) | Each reconnect handshake queries authoritative state; no accumulated drift |

## 6. Timing and display

| # | Scenario | System must |
|---|---|---|
| S24 | Very long tool execution (hours) | Session remains Running as long as the harness process is alive. No false timeout |
| S25 | Session idle for a long time | Age off display after window W based on actual idle-since, not synthetic timestamp |
| S26 | Rapid tool start/finish cycles | Each tool tracked by ID; display follows the latest state |

## Support envelope

| Scenario | Disposition | Reason |
|---|---|---|
| S1–S5 | Supported | Normal operation |
| S6–S10 | Supported | Core safety — the original bug is in this category |
| S11–S15 | Supported | Reordering is inherent to both transports |
| S16–S18 | Supported | Crash recovery is a primary design goal |
| S19 | Supported (degraded) | Claude sessions lost on dashboard restart; no queryable state to recover from. Documented limitation, not a design gap — push-only with no pull channel makes full recovery impossible |
| S20–S23 | Supported | Transport resilience |
| S24–S26 | Supported | Display correctness |

All scenarios are supported. No scenarios are ignored.

## Findings from the challenge phase

The challenge (tree nodes {id:149}–{id:186}) surfaced two findings that
change how the problem is framed.

### The problem is stale evidence, not orphan tools

The flat scenario table framed the problem as "tools existing outside a turn."
The tree's challenge ({id:162}, {id:165}) reveals a more precise framing: the
model's real failure is **stale evidence persisting without invalidation**.

Turn/tool events are *evidence* for Running, not the *definition*. When the
evidence is stale (harness moved on but the dashboard didn't learn), the model
holds an incorrect state. The fix is invalidation of stale evidence, not
specifically "tools inside an enum."

Containment (Phase enum) is one invalidation mechanism — it structurally
invalidates tool evidence on any Idle transition. But it's not the only
possible one. The question for candidate evaluation is: which invalidation
mechanism is most reliable and least error-prone?

### Two ignored event correlations

The challenge ({id:171}, {id:174}) found two ground-truth implications the
current code ignores:

1. **TurnStarted implies all prior tools are done.** A new user prompt means
   the assistant finished its previous response. The current code only GCs
   expired tools on TurnStarted (`machine.rs:847`), preserving recent orphans
   from the prior turn.

2. **ClosedNow REST observation implies no active tools.** If the server says
   `outcome: "succeeded"` and `time.idle` is set, no tools are executing. The
   current code never clears `open_tools` on ClosedNow (`machine.rs:824`).

Both correlations point to the same design force: on any evidence that a
turn/session completed, all tool state from that turn should be invalidated.
The design doc calls this "containment." The tree shows it's actually "using
the evidence the harness already provides."
