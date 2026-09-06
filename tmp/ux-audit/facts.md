# Session facts by harness

What each harness can actually supply about a session, so the UI only promises what the data can deliver.

Scope: `crates/dashboard/src/snapshot.rs`, `crates/dashboard/src/adapter.rs`, `crates/dashboard/src/claude/*`, `crates/dashboard/src/opencode/*`, `crates/opencode-client/src/*`. Test modules were not read. All line numbers are from the working tree at the time of this audit.

Path shorthand: unprefixed paths are under `crates/dashboard/src/`; `opencode.rs` and `sse.rs` are under `crates/opencode-client/src/`.

## Fact availability by harness

| Fact | Shared model field (file:line) | Claude source (event + field, file:line) | OpenCode source (event/field, file:line) | Notes |
|---|---|---|---|---|
| Session title / wire name | `wire_title: Option<String>` `snapshot.rs:155` | none. Hardcoded `wire_title: None` at `claude/state.rs:622` | `SessionInfo.title` `opencode.rs:45`, copied at `opencode/reconcile.rs:132` | Claude tiles always render an empty title (`mosaic/view.rs:187`). Any title-based UI is OpenCode-only. |
| Nickname / user-visible name | not a snapshot field | n/a | n/a | Nicknames are generated from a wordlist keyed by `SessionId` (`naming/claim_map.rs:202`, `naming/wordlist.rs`), never from harness data. Claim order sorts on `created_at`, then harness, then native id (`naming/claim_map.rs:207-213`), so `created_at` is the only snapshot field that feeds naming. |
| Project / cwd | `project_id: ProjectId` `snapshot.rs:144` | `ClaudeHookRecord.cwd` `claude/hook.rs:423`, resolved at `claude/state.rs:585-606` | `SessionInfo.location.directory` `opencode.rs:59` and `opencode.rs:33`, resolved at `opencode/reconcile.rs:51-77` | Both canonicalize to the git toplevel and both degrade to an uncanonicalized path when resolution fails (`claude/state.rs:603`, `opencode/reconcile.rs:74`). A degraded id may not compare equal to the canonical one for the same directory (`snapshot.rs:90-99`). |
| Model name (LLM) | none | `SessionStart.model` `claude/hook.rs:262`, parsed at `claude/hook.rs:689` | none on `SessionInfo`. `ModelInfo` `opencode.rs:146` and `AgentInfo.model` `opencode.rs:182` exist, but `list_models` `opencode.rs:601` and `list_agents` `opencode.rs:607` are never called by the dashboard | Claude parses the model then discards it: the `SessionStart` arm destructures `{ source, .. }` at `claude/state.rs:205`. Model is available on the Claude wire only, and only on the session's first event. |
| Harness kind | `SessionId.harness: HarnessKind` `snapshot.rs:58` | `HarnessKind("claude")` `claude/mod.rs:65` | `HarnessKind("opencode")` `opencode/mod.rs:45` | Always present for every session on both sides. |
| Attention: Running | `AttentionState::Running { turn_started }` `snapshot.rs:125-127` | projected at `claude/state.rs:633-646` from tracked `turn_started` | `opencode/reconcile.rs:103-106`, gated by `is_running` `opencode/reconcile.rs:42-49` | OpenCode's running rule is "outcome absent OR `time.idle` older than `time.updated`". See the turn-start row for how trustworthy the timestamp is. |
| Attention: NeedsYou | `NeedsYou { question: bool, turn_ended }` `snapshot.rs:128-131` | `Stop` `claude/state.rs:415-417`, `StopFailure` `claude/state.rs:430`, `Notification` `claude/state.rs:387` and `:391`, `PermissionRequest` `claude/state.rs:330`, `Elicitation` `claude/state.rs:360` | `opencode/reconcile.rs:108-121`, reached whenever the session is not running | The `question` bit is a text heuristic on both sides (`text::looks_like_question`, used at `claude/state.rs:417` and `opencode/reconcile.rs:113-116`). Claude's permission and elicitation paths are the only places `question` is set structurally rather than guessed from text. |
| Attention: Idle | `Idle { last_update }` `snapshot.rs:132-134` | `claude/state.rs:642-644`; set on session start `claude/state.rs:217` and on a subagent `Stop` `claude/state.rs:420` | never constructed by the adapter | For OpenCode, idle only appears through the core's active-window reclassification (`shell/reclassify.rs`), which reads `last_updated`, not `attention`. |
| Blocked on user (structural signal) | no distinct field. Folded into `NeedsYou.question` | `PermissionRequest` `claude/hook.rs:298`, `PermissionDenied` `claude/hook.rs:303`, `Elicitation` `claude/hook.rs:309`, `ElicitationResult` `claude/hook.rs:314`, `Notification` `claude/hook.rs:319`. Handled at `claude/state.rs:321-401` | none | Nothing permission-shaped exists anywhere in `opencode-client`. Grepping the crate for permission, elicit, ask, question, approval and input-required returns zero hits outside the unrelated prompt POST helper (`opencode.rs:502`). OpenCode "needs you" is only ever inferred from a turn that stopped. |
| Pending-question clearing | not exposed | `pending_tool_use_id` `claude/state.rs:177`, cleared by any event carrying the same `tool_use_id` `claude/state.rs:534-546` | n/a | A `Notification`-driven NeedsYou has no correlating id and no dedicated clear. It persists until the next event that sets attention unconditionally (`claude/state.rs:77-81`). |
| Turn started | inside `Running` `snapshot.rs:126` | local receipt time of `UserPromptSubmit` `claude/state.rs:225`, `SubagentStart` `claude/state.rs:442`, or the first tool event `claude/state.rs:549-552` | SSE `session.execution.started` stamped with local `Timestamp::now()` `opencode/mod.rs:237-240` and `opencode/session_state.rs:61-64` | Neither harness has a wire turn-start timestamp. OpenCode falls back to `time.updated` when the reconcile sweep discovers a running session first, for example at startup or after a missed SSE connect (`opencode/reconcile.rs:105`, `opencode/session_state.rs:26-34`). Elapsed-time-in-turn is therefore approximate on both sides. |
| Turn ended | inside `NeedsYou` `snapshot.rs:130` | local receipt time of the ending event (`claude/state.rs:199-200`) | `SessionTime.idle` `opencode.rs:25` via `opencode/reconcile.rs:108-112`, falling back to `time.updated` | Claude timestamps are hook receipt time and never a transcript time (`claude/hook.rs:156-158`). |
| created_at | `created_at: Timestamp` `snapshot.rs:176` | the session's first accepted event's receipt time `claude/state.rs:489` | `SessionTime.created` `opencode.rs:22` via `opencode/reconcile.rs:93` | Claude's value is observation time, not true session birth. A Claude session already running when the dashboard starts gets a late `created_at`, which shifts its nickname claim order. |
| last_updated | `last_updated: Timestamp` `snapshot.rs:183` | every accepted event's receipt time `claude/state.rs:628` | `SessionTime.updated` `opencode.rs:23` via `opencode/reconcile.rs:92` | Claude advances this even for events that change nothing else, for example an unrecognized notification sub-type (`claude/state.rs:394-398`). This is the field the active-window filter reads (`snapshot.rs:177-183`). |
| Current action / tool in flight | `current_action: Option<String>` `snapshot.rs:153` | `PreToolUse.tool_name` plus `tool_input` `claude/state.rs:286-290`, rendered by `claude/action_line.rs:51-56` | `session.tool.input.started` (carries the name) joined by call id to `session.tool.called` (carries the args) `opencode/mod.rs:211-236`, rendered by `opencode/action_line.rs:60-72` | Pre-rendered text only, never a raw tool name or argument object. Claude recognizes five tools by name and extracts one field each: Bash/command, Edit and Write/file_path, Read/file_path, Grep/pattern, Agent/description (`claude/action_line.rs:87-108`). OpenCode recognizes two: shell/command and edit/path (`opencode/action_line.rs:61-71`). Everything else renders `running: <name>`. |
| Action detail limits | same field | `tool_input` may already be truncated at 4096 bytes (`claude/hook.rs:129`), so extraction can fail and fall back to the bare tool name (`claude/action_line.rs:76-81`) | a `session.tool.called` with no matching `input.started` yields no line at all, and the previous action line is held (`opencode/action_line.rs:29-35`) | Neither adapter truncates to tile width. Fitting text to a cell is the renderer's job (`opencode/action_line.rs:52-59`). |
| Recent actions list | `recent_actions: Vec<String>` `snapshot.rs:173` | cap 5, `claude/state.rs:150`; pushed only by `PreToolUse` `claude/state.rs:287-288` | cap 20, `opencode/session_state.rs:18`; pushed by `record_action` `opencode/session_state.rs:42-49` | Same rendered-line format on both sides, oldest first. Never contains the current value of `current_action`. Claude's `PostToolUse` and `PostToolUseFailure` deliberately never touch this pair (`claude/state.rs:310-311`). |
| Files touched | `files_touched: Vec<String>` `snapshot.rs:169` | none. Hardcoded empty at `claude/state.rs:625` | `edit` and `write` tool `input.path`, deduped, `opencode/session_state.rs:51-57`; cleared when a new turn starts `opencode/session_state.rs:63` | Claude has the paths inside `tool_input` for Edit and Write and already extracts the basename for the action line, but the state machine never accumulates them. Any file-list UI is OpenCode-only today. |
| Final assistant text | `final_assistant_text: Option<String>` `snapshot.rs:161` | `Stop.last_assistant_message` `claude/state.rs:418`. Also synthesized for a pending permission (`allow: X`, `claude/state.rs:334-335`) and set verbatim from `elicitation_request` `claude/state.rs:364` | `latest_assistant_text` over `GET /message` `opencode.rs:191`, used at `opencode/reconcile.rs:97` | OpenCode fetches messages only for non-running sessions (`opencode/mod.rs:131`, `opencode/reconcile.rs:95-101`), so a running OpenCode session always reports `None`. Claude's value is bounded at 4096 bytes. It is cleared on a new turn (`claude/state.rs:233`) and when a pending question resolves (`claude/state.rs:543`). |
| Last user prompt | `last_user_prompt: Option<String>` `snapshot.rs:166` | `UserPromptSubmit.prompt` `claude/state.rs:229`. A subagent gets `SubagentStart.agent_prompt` instead `claude/state.rs:446` | newest message with `type == "user"`, text parts joined, `opencode/reconcile.rs:21-34` | Same running-session gap on OpenCode. Claude's value is bounded at 4096 bytes. The `you: ` prefix is a render concern, not stored (`snapshot.rs:162-166`). |
| Subagent: parent link | `parent_id: Option<SessionId>` `snapshot.rs:148` | derived from the presence of `agent_id` `claude/state.rs:559-571`. The subagent's native id is `"{top_session_id}:{agent_id}"` `claude/state.rs:561` | `SessionInfo.parentID` `opencode.rs:79` via `opencode/reconcile.rs:126-129` | Both harnesses supply this. Claude shares the parent's `project_id` when the parent is already tracked, else resolves independently (`claude/state.rs:478-484`). |
| Subagent: agent type / name | none | `agent_type` on six events: `claude/hook.rs:274`, `:284`, `:296`, `:329`, `:338`, `:346` | none | Claude has it on the wire and drops it in every arm of `claude/state.rs`. A "which kind of subagent" label cannot be shown today for either harness. |
| Subagent: description / task | reused as `last_user_prompt` | `SubagentStart.agent_prompt` `claude/hook.rs:339`, stored at `claude/state.rs:446` | none | OpenCode subagent sessions carry no delegation prompt on the session object. |
| Subagent: its own state | a full `SessionSnapshot` per subagent | yes. Subagents are separate entries in the same map (`claude/state.rs:559-563`) and get their own attention, action line and recent actions | yes. Subagents appear as ordinary sessions in the list sweep and get their own snapshot | Claude removes a subagent with a `Gone` tombstone on `SubagentStop` (`claude/state.rs:449-453`); OpenCode does so when it drops off the session list (`opencode/reconcile.rs:189-197`). |
| Failures and errors | none | `StopFailure` `claude/hook.rs:331` and `PostToolUseFailure` `claude/hook.rs:286` are consumed but only move attention (`claude/state.rs:427-433` and `:293-313`). `error`, `error_type` and `denial_reason` are all dropped | `MessageError { type, message, status }` `opencode.rs:103-109`; the ready-made `latest_assistant_error` helper `opencode.rs:210` is never called by the dashboard. SSE `session.execution.failed` and `.interrupted` `opencode/mod.rs:241-243` only trigger a refresh | Neither harness surfaces an error string to the UI. A failed session is indistinguishable from an ordinary NeedsYou. Both harnesses have the text available and neither carries it across the boundary. |
| Token / cost usage | none | none. No token or cost field appears on any of the fifteen allowlisted events (`claude/hook.rs:257-353`) | `SessionInfo.cost: f64` `opencode.rs:42` and `SessionInfo.tokens: Value` `opencode.rs:43` | Present on every OpenCode session response, never read by the dashboard. A cost UI could only ever be OpenCode-only. |
| Session start reason | none | `SessionStart.source` `claude/hook.rs:260`, enum `claude/hook.rs:181-187` (startup, resume, clear, compact, fork). Affects the attention reset at `claude/state.rs:209-219` | none | Influences state, never displayed. |
| Session end reason | none | `SessionEnd.reason` `claude/hook.rs:351`, enum `claude/hook.rs:218-224` (clear, resume, logout, prompt_input_exit, other) | none | Dropped at `claude/state.rs:454`; the session is simply tombstoned. |
| Session gone / removed | `SessionEvent::Gone(SessionId)` `adapter.rs:31` | `SubagentStop` `claude/state.rs:449-453` and `SessionEnd` `claude/state.rs:454-457` | absence from the reconcile sweep's session list `opencode/reconcile.rs:189-197` | Claude removal is event-driven and immediate. OpenCode removal waits up to one 60-second sweep (`opencode/mod.rs:50`). |
| Update latency | n/a | per hook event, immediate | SSE fast path for tool and execution events (`opencode/mod.rs:209-246`), plus a fixed 60-second reconcile sweep (`opencode/mod.rs:50`) | An OpenCode session whose only change is invisible to the SSE handler updates no faster than once a minute. |

## Every SessionSnapshot field, verbatim

All from `crates/dashboard/src/snapshot.rs`, struct declared at line 142.

| Field | Type | Line |
|---|---|---|
| `session_id` | `SessionId` | 143 |
| `project_id` | `ProjectId` | 144 |
| `parent_id` | `Option<SessionId>` | 148 |
| `attention` | `AttentionState` | 149 |
| `current_action` | `Option<String>` | 153 |
| `wire_title` | `Option<String>` | 155 |
| `final_assistant_text` | `Option<String>` | 161 |
| `last_user_prompt` | `Option<String>` | 166 |
| `files_touched` | `Vec<String>` | 169 |
| `recent_actions` | `Vec<String>` | 173 |
| `created_at` | `Timestamp` | 176 |
| `last_updated` | `Timestamp` | 183 |

Supporting types in the same file:

- `Timestamp(pub i64)`, epoch milliseconds, `snapshot.rs:24`
- `HarnessKind(pub &'static str)`, `snapshot.rs:50`
- `SessionId { harness: HarnessKind, native_id: String }`, `snapshot.rs:57-60`
- `ProjectId(PathBuf)`, `snapshot.rs:77`
- `AttentionState`, `snapshot.rs:124-135`, with `Running { turn_started: Timestamp }`, `NeedsYou { question: bool, turn_ended: Timestamp }`, `Idle { last_update: Timestamp }`

The only thing that crosses the adapter boundary is `SessionEvent`, `adapter.rs:25-32`: either `Snapshot(Box<SessionSnapshot>)` or `Gone(SessionId)`. There is no incremental update variant, so an adapter changing one field re-sends the whole snapshot.

## On the wire but not carried into the snapshot

Claude hook JSON:

- **Model name.** `SessionStart.model`, parsed at `claude/hook.rs:689`, dropped at `claude/state.rs:205`.
- **Agent type.** `agent_type` on `PreToolUse` `claude/hook.rs:274`, `PostToolUse` `:284`, `PostToolUseFailure` `:296`, `Stop` `:329`, `SubagentStart` `:338`, `SubagentStop` `:346`. Never read.
- **Error detail.** `PostToolUseFailure.error` and `.error_type` `claude/hook.rs:290-292`, `StopFailure.error_type` `claude/hook.rs:333`, `PermissionDenied.denial_reason` `claude/hook.rs:307`, `SubagentStop.stop_reason` `claude/hook.rs:347`. All dropped.
- **Tool results.** `PostToolUse.tool_response` `claude/hook.rs:280`. Never read.
- **Notification text.** `Notification.notification_message` `claude/hook.rs:322`. Only `notification_type` is read (`claude/state.rs:384`).
- **Elicitation detail.** `Elicitation.server_name` `claude/hook.rs:311` and `ElicitationResult.user_response` `claude/hook.rs:317`. Dropped.
- **Lifecycle reasons.** `SessionStart.source` `claude/hook.rs:260` shapes state but is not carried; `SessionEnd.reason` `claude/hook.rs:351` is ignored entirely.
- **Tool identity.** `tool_name` and `tool_use_id` are used internally for correlation and rendering but never cross the boundary, by design (`snapshot.rs:3-6`).
- **File paths.** `Edit` and `Write` `file_path` is inside `tool_input` and is already extracted for the action line (`claude/action_line.rs:93`), but is never accumulated into `files_touched`.
- **Transcript paths.** `transcript_path` and `agent_transcript_path` are on every hook payload and are deliberately never read or forwarded (`claude/hook.rs:76-78`). This is a privacy decision, not a gap.

OpenCode wire:

- **Cost and tokens.** `SessionInfo.cost` and `SessionInfo.tokens`, `opencode.rs:42-43`.
- **Assistant error.** `MessageError { type, message, status }` `opencode.rs:103-109` and the `latest_assistant_error` helper `opencode.rs:210`. Never called from the dashboard.
- **Project id and subpath.** `projectID` `opencode.rs:65` and `subpath` `opencode.rs:70`. `projectID` is deliberately unused for identity because it collides every non-git directory into a `"global"` bucket (`opencode.rs:60-63`).
- **Outcome string.** `SessionInfo.outcome` `opencode.rs:40` is read only as a boolean inside `is_running` (`opencode/reconcile.rs:43`); its value never reaches the snapshot.
- **Agent catalog.** `AgentInfo { name, description, hidden, model }` `opencode.rs:176-184` and `ModelInfo { id, providerID, name, enabled }` `opencode.rs:146-152`. The endpoints exist (`opencode.rs:601`, `:607`) and are unused by the dashboard.
- **Execution outcomes.** `session.execution.succeeded`, `.failed` and `.interrupted` are collapsed into a single refresh trigger at `opencode/mod.rs:241-243`, so success and failure are indistinguishable downstream.
- **Event sequence numbers.** `Event.seq` from `durable.seq` `sse.rs:27` and `sse.rs:89`. Decoded and never used by the adapter.

## The asymmetry that most constrains design

OpenCode has no structural blocked-on-user signal at all. Claude has five. Any UI that promises "waiting on permission" or "answering a question" can only be honest for Claude sessions; for OpenCode the same tile state means nothing more than "the turn stopped", with a text heuristic guessing whether the last message ended in a question.

The mirror-image asymmetry: title, files touched, cost and tokens exist only on the OpenCode wire, and only title is carried today.
