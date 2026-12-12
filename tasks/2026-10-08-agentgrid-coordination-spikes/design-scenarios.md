# Agentgrid coordination bus — scenario tree and support envelope

Date: 2026-10-08. Steps 2–3 of `software-design`. Model and fact IDs (F…), preference questions (P…): [design-model.md](design-model.md). Spec citations are `coordination.md Rn`.

Mode: decision tree (scenario search). Structure: tree; cross-links are written as "→ Sx.y". Persisted as markdown, not `dtree`: `dtree` stores under `./tmp/dtree/` in the repo, and this task may write only these two files.

Each leaf: **scenario → what the system must do or guarantee**. `[F…]` marks a leaf whose existence or handling depends on a fact not yet verified; `[P…]` marks one whose handling depends on a preference.

Root: participant sessions on one machine, Claude (mod) and OMP (extension), user-opened or grid-launched, coordinating through one Agentgrid bus process, observed by the Agentgrid dashboard.

## S1 Bus process availability and lifecycle

- S1.1 Bus not running when an integration starts → integration starts the harness normally; tools report "grid unavailable" on every call; no harness failure or delay (same principle as dashboard `claude.md` R16).
- S1.2 Bus starts after sessions already running → integrations discover and register without a session restart (requires a reconnect probe in each integration; OMP relay has one, F25; Claude needs a timer/spawned-child equivalent, F20, F29).
- S1.3 Bus stops (clean or crash) while sessions run
  - S1.3.1 In-flight sends → sender's tool call returns `unconfirmed` (not `failed`, recipient may have received) when the channel to the bus drops after the request was forwarded; `failed: grid unavailable` when it was never forwarded.
  - S1.3.2 Registry lost → on bus restart, live integrations re-register; identities must be the same as before restart or peers' remembered identities break (F27) [P5 related]. Requires identity derivable without bus memory.
  - S1.3.3 Observations lost → after restart, status for a re-registered session is the integration's fresh checkpoint; sessions not yet re-registered are absent or `unknown`, never `idle`.
  - S1.3.4 Grid-launched sessions whose process was a child of the bus → they must survive bus exit, or the bus must not be their parent [P4]. Silent death of launched work on bus restart is not acceptable.
  - S1.3.5 Credentials issued by the previous bus instance → re-registration must succeed without human action.
- S1.4 Two bus instances (different env, e.g. `AGENTGRID_*` override, or TUI run twice) → second instance must refuse to start on a live endpoint (detect live socket, do not replace it), else the grid splits invisibly. Existing path seam replaces only stale sockets (F24) — "stale" must be decided by a connect test, not by file presence.
- S1.5 Sessions resolve different endpoints (one launched with a different `HOME`/env) → that session is not on the grid; its status is visible only as absence. Launch must pass the endpoint explicitly to children so grid-launched sessions never split.
- S1.6 Bus lifetime tied to the TUI [P3] → if tied, closing the TUI is S1.3; if not, something must start the bus (on first integration use, or by user).
- S1.7 Endpoint directory permissions wrong (e.g. `~/.local/state/dashboard` 0755, F23) → bus creates its endpoint in a directory that only the user can enter, or refuses to start; it does not trust the inherited mode.

## S2 Registration and identity

- S2.1 User-opened Claude session with mod → registers at start with harness, native id, cwd, project, PID+birth token, display name [P12].
- S2.2 User-opened OMP session with extension → same. Native omp id vs relay UUID (F25, D5) must not create two identities for one session.
- S2.3 Grid-launched session → registers with the identity the launch call already returned to the caller (launch-correlation token passed into the child) → S9.2.
- S2.4 Unintegrated session (no mod/extension) → never listed as a controllable participant (R2). May appear in the dashboard through existing ingress, marked not-on-grid.
- S2.5 Integration loaded twice in one process (plugin installed globally and via `--plugin-dir`) → one registration per harness session; second instance must detect and stand down, or registrations collide.
- S2.6 Identity change inside a running process
  - S2.6.1 Claude clear → new native id, no `session.start` (F9) → integration must detect id change by another signal (poll `$.session.id`, or check on every hook) and update registration; identity policy [P5].
  - S2.6.2 OMP new/switch → new id, socket up (F10) → same as S2.6.1 via `session_switch` event.
  - S2.6.3 Switch/resume to a session whose cwd differs [F11] → project and cwd change; listing must reflect it; in-flight name lookups may resolve differently.
  - S2.6.4 Resume of an old session in a new process (Claude `--resume`, same id, F9) while the old process is still alive or a stale registration exists → two processes claim one native id. Must fence: one owner per identity (dashboard R20.1 pattern, F26); older owner's ops fail.
  - S2.6.5 Messages in flight to the old identity during the change → recipient integration must still ack for the session it actually delivered into, and report the identity at delivery.
- S2.7 Integration hot reload [F12]
  - S2.7.1 Claude mod reload kills spawned children and cancels timers (F20, F30 assumed) → integration re-establishes channel and re-registers same identity; in-flight receive during reload → sender sees `unconfirmed`.
  - S2.7.2 OMP extension reload → same.
- S2.8 Integration crashes (exception) but harness runs → session becomes `unreachable` with last observation; no restart of the harness.
- S2.9 Re-registration after transient disconnect (sleep/wake, bus restart) → same identity, last observation replaced by fresh checkpoint; no message replay (R13).
- S2.10 Clean harness exit → registration ends with `gone`; identity not reused for another session.
- S2.11 Silent harness death (SIGKILL, crash) → `unreachable`, last observation retained (R17); PID check may upgrade to `gone` only with process evidence (recycled-PID guard, F28).
- S2.12 Many sessions (tens) → bounded registry; excess rejected visibly, existing entries untouched (R25; dashboard 1,024 cap precedent).

## S3 Discovery and addressing

- S3.1 List own project → participants with R4 fields; same-name sessions distinct (R4).
- S3.2 List other project explicitly → allowed (R6).
- S3.3 Address by unqualified name
  - S3.3.1 Exactly one match in caller's project → route.
  - S3.3.2 None in project, match elsewhere → not-found; never route cross-project (R5).
  - S3.3.3 Several in project → [P7] fail with candidates (proposed).
  - S3.3.4 Match is the caller itself → reject or allow self-send; must not loop. Decide in design (low stakes).
  - S3.3.5 Match is `unreachable` → → S4.3.
- S3.4 Address by identity → routes regardless of project (R6).
  - S3.4.1 Identity of a `gone` session → not-found/gone, never rebound to a new session with same name.
  - S3.4.2 Identity remembered from before a clear [P5] → per P5: still routes, or not-found with hint.
  - S3.4.3 Identity from before bus restart → must still route if the session re-registered (S1.3.2).
- S3.5 Caller's own project unknown (cwd deleted, not in git) → project = canonicalized dir fallback (existing project identity rule); lookups still deterministic.
- S3.6 Worktree siblings [P1].
- S3.7 Name changes while a send is resolving → resolution is a single read of the registry; result names the identity actually used.

## S4 Send (sender view)

- S4.1 Recipient reachable, integration acks within deadline → `confirmed` with recipient observation + time (R12).
- S4.2 Recipient integration refuses (over-limit for recipient, shutting down, identity mismatch) → `failed` with reason.
- S4.3 Recipient `unreachable`/`gone` at send time → `failed: unavailable` immediately; message not stored (R13).
- S4.4 Forwarded, no ack by deadline → `unconfirmed`; no retry (R14).
  - S4.4.1 Ack arrives after deadline → must not change the already-returned result; may be visible in status/log. No late success claim.
  - S4.4.2 Recipient received and delivered but ack lost → same `unconfirmed`; message may be acted on.
- S4.5 Recipient disconnects mid-delivery → `unconfirmed` (may have received), never `failed: not received`.
- S4.6 Caller retries explicitly after `unconfirmed` → duplicate may reach the model; [P10] message id lets the model recognize it.
- S4.7 Ordering: same sender → same recipient, two sends back-to-back
  - S4.7.1 Sequential (second after first's result) → arrival order at integration preserved.
  - S4.7.2 Concurrent tool calls from one model turn (parallel tool use) → no order promise unless the bus serializes per pair; decide in design; must not deliver out of order and claim order.
- S4.8 Two senders → same recipient concurrently → both delivered; per-recipient handling bounded; one slow recipient does not block sends to others.
- S4.9 Sender's own session gets cleared/killed while its send is in flight → result discarded; recipient still may receive; attribution is the identity at send time.
- S4.10 Sender's mod reloads mid-send (Claude fetch cancelled) → recipient may receive; sender sees tool error from harness. Acceptable, visible.
- S4.11 Recipient busy (tool/subagent) → still `confirmed`; observation shows activity (R12, F1, F2).
- S4.12 Ack deadline vs Claude receive latency → deadline must exceed the Claude receive path's worst normal latency (timer poll or spawned-stream wake, F1 up to ~350 ms observed; event-loop stalls unknown). Deadline value is a contract decision; scenario: busy Claude with heavy hook load acks late → `unconfirmed`, not `failed`.
- S4.13 Message to self via identity → deliver or reject consistently (S3.3.4).
- S4.14 Sender is not registered (integration lost registration after bus restart, not yet re-registered) → tool returns `failed: not registered`, prompts no retry loop.

## S5 Receive (recipient integration and harness input)

- S5.1 Claude idle → integration acks, then submits prompt; turn starts (F3).
- S5.2 Claude busy → ack immediately; prompt queued after current turn (F3). Long turns delay model visibility; status reports busy.
- S5.3 Claude waiting on a permission prompt / question [F31] → ack; model does not see until human answers; observation must say "waiting on user" if observable, else `unknown`, never `idle`.
- S5.4 OMP idle [F13] → message must cause the model to see it (trigger a turn); if `triggerTurn:false` does not, integration must trigger. Unverified.
- S5.5 OMP busy → `nextTurn` enqueue, ack (F2).
- S5.6 Human typing into the same session / human prompt queued at the same time [P11] → both delivered; order between human and grid prompt follows harness queue; message text carries attribution so the model can tell grid from human (R11).
- S5.7 Recipient in a native subagent context (message arrives while main is waiting on Agent/task) → delivered to main session, not the child; status shows the child active.
- S5.8 Message text crafted to look like a human or system instruction → attribution header supplied by the bus from the authenticated sender, not from text (R24); text is quoted/labeled as grid message.
- S5.9 Message larger than the harness can accept / than published limit → rejected before delivery, not truncated (R25).
- S5.10 Integration receives a message for an identity it no longer holds (after clear/switch race) → refuse with reason (sender gets `failed`), or deliver per [P5]; never silently deliver to a different conversation than addressed without saying so.
- S5.11 Receive path on Claude depends on a channel the mod must keep open (spawned child or poll, F20); that channel dies (child crash, reload) → session goes `unreachable` until restored; sends fail fast rather than time out where detectable.
- S5.12 Recipient receives a burst (many senders) → bounded per-recipient inflight; excess `failed: busy/over-limit`, no unbounded queue in bus or integration.
- S5.13 Reply: recipient model replies using sender identity → a new attributed send (R11); sender may be gone → that send fails normally.

## S6 Status and observation

- S6.1 Status of reachable session → latest observation with time; main vs tools vs subagents vs waiting (R15, R16).
- S6.2 Status of unreachable session → last observation, its time, reachability = unavailable (R17).
- S6.3 Main idle while user Bash / native child active (F7, F4) → status lists the active items; main flag alone never yields "idle overall".
- S6.4 Auto-backgrounded tool (F6) → reported as background task still running, not as finished.
- S6.5 Observation freshness: integration alive but no events for a long time (model thinking) → observation time old but reachable = yes; must not be read as hung (R18). Requires reachability signal independent of activity events (heartbeat or on-demand probe).
- S6.6 On-demand status vs pushed observations → status call must not wait for the model; may query the integration live or return cached; either way the time is the observation time, not the query time.
- S6.7 Native subagent ends while recipient unreachable → stale "active" child shown with old time; never auto-cleared to idle.
- S6.8 Grid children of a session (launched collaborators) shown as relationships, not as the session's own activity (R23).
- S6.9 Unknown activity fields (harness does not expose waiting dependency) → `unknown`, not omitted silently (R16).
- S6.10 Status of a session in another project → allowed (R22 implies; R6).

## S7 Interrupt

- S7.1 Target busy, harness abort available → `completed` only after the harness reports the turn stopped (F5); report main stopped; tools/subagents each stopped/active/unknown (R23).
- S7.2 Target idle → `completed` with "nothing running" or a distinct no-op result; not an error.
- S7.3 User-opened target: abort must come through the integration [F14 Claude, F16 OMP] → if unavailable, `unsupported` (R22), never `failed: not your child`.
- S7.4 Grid-launched headless target where launcher holds stdin control (F5, OMP RPC) → abort path may differ from user-opened; result semantics must be identical.
- S7.5 Native async child keeps running after main abort (F4) → result lists child as still active; no claim all stopped.
- S7.6 Interrupt then corrected brief (R20)
  - S7.6.1 Correction sent after `completed` → targets same identity; delivered.
  - S7.6.2 Messages queued in harness input before interrupt [F15] → may be consumed before/after correction or discarded; result must report what is known; the correction must not be claimed to be the next thing the model reads unless verified.
  - S7.6.3 Interrupt `unconfirmed` and caller sends correction anyway → correction delivered normally; caller sees both outcomes.
- S7.7 Interrupt races a turn ending naturally → result reports completed/no-op honestly.
- S7.8 Interrupt while target is waiting on a human permission prompt → harness-defined; report outcome observed.
- S7.9 Two callers interrupt same target concurrently → both get results consistent with one interrupt; no error from the second beyond "already stopped/no-op".
- S7.10 Interrupt target unreachable → `failed: unavailable`.
- S7.11 Interrupt cross-project by identity → allowed (R22).
- S7.12 Interrupt does not touch separately launched grid children (R23 [REVIEW]) → listed as unaffected/unknown.

## S8 Kill

- S8.1 Target reachable, integration exits the process (or bus signals PID) → `confirmed` only after process absence is observed (F8); report tools/native children stopped/unknown (OMP in-process child Bash ends with SIGKILL of parent, F17; external binaries under it and SIGTERM path unknown, F17a).
- S8.2 Target unreachable but PID known → bus may signal PID only if PID+birth token still match (recycled-PID guard, F28); else `failed: cannot confirm identity`.
- S8.3 PID reported by a participant is false (bug or abuse) → bus must not signal a process it cannot tie to that harness session; kill uses identity-checked process evidence or goes through the target's own integration.
- S8.4 Process ignores SIGTERM → escalation policy (SIGKILL after bound) or `unconfirmed`; decide in design; never `confirmed` without absence.
- S8.5 Kill self (caller targets its own identity) → allowed or rejected consistently; result cannot be delivered if allowed — caller sees tool aborted.
- S8.6 Kill a session that has grid children → children unaffected (R23); listed.
- S8.7 Kill target that is the human's foreground interactive terminal → allowed (R22); transcript and files untouched (R21).
- S8.8 OS-level descendants (dev servers started by Bash, background tasks F6) → reported unknown; no claim of cleanup.
- S8.9 Two kills concurrently / kill during interrupt → idempotent: one termination, both callers see confirmed or already-gone.
- S8.10 Kill after the process already exited → `confirmed` gone (or already-gone), not error.

## S9 Launch

- S9.1 Launch Claude or OMP with cwd + brief → returns identity without waiting for work (R8).
- S9.2 Identity correlation: bus/launcher must know the new session's identity before returning; child registers asynchronously → launch waits (bounded) for registration with a correlation token; timeout → `failed: did not register` with process still possibly running (must report PID/state, not orphan it silently).
- S9.3 Brief delivery: brief passed as initial prompt arg vs sent as first grid message → initial prompt avoids a race where the brief is sent before the integration is ready.
- S9.4 Launch failures: bad cwd, harness binary missing, model unavailable (OMP provider 400s seen before tools), integration not loaded in child → `failed` with reason; inference-time model failure happens after "launched" → reported as session state, not launch failure. Must distinguish.
- S9.5 Selections (R9, R10)
  - S9.5.1 Claude root agent + model → supported (F18); resolved agent not returned as a field → resolved agent `unknown`/requested-only.
  - S9.5.2 OMP root named agent → root `--agent` unsupported (F18) → `unsupported` or emulated via system prompt/task definition — design choice; must not claim the agent was applied when not.
  - S9.5.3 Account: OMP pin may be rerouted (F19) → report requested vs observed resolved account after first turn; Claude account selection unsupported/unknown [F32] → `unsupported` [P8].
  - S9.5.4 Omitted account [P2].
  - S9.5.5 Options catalog (R10): Claude agent definitions not fully enumerable (F18 gaps) → unknowns reported as unknown.
- S9.6 Launch lifetime coupling [P4, F30]: launched via caller's Claude mod `process.spawn` → dies on caller reload/exit; via bus → dies on bus exit unless detached. Requirement: launched session lifetime must not depend on the caller or the bus process.
- S9.7 Launched session needs human input at start (workspace trust, permission prompt, login expired) [F31, P6] → status shows waiting-on-user if observable; else launch registers but makes no progress — must be visible, not reported as healthy idle.
- S9.8 Env leakage into child: caller's `CLAUDE_CODE_MESSAGING_*` token, `CLAUDECODE`-style nesting variables, caller credentials → launcher passes a controlled environment; child must not inherit the caller's messaging token.
- S9.9 Launch into another project (R19 scenario) → child's project = its cwd, spawn relationship recorded.
- S9.10 Many launches / fork bomb by a looping model → bounded concurrent launches; excess `failed: limit`.
- S9.11 Launch caller dies before launch returns → child continues; relationship still recorded; no one receives the identity (dashboard still shows it).

## S10 Security, abuse, limits

- S10.1 Process of another OS user connects → endpoint not reachable (dir permissions, F23).
- S10.2 Same-UID non-harness process connects without credential → rejected (R24).
- S10.3 Same-UID process reads the credential file [P9] → if out of scope, accepted risk; if in scope, need process binding (F34).
- S10.4 Participant sends with a forged sender field → bus ignores any client-supplied sender; attribution from authenticated registration (R24).
- S10.5 Participant A tries to act as B by reusing B's identity in registration → fencing/ownership rule (S2.6.4) plus credential binding prevents takeover; decide what proves ownership of an identity across reconnect.
- S10.6 Malformed frames, oversized, slow-loris, flood → per-connection bounds, timeouts, fail visibly to that caller, others unaffected (R25; listener precedent F24).
- S10.7 Credentials never appear in list/status/results/logs (R10, R25).
- S10.8 Message content in logs → never logged (existing category-only logging convention).
- S10.9 Endpoint path is a symlink / pre-created by attacker → refuse; existing seam handles (F24).

## S11 Dashboard visibility

- S11.1 Coordination participant also monitored by existing hook/relay ingress → dashboard must show one tile per session, not two (join on harness + native id); identity spaces differ for OMP (F25).
- S11.2 Spawn relationship and cross-project child visible (R19).
- S11.3 Freshness and reachability visible; unreachable not shown as idle.
- S11.4 Dashboard not running while bus runs [P3] → coordination unaffected.
- S11.5 Existing ingress protocols unchanged (brief scope).

## S12 Cross-cutting repetition and timing

- S12.1 Sleep/wake of the Mac → timers jump; ack deadlines and freshness computed on monotonic clock; observation times displayed as wall clock.
- S12.2 Clock skew between integration timestamp and bus receipt (F1 notes host vs mod clock) → ordering by bus receipt, display source time as metadata (dashboard R20 precedent).
- S12.3 Long-lived sessions (days) → no unbounded growth of per-session history in bus or integration.
- S12.4 Message loops between two models (A replies to B replies to A) → not prevented (no speculative restriction); visible in dashboard. Re-entry if observed.

## Challenge pass (what the framing hid)

Applied after the first expansion: "which actor holds the control channel?", "what outlives what?", "what does the model remember that the system cannot update?", "which identity space is meant?", "who can answer a prompt in a headless session?". These produced S1.3.4, S1.4, S1.5, S2.5, S2.6.4, S3.4.2, S5.3, S5.11, S7.3/S7.4 split, S7.6.2, S8.3, S9.6, S9.7, S9.8, S11.1. No further node found whose expansion changes required behavior; remaining uncertainty is in facts (F11–F17, F21, F31, F32, F34) and preferences (P1–P12), each marked on its leaf.

## Support envelope

| Scenario | Supported / ignored | Reason | Re-entry condition |
|---|---|---|---|
| S1.1 bus absent at integration start | Supported | R16-style no-harm rule | — |
| S1.2 bus starts after sessions | Supported | R2 user-opened sessions must join | — |
| S1.3.1 in-flight send at bus stop | Supported | R14 distinction | — |
| S1.3.2 identity stable across bus restart | Supported | F27; otherwise every restart breaks collaboration | — |
| S1.3.3 observations after restart | Supported | R17 | — |
| S1.3.4 launched sessions survive bus exit | Supported | Silent loss of work | — |
| S1.3.5 re-auth after bus restart without human | Supported | Otherwise S1.3.2 fails | — |
| S1.4 second bus instance | Supported | Invisible split-brain is silent corruption of routing | — |
| S1.5 session on a different endpoint (user env) | Ignored (beyond launch passing endpoint explicitly) | User-caused env divergence; visible as absence from list | Ajeesh reports a session missing from the grid due to env |
| S1.6 bus lifetime vs TUI | Supported, shape per P3 | — | — |
| S1.7 endpoint dir permissions | Supported | R24 baseline; F23 shows 0755 dir exists | — |
| S2.1–S2.3 registration paths | Supported | R2, R8 | — |
| S2.4 unintegrated sessions not controllable | Supported | R2 | — |
| S2.5 integration loaded twice | Supported | Duplicate registration corrupts routing | — |
| S2.6.1–S2.6.2 identity change in process | Supported | F9, F10 verified it happens | — |
| S2.6.3 cwd-changing switch | Supported, pending F11 | Project/cwd correctness | F11 result |
| S2.6.4 two processes claim one identity | Supported | Single-owner fencing; resume is common | — |
| S2.6.5 in-flight message during id change | Supported (report actual identity) | Misdelivery without notice | — |
| S2.7 integration hot reload | Supported, pending F12 | Development of the mod itself reloads often | — |
| S2.8 integration crash | Supported | R17 | — |
| S2.9 reconnect after disconnect | Supported | R13, R17 | — |
| S2.10–S2.11 exit / silent death | Supported | R17, R21 | — |
| S2.12 registry bound | Supported | R25 | — |
| S3.1–S3.4 discovery/addressing | Supported | R4–R6 | — |
| S3.3.3 ambiguous names | Supported per P7 | — | — |
| S3.3.4 / S4.13 self-send | Supported (one consistent rule) | Cheap; avoids loops on mistakes | — |
| S3.4.2 address from before clear | Supported per P5 | F27 | — |
| S3.5 unknown project fallback | Supported | Existing project identity rule | — |
| S3.6 worktrees | Supported per P1 | — | — |
| S3.7 name change during resolve | Supported (single registry read) | Trivial with one owner | — |
| S4.1–S4.5 send outcomes | Supported | R12–R14 | — |
| S4.4.1 late ack | Supported (no late success) | R14 honesty | — |
| S4.6 explicit retry duplicate | Supported per P10 | R14 | — |
| S4.7.1 sequential order | Supported | Corrected brief relies on it | — |
| S4.7.2 parallel sends from one turn | Ignored (no order promise) | Model issuing parallel sends to one recipient has no defined order to preserve; result says nothing about order | Observed misbehavior from reordered parallel sends |
| S4.8 concurrent senders, slow recipient isolation | Supported | R25 | — |
| S4.9–S4.10 sender dies/reloads mid-send | Supported (honest partial outcome) | R14 | — |
| S4.11 busy recipient | Supported | R12 | — |
| S4.12 ack deadline vs Claude latency | Supported | R12 [REVIEW] needs number | — |
| S4.14 unregistered sender | Supported | Visible failure | — |
| S5.1–S5.2 Claude idle/busy receive | Supported | F3 | — |
| S5.3 recipient waiting on human | Supported, pending F31 | R16 unknown-not-idle | — |
| S5.4 OMP idle receive | Supported, pending F13 | R11 recipient must see it | — |
| S5.5 OMP busy receive | Supported | F2 | — |
| S5.6 human input interleaving | Supported per P11 (attribution, no ordering promise vs human) | R11 | — |
| S5.7 recipient main waiting on native child | Supported | F1, F2 | — |
| S5.8 spoofed text attribution | Supported | R24 | — |
| S5.9 oversized message | Supported | R25 | — |
| S5.10 message for identity no longer held | Supported | Misdelivery | — |
| S5.11 Claude receive channel dies | Supported | F20 makes it a real failure mode | — |
| S5.12 burst | Supported | R25 | — |
| S5.13 reply to gone sender | Supported (normal failure) | R13 | — |
| S6.1–S6.4 status content | Supported | R15, R16, F4, F6, F7 | — |
| S6.5 reachable-but-quiet | Supported | R18 | — |
| S6.6 status without model | Supported | R15 | — |
| S6.7 stale child after loss | Supported (shown stale) | R17 | — |
| S6.8–S6.10 | Supported | R16, R22, R23 | — |
| S7.1–S7.2 interrupt busy/idle | Supported | R20 | — |
| S7.3 user-opened interrupt | Supported, pending F14/F16; `unsupported` if harness cannot | R22 | F14/F16 results |
| S7.4 headless launched interrupt | Supported | F5 | — |
| S7.5 native child survives | Supported (reported) | F4 | — |
| S7.6.1, S7.6.3 correction flow | Supported | R20 | — |
| S7.6.2 queued messages vs interrupt | Supported as honest reporting, pending F15 | R20 ordering | F15 result |
| S7.7–S7.11 | Supported | R20–R23 | — |
| S7.12 grid children untouched | Supported | R23 | — |
| S8.1, S8.4, S8.5, S8.7, S8.9, S8.10 | Supported | R21 | — |
| S8.1 OMP native child on kill | Supported; in-process child verified (F17), external descendants and SIGTERM reported unknown (F17a) | R23 | F17a result |
| S8.2–S8.3 PID-based kill identity | Supported | Wrong-process kill is silent and harmful | — |
| S8.6 children unaffected | Supported | R23 | — |
| S8.8 OS descendants | Ignored (reported unknown, no cleanup) | No reliable descendant tracking (F8, omp report); spec forbids false claims, not requires cleanup | Ajeesh asks for descendant cleanup, or orphaned processes observed causing harm |
| S9.1–S9.4 launch | Supported | R8 | — |
| S9.5 selections | Supported with requested/resolved reporting; unsupported combos per P8 | R9, R10, F18, F19 | — |
| S9.6 lifetime decoupling | Supported | Silent loss | — |
| S9.7 launched session waiting on human | Supported pending F31; P4/P6 shape | Otherwise silent stall | — |
| S9.8 env hygiene | Supported | Token leak to another harness | — |
| S9.9 cross-project launch | Supported | R19 | — |
| S9.10 launch bound | Supported | R25 | — |
| S9.11 caller dies during launch | Supported | Visible orphan | — |
| S10.1, S10.2, S10.4–S10.9 | Supported | R24, R25 | — |
| S10.3 same-UID credential theft | Ignored pending P9 | Threat model excludes account-level attacker; same-UID scope undecided | P9 answered "in scope", or an observed same-UID injection |
| S11.1 one tile per session | Supported | R19; duplicate tiles mislead | — |
| S11.2–S11.5 | Supported | R19, brief scope | — |
| S12.1–S12.3 | Supported | Correctness of deadlines/bounds | — |
| S12.4 model message loops | Ignored (no restriction) | Settled: no restrictions without evidence | Observed runaway loop costing quota |

Counts (leaves in the tree, rows above group some): 137 leaves; 132 supported, 5 ignored (S1.5, S4.7.2, S8.8, S10.3, S12.4). Of the supported, 8 have handling that depends on an unverified fact (S2.6.3, S2.7.1, S2.7.2, S5.3, S5.4, S7.3, S7.6.2, S9.7) and 8 on a preference (S1.6, S3.3.3, S3.4.2, S3.6, S4.6, S5.6, S9.5.3, S9.5.4).

## Addendum 2026-10-08 (follow-up #1): answered preferences and new facts

P3 (no hub; per-session inbox + shared registry directory, dashboard reads only), P4 (visible interactive sessions launched through Herdr) and P9 (same-UID out of scope) are answered; F13, F14, F15, F16, F21 are verified; F36–F42 added ([design-model.md](design-model.md)). Effect on the tree:

**Pruned (no bus process exists, P3).** S1.2, S1.3.1, S1.3.2, S1.3.3, S1.3.4, S1.3.5, S1.4, S1.6. Their requirements move to the per-session level: an integration restart or reload must keep the session's grid identity (S2.7, S2.9 now carry the old S1.3.2 rule, because F27 still holds); launched-session survival moves to S9.13; "two buses" cannot occur, but two integrations claiming one session remains (S2.5).

**Re-read.** S1.1 now means "registry directory or a peer's inbox absent": tools report unavailable, harness unharmed. S1.5 means "a session using a different registry location". S1.7 applies to the registry and inbox directories.

**Resolved leaves.** S5.4: an OMP idle receive must use `triggerTurn:true` (F13). S7.3: integration-side interrupt exists on both harnesses (F14, F16). S7.4 is pruned, because launched sessions are interactive (P4) and there is no launcher-held stdin. S7.6.2: Claude keeps a queued mod prompt and runs it before the correction (F15); OMP keeps `nextTurn` messages but strands them until the next user prompt, while `steer` delivers them first (F15). S10.3 is ignored because of P9's answer.

**New leaves**
- S1.8 Registry directory missing, wrong mode, or unwritable → the integration does not register and tools report unavailable; it never falls back to a shared or world-readable location.
- S2.13 Registry entry of a dead process (crash; no hub to clean it up) → readers judge liveness from pid + birth token. Socket or entry presence is never treated as liveness (F37). Any reader may treat the entry as dead; cleanup happens on read and never deletes a live entry.
- S2.14 Writers of one session's registry entry → exactly one writer per entry; a concurrent reader never sees a partial entry, or it treats an unparseable entry as `unknown` and never as gone (F42 makes this non-trivial on Claude).
- S4.15 The sender resolves a stale inbox address (the recipient rebound it after a reload) → connect fails, so the sender re-reads the registry entry once before reporting unavailable. This re-resolution happens before anything is sent, so it is not a message retry.
- S5.14 OMP message enqueued with `triggerTurn:false` to an idle session → stranded until the next human prompt (F13). The integration must trigger a turn, or the send result must say the message is held.
- S6.11 Herdr `agent_status` (idle/working/blocked/done) disagrees with the integration's observation → the integration observation is authoritative for activity. Herdr is an independent source for pane and process facts and for `blocked`, which may cover permission prompts the integration cannot see (F31). Show both when they conflict; never merge them into one invented state. OMP panes: F41.
- S7.13 Claude interrupt detaches the running foreground Bash instead of killing it (F14). The interrupt result must list the Bash as still running (background). A later task-notification turn can restart model activity after the correction. Status must show this. Kill (or an explicit process signal) is the only way to stop that shell.
- S7.14 After an OMP interrupt, messages queued with `nextTurn` reach the model only at the next human prompt (F15) → grid messages must use a delivery mode that the model sees after an abort (`steer`, or `triggerTurn:true`). A queued pre-interrupt message then precedes the correction on both harnesses, and the interrupt result or correction result must say so.
- S9.12 Herdr missing, or its daemon not running, at launch → launch fails with that reason; there is no fallback to a headless launch.
- S9.13 Herdr pane outlives the launching session (F40, unknown) → required: yes. If Herdr ties pane lifetime to the launcher, launch must detach.
- S9.14 Herdr tabs take `CLAUDE_CONFIG_DIR` from the Herdr server environment, not from the caller (F39) → the launched Claude may use a different config dir and account. The grid registry location must not depend on `CLAUDE_CONFIG_DIR`, and the launch result reports the config/account actually used, or unknown.

**Revised counts.** 137 original leaves − 9 pruned (8 S1 leaves + S7.4) + 11 new = 139 leaves. Ignored: 5 (S1.5, S4.7.2, S8.8, S10.3 — reason now "P9 answered: same-UID out of scope", re-entry "an observed same-UID injection or a change in threat model" — and S12.4). Supported: 134. Pending a fact: S2.6.3 (F11), S2.7.1–S2.7.2 (F12), S5.3 and S9.7 (F31), S7.6.2 for the human-typed Claude queue and OMP followUp, S9.13 (F40), S6.11 for OMP panes (F41) = 8. Pending a preference: S3.3.3 (P7), S3.4.2 (P5), S3.6 (P1), S4.6 (P10), S5.6 (P11), S9.5.3 (P8), S9.5.4 (P2) = 7.

New envelope rows (supported unless stated): S1.8, S2.13, S2.14, S4.15, S5.14, S6.11, S7.13, S7.14, S9.12, S9.13 (pending F40), S9.14 — all supported. Reason: each is either a verified harness behavior (F13–F15, F37, F39) or a silent misreport if left unhandled. Re-entry is not applicable.

## Addendum 2026-10-08 (follow-up #2): candidate A chosen; F12, F29, F30, F40 verified

Facts: [design-model.md](design-model.md) F12, F29, F30, F40, F43–F48. Ack-path rule: the recipient's inbox answers the sender's open request only after the mod or extension has taken the message (ADR-0004).

**Leaves whose handling changes**
- S2.7.1 Claude mod reload (now verified for an idle session, F12) → the helper dies (SIGTERM) and the reloaded module's `session.start` respawns it with the same grid identity (process-scoped, ADR-0003). The new helper connect-probes the old socket file and rebinds only on ECONNREFUSED (~108 ms outage). Requests open on the old helper end with the connection dropped → sender reports `unconfirmed`. A message written to the old helper's stdout after the module stopped reading never got an ack, so its sender also sees `unconfirmed` or the deadline, never `confirmed`. Still pending: reload while busy, `/reload-plugins` (F12 rest).
- S2.7.2 OMP extension reload → handling as S2.7.1; runtime still untested (F12 rest).
- S4.15 Sender connects during the rebind window → ECONNREFUSED, one registry re-read and one reconnect attempt before anything is sent; else `failed: unavailable`. This is not a resend (R13).
- S5.11 Claude receive channel dies → verified mechanism (F12, F30); the helper's death closes the inbox, so sends fail fast or end `unconfirmed`.
- S8.1 / S8.8 Kill. Herdr-launched session → `herdr pane close` is the kill path; it removes the pane shell, its foreground process, detached backgrounded descendants (F40) and the Bash a Claude abort leaves running (F14). S8.8 is therefore **supported** for Herdr-launched sessions and stays **ignored** only for user-opened sessions outside Herdr, where kill is a pid + birth-token signal and descendants are reported unknown.
- S9.13 Pane outlives the launcher → verified yes (F40). Launch needs no detach step.
- S9.12 Herdr daemon not running at launch → still untested (F40 rest); handling unchanged (fail with reason).

**New leaves**
- S2.15 The Claude helper cannot take its harness pid from its parent (F43) → identity minting must not use `getppid()` of the helper; the source of the harness pid + birth token is a fact gap (F43, Q-F10). Supported, pending.
- S5.15 Claude recipient busy → the mod acks after calling `$.prompt.submit` and must not await its resolution (F48); awaiting it would push every busy-recipient ack past the deadline (S4.11, S4.12).
- S9.15 Helper launched with the session env (F44) → the integration starts the helper with a controlled env; a helper that dies at start leaves the session `unreachable` and visible, harness unaffected (S1.1).
- S3.8 Tool process identity (F46): the process that runs a tool call (MCP server, CLI) must act as its owning session and never as another. If it cannot determine its owner, tools fail `not registered` (S4.14); they never send unattributed or guessed-sender messages.

**Envelope rows**

| Scenario | Supported / ignored | Reason | Re-entry condition |
|---|---|---|---|
| S8.8 descendants, Herdr-launched session | Supported (pane close) | F40 verified | — |
| S8.8 descendants, user-opened session outside Herdr | Ignored (reported unknown) | No descendant tracking outside a pane (F8) | Ajeesh asks for cleanup, or orphaned processes observed causing harm |
| S2.15 harness pid source | Supported, pending F43 | Identity minting depends on it | — |
| S5.15 ack without awaiting submit | Supported | F48 | — |
| S9.15 helper env | Supported | F44 | — |
| S3.8 tool process identity | Supported, pending F46 | R24 attribution | — |

**Revised counts.** 139 + 4 new leaves (S2.15, S3.8, S5.15, S9.15) + 1 split (S8.8 into Herdr / non-Herdr) = 144 leaves. Ignored: 5 (S1.5, S4.7.2, S8.8 non-Herdr, S10.3, S12.4). Supported: 139. Pending a fact: S2.6.3 (F11), S2.7.1 busy/`/reload-plugins` and S2.7.2 (F12 rest), S5.3 and S9.7 (F31), S7.6.2 rest, S6.11 OMP (F41), S9.12 (F40 rest), S2.15 (F43), S3.8 (F46/F47) = 10. S9.13 is no longer pending.
