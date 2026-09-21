# Agentgrid — Client / Harness-Adapter Contract

## Purpose

The full data contract between agentgrid's core (session tracking,
layout, rendering) and whatever is watching a coding-agent tool ("harness")
on the core's behalf. `overview.md` R1.3 only establishes that this boundary
exists; this file is the full contract — what an adapter must produce, how
sessions and projects are identified, how staleness is handled, and (for the
adapters that ship) exactly how the opencode adapter meets that contract and
how the opt-in, experimental Claude hook adapter meets the same boundary.
An implementer building the `HarnessAdapter` boundary and either adapter
should be able to work from this file without returning to the requirements
doc. This file does not repeat the exact rendered content
of a session snapshot (status vocabulary, tile text, nickname rules) — those
live in `visuals.md` and `layout.md`, per this spec tree's file split
(`docs/specs/CLAUDE.md`'s File organization table); this file owns the
boundary and delivery contract those fields travel over.

Source: `tasks/2026-09-01-opencode-dashboard.requirements.md`, R1.3 (full),
R1.4–R1.8, R4, R6.4–R6.6.

## Contents

- [Harness-adapter boundary](#harness-adapter-boundary) — R1.3 (full)
- [Session snapshot model](#session-snapshot-model) — R1.4
- [Session identity](#session-identity) — R1.5
- [Project identity](#project-identity) — R1.6
- [Staleness](#staleness) — R1.7
- [Harness-tag slot](#harness-tag-slot) — R1.8
- [The Claude hook adapter (opt-in, experimental)](#the-claude-hook-adapter-opt-in-experimental)
- [The opencode adapter's own mechanism](#the-opencode-adapters-own-mechanism) — R4-R4.1
- [Tool-call correlation (opencode adapter internals)](#tool-call-correlation-opencode-adapter-internals) — R6.4
- [Action-line rendering (opencode adapter internals)](#action-line-rendering-opencode-adapter-internals) — R6.5-R6.6
- [Known implementation gap: adapter's session-metadata source](#known-implementation-gap-adapters-session-metadata-source)

No child spec files — this is a leaf file in the tree; see `overview.md`
for the full six-file map.

## Scope

Covered: the `HarnessAdapter` boundary contract (R1.3 full), the session
snapshot delivery model (R1.4), session identity (R1.5), project identity
(R1.6), staleness (R1.7), the harness-tag slot (R1.8), and — specific to the
adapters that ship — the opencode adapter's REST/SSE mechanics (R4) and its
tool-call-to-action-line rendering (R6.4-R6.6), plus the opt-in, experimental
Claude hook adapter's lifecycle mapping (see [`claude.md`](claude.md)).

Not covered: the exact rendered content of a session snapshot (status
vocabulary, tile text, nickname rules) — those live in `visuals.md` and
`layout.md` per `docs/specs/CLAUDE.md`'s File organization table; this file
owns the boundary and delivery contract those fields travel over, not their
final on-screen form.

## Harness-adapter boundary

- **R1.3 (full)** — Agentgrid's core never talks to a harness's wire
  protocol directly. It depends on a shared boundary, the `HarnessAdapter`:
  one adapter per harness agentgrid can watch. An adapter's sole job is
  to watch its harness however that harness requires — the mechanism is
  entirely the adapter's own choice and invisible to the core (opencode:
  REST + SSE, see R4 below; a hypothetical future hook-based harness: a
  local listener its hooks POST to; another: file-tailing) — and to produce
  session snapshots (R1.4) in the shared shape.

  Everything harness-specific stays inside the adapter and never crosses
  into the core. This explicitly includes:
  - the needs-you/question-detection heuristic (owned by `visuals.md` R6.7)
    — a shared, text-based heuristic any harness with no real wire signal
    for "waiting on you" falls back to (opencode's `Stop` and Claude's
    `Stop` both re-derive it the same way, from the harness's own final
    text); a harness with an actual "waiting on you" signal reports it
    directly, not re-derived from text.
  - the call_id → name tool correlation (R6.4, this file).
  - tool-name-to-action-line rendering (R6.5/R6.6, this file).

  The core only ever receives the already-rendered result (e.g. a
  current-action string like `"editing: foo.rs"`), never a raw tool
  name/args pair. This is what stops a second harness's own tool vocabulary
  from leaking into the shared model through the back door.

  V1 builds the opencode adapter (meeting R4/R6.4/R6.5 below) against this
  boundary, plus an opt-in Claude hook adapter (`claude.md` R11-R17, mapped
  in this file) whose Unix listener is wired into agentgrid startup with
  T04; it remains opt-in, and its authenticated lifecycle evidence still
  depends on T05 — see ["The Claude hook adapter"](#the-claude-hook-adapter-opt-in-experimental)
  below. Nothing else is implemented; the core's data model must not assume
  SSE, a REST reconcile sweep, a hook-based listener, or any other
  harness-specific mechanism exists anywhere in its shape.

  One session identity is observed through exactly one adapter. Agentgrid does
  not merge two adapter inputs into one session machine, and adapters do not
  forward raw or normalized lifecycle inputs to one another.

  Scenario: Given a tool call arrives on the opencode adapter's SSE stream
  carrying a raw tool name and a JSON arguments object, when the adapter
  processes it and hands a session snapshot to the core, then the
  snapshot's current-action field contains only the already-rendered text
  (e.g. `"editing: foo.rs"`) — the raw tool name, the raw arguments, and the
  SSE event itself never appear anywhere in what the core receives.

  Scenario: Given two harnesses report the same native ID, when agentgrid
  admits them, then each is handled only by its own adapter and produces a
  distinct harness-qualified session rather than a merged lifecycle.

## Session snapshot model

- **R1.4** — Adapters push **session snapshots**, not fine-grained events:
  the full current state of one session (an upsert keyed by session identity,
  R1.5) or an explicit "session gone" message, all on one shared channel. The
  core stores only the latest snapshot per key, bucketed by project (R1.6),
  and recomputes layout every frame from current snapshots — it never patches
  a snapshot incrementally or holds state derived *from snapshot content*
  between frames (consistent with `layout.md`'s "no caching, no stability
  logic" behaviour, R5.4/R5.7).

  **Exception: identity-keyed allocation state.** This rule is about session
  *content* — the core must not accumulate or infer anything about a session
  beyond what its latest snapshot says. It does not prohibit small state
  keyed by identity rather than derived from content: the naming claim-map
  (`visuals.md` R6.8, forward reference) — which category each live project
  holds, which word each live session holds, and the cooldown bookkeeping
  behind it — is exactly this kind of state, and it lives here, at the core,
  not inside any adapter. It has to: cross-project category exclusivity
  (R6.8's second guarantee) requires visibility across every live project at
  once, which no single adapter has. `visuals.md` R6.8 defines the claim
  scheme's guarantees; this file owns the claim-map's lifecycle — created on
  a project's/session's first claim, released per R1.7's eventual staleness
  rule (forward reference), same as a snapshot would be.

  Exact snapshot field contents (title, status, current
  action text, etc.) are specified where they're rendered — `visuals.md`
  R6.3/R6.7/R6.8, `layout.md` R5.2/R5.3 — this file only specifies the
  delivery model: whole-state upserts or tombstones, one channel, no
  incremental events.

  A complete snapshot may be published because a real harness event was
  accepted, an external observation changed session semantics, or — for the
  Claude lane, the adapter that keeps a turn's vouching alive this way — the
  fixed 30-second open-turn/open-tool heartbeat in `overview.md` R3.4 became
  due.
  Every snapshot carries both active-window freshness (`last_updated`) and a
  monotonic per-session `activity_revision`. Real accepted harness events
  always advance the revision. Here “accepted” means a valid normalized event
  has reached an already-admitted session state machine—not merely that a raw
  record parsed. Malformed or unsupported records, stale replay, incomplete
  adapter-only fragments, and failed session admission do not advance it. A
  valid current event that reaches the machine advances it exactly once even
  when its semantic effect is a no-op or is refused by a safety bound. An external observation advances it only when
  the observation changes semantic or lifecycle state. A synthetic heartbeat
  (the Claude lane's) and an unchanged observation do not advance it. This
  distinction lets the core apply `W` to evidenced freshness while preserving
  dismissal across unchanged publications (`interactions.md` R7.2).

  For a real event, freshness is its local receipt time. For an external state
  observation, freshness is the source-authoritative update time represented by
  that observation; OpenCode REST uses `SessionInfo.time.updated`. When one REST
  response emits several companion facts, every snapshot derived from it uses
  that same source activity time — receipt time never replaces it. A companion
  observation whose source provides no activity evidence does not advance
  freshness at all, though its metadata facts are still delivered. An eligible
  synthetic heartbeat (the Claude lane's) uses its firing time. Enqueue time
  itself is not session
  activity. If enqueue fails, the adapter stops rather than recording output
  the core never received; already-accepted harness semantics are not rolled
  back. The next heartbeat deadline is still based on successful enqueue time.

  **Why not a fine-grained event stream.** The rejected alternative was a
  normalized event stream (session created/updated, tool-call
  started/finished, etc.) mirroring the harness's own wire events. It was
  dropped because an adapter already has to keep this same per-session state
  itself, to build things like the recent-actions ring and files-touched list
  (`layout.md` R5.3) — an event stream would fold that same state a second
  time inside the core, for no benefit: the core would just be
  reconstructing the same snapshot the adapter already built. At real usage
  scale (`overview.md` R5.8, ~8 sessions, redrawn every 250ms) snapshot
  chattiness costs nothing, so there's no performance case for the
  fine-grained alternative either. Anyone tempted to reintroduce a granular
  event bus into the core should read this as the reason it was rejected,
  not re-litigate it from scratch.

  Scenario: Given a session's tool call transitions from "shell running" to
  "shell finished", when the adapter reports this, then it sends one
  complete, replaced snapshot of that session's current state on the shared
  channel — not a "tool finished" event that the core would need to fold
  into some state it's tracking itself.

  Scenario: Given an adapter that keeps a turn's vouching alive by periodic
  updates and an open tool's snapshot has activity revision 12, when its
  30-second heartbeat is published, then the core receives a complete
  replacement snapshot with a newer `last_updated` and revision 12 — never a
  heartbeat event or incremental patch.

  Scenario: Given a heartbeat snapshot is prepared but its output enqueue
  fails, when the adapter handles that failure, then no heartbeat freshness
  reaches the core, the next heartbeat deadline does not advance, and the adapter runtime stops;
  no partial snapshot reaches the core.

  Scenario: Given an OpenCode `input.started` record has only stored a private
  name fragment, when no matching `called` record exists yet, then no activity
  revision changes; when the valid joined tool start reaches the session
  machine, then the revision advances exactly once for that tool start.

  Agentgrid admits at most 1,024 session machines and retains at most 64 open
  tools per admitted session. At either bound, the newest excess admission is
  rejected without evicting existing state; a gone message frees its session
  slot, and terminals for retained tool IDs continue to apply. Capacity
  rejection produces a category-only diagnostic and may be retried after a
  slot is freed. Agentgrid persists no machine state, so restarting it clears
  the registry. Dismissal does not free a slot.

  Scenario: Given one session already retains 64 open tools, when a 65th tool
  start reaches its machine, then its semantic admission is refused without
  closing any retained tool, its activity revision still advances once, and a
  complete snapshot is published;
  when a terminal later arrives for one retained ID, then that terminal still
  closes its matching tool.

  Scenario: Given 1,024 machines are retained and a new session arrives, when
  admission is attempted, then no existing machine is evicted and the new
  session is not shown; after a gone message frees a slot, a later event for
  that session may admit it, and restarting agentgrid also clears all retained
  machine state.

## Session identity

- **R1.5** — Session identity is the tuple `(harness kind, harness-native
  session id)`. The core does no cross-harness reconciliation: if a
  harness's own resume/restart behaviour produces a new native id for what a
  user would consider "the same session," making that continuity visible (or
  not) is that harness's adapter's problem, not the core's. Nickname hashing
  (`visuals.md` R6.8) uses this full tuple, not the raw id alone, precisely
  so two different harnesses can't collide on id format (e.g. both using
  small sequential integers).

  Scenario: Given two different harnesses each happen to produce a session
  with the native id `"123"`, when the core computes identity for each, then
  they are treated as two distinct sessions, because harness kind is part of
  the identity — no collision, no merge.

## Project identity

- **R1.6** — **[CONFIRMED by spike, see `tmp/2026-09-02-project-identity-spike/EVIDENCE.md`]**
  Project identity is the canonical git repository toplevel path of a
  session's working directory. If that directory is not inside a git
  repository, project identity falls back to the canonicalized working
  directory itself — never an adapter-specific placeholder (e.g. opencode's
  own internal `"global"` project id, which collides every non-git directory
  into one bucket; confirmed as the literal value opencode returns for any
  non-git session, per EVIDENCE.md's note on opencode's own `projectID`).

  **Canonicalization**, required before comparing any two paths for project
  identity:
  - Resolve symlinks.
  - Strip trailing slash.
  - Normalize case on case-insensitive filesystems.
    [REVIEW: this clause is evidence-confirmed-as-unverified — the spike's
    build machine (macOS APFS) is case-insensitive but case-preserving, so
    no fixture actually produced a case mismatch to exercise; see
    EVIDENCE.md, "Untested corner of R1.6's canonicalization clause".]
  - Apply the same canonicalization to git's own `--show-toplevel` output,
    not only to the input directory — both need it (e.g. macOS's `/var` is
    itself a symlink to `/private/var`, so an uncanonicalized toplevel and a
    canonicalized working-directory fallback would silently disagree on the
    same physical location).

  **Caching obligation (implementation note).** Resolving to git toplevel
  means spawning a subprocess (`git rev-parse --show-toplevel` against the
  session's directory). A session's directory→toplevel mapping cannot change
  during that session's lifetime, so the resolver must cache this mapping
  per session rather than re-spawning git on every snapshot or every redraw.
  The T01 spike measured correctness only, not call frequency — this
  obligation was never itself a tested requirement, only a documented
  implementation note from advisor review at the M1 milestone.

  **Worktree, subfolder, and subagent behaviour**, all confirmed by the T01
  spike against real opencode sessions and filesystem fixtures (repo root,
  subfolder, parent+subagent, explicit bridge `directory` param, symlink,
  two worktrees — 9 checks, all matched, see EVIDENCE.md):
  - Two git worktree checkouts of the same repository resolve to **different**
    toplevels and get **separate** project boxes. There is no
    worktree-merging logic anywhere in this resolution.
  - A session whose working directory is a subfolder inside a git repository
    (including a subfolder of a monorepo) resolves to that repository's
    single toplevel — it is grouped under the same project box as a session
    at the repo root, never split out per subfolder.
  - A subagent/child session inherits its parent's working directory
    exactly. Because project identity is a pure function of working
    directory, the child lands in the same project box as its parent
    automatically — no special-casing is needed at this layer (subagents are
    still handled specially at the session-identity/rendering layer, per
    R1.5 and `layout.md`'s R5.1/R5.6, just not here).

  Scenario: Given two sessions — one with a working directory at a git
  repository's root, another with a working directory in a subfolder of that
  same repository — when the adapter resolves project identity for each,
  then both resolve to the same canonicalized git toplevel path and are
  grouped in the same project box; given a third session running in a
  separate git worktree checkout of that same repository, when its project
  identity is resolved, then it resolves to a different canonicalized path
  (that worktree's own toplevel) and appears as a separate project box.

## Staleness

- **R1.7** — A session whose adapter is not keeping an open turn/tool alive
  (the Claude lane's heartbeat is the mechanism that does that; see R3.4)
  may not go silently stale forever because a push-only adapter missed a
  message. The core requirement, independent of any adapter's transport:
  track time-since-last-snapshot per session, and treat one that has gone quiet
  past a threshold as stale rather than assuming it is still accurate forever.
  An evidenced open turn/tool is the explicit exception described below: while
  the adapter still vouches for it, it stays on screen without needing any
  periodic publication to do so — `overview.md` R3.4 keeps it there from the
  liveness its attention carries. How long that lasts depends on what attests
  it: a turn attested by a real event on a channel that reports every
  completion lasts until its terminal arrives, even if that terminal is lost,
  while a turn only ever seen open by a point-in-time REST reading lasts while
  that reading is inside `W` — afterwards the session is shown as unknown, not
  assumed still current (R4). The opencode adapter's former 60-second REST reconcile sweep is now a
  temporary non-mutating divergence checker (R4): it observes and logs whether
  reactive state agrees with REST but never repairs, admits, or publishes.
  A dropped SSE connection self-corrects through the reconnect-triggered
  resync (idle-timeout-driven, typically within 60s), not through that checker.
  The opt-in Claude hook adapter is push-only: it has no REST to reconcile
  against, so this rule is what keeps its sessions from freezing on a missed
  message forever. The core's active-window reclassification (R3)
  currently treats long-quiet Claude sessions as idle; the adapter itself
  records receipt timestamps and removes nothing.
  Step one of the Claude liveness replacement additionally carries each hook's
  direct-parent process identity (PID plus birth token, or explicit unknown)
  and runs a read-only comparison against this raw lease category. The
  comparison is diagnostic only: it never publishes, removes, admits, marks
  `Gone`, advances heartbeat scheduling, or changes health, and this step
  leaves the lease and 30-second heartbeat authoritative. The comparison is
  recorded as the four mutually exclusive process classes and the raw lease
  category separately; `PID_DEAD_WHILE_ATTENTION_BEARING` and
  `RECYCLED_PID_WHILE_ATTENTION_BEARING` are distinct named safety findings
  for the later deletion step, while recycled or alive processes in other
  lease categories remain recorded evidence only.

  Synthetic freshness is not proof of new harness activity. Under R3.4, an
  adapter that keeps a turn's vouching alive by periodic updates (the Claude
  lane) can generate synthetic complete
  snapshots for a turn evidenced by a real start event, or an open tool, until
  its own terminal is received. If that terminal is dropped, those snapshots
  can continue indefinitely; agentgrid does not infer a terminal or expire the
  adapter-owned lifecycle. A session whose adapter vouches for an open turn
  without any publication at all is visible on the same terms — it too stays
  until an authoritative fact closes it. The user can dismiss the tile without
  affecting the
  session, and heartbeats do not reopen that dismissal (`interactions.md`
  R7.2). This deliberate behavior does not settle the separate long-term
  stale-session removal policy below.

  [REVIEW: OPEN, see requirements doc — the exact staleness threshold and
  its on-screen treatment (dimmed? a distinct status? dropped from view
  entirely?) are not decided. T05 owns the final policy and its evidence.
  The opencode divergence checker is diagnostic only and does not repair stale
  state; this becomes load-bearing once the opt-in Claude adapter is enabled.]

  Cross-reference: `visuals.md` R6.8's naming-claim scheme depends on
  whatever this rule eventually decides — both claim layers there (project→
  category, session→word) must release their claim when a session is judged
  stale under this rule, not only on an explicit "gone" tombstone, or a
  silently-stale session leaks its claimed seat forever.

  Scenario: Given a session's last snapshot arrived long enough ago to cross
  the (not-yet-decided) staleness threshold, when agentgrid evaluates
  that session, then it is treated as stale rather than assumed current —
  the exact threshold value and the resulting on-screen treatment are
  `[REVIEW: OPEN, see requirements doc]`.

## Harness-tag slot

- **R1.8** — When sessions from more than one harness kind are present at
  the same time, each tile reserves a small slot identifying which harness
  that session came from. The slot must exist in the tile layout so this
  isn't a retrofit later. The slot is hidden/absent whenever only one
  harness kind is present in the current data — the default render, since
  the Claude adapter is opt-in (T04 wires its listener into startup, but
  sessions appear only once the user configures hooks).

  [REVIEW: OPEN — the exact glyph and its placement within the tile are not
  decided; that's a `visuals.md`/`layout.md` tile-content-ladder detail to
  design once a second adapter actually renders live data.]

  Scenario: Given only the opencode adapter is active — the default, since
  Claude monitoring requires the user to configure hooks — when
  agentgrid renders any tile, then no harness-tag glyph is shown; given a
  build with Claude hooks configured and both harness kinds live at the
  same time, when agentgrid renders a tile, then a small reserved slot
  identifies which harness that session came from — exact glyph and
  placement `[REVIEW: OPEN]`.

## The Claude hook adapter (opt-in, experimental)

Claude monitoring is a second, opt-in harness in this spec tree
(`claude.md` R11-R17). Its adapter is implemented on exactly this
`HarnessAdapter` boundary, and T04 wires the Unix listener into agentgrid
startup: normal startup opens the user-scoped listener and starts the
adapter, alongside the `agentgrid claude-hook` hook command (R11), so a
configured hook's events reach agentgrid. Claude sessions still appear
only after the user configures hooks — the capability is opt-in, and
nothing at startup reads or writes Claude configuration; the hooks the
user adds are the sole switch (R11-R12). The adapter remains an
experimental capability pending T05's authenticated end-to-end evidence.

The adapter accepts the fifteen events listed in `claude.md` R13 and maps them
onto the shared snapshot stream. Event-specific lifecycle and attention
semantics are defined by `claude.md` R13; bounded content fields and their
privacy limits are defined by R14-R15. Depending on the event, snapshots may
carry identity, attention, current action, recent actions, question content,
tool content, or assistant text; fields not supplied by an event remain absent
or unchanged rather than being treated as universally empty. This section does
not duplicate the Claude event matrix.

`SessionEnd` removes the session and emits a `Gone` tombstone — the same
whole-state upsert / tombstone contract R1.4 defines, exactly as the opencode
adapter uses it.

Snapshots carry identity (`HarnessKind("claude")` + harness-native id, R1.5),
canonical project identity resolved through the same `ProjectIdentityCache`
as the opencode adapter (R1.6, including the same documented degraded
  uncanonicalized fallback when a cwd cannot be resolved), and `created_at`
  and semantic timestamp bases from local hook receipt times
  (`claude.md` R14). `last_updated` records real-event receipt time or an
  eligible synthetic heartbeat's firing time. Content and
activity fields are populated only where an accepted event provides them and
remain absent or unchanged otherwise. The adapter records receipt timestamps
but implements no expiry or removal of its own: R3's active/idle window
reclassification, computed by the core from `last_updated`, is the provisional
treatment.

[REVIEW: T05 owns the final stale-session policy (the R1.7 threshold and
its on-screen treatment) and the authenticated lifecycle evidence
(successful-turn behavior, subagent identity, async-hook viability,
exit-path reliability — `claude.md` R17). Until T05
closes, this adapter makes no completeness claim: it shows only sessions
whose hook events were delivered while the adapter ran, and it cannot
verify authenticated Claude behavior.]

Scenario: Given the opt-in Claude hooks are configured and a `SessionEnd`
envelope arrives for a session the adapter has seen, when the adapter
processes the envelope, then it removes that session and emits one `Gone` —
the same tombstone contract the opencode adapter uses for a session that
vanished from its server.

## The opencode adapter's own mechanism

**This section is opencode-adapter-specific, not a core requirement — see
R1.3's boundary above.** It describes how the opencode adapter meets the
`HarnessAdapter` contract; nothing here constrains how any other adapter
(including the Claude hook adapter above) would meet the same contract.

- **R4** — The opencode adapter fetches sessions via one
  `GET /api/session?limit=500` request (no cursor pagination is implemented)
  and per-session details on zoom, then keeps them live via `GET
  /api/event` SSE plus a fixed 60-second **non-mutating divergence checker**.
  The checker repeats enumeration and newest-message probes, compares each
  REST observation with the maintained projection, and logs
  `UNDER-REPORT`, `OVER-REPORT`, `INCOMPARABLE`, `SUPERSEDED`, and
  `UNRESOLVED` samples plus cumulative coverage to stderr. It never admits a
  route, publishes a snapshot, changes observation markers, updates health, or
  advances a fence/generation. A sample whose existing reactive
  `input_watermark`/detail snapshot changes during the REST observation is
  `SUPERSEDED` and emits no directional finding. An unavailable probe is
  `INCOMPARABLE`, never agreement or divergence; a successful REST observation
  against maintained `Unknown` is `UNRESOLVED`.
  On every SSE reconnect (T11:
  `tasks/2026-09-19-invariant-rebuild-completion/contracts/
  T11-reconnect-resync-mechanism.md`), the adapter tears down the old
  connection and lists sessions through the same unfiltered call cold start
  uses. A global list failure leaves existing state untouched and retries the
  complete resync with backoff before opening a replacement SSE subscription.
  A per-session newest-message probe or full-history failure is selective:
  healthy listed sessions commit their replacement observations, a tracked
  failed session keeps its prior snapshot unchanged, and a newly listed
  failed session is not admitted without an established current turn.
  Tracked failures are retried independently with capped backoff after the
  replacement SSE subscription opens; those retries never delay or recycle
  the global subscription. REST and SSE phases of the reconnect itself never
  run concurrently.
  Correctness comes from the reactive SSE and reconnect-resync paths; the
  checker is a temporary falsification instrument, not a repair mechanism.
  This diagnostic exists only because opencode exposes a pollable REST API — a
  push-only adapter (e.g. a hook-based harness) has no equivalent and relies
  on R1.7's staleness rule instead.
  Every accepted SSE input, detail request, and reconnect resync participates
  in one adapter-owned local monotonic operation order. A newer SSE input for
  a session invalidates an older detail response; a newer detail request
  invalidates its predecessor; and reconnect resync advances the existing
  response watermark. Acceptance and snapshot publication occur on one
  serialized adapter commit path. A failed, malformed, or superseded
  response changes nothing and emits no snapshot or gone message. The
  checker reads the existing detail snapshot (including the SSE-advanced
  `input_watermark`) before and after its observation and never mints a
  competing ordering token.

  A list response may prove absence only in the reactive reconnect path when
  it is the newest valid, complete resync and no newer per-session SSE/detail
  input supersedes it. A response at the current 500-record limit is treated
  as potentially capped: listed sessions may update, but absence produces no
  gone message. The checker does not infer absence from an unlisted route.
  After a valid gone message, late SSE alone cannot recreate the session; a
  current successful REST detail response proving existence can re-admit it.
  REST observations can update descriptor and turn facts but never fabricate a
  per-tool completion. Observation fields distinguish “not established” from
  “explicitly absent”: a failed/omitted dependent fetch preserves existing
  content, while a successful current response may explicitly clear content it
  proves absent.

  SSE and REST ordering remains entirely private to this adapter. Every valid
  session-scoped SSE frame carries OpenCode's durable per-session sequence.
  The adapter rejects a missing, duplicate, or decreasing sequence before it
  changes fragments or session state. A forward gap is accepted without
  reconstructing the missing events and schedules a fenced REST detail refresh.
  Even an otherwise ignored event kind advances this private source watermark,
  preventing an older lifecycle frame from arriving behind it.


  A REST response can establish that a turn is open now without establishing
  when it actually started. If an exact SSE start is already known, that basis
  is preserved. Otherwise the first accepted open observation becomes the
  displayed activity-time basis and identical later polls do not restart it.
  What a REST response may *assert* is bounded by what the wire actually says:
  the session's newest message attests an open turn only when it is an
  assistant message the wire has not marked terminal. A newest **user**
  message (a request the wire says nothing about), a session whose history is
  empty, a probe that was not made and a probe that failed all establish
  **nothing** about the turn — they are reported as the explicit unknown state
  (`visuals.md` R6.9), never assumed open, at any age: how recent an
  observation is cannot turn an unsupported assertion into evidence. An open
  turn so established is a reading, not a promise — it stays current only
  while its own source activity time is inside `W`, and past that the session
  is shown as unknown rather than still running (`overview.md` R3.4). An open
  turn attested by a real SSE event is the standing exception: a healthy SSE
  stream reports every completion, so such a turn stays current until its
  terminal arrives or a reconnect resync re-derives it.
  A current terminal observation closes the turn, records its terminal
  attention verdict, and drops every open tool by construction (revised
  2026-09-14 — a terminal observation and an open tool can no longer coexist
  in a session's tracked state; a prior revision of this rule preserved open
  tools across a terminal, which let an orphaned tool badge survive a turn
  the harness had already ended). The terminal verdict is the attention kind
  from the observation if present, or `None` for an ordinary close; this
  verdict replaces any prior verdict entirely and is stored for display
  only while the session remains idle — the next turn start drops it by
  construction. Valid removal and REST-proven re-admission allocate a fresh
  session machine and source watermark. A durable sequence reset while the
  native session is still admitted is rejected rather than guessed to be a
  new epoch.

  Scenario: Given the opencode adapter's SSE connection silently drops
  without either side detecting the break at the transport level, when the
  adapter's own idle-read timeout (60s of no bytes) elapses and the
  connection is torn down, then the adapter lists sessions before opening a
  replacement SSE subscription. A failed global list leaves existing state
  untouched and retries the complete resync with backoff, without opening
  SSE. A failed newest-message probe or full-history request for one listed
  session leaves that tracked session's prior snapshot unchanged, does not
  admit a newly listed session, still publishes healthy listed sessions, and
  does not delay the replacement subscription; the failed tracked session is
  retried independently after that subscription opens.

  Scenario: Given the opencode adapter reconnects after any SSE break, when
  its reconnect resync is still in flight, then no new SSE subscription
  exists yet — the two are never concurrently active for the same
  reconnect. Once the replacement subscription opens, a delayed retry
  response is accepted only if its existing detail fence and response
  watermark still match; newer SSE or resync truth discards it without a
  snapshot.

  Scenario: Given a session whose newest message is a user message the
  assistant never answered, when the adapter reads that session over REST,
  then it reports the turn as unknown rather than running, however recently
  the request was sent; given a session whose newest message is an assistant
  message still being produced, then it reports the turn open; given such an
  observation-only open turn and no further activity for longer than `W`,
  then the session is shown as unknown until a newer observation or event
  attests it again.

  Scenario: Given a session has one open tool and an active turn, when a
  REST response reports the turn's terminal, then the tool closes along with
  the turn in the same observation — no open tool ever survives past its
  turn's terminal.

  Scenario: Given a detail request starts and a newer SSE event for the same
  session is accepted before that detail response returns, when the older
  response arrives, then it is discarded without changing session state or
  publishing a snapshot.

  Scenario: Given the adapter has accepted durable sequence 42 for a session,
  when reconnect replay delivers sequence 41 or 42, then the frame changes
  nothing; when sequence 45 arrives, then it is accepted, the missing 43–44
  events are not invented, and a fenced REST detail refresh is scheduled.

  Scenario: Given REST first discovers a running session without a captured
  execution-start event, when agentgrid publishes it, then the running elapsed
  basis is the first accepted observation time and is not described as the
  actual turn start; when an identical poll arrives later, that basis and the
  activity revision remain unchanged.

- **R4.1** — A session whose current tool call is opencode's built-in
  `question` tool (the ask-the-user tool — see R6.6) reads as needing the
  user regardless of what the wire's own running/idle timing says. Confirmed
  directly against a live opencode2 session: while `question` sits
  unanswered, the session's `outcome`/`idle` fields keep reporting the turn
  as still running, indefinitely — the tool holds the turn open on the wire
  for as long as it waits. That wire claim is not a screen-presence claim:
  agentgrid renders the session as `NeedsYou { Question }`, a badge whose
  presence the window `W` decides through the still-open turn it masks
  (`overview.md` R3.4). Because the correlated question tool remains open,
  that badge carries the turn's current liveness, so the session stays
  visible as needing the user for as long as the tool waits — with no
  republished snapshot and no refreshed timestamp; once the matching tool
  success (or any other authoritative close) arrives, ordinary `W` demotion
  applies again. The
  tool name is itself a harness-reported fact
  the adapter can see directly, so it overrides the running/idle read rather
  than falling through to it. [REVIEW: the general mechanism this overrides
  — deriving `Running` from wire timing, and `NeedsYou`'s `question` flag
  from a text heuristic on the final assistant message once a turn has
  ended — has no R-number of its own anywhere in this spec tree yet, despite
  being implemented; this entry covers only the new `question`-tool
  override, not a backfill of that pre-existing mechanism.]

  Scenario: Given a session's current tool call is `question` and its wire
  `outcome` is still absent (still running by wire timing alone), when the
  adapter builds that session's snapshot, then it reads as needing the user,
  not running.

  Scenario: Given that question call later emits `session.tool.success` with
  the same call ID, when the adapter accepts it, then only that open tool and
  its correlated question wait close; a turn terminal by itself does not close
  any open tool.

## Tool-call correlation (opencode adapter internals)

- **R6.4** — Confirmed field shapes on opencode's SSE wire: a
  `session.tool.input.started` event carries `{id, name}` — this is the only
  event that carries the tool's name. A `session.tool.called` event carries
  `{id, input}` (the call's arguments) with no name at all. The two are
  joined by the shared `id` (the call id), scoped per session.

  The opencode adapter keeps a per-session `call_id → name` map: populated
  when `input.started` arrives, consumed when the matching `tool.called`
  arrives (to build the display line — see R6.5), then dropped once
  consumed. The agentgrid core never sees the raw SSE events or this map —
  only the already-rendered action line, inside the session snapshot (R1.4).
  This tracking is in addition to the SSE consumption already needed for the
  terminal `session.execution.*` events (R4).

  After the joined start, `session.tool.progress` and
  `session.tool.success` are correlated by the same session-scoped call ID.
  Progress records activity for that tool without opening or closing another
  ID. Success closes only its matching open tool. Ordinary tools may overlap;
  completing one does not complete another, and a whole-turn terminal closes
  no tool. No per-tool failure or cancellation shape is specified without a
  capture. Name fragments are bounded: at most 256 per session and 8,192 in
  total; an excess new fragment is rejected without evicting an existing one
  or inventing a tool start.

  A duplicate start for an already-open ID is idempotent when its facts match
  and rejected without mutation when they conflict. A repeated success for an
  already-closed ID changes no semantic state. Neither can rotate the action
  history, reopen a completed tool, or affect another ID.

  Scenario: Given a `session.tool.input.started` event with `id: "call_1"`,
  `name: "edit"` arrives, followed later by a `session.tool.called` event
  with `id: "call_1"`, `input: {path: "foo.rs", ...}`, when the adapter
  processes both, then it produces the rendered line `"editing: foo.rs"`
  from the joined id and discards the `call_1` entry from its map — the agentgrid core's
  snapshot carries only that rendered line, never `"edit"`,
  `"call_1"`, or the raw input object.

  Scenario: Given ordinary calls `call_1` and `call_2` are both open, when a
  `session.tool.success` arrives for `call_1`, then `call_2` remains open and
  the session remains running.

## Action-line rendering (opencode adapter internals)

- **R6.5** — Coarse tool → action-line mapping, built only from tool names
  confirmed on the wire (verbatim from the requirements doc):
  - `shell` → `input.command`, single line, collapse newlines to `" · "`,
    truncate to tile width with `…`.
  - `edit` → `"editing: "` + basename of `input.path` (fall back to the full
    relative path if it fits).
  - `question` → `"asking: "` + the first entry's `question` text from
    `input.questions` (verbatim model wording, no rendering invented; a
    call can carry more than one question, only the first is shown).
  - any other/unrecognized `name` → `"running: <name>"` (generic fallback,
    no arg parsing).

  The action line updates on each `tool.input.started` → `tool.called` pair;
  it holds its last value between tool calls and after tool/turn terminals.
  A terminal does not clear it or replace it with an outcome. The next joined
  tool call moves the previous line into recent actions and becomes the new
  current action; a gone message removes the session and all of its content.
  No per-tool detail beyond this mapping (no diff
  preview, no truncated grep pattern, etc.) is in scope — that's R6.6's
  phase 2.

  Scenario: Given a session's most recent tool call is `shell` with
  `input.command: "cargo test\n--release"`, when the adapter builds the
  action line, then it renders `"cargo test · --release"` (newlines
  collapsed to `" · "`), truncated with `…` if it exceeds the tile's
  available width.

  Scenario: Given the current action is `editing: foo.rs`, when that tool and
  then its turn finish, then the line remains `editing: foo.rs`; when the next
  tool starts, then the old line moves into recent actions and the new tool's
  line becomes current.

- **R6.6** — Full tool-name vocabulary confirmed to exist on opencode's wire:
  `shell, edit, grep, write, skill, subagent, glob, patch, read, question`.
  Confirmed live `input`/`success` shapes for 8 of the 10 — `shell, edit,
  grep, write, skill, subagent, read, question` — see
  `docs/internal/opencode-sse-event-catalog-2026-09-01.md` §3 for the exact
  field shapes of the first 7; `question`'s shape (`input.questions[]`, each
  with `header`/`question`/`options[].{label,description}`) was confirmed
  separately, live, on 2026-09-07 (this entry's own source) — the
  2026-09-01 catalog predates this tool and does not mention it. `question`
  is opencode's built-in ask-the-user tool; see R4.1 for the attention-state
  consequence of a session currently blocked on one.

  [REVIEW: OPEN — `glob` and `patch` are unconfirmed. Both were offered to
  the model in the same test session that confirmed the other 7, but it
  chose not to use either (picked `grep` over `glob` for a text search, had
  no multi-hunk diff task that would justify `patch` over `edit`). A more
  targeted prompt (e.g. "find all *.txt files" to force `glob`; "apply this
  3-hunk diff" to force `patch`) is needed to confirm their shapes.]

  [REVIEW: OPEN — per-tool action-line formatting beyond R6.5's `shell`/
  `edit` rules is deferred to phase 2 for all of `grep, write, skill,
  subagent, glob, patch, read`. Until that phase-2 design happens, R6.5's
  generic `"running: <name>"` fallback covers every one of these tools.]

  Scenario: Given a `grep` tool call completes — a tool with a confirmed
  wire shape but no dedicated action-line rule yet — when the adapter builds
  the action line, then it falls back to R6.5's generic form
  `"running: grep"` rather than inventing a grep-specific rendering; the
  same applies to `write, skill, subagent, read, glob,` and `patch` until
  their phase-2 formatting is designed.

## Known implementation gap: adapter's session-metadata source

[REVIEW: see deferred.md] The MCP bridge already has its own model of a
session's metadata — a `SessionInfo` struct at `src/opencode.rs:29` — but it
only deserializes `id, outcome, time, cost, tokens, title`. It silently
drops `location`, `projectID`, and `subpath` even though the opencode server
sends all three on every session response (confirmed by the T01 spike, which
had to curl the server directly instead of using the bridge's own tools —
see EVIDENCE.md, "Why direct curl instead of the MCP tools for part 1").

This matters here because R1.6 (project identity, above) depends on reading
`location.directory` for every session, and the opencode adapter has no
other source for it. Building the opencode adapter means extending this
struct (or reading the server's session response independently of it) to
carry `location`, `projectID`, and `subpath` through. This is an M3
implementation task, not yet scoped elsewhere — recorded in
`tasks/2026-09-02-opencode-dashboard/deferred.md` (T01 section) and in the
requirements doc's Open Questions as `[OPEN, M3-relevant]`.

## Unavailable current-turn observation (R4 / R1.4)

When session enumeration succeeds but the message observation required to
establish the current turn is unavailable (probe failure, omitted dependent
fetch, or failed full-history fetch), the adapter publishes the retained
session details with an explicit per-session `Unavailable` observation marker.
The marker is not a turn claim: consumers must not display the session as
`Running` or ordinary `Idle` while it is set. A successful newer observation
that establishes the current turn clears it; metadata and permission events
that do not establish turn truth do not. A late failed response rejected by
the adapter's existing detail/sweep fence cannot re-set a marker over newer
truth. This per-session marker is distinct from the global harness health
state.
