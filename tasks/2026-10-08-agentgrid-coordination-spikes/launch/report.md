# Launch selection spike

Checkpoint 2026-10-08: Read execution plan and coordination spec. Ownership is launch/ only; existing dirty changes preserved. No agents, global configuration changes, account switches, or busy/control probes. Account-default product choice remains undecided.

Evidence pending: bounded CLI discovery, source inspection, isolated harmless selected-agent/model launches. Credentials will not be read or captured. Source conclusions and installed-runtime observations will be reported separately.

Checkpoint 2026-10-08T04:21Z: Installed Claude 2.1.293, OMP 18.7.0. Scratch `/tmp/agentgrid-launch.ANHWQU` created by `mktemp -d`. Safe Claude auth metadata confirms claude.ai/max subscription; no email/account identifier or credential captured. OMP authenticated CLI catalog includes openai-codex models, but no anthropic entries. Cached source versions 18.2.6/18.2.11 are available and will be explicitly classified as older source, not proof of 18.7.0 behavior. `omp agents` is unpack-only; `claude agents` in this version lists/manages running sessions rather than providing a definitions catalog. All discovery processes exited and were reaped.

Checkpoint 2026-10-08T04:22Z: Claude custom agent accepted, catalog contains launch-probe, actual assistant model claude-haiku-5-5, one turn completed. Selected agent field absent; initial prompt also supplied marker, so behavioral identity not yet independently established. OMP root --agent rejected once with unknown flag (exit 2, before inference). A separate tools-disabled OMP root launch on openai-codex/gpt-6-sol returned the configured marker and actual assistant provider/model. No named task agent was launched. Account descriptor unavailable through attempted older ctx.modelRegistry surface; this is an instrumentation/version-boundary gap, not proof that installed OMP cannot report account identity. No timeouts or process control actions so far.

Checkpoint 2026-10-08T04:24Z: Independent Claude agent behavior established: user prompt contains no marker; selected custom agent's marker returned on claude-haiku-5-5 (session 603f0dca-0c09-4a22-bb35-0adf510a6199). Exact-tag upstream OMP v18.7.0 source reveals auth namespace refactor. Corrected installed-runtime extension safely queries oauth.accounts/identity and keys.describe only; finds two openai-codex OAuth account rows (2, 5), hashed identities, and active row 2 after the successful turn. ctx.agent returns main/Main/main/depth 0. Startup identity before any active row is a default display candidate, not proof of actual request account; post-turn active metadata is stronger. No credential getter/file read used. Source pin semantics do not guarantee no sibling fallback on hard unavailability/auth retry.

Checkpoint 2026-10-08T04:25Z: Session-local selection of existing OAuth row 5 accepted by sessions.pin, active identity 5 at session_start; after successful response, active identity is row 2. This is a LIVE VERIFIED requested/resolved metadata mismatch, not a pass for explicit account selection. Exact cause unresolved pending source diagnosis. No global auth switch or addition occurred. Claude --profile with --version short-circuits parsing and exits 0; actual print invocation rejects unknown option before inference. The version-only attempt does not prove support.

Checkpoint 2026-10-08T04:26Z: Installed OMP RPC get_state returns task tool catalog containing project-defined launch-probe, actual root model openai-codex/gpt-6-sol, same session id as extension startup, and root identity main/Main/main. No prompt or task invocation sent; stdin EOF exits cleanly. This diagnoses root --agent rejection as a CLI surface limitation with a discoverable task definition, not missing test setup. Exact-tag source inspection completed; account-pin mismatch causal trigger remains unresolved, but native selection explicitly permits routing around unavailable accounts. All tracked launch PIDs absent in explicit ps check; none required signals.

## Installed-runtime observations

| Question | Observation | Classification / evidence |
| --- | --- | --- |
| Claude root custom agent | --agents file + --agent launch-probe accepted; init agent catalog contains launch-probe. User prompt only “Return your configured marker.” Custom definition alone supplies LAUNCH_SELECTION_OK; reply contains it. | Live verified behavior, claude-agent-behavior.jsonl |
| Claude model resolution | Requested haiku, init and actual assistant model claude-haiku-5-5; one turn succeeds, distinct disposable session UUID. | Live verified, claude-agent-behavior.jsonl |
| Claude resolved agent field | init has no selected-agent field. Catalog membership and behavioral response are separate evidence; agent identity is not a returned structured field in this test. | Live observed omission, not universal API incapability |
| Claude provider/account | auth status metadata reports loggedIn true, claude.ai, firstParty, max. Stream apiKeySource none is compatible with subscription auth and is not “unauthenticated.” Exact request account identity not captured. | Live metadata verified; request account unresolved, discovery-0.jsonl |
| Claude profile | Actual print invocation with --profile rejected unknown option before inference. --version bypasses option validation, hence the earlier exit 0 is not support evidence. | Live unsupported root CLI option, claude-profile-rejection.jsonl; misleading version check retained in claude-profile-unsupported.jsonl |
| OMP root model/provider | Exact openai-codex/gpt-6-sol selector succeeds; assistant event confirms provider openai-codex and model gpt-6-sol, marker returned, stopReason stop. | Live verified, omp-live.jsonl and omp-account-metadata.jsonl |
| OMP root named agent | --agent launch-probe rejected once, unknown flag, exit 2 before inference. Existing custom definition is independently visible in installed task catalog. | Live unsupported root selector; setup diagnosed, omp-unsupported.jsonl and omp-rpc-catalog.jsonl |
| OMP task discovery | RPC get_state task tool catalog includes project .omp/agents/launch-probe.md. Root ctx.agent reports kind main, id Main, name main, depth 0. | Live discovery verified; named task execution not tested, omp-rpc-catalog.jsonl |
| OMP multiple accounts | Read-only oauth.accounts reports two openai-codex OAuth rows 2 and 5 with different hashed identity metadata. First successful observed turn ends with row 2 active. | Live safe metadata verified, omp-account-metadata.jsonl |
| OMP explicit session-local account selection | sessions.pin(row 5) accepted; startup reports row 5 active; successful turn ends with row 2 active. Same model/provider throughout. | Live selection mismatch, omp-account-pin.jsonl; not verified strict account selection |
| OMP named profile | --profile is documented installed CLI option; no named profile launched or created. | CLI surface verified, profile isolation semantics source-only |
| OMP authenticated model catalog | omp models --json --no-extensions yields provider/id/name entries for deepseek, google, google-antigravity, openai-codex, opencode-go. anthropic query empty. Catalog availability does not prove successful inference on every entry. | Live discovery verified, discovery-all.jsonl and discovery-1.jsonl |

Initial Claude launch supplied marker in both user prompt and agent definition, so claude-live.jsonl proves model completion and configuration acceptance only. The independent second launch establishes custom-agent behavior. Initial OMP identity extension used removed describeCredentialSource; corrected keys.describe/oauth.accounts/oauth.identity APIs returned metadata. That initial empty result was a probe-version mistake, not lack of runtime account support.

No mocks were used. These are installed-runtime CLI/extension/RPC observations. Native task-agent model execution and SDK embedding were not run, consistent with “no further agents.”

## Source and CLI findings (distinct from live inference)

Sources were inspected at 2026-10-08T04:23–04:26Z using bounded curl --max-time 12 against the upstream v18.7.0 tag. A matching version tag is source evidence, not proof of the installed binary build hash. Earlier cached 18.2.6/18.2.11 sources were discovery aids only and exposed the obsolete account API; final conclusions below use v18.7.0 sources.

- Claude installed help: --agent selects current-session agent and overrides the agent setting; --agents accepts JSON or, with print, a definition file; --model accepts aliases/full names. --setting-sources, --settings, --strict-mcp-config, --tools and --disable-slash-commands let this probe disable contextual integrations and tools while retaining configured subscription authentication. --bare explicitly disables OAuth/keychain and would invalidate this subscription test. See claude-help.jsonl.
- Claude auth login help offers claudeai/console/email/sso, but no named existing-account launch selector. Login is provisioning/switching auth, not a permitted substitute for selection; it was never invoked beyond help. No documented root --profile or same-provider account alias selector found. This does not rule out all SDK/mod/environment mechanisms. Existing auth/config files and keychain entries were not inspected. See claude-login-help.jsonl.
- Claude agents --help describes running/background session management in 2.1.293; it must not be assumed to enumerate harness definitions. Init agents lists names only. Full definition/model/provider discovery beyond the tested injected agent and resolved model remains a gap.
- OMP [task/discovery.ts](https://github.com/can1357/oh-my-pi/blob/v18.7.0/packages/coding-agent/src/task/discovery.ts#L78): discoverAgents combines project .omp/agents, user agent definitions, extension/plugin agents, and bundled definitions with documented precedence. Direct .claude/agents discovery is intentionally not the OMP contract. omp agents is an unpack command, not a root named-agent launcher.
- OMP [sdk.ts](https://github.com/can1357/oh-my-pi/blob/v18.7.0/packages/coding-agent/src/sdk.ts#L534): createAgentSession accepts model/modelPattern, authStorage/modelRegistry, systemPrompt and agentName/agentId. agentName is rule/identity scoping, not automatically “load a named task definition.” A host must explicitly compose discovery and definition/model/tool/prompt application, as native task execution does. SDK getApiKey seam permits operation-specific credential resolution; not live verified here.
- OMP [RPC mode](https://github.com/can1357/oh-my-pi/blob/v18.7.0/packages/coding-agent/src/modes/rpc/rpc-mode.ts#L2261): set_model and get_available_models exist. get_state includes session/model and tool schemas; get_subagents/steer_subagent/cancel_subagent are existing-child operations. The inspected command cases do not expose a root definition selector or named-account launch flag. Only get_state was exercised, with no busy/control commands.
- OMP [extension identity](https://github.com/can1357/oh-my-pi/blob/v18.7.0/packages/coding-agent/src/extensibility/extensions/types.ts#L467): ctx.agent names kind/id/name/depth/parentId. Installed root observation agrees. ctx.modelRegistry exposes runtime auth storage; version 18.7.0 refactored auth into namespaces.
- OMP [auth types](https://github.com/can1357/oh-my-pi/blob/v18.7.0/packages/ai/src/auth/types.ts#L1053): oauth.accounts and oauth.identity are safe read-only identity metadata surfaces; no refresh/ranking or credential bytes. keys.describe is informational, unsuitable as a machine account selector. Evidence hashes identity slices rather than printing emails/account IDs.
- OMP [sessions.pin](https://github.com/can1357/oh-my-pi/blob/v18.7.0/packages/ai/src/auth/types.ts#L1091) and [affinity implementation](https://github.com/can1357/oh-my-pi/blob/v18.7.0/packages/ai/src/auth/affinity.ts#L268): pins durable credential row id within a session; explicit pins resist ranking/reserve eviction, but hard unavailability/auth retry may route around them. A true return validates a stored OAuth row and records affinity, not successful request ownership.
- OMP [selection implementation](https://github.com/can1357/oh-my-pi/blob/v18.7.0/packages/ai/src/auth/select.ts#L510): request selection evaluates blocks, refreshability, provider plan requirements and usage/policy; can re-rank despite an unavailable/plan-constrained preference. This supplies possible runtime explanations for row 5 → row 2. No error/usage/entitlement diagnostic was captured for row 5, so choosing one cause would be speculative. No raw provider/debug logs or token material were collected.
- OMP [oauth.accessById](https://github.com/can1357/oh-my-pi/blob/v18.7.0/packages/ai/src/auth/oauth.ts#L285) is documented to resolve only a durable row without ranking/rotation/sibling fallback. It returns access material, so it was deliberately not called or logged. Whether an embedding can wire this seam to ordinary inference with an exact-account failure result is source-supported but not live verified.
- OMP [profile directories](https://github.com/can1357/oh-my-pi/blob/v18.7.0/packages/utils/src/dirs.ts#L119): named profile selects ~/.omp/profiles/<name>/agent and associated state/cache roots; a named profile ignores default agent-dir override. It is broader isolation than selecting an account inside one provider pool.
- OMP [profile alias](https://github.com/can1357/oh-my-pi/blob/v18.7.0/packages/coding-agent/src/cli/profile-alias.ts#L299) is a shell wrapper passing --profile=<name>, written into shell configuration. No alias was created; it is not an account alias within one provider.
- OMP [auth discovery](https://github.com/can1357/oh-my-pi/blob/v18.7.0/packages/ai/src/auth-broker/discover.ts#L332): broker environment overrides profile config; without configured broker, local store uses selected agentDir. A fresh profile does not delete/empty existing default auth; it uses a different local store, potentially without existing accounts. Environment provider credentials or broker overrides can remain usable. Therefore “--profile empties auth” is inaccurate as a general statement; existing-auth inheritance and actual fresh-profile availability remain untested. No profiles or accounts were added.

## Reproduction and bounds

All model calls used existing configured subscriptions, disposable cwd, no resume/continue, no tools, no task calls, no persistence, and simple marker-only work. No account/model fallback flag was supplied. External deadlines: Claude 45 seconds, OMP 40 seconds plus native --max-time 30s; RPC 15 seconds plus native 10s. Failed root selectors were not retried with account fallback. Polls were one second. Discovery/help/source queries had 10–20-second process or curl deadlines.

probe.py records UTC timestamp, exact argv, cwd, tracked pid, exit and timeout status. It never reads auth/config files; only sanitized CLI metadata/events leave process memory. Ordinary CLI subscription/token management remains runtime-owned. Raw stderr/provider errors are discarded; only fixed diagnostic labels and byte counts are saved. Full help is safe catalog text. The marker flag is substring detection of assistant content, not a full verbatim transcript.

Artifacts preserve the exact harness definitions and extension: claude-agent.json, omp-agent.md, identity.ts. The extension only queries safe metadata and optionally pins an explicitly requested existing row within its disposable session.

Example isolated setup (create these files with apply_patch using the supplied artifacts):

```sh
launch_scratch=$(mktemp -d /tmp/agentgrid-launch.XXXXXX)
# Place claude-agent.json and identity.ts in launch_scratch;
# place omp-agent.md at launch_scratch/.omp/agents/launch-probe.md.
cd "$launch_scratch"
timeout 45 claude -p 'Return your configured marker.' \
  --agent launch-probe --agents "$launch_scratch/claude-agent.json" --model haiku \
  --tools '' --disable-slash-commands --strict-mcp-config \
  --mcp-config '{"mcpServers":{}}' --settings '{"disableAllHooks":true}' \
  --setting-sources '' --no-session-persistence --output-format stream-json --verbose
timeout 40 omp -p 'Return your configured marker.' \
  --model openai-codex/gpt-6-sol \
  --system-prompt 'Reply exactly LAUNCH_SELECTION_OK. Do not use tools or spawn agents.' \
  --no-tools --no-extensions -e "$launch_scratch/identity.ts" \
  --no-skills --no-rules --no-lsp --no-title --no-session \
  --thinking minimal --max-time 30s --mode json
```

For sanitized evidence, invoke the repository probe.py with cwd, JSON argv, deadline seconds, and kind live/rpc/models/auth/help, as the evidence argv documents. The commands above show runtime invocation; raw JSON stdout should be processed through probe.py before retaining evidence. For session-local account pin reproduction, prefix the OMP probe runner with AGENTGRID_LAUNCH_ACCOUNT_ROW=<existing metadata credentialId>; row ids 2/5 are machine-local, not portable account names. Do not add/switch global accounts or invent a fallback on failure.

Unsupported OMP invocation is recorded exactly in omp-unsupported.jsonl. CLI root --agent fails even though project task catalog discovers the definition. Unsupported Claude --profile is recorded in claude-profile-rejection.jsonl. RPC probe sends only {"id":"launch-catalog","type":"get_state"} then closes stdin; no model call or task agent spawn.

## Gaps and implications for launch design

Resolved model/provider can be reported from runtime events on both tested paths. Claude named root agent has behavioral confirmation but lacks a returned selected-agent field here. OMP root sessions and task agents require different contracts; an arbitrary root CLI --agent cannot be assumed. The installed task catalog is discoverable without running a task, while SDK/native task execution remains source-only.

OMP can discover multiple accounts without credentials, but a session pin is not proof of strict account execution. The live row mismatch and source fallback semantics must be reflected in requested-versus-resolved identity reporting. Exact-account no-fallback inference through an SDK seam remains an explicit verification gap, not a blanket runtime incapability. Claude existing-account alias selection/discovery remains unknown beyond subscription auth status and unsupported --profile CLI.

No account-default product choice is made. No production bus, account provisioning, speculative permissions, listeners, plugins or global configuration changes were introduced.

## Resource cleanup

Tracked inference/negative/RPC runtime PIDs: 64481, 66796, 67463, 73757, 73794, 77049, 77078, 77686, 82107. All exited naturally and were reaped. Explicit ps -p check returned no rows at 2026-10-08T04:26Z. Discovery processes also exited/reaped, including 62940/62941, 63856 and help captures. No SIGTERM/SIGKILL was needed, no user session/process was touched, and no descendants were deliberately started by tools/tasks. This check does not claim arbitrary runtime daemon cleanup.

Scratch /tmp/agentgrid-launch.ANHWQU retained with nonsecret test definitions/extension only; no deletion. Repository edits confined to this launch directory. Shared dirty worktree preserved.

Final checkpoint 2026-10-08T04:28:56Z: No further account selections or model calls after the row 5 probe. Bounded source diagnosis supports possible routing conditions only; exact mismatch cause remains unresolved. All saved JSONL artifacts parse and probe.py compiles. Repeated explicit tracked-PID check returned no processes. Native named task-agent execution left to the other worker; this report claims discovery only. Final artifacts confined to launch/.
