# Agentgrid — omp Monitoring (Cooperative Push)

## Purpose
How agentgrid monitors oh-my-pi (omp) as a third, opt-in, read-only harness: omp cannot be polled, so a user-loaded extension pushes a session hello, one neutral current-state checkpoint immediately after each hello, bounded raw event lines as they happen, and a session bye over a local Unix socket multiplexed by relay session id. The extension keeps a per-invocation fold of its session's current state so the checkpoint restores it across reconnects — while disconnected it keeps folding and retries — but it derives no attention, needs-you, or liveness verdicts, renders no display lines, sends no periodic snapshots, and replays no event history. agentgrid reduces the checkpoint into one whole-state observation and each accepted raw event into the session's tile through the shared state rules every harness uses. This file specifies install-to-remove behavior, the receipt-order lifecycle without source incarnation or sequence fields, checkpoint facts and raw-event mapping with its drop list, the loss model for missed history, and what agentgrid will and will not claim — the seventh agentgrid spec file alongside overview, client, layout, visuals, interactions, and claude (see ../CLAUDE.md).

## Contents

- [Scope](#scope) — what this file covers and what it explicitly does not
- [Requirements](#requirements) — R18-R24.1
- [Opt-in cooperative monitoring](#opt-in-cooperative-monitoring) — R18
- [Relay transport and wire shape](#relay-transport-and-wire-shape) — R19
- [Hello admission and single-owner fencing](#hello-admission-and-single-owner-fencing) — R20-R20.1
- [Disconnect, terminal records, and tombstones](#disconnect-terminal-records-and-tombstones) — R21-R21.1
- [Attention, usage, and metadata mapping](#attention-usage-and-metadata-mapping) — R22-R22.2
- [Bounded ingress and harness isolation](#bounded-ingress-and-harness-isolation) — R23
- [Health, completeness, and distribution](#health-completeness-and-distribution) — R24-R24.1
No child spec files — this is a leaf file.
Source: `tasks/agentgrid-omp-harness.handoff.md`, `dev/omp-extension/PROTOCOL.md` (v0.3, raw omp event shapes), the conservative current-protocol and 2026-09-22 recovery-checkpoint decisions in `tasks/2026-09-21-agentgrid-omp-harness/spec-delta.md` (no version/incarnation/sequence fields; one checkpoint after each hello, raw events thereafter), and child-session evidence in `tasks/2026-09-21-agentgrid-omp-harness/subagent-spike.md` (separate extension invocations, no parent field on the wire; evidence only, not authority).

## Scope
Covered: what the user must do for omp monitoring to exist at all (R18),
the socket and relay record contract including the recovery checkpoint
(R19), which record opens, updates, or closes a session and which connection
is allowed to do so (R20-R21), what the checkpoint restores and what each
accepted raw event may change on screen and what is dropped instead (R22),
behavior when the extension is absent, malformed, slow, or overwhelming
(R23), and the documented completeness, loss, and health limits (R24).
Not covered: how omp sessions are laid out or styled after they cross the
boundary — presentation follows the shared rules (see visuals.md R6,
see layout.md R5.3); the extension's own installation packaging;
historical sessions from before the extension was loaded; replay or backfill
of event history missed while agentgrid was down or detached (explicitly not
promised — see R24); subagent trees or any parent/child linkage,
correlation, or aggregation — child sessions are ordinary independent
sessions (see R22); and anything about the omp runtime beyond the hello,
checkpoint, raw event, and bye records named in R19.

## Requirements

### Opt-in cooperative monitoring

- **R18** — omp monitoring is opt-in and cooperative: agentgrid shows an omp
  session only while the user runs omp with the agentgrid relay extension
  loaded. With no extension connected, agentgrid is unchanged for every
  other harness: no omp session ever appears, and omp absence is visible
  only through the header omp pair defined in R24 (`● omp` while the omp
  listener is bound and accepting, `○ omp-off` otherwise) and the documented
  setup path — never as an error on another harness's tiles. Neither
  starting nor running agentgrid installs, writes, or edits any omp
  configuration.

  Scenario: Given a user has never loaded the relay extension, when they
  start agentgrid and use omp normally, then agentgrid shows only opencode
  and Claude sessions, the omp health state reads off, and no omp
  configuration file is created or modified.

### Relay transport and wire shape

- **R19** — The extension reaches agentgrid over a Unix socket resolved in
  precedence order, exactly mirroring the Claude socket rule (see claude.md R15): the `AGENTGRID_OMP_SOCKET` environment variable
  first, then `$XDG_RUNTIME_DIR/dashboard-omp.sock`, then
  `$HOME/.local/state/dashboard/omp.sock`. When no location can be
  established, omp monitoring is off (R24) — there is deliberately no
  shared, system-wide fallback. Relay and listener must use the same
  resolution: the v0.3 `/tmp/agentgrid-omp.sock` default is superseded and
  must not be used unless it arrives through `AGENTGRID_OMP_SOCKET`. Records
  are UTF-8 newline-delimited JSON objects, one per line. The extension
  emits exactly four line classes: one `session_hello` per session (identity
  and working directory, resent on reconnect), exactly one neutral
  current-state checkpoint (`snapshot`) immediately after each hello on
  initial connect and on every reconnect, bounded raw omp event lines as
  they happen, and one `session_bye` on graceful shutdown. The extension
  keeps a per-invocation fold of its session's current state so the
  checkpoint restores it — while disconnected it marks itself disconnected
  internally, keeps observing and folding, and retries: its reconnect probe
  (every 10 seconds while agentgrid is down) resends the hello plus one
  fresh checkpoint, then continues raw events — it replays no event history
  and backfills nothing. There are no periodic snapshots and no
  liveness-only heartbeat: a quiet session may read `stale` under the core
  rules (see R22.1). The extension derives no attention, no needs-you or
  liveness verdicts, and renders no display lines. The checkpoint carries
  neutral facts only: the turn open fact (with its start fact when a turn
  is open), one fact per open tool (tool-call id, name, action-or-args
  fact, start fact), up to 16 recent tool-call/action facts, cumulative
  usage totals, the last prompt, the final text, and the model and title
  when known. It carries no derived attention, no parent, no cost figures,
  no tool or provider output bodies, no thinking blocks, no signatures, no
  images, no system prompts, and no per-turn file list (see R22). Multiple
  sessions multiplex over one socket, keyed by the extension-generated relay
  `session_id`. The verified raw line kinds are `turn_start`, `turn_end`,
  `message_start`, `message_end`, `before_agent_start`, `input`,
  `tool_call`, `tool_execution_start`, `tool_execution_end`, and
  `before_provider_request` (model field only) — what each may change is
  defined in R22, and everything else on the wire is accepted transport but
  dropped per R22.2 and R23. The extension strips only dangerous or unneeded
  large raw subfields before forwarding (provider message bodies, tool
  output bodies); it interprets no domain state, and every content bound is
  re-enforced adapter-side (R23).

  Scenario: Given the extension loaded in two live omp sessions sharing one
  socket path, when each emits its own hello, checkpoint, then raw event
  lines with distinct `session_id` values, then agentgrid shows two distinct
  omp sessions and neither session's fields leak into the other.

### Hello admission and single-owner fencing

- **R20** — A session is admitted only by a valid `session_hello` arriving
  on the connection that will own it. Identity is the omp harness tag plus
  the extension-generated relay `session_id` (see client.md R1.5): the relay id is generated per extension
  invocation and bounded at 128 UTF-8 bytes — its uniqueness rests on
  per-invocation state plus id uniqueness, not on source identity. A hello
  with an empty or oversized `session_id` (over 128 UTF-8 bytes), an empty
  or oversized `cwd` (over 4096 UTF-8 bytes), or a missing required field
  is rejected category-only — no partial session, no fabricated identity. A
  checkpoint, a raw event line, or `session_bye` for an id with no prior
  hello on that same connection is dropped without changing any session.
  Only the currently owning connection's records may mutate or close the
  session (R20.1); wall-clock `timestamp`/`created_at` values never order
  records and never advance freshness — receipt order is the only ordering
  authority, and source timestamps are display metadata only.

  Scenario: Given a connection that never sent a hello for id `abc`, when a
  `turn_start` for `abc` arrives on it, then no session appears and no other
  session changes; when that connection then sends a valid hello for `abc`
  followed by its checkpoint snapshot and live events, then one running
  `abc` session appears with the checkpoint's folded state.

- **R20.1** — Each tracked session has exactly one owning connection. A
  later valid hello for an already-tracked live id on a different
  connection transfers ownership immediately at hello receipt — the old
  owner is fenced at that instant — but publishes nothing until that new
  owner's checkpoint snapshot (or its first state-changing live event when
  no checkpoint was sent) arrives, which is applied as one whole-state
  upsert (see client.md R1.4). Records from any non-owning
  connection, including the fenced old owner, are dropped and can never
  overwrite the newer state. A repeat hello on the same owning connection
  refreshes membership without duplicating the session.

  Scenario: Given session `abc` owned by connection 1 showing action
  `editing: foo.rs`, when connection 2 sends a valid hello plus checkpoint
  for `abc`, then the tile refreshes to the checkpoint state once, is never
  duplicated, and a late tool event from connection 1 arriving afterwards
  changes nothing.

### Disconnect, terminal records, and tombstones

- **R21** — A connection closing, with or without any bye record, publishes
  nothing and claims nothing: sessions it owned keep their last published
  state and age through the core active window exactly like any other quiet
  session (see overview.md R3-R3.4) — the adapter invents no
  `Unavailable`/`Stale` marker of its own. Exactly one `Gone` tombstone is
  emitted if and only if a valid `session_bye` arrives on the session's
  current owning connection while the session is live. A bye from a
  non-owning connection, for a never-admitted id, a duplicate bye, or any
  record arriving after the tombstone is dropped. Reconnect (hello plus a
  fresh checkpoint snapshot, then live events on a new connection) re-owns
  per R20.1 and restores the extension's folded current state through that
  checkpoint while never replaying missed event history — and a silent
  disconnect never invents closure (see R24).

  Scenario: Given session `abc` owned by a connection that drops without a
  bye, when nothing further arrives, then no `Gone` is emitted and the tile
  ages out through the shared active window; given instead a valid bye for
  `abc` on its owning connection, when it is processed, then exactly one
  `Gone` is emitted and a duplicate bye changes nothing.

- **R21.1** — After a `Gone`, the id is retired behind a bounded,
  process-lifetime tombstone: while the tombstone is retained, a checkpoint
  snapshot, a raw event, or a bye for that id without a new owning hello is
  dropped and can never resurrect the retired session. Only a new valid
  hello re-admits the id, as a fresh session carrying nothing from the
  retired session — a new extension invocation starts a fresh fold — and
  publishing nothing until its checkpoint snapshot or first state-changing
  live event arrives (the activity revision restarts per client.md R1.4). A still-live invocation reconnecting after an agentgrid restart is
  not tombstone re-admission — the restart cleared the tombstones — and its
  checkpoint does bring its fold across the restart. At most 1,024 live sessions are admitted under the shared capacity rule (see client.md R1.4 — the newest excess admission is rejected without evicting existing state), and at most 1,024 retired ids are retained, least-recently-used first; restarting agentgrid clears both.
  There is no age cap: a retained tombstone blocks resurrection however old
  it is.

  Scenario: Given retired id `abc` whose tombstone is still retained, when a
  `tool_execution_end` for `abc` arrives with no new hello, then nothing
  reappears; when a new valid hello for `abc` arrives on its own, then still
  nothing is published; when its checkpoint snapshot for `abc` arrives on
  that owning connection next, then one fresh running `abc` session appears
  with none of the retired session's actions, usage, or attention.

### Attention, usage, and metadata mapping

- **R22** — The checkpoint becomes one whole-state observation that
  establishes the session's local turn epoch and restores its folded
  current state; raw events continue incrementally from there. All mapping
  lands on the shared snapshot fields (see client.md R1.4):
  canonical project identity resolved from the hello's `cwd` through the
  same cache and degraded fallback as the other adapters (see client.md R1.6). Raw relay JSON never crosses into the core.
  The mapping is:
  - `session_hello` admits the session (R20) with its working directory, the
    reported title when one is present (nothing is shown and nothing is
    fabricated when it is absent), and its creation time; it opens no turn
    and proposes no attention.
  - The checkpoint `snapshot`, arriving immediately after its hello,
    restores neutral folded facts only: the turn open fact (with its start
    fact when a turn is open), one fact per open tool (tool-call id, name,
    action-or-args fact, start fact), up to 16 recent tool-call/action
    facts, cumulative usage totals, the last prompt, the final text, and
    the model and title when known. It fabricates no attention and raises
    no badge, carries no parent, no cost figures, no tool or provider
    output bodies, no thinking blocks, no signatures, no images, no system
    prompts, and no per-turn file list — the file list resets at each
    turn start and is never checkpoint-restored, so at most the current
    turn's file observations are lost on reconnect.
  - `turn_start` opens the session's running turn: the tile reads running
    from receipt of this event.
  - `tool_execution_start` opens one parallel tool showing its rendered
    action line; the newest open tool's line is the tile's current action,
    and at most the tool's primary file path contributes one per-turn
    files-touched fact.
  - `tool_execution_end` closes exactly the named tool, error or not; it
    never closes another tool and never closes the turn.
  - `tool_call` on its own changes nothing visible: it only lets the
    following `tool_execution_start` name its tool.
  - `message_start` for a user message, `before_agent_start`, and
    interactive `input` each refresh the last-prompt line only; none opens a
    turn and none raises a badge.
  - `message_end` for an assistant message updates the model, the
    final-assistant text, and the token-usage totals (input/output/
    cache-read/cache-creation/total; no cost display — see
    overview.md R10); `message_end` for any other role refreshes
    prompt and text evidence only.
  - `before_provider_request` supplies the model name when no assistant
    message has yet reported one; its message bodies are stripped before
    forwarding and never shown.
  - `turn_end` closes the running turn carrying the turn's final assistant
    text; it distinguishes no success or failure outcome on screen — the
    tile simply stops reading running.
  - The `task` tool flows through the same generic tool mapping as every
    other tool — call, action line, close — with no progress
    special-casing: the originating session shows only its ordinary task
    tool call and activity.
  - Every admitted session renders as its own top-level tile: v1 keeps no
    parent linkage, so one session's records never create, change, or close
    any other session, and no arriving record ever fabricates a missing
    session. Parent-spawned child sessions are ordinary independent
    sessions: no `parent_id`, no correlation, no hierarchy, no tree, and no
    cross-session aggregation.

  Scenario: Given hello, its checkpoint restoring an open turn with one
  open tool plus usage and prompt facts, then `tool_execution_end`,
  interactive `input` of `fix it`, and `turn_end` carrying final text
  `done`, then the tile shows the checkpoint's folded state first, then
  stops reading running showing the `fix it` prompt and the `done` text.

- **R22.1** — Freshness is local receipt time of the accepted record (see client.md R1.4): the checkpoint receipt advances freshness even
  when it changes nothing visible. The core active window, the `stale`
  marker, and the `unknown` marker are derived by the core alone (see overview.md R3.4, see visuals.md R6.9-R6.10) — the
  adapter never publishes `Stale`, never derives `Unavailable` from silence,
  and never treats silence as completion. The checkpoint establishes the
  session's current local turn epoch; within one session the adapter orders
  turns with its own local counter, never with source timestamps or
  sequence fields: receipt order on the owning connection is the only
  ordering authority, and a late record from a fenced previous owner can
  never overwrite newer state.

  Scenario: Given a `turn_start` whose source timestamp claims to be one
  hour in the future, when the core classifies it, then freshness is
  measured from local receipt, the tile reads running from receipt, and no
  adapter-side stale or completion marker appears from the skew alone.

- **R22.2** — This release emits no `needs-you` badge of any kind from omp
  and fabricates none: approval records (`tool_approval_requested`/
  `tool_approval_resolved`, whose payload shapes are still uncaptured live)
  are dropped without changing any session until a live capture plus a spec
  delta defines their mapping — no approval result is ever assumed;
  null-id agent lifecycle lines (`agent_start`/`agent_end`) are dropped and
  no subagent identity is ever inferred; per-token `message_update` and
  `tool_execution_update` progress lines are never forwarded — the generic
  task tool treatment shows only call, action line, and close; tool output
  bodies, provider message bodies, cost figures, thinking blocks,
  signatures, images, and system prompts are stripped or dropped and never
  shown; unknown record types are dropped category-only. State is carried
  only in hello, checkpoint, raw, and bye records. Interactive `input`
  refreshes the last-prompt line as activity evidence only. No badge is
  ever inferred from message text or from silence (see visuals.md R6.7). A verified permission mapping waits on a later live capture of the
  approval payload shapes and a spec delta — it is not claimed here.

  Scenario: Given a live session, when a `tool_approval_requested` record
  for tool call `t1` arrives, then nothing on the tile changes and no
  permission badge appears; when an interactive `input` of `go on` arrives
  next, then the prompt line updates and still no permission or question
  badge appears.

### Bounded ingress and harness isolation

- **R23** — One malformed, oversized, slow, flooding, reconnecting, or
  misbehaving client can never stop other sessions or harnesses. Transport
  and content bounds are enforced adapter-side, which trusts nothing shaped
  by the extension: each JSONL line at most 64 KiB; each line must complete
  within a 30-second idle deadline; at most 32 concurrent connections; user,
  model, prompt, and action text bounded at 500 characters. The exact
  transport bound values are explicit product decisions (`[NEW]`, not
  extracted facts). The files-touched list is per-turn only (see R22): one
  primary file fact per tool start. The recent-actions ring holds at most
  16 entries (oldest dropped). At most 64 open tools per session and at
  most 1,024 live sessions are admitted through the shared reducer boundary
  (see client.md R1.4). A line over 64 KiB is dropped; a
  connection that repeatedly exceeds it is closed while others continue. A
  connection idle past 30 seconds without completing a line is released.
  Connections beyond 32 wait for a slot. A 17th action drops the oldest
  entry. A 65th open tool is refused without evicting an open one.
  Malformed, truncated, invalid-UTF-8, unknown-type, or otherwise
  bound-violating records are dropped category-only with no paths or
  payloads in diagnostics; unknown fields on an accepted record are
  ignored, never reinterpreted. A saturated or closed shared channel stops
  the adapter rather than buffering unboundedly or ending the process (see client.md R1.4). Bind, path-preparation, or permission failure
  degrades only omp monitoring, visibly through the R24 omp pair, while
  opencode and Claude continue. A stale socket is replaced only with the
  listener's socket-identity checks; non-socket paths are never deleted.
  Shutdown removes only the socket the listener itself bound,
  ownership-checked, best-effort.

  Scenario: Given two live omp clients where one sends a 100 KiB line and a
  third connection stays idle without completing a line, when the adapter
  enforces its bounds, then that oversized line is dropped while the other
  client's sessions keep updating; when the flooding client repeats
  oversized lines its connection is closed; when the idle connection stays
  idle past 30 seconds it is released — while opencode and Claude tiles are
  unaffected throughout.

### Health, completeness, and distribution

- **R24** — omp reports health through its own reporter, independent of the
  opencode and Claude reporters: bind success plus listener aliveness while
  the accept loop runs. The header shows one atomic omp pair using both a
  shape and text, so color is never the sole signal: `● omp` while
  listening, `○ omp-off` otherwise. When the available header width is
  insufficient the entire omp pair is omitted rather than split, and the omp
  state never changes the opencode or Claude pairs. A bind or path failure
  yields a category-only omp-off state with no paths in diagnostics; the
  process continues for the other harnesses. omp shows only sessions whose
  hello arrived while the adapter ran: a bye lost while agentgrid was down
  leaves the session to age through the core window (R21), and an
  agentgrid restart re-discovers sessions from fresh hellos plus checkpoint
  snapshots and live events — the checkpoint restores folded current state
  and no event history before the hello is replayed. Extension distribution
  (package, marketplace entry, or copied file) is documented outside this
  spec and changes nothing in the adapter.

  Scenario: Given agentgrid restarted while omp sessions kept running, when
  each extension's reconnect timer fires its hello plus checkpoint and the
  sessions emit live events, then each session reappears from that hello
  plus checkpoint with its folded usage, prompt, and text restored and no
  event history replayed, and sessions whose extensions never reconnect
  never appear.

- **R24.1** — Terminality is scoped to tombstone retention within one
  agentgrid process (R21.1): after tombstone eviction or a process restart,
  a hello plus checkpoint for the same relay id is a new session, and
  concurrent live claims are ordered by receipt, not by source truth.
  Reconnect restores folded current state through the checkpoint but never
  replays missed event history; late attach never reconstructs anything
  predating its checkpoint; and a silent disconnect never invents closure
  — open or running state ages through the core rules (see overview.md R3-R3.4) with no adapter-side verdict. This is an
  explicit limitation of this release, not a defect: without source-issued
  incarnation or sequence fields, permanent cross-restart terminality,
  source-authoritative ordering, and historical replay cannot be
  guaranteed. If any is later required, it needs a relay protocol change
  with a coordinated rollout — out of scope for this file.

  Scenario: Given retired id `abc` whose tombstone was already evicted,
  when a hello plus checkpoint for `abc` arrive, then it is admitted as a
  new session that shows none of the retired session's actions, usage, or
  attention — and is never treated as the retired session's continuation.
