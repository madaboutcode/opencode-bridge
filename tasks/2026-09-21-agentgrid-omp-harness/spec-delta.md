# Spec Delta — 2026-09-21-agentgrid-omp-harness (conservative current-protocol)

Cycle decision: ship the conservative current-protocol contract (Candidate B).
No relay protocol change: no per-message version, no incarnation/sequence
fields. Receipt order is the ordering authority within one agentgrid process.

## ADDED
- **R18** (omp.md): opt-in cooperative monitoring — sessions appear only while
  the relay extension is loaded; absence visible via the R24 header omp pair
  only.
  reason: handoff goal + Main's conservative-scope decision; mirrors claude.md R11.
- **R19** (omp.md): socket resolved AGENTGRID_OMP_SOCKET →
  $XDG_RUNTIME_DIR/dashboard-omp.sock → $HOME/.local/state/dashboard/omp.sock
  → off, no shared fallback; relay and listener must use the same resolution;
  v0.3 /tmp default superseded. JSONL, 5 s snapshot / 10 s reconnect cadence,
  multiplexing, three authoritative records; granular records are activity
  evidence only per R22.2.
  reason: Main decision 1 + claude.md R15 precedent; resolves the
  user-scoped-vs-/tmp contradiction the validator flagged.
- **R20** (omp.md): hello-only admission with identity bounds; pre-hello
  snapshot/bye dropped; receipt order authoritative; source timestamps
  display-only.
  reason: lifecycle rules A1; resolves design-model open questions on
  admission/ordering against client.md R1.5 instead of new protocol fields.
- **R20.1** (omp.md): single owning connection; later valid hello fences old
  owner at receipt; no publish until new owner's first full snapshot.
  reason: lifecycle rules A2/A3; no-resurrection hard constraint.
- **R21** (omp.md): disconnect publishes nothing; owner-only scoped bye emits
  exactly one `Gone`; reconnect resyncs without replay.
  reason: lifecycle rules A4/A5; no-false-completion + overview.md R3-R3.4
  ownership (core alone derives W/Stale/Unknown).
- **R21.1** (omp.md): exactly 1,024 retired native IDs, LRU-evicted, no age
  cap; hello-gated re-admission as a fresh session; restart clears.
  reason: Main decision 2; extends client.md R1.4 capacity regime (live 1,024
  evidenced in registry.rs; the retired-1,024 cap itself is a [NEW] product
  decision). The proposed 60-minute age cap was rejected — no evidence.
- **R22** (omp.md): snapshot-only mapping (project cache + degraded fallback,
  parent_id metadata, no raw JSON crossing); child-before-parent and
  no-cascade rules.
  reason: handoff product goal bounded by client.md R1.3/R1.4/R1.6 and
  overview.md R10 (no cost display, no tree UI).
- **R22.1** (omp.md): receipt-time freshness; core alone derives W/stale/
  unknown; silence never completion.
  reason: rejects the handoff/PROTOCOL 15 s adapter-side expiry (Unavailable/
  Stale derived adapter-side, LivenessBasis/Stale forged from
  attention_detail) because overview.md R3-R3.4 and client.md R1.7 already
  assign that ownership to the core.
- **R22.2** (omp.md): v1 emits NO needs-you badge of any kind from omp.
  Approval/input records and snapshot-claimed needs_you advance freshness as
  activity evidence only; input additionally updates the prompt. Verified
  permission mapping waits on a later live capture + spec delta.
  reason: Main decision 3; PROTOCOL.md unverified-events section — refused to
  spec a conditional Permission feature on guessed shapes
  (agentgrid-relay.ts approval handler). Replaces the earlier
  permission-conditional wording.
- **R23** (omp.md): settled bounds — 64 KiB per JSONL line; 30 s per-line idle
  deadline; 32 concurrent connections; 64 most-recent files (oldest dropped);
  20 most-recent actions (oldest dropped); 64 open tools + 1,024 live sessions
  per client.md R1.4; 500-char text caps per relay evidence. Exact
  drop/close/refusal behavior defined; channel-full stops the adapter without
  ending the process; omp-only degradation; socket-identity-checked
  stale/cleanup.
  reason: Main decision 4. Live-1024/64-tools evidenced in client.md R1.4 +
  registry.rs; relay 500-char/20-ring evidenced in agentgrid-relay.ts. The
  64 KiB / 30 s / 32-conn / 64-file / 20-action numbers are [NEW] product
  decisions with stated arithmetic (worst valid snapshot < 32 KiB → 64 KiB is
  ~2× headroom; 30 s = 6 missed 5 s heartbeats; 32 covers 4× R5.8 scale).
- **R24** (omp.md): separate omp health reporter; self-contained header omp
  pair (`● omp` / `○ omp-off`, atomic, narrow-width omission, never alters
  other pairs); discovery-less completeness; restart resync; distribution
  documented outside spec.
  reason: health.rs has only opencode/Claude reporters; claude.md R17
  completeness precedent.
- **R24.1** (omp.md): explicit process-scoped terminality limitation; scenario
  uses observable fresh-name/no-continuity result (validator fix).
  reason: the one guarantee incarnations would have bought; stated as a
  limitation rather than a silent claim.
- Structural: omp.md gained an explicit `## Requirements` container with the
  seven thematic sections demoted to `###` beneath it; Contents anchors now
  match every heading including the restored `Relay transport and wire shape`.
  No requirement semantics changed by this restructure.

## MODIFIED
- None. All existing stable R-numbers preserved unchanged.

## REMOVED
- None.

## QA
- No QA plan exists for omp (glob over tasks/**/qa*, docs/specs/**/qa*
  found none). No re-derivation claimed or recorded. A QA plan derived from
  omp.md R18-R24.1 will be needed before the conductor build phase.

# Thin-relay amendment — 2026-09-22 (user decision, authoritative)
> SUPERSEDED by the `Recovery-checkpoint amendment — 2026-09-22` at the end
> of this file (user decision, authoritative). Retained below as history;
> its thin-relay clauses (`no extension fold`, `no snapshots ever`, `live
> events only`, `native session_id`, 20-action bound) no longer describe the
> contract — omp.md R19-R24.1 as amended below win.

User decision: the omp extension is a thin relay — `session_hello` +
bounded raw omp event lines + `session_bye` only. No extension-local
full-state folding, no periodic snapshots, no heartbeat state, no derived
attention/tools/files/usage/text/action. agentgrid reduces accepted raw
events through the existing shared session-state rules. Loss without
replay is a chosen limitation, stated in R24/R24.1, not a defect.
R-numbers are stable (R18-R24.1 preserved); R18 unchanged.

## MODIFIED
- **R19** (omp.md): line classes `session_hello` + full `snapshot` (after
  every change and every 5 s) + `session_bye`, granular lines ignored for
  state → `session_hello` (resent on reconnect) + bounded raw event lines
  (`turn_start`, `turn_end`, `message_start`, `message_end`,
  `before_agent_start`, `input`, `tool_call`, `tool_execution_start`,
  `tool_execution_end`, `before_provider_request` model-only) +
  `session_bye`; no snapshots, no heartbeat state. Reconnect probe still
  every 10 s but resends hello only — replays nothing, backfills nothing.
  Extension strips only large raw subfields (provider/tool bodies);
  interprets no domain state.
  reason: user's 2026-09-22 thin-extension decision — do not retain
  extension-local folding or snapshots from the previous design.
- **R20** (omp.md): pre-hello drop covers "`snapshot` or `session_bye`" →
  "raw event line or `session_bye`"; scenario's "`snapshot` arrives" →
  "`turn_start` arrives" and "hello followed by a full snapshot" → "hello
  followed by a `turn_start`".
  reason: thin-relay decision — snapshots no longer exist on the wire.
- **R20.1** (omp.md): new owner's first publish gate "first valid full
  snapshot … published as one whole-state upsert" → "first state-changing
  live event … applied as one upsert"; scenario snapshot → live tool event.
  reason: thin-relay decision — resync is live-events-only, no snapshot.
- **R21** (omp.md): "keep their last snapshot" → "keep their last published
  state"; "Reconnect (hello plus full snapshot …) resyncs full state" →
  "Reconnect (hello plus live events …) resumes live events only: nothing
  missed is replayed or reconstructed".
  reason: thin-relay decision — no snapshot resync exists; loss model
  stated exactly.
- **R21.1** (omp.md): tombstone-blocked lines "a snapshot or bye" → "a raw
  event or bye"; re-admission gate "first full snapshot" → "first
  state-changing live event"; scenario added (tombstone gate on a stray
  `tool_execution_end`, hello alone publishes nothing, a following
  `turn_start` opens a fresh session with restarted actions/usage/attention).
  reason: thin-relay decision — same wire-vocabulary change as R20/R21.
- **R22** (omp.md): full-snapshot field mapping (project cache, parent_id
  metadata, actions, title, model, usage, prompts, text, files, timestamps;
  child-before-parent arrival and no-cascade rules) → per-raw-event mapping
  (hello admits; turn_start opens running; tool start/end open/close named
  tools; tool_call is assembly-only; message/input lines refresh prompts,
  text, model, usage; turn_end closes the turn with final text; no outcome
  distinction; v1 has no parent linkage — every session is top-level, records
  never create/change/close another session). Scenario rewritten to the
  live-event sequence.
  reason: thin-relay decision — agentgrid maps verified raw events into the
  existing shared reducers; subagent/parent linkage unsupported in v1.
- **R22.1** (omp.md): added adapter-local turn counter: receipt order on the
  owning connection is the only ordering authority; late records from a
  fenced owner can never overwrite newer state. Scenario's "`running`
  snapshot" → "`turn_start`".
  reason: thin-relay decision — source timestamps never order; adapter-local
  epoch only, no wire sequence fields.
- **R22.2** (omp.md): blanket "approval/input/snapshot-needs_you advance
  freshness as activity evidence" → explicit drop list: uncaptured approval
  shapes dropped with no fabricated result; null-id agent lines dropped with
  no inferred identity; per-token message_update never forwarded; tool and
  provider bodies, cost, thinking blocks, signatures, images, system prompts
  stripped/dropped; unknown types dropped category-only. Interactive `input`
  refreshes the prompt line as activity evidence only. No badge of any kind
  still emitted. Scenario rewritten to approval-drop then input-updates-prompt.
  reason: thin-relay decision — drop/ignore unverified or unmappable
  events/fields; fabricate nothing. Verified permission mapping still waits
  on live capture + delta.
- **R23** (omp.md): content bounds "as documented by the extension"
  (500-char caps shaped extension-side) → all bounds enforced adapter-side,
  which trusts nothing shaped by the extension; added 65th-open-tool refusal
  without evicting an open tool.
  reason: thin-relay decision — transport bounds stay in the adapter;
  content/render/file/tool/action bounds live in the adapter; the extension
  strips only dangerous/large raw subfields.
- **R24** (omp.md): restart resync "fresh hello-plus-snapshot pairs" →
  "fresh hellos plus live events with no history before them … usage,
  prompts, files, and text restart from the newly observed events";
  scenario's "hello plus snapshot" → "hello … and live events".
  reason: thin-relay decision — resync carries strictly less history than
  the snapshot design; stated exactly.
- **R24.1** (omp.md): "hello plus snapshot for the same native id is a new
  session" → "hello plus live events … is a new session"; added thin-loss
  rule: late attach and reconnect never reconstruct missed turns, tools,
  prompts, usage, or text, and silent disconnect never invents closure —
  open/running state ages through core rules with no adapter-side verdict.
  reason: thin-relay decision — the loss model is a chosen limitation of
  the thin extension.
- Structural: Purpose/Scope rewritten for raw-event reduction (no polled or
  snapshot source; replay/backfill explicitly out of scope); Source cites
  PROTOCOL.md raw shapes and the 2026-09-22 decision; Contents Scope line
  and R22/R24 section titles updated (raw-event mapping; loss limits);
  "Not covered" now excludes replay/backfill, subagent trees, and anything
  beyond hello/raw/bye.
  reason: thin-relay decision — front matter must not promise snapshots.

## ADDED
- None. No new R-numbers; the mapping lives inside R22/R22.2 text.

## REMOVED
- None by number. Functionally removed without renumbering: extension-side
  snapshot emission, 5 s snapshot heartbeat, extension-derived attention /
  tools / files / usage / text / action lines, snapshot-claimed `needs_you`
  handling, `parent_session`-to-`parent_id` mapping, child-before-parent and
  no-cascade guarantees, and snapshot-based resync — all deleted in place
  per the thin-relay decision.

## QA
- No QA plan exists for omp yet (see prior QA note). Re-derivation must use
  this amended spec (raw-event mapping, drop list, loss model), not the
  snapshot version.

# Recovery-checkpoint amendment — 2026-09-22 (user decision, authoritative)

User decision, superseding the thin-relay amendment above (retained as
history): the omp extension keeps a per-invocation fold of its session's
current state and emits exactly one neutral recovery checkpoint
(`snapshot`) immediately after each hello — on initial connect and on every
reconnect — then bounded raw omp event lines as they happen, with
`session_bye` on graceful shutdown. No periodic snapshots, no event-history
replay, no liveness-only heartbeat (quiet sessions may read `stale` under
the core rules). agentgrid reduces the checkpoint into one whole-state
observation (establishing the local turn epoch) and each accepted raw event
incrementally through the shared session-state reducers. Subagent scope
settled: every omp session — parent-spawned child or not — is an ordinary
independent top-level session; the originating session shows only its
ordinary task tool call and activity. Zero parent_id mapping, correlation,
hierarchy, tree UI, cross-session aggregation, or inferred linkage in v1.
R-numbers stay stable (R18-R24.1); R18 unchanged.

Evidence intake (agent://OmpIndependentAudit, evidence-backed repair
source): stateful per-invocation extension fold with reconnect-time
hello-plus-checkpoint already in dev/omp-extension/agentgrid-relay.ts;
checkpoint-neutral field set sized to the shared SessionObserved vehicle
(crates/dashboard/src/session_state/events.rs SessionObserved,
SessionMetadataUpdated, ToolStarted, EventCause::ExternalObservation);
recent-actions ring resolved to the canonical 16 (the reducer's cap in
crates/dashboard/src/session_state/machine.rs, not the extension's 20);
files-touched scoped per turn with one file fact per tool start (the
shared ContentObservation deliberately excludes files_touched);
identity is the extension-generated relay session id (the omp
session_start payload carries no id at all — subagent-spike.md); settled
subagent scope (children are separate extension invocations with no parent
field on the wire — subagent-spike.md H1/H3, cited as evidence only, not
authority; the spike's child-identity-forwarding and hello-correlation
recommendations are explicitly rejected for v1).

Superseded thin-relay clauses (in place, per stable-numbering rule): `no
extension fold`, `no snapshots ever`, `replays nothing and backfills
nothing` for folded state (still true for event history), `live events
only` resync, `native session_id` wording everywhere, `first
state-changing live event` gates without a checkpoint alternative,
`carrying nothing from before` without the fresh-fold / live-restart
distinction, `usage/prompts/files/text restart from newly observed
events`, `never reconstruct missed turns/tools/prompts/usage/text`
without the checkpoint-restore exception, `fresh name` claim, `source
Running proposal` sentence, 20-action / 64-file / `65th file or 21st
action` bounds text, repeat-oversize/idle conflation, and
`tool_execution_update/progress` special-casing for subagents.

## MODIFIED
- **R19** (omp.md): `exactly three line classes and keeps no folded session
  state … no state snapshots … reconnect probe resends the hello only` →
  four line classes (hello, one neutral checkpoint `snapshot` immediately
  after each hello on initial connect and every reconnect, bounded raw
  events, bye); per-invocation fold of current state kept for the
  checkpoint; while disconnected the extension keeps folding and retries
  every 10 s with hello plus one fresh checkpoint, then raw events — replays
  no history. No periodic snapshots and no liveness-only heartbeat. Checkpoint
  facts enumerated: turn open/start fact; one fact per open tool
  (tool-call id, name, action-or-args fact, start fact); up to 16 recent
  tool-call/action facts; cumulative usage; last prompt; final text;
  model/title when known. Excludes derived attention, parent, cost, outputs,
  thinking, signatures, images, system prompts, per-turn file list.
  reason: recovery-checkpoint decision — reconnect restores folded current
  state, never event history.
- **R20** (omp.md): pre-hello drop `a raw event line, or session_bye` → `a
  checkpoint, a raw event line, or session_bye`; `native session_id` →
  extension-generated relay session id (per-invocation + UUID uniqueness,
  not source identity); scenario `hello followed by a turn_start` → hello
  followed by its checkpoint snapshot and live events.
  reason: checkpoint is a gated line class; identity mislabeling fix.
- **R20.1** (omp.md): publish gate `first state-changing live event` →
  `checkpoint snapshot (or first state-changing live event when no
  checkpoint was sent) applied as one whole-state upsert`; scenario gated on
  the checkpoint. Owner-fencing mechanics unchanged.
  reason: checkpoint establishes the new owner's whole state.
- **R21** (omp.md): `Reconnect (hello plus live events …) resumes live
  events only: nothing missed is replayed or reconstructed` → `Reconnect
  (hello plus checkpoint snapshot, then live events) restores the folded
  current state while never replaying missed event history; silent
  disconnect never invents closure`. Disconnect-publishes-nothing,
  keep-last-published plus core aging, and all bye-drop rules unchanged.
  reason: precise recovery semantics — folded state restored, history not.
- **R21.1** (omp.md): tombstone-blocked lines `a raw event, or bye` → `a
  checkpoint snapshot, a raw event, or bye`; publish gate gains the
  checkpoint alternative; `carrying nothing from before (actions, usage, and
  attention restart)` → `carrying nothing from the retired session — a new
  extension invocation starts a fresh fold`, with the explicit note that a
  still-live invocation reconnecting after an agentgrid restart is NOT
  tombstone re-admission and DOES bring its fold; scenario re-gated on the
  checkpoint. Tombstone regime (1,024 LRU, no age cap, restart clears)
  unchanged.
  reason: fresh-fold vs live-restart distinction; checkpoint is gated too.
- **R22** (omp.md): added checkpoint mapping bullet (one whole-state
  observation; restores usage/text/prompt/actions/open tools/model/title;
  fabricates no attention or badge; establishes the turn epoch); `file
  paths that tool targets join the files-touched list` → per-turn, at most
  one primary file fact per tool start; checkpoint-restoration limitation
  stated (per-turn list resets at TurnStarted, never checkpoint-restored);
  `task` tool flows through the generic tool mapping with no progress
  special-casing; final no-parent-linkage bullet kept and hardened
  (`parent_id`, correlation, hierarchy, tree, aggregation all excluded).
  Every per-raw-event mapping bullet unchanged.
  reason: checkpoint mapping; shared-reducer file semantics; settled
  subagent scope (generic task tool only).
- **R22.1** (omp.md): deleted `A source Running proposal stays a proposal
  until the core's window rules classify it` (no source proposals exist);
  added checkpoint receipt advances freshness and the checkpoint establishes
  the local turn epoch. Receipt-time freshness, core-alone stale/unknown,
  adapter-local counter, fenced-owner protection unchanged.
  reason: stale leftover sentence removal; epoch semantics.
- **R22.2** (omp.md): wording-only — `state carried only in hello/raw/bye`
  → `hello/checkpoint/raw/bye`; `tool_execution_update` named alongside
  `message_update` as never-forwarded progress lines. Drop list, no-badge,
  no-fabrication, and the pending live-capture gate unchanged.
  reason: four-class vocabulary; generic tool treatment.
- **R23** (omp.md): `20 most-recent actions (21st drops oldest)` → 16
  (17th drops oldest); files bound re-scoped per turn (one primary file
  fact per tool start); ownership restated (transport/content bounds
  adapter-side; 1,024-session / 64-open-tool capacities at the shared
  reducer boundary per client.md R1.4); flooding vs idle scenario split
  (repeat-oversize → close; idle >30 s → release); quantitative before→after
  deltas: `at most 64 most-recent files per session` → per-turn file facts
  only; `65th file or 21st action drops the oldest` → `17th action drops
  the oldest`; `All of these bounds are enforced adapter-side` → split
  ownership sentence. Transport values, drop/close/refusal structure,
  category-only diagnostics, 500-char text bound, channel-saturation sink,
  degradation, and cleanup rules unchanged.
  reason: canonical 16-ring; bound-ownership accuracy; scenario conflation
  fix.
- **R24** (omp.md): `fresh hellos plus live events with no history before
  them … usage, prompts, files, and text restart from the newly observed
  events` → `fresh hellos plus checkpoint snapshots and live events: the
  checkpoint restores folded current state and no event history before the
  hello is replayed`; scenario reworded (folded usage/prompt/text restored,
  no history replayed). Reporter, header pair, category-only failures,
  distribution-outside-spec unchanged.
  reason: restart recovery restores the fold.
- **R24.1** (omp.md): `hello plus live events for the same native id` →
  `hello plus checkpoint for the same relay id`; thin-loss sentence →
  `reconnect reconstructs folded current state via the checkpoint but never
  replays missed event history; late attach never reconstructs anything
  predating its checkpoint`; `claims a fresh name … never a silent alias`
  → observable no-continuation wording; `native id` → relay id.
  Process-scoped terminality, no-verdict aging, and protocol-change stance
  unchanged.
  reason: recovery wording; identity fix; unsupported naming claim removed.
- Structural: Purpose rewritten for the checkpoint+raw model (per-invocation
  fold, no derived attention/badges/liveness, no periodic snapshots, no
  replay); Source cites the recovery-checkpoint decision and the
  subagent-spike evidence (evidence only); Scope `Not covered` keeps
  replay/backfill and states the settled subagent scope (no trees, linkage,
  correlation, or aggregation); Contents unchanged (titles already generic).
  reason: front matter must promise exactly the four-class contract.

## ADDED
- None. No new R-numbers; the checkpoint mapping lives inside R22 text.

## REMOVED
- None by number. Functionally removed without renumbering:
  `tool_execution_update/progress` special-casing for subagents (generic
  task tool treatment only) and the thin-relay `no extension fold / no
  snapshots ever / live-events-only resync` stance — all deleted in place
  per the recovery-checkpoint decision.

## QA
- No QA plan exists for omp yet (see prior QA notes). Re-derivation must use
  omp.md as amended here (checkpoint+raw mapping, 16-action ring, per-turn
  files, relay-id wording, fresh-fold vs live-restart recovery), not the
  thin-relay text above.
