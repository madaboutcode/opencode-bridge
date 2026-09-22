# omp task-subagent spike — redacted runtime evidence (2026-09-22, omp 18.2.8)

## Run method (exact commands, cwd = repo root unless noted)

Probe: `tmp/subagent-spike/raw-probe.ts` (since removed) — registered all 35 known
ExtensionAPI events, logged one redacted JSON line per event to stderr with
`{seq, ev, pid, instance, keys, payload(redacted, bodies truncated to 120ch)}`.
Field names/types/IDs/numbers/order preserved; prompt bodies truncated, not omitted.

- Control (no subagent), cwd `dev/omp-extension`:
  `omp -e ./tmp/subagent-spike/raw-probe.ts -p --no-session --auto-approve "reply with exactly: CONTROL-OK" 2> tmp/subagent-spike/raw-control.log`
- Task spawn (cwd `dev/omp-extension`):
  `omp -e ./tmp/subagent-spike/raw-probe.ts -p --no-session --auto-approve "You MUST use the task tool to delegate: spawn exactly one subagent named ProbeChild with agent muse to run the trivial item 'reply with the word PONG'. Wait for its result, then reply with exactly: PARENT-DONE" 2> tmp/subagent-spike/raw-task.log`
- Relay run: `bun run test-listener.ts` in `dev/omp-extension` (socket `/tmp/agentgrid-omp.sock`),
  then `AGENTGRID_OMP_SOCKET=/tmp/agentgrid-omp.sock omp -e ./agentgrid-relay.ts -p --no-session --auto-approve "<same shape, child named RelayChild>"`.

Both spawn runs exited 0 with the child result delivered (`PARENT-DONE` / `RELAY-DONE`);
the run is conclusive (a child actually spawned and yielded `PONG`).

## Raw redacted excerpts (task run, pid 17641 throughout, instance `17641-00rfmm` throughout)

Parent spawns child (seq 96–102, condensed):

```json
{"seq":96,"ev":"tool_call","payload":{"type":"tool_call","toolName":"task","toolCallId":"call_yCIqU6ypoXAdbmsO2Hywp4lj|fc_0928ee25…","input":{"context":"# Goal…","tasks":[{"name":"ProbeChild","agent":"muse","task":"Reply with the word PONG. Do not do anything else."}]}}}
{"seq":98,"ev":"tool_execution_start","payload":{"toolName":"task","toolCallId":"call_yCIqU6y…","intent":"Delegating required probe"}}
{"seq":99,"ev":"tool_execution_update","payload":{"toolName":"task","partialResult":{"content":[{"type":"text","text":"Spawned agent `ProbeChild`..."}],"details":{"progress":[{"index":0,"id":"ProbeChild","agent":"muse","agentSource":"user","status":"pending"}],"async":{"state":"running","jobId":"ProbeChild","type":"task"}}}}}
{"seq":100,"ev":"tool_result","payload":{"toolName":"task","isError":false,"details":{"progress":[{"id":"ProbeChild","status":"pending","task":"Complete assignment…PONG…"}],"async":{"state":"running","jobId":"ProbeChild","type":"task"}}}}
{"seq":102,"ev":"tool_execution_end","payload":{"toolName":"task","isError":false}}
```

Child lifecycle inside the same process (seq 108–116):

```json
{"seq":108,"ev":"_probe_load","pid":17641,"instance":"17641-00rfmm","apiKeys":["arktype","cwd","events","extension","flagValues","logger","pendingProviderRegistrations","pi","runtime","typebox","zod"]}
{"seq":110,"ev":"session_start","payload":{"type":"session_start"}}
{"seq":112,"ev":"before_agent_start","payload":{"type":"before_agent_start","prompt":"Complete assignment thoroughly:\n\nReply with the word PONG. Do not do anything else."}}
{"seq":113,"ev":"agent_start","payload":{"type":"agent_start"}}
{"seq":114,"ev":"turn_start","payload":{"type":"turn_start","turnIndex":0}}
{"seq":115,"ev":"message_start","payload":{"message":{"role":"user","attribution":"agent","content":[{"type":"text","text":"Complete assignment thoroughly:\n\nReply with the word PONG…"}]}}}
```

Child works via its own tool calls (seq 146–171): `tool_call hub {op:wait, from:ProbeChild}`
→ `tool_execution_start hub` → child `tool_call yield {data:PONG}` → `tool_execution_start
yield` → `tool_result yield {details:{data:PONG, status:success}}` → `tool_execution_end yield`
→ child `turn_end turnIndex:0` → child `agent_end {keys:[type,messages,willContinue]}`.
Parent then gets `tool_result hub {details:{jobs:[{id:ProbeChild, type:task, status:completed,
resolvedModel:opencode-go/muse-spark-1.3-contributor:medium, resultText:"<task-result id=…>…"}]}}`
(seq 180), continues turn 1→2, and the run ends with parent `agent_end` (seq 196, 6 messages),
`session_shutdown` (seq 197), then a second `session_shutdown` (seq 198) — one per session.

Relay cross-check: listener saw `--- client connected ---` twice; parent
`session_hello session_id 5ad926c4-…` at 04:35:37.528 and child
`session_hello session_id 35ea1a0d-…` at 04:35:42.555 (own `created_at`), each followed by
a full snapshot/agent/turn/message/tool lifecycle and each ending with its own `session_bye`.
Every `parent_session` on the wire was `null` (parent and child alike); every relay
`agent_start`/`agent_end` carried `agent_id: null`.

## Hypothesis verdicts

- H1 (child = separate session): CONFIRMED. Child fires its own `session_start` → … →
  `session_shutdown`, own `before_agent_start/agent_start/agent_end`, own turn counter
  restarting at 0, own relay `session_hello/session_bye` with a fresh `session_id`.
- H2 (child = same-session agent lifecycle): REFUTED as the mechanism. `agent_start`/`agent_end`
  carry no identity (`keys:[type]`, relay emits `agent_id:null`) and do not bracket the child;
  the child is bracketed by session events instead.
- H3 (child extension absent, task-only visibility): REFUTED. The extension default-export
  function re-invokes for the child (second `_probe_load`, same pid, same module instance id)
  and the relay opens a second socket connection streaming the child's full event sequence.
- H4 (task-spawn fields differ from prior main-agent capture): CONFIRMED. New vs PROTOCOL.md v0.3:
  `tool_execution_update {toolCallId, toolName, args, partialResult{content, details{progress[], async{state,jobId,type}}}}`,
  `after_provider_response {status, headers, requestId, metadata}`, child user message
  `attribution:"agent"` (vs `"user"`), task `tool_result.details{progress[{id,agent,agentSource,
  status,task,…}], async}`, hub-wait `tool_result.details{jobs[{id,type,status,label,durationMs,
  resolvedModel,resolvedModelIdentity,resolvedThinkingLevel,resultText}]}`, and
  `agent_end {messages, willContinue}` (PROTOCOL claims no fields).

## Identity / parent fields recoverable

- New process: NO (parent+child share pid 17641). New extension instance invocation: YES
  (second function call, second socket connection). New session id: YES at relay layer
  (randomUUID per `session_start`); native session-start carries NO id at all.
- Child name/id without guessing: `task` tool `input.tasks[].name` (`ProbeChild`),
  `tool_execution_update`/`tool_result` `details.progress[].id` + `async.jobId`, hub-wait
  `details.jobs[].id`, child `before_agent_start.prompt` (= the assignment text).
- Parent linkage: NO native field. `agent_start/agent_end` have no `agentId/parentSession`
  (relay's `event.agentId ?? event.id ?? null` is always null); relay `parent_session` is
  always null (never assigned). Only linkage is correlational: child `session_start`
  timestamp falls inside parent's `task` toolCallId execution window, and the parent's
  `task` input names the child.

## Root cause of prior missing subagents

Two compounding causes: (1) earlier captures never actually spawned a subagent (no `task`
tool call in the prompt), so there was nothing to see; (2) even when spawned, the relay
attributes the child to a brand-new `session_id` with `parent_session: null`, so the child
renders as an unrelated session — and the `agent_start/agent_end` null-id drops (R22.2)
remove the only same-session agent markers. Nothing is invisible; the linkage is what is missing.

## Limitations

- Single engine path tested: `task` tool + `muse` agent, `--no-session -p --auto-approve`,
  omp 18.2.8. `eval`-agent/`hub`-spawned workers may differ. No interactive-mode run.
- `pi.runtime.getSessionName()` returned `"undefined"` (stringified undefined) in all events.
- `session_id` in relay is extension-generated per `session_start` invocation, not a native id:
  collisions/overwrites are possible if two sessions share one extension closure (single
  `state` object) — the relay run survived this only via per-invocation closures + separate
  socket connections, which is incidental, not designed.

## Cleanup performed

Removed `tmp/subagent-spike/` (probe + raw logs + relay stderr); stopped the `omp-listener`
process; removed `/tmp/agentgrid-omp.sock`. No source/spec edits made.

## Recommended spec/plan changes

- PROTOCOL.md: add `tool_execution_update`, `after_provider_response`, `agent_end{messages,
  willContinue}` shapes; correct `agent_start/agent_end` (no ids); document child user
  messages carry `attribution:"agent"`.
- PLAN T1/T5: relay SHOULD forward `task` `tool_execution_update.details.progress[].id` +
  `async.jobId` (child identity) and `before_agent_start.prompt`typing; adapter MAY correlate
  child hello→parent task window but MUST NOT fabricate `parent_session` until a native field
  exists — keep v1 "separate session, no linkage" and record the correlation as future work.
- QA plan: add a live task-spawn case asserting two `session_hello`s, two `session_bye`s,
  child `turnIndex` reset, and `parent_session: null` on both (documents the known gap).
