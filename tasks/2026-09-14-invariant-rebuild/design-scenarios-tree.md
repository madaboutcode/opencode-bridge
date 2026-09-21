- Session state tracking — what must the system survive
  - What is the ground truth the dashboard models?
      The real session state lives in the harness process (OpenCode server or Claude CLI).
      The dashboard maintains an in-memory approximation from events.
      assumption: the dashboard never queries synchronously for "current state" on every render — it maintains a local model updated by events
      assumption: two harnesses with fundamentally different observability are both modeled by the same state machine
      unknown: are there other harnesses planned that would break this assumption?
    resolution: HarnessKind is an open newtype — new harnesses use the same shared machine. Does not affect model choice.
    - What does "session state" mean?
        The dashboard must answer three questions per session at any moment:
        1. Is something executing? (Running)
        2. Does the user need to act? (NeedsAttention)
        3. Is the session quiet? (Idle)
        guard: these three are the consumer-visible states; internals (turn, tools, wait) serve only to derive them
      - What makes a session Running?
          risk: the current code allows tools to exist independently of turns, creating states where "Running" persists after the turn closes
        - At least one tool is executing (ToolStarted without matching ToolFinished)
        - A turn is open (TurnStarted without matching TurnEnded)
        - Either condition alone suffices — tools without a turn (missed TurnStarted) or turn without tools (thinking phase)
      - What makes a session NeedsAttention?
          guard: NeedsAttention coexists with Running — a session can have 3 tools running and 1 waiting for input simultaneously
          risk: treating NeedsAttention as a phase (mutually exclusive with Running) forces a false choice about what happens to executing tools
        - A tool has RequiresHumanInput behavior (permission prompt, question)
        - A turn ended with an attention flag (error needing user action)
      - What makes a session Idle?
          risk: "no evidence of activity" vs "evidence of inactivity" are different — a dropped event stream looks idle but may not be
        - No turn open AND no tools executing
        - OR: the system has evidence the session completed (TurnEnded, REST ClosedNow, process died)
    - What information does each harness provide?
      - OpenCode: bidirectional (SSE push + REST pull)
          guard: SSE ordering holds within one connection; across reconnects, durable.seq handles dedup
          assumption: opencode server is localhost — REST latency is <5ms
        - SSE: ordered within a connection, carries durable.seq per event (event-scoped, not turn-scoped)
        - REST: list_sessions, list_messages, per-session detail. GET /api/session/active exists (confirmed in binary) but unwired in client
        - Reconnect: TCP close is detectable, adapter can immediately reconnect and query REST
      - Claude: unidirectional push-only
          risk: every recovery mechanism that depends on "ask the source" is unavailable for Claude
          risk: hook processes are independent OS processes — a slow hook from turn N can arrive after a fast hook from turn N+1
        - Hooks: fire-and-forget shell processes, concurrent, unordered
        - No REST: no way to query Claude's state
        - No persistent transport: no TCP connection to monitor
        - No sequence numbers: hooks carry only session_id, cwd, event type
  - What can go wrong between ground truth and the dashboard's model?
      condition: divergence between real state and dashboard model
    - Event is delivered normally but is wrong or ambiguous
      - Duplicate event (same tool/turn event arrives twice)
        - OpenCode: durable.seq handles dedup at event level (mapper.rs:860)
        - Claude: no dedup mechanism — duplicate hook processes are possible
        - Current code: ToolStarted for existing ID checks for conflicts (machine.rs:867-873)
      - Event with ambiguous semantics
          guard: the current machine treats unknown-ID events as no-ops, which is safe
        - ToolProgressed for unknown tool ID — no-op (machine.rs:922)
        - ToolFinished for unknown tool ID — no-op (machine.rs:938)
        - HumanAttentionResolved for mismatched tool — no-op (machine.rs:976-987)
    - Event is lost (never arrives)
        This is the core failure category. The dashboard never learns about a state change that happened.
      - ToolFinished lost — orphan tool remains in model
          condition: SSE frame dropped, or Claude PostToolUse hook process crashed/was never spawned
          The tool entry stays in open_tools. Nothing removes it.
        - What happens next?
          - Another event arrives for this session
              risk: this is the actual bug — three different "session is done" signals all fail to clear the orphan
            - TurnEnded arrives: current code sets turn=NoTurn but does NOT clear open_tools (machine.rs:1003). Orphan persists.
            - TurnStarted arrives: current code GCs only expired tools (machine.rs:847). Recent orphan survives into new turn.
            - REST ClosedNow arrives: current code sets turn=NoTurn but does NOT clear open_tools (machine.rs:824). Orphan persists.
          - No more events arrive for this session
              risk: for Claude, the ONLY recovery is time-based expiry
            - OpenCode: 60s reconcile sweep eventually fires, produces ClosedNow, but same bug — orphan persists
            - Claude: nothing arrives. Session stays Running. Heartbeat loop stamps last_updated=now every 30s. Session pinned as Running until MAX_LIFETIME (45 min) expires.
      - TurnEnded lost — orphan turn remains
          condition: Claude Stop hook crashed, or SSE dropped between execution.succeeded and reconnect
          Turn stays OpenTurn. Session stays Running (or heartbeat-eligible).
        - What recovers this?
          - OpenCode: REST sweep or reconnect handshake produces ClosedNow → turn closes
          - Claude: next UserPromptSubmit (TurnStarted) replaces the turn. But if Claude was killed, no hook fires → same as no-more-events: time-based expiry only
          - If TurnStarted arrives: current code replaces turn but does NOT clear tools from old turn (only GCs expired ones)
      - TurnStarted lost — tools arrive without turn context
          condition: Claude UserPromptSubmit hook crashed; SSE frame dropped
        - ToolStarted arrives with no open turn
            risk: if the turn is never explicitly opened, TurnEnded may never arrive either (if both hooks were lost). Recovery then depends on each tool individually finishing.
          - Current code: tool goes into open_tools, turn stays NoTurn. Session has tools but no turn — a state where Running is derived from tool presence alone.
      - ToolStarted lost — ToolFinished arrives for unknown tool
        - Current code: ToolFinished for unknown ID is a no-op (safe)
        - The tool executed but the dashboard never knew — cosmetic gap only, not a stuck-state risk
      - SessionEnded lost
        - OpenCode: session disappears from list_sessions on next sweep → registry removes it
        - Claude: session stays in model until MAX_LIFETIME expires or dashboard restarts
    - Events arrive out of order
        condition: concurrent hook processes (Claude), or SSE reconnect delivering stale events (OpenCode, bounded by durable.seq)
      - ToolFinished arrives before ToolStarted (same tool)
          risk: the completion was delivered and lost from the model's perspective. This IS a variant of the orphan-tool problem.
        - ToolFinished: no-op (unknown ID)
        - ToolStarted: creates new tool normally
        - Net effect: tool appears in model but its completion was already consumed. Tool stays open until next turn boundary or expiry.
      - TurnEnded arrives before ToolFinished
          risk: with containment (clearing tools on TurnEnded), the late ToolFinished finds nothing — the tool was already dropped. This is actually fine: the tool is gone, which is the correct end state. The intermediate state (tool briefly orphaned between TurnEnded and ToolFinished) doesn't exist because TurnEnded already cleaned up.
        - TurnEnded: closes turn
        - ToolFinished: if tool is still in open_tools, removes it. If already cleared by something, no-op.
        - Current code: TurnEnded does NOT clear open_tools, so the tool survives → ToolFinished can still close it. This is "accidentally correct" — the bug (not clearing) preserves the tool for the late ToolFinished to find.
      - Stale TurnStarted from old turn arrives after current TurnEnded
          condition: Claude hook process from old turn was very slow
          risk: transient incorrect Running badge. Duration depends on how quickly the next event arrives.
          unknown: how likely is this in practice? Requires a hook process delayed by more than an entire user turn.
        resolution: unlikely (requires hook delayed > full user turn). Consequence is transient, self-correcting. Does not affect model choice.
        - Current code: opens a new turn (turn=OpenTurn). Session appears Running when it's really idle.
        - Recovery: next real event corrects it, or REST sweep corrects it (OpenCode), or expiry (Claude)
      - Stale ToolStarted from old turn arrives during new turn
          condition: slow hook from old turn arrives during new turn
          risk: cosmetic — spurious tool count during the current turn
        - Creates a spurious tool in the current turn's open_tools
        - Tool has old turn's tool ID (likely unique, very unlikely to collide with new turn's tool IDs)
        - Recovery: dropped at next turn boundary (if containment holds) or expiry
      - Two events for the same tool arrive simultaneously in reversed order
        - Only possible for Claude (concurrent hook processes)
        - E.g., ToolStarted and ToolFinished for same ID fire as concurrent processes, ToolFinished wins the race
        - Same as reorder-tool-finish-first above
    - Transport fails
      - OpenCode SSE drops
        - TCP RST / clean close
            guard: SSE keepalive timeout catches silent drops where TCP RST is not delivered
          - Adapter detects immediately via stream end
          - Reconnect with exponential backoff
          - On reconnect: existing code re-establishes SSE + runs reconcile sweep
        - Silent drop (no TCP RST, keepalive timeout)
            risk: sessions appear to freeze for the duration of the keepalive timeout
          - Detected after SSE_IDLE_TIMEOUT (keepalive interval + tolerance)
          - Same reconnect path as clean drop, just delayed
        - Reconnect succeeds — what state does the adapter have?
          - Old in-memory model may have orphan tools from the dropped connection
          - New SSE stream starts fresh — no guarantee of replaying missed events
          - REST sweep (or active-sessions handshake) provides authoritative current state
          - REST says session is idle but model says Running
              risk: this is the exact reconnect recovery failure — the one mechanism designed to fix stale state doesn't fully fix it
            - Current code: ClosedNow observation closes turn but NOT tools → orphan persists
          - REST says session is running but model says Idle
            - OpenNow observation opens a turn (FirstObservedOpen basis). Safe — promotes to Running.
      - Claude hook process fails
        - Hook process crashes (nonzero exit)
            unknown: does Claude Code retry failed hooks?
          resolution: either case (retry or permanent loss) is already handled by both event-loss and reordering branches. Does not affect model choice.
          - The event is lost. Same as event-loss scenarios above.
          - Claude Code may or may not retry hooks — behavior not confirmed
        - Hook process hangs indefinitely
            risk: if this is a ToolStarted hook that hangs, the tool is executing but the dashboard doesn't know
          - The event is delayed, not lost (will arrive when process completes, or never if killed)
          - Session stays in whatever state it was before the hung event
        - Hook socket is full / connection refused
          - agentgrid not running or socket not listening
          - Event is lost — same as event-loss
    - Harness process dies
      - OpenCode server killed
          risk: sessions freeze in Running if server dies while a turn was active
        - SSE stream drops (TCP close or timeout)
        - Adapter enters reconnecting state
        - Server restart: adapter reconnects, SSE resumes, REST available for reconciliation
        - Server stays dead: adapter retries indefinitely; sessions freeze in last known state
        - How long do sessions stay in stale Running?
            unknown: should adapter transition sessions to a "disconnected" state after N failed reconnects?
          resolution: adapter-level decision, orthogonal to state machine model. Out of scope.
          - Until adapter gives up reconnecting (currently: indefinite retry)
          - Or until MAX_LIFETIME expires (45 min)
          - Or until dashboard restarts
      - Claude CLI killed (kill -9)
        - No Stop hook fires. No hook at all fires.
        - Session stays Running in the model — last known state was Running
        - What recovery exists?
            risk: 45-minute stale Running badge is the current behavior and was the original complaint
          - Time-based: MAX_LIFETIME expiry (45 min)
          - PID-based: check if Claude's process is still alive (not currently implemented)
          - Next session: if user starts a new Claude session, old one still lingers
      - Dashboard itself restarts
        - All in-memory state lost
        - OpenCode sessions
          - Adapter reconnects, gets SSE + REST, rebuilds state from scratch
          - Sessions reappear within seconds of reconnect
        - Claude sessions
            risk: this is inherent to push-only with no pull channel. No design can fix it without adding state persistence (which CLAUDE.md forbids for the bridge, and the dashboard doesn't currently have).
          - No way to query past state — Claude has no REST endpoint
          - Sessions are lost until the next hook fires from an active Claude session
          - Sessions that were idle (Claude finished) are lost permanently until user interacts again
    - Timing and display edge cases
      - Long-running tool (hours) — is the session still Running?
        - Ground truth: yes, the tool is still executing
        - Dashboard model: session is Running, last_activity_at may be hours old
        - Does the display reflect this correctly?
            risk: if heartbeats are removed, Running sessions with no recent events need a different display rule
          - Current: heartbeat loop stamps last_updated=now every 30s → stays in display window
          - Without heartbeats: display rule must distinguish Running (always show) from Idle (age off after W)
      - Very short turn (sub-second) — TurnStarted and TurnEnded arrive nearly simultaneously
        - Model transitions Idle→Running→Idle rapidly
        - Display may flicker or never show Running
        - Cosmetic issue only; state is correct
      - Multiple sessions active simultaneously
          guard: this is already handled by the existing architecture
        - Each session has its own SessionMachine — no cross-session interference
        - Registry routes by SessionKey
      - REST observation races with SSE event for same state change
          guard: existing durable.seq watermark prevents older REST data from overwriting newer SSE data
        - SSE event processed first: model updated, REST observation is a no-op (already matches)
        - REST processed first: model updated, SSE event may be redundant or carry additional detail
        - Fence/watermark logic in mapper handles this (sequence-level, orthogonal to state model)
  - CHALLENGE: what did the obvious framing make invisible?
      Challenging assumptions from the tree above.
    - Assumption: the dashboard must track state locally
        question: what if the dashboard didn't maintain local state at all?
        If every render call queried the source directly:
        conclusion: local state tracking is necessary. Not an assumption that can be removed.
      - OpenCode: REST round-trip on every 250ms redraw → 4 HTTP calls/sec per session → too expensive, defeats SSE latency
      - Claude: impossible (no queryable state)
    - Assumption: "Running" is defined by turn/tool presence
        question: is Running actually about turn/tool state, or about something else?
        Alternative: Running = "the harness process is actively working on this session"
        risk: conflating the evidence with the definition makes the model believe tools == running, when actually tools are a symptom of running
      - For OpenCode: the server holds session state and knows — but it exposes this through turns/tools, not a direct "is_active" boolean
      - For Claude: the CLI is active while it's processing — but the only signals are lifecycle hooks (turn/tool events)
      - In both cases, turn/tool events are the EVIDENCE for Running, not the DEFINITION. The definition is "the agent is working." The evidence is imperfect.
      - What happens when evidence is absent but the session IS running?
        - Agent is "thinking" (no tools yet) — TurnStarted was received but no ToolStarted yet
        - Agent is between tools — finished one, about to start another
        - Agent is writing a long response (no tool use at all)
        - In all cases: Running is correct, and the current model handles it (turn is open → Running)
      - What happens when evidence is present but the session is NOT running?
          risk: this reframes the problem. The issue isn't "tools exist outside a turn" — it's "stale evidence persists without invalidation." Containment is one invalidation mechanism. But it's not the only one.
        - Orphan tool from a crashed/completed session — this is the core bug
        - Stale TurnStarted from an old turn — false Running badge
        - In both cases: the evidence is stale. The problem is not the evidence type but the inability to invalidate stale evidence.
    - Assumption: two harnesses share one state machine
        question: does the shared machine help or hurt?
        OpenCode has REST for recovery. Claude has nothing. Should they use the same recovery model?
        guard: the machine already doesn't know which harness it serves. Harness-specific behavior lives in the adapter (mapper + runtime), not the machine.
        conclusion: the shared machine is correct. Per-harness invalidation logic belongs in the adapter (e.g., OpenCode adapter triggers REST reconciliation; Claude adapter could trigger PID checks). The machine itself should be harness-agnostic.
      - Shared model: same transitions, same liveness rules. But Claude's recovery options are strictly weaker.
      - Per-harness models: Claude machine could have tighter timeouts or different invalidation. OpenCode machine could rely on REST more aggressively.
      - Current architecture: shared machine with harness-specific adapters. The adapter decides what events to send; the machine processes them identically.
    - Assumption: all events are independent
        question: are there event correlations the tree missed?
      - Correlation: TurnStarted implies all prior turn's tools are done
          A new turn means the user submitted a new prompt. The assistant must have finished its previous response.
          This means: ALL tools from the prior turn are finished (even ones we didn't see ToolFinished for).
          risk: the current code does NOT use this implication — TurnStarted only GCs expired tools, not all of them
          This is a piece of ground truth the model ignores.
      - Correlation: SessionEnded implies everything is done
        - Already handled: SessionEnded → Gone (registry removes machine)
      - Correlation: ClosedNow REST observation implies no active tools
          If the server says the session is idle (outcome set, time.idle set), then by definition no tools are executing.
          risk: the current code does NOT use this implication — ClosedNow never clears open_tools
          This is another piece of ground truth the model ignores.
      - Anti-correlation: Running in one harness has no bearing on another
          guard: already handled by per-session machines
        - Sessions are independent. OpenCode and Claude sessions don't interact.
    - What did I assume can't happen that actually can?
      - Can a session receive events from two harnesses simultaneously?
        - No. SessionKey is scoped to a harness. Registry routes by key. Impossible by construction.
      - Can the dashboard observe a session before it exists in the harness?
        - No. Events come from the harness; the harness only sends events for existing sessions.
      - Can a hook arrive after agentgrid has removed the session from its registry?
          risk: zombie session appears briefly, then expires again. Cosmetic, self-correcting.
        - Yes — for Claude. A slow hook process could deliver an event after the session's MAX_LIFETIME expired and the machine was removed.
        - Current code: registry creates a new machine on admission. A stale hook would create a new session entry.
      - Can OpenCode server lie? (return incorrect REST state)
          assumption: this is acceptable — trusting the source of truth is correct behavior; protecting against a lying source requires independent verification that doesn't exist
        - Possible in theory (bug in opencode server). Dashboard trusts REST as authoritative.
