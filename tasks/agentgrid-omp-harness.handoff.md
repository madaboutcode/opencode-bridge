# agentgrid omp harness — session handoff

Updated 2026-09-21 · source session: omp integration POC

## Goal

Add oh-my-pi (omp) as a first-class harness in agentgrid. omp sessions should appear in the dashboard alongside opencode and Claude Code sessions — same attention states, tool activity, usage, project grouping.

The integration uses a cooperative push model: an omp TypeScript extension streams events over a unix socket to an agentgrid adapter. This is qualitatively richer than the file-scraping approach used for Claude Code transcripts — omp gives us real-time tool lifecycle, subagent tracking, usage accumulation, and intent labels directly from its extension API.

## What exists

### POC extension — `dev/omp-extension/`

Working, tested against omp v18.2.7. Verified by running omp sessions with the extension loaded (`omp -e ./agentgrid-relay.ts`) and capturing events via a test socket listener.

| File | What |
|------|------|
| `agentgrid-relay.ts` | The extension. Subscribes to 12 omp events, maintains session state, pushes JSONL snapshots + granular events over a unix socket. All SessionSnapshot fields populated. |
| `PROTOCOL.md` (v0.3) | Complete reference: verified omp event payload shapes, all 18 tool schemas with JSON input types, relay message types, and agentgrid SessionSnapshot mapping table. |
| `event-probe.ts` | Diagnostic: discovers actual omp event names and payload shapes. |
| `schema-probe.ts` | Diagnostic: extracts JSON schemas from omp's ArkType tool definitions via `toJsonSchema()`. |
| `tool-probe.ts` | Diagnostic: lists tools and their properties. |
| `test-listener.ts` | Unix socket listener that pretty-prints received JSONL. |

### Verified facts

**omp extension API** (ExtensionAPI on `pi` object):
- Events subscribe via `pi.on(eventName, handler)`. Events are synchronous in the extension's Bun process.
- `pi.cwd` gives working directory. `pi.runtime.getSessionName()` available after init (throws during load).
- Extensions are unsandboxed — full Bun runtime, network access, file I/O.
- `session_start` has no payload; cwd comes from `pi.cwd`, session_id is generated.
- `message_start/update/end` carry `message.model`, `message.usage`, `message.content[]`. Usage shape: `{ input, output, cacheRead, cacheWrite, totalTokens, cost: { input, output, ... } }`.
- `message_update` delivers accumulated text (not deltas), fires per token. Too noisy to relay; text captured at `message_end`.
- `tool_execution_start` has an `intent` field — human-readable label like "Reading package manifest".
- `tool_call` uses `input` (not `arguments`) for tool args.
- `after_provider_response` does not exist as an event. Model and usage come from message events. `before_provider_request` has `payload.model`.
- `agent_start`/`agent_end` have no `agentId` on the main agent. Subagent sessions are separate JSONL files with `parentSession` header.

**omp tools** (18 total, schemas verified via `toJsonSchema()`):
- File-mutating: `write` (`{ path, content }`), `edit` (`{ input }` — patch text, path embedded), `ast_edit` (`{ ops, paths }`)
- Shell: `bash` (`{ command, timeout?, cwd?, pty?, async? }`)
- Search: `read` (`{ path }`), `glob` (`{ path? }`), `grep` (`{ pattern, path? }`)
- Execution: `eval` (`{ language, code, title? }`)
- Coordination: `task` (`{ context, tasks[] }`), `hub` (`{ op, to?, message? }`)
- Planning: `todo` (`{ op, task?, phase? }`), `goal` (`{ op, objective? }`)
- Other: `web_search`, `debug`, `init_experiment`, `run_experiment`, `log_experiment`, `update_notes`

**agentgrid adapter surface** (from codebase survey):
- `HarnessAdapter` trait: `kind() -> HarnessKind` + `run(self, sink) -> JoinHandle`. HarnessKind is a string newtype — `"omp"` needs no core change.
- Adapters push `SessionEvent::Snapshot(Box<SessionSnapshot>)` or `SessionEvent::Gone(SessionId)`.
- Registration is compile-time in `main.rs`. Each harness is an isolated module (`src/opencode/`, `src/claude/`).
- Each adapter gets a `health::Reporter`.
- Core never touches harness wire format.

## What needs building

### 1. Production omp extension

The POC works but needs hardening before shipping:

- **Error handling**: the POC silently swallows all errors. Production needs structured logging via `pi.logger` and degradation (partial data > no data).
- **Session name**: `pi.runtime.getSessionName()` isn't called after the initial load (it throws during `session_start`). Need a deferred call — possibly on first `turn_start` or a timer after init.
- **`tool_approval_requested/resolved`**: registered but not verified (only tested with `--auto-approve`). Run an interactive session without auto-approve to confirm the approval events fire and carry `toolCallId`/`toolName`.
- **`input` event**: not tested (only used `-p` print mode). Verify in interactive mode.
- **`edit` file path extraction**: current regex `^:?([^\n:]+\.\w+)` for edit's patch text is a guess at the format. Verify against actual edit tool calls.
- **Subagent tree**: `agent_start`/`agent_end` have no agent_id on main agent. Subagent sessions are separate JSONL files with `parentSession`. The extension tracks subagent events on the *parent* session's socket — but a subagent session would load its own copy of the extension and connect independently. The parent-child relationship is reconstructable from `session_hello.parent_session` on the agentgrid side, but this hasn't been tested with actual `task` tool calls spawning subagents.
- **Multi-session**: the extension generates a UUID per session. Multiple omp sessions connect to the same socket. This works in the POC but needs a concurrent-sessions test.
- **Distribution**: decide whether to publish as an npm package (omp plugin marketplace) or ship as a file users copy.

### 2. agentgrid omp adapter — `crates/dashboard/src/omp/`

New module following the `opencode/` and `claude/` pattern:

- **Socket listener**: listen on `/tmp/agentgrid-omp.sock`, accept multiple connections, parse JSONL.
- **JSONL parser**: deserialize relay messages (snapshot, session_hello, session_bye, events).
- **Mapper**: convert relay snapshots to `SessionSnapshot`. The mapping is documented in PROTOCOL.md — `attention` → `AttentionState`, `usage` → `Usage`, `cwd` → `ProjectId`, etc.
- **Liveness/staleness**: derive `ObservationStatus` from heartbeat freshness (no snapshot in 15s → `Unavailable`). Derive `Stale` from `Running` with no heartbeat in 15s.
- **`HarnessAdapter` impl**: `kind() = HarnessKind("omp")`, `run()` spawns the socket listener task.
- **Health reporter**: adapter health status for the UI.
- **Wiring in `main.rs`**: create adapter, call `.run(tx)`.

### 3. What not to build yet

- **JSONL file fallback adapter** (watching `~/.omp/agent/sessions/*.jsonl`): deferred. The push model covers active sessions. File-based recovery of historical sessions is a separate feature.
- **Subagent tree visualization**: the data is there (`parent_session`, `agent_start/end`) but the UI doesn't have a tree view yet. Just populate `parent_id` on SessionSnapshot for now.
- **Token-level streaming display**: `message_update` fires per token with accumulated text. Not relayed currently. Could be added later for a richer "typing" indicator.

## Architecture decision: push vs pull

**Decided: push model.** The omp extension connects to agentgrid's socket and pushes events. This gives real-time data without file polling, and omp's extension API is rich enough to populate every SessionSnapshot field. The extension is cooperative — omp users must install it. This is acceptable because omp has a plugin ecosystem and the install is one command or one file drop.

The alternative (agentgrid watches `~/.omp/agent/sessions/*.jsonl`) is viable as a fallback for sessions that start without the extension. It could coexist but is not needed for the first iteration.

## Resume point

Next action: start building `crates/dashboard/src/omp/` — the adapter that listens on the unix socket and produces `SessionSnapshot` upserts. The protocol doc (`dev/omp-extension/PROTOCOL.md`) is the contract between the extension and the adapter.

Read order for the new session:
1. `dev/omp-extension/PROTOCOL.md` — the wire protocol and mapping tables
2. `crates/dashboard/src/claude/` — the Claude adapter as a template (closest pattern: also maps external events to snapshots)
3. `crates/dashboard/src/adapter.rs` — `HarnessAdapter` trait
4. `crates/dashboard/src/session_state/` — `SessionSnapshot`, `AttentionState`, `LivenessBasis`
5. `crates/dashboard/src/main.rs` — adapter wiring
