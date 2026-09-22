# QA Plan — agentgrid omp Harness (checkpoint + raw)

## Source

- **Spec:** `docs/specs/dashboard/omp.md` — R18–R24.1, recovery-checkpoint revision.
- **Authority for the recovery model:** `tasks/2026-09-21-agentgrid-omp-harness/spec-delta.md`, section
  "Recovery-checkpoint amendment — 2026-09-22 (user decision, authoritative)": stateful per-invocation relay fold,
  hello + exactly one neutral checkpoint immediately after each hello, bounded native raw events, owner-scoped bye.
- **Acceptance source:** `tasks/2026-09-21-agentgrid-omp-harness/PLAN.md` §§1–3, 11 T0, 12 G0, 14.
- **Superseded, not authority:** the earlier thin-relay amendment text and the historical full-snapshot diagram.
- **Plan version:** task `T00` contract version 1.

## Feature summary

agentgrid can display oh-my-pi (omp) sessions as a third, opt-in, read-only harness. The user loads a relay
extension into omp; each extension invocation pushes one session hello, exactly one neutral current-state
checkpoint immediately after that hello (initial connect and every reconnect), bounded raw omp event lines as they
happen, and an owner-scoped bye on graceful shutdown. agentgrid reduces the checkpoint into one whole-state
observation and each accepted raw event incrementally, so a tile shows folded current state restored after a
reconnect or restart while never replaying missed event history. omp never fabricates attention, approvals,
identity, parentage, or completion, and its health is reported through its own header pair.

## How to read a case

Each case states externally observable setup, action, and outcome — never a function, file, or test-framework
mechanic. The heading names the priority and the owning requirement; **Then** is that case's observable acceptance
evidence (what a consumer of the boundary sees). The checkpoint may in places restate an earlier established case
where the new setup is what makes the outcome observable.

**Scale note.** `skill://writing-qa-plan`'s envelope of 15–25 cases is a typical width; this plan is wider because
`PLAN.md` §14 and contract `T00` v1 require every R18–R24.1 ordinary, boundary, and failure scenario plus a
traceability row for every requirement and every §14 clause. The case bodies stay at the skill's Given/When/Then
shape and name no implementation detail.

## Fixtures

| ID | Fixture |
|---|---|
| F1 | Extension absent: omp used normally with no relay extension loaded; opencode and Claude sessions live. |
| F2 | One relay invocation: a single extension-loaded omp session on the resolved socket, with a writer able to emit exact byte sequences. |
| F3 | Two relay invocations multiplexed over one socket, with distinct relay ids. |
| F4 | Owning and fenced connections: connection A owns a live id; connection B later sends a hello for the same id; A can still emit records. |
| F5 | Foreign connection: a connection that never sent a hello for the id whose records it sends. |
| F6 | Restart: agentgrid is stopped and restarted while an extension invocation keeps observing and folding, then its reconnect probe fires. |
| F7 | Tombstone: an id retired by an owner bye while agentgrid kept running; a variant holds the retired set at capacity. |
| F8 | Malformed, oversized, or slow clients: an over-bound line, a truncated / invalid-UTF-8 / unknown-type record, a line that never completes, and more than the connection bound. |
| F9 | One bad client beside good ones, with F2 sessions and live opencode and Claude sessions present. |
| F10 | Narrow terminal (too narrow for the whole omp header pair) and wide terminal (room for all three pairs). |
| F11 | Non-socket endpoint: a regular file, and separately a stale socket, at the resolved omp path. |
| F12 | Bind or path failure: the resolved omp location cannot be prepared or bound, while other harnesses are healthy. |
| F13 | Capacity pressure: the live-session bound reached, and the retired-id bound reached. |
| F14 | Records carrying excluded content (tool output bodies, provider message bodies, cost figures, thinking blocks, signatures, images, system prompts) beside otherwise valid fields. |
| F15 | Source-timestamp skew: `timestamp`/`created_at` values claiming a time an hour in the future or the past. |

## Requirement → case index

| Requirement | Cases |
|---|---|
| R18 — opt-in cooperative monitoring | TC-01, TC-45 |
| R19 — relay transport and wire shape | TC-02, TC-03, TC-04, TC-05, TC-14, TC-15, TC-47 |
| R20 — hello admission | TC-15, TC-16, TC-17 |
| R20.1 — single-owner fencing and publish gate | TC-27, TC-28, TC-29, TC-30 |
| R21 — disconnect and terminal records | TC-13, TC-18, TC-38 |
| R21.1 — tombstones and re-admission | TC-31, TC-32, TC-33, TC-34, TC-36 |
| R22 — checkpoint and raw mapping | TC-06, TC-07, TC-08, TC-09, TC-10, TC-11, TC-12, TC-28, TC-38 |
| R22.1 — freshness and locality | TC-17, TC-38, TC-39 |
| R22.2 — drops, no badges, no linkage | TC-19, TC-20, TC-21, TC-22, TC-23, TC-24 |
| R23 — bounded ingress and isolation | TC-23, TC-25, TC-26, TC-34, TC-35, TC-40, TC-41, TC-42, TC-43, TC-44, TC-45, TC-46 |
| R24 — health, completeness, distribution | TC-14, TC-33, TC-36, TC-48, TC-49, TC-50, TC-51, TC-52 |
| R24.1 — terminality and loss limits | TC-36, TC-37, TC-38 |
| PLAN §14 clean-cutover clause | TC-02, TC-24, TC-47, TC-48 |

---

## A. Ordinary lifecycle and mapping

### TC-01 — With no extension loaded, agentgrid is unchanged
**Priority:** MUST · **Traces to:** R18
**Given** F1, a user who has never loaded the relay extension, using omp normally
**When** agentgrid runs
**Then** no omp session ever appears, the omp header state reads off, opencode and Claude sessions are unaffected and show no error about omp, and no omp configuration file is created or modified.

### TC-02 — The socket location resolves in precedence order and both sides agree
**Priority:** MUST · **Traces to:** R19; PLAN §14 (no shared Claude socket)
**Given** F2 and an environment where the omp socket variable is set, and a second environment where it is unset but a runtime-dir location exists, and a third where only a home-state location exists
**When** each environment is used for one relay invocation and one agentgrid run
**Then** the explicit variable wins, otherwise the runtime-dir location is used, otherwise the home-state location is used; the relay and the listener select the same location in every environment, and neither ever selects the Claude socket location.

### TC-03 — No resolvable location turns omp monitoring off
**Priority:** MUST · **Traces to:** R19, R24
**Given** F2 with no explicit socket variable, no runtime-dir location, and no home-state location available
**When** agentgrid runs and the extension attempts to connect
**Then** omp monitoring is off (the omp header state reads off); there is no shared system-wide fallback and no implicit `/tmp` location, no omp session appears, and the other harnesses continue unchanged.

### TC-04 — Four line classes only, with one checkpoint immediately after each hello
**Priority:** MUST · **Traces to:** R19
**Given** F2, one loaded relay invocation
**When** the extension connects and emits its hello, then its checkpoint, then raw lines as activity happens, then its bye on graceful shutdown
**Then** the four classes are exactly hello, checkpoint, bounded raw lines, and bye; exactly one neutral checkpoint arrives immediately after the hello and no further checkpoints arrive during the session; nothing else the relay sends is taken as session state.

### TC-05 — Two sessions on one socket never bleed into each other
**Priority:** MUST · **Traces to:** R19
**Given** F3, two extension invocations with distinct relay ids over one socket
**When** each emits its own hello, checkpoint, and raw lines
**Then** two distinct omp tiles appear and neither session's prompt, action, usage, model, or text appears on the other's tile.

### TC-06 — The checkpoint restores folded current state on initial connect
**Priority:** MUST · **Traces to:** R22
**Given** F2 and a checkpoint whose fold holds an open turn with its start fact, one open tool, a full set of recent actions, cumulative usage totals, a last prompt, a final text, and a known model and title
**When** the hello and its checkpoint are received
**Then** after the hello alone nothing is published, and after the checkpoint the tile shows the open turn, the open tool with its action line, those recent action entries, the cumulative usage totals, the last prompt, and the final text and model/title — with no attention or badge and with no file list.

### TC-07 — Raw turn events open and close the running turn
**Priority:** MUST · **Traces to:** R22
**Given** F2, an admitted session
**When** a `turn_start` arrives, and later a `turn_end` carrying the turn's final assistant text
**Then** the tile reads running from receipt of the turn start; on the turn end the tile stops reading running and carries that turn's final assistant text, with no success or failure distinction shown on screen.

### TC-08 — Raw tool events open, name, and close tools
**Priority:** MUST · **Traces to:** R22
**Given** F2, an admitted session
**When** a `tool_execution_start` arrives for a tool, a second one arrives for another tool, and a `tool_execution_end` names only the first, with a `tool_call` fragment preceding a later start
**Then** each start opens one parallel tool showing its rendered action line; the newest open tool's line is the tile's current action; the first tool's file target contributes one per-turn file fact; the end closes exactly the named tool and neither the other open tool nor the turn; and a `tool_call` on its own changes nothing visible while letting the following start name its tool.

### TC-09 — Raw prompt and model events refresh the prompt line only
**Priority:** MUST · **Traces to:** R22
**Given** F2, an admitted session with no assistant model yet reported
**When** a `message_start` for a user message, a `before_agent_start`, an interactive `input`, and a `before_provider_request` arrive
**Then** each refreshes only the last-prompt line, none opens a turn, none raises a badge, and the provider request supplies the model name when no assistant message has reported one, while its message bodies are never shown.

### TC-10 — Assistant message output supplies model, text, and usage
**Priority:** MUST · **Traces to:** R22
**Given** F2, an admitted session
**When** a `message_end` for an assistant message arrives, and separately a `message_end` for another role
**Then** the assistant message end updates the model, the final assistant text, and the token usage totals (input, output, cache-read, cache-creation, total) with no cost figure displayed, while the other-role message end refreshes prompt and text evidence only.

### TC-11 — The task tool gets no special treatment
**Priority:** MUST · **Traces to:** R22
**Given** F2, a session that starts a `task` tool
**When** the task tool's call, start, and end arrive, and the child invocation reports separately
**Then** the originating tile shows only an ordinary tool call, action line, and close, with no progress or result rendering, and no other session's tile is created by those records.

### TC-12 — Child and peer sessions are independent top-level tiles
**Priority:** MUST · **Traces to:** R22
**Given** F3, a parent-spawned child invocation and its originating session
**When** the child emits its own hello, checkpoint, and bye
**Then** the child is its own ordinary top-level session with its own tile and lifecycle; the wire carries no parent field at all (the field is absent, not null-valued); and there is no correlation, hierarchy, tree, or cross-session aggregation, and the origin shows only its ordinary task tool activity.

### TC-13 — An owner bye removes the session exactly once
**Priority:** MUST · **Traces to:** R21
**Given** F2, a live session with one owning connection
**When** that connection sends a valid bye
**Then** exactly one removal is published and the tile disappears once; if the same bye is replayed, nothing further changes.

### TC-14 — While disconnected the relay keeps folding and retries with hello plus a fresh checkpoint
**Priority:** MUST · **Traces to:** R19, R24
**Given** F2 with the socket unavailable, activity happening in the omp session while it is disconnected, and a reconnect probe interval of 10 seconds
**When** the location becomes available again and the probe fires
**Then** the relay resends the hello plus one fresh checkpoint reflecting the folded state and then continues raw events; nothing missed is queued, replayed, or backfilled; there are no periodic snapshots and no liveness-only heartbeat; a quiet connected session may read stale under the core rules; and the relay emits no attention or liveness verdict and renders no display line.

### TC-15 — A hello admits the session and pre-hello records do nothing
**Priority:** MUST · **Traces to:** R20, R19
**Given** F5, a connection that never sent a hello for the id, and F2 for the admission path
**When** a raw line for that id arrives first, then a valid hello, then the checkpoint
**Then** the pre-hello line changes no session and creates nothing; the valid hello admits the session on that connection without opening a turn or proposing attention; and the checkpoint then establishes the displayed folded state.

### TC-16 — Malformed or over-bound hello fields are dropped category-only
**Priority:** MUST · **Traces to:** R20
**Given** F2 and hellos with an empty id, an id over 128 UTF-8 bytes, an empty working directory, a directory over 4096 UTF-8 bytes, and a missing required field; plus hellos exactly at both bounds
**When** each hello is sent on its own connection
**Then** every invalid hello is dropped category-only with no partial session and no fabricated identity and no other session changes; and the exactly-at-bound hellos are accepted and their sessions appear.

### TC-17 — Source timestamps never order records and never advance freshness
**Priority:** MUST · **Traces to:** R20, R22.1
**Given** F15, an admitted session, with `timestamp`/`created_at` values an hour in the future on some records and an hour behind on others
**When** the records arrive in an arbitrary order relative to those values
**Then** the tile reflects receipt order only, freshness follows local receipt time, and the skew alone produces no adapter-side stale or completion marker and no ordering change.

### TC-18 — Byes that must not terminate anything are dropped
**Priority:** MUST · **Traces to:** R21
**Given** F4 and F5, plus an id that was never admitted
**When** a bye arrives from a non-owning connection, from the fenced old owner, for a never-admitted id, and twice for a live session
**Then** no removal is published for the dropped byes, the duplicate changes nothing, and no session disappears that should not.

### TC-19 — Approval records change nothing and raise no badge
**Priority:** MUST · **Traces to:** R22.2
**Given** F2, a live session
**When** an approval request for a tool call arrives and then its resolution arrives, followed by an interactive `input`
**Then** nothing on the tile changes for the approval records, no permission badge appears, no approval result is assumed, and the following input updates the prompt line with still no permission or question badge.

### TC-20 — Null-id agent lifecycle records are dropped and infer no identity
**Priority:** MUST · **Traces to:** R22.2
**Given** F2, a live session
**When** an agent start and an agent end with no id arrive
**Then** nothing changes on any tile, no subagent identity or parentage is inferred, and no badge appears.

### TC-21 — Token and progress streams are never forwarded or shown
**Priority:** MUST · **Traces to:** R22.2
**Given** F2, a session running a message and a long-running task tool
**When** per-token message updates and tool progress updates occur
**Then** none of them is forwarded or shown, no per-token text and no progress line reaches the tile, and the task tool still shows only its call, action line, and close.

### TC-22 — Excluded payload content is never shown
**Priority:** MUST · **Traces to:** R22.2
**Given** F14, records carrying tool output bodies, provider message bodies, cost figures, thinking blocks, signatures, images, and system prompts beside otherwise valid fields
**When** those records are accepted
**Then** no excluded content appears on any tile, and only the valid mapped fields of each record take effect.

### TC-23 — Unknown, malformed, and truncated wire content is dropped category-only
**Priority:** MUST · **Traces to:** R22.2, R23
**Given** F8, an unknown record type, a truncated record, an invalid-UTF-8 record, and an accepted record carrying unknown extra fields
**When** each is received
**Then** the first three are dropped with no session created, changed, or closed; the unknown extra fields on the accepted record are ignored and never reinterpreted; and no diagnostic or tile surface reveals paths, payloads, or excluded content.

### TC-24 — No badge or invented fact ever appears from omp
**Priority:** MUST · **Traces to:** R22.2
**Given** F2, one ordinary full session running hello, checkpoint, every accepted raw kind, dropped kinds, and a bye
**When** the session is observed end to end
**Then** no Permission, Question, needs-you, or subagent badge appears at any point, and no approval, identity, parentage, completion, replay, or historical fact is fabricated.

### TC-25 — Text content is bounded adapter-side
**Priority:** MUST · **Traces to:** R23
**Given** F2 and records whose user, model, prompt, and action text exceed 500 characters, including text shaped optimistically by the relay
**When** the records are accepted
**Then** each text field is bounded by agentgrid itself, nothing is trusted from the relay, and no text longer than the bound is shown.

### TC-26 — Content rings hold their bounds
**Priority:** MUST · **Traces to:** R23
**Given** F2, a session producing more than 16 recent actions and more than 64 simultaneously open tools across turns
**When** the 17th action arrives and the 65th open tool starts
**Then** the 17th action drops the oldest entry so at most 16 recent actions remain, the 65th open tool is refused without evicting an open one, and file facts stay per-turn with at most one primary file fact per tool start, resetting at each turn start.

## B. Ownership, tombstones, recovery, and loss limits

### TC-27 — A hello fences the previous owner immediately but publishes nothing
**Priority:** MUST · **Traces to:** R20.1
**Given** F4, session owned by connection A showing a current action
**When** connection B sends a valid hello for the same live id
**Then** ownership transfers at hello receipt, nothing is published from that hello alone, and the tile still shows its last published state.

### TC-28 — The new owner's checkpoint replaces whole state and clears what it does not carry
**Priority:** MUST · **Traces to:** R20.1, R22
**Given** TC-27 with connection B's checkpoint following its hello, while the previously published state shows an older prompt, a final text, an open tool, and file facts from the current turn that the checkpoint does not carry
**When** the checkpoint is received
**Then** the tile refreshes once to the checkpoint's whole state: absent owned fields — the older prompt, the final text, the open tool, and the earlier per-turn file facts — are cleared rather than kept, the checkpoint's own turn, tools, recent actions, usage, prompt, text, and model/title are shown, unrelated state such as the session's identity and project is preserved, the session is never duplicated, and a later raw record still arriving from connection A changes nothing.

### TC-29 — Without a checkpoint, the first state-changing live event publishes
**Priority:** MUST · **Traces to:** R20.1
**Given** F4 where the new owner never sends a checkpoint
**When** its first state-changing live event arrives
**Then** that event publishes the session as one whole-state refresh, with no partial handoff and no duplicate tile.

### TC-30 — Late records from a fenced or foreign connection never overwrite newer state
**Priority:** MUST · **Traces to:** R20.1
**Given** F4 and F5 after B has published newer state
**When** A and the foreign connection each send records for the id
**Then** those records are dropped and never overwrite the newer state; and a repeat hello on the current owning connection refreshes membership without duplicating the session or resetting its displayed state.

### TC-31 — A retained tombstone blocks every line class and never resurrects the session
**Priority:** MUST · **Traces to:** R21.1
**Given** F7, an id retired by its owner's bye while agentgrid kept running
**When** a checkpoint, a raw line, and a bye for that id arrive without a new owning hello
**Then** nothing reappears and the retired session is never resurrected.

### TC-32 — A new hello re-admits the id fresh and stays gated
**Priority:** MUST · **Traces to:** R21.1
**Given** F7, a retained tombstone for the id
**When** a new valid hello for that id arrives on its own, and then its checkpoint
**Then** the hello alone publishes nothing; the checkpoint admits one fresh session that carries none of the retired session's actions, usage, or attention.

### TC-33 — A restart clears retired ids and a still-live invocation's fold crosses with it
**Priority:** MUST · **Traces to:** R21.1, R24
**Given** F6, an extension invocation that never sent a bye, stayed alive, and kept folding across an agentgrid restart
**When** its reconnect probe delivers hello plus a fresh checkpoint
**Then** the restart has cleared the retired ids, so nothing blocks the hello as re-admission; the session appears once with the folded state carried by that checkpoint — state crossing the restart, never replayed event history — and it is treated as that same still-live invocation continuing, which is not tombstone re-admission (contrast TC-36).

### TC-34 — The retired-id set is a bounded least-recently-used set with no age cap
**Priority:** MUST · **Traces to:** R21.1, R23
**Given** F13 with the retired-id bound reached, including one long-retired id that stays retained
**When** further ids are retired and the least-recently-used entry is evicted
**Then** at most the stated number of retired ids is retained, the least-recently-used one goes first, a retained tombstone blocks its id however old it is, and a restart clears the set.

### TC-35 — Live-session capacity rejects the newest excess without evicting
**Priority:** MUST · **Traces to:** R23
**Given** F13 with the live-session bound reached by existing tiles
**When** one further session's hello arrives
**Then** the newest excess admission is rejected, no existing state is evicted, and the existing tiles keep updating.

### TC-36 — A retired id's later hello is a new session with no continuation
**Priority:** MUST · **Traces to:** R24.1, R21.1
**Given** F7 whose tombstone was evicted, and separately F6 where that id had been retired by a bye before the restart so nothing is left to block it (unlike TC-33's never-retired invocation)
**When** a hello plus checkpoint for that same relay id arrives
**Then** it is admitted as a new session showing none of the retired session's actions, usage, or attention and is never treated as the retired session's continuation, with no cross-restart terminality; concurrent live claims for one id are ordered by receipt, not by source truth.

### TC-37 — Late attach reconstructs nothing before its checkpoint
**Priority:** MUST · **Traces to:** R24, R24.1
**Given** F2, an agentgrid run that attaches to a session whose activity started earlier
**When** the hello plus checkpoint arrive after that earlier activity
**Then** nothing predating the checkpoint is reconstructed — no earlier turns, tools, prompts, usage, text, or history appears — and the tile begins from the checkpoint's folded state.

### TC-38 — Reconnect restores folded state while losses stay inside the stated limits
**Priority:** MUST · **Traces to:** R21, R22, R22.1, R24, R24.1
**Given** F2 mid-turn with folded usage, prompt, text, actions, and open tools, and file facts from the current turn only
**When** the connection is replaced and the reconnect hello plus fresh checkpoint arrive, and separately a connection is dropped with no bye
**Then** the reconnect restores the folded usage, prompt, text, actions, and open tools while never replaying or backfilling missed event history, and loses at most the current turn's file observations because the file list resets at each turn start and is never checkpoint-restored; and the silent drop emits no removal, invents no closure, and leaves the tile aging through the core rules with no adapter-side stale, unavailable, or completion verdict.

### TC-39 — A checkpoint that changes nothing visible still counts as fresh receipt
**Priority:** MUST · **Traces to:** R22.1
**Given** F2, an admitted session whose folded state is identical to what the tile already shows, with no live activity after it
**When** the relay's reconnect hello plus a fresh but visibly identical checkpoint arrives
**Then** exactly one whole-state observation is applied with no duplicate and no visible change, and receipt freshness advances anyway, so the session counts as freshly received from that receipt and does not read stale because nothing changed.

## C. Transport bounds, scale, and isolation

### TC-40 — The per-line byte bound holds exactly at its limit
**Priority:** MUST · **Traces to:** R23
**Given** F8, one line exactly at the byte bound and one over it
**When** both are received
**Then** the at-bound line is accepted and its effect applies, while the over-bound line is dropped with no session change.

### TC-41 — A client that repeats over-bound lines loses only its own connection
**Priority:** SHOULD · **Traces to:** R23
**Given** F9, a client repeatedly sending over-bound lines beside good clients
**When** the bound is exceeded repeatedly
**Then** that client's connection is closed, the other clients' sessions keep updating, and no other session is disturbed.

### TC-42 — A connection that never completes a line is released
**Priority:** SHOULD · **Traces to:** R23
**Given** F8, a connection that stays idle past the 30-second per-line deadline without completing a line, beside good clients
**When** the deadline passes
**Then** that connection is released, its partial data changes no session, and the other clients' sessions keep updating.

### TC-43 — The connection bound makes extra clients wait rather than fail
**Priority:** SHOULD · **Traces to:** R23
**Given** F8 with the concurrent-connection bound reached
**When** further connections arrive, and later one bound connection closes
**Then** the extra connections wait for a slot instead of failing the harness, a freed slot admits a waiting connection, and existing sessions are unaffected throughout.

### TC-44 — A saturated shared channel stops the omp adapter and nothing else
**Priority:** MUST · **Traces to:** R23
**Given** F2 under sustained load beyond the adapter's downstream capacity, with opencode and Claude sessions live
**When** the shared channel saturates or closes
**Then** the omp adapter stops rather than buffering unboundedly, the process does not end, and opencode and Claude sessions continue.

### TC-45 — One misbehaving client never damages peers or other harnesses
**Priority:** MUST · **Traces to:** R23, R18
**Given** F9, one oversized, flooding, malformed, idle, or reconnecting client beside good omp sessions
**When** each misbehavior is exercised in turn
**Then** good omp sessions keep updating, opencode and Claude tiles are untouched, no failure of one omp client becomes an error on another harness's tile, and any omp-side failure degrades omp monitoring only.

### TC-46 — Endpoint cleanup never removes an endpoint it does not own
**Priority:** MUST · **Traces to:** R23
**Given** F11, a regular file at the resolved omp path, and separately a stale socket there
**When** the listener prepares and later shuts down
**Then** a non-socket path is never deleted or replaced, a stale socket is replaced only after the listener's own socket-identity check, and shutdown removes only the socket the listener itself bound, best-effort and ownership-checked.

### TC-47 — The omp socket is never shared with another harness
**Priority:** MUST · **Traces to:** R19; PLAN §14 (no shared Claude socket)
**Given** F2 and live Claude sessions, with an omp-shaped record sent to the Claude socket location and a Claude-shaped record sent to the omp location
**When** both are sent
**Then** no omp session is created from the Claude socket, no Claude session is created from the omp socket, each harness's sessions stay on its own channel, and neither harness's state changes from the other's records.

## D. Health and header

### TC-48 — The header reports omp through its own pair, never by color alone
**Priority:** MUST · **Traces to:** R24; PLAN §14 (no derived attention/periodic state)
**Given** F2 and F12, a run with the omp listener bound and accepting, and a run without it
**When** the header is observed in both runs
**Then** the bound run shows the listening omp state and the other shows the off omp state, each as a pair using both a shape and a text label so color is never the sole signal, and no periodic or derived state is involved.

### TC-49 — Narrow width omits the omp pair atomically
**Priority:** MUST · **Traces to:** R24
**Given** F10, a terminal too narrow for the whole omp pair, and a wider terminal with room for all three pairs
**When** the header is rendered at both widths
**Then** at the narrow width the entire omp pair is omitted rather than split or truncated, and at the wider width all three pairs are present.

### TC-50 — omp health never changes the other harness pairs
**Priority:** MUST · **Traces to:** R24
**Given** F12, a run whose omp listener fails to bind, beside healthy opencode and Claude sessions
**When** the header is observed
**Then** the omp state reads off and the opencode and Claude pairs are exactly what they would be without omp.

### TC-51 — An omp bind or path failure is category-only and non-fatal
**Priority:** MUST · **Traces to:** R24
**Given** F12, a location that cannot be prepared or bound
**When** agentgrid starts
**Then** omp monitoring is off with a category-only message that reveals no path, the process continues, and the other harnesses run normally.

### TC-52 — A restart re-discovers only sessions that reconnect
**Priority:** MUST · **Traces to:** R24
**Given** F6, several omp sessions of which some extensions reconnect after the restart and some never do
**When** the reconnecting extensions deliver hello plus checkpoint and then live events
**Then** each reconnecting session reappears from its hello plus checkpoint with its folded usage, prompt, and text restored and no event history replayed, and sessions whose extensions never reconnect never appear.

---

## Coverage matrix

| Requirement / PLAN §14 clause | Cases | Uncovered behavior |
|---|---|---|
| R18 opt-in, no config writes | TC-01, TC-45 | none |
| R19 socket, four classes, fold-and-retry | TC-02, TC-03, TC-04, TC-05, TC-14, TC-15, TC-47 | none |
| R20 admission, invalid hello, pre-hello drops, timestamp ordering | TC-15, TC-16, TC-17 | none |
| R20.1 fencing, publish gate, non-owner drops | TC-27, TC-28, TC-29, TC-30 | none |
| R21 silent disconnect, owner bye, drop rules | TC-13, TC-18, TC-38 | none |
| R21.1 tombstone, re-admission, LRU, restart | TC-31, TC-32, TC-33, TC-34, TC-36 | none |
| R22 checkpoint facts and raw mapping | TC-06, TC-07, TC-08, TC-09, TC-10, TC-11, TC-12, TC-28, TC-37, TC-38 | none |
| R22.1 receipt-time freshness, adapter ordering | TC-17, TC-38, TC-39 | none |
| R22.2 drop list, zero badges, no linkage | TC-19, TC-20, TC-21, TC-22, TC-23, TC-24 | none |
| R23 transport, content, capacity bounds, isolation, endpoint safety | TC-23, TC-25, TC-26, TC-34, TC-35, TC-40, TC-41, TC-42, TC-43, TC-44, TC-45, TC-46 | none |
| R24 health pair, atomic omission, restart discovery | TC-14, TC-33, TC-48, TC-49, TC-50, TC-51, TC-52 | none |
| R24.1 terminality scope and loss limits | TC-36, TC-37, TC-38 | none |
| §14 R18 clause | TC-01, TC-45 | none |
| §14 R19 clause | TC-02, TC-03, TC-04, TC-05, TC-14 | none |
| §14 R20–R20.1 clause | TC-15, TC-16, TC-17, TC-27, TC-28, TC-29, TC-30 | none |
| §14 R21–R21.1 clause | TC-13, TC-18, TC-31, TC-32, TC-33, TC-34, TC-35 | none |
| §14 R22–R22.2 clause | TC-06 … TC-12, TC-19 … TC-26, TC-28, TC-37, TC-38, TC-39 | none |
| §14 R23 clause | TC-23, TC-25, TC-26, TC-34, TC-35, TC-40 … TC-46 | none |
| §14 R24–R24.1 clause | TC-14, TC-33, TC-36, TC-37, TC-38, TC-48, TC-49, TC-50, TC-51, TC-52 | none |
| §14 clean-cutover clause | TC-03, TC-14, TC-17, TC-24, TC-47, TC-48 | Its behavioral content — no shared Claude socket (TC-47), no version/incarnation/sequence ordering fields (TC-03, TC-17), no derived attention, badge, or periodic state (TC-14, TC-24, TC-48) — is covered by these cases. Its remaining content is verification-process duty verified by document and tree inspection rather than by functional cases: no aliases or shims for superseded behavior, sole new-committed-test ownership, and the final full-toolchain claim at the closing gate.

## Out of scope

- Presenting, styling, or laying out omp tiles beyond the mapping facts above — those follow the shared dashboard rules.
- The relay's own packaging, marketplace entry, or installation steps.
- Historical sessions from before the extension was loaded, and any replay, backfill, or reconstruction of missed event history.
- Subagent trees, parent/child correlation, or cross-session aggregation — child sessions are ordinary independent sessions here.
- Any omp runtime behavior beyond the hello, checkpoint, raw-event, and bye records named in R19.
- The final build, test, lint, and format toolchain run and the contract-to-spec audit, which belong to the run's closing gate.
