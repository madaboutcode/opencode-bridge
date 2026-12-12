# Existing Claude Code inter-session delivery reference

Source inspection: 2026-10-08. This describes the existing bridge and relevant generated Claude Code declarations as reference material for a separate local Agentgrid bus. It does not specify that bus.

## Evidence boundaries

- **Verified source behavior** means a path implemented in this checkout. It establishes what the bridge attempts, not what an external Claude Code receiver actually does.
- **Documented behavior** means a claim in [SPEC.md §2](../../SPEC.md#2-mcp-client-callback-protocol) or the generated mod declarations. Those are contracts/comments, not inspected receiver implementation or fresh runtime evidence.
- **Unverified runtime guarantees** include receiver authentication enforcement, queue persistence, model consumption, ordering across connections, and scheduling. No sessions were started, messages sent, authentication files read, or live experiments run for this reference.

The important boundary: this repository implements a completion sender to the launching Claude Code session. It does not implement Claude Code's socket listener, session-address discovery service, inbox, or receive hooks. Its raw socket callback is also not a call to the mod API's `session.send`.

## Socket and token discovery

[SPEC.md:103](../../SPEC.md#L103) says Claude Code exports `CLAUDE_CODE_MESSAGING_SOCKET` and optional `CLAUDE_CODE_MESSAGING_TOKEN` to the MCP servers it spawns. [Notifier::from_env:16](../../crates/opencode-bridge/src/notify.rs#L16) reads those two environment values once; missing, non-Unicode, or exactly empty values become `None`. Whitespace is not trimmed. There is no directory scan, token-file lookup, session-id lookup, refresh, or later credential rotation in the notifier.

[Startup:76](../../crates/opencode-bridge/src/main.rs#L76) constructs one notifier after opencode discovery and its health check. A socket alone enables callbacks; a token alone does not. Missing socket makes `notify()` silently return. Missing token with a configured socket still attempts a message without an auth frame. This proves optionality in the sender, not that a particular receiver allows unauthenticated delivery.

The target is the single inherited socket for this bridge process, not a recipient chosen per task. Socket creation, permissions, ownership, token minting/lifetime, and environment inheritance on the Claude Code side are not implemented here. The AF_UNIX transport is Unix-specific ([SPEC.md:133](../../SPEC.md#L133)).

`derive_origin()` independently reads the socket variable to produce a correlation label: numeric filename stem when available, otherwise a `DefaultHasher` hash of the path; absent/empty socket falls back to `noproc<bridge-pid>` ([main.rs:118](../../crates/opencode-bridge/src/main.rs#L118)). The spec calls the fallback random; source uses a PID. The illustrative PID-shaped socket path in the spec is not a verified path naming convention or identity guarantee.

## Frames and observable outcome

Each notification opens a fresh `UnixStream`, optionally sends auth, sends the message, shuts down the write side, and drops the stream ([notify.rs:47](../../crates/opencode-bridge/src/notify.rs#L47)). The wire shape is newline-delimited JSON, not MCP JSON-RPC or SSE:

```json
{"type":"auth","token":"<TOKEN>"}
{"type":"user","message":{"role":"user","content":"<text>"}}
```

The auth line is omitted when no token was inherited. Each serialized JSON value is followed by a literal newline using two `write_all` calls ([notify.rs:66](../../crates/opencode-bridge/src/notify.rs#L66)). Embedded text newlines are JSON-escaped. Key order is not a protocol requirement; stream writes do not imply matching receiver read boundaries. There is no message ID, recipient ID, sender identity, turn ID, timestamp, version, or deduplication key in these frames.

**There is no acknowledgement read.** The sender never reads the socket, waits for auth acceptance, parses a receiver response, or observes queue admission. It writes the user frame immediately after auth. The debug log `delivered CC callback` means only that connect, writes, and shutdown returned successfully ([notify.rs:37](../../crates/opencode-bridge/src/notify.rs#L37)). It cannot prove auth success, valid parsing, enqueueing, transcript storage, model read, or a completed receiver turn. Conversely, a write/shutdown failure can occur after some bytes were received; it is not proof that nothing was queued.

The notifier has no explicit connect/write/shutdown deadline. SPEC's claim that the server drops connections without a full line within a timeout is receiver-side documentation ([SPEC.md:120](../../SPEC.md#L120)), not an implemented sender deadline. A slow/stuck socket operation can hold the completion handler after its registry claim and result recording, delaying that consumer's subsequent work.

## From dispatched work to callback

1. `opencode_task` defaults to `wait=false`, `notify=true`. A new opencode session gets a tagged title; the bridge registers its ID before posting the prompt. Followups re-arm a tracked entry or register an explicitly supplied foreign session before prompting ([tools.rs:259](../../crates/opencode-bridge/src/tools.rs#L259)). Registration establishes local notification interest, not exclusive ownership of the server session.
2. An async call returns `{session_id, status:"running"}` after the prompt request succeeds ([tools.rs:409](../../crates/opencode-bridge/src/tools.rs#L409)). This is dispatch status, not a terminal outcome or a callback receipt; fast work may already have finished by return time.
3. The global SSE consumer reacts only to `session.execution.succeeded`, `.failed`, or `.interrupted` with a session ID. Other event families/suffixes and missing IDs do not complete work ([sse.rs:141](../../crates/opencode-bridge/src/sse.rs#L141), [registry.rs:35](../../crates/opencode-bridge/src/registry.rs#L35)). Terminal events for untracked sessions cannot claim a notification.
4. `complete_session` atomically claims the session notification slot **before** fetching output. It fetches the latest assistant text/error, records terminal status and text in the registry, then attempts the callback only if the claimed entry has `notify=true` ([sse.rs:193](../../crates/opencode-bridge/src/sse.rs#L193)). Failed output fetch logs a warning and proceeds with an empty `FinalTurn`; status still becomes terminal. There is no automatic body-fetch retry after that completion.
5. Callback content is `opencode session <id> finished (<outcome>): <text>`, preferring any `Some(text)` over error, otherwise error, otherwise a no-output note. An empty `Some("")` still wins over error. Text/error body is capped at 3,000 UTF-8 bytes without splitting a character, with a retrieval hint appended; the prefix and hint make the whole callback larger than 3,000 bytes ([sse.rs:234](../../crates/opencode-bridge/src/sse.rs#L234), [sse.rs:258](../../crates/opencode-bridge/src/sse.rs#L258)).

The claim's `notified` name and comments should not be read as a delivery receipt. Source sets it before the attempt and even when `notify=false` ([registry.rs:167](../../crates/opencode-bridge/src/registry.rs#L167)). It suppresses competing completion paths within this process since the last re-arm, not duplicate delivery at the recipient.

`final_turn()` selects the assistant message with maximal `time.created` and concatenates its text parts, ignoring reasoning; error is taken from the same latest assistant selection ([opencode.rs:281](../../crates/opencode-client/src/opencode.rs#L281), [opencode.rs:821](../../crates/opencode-client/src/opencode.rs#L821)). It does not fetch by the terminal event's turn ID. Another turn on the same server session can therefore affect which output is reported.

## Queue admission, model read, and scheduling

These outcomes are distinct:

| Surface | What the available evidence establishes | What it does not establish |
| --- | --- | --- |
| Raw bridge socket `Ok(())` | Successful local connect/write/shutdown operations | Auth acceptance, queued delivery, model read |
| Mod `session.send` result `isDelivered:true` | Declaration says queued at recipient inbox/socket or remote server | Read by model or completed turn |
| Mod `session.receive` result `{text}` | Declaration says delivery queued by the receive chain | Model consumption or response |
| Mod `prompt.submit` result | Declaration says entered/started or queued behind running turn | Turn completion; declaration points to `turn.complete` |

The local [SPEC.md:125](../../SPEC.md#L125) says callbacks queue while the Claude Code session is busy and surface/trigger a turn only when idle. That is documented behavior, not observable from the sender code. It must not be elevated to a version-independent scheduling guarantee: the generated declarations say a queued peer delivery can reach the model **inside a running turn** (`PromptSubmitInput.turnId`, lines 9013–9018), while a plugin's own `$.prompt.submit` runs once idle (lines 8950–8955). These statements may describe different paths/builds. This inspection cannot reconcile them for this raw socket frame on the installed receiver.

Receive hooks can rewrite the text or return `{consumed: reason}` without `next`, in which case the declaration says it is not queued, not written to the transcript, and never reaches the model. A prompt hook can likewise drop a submission. Queue/send success is consequently not an end-to-end processing promise, and the raw notifier has no visibility into these hooks.

The `delivery:"queue"|"steer"` argument on `opencode_task` is a **southbound opencode followup policy**, sent in the HTTP prompt body; it is not a Claude Code inbox mode. Source forwards it, defaulting to `queue`; the tool/spec descriptions say queue waits for the current turn and steer interrupts ([tools.rs:274](../../crates/opencode-bridge/src/tools.rs#L274), [opencode.rs:641](../../crates/opencode-client/src/opencode.rs#L641)). The Claude Code callback has no corresponding option.

## Failure, retries, and recovery

| Failure/boundary | Implemented policy |
| --- | --- |
| Socket missing | Notification disabled; work/result paths remain available |
| Socket connect/write/shutdown fails | Warn and drop; no retry, outbox, claim release, or caller-visible error from `notify()` |
| Terminal SSE event missed | Reconcile locally tracked running IDs on every connection and independent 60-second sweep |
| Reconcile fetch fails | Log and try on a later sweep; unknown outcome stays running |
| SSE transport fails | Error backoff starts at 500 ms, doubles to 30 s; normal stream closure resets backoff and immediately reconnects |
| Malformed SSE event | Log/skip that frame; sweep can later discover terminal state |
| Final output fetch fails during async completion | Store terminal status with no text; attempt a bodyless callback; no later completion/body retry |
| Prompt request fails | New registration removed; previously tracked followup state restored; newly created server session left in place |
| Bridge exits/restarts | In-memory registry/claims lost; no automatic callback replay/re-registration |

See [notifier policy:31](../../crates/opencode-bridge/src/notify.rs#L31), [reconnect/sweep:29](../../crates/opencode-bridge/src/sse.rs#L29), [reconciliation:103](../../crates/opencode-bridge/src/sse.rs#L103), and [prompt rollback:317](../../crates/opencode-bridge/src/tools.rs#L317).

The SSE timeout is 60 seconds without bytes, and sweeps use a 60-second ticker with delayed missed ticks. SPEC's “≤60s delay” ([SPEC.md:407](../../SPEC.md#L407)) is an intended backstop cadence, not a hard delivery SLA: network requests, sequential sweeps, blocked notification writes, process death, and continued errors can extend it. Reconciliation considers `outcome` presence alone; unlike session detail, it does not compare idle/updated timestamps. Correct association with the pending turn depends on server state freshness.

**Completion recovery is not message-delivery recovery.** Once `complete_session` claims and sets a terminal result, the claim stays taken even if the socket send fails. Sweeps enumerate only registry entries still marked running. There is no retry-loop against a dead Claude Code socket, as [SPEC.md:445](../../SPEC.md#L445) explicitly requests.

The registry retains `last_text`, but current tools do not return that cache as a fallback: list mode emits tracked metadata/status, not `last_text`; `opencode_sessions(session_id=...)` fetches the server's session and latest messages anew ([tools.rs:527](../../crates/opencode-bridge/src/tools.rs#L527), [tools.rs:564](../../crates/opencode-bridge/src/tools.rs#L564)). This qualifies the spec's “keep last_text so opencode_sessions still works” claim: manual recovery depends on a reachable opencode server with retained data. It recovers the result, not proof of callback receipt, and later turns can replace the latest output.

Opencode HTTP credential repair is separate: on retryable connection failure or 401, the client re-pairs once and retries the request ([opencode.rs:541](../../crates/opencode-client/src/opencode.rs#L541)). It does not refresh the Claude Code socket/token or replay notifications. This inspection read code only and did not execute pairing.

## Synchronous calls and caller lifecycle

For `wait=true`, a RAII notification claim is taken before prompting. SSE/sweeps cannot report while that claim is held. The wait is capped by a fixed 240-second constant; success fetches output/outcome, stores the result, commits the claim, and returns inline instead of sending a callback ([tools.rs:430](../../crates/opencode-bridge/src/tools.rs#L430)). Commit occurs before the MCP response is written, so it does not guarantee the caller received the inline result.

Timeout, wait/fetch errors, or dropping an uncommitted guard releases the claim and forces `notify=true`, even if the original call requested `notify=false` ([registry.rs:224](../../crates/opencode-bridge/src/registry.rs#L224)). The next terminal event or sweep can then report, provided the bridge remains alive and tracked state remains running. A failed followup restores the prior snapshot before dropping its guard; drop can change that restored entry's notification flags. The implementation's rollback comment treats this as harmless for a dormant prior turn, which is not a universal concurrency guarantee.

The spec describes guard drop on MCP cancellation, but [mcp.rs:92](../../crates/opencode-bridge/src/mcp.rs#L92) has no cancellation-notification handler or request-to-task cancellation map. Each request is spawned independently; unknown methods are rejected. The guard is cancellation-safe **if its future is dropped**; source does not establish that a Claude Code tool timeout actually drops that future. Killing the whole process does not leave a surviving sweep to recover it.

The bridge's lifetime follows its MCP stdio service ([main.rs:103](../../crates/opencode-bridge/src/main.rs#L103)). On stdin EOF/read error, it waits for outstanding request senders and the stdout writer, so EOF need not immediately terminate an in-flight synchronous call ([mcp.rs:30](../../crates/opencode-bridge/src/mcp.rs#L30)). SSE and sweep are spawned without shutdown joins; when `run`/`main` returns, the Tokio runtime stops them. Async dispatched work on the separate opencode server can outlive the bridge, but this callback machinery cannot. A dead launching Claude Code session also leaves the notifier with an obsolete endpoint; there is no reconnect-to-a-resumed-session mechanism.

After restart, list mode matches server titles `cc-bridge:<origin>:` for rediscovery but never inserts those matches into the registry or auto-notifies. Explicit followup re-registers interest for new work ([tools.rs:552](../../crates/opencode-bridge/src/tools.rs#L552)). Prompt metadata carries `{origin:"cc-bridge:<origin>", bridge:true}`, but current list mode does not inspect that metadata. Renaming away the title prefix loses automatic title rediscovery; restamping prompt metadata does not restore the title filter.

## Attribution and security limits

The notifier writes a token value without logging the auth frame or body; normal callback logs record byte length or errors. No token values are reproduced here. Sender code does not validate socket owner/mode, authenticate the receiving process, check Unix peer credentials, or establish token scope. Filesystem protection, listener checks, same-user trust boundaries, and rejection behavior are unverified receiver responsibilities.

The raw user frame does not identify an authenticated producer. `opencode session <id>` inside content is ordinary text, not a protected attribution field. Neither session title/metadata nor PID/path-derived origin is a capability. The live registry controls which terminal events this process handles, and the notifier always uses this process's inherited endpoint ([registry.rs:161](../../crates/opencode-bridge/src/registry.rs#L161)). PID reuse can mislabel rediscovered entries, without itself causing automatic notification; a wrong/reused configured endpoint is outside that label-only protection.

Claims are per **session**, with no turn generation or server-side exclusive ownership. Re-arming permits another notification but also permits races between overlapping followups, sync waits, previous terminal events, and another actor using the same opencode session. Two bridges explicitly following one session may both report its events. The spec acknowledges mixed wait/async races and foreign turns on owned sessions ([SPEC.md:515](../../SPEC.md#L515)); source supports these limitations. Child events are ignored unless the child ID was explicitly registered. The spec's observed parent-waits-for-child behavior is a historical observation, not established by this sender's filter.

Generated mod declarations distinguish engine-pinned send origin from receive-side claims: a received plugin name on a same-user peer channel is “as the sender says” and must not key a guard. Mailbox `isVerified` means the current harness wrote the entry itself; external file writers can yield unverified teammate names. These richer mod fields are not present in the bridge's two raw frames and must not be assumed to be synthesized or verified for them.

## Generated mod declaration reference (read-only)

Inspected file: `/Users/ajeesh/projects/biztier/.claude/skills/master-control/mod/.claude-plugin/types/claude-code/index.d.ts`. It is outside this repository; the relative links below are workspace-specific, not portable repository documentation links. Declarations describe an API contract, not the underlying socket protocol or evidence that this bridge uses it.

| Declaration | Documented contract |
| --- | --- |
| [SessionSendAddress, lines 11426–11450](../../../../biztier/.claude/skills/master-control/mod/.claude-plugin/types/claude-code/index.d.ts#L11426) | Session/agent ID addressing; non-running session not delivered to; finished subagent can be resumed with a message |
| [SessionSendInput/Origin, lines 11470–11527](../../../../biztier/.claude/skills/master-control/mod/.claude-plugin/types/claude-code/index.d.ts#L11470) | Engine pins sender origin/agent axis; hooks may rewrite text/address |
| [SessionSendResult, lines 11530–11560](../../../../biztier/.claude/skills/master-control/mod/.claude-plugin/types/claude-code/index.d.ts#L11530) | `isDelivered:true` means queued, never read; false carries refusal/absence reason |
| [SessionReceiveInput/Origin, lines 11255–11349](../../../../biztier/.claude/skills/master-control/mod/.claude-plugin/types/claude-code/index.d.ts#L11255) | Sanitized inbound delivery before queueing; attribution and mailbox verification limits |
| [SessionReceiveResult, lines 11352–11376](../../../../biztier/.claude/skills/master-control/mod/.claude-plugin/types/claude-code/index.d.ts#L11352) | `next` resolves on queueing; hook consumption can prevent transcript/model delivery |
| [PromptSubmitArgs/Input/Result, lines 8950–9068](../../../../biztier/.claude/skills/master-control/mod/.claude-plugin/types/claude-code/index.d.ts#L8950) | Plugin prompt waits for idle; peer delivery may enter a running turn; submission result does not wait for completion |

No conclusion here relies on importing these declarations, invoking the mod, or inspecting auth/discovery files. In particular, the declaration's `isDelivered` boolean is not an acknowledgement the raw Rust notifier reads.

## What to reuse as reference, and what not to reuse

Useful existing practices are explicit optional callback configuration, a narrow newline-framed transport adapter, result recording before best-effort notification, separation of authoritative work outcome from notifications, register-before-dispatch ordering, competing-path claims, RAII cleanup of fallible waits, reconciliation for missed completion events, and bounded notification bodies with an explicit full-result retrieval path. These are patterns to evaluate, not guarantees transferable unchanged.

Do not reuse `delivered`/`notified` as proof of queue admission or read; socket/PID-derived origin or editable title tags as authorization; a single per-session boolean as per-message/per-turn deduplication; spec idle-only scheduling as a universal runtime contract; the 60-second sweep as a hard SLA; server result rediscovery as durable notification replay; or inherited Claude Code endpoints as a general local routing/discovery system. This implementation supplies no persistent outbox, receiver receipt protocol, read acknowledgement, retryable delivery state, ordering guarantee across producers, or independent delivery service lifetime. Any need for those belongs to the separate Agentgrid requirements/design work, not to a claim that this channel already provides them.
