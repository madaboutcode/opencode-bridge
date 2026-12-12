# Agentgrid coordination — product brief

Date: 2026-10-08
Status: Brief captured from Ajeesh's description. A [functional specification draft](specs/coordination.md) now records the requirements; technical design remains to be developed.

## Problem and motivation

Ajeesh uses Claude Code and oh-my-pi (OMP), with access to different models through multiple subscriptions. He wants those agents to work together without manually carrying tasks, messages, and results between sessions. Claude Code's cross-session messaging is the reference experience: agents should be able to communicate and coordinate as collaborators.

## Product intent

Extend the Agentgrid concept with a shared coordination capability through which agents can discover collaborators, launch agents, delegate work, exchange messages, and report progress across runtimes. Claude Code and OMP are the initial runtimes. Supporting other runtimes is a longer-term direction, not an initial delivery commitment.

Agentgrid should also make the resulting activity visible, so Ajeesh can understand what agents and subagents are doing and how their work relates.

## Intended capabilities

- A Claude Code agent can launch an OMP agent and assign work; an OMP agent can launch a Claude Code agent and assign work.
- Agents can exchange messages across runtime boundaries, ask for updates, and share progress and results.
- Both sessions started by Ajeesh and sessions launched through Agentgrid can participate, launch collaborators, and communicate. Messaging does not require a parent-child relationship between sessions.
- Agents can delegate to collaborators using models suited to the work, making use of Ajeesh's existing subscriptions.
- Launching a collaborator supports selecting a particular agent definition offered by the chosen harness, not just selecting Claude Code or OMP as the runtime.
- Support multiple accounts, including multiple accounts for the same provider. Account choice is part of the desired launch flexibility alongside runtime, harness-defined agent, provider, and model selection. Exact combinations supported by each harness need verification.
- Ajeesh can monitor agents, subagents, their relationships, and their activity through Agentgrid.
- Coordination can support ongoing work across multiple sessions, rather than only a single request and response.
- The product specification covers agent spawning, interrupt, kill, and status updates alongside messaging.

## Collaboration model

Messages are the primary way participating agents communicate: assigning work, asking questions, sharing relevant information, and reporting progress or results. Agentgrid also needs explicit capabilities for spawning agents, controlling their lifecycle, and observing status. The exact boundary between message-based requests and lifecycle/status operations remains to be specified; no additional control operation is assumed merely from the phrase "controlling agents."

## Initial lifecycle and status scope

Ajeesh agreed to launch, list/status, interrupt, and kill as the initial lifecycle scope, with follow-up work communicated through messages. Interrupt stops current work while keeping the session available so the caller can send a corrected brief. Kill terminates the running session/process; this does not imply deleting its transcript or files.

The motivating interrupt case is an incorrect brief: the collaborator starts work in the wrong direction, the caller interrupts it, and sends new instructions to redirect the same session. The technical specification must define interrupt completion and ordering relative to the corrected message, what happens to active tools and subagents for each operation, and which sessions the integration can actually control. Do not imply that interruption undoes work already performed.

Do not limit interrupt or kill authority to sessions the caller launched. Participating agents may target other participating sessions, including those opened by Ajeesh, subject to the harness's actual control capabilities. Ajeesh rejected speculative restrictions based on hypothetical agent misbehavior: additional restrictions should have a concrete reason supported by observed behavior. This does not remove the basic authentication and local endpoint protection requested for the bus.

Status must give callers basic operational context: whether the session is working, which tool calls are active, whether subagents are running, and whether the session is waiting on a tool or agent where the harness exposes that information. Unknown activity must remain unknown rather than inferred to be idle or stuck.

The motivating case is a session occupied with a synchronous tool call or waiting for another agent: a delayed conversational reply should not lead the caller to assume it is stuck and kill/restart it. Status inspection should be available through the integration without requiring the busy model to compose a reply. The specification must state how fresh the observation is and what is reported when current state is unavailable. Lack of a reply alone is not evidence of a hung session; lifecycle decisions should use the observed state.

The receiving integration acknowledges message receipt with its latest activity observation, so the sender can distinguish successful receipt from a busy recipient. Whether each harness can produce this acknowledgement during synchronous work still needs verification; it does not wait for a model reply.

## Launch flexibility and terminology

In this brief, a harness is the runtime such as Claude Code or OMP. A harness-defined agent is an agent configuration available inside that runtime. A participating session is a running collaborator on the grid. These are distinct: selecting a harness should not prevent selecting one of its available agent definitions.

Ajeesh wants flexibility to select the harness-defined agent and account used for work, as well as the runtime and model. He reports that OMP supports multiple accounts for a provider; the integration capabilities still need verification. This requirement does not settle account provisioning, credential storage, automatic account selection, or failover behavior.

## Project organization and addressing

Group sessions by project, associated with their project directories. Ajeesh suggested a tree organization for projects, sessions, and spawned agents; the exact representation remains open.

Agent discovery and addressing should use the current project as the default context. A request such as "talk to executor" should not accidentally select an agent belonging to another project. Cross-project collaboration must still be possible when explicitly targeted; project grouping is not intended as a prohibition on communication across projects.

The semantics of agent names, roles, ambiguous matches, and project identity remain to be specified. In particular, whether separate directories or worktrees belong to the same project is not yet decided.

## Example experience

Ajeesh discusses a task with a Claude Code session. That agent uses Agentgrid to launch an OMP collaborator with a suitable model and gives it a bounded piece of work. The OMP agent can ask the Claude agent a question, report progress, and return its result. The same collaboration can start from OMP and delegate to Claude Code. Ajeesh can see the participating agents and their activity in Agentgrid.

This example illustrates the desired experience; it does not define message delivery timing, permissions, or task lifecycle rules.

## Scope boundaries

- Leave the existing OpenCode MCP bridge alone; this is a separate coordination capability.
- Preserve the existing dashboard integration/plugin. The new coordination integrations should expose session activity and live running status for the Agentgrid dashboard to consume. The exact dashboard changes remain to be specified.
- Start with Claude Code and OMP interoperability.
- Coordination is purely local to one machine. No network listener or remote-agent connectivity is wanted for this effort, including a localhost TCP listener. Local IPC is the intended transport direction.
- Do not build master control in this effort. A future master-control session could use this capability to manage long-running work while Ajeesh interacts with that one session.

## Integration direction

Ajeesh selected a Claude Code mod and an OMP plugin/extension as the integration direction. Each should expose the common Agentgrid tools, receive incoming coordination messages, and publish session activity and status for dashboard visibility. An MCP server is not required merely to expose tools in Claude: its mods API documents direct tool registration.

References checked on 2026-10-08: [Claude mods API reference](https://code.claude.com/docs/en/plugins/mods/reference) and [OMP extension documentation](https://github.com/can1357/oh-my-pi/blob/main/docs/extensions.md). Local installed versions are Claude Code 2.1.293 and OMP 18.7.0. End-to-end tool calls, incoming message handling, and status publication have not yet been tested for this integration.

The shared coordination bus and exact delivery/lifecycle semantics still need technical design. Do not infer a lack of protocol notifications in MCP from this choice; the desired capability is incoming messages becoming actionable in the agent session.

## Unified messaging experience

All communication between participating grid sessions should use one Agentgrid messaging interface, whether the destination is Claude Code or OMP. This includes Claude-to-Claude and OMP-to-OMP communication. Agents should not have to choose a messaging bus based on the destination's harness.

Provide Agentgrid tools or commands through an MCP or plugin/extension, with instructions directing participating agents to use them for delegation and messaging instead of native subagent and messaging tools. Native tools may remain available in the initial version. Hiding, disabling, or redirecting them is optional later work and is not a prerequisite for this capability.

Study Claude Code's existing messaging behavior as inspiration for the shared bus. Any reuse of its inbox as an internal delivery mechanism must remain behind the common interface. The delivery mechanism is not yet chosen, and successful socket writes alone do not prove agent receipt or response.

## Questions for the product specification

- What does receiving a message mean while an agent is working, idle, or no longer running?
- What finite acknowledgement deadline applies to the receiving integration's receipt-and-status response?
- How are projects identified across directories and worktrees, how are agents named within them, and how are ambiguous names and explicit cross-project destinations handled?
- What information accompanies a delegated task, and how are completion, failure, and requests for human input surfaced?
- How are runtime and model choices expressed, and what existing subscription access can each runtime actually use?
- How are available harness-defined agents and account profiles discovered and selected? What defaults apply when launch options are omitted, and what happens when a requested combination is unavailable?
- What continuity is needed across disconnects and restarts?
- Which monitoring capabilities already exist, and what additional visibility would require a separate dashboard change?

## Existing integration evidence

Inspected on 2026-10-08; these observations are from source and existing reports, not a new live integration test:

- The Biztier master-control mod (`/Users/ajeesh/projects/biztier/.claude/skills/master-control/mod/hooks/register.ts`) watches worker events through a child process and submits event prompts with `$.prompt.submit`. Its test file checks event-driven prompt submission with a simulated engine. Reuse this prior work rather than repeating a generic Claude mod feasibility spike.
- The companion worker mod tracks running tool calls, subagents, background shells, turn state, context usage, and errors. It writes a worker status file. This supplies a concrete precedent for status collection, not a shared bus implementation.
- The locally generated Claude mods declarations specify `$.session.send`, tool registration, and prompt submission. A successful native send means queued, not read or acted upon. Agentgrid must define its own delivery statuses without conflating these stages.
- The existing OMP relay subscribes to native events and pushes monitoring records over a Unix socket, with reconnect and a checkpoint. It does not register coordination tools or consume incoming grid messages. Its documented behavior drops events while disconnected rather than queueing or replaying them; those semantics must not silently become coordination-message semantics.
- Historical OMP gate reports describe adapter wiring in a separate worktree. This checkout currently contains only `crates/dashboard/src/omp/path.rs` under the OMP adapter directory; those reports alone do not prove that the full adapter is present here.

Remaining targeted verification should focus on OMP incoming-message handling and the busy/idle, reload, and acknowledgement semantics required by the chosen bus contract. No blanket repeat of previously demonstrated plugin/mod setup is needed.

## Security scope for the bus

Ajeesh wants basic protection against casual unauthorized access, scanning, and message injection. Protection against a determined attacker who already controls his user account is not the requested scope.

Candidate baseline for technical design: a private local IPC endpoint inaccessible to other OS users, authenticated participant registration, sender identity bound to the registered connection rather than accepted from arbitrary message fields, validated message envelopes, and bounded message sizes and queues. Ajeesh confirmed a single-machine scope with no network listener; remote operation is outside this effort.

## Message delivery direction

Ajeesh chose delivery that fails when the recipient does not acknowledge the message. The receiving mod/plugin confirms receipt and returns its latest activity observation to the sender as part of the send outcome. No model-read or processing confirmation is needed for the initial version. Do not retain messages for disconnected sessions, replay them after reconnection, or automatically retry failed sends. Report the failure to the sender. The finite acknowledgement deadline remains a technical-design detail.

A timeout cannot by itself establish that the message was never received. The technical contract must describe that uncertainty without promising exactly-once delivery.

The technical bus specification needs to define session identity and registration, project-scoped addressing, explicit cross-project routing, message kinds and sender attribution, acknowledgement semantics, duplicate handling, ordering, disconnect/restart behavior, session liveness, and resource bounds. These are design topics to resolve, not guarantees established by this brief.

## Success direction

Ajeesh can use Claude Code and OMP together without manually relaying their conversations. Either runtime can initiate collaboration with the other, collaborators can exchange updates and results, and their activity can be understood through Agentgrid. Detailed acceptance criteria belong in the subsequent product specification.
