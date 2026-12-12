# Agentgrid coordination — functional specification

Date: 2026-10-08. Status: Functional draft; explicit review points and technical verification gaps remain. Requirement IDs in this file are local to coordination and separate from the dashboard requirements.

## PURPOSE

Let Claude Code and oh-my-pi (OMP) sessions collaborate on one machine through a common Agentgrid interface: discover sessions, launch collaborators, exchange messages, inspect live activity, interrupt incorrect work, and terminate sessions. Ajeesh can observe the resulting sessions and relationships in Agentgrid. The source of user intent is the [product brief](../agentgrid-coordination-product-brief.md).

## CONTENTS

- [Purpose](#purpose)
- [Contents](#contents)
- [Scope](#scope)
- [Terms](#terms)
- [Requirements](#requirements)
- [Observable states](#observable-states)
- [Cross-operation scenarios](#cross-operation-scenarios)
- [Open product choices](#open-product-choices)
- [Technical verification and design gaps](#technical-verification-and-design-gaps)
- [Verification boundary](#verification-boundary)

## SCOPE

Covered: Claude Code mod and OMP plugin/extension integration; independently opened and grid-launched sessions; common tools; project-scoped discovery with explicit cross-project communication; runtime, harness-defined agent, model/provider, and account selection; messaging; list/status; interrupt; kill; status exposed to the existing dashboard; basic protection against unauthorized local access.

Out of scope: remote agents or network listeners (including localhost TCP); OpenCode orchestration or changes to the existing OpenCode bridge; a master-control implementation; replacement of the existing dashboard integration; offline message retention, replay, and automatic retry; hiding/disabling native tools as a prerequisite; restrictions based solely on who launched a session; undoing completed file changes; protection from an attacker already controlling Ajeesh's OS account. Account provisioning and automatic account failover are not defined by this specification.

## TERMS

- Harness: Claude Code or OMP, the runtime executing a session.
- Harness-defined agent: an agent configuration offered by that harness, distinct from a running session.
- Participating session: an independently opened or grid-launched session with the Agentgrid integration active and registered.
- Project: the group used for default session discovery and addressing, associated with working directories. Worktree grouping is an open product choice.
- Session identity: the unambiguous destination returned by Agentgrid, distinct from a display name or role such as `executor`.
- Spawn relationship: which participating session launched another. It is observable information, not a control permission boundary.
- Account profile: a selectable identity for an existing configured provider account. Provider credentials are not part of its display identity.
- Receipt acknowledgement: the receiving mod/plugin confirms that it received the message and returns its latest activity observation to the sender. It does not confirm that the model read, processed, or answered the message.
- Activity observation: the latest reported operational state with its observation time, availability, and known tool/subagent activity.

## REQUIREMENTS

**R1 — One local grid.** Participants communicate on the same machine. Agentgrid coordination exposes no network listener, and no remote destination is offered.
  Scenario: Given Claude session `c1` and OMP session `o1` on Ajeesh's machine both report project `alpha`, when they join and list `alpha`, then they can discover each other without any network endpoint being opened.

**R2 — Both entry paths.** A session opened by Ajeesh can participate and use the same coordination capabilities as a session launched through Agentgrid. An unintegrated session is not presented as a controllable grid participant.
  Scenario: Given Ajeesh opens OMP session `o1` with the integration active, when `o1` joins, then it can discover, message, and launch collaborators without first being relaunched by another agent.

**R3 — Common agent-facing interface.** Participating Claude Code and OMP sessions receive Agentgrid capabilities for discovery, launch, messaging, status, interrupt, and kill. Messaging behavior does not depend on whether sender and recipient use the same harness. Integration instructions direct agents to use these capabilities for grid collaboration; native tools may remain available.
  Scenario: Given `c1`, `c2`, `o1`, and `o2` participate, when each sends to a session on either harness, then all four sender/recipient harness combinations use the same Agentgrid messaging interface.

**R4 — Identity and discovery.** Listing returns each participant's session identity, display name, harness, project, working directory, availability, and known spawn relationship. Distinct participants have distinct identities even if their names match. No account secret is returned.
  Scenario: Given `c1` and `o1` are both named `executor`, when sessions are listed, then they have different destination identities and their harnesses and directories are visible.

**R5 — Project default.** Unqualified discovery and name-based addressing use the caller's project. A matching name in another project is not silently selected. Project grouping does not prohibit explicit cross-project communication.
  Scenario: Given `c1` is in project `alpha` and the only `executor` is in `beta`, when `c1` sends to unqualified `executor`, then it receives a destination-not-found result and no message is routed to `beta`.

**R6 — Explicit destinations and ambiguity.** Callers can address a session by its identity, including a session in another project, and can discover sessions outside the current project explicitly. Proposed ambiguity behavior: ambiguous names fail with candidate identities rather than selecting arbitrarily. [REVIEW: This ambiguity policy is proposed to avoid misrouting, not an explicitly chosen user requirement; resolve it during addressing design.]
  Scenario: Given project `alpha` has `c2` and `o2` named `executor`, when `c1` addresses `executor`, then the call reports ambiguity and both identities; a subsequent send to `o2` targets only `o2`.

**R7 — Project association.** Each participating session reports its project association and working directory, and discovery uses that association consistently. [REVIEW: Decide whether separate worktrees of one repository share a project and how a project association is selected.]
  Scenario: Given `c1` and `o1` both report project `alpha` while using different directories, when `c1` lists its project, then `o1` appears with its own directory.

**R8 — Launch across harnesses.** A caller can launch a new Claude Code or OMP session with a working directory and initial brief. Successful launch returns the new session identity and its launch relationship without waiting for the assigned work to finish. A launch failure returns a reason rather than a successful session result.
  Scenario: Given `c1` is participating, when it launches an OMP collaborator in `/workspace/alpha` with brief `Review the parser`, then it receives the collaborator identity and can inspect its status before the review completes.

**R9 — Launch selection.** Launch accepts a harness-defined agent and model/provider and account profile selection where the target harness supports them. Multiple configured accounts for the same provider are selectable. Proposed unsupported-selection behavior: an unavailable or incompatible explicit selection fails visibly rather than silently substituting another agent, model, or account. [REVIEW: Resolve unsupported-selection behavior during launch design; the user requested selection flexibility, not this particular failure policy.]
  Scenario: Given OMP supports agent `reviewer`, model/provider choice `M`, and account `work` alongside `personal` for that provider, when `c1` launches with `reviewer`, `M`, and `work` and startup succeeds, then the new session reports those selections.

**R10 — Available options and defaults.** Callers can inspect launchable harness-defined agents, model/provider choices, and account profile identities and which choices are unsupported or unknown. Launch results expose the resolved choices, with unknown values identified. [REVIEW: Account selection when omitted is not decided; define whether to inherit, use the target harness default, or require a choice. Other omitted options must have documented defaults in the technical contract.]
  Scenario: Given the integration reports agent `reviewer`, accounts `work` and `personal`, model `M` as available, and provider discovery as unknown, when `c1` inspects launch options, then it sees those available choices and the unknown provider-discovery status without receiving either account's credentials.

**R11 — Messages for collaboration.** A participant can send text to another participant without a launch or parent-child relationship. The recipient sees the text and an attributed grid sender and can reply using the sender's session identity. Assignments, questions, progress, and results can all be communicated this way. Task failures and requests for human input can likewise be sent as attributed text; no structured failure/question workflow or automatic response is prescribed here.
  Scenario: Given independently opened `c1` and `o1`, when `o1` sends `The parser change may affect your tests` to `c1`, then `c1` receives the message attributed to `o1` with a usable reply destination.

**R12 — Send outcome and recipient status.** A send call returns success when the receiving mod/plugin confirms receipt of that message, together with the recipient's latest activity observation and its observation time. If the integration cannot observe current activity, it reports unknown/unavailable activity rather than inventing a state. The sender does not need a separate status call to obtain the acknowledged recipient observation. Absent or refused acknowledgement returns a failure reason. No model-read, processing-start, or model-answer confirmation is required, and the send does not wait for one. [REVIEW: Define a finite acknowledgement deadline in the technical contract.]
  Scenario: Given `o1`'s plugin receives `c1`'s message and its latest observation at `12:00:00` shows an active `Bash` call, when the plugin acknowledges receipt, then `c1`'s send returns success with that active call and observation time even though `o1`'s model has not answered.

**R13 — No offline delivery or retry.** Sending to an unavailable recipient fails. Messages are not retained for disconnected recipients, replayed on reconnect, or automatically resent after a failed attempt.
  Scenario: Given `o1` is disconnected, when `c1` sends `Review the parser` and `o1` later reconnects, then `c1` receives a send failure and that failed attempt is not delivered on reconnect.

**R14 — Missing acknowledgement is not proof of non-receipt.** A send that lacks acknowledgement reports failure to obtain confirmation. It does not claim that the recipient certainly never received the message. Retrying is an explicit caller action, not an implicit delivery policy.
  Scenario: Given `o1` receives a message but its acknowledgement is lost, when the send deadline expires, then `c1` sees unconfirmed delivery rather than a claim of certain non-delivery or an automatic resend.

**R15 — Status without a conversational reply.** A caller can obtain a session's latest activity observation without requiring the target model to generate an answer. Status returns known activity or explicitly unavailable/unknown information instead of waiting for the busy model to reply.
  Scenario: Given `o1` is occupied by a synchronous tool call and its integration has reported that active call at `12:00:00`, when `c1` requests status, then it receives that latest activity observation without waiting for `o1` to produce conversational text.

**R16 — Operational detail.** Status distinguishes main-session activity from active tools, active subagents, and known waiting dependencies. It includes identifiable tool/subagent entries and activity descriptions when exposed by the harness; unobservable activity is marked unknown rather than fabricated.
  Scenario: Given `c1` has an active `Bash` call and subagent `reviewer-1`, when its integration reports both, then status identifies the tool and subagent as active even if the main conversation is waiting.

**R17 — Observation freshness.** Status includes the time of the latest observation and whether the session is currently reachable. Loss of contact does not convert the last known state to idle, completed, or hung. [REVIEW: The technical contract must define freshness and reachability deadlines and how unsupported waiting-state observations are represented.]
  Scenario: Given the latest observation of `o1` was a running tool at `12:00:00` and contact is lost, when status is requested at `12:00:30`, then it shows that observation's time and unavailable current reachability, not a fabricated completed state.

**R18 — Delayed reply is distinct from a hang.** Messaging outcomes and status do not label a session hung solely because a conversational response is missing, and no automatic kill/restart is triggered by a missing reply.
  Scenario: Given `o1` has not answered a message and its latest observation shows a running subagent, when `c1` checks the message and status, then it sees those separate facts and Agentgrid has not restarted `o1`.

**R19 — Dashboard visibility.** Ajeesh can view participating sessions' identities, projects, harnesses, spawn relationships, live reported activity, and observation freshness in Agentgrid. Concurrent sessions remain distinguishable, including sessions launched into another project. This requirement specifies visible information; dashboard layout and interaction changes remain a separately defined scope.
  Scenario: Given `c1` in `alpha` launches `o1` in `beta` and both report activity, when Ajeesh views them in Agentgrid, then both project associations and the `c1` to `o1` launch relationship are visible without treating `o1` as an `alpha` session.

**R20 — Interrupt preserves the session.** A caller can interrupt another participant's current work and then send a corrected brief to the same session identity. Interrupt reports completion or a reason it could not complete; merely requesting interruption is not reported as completed interruption.
  Scenario: Given `o1` is implementing the wrong brief, when `c1` interrupts it successfully and then sends `Review only; do not implement`, then the corrected message targets the same `o1` session and the session remains available.

**R21 — Kill terminates the running session.** A caller can terminate another participant's running session. Kill reports termination only after termination is confirmed, otherwise a failure or unconfirmed result. Kill does not request deletion of transcripts or project files, or undo work already performed.
  Scenario: Given `o1` is active, when `c1` kills it successfully, then `o1` is no longer available to execute work, and no transcript or project-file deletion is requested by the kill operation.

**R22 — Control is not restricted to launched children.** A participant can request interrupt or kill for any other participant, including independently opened sessions and explicitly addressed participants in other projects. Launch ownership adds no permission restriction. A harness capability limitation is reported as unsupported, not mislabeled as a parent-ownership rule.
  Scenario: Given Ajeesh independently opened `c2` in `beta`, when `o1` in `alpha` explicitly requests interruption of `c2`, then the operation is not rejected merely because `o1` did not launch it.

**R23 — Child activity after control is explicit.** Interrupt and kill results distinguish the target session from its active tools, native subagents, and separately launched grid sessions. They report what is stopped, still active, or unknown rather than claiming all activity ended from the main session's state alone. [REVIEW: Verify each harness's cancellation propagation, then define which children are included in each operation; no implicit recursive kill of independently registered grid sessions is specified here.]
  Scenario: Given `c1` has native subagent `reviewer-1` and launched grid participant `o1`, when `c1` is interrupted, then the result/status identifies whether each remains active or its state is unknown instead of asserting both stopped without confirmation.

**R24 — Unauthorized access and forged attribution are refused.** A process that has not established an authorized grid connection cannot register, send messages, query session activity, or issue control operations. A participant cannot choose another participant's authenticated sender identity for a message. These protections do not restrict legitimate communication or control according to launch ownership.
  Scenario: Given an unauthenticated local process attempts to send a message labeled as `c1`, when the request is received, then it is rejected and no message is delivered as `c1`.

**R25 — Invalid and excessive input fails visibly.** Malformed requests and requests exceeding published limits are rejected without delivering truncated messages or stopping other participants. Account credentials are not included in message results, listings, or status. [REVIEW: Define request, message-size, connection, and concurrent-operation limits in the technical contract.]
  Scenario: Given the published message limit in a test configuration is `65,536` bytes, when a caller sends `65,537` bytes, then the call reports an over-limit failure, no truncated message is delivered, and another participant can still request status. This example does not choose the production limit.

## OBSERVABLE STATES

Session existence, reachability, activity, and message outcome are separate axes. A reachable session can be busy; a disconnected session can have a last-known running tool. Interrupting work does not terminate a session. Killing a session is distinct from receiving a work-completion message.

Messages have confirmed receipt, explicit failure, or failure to obtain confirmation. They have no offline-pending state. A reply or completion report is a separate attributed message. No exactly-once, durable-replay, or model-response guarantee follows from a send success.

## CROSS-OPERATION SCENARIOS

- Busy collaborator: `c1` sends a question to `o1`; no answer appears. Status shows a synchronous tool or subagent still active. Receipt outcome and activity are inspected separately; no automatic restart occurs.
- Wrong brief: `c1` successfully interrupts `o1`, then sends a correction to `o1`. Control completion must precede any claim that the old work was stopped. Work already performed is not undone.
- Independent collaboration: two user-opened sessions exchange observations without sharing a parent. Name lookup remains in-project; explicit identities allow communication across projects.
- Ambiguous timeout: receipt may have happened even though confirmation failed. The caller sees that uncertainty and can inspect status; Agentgrid does not retry behind the caller's back.

## OPEN PRODUCT CHOICES

These are not technical facts to resolve by a spike:

- R7: worktree/directory grouping into projects.
- R10: default account selection when a launch omits the account.

No additional agent authority restriction should be inferred while resolving these choices. The draft is sufficient for design exploration, but these markers are not settled acceptance criteria.

R6 and R9 also identify proposed failure policies to settle during design: ambiguity handling and unsupported explicit launch selections. They are not represented as choices already made by Ajeesh.

## TECHNICAL VERIFICATION AND DESIGN GAPS

- Receiving messages in OMP during busy and idle work, and returning the integration's receipt acknowledgement with its latest status without waiting for a model reply.
- Claude and OMP interrupt/kill capabilities for independently opened sessions, active tools, and native subagents; ordering of corrected messages after interruption.
- Exposure of harness-defined agents, model/provider choices, multiple account profiles, and resolved launch choices without credentials.
- Event coverage and freshness during blocking calls, reloads, disconnects, and session switches; session identity continuity and re-registration after a bus restart.
- Local transport, participant authentication, sender attribution, addressing, acknowledgement deadlines, concurrency/resource limits, ordering, and duplicate identity behavior.

The [brief's evidence section](../agentgrid-coordination-product-brief.md#existing-integration-evidence) records prior integration evidence and reuse candidates; it does not claim the new shared bus is already implemented or tested.

The [Claude messaging reference](../internal/claude-messaging-reference.md) distinguishes the existing bridge's successful socket writes from an actual receipt acknowledgement, and documents its failure, recovery, and attribution limits. It is design input, not a requirement to reuse that delivery path.

## VERIFICATION BOUNDARY

This file specifies user-visible behavior, not the bus wire protocol, tool schema, implementation plan, or a master-control algorithm. Each requirement has a primary acceptance scenario. Negative paths and interactions need a derived QA plan; the marked choices and technical deadlines need resolution before this is used as a complete implementation contract. This drafting task does not authorize installing plugins, launching model sessions, or controlling existing sessions.
