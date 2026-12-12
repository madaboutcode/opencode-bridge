# Agentgrid coordination — spike findings

Status: Main runtime and launch probes complete; focused OMP native-kill verification complete. This is an evidence summary, not a bus design or an implementation claim.

Execution plan: [plan](../2026-10-08-agentgrid-coordination-spikes.plan.md).
Functional requirements: [coordination spec](../../docs/specs/coordination.md).
Existing Claude transport: [reference](../../docs/internal/claude-messaging-reference.md).

## Questions and acceptance of evidence

| Spike | Decisive observation | Claude | OMP |
|---|---|---|---|
| Receipt during busy work | Receiver integration returns correlated acknowledgement and observed status before the blocking tool/subagent finishes | Live mod file-event receipt while Bash/native Agent active; receiver observations 22–195 ms in sampled runs | Live Unix receipt while Bash active: 1 ms; native child activity: 5 ms |
| Interrupt and kill | Recorded current-turn cancellation, corrected brief on surviving identity, and actual process/child state after termination | Interrupt then correction retained identity; SIGTERM parent and tracked tool absent after 1 s; immediate native-descendant termination not established | Main tool aborted and correction retained identity; async native child remained running after main abort; process/socket termination verified; SIGKILL of the parent while a native child's Bash was active ended parent, socket and child (child Bash had no OS process; external-binary descendants untested) |
| Launch selection | Requested and actually resolved harness-defined agent/model/account are distinguished | Custom root agent behavior and Haiku model verified; exact-account launch selector remains unknown | Codex model/root launch and task-definition discovery verified; requested OAuth entry 5 but post-turn active entry 2: strict selection not proven |
| Status and identity | Latest tool/subagent state and session identity remain attributable during blocking work and runtime changes; old observations are identifiable | Live tool/native-agent observations; resume stable, clear changed identity without another observed start marker | Live main/native-child observations; main idle flags miss direct user Bash; new/switch operations changed identities while socket stayed reachable |

A live event-handler acknowledgement establishes integration responsiveness only. It does not establish model read, prompt admission, task completion, durable delivery, or production authentication. A socket write alone does not establish receipt. Model replies cannot substitute for a receipt milestone. Simulated tests and generated declarations are labeled separately from live experiments.

## Reports

- [Claude report](claude/report.md): live mod receipt/status, native child activity, interrupt/correction, termination checks, resume/clear.
- [OMP report](omp/report.md): live Unix receipt/status, tool abort, asynchronous native child behavior, identity transitions, probe failure diagnosis.
- [Launch report](launch/report.md): custom agent/model selection, available task definitions, account discovery and requested/resolved mismatch.
- [OMP native-kill follow-up](omp-kill/report.md): live SIGKILL during active native-child Bash; no surviving process. Untested: external binaries run by child Bash, SIGTERM/graceful shutdown, `cancel_subagent`.

## Findings that affect design

1. **Receipt can be independent of a model reply.** Both installed runtimes handled integration events during actual tool/subagent activity. Claude used an external file request with a mod timer, not its raw native socket. OMP used an actual Unix socket in an extension. Claude's production IPC ingestion path still needs its own validation; neither probe establishes authentication or a finished bus.
2. **Interrupt completion is not child completion.** OMP's main abort returned while its async native child and child Bash were still running. Claude's interrupted-result check still found the tracked shell PID present; without a process-state sample this could be a terminating process or zombie. Status/control need to distinguish main, native child, and separately launched grid participant.
3. **Main idle/running flags are insufficient.** In OMP's direct RPC Bash test, main-agent idle/settled flags said idle while the user Bash remained active. Native children also have their own observations. Activity should include actual tool/child state and observation timestamps rather than a single main-loop flag.
4. **Session identity can change inside a running integration.** Claude clear changed its ID without an observed second session-start marker. OMP new/switch operations changed identity while the same endpoint continued responding. Initial registration cannot be treated as immutable for the process lifetime.
5. **Launch selection is runtime-specific.** Claude accepts a selected root agent. OMP root `--agent` was rejected even though its task catalog discovered the project agent. A task definition and a root session cannot be equated by a shared flag.
6. **Account choice needs requested-versus-observed reporting.** OMP safely lists multiple OAuth identities, but the session-local pin test started on entry 5 and ended with active metadata for entry 2. The causal trigger was not captured; source permits rerouting around unavailable accounts. Do not claim exact-account inference ownership from pin acceptance alone. Claude's tested root CLI did not provide a named-profile selector; other mechanisms remain unverified.

## Verified scope and remaining gaps

These spikes establish feasibility and specific limitations; they do not close every design detail. Remaining narrow verification needs include Claude's chosen production IPC adapter, hot reload and bus reconnect, persisted OMP model-session resume and directory-changing switches, exact-account execution, and exact control APIs/child-cancellation semantics. A native in-process child is not a separately launched grid session. Two separately addressed OMP test processes stayed independent when one was terminated, but a production grid parent-child control policy was not implemented or inferred.

The Claude receiving probe submits its prompt after writing the receipt; this illustrates why receipt is not a promise of later model consumption. The OMP receiving handler acknowledges after its next-turn message enqueue invocation returns; neither path waits for model-read or processing confirmation. These are compatible with the chosen receiving-integration receipt milestone, not evidence of identical prompt scheduling.

The two failed OpenCode-Go inference selections happened before tools ran and are provider/model availability results, not extension incapability. Probe setup failures (Claude hook manifest, OMP unknown native agent/subscription level, and restricted native `yield`) are documented separately; untested corrected scripts are not presented as verified experiments.

## Models and delegation

Main probes: three worker agents on `gpt-6.1-sol`; focused native-kill follow-up: a Claude Code `coder` worker (the Codex worker hit its usage limit before running). Disposable target runtimes: Claude `claude-sonnet-5-5` for activity/control, Claude `claude-haiku-5-5` for launch behavior, and OMP `openai-codex/gpt-6-sol`. Initial OMP `opencode-go/claude-haiku-5-5` and `opencode-go/qwen3.5-plus` attempts failed before tool execution. The earlier functional-spec review used the `ask_sol` role on `gpt-5.6-sol`, not a Sonnet/Haiku delegation role.

## Remaining product choices

Worktree/project grouping and omitted-account defaults remain product choices. Ambiguous-name and unsupported-selection policies are proposed design choices, not settled user restrictions. Spikes supply facts for those decisions but do not choose them.

## Integration checkpoints

The lead read all three reports and checked the saved evidence files parse (23 JSONL files / 609 records before native-kill follow-up). The lead checked the native-kill evidence directly: `get_subagents` shows the child running Bash 0.37 s before SIGKILL; exit and socket refusal follow. That structural check is not substituted for the live event evidence above. Reports record only test-owned process controls and isolated scratch paths, retained sanitized evidence, and no production/global configuration changes. Claude checks found all 11 tracked PIDs absent; OMP checked 6 tracked PIDs absent and socket refusal; launch processes exited/reaped. No claim is made about unobserved OS descendants.
