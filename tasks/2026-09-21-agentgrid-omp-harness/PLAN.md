# Conductor Run Plan: agentgrid omp Harness (checkpoint + raw events)

`status: active`
`touches: crates/dashboard (src/omp, health, main, mosaic, session_state consumers), dev/omp-extension (relay), dev/omp-extension/PROTOCOL.md + src/omp/DESIGN.md (prose only), docs/specs/dashboard/omp.md (frozen)`
`operates in: source` (conductor instructs isolated workspaces per task; see Shared-build rules)
Diagram: `tasks/2026-09-21-agentgrid-omp-harness/omp-harness-plan.excalidraw` (+ `.png`) is HISTORICAL — do not request, change, regenerate, or follow it; where it conflicts with omp.md, omp.md wins. The user stopped the diagrammer. Enumerated mismatches (not exhaustive): it wrongly marks granular turn/tool/input events as ignored (raw events are the incremental stream); it shows periodic snapshots where the contract is checkpoint-only (exactly one neutral checkpoint immediately after each hello, no periodic snapshots, no liveness heartbeat); it shows connection close → Gone where the contract is silent disconnect publishes nothing and only an owner-scoped `session_bye` emits exactly one `Gone`; it shows `parent_id` metadata where v1 keeps no parent linkage, correlation, hierarchy, tree, or aggregation of any kind; it cites `R6.11` which does not exist (stale/unknown are visuals.md R6.9–R6.10, core-derived); it shows the old 20-action bound where the contract is 16 recent actions. The extension-side per-invocation fold itself is NOT obsolete — it feeds the recovery checkpoint.

## 1. Mission

Add oh-my-pi (omp) as a third, opt-in, read-only harness in agentgrid using
the stateful checkpoint-plus-raw cooperative push model, exactly per the
validated `docs/specs/dashboard/omp.md` R18–R24.1 (recovery-checkpoint
revision) plus the referenced stable specs (`overview.md` R3–R3.4/R10,
`client.md` R1.3–R1.8/R4, `visuals.md` R6/R6.7/R6.9–R6.10, `layout.md` R5.3,
`interactions.md` R7.2, `claude.md` R15–R16 as precedent only).

The extension keeps a stateful per-invocation fold of its session's current
neutral state (identity, cwd, model, title, created_at, turn-open fact, open
tools, recent actions, last prompt, final text, usage totals). It derives no
attention, no needs-you/liveness verdicts, and renders no display lines. On
session start and on every successful (re)connect it serializes
`session_hello` then exactly one neutral current-state checkpoint
(`snapshot`) immediately after that hello, then forwards bounded raw omp
event lines as they happen. On transport failure it marks itself
disconnected internally, keeps observing and folding events, and retries
every 10 s with hello + one fresh checkpoint, then raw live lines. It sends
no periodic snapshots and no liveness-only heartbeat (stale-on-silence is
accepted honest behavior per R22.1/visuals R6.9); it never queues, replays,
or backfills event history.

The adapter reduces the checkpoint into one whole-state observation and each
accepted raw event incrementally through the existing shared `session_state`
reducers (consume only — reducer/registry/publication semantics MUST NOT
CHANGE). Loss without replay is a chosen limitation (R24/R24.1), stated
precisely (checkpoint restores folded current state; missed event history is
never replayed), never patched with invented state.
The build is backbone-only: no protocol version/incarnation/sequence
fields, no shared Claude socket, no adapter-side `Stale`/`Unavailable`, no
Permission/Question badge, no parent linkage/correlation in v1.
`tasks/2026-09-21-agentgrid-omp-harness/design-model.md`,
`design-scenarios.md`, `design-candidates.md`, `tree-export.md` are
historical design inputs — where they conflict with omp.md, omp.md wins.

## 2. Non-goals (conductor must reject scope creep)

- No relay protocol change (no version/incarnation/generation/sequence).
- No JSONL file fallback, no historical sessions, no historical replay or
  backfill, no token streaming (`message_update` never forwarded; per-token
  `tool_execution_update` progress lines never forwarded — generic task-tool
  treatment only), no cost display, no subagent tree UI, no parent linkage,
  correlation, hierarchy, or aggregation in v1, no Question
  inference (overview R10, omp R22/R22.2 drop list stands).
- No Permission badge in this run (R22.2: `tool_approval_requested`/
  `tool_approval_resolved` dropped until a live capture + spec delta defines
  the mapping; null-id `agent_start`/`agent_end` dropped with no inferred
  identity). A later live capture + spec delta may re-enter approvals;
  implementation must not silently expand it and must never fabricate an
  approval result or subagent identity.
- No extension-derived attention/badges/display rendering, no periodic
  snapshots, no per-change snapshot emission, no liveness-only heartbeat.
- No core windowing changes (`W`, heartbeat cadence, Stale/Unknown
  derivation stay core-owned per R22.1).
- No changes to opencode/Claude adapters beyond the additive health-channel
  and header extensions named in T6–T8.
- No changes to `session_state` reducer/registry/publication semantics
  (consume only); no changes to existing R-numbers.

## 3. Settled decisions (from spec-delta; not re-litigated)

- Checkpoint-plus-raw (user decision 2026-09-22, authoritative): stateful
  per-invocation extension fold; hello + exactly one neutral checkpoint
  immediately after each hello (initial connect and every reconnect) + bounded
  raw events thereafter + bye; receipt order is the ordering authority;
  single owning connection; fence-at-hello; owner-only scoped `Gone`;
  bounded process-lifetime tombstones (1,024 LRU, no age cap);
  post-eviction = new session; agentgrid restart clears tombstones so a
  still-live invocation reconnecting is NOT tombstone re-admission and DOES
  bring its fold; genuine tombstone re-admission starts a fresh fold.
  Checkpoint restores folded current state; missed event history is never
  replayed or backfilled (R24/R24.1 precise loss semantics, explicit).
- Extension failure semantics: mark disconnected internally, keep folding,
  retry every 10 s with hello + one fresh checkpoint; no queue, no replay.
- Raw vocabulary uses omp native event names everywhere
  (`turn_start`, `turn_end`, `message_start`, `message_end`,
  `before_agent_start`, `input`, `tool_call`, `tool_execution_start`,
  `tool_execution_end`, `before_provider_request`,
  `tool_approval_requested`, `tool_approval_resolved`, `agent_start`,
  `agent_end`); no relay-short aliases.
- Socket: `AGENTGRID_OMP_SOCKET` → `$XDG_RUNTIME_DIR/dashboard-omp.sock` →
  `$HOME/.local/state/dashboard/omp.sock` → off; no shared fallback;
  v0.3 `/tmp` default superseded (R19).
- Children (settled 2026-09-22, spike-evidenced): every omp session —
  parent-spawned child or not — is an ordinary independent session with its
  own hello/checkpoint/raw/bye stream under its own extension-generated relay
  id. No parent field on the wire (assert absence, not null), no `parent_id`
  mapping, no correlation, no hierarchy, no tree, no cross-session
  aggregation. The `task` tool flows through the generic tool mapping
  (call → action line → close) with no progress/result special-casing.
- Stale-on-silence accepted (no liveness heartbeat): a quiet connected
  session ages through core rules and may read `stale` per visuals R6.9.
- Identity is the extension-generated relay session id (per extension
  invocation, UUID, bounded 128 B) slotted into the harness-native id
  position — not a native omp session id (omp session-start carries none).
  Guarantees rest on per-invocation state + id uniqueness, not source
  identity.
- Bounds `[NEW]` product decisions: 64 KiB/line, 30 s per-line idle
  deadline, 32 concurrent connections, 128 B relay id, 4096 B cwd,
  16 most-recent actions (oldest dropped; the shared 16-ring governs),
  per-turn files-touched (at most one primary file fact per tool start,
  reset at each turn start, never checkpoint-restored), 64 open tools and
  1,024 live sessions enforced at the shared reducer boundary per client.md
  R1.4 (refuse the 65th without eviction), 1,024 retired ids LRU adapter-side
  with no age cap, 500-char text caps. Transport/content bounds enforced
  adapter-side, which trusts nothing shaped by the extension; the extension
  strips only dangerous/unneeded large raw subfields (provider message
  bodies, tool output bodies) and interprets no domain state (R23).
- Health: separate `OmpReporter` + `OmpState`, own `● omp` / `○ omp-off`
  header pair with atomic narrow-width omission (R24).

## 4. Source of truth

Behavioral authority: `docs/specs/dashboard/omp.md` R18–R24.1
(recovery-checkpoint revision);
`docs/specs/dashboard/{overview,client,layout,visuals,interactions}.md` as
cross-referenced; `docs/specs/dashboard/claude.md` R15–R16 as structural
precedent only. Implementation patterns: `crates/dashboard/src/claude/`
(`DESIGN.md`, `listener.rs`, `hook.rs`, `wire.rs`, `mod.rs`, `mapper.rs`),
`crates/dashboard/src/session_state/` (`events.rs`, `registry.rs`,
`publication.rs`, `machine.rs`), `crates/dashboard/src/{adapter.rs,
snapshot.rs,health.rs,main.rs,lib.rs,mosaic/mod.rs}`. Extension baseline:
`dev/omp-extension/agentgrid-relay.ts` (fold + reconnect hello/snapshot
pattern kept and reshaped by T1; per-change/5 s snapshots removed by T1),
`dev/omp-extension/PROTOCOL.md` (v0.3 raw shapes — usable as EVIDENCE ONLY
for native omp payload shapes until the T11 rewrite; mapping/snapshot/
heartbeat/parent/alias sections superseded by R22/R22.1 and the checkpoint
decision; thin contract rewrite owned by T11 prose). Cycle record:
`tasks/2026-09-21-agentgrid-omp-harness/spec-delta.md`
(includes the 2026-09-22 recovery-checkpoint amendment). Child-session
evidence: `tasks/2026-09-21-agentgrid-omp-harness/subagent-spike.md`
(H1/H3 confirmed as independent invocations, H4 shapes accepted; child-
identity forwarding and hello→parent correlation recommendations rejected
per settled scope — evidence only, not authority).

## 5. File tree (backbone)

```
crates/dashboard/src/omp/
  mod.rs          # HarnessAdapter impl (kind "omp"), channel loop (T5)
  path.rs         # omp_socket_path() resolution + endpoint safety (T2)
  listener.rs     # user-scoped socket, 32-conn long-lived JSONL ingress (T3)
  wire.rs         # hello/checkpoint/raw/bye envelope decode + transport bounds (T3)
  state.rs        # owner fencing, tombstones, ordering, pure (T4)
  mapper.rs       # checkpoint + raw-event→CanonicalEvent mapping (T5, single owner)
  DESIGN.md       # module decomposition + CONTRACT blocks (T11 prose-only)
crates/dashboard/src/health.rs        # OmpReporter/OmpState/RawObs/widen channel (T6)
crates/dashboard/src/main.rs          # start_omp_listener + shutdown (T7)
crates/dashboard/src/lib.rs           # one-line omp module doc (T7 with wiring)
crates/dashboard/src/mosaic/mod.rs    # third header pair, atomic omission (T8)
crates/dashboard/tests/omp_*.rs + src/omp/*_tests.rs
                                      # ALL NEW committed omp tests — owned ONLY by T9
dev/omp-extension/agentgrid-relay.ts  # reshape to fold + checkpoint + raw (T1)
dev/omp-extension/PROTOCOL.md         # checkpoint+raw contract (T11 prose-only)
tasks/2026-09-21-agentgrid-omp-harness/
  PLAN.md (this file) · qa-plan-omp.md (T0 output, regenerated) · spec-delta.md (frozen)
```

## 6. Data models (schemas only)

```rust
// omp/wire.rs — decoded relay lines (post-bound, pre-lifecycle)
// Common envelope on every line: { type, session_id, timestamp }.
// session_id is the extension-generated relay id (per invocation, ≤128B).
// Four line classes, no others; no version/incarnation/sequence fields.
enum OmpRecord {
  Hello(OmpHello),
  Checkpoint(OmpCheckpoint), // exactly one per session per (re)connect, immediately after its hello
  Raw(OmpRawEvent),
  Bye { relay_id: String },
}
struct OmpHello { relay_id: String /* ≤128B */, cwd: String /* ≤4096B */,
  model: String, wire_title: Option<String>, created_at_ms: u64 }
// NO parent field in v1 (no parent linkage/correlation at all).
// OmpCheckpoint — neutral folded facts ONLY (R19/R22). Bounds re-enforced adapter-side.
struct OmpCheckpoint { relay_id: String,
  turn_open: bool, turn_started_fact: Option<String>,
  open_tools: Vec<OpenToolFact> /* { tool_call_id, name, action_or_args_fact, started_fact } */,
  recent_actions: Vec<String> /* ≤16, 500-char each */,
  usage_totals: UsageTotals, last_prompt: Option<String> /* ≤500ch */,
  final_text: Option<String> /* ≤500ch */, model: Option<String>, title: Option<String> }
// NEVER in checkpoint: attention/attention_detail/liveness verdicts, parent,
// cost figures, tool/provider output bodies, thinking blocks, signatures,
// images, system prompts, per-turn file list.
struct OmpRawEvent { kind: String /* native omp name */, session_id: String,
  fields: BoundedRawFields /* large bodies already stripped ext-side */ }
// omp/state.rs — pure lifecycle (receipt-order authority, no wall-clock order)
struct OmpSessionState { owner: ConnId, published_for_owner: bool }
struct OmpLifecycle { sessions: HashMap<String, OmpSessionState>,
  retired: BoundedRetirementSet /* 1,024 retired ids, least-recently-used, no age cap
    (R21.1); behavior specified, std-only, no new dependency */ }
// NOTE: the 1,024-live-session and 64-open-tool capacities are enforced at the
// shared reducer boundary per client.md R1.4 (registry.rs MAX_SESSION_MACHINES,
// machine.rs MAX_OPEN_TOOLS_PER_SESSION) — referenced, never re-implemented.
// omp/mapper.rs — mapping-local state ONLY (never a second session model)
struct OmpMapperState { turn_epoch: u64 /* established by checkpoint; advanced only on own TurnStarted */,
  tool_fragments: HashMap<ToolId, (String /*name*/, String /*input*/)>,
  completed_tools: HashSet<ToolId> /* dedup for end-without-start noise */ }
// health.rs additions
enum OmpState { Listening, Unavailable }
struct RawObs { /* + omp_bound: bool, omp_alive: bool */ }
```

## 7. Orchestration

`listener (bytes → bounded lines, ConnId)` → `wire (lines → OmpRecord,
category-only drops)` → `state (admission/owner-fence/tombstone gate,
per-session serialized)` → `mapper (Checkpoint→whole-state observation;
OmpRawEvent → CanonicalEvent set → PublicationShell →
SessionEvent::Snapshot/Gone)` → `core (registry/store/
W-reclassify/render)`; `main.rs` owns socket lifecycle; `health.rs` owns
omp observations; `mosaic` renders the third pair. The checkpoint maps to
one whole-state observation (`SessionObserved` keep/set/clear +
`SessionMetadataUpdated` + `ToolStarted` for open tools + `TurnStarted` to
establish the local turn epoch; `EventCause::ExternalObservation`) applied
as one upsert; checkpoint receipt advances freshness even when it changes
nothing visible. Raw events map incrementally per R22 (`turn_start`→
TurnStarted, `tool_execution_start`→ToolStarted with at most one primary
file fact, `tool_execution_end`→ToolFinished, `message_end`→metadata/text/
usage, `turn_end`→TurnEnded, prompts→content observations);
`tool_call` is an assembly fragment only; unverified/unmapped lines
(`tool_approval_requested`/`tool_approval_resolved`, null-id
`agent_start`/`agent_end`, `message_update`, `tool_execution_update`,
bodies, cost/thinking/signatures/images/system prompts, unknown types) are
dropped per R22.2 — never `HumanAttentionRequested`, never fabricated.
Tombstone-blocked checkpoints/raw/byes without a new owning hello are
dropped; pre-hello checkpoint/raw/bye dropped (R20). Publish gate:
checkpoint, or first state-changing live event when no checkpoint was sent
(R20.1/R21.1). No queue, no replay, no periodic emission anywhere.

## 8. Boundaries

IN SCOPE: relay reshape to fold + checkpoint + raw forwarding (T1); omp
path/listener/wire/state/mapper/DESIGN.md; `health.rs` omp reporter/state;
`main.rs` wiring + shutdown; mosaic third pair; QA plan regeneration (T0);
focused new omp tests (T9, the only new-committed-test owner); checkpoint+
raw TUI+socket smoke (T10); protocol/CONTRACT doc cleanup (T11 prose-only);
final toolchain gate (T12).
OUT OF SCOPE: §2 non-goals. MUST NOT CHANGE: opencode adapter semantics;
Claude adapter semantics; `session_state` reducer/registry/publication
semantics (consume only); `W`/heartbeat constants; existing R-numbers;
frozen `docs/specs/**`; the historical Excalidraw diagram.
MUST FOLLOW: `crates/dashboard/CLAUDE.md` (CONTRACT blocks, harness
separation, palette ownership, test contracts); `HarnessAdapter`
whole-state upsert/`Gone` boundary; category-only diagnostics (no
paths/payloads); clean cutover — no aliases/shims/deprecated paths; no
second session model (adapter-local mapping state in T5 only; extension
fold feeds the checkpoint, never bypasses the adapter).

## 9. Pre-decisions

- Error handling: fail fast on channel-close (stop adapter, R23); graceful
  category-only drop on malformed/bound-violating records. Rationale: R1.4
  sink rule + R23 isolation.
- Null handling: missing optional raw/checkpoint fields → absent
  (`Keep`/None), never synthesized (events.rs `ObservedField` rule); null
  agent ids → drop the line; missing approval result → drop, never assume.
- Unknown relay kinds/fields: ignore, never reinterpret (R23); native names
  only, no alias vocabulary.
- Freshness: receipt `Instant` on every accepted record incl. checkpoint;
  source timestamps display-only (R22.1); T4A provides the sole
  provider-neutral atomic checkpoint event whose authorized `observed_at`
  advances core freshness even when visible state is unchanged. There is no
  generic receipt fallback and no adapter-owned freshness override.
  Adapter-local turn counter only, never wire-derived; checkpoint establishes
  the current local turn epoch.
  No adapter timers for staleness. Stale-on-silence accepted (no heartbeat).
- Publication gate: checkpoint, or first state-changing live event when no
  checkpoint was sent (R20.1/R21.1); hello alone publishes nothing.
- Files-touched limitation: per-turn only, one primary file fact per tool
  start, reset at each `TurnStarted`, never checkpoint-restored — at most
  the current turn's file observations are lost on reconnect (R22/R23).
- Tombstone eviction past 1,024 LRU: silently becomes R24.1 new-session
  semantics; category-only diagnostic only.
- Health channel widening is serialized: T6 lands the widening + all caller
  updates first; T7 (main.rs wiring) lands strictly after T6 — one
  `main.rs` owner at a time, never parallel.

## 10. Shared-build rules (conductor must enforce)

- `workspace-manager` isolated workspaces for concurrent editing
  implementers; no two workers edit the same file without hub coordination.
- No worker runs workspace-wide validation mid-flight (siblings edit
  concurrently). Scoped proof only: throwaway scripts / targeted local
  inspection — never new committed test files (those belong to T9 alone;
  T6's mechanical updates to existing fixtures for the health-channel
  signature are compile fixes, not new tests) and never workspace-wide
  suites.
- Integrate one branch at a time (fast-forward); full `make build &&
  make test && make clippy && make fmt` plus actual TUI smoke only after
  final integration AND prose cleanup, owned by the conductor (T12).
- One commit per gated task on the run branch; gate report on disk +
  bookkeeper ack before dependent spawns.
- Run role bindings: advisor `sol-medium`; bookkeeper `mimo`; architect
  `sol-high`; implementer `deepseek-flash`; reviewer `luna-high` (RV-1:
  registered name maps to exact model `openai-codex/gpt-5.6-luna:xhigh`,
  replacing the exhausted route to `openai-codex-2/gpt-5.6-luna`).
- Every role uses a distinct agent instance; implementer and reviewer are
  never the same instance.

## 11. Tasks

### T0: Regenerate omp QA plan from the checkpoint+raw contract
- **What:** (Re)write `tasks/2026-09-21-agentgrid-omp-harness/qa-plan-omp.md`
  from omp.md R18–R24.1 (functional cases per requirement,
  per the writing-qa-plan skill): every line class (hello, checkpoint
  snapshot, raw kinds, bye) plus every mapped event (`turn_start`/
  `turn_end`, `tool_execution_start`/`tool_execution_end`, `tool_call`
  fragment join, `message_start`/`message_end`, `before_agent_start`,
  `input`, `before_provider_request` model-only), every dropped kind
  (approvals, null-id agents, `message_update`, `tool_execution_update`,
  bodies, cost/thinking/signatures/images/system prompts, unknown types),
  owner fencing + tombstone + re-admission gates. QA MUST cover:
  checkpoint restores folded current state on initial connect AND on
  reconnect; disconnect keeps folding and the 10 s retry resends hello +
  one fresh checkpoint with no history replay; agentgrid restart restores
  the still-live invocation's fold via its checkpoint (tombstones cleared)
  while sessions whose extensions never reconnect never appear; missed
  event history is never replayed or backfilled; mid-turn reconnect loses
  at most the current turn's file observations (file list resets at turn
  start, never checkpoint-restored); tombstone blocks checkpoint/raw/bye
  without a new hello and hello re-admits fresh gated on checkpoint (or
  first live event); children produce two independent hello/checkpoint/bye
  streams with NO parent field on the wire (assert absence, not null), no
  correlation, and the generic `task` tool treatment only (no progress/
  result special-casing); no Permission/Question/subagent badge anywhere.
  Overwrite the prior QA plan if present.
- **Files:** `tasks/2026-09-21-agentgrid-omp-harness/qa-plan-omp.md`
  (new or overwrite)
- **Depends on:** none
- **Agent:** deepseek-flash
- **Verify:** plan covers R18–R24.1 with traceable IDs incl.
  checkpoint-recovery and precise loss/no-fabrication cases; no spec edits inside.

### T1: Reshape relay to fold + checkpoint + raw forwarding (keep the fold)
- **What:** In `dev/omp-extension/agentgrid-relay.ts`: KEEP the
  per-invocation fold (`SessionState`/`freshState`, `snapshot()`-as-
  checkpoint builder, usage/text/action/file/prompt folding) and reshape it
  to neutral current state only. REMOVE: `deriveAttention`,
  `renderAction` display rendering, per-change snapshot emission, the 5 s
  heartbeat timer, and any attention/badge/liveness derivation. KEEP/REPAIR:
  socket resolution (`AGENTGRID_OMP_SOCKET` → `$XDG_RUNTIME_DIR` →
  `$HOME/.local/state`, off when none — no `/tmp` default except via env),
  `RelaySocket` connect/write/end, `session_hello` on session start, the
  fold update on every omp event BEFORE forwarding, verbatim bounded raw
  event lines for `turn_start`, `turn_end`, `message_start`, `message_end`,
  `before_agent_start`, `input`, `tool_call`, `tool_execution_start`,
  `tool_execution_end`, `before_provider_request` (model field only),
  `tool_approval_requested`/`tool_approval_resolved` and `agent_start`/
  `agent_end` forwarded raw (adapter drops what is unverified), plus
  `session_bye` on graceful shutdown. DROP AT THE EXTENSION — never
  subscribe, never forward: `message_update` per-token lines and
  `tool_execution_update` progress lines (R22.2; text is captured at
  `message_end`/`turn_end` adapter-side; task tool shows call/action/close
  only). FAILURE: mark disconnected internally, keep observing and folding,
  retry every 10 s. ON EACH (RE)CONNECT: serialize `session_hello` then
  exactly ONE fresh checkpoint before raw live lines — no queue, no replay,
  no backfill. Strip dangerous/unneeded large raw subfields before
  forwarding (`before_provider_request` message bodies, tool output
  bodies); forward everything else verbatim under native omp field names.
  Fabricate nothing: no assumed approval result, no subagent identity, no
  title when absent.
- **Files:** `dev/omp-extension/agentgrid-relay.ts` (only; PROTOCOL.md
  rewrite belongs to T11)
- **Depends on:** none (parallel entry with T0)
- **Agent:** deepseek-flash
- **Verify (throwaway only, no committed tests):** local run shows
  env-override resolution order + hello→exactly-one-checkpoint→raw
  sequencing on connect and reconnect + fold-kept-while-disconnected +
  10 s retry + zero `message_update`/`tool_execution_update`
  subscriptions/emissions + stripped bodies + zero attention/badge/periodic
  output; R19/R22.2 evidence per requirement.

### T2: Socket path + endpoint safety
- **What:** `omp_socket_path()` with the R19 precedence order (mirror
  `claude_socket_path`; `None` = off, no shared fallback) plus endpoint
  prepare/cleanup safety (socket-identity-checked replace/remove; refuse
  non-socket paths, never delete). T2 OWNS this path prepare/remove seam;
  T3 only calls it and owns accept/read behavior.
- **Files:** `crates/dashboard/src/omp/path.rs` (new)
- **Depends on:** T0 (cases)
- **Agent:** deepseek-flash
- **Verify (throwaway only, no committed tests):** targeted local
  inspection of resolution order + stale-socket/file/symlink handling
  (R19/R23).

### T3: Long-lived listener + four-class wire decoder (transport bounds owner)
- **What:** User-scoped listener (Claude `listener.rs` CONTRACT shape,
  long-lived multiplexed JSONL): `ConnId` stamping, omp-only bind
  degradation. Versionless hello/checkpoint/raw/bye envelope decoder
  (`{type, session_id, timestamp}` + explicit neutral `OmpCheckpoint`
  schema per §6 + verbatim native raw fields) with category-only drops.
  Pre-hello checkpoint/raw/bye dropped (R20). Interprets no domain state:
  no attention derivation, no display rendering. T3 calls T2's path
  prepare/remove seam and owns accept/read behavior only. OWNS the R23
  transport bounds and no others: 64 KiB per JSONL line, UTF-8/JSONL shape,
  30 s per-line idle deadline, 32 concurrent connections, relay
  `session_id` ≤128 B, `cwd` ≤4096 B.
- **Files:** `crates/dashboard/src/omp/listener.rs`,
  `crates/dashboard/src/omp/wire.rs` (new)
- **Depends on:** T0 (cases), T1 (relay shapes — no parallel-scope drift),
  T2 (path)
- **Agent:** deepseek-flash
- **Verify (throwaway only, no committed tests):** oversized/slow/
  flooding client bounded while others continue (R19/R23); pre-hello
  records (incl. checkpoint) dropped (R20); hello→checkpoint ordering
  accepted, checkpoint-without-hello dropped.

### T4: Lifecycle registry (capacity owner for retirements; checkpoint-gated)
- **What:** Pure per-session owner map: hello-gated admission, fence-at-hello
  with publish-on-checkpoint (or first state-changing live event when no
  checkpoint was sent), owner-only mutation/`Gone`, hello-gated re-admission
  as a fresh session, and receipt-order authority throughout. A silent close
  emits no ingress record and causes no lifecycle mutation, terminal, timer,
  or invented closure; the last publication merely ages in core until a new
  hello transfers ownership. Tombstones block checkpoint/raw/bye without a
  new owning hello (R21.1). Holds no
  turn/tool/text/usage state — lifecycle only. OWNS the retirement bound
  and no other capacity: at most 1,024 retired ids,
  least-recently-used, no age cap (R21.1). The 1,024-live-session / 64-open-
  tool capacities are enforced at the shared reducer boundary per client.md
  R1.4 (referenced here, implemented there — never duplicated).
- **Files:** `crates/dashboard/src/omp/state.rs` (new)
- **Depends on:** T3
- **Agent:** deepseek-flash
- **Verify (throwaway only, no committed tests):** fencing/bye-scoping/
  resurrection/eviction walkthroughs pass (R20–R21.1); tombstone-blocks-
  checkpoint; hello-alone-publishes-nothing; exactly-once `Gone`; no
  adapter `Stale`/`Unavailable`.

### T4A: Shared atomic checkpoint observation seam (provider-neutral)
- **What:** Add `CheckpointToolObservation`,
  `SessionCheckpointObservation`, and
  `CanonicalEventKind::SessionCheckpointObserved` to the shared session-state
  event model. The event carries the checkpoint/hello-owned neutral facts as
  one unit: descriptor, established turn epoch, open tools, recent actions,
  content, title, model, and usage. Its `CanonicalEvent::freshness_at()` is
  explicitly `Some(observed_at)`: protocol-authorized receipt evidence for
  this variant only, never a generic receipt fallback. The machine applies
  the event atomically, replacing only those carried neutral facts, explicitly
  clearing per-turn files, and never clearing or synthesizing unrelated state,
  attention, outcome, approval, identity, parentage, or closure. Preserve the
  existing 64-open-tool, 16-action, and 500-character reducer bounds. Every
  accepted checkpoint advances activity/freshness and yields one `Snapshot`
  even when visible state is unchanged. Existing `PublicationShell`
  apply-once/retry handoff remains unchanged and core remains the sole owner
  of W/Stale/Unknown classification. Update relevant module CONTRACT blocks.
- **Files:** existing
  `crates/dashboard/src/session_state/events.rs`,
  `crates/dashboard/src/session_state/events_tests.rs`,
  `crates/dashboard/src/session_state/machine.rs`,
  `crates/dashboard/src/session_state/machine_tests.rs`; optionally existing
  `crates/dashboard/src/session_state/publication_tests.rs` only when needed
  to prove the unchanged shell handoff (no publication API change).
- **Depends on:** T0
- **Agent:** deepseek-flash
- **Verify:** focused provider-neutral existing-module tests prove unchanged
  checkpoint receipt advances freshness/activity and publishes once; whole
  replacement is atomic; per-turn files clear; no attention or unrelated
  state is synthesized/cleared; a 65th open tool is refused without eviction;
  17th-action and 500-character bounds hold; source timestamps do not control
  freshness; sink retry applies the checkpoint exactly once. T9 remains sole
  owner of new omp-specific tests and test files.


### T5: Checkpoint+raw mapper + adapter shell (single end-to-end owner)
- **What:** Checkpoint → exactly one
  `CanonicalEventKind::SessionCheckpointObserved` → existing
  `PublicationShell`; `OmpRawEvent` → `CanonicalEvent` set →
  `PublicationShell` → `SessionEvent`, exactly per R22:
  `session_hello`→admission facts (project identity via cache + degraded
  fallback, title-if-present, created_at; opens no turn, proposes no
  attention); checkpoint `snapshot`→one T4A atomic whole-state event
  (`EventCause::ExternalObservation`, receipt `observed_at`, established
  local turn epoch, no file list), fabricating no attention or badge;
  `turn_start`→`TurnStarted` (sole
  post-checkpoint epoch advancer; resets per-turn file list);
  `tool_execution_start`→`ToolStarted` (adapter-rendered action + at most
  one primary file fact per turn); `tool_execution_end`→`ToolFinished`
  (id-only closure); `tool_call`→fragment buffer for the following start
  (emits nothing alone); user `message_start`/`before_agent_start`/`input`
  →last-prompt observations; assistant `message_end`→model/text/usage
  (`SessionMetadataUpdated` + content observation companions);
  `before_provider_request`→model-only metadata; `turn_end`→`TurnEnded`
  (final text, no outcome distinction); `session_bye`→`SessionEnded`.
  DROP (never map, never fabricate): `tool_approval_requested`/
  `tool_approval_resolved`, null-id `agent_start`/`agent_end`,
  `message_update`, `tool_execution_update`, tool/provider bodies, cost,
  thinking blocks, signatures, images, system prompts, unknown kinds
  (assert: never `HumanAttentionRequested`, never `RequiresHumanInput`,
  never subagent identity from omp in this run). The `task` tool flows
  through the generic tool mapping with no progress special-casing and no
  child correlation of any kind — every session top-level. Adapter-local
  mapping state only (`turn_epoch` established by checkpoint,
  `tool_fragments`, `completed_tools`); no second session model. OWNS the
  content bounds and no others: per-turn one-primary-file, 16 most-recent
  actions, 500-char truncation (re-enforced adapter-side, R23; 64-open-tool
  refusal lives in the shared reducer per client.md R1.4). `mod.rs`
  implements `HarnessAdapter` with `kind() "omp"`; T4A's single canonical
  checkpoint event advances core freshness even when changing nothing
  visible; source timestamps remain display-only. `mod.rs` channel loop OWNS
  the R23 channel-saturation
  behavior: on a saturated or closed shared sink it stops the adapter
  without unbounded buffering and without ending the process (see
  dashboard/client.md R1.4). No parent linkage in v1 — every session
  top-level.
- **Files:** `crates/dashboard/src/omp/mapper.rs`,
  `crates/dashboard/src/omp/mod.rs` (new)
- **Depends on:** T4, T4A, and G0
- **Agent:** deepseek-flash
- **Verify (throwaway only, no committed tests):** checkpoint maps to exactly
  one atomic T4A event + epoch establishment; full R22 raw mapping walkthrough
  + R22.1 future-source-timestamp/receipt-order + R22.2 drop/no-badge
  walkthroughs pass.
  Single owner kept because checkpoint/epoch/fragment/bounds state is
  shared — no independent file split exists.

### T6: Health model + all channel callers (serialized before wiring)
- **What:** `OmpReporter`/`OmpState`/raw `omp_bound`+`omp_alive` fields +
  `health_channel` widening + `derive_omp`. Audit the tree for EVERY
  `health_channel()` destructuring site and every `HealthSnapshot`
  literal/`derive_*` callsite and update each in the same branch. Seed
  list (audit must confirm or extend, never narrow): `main.rs:86`,
  `opencode/mod.rs:221`, `json_stream/sink.rs` (all `health_channel()`
  test harnesses), `claude/listener.rs:228`, `health.rs` self-tests,
  `opencode/mod_tests.rs`, `mosaic/mod_tests.rs` + shell/json_stream
  test fixtures, `shell/reclassify_tests.rs`,
  `shell/reclassify_lease_tests.rs`, `shell/app.rs` derive usage,
  `tests/json_stream_failure.rs` fixture. Mechanical compile-fix updates
  to existing destructuring/fixture lines only — no new test cases (those
  belong to T9).
- **Files:** `crates/dashboard/src/health.rs` + every audit-found caller
  (seed list above; audit may add sites, never drop one without evidence
  it does not destructure the channel or construct the snapshot)
- **Depends on:** T0 (shapes)
- **Agent:** deepseek-flash
- **Verify (throwaway only, no committed tests):** crate compiles;
  derive matrix inspected locally (R24).
### T7: Runtime wiring + shutdown (strictly after T6; sole main.rs owner)
- **What:** `main.rs::start_omp_listener` mirroring `start_claude_listener`
  (`main.rs:185-207`): bind omp listener + spawn adapter before opencode
  work, omp-only degradation message, abort handles on shutdown. One-line
  `omp` module doc in `lib.rs` (moved here so T11 stays prose-only).
- **Files:** `crates/dashboard/src/main.rs`, `crates/dashboard/src/lib.rs`
  (module-doc line only)
- **Depends on:** T6 (health widening landed — strict order, never parallel
  with T6; T6 owns `main.rs:86`, T7 owns the wiring hunk)
- **Agent:** deepseek-flash
- **Verify (throwaway only, no committed tests):** bind failure → omp-off
  + other harnesses continue (R23/R24), inspected locally.

### T8: Mosaic header pair (after T6; parallel with T7 allowed)
- **What:** Third header pair `● omp`/`○ omp-off` with atomic narrow-width
  omission (extend `mosaic/mod.rs:341-394` triple, never altering the
  opencode/Claude pairs).
- **Files:** `crates/dashboard/src/mosaic/mod.rs` (header hunk only)
- **Depends on:** T6 (`OmpState` shape). Parallel with T7 allowed —
  disjoint files (`mosaic/mod.rs` vs `main.rs`/`lib.rs`); hub-coordinate
  if either strays.
- **Agent:** deepseek-flash
- **Verify (throwaway only, no committed tests):** pair renders on/off and
  omits atomically when narrow, inspected locally (R24).

### T9: Focused tests — SOLE new-committed-test owner (feature verification)
- **What:** ALL NEW committed omp test files: `tests/omp_ingress.rs`
  (bounds/isolation incl. four line classes), `tests/omp_adapter.rs`
  (admission/fencing/`Gone`/tombstone/checkpoint/mapping/drops/no-badge),
  runtime wiring test, plus `src/omp/*_tests.rs` unit/fixture suites; every
  GUARANTEE, EXPECTS-violation, and failure behavior covered. Coverage
  MUST include: hello + exactly-one-checkpoint sequencing; checkpoint
  restores folded state on connect, reconnect, and agentgrid-restart
  (tombstones cleared) paths; checkpoint establishes epoch and advances
  freshness; tombstone blocks checkpoint/raw/bye and hello re-admits fresh
  gated on checkpoint; precise loss semantics (missed history never
  replayed; mid-turn file observations lost only; usage/prompt/text/actions
  restored via checkpoint); every mapped event kind; every dropped kind
  (approvals, null-id agents, `message_update`, `tool_execution_update`,
  bodies, unknown types); content/transport bounds (64 KiB/30 s/32-conn/
  128 B/4096 B; 16 actions with 17th-drop; per-turn one-primary-file;
  500-char); owner fencing + re-admission; no-fabrication assertions (no
  Permission/Question badge, no subagent identity, no assumed approval, no
  parent field — assert absence); generic `task` tool only. No other task
  may create or claim new test files (T6's mechanical updates to existing
  fixtures are compile fixes for the health-channel signature, not new
  tests).
- **Files:** `crates/dashboard/tests/omp_*.rs`,
  `crates/dashboard/src/omp/*_tests.rs` (new)
- **Depends on:** T3, T4, T4A, T5, T7, T8 (all implementation shapes landed)
- **Agent:** deepseek-flash
- **Verify:** new suites pass post-integration. Fail-half (new tests fail
  pre-implementation) is demonstrated by the CONDUCTOR on the
  pre-integration tree — not by the T9 worker, to avoid workspace
  confusion.

### T10: Live TUI + socket smoke with checkpoint+raw (post-integration only)
- **What:** Real `agentgrid` driven by checkpoint+raw socket traffic
  (throwaway writer only — no periodic snapshots anywhere): hello →
  checkpoint (folded usage/prompt/text/actions/open tools) → `turn_start`
  → tool start/end → assistant `message_end` (model/usage) → `turn_end` →
  owner `session_bye`; plus reconnect takeover with fold restore via fresh
  checkpoint and old-owner late data dropped; abrupt close with no bye
  (tile ages, never `Gone`); late attach receiving only its checkpoint
  forward (nothing predating it reconstructed); agentgrid restart with
  fold restore via reconnect checkpoint; tombstone-evict/restart
  limitation (same relay id re-admitted as new session with none of the
  retired state); mid-turn file limitation observable; two-session
  parent/child run showing two independent tiles with no linkage; header
  pair on/off at widths. Proves the R24/R24.1 precise loss limitations
  observably (fold restored, history never replayed).
- **Files:** throwaway scripts only (removed afterwards)
- **Depends on:** integration of T1–T9 (one branch at a time per §10)
- **Agent:** deepseek-flash (conductor-owned integration; no workspace-wide
  validation mid-flight per §10)
- **Verify:** observed tiles/health match R18–R24.1 scenarios incl.
  checkpoint-recovery and precise loss limits. NO full toolchain green
  claimed here — T11 prose edits still pending.

### T11: Prose-only docs/CONTRACT cleanup (after smoke)
- **What:** `omp/DESIGN.md` CONTRACT blocks synced to as-built
  checkpoint+raw behavior; PROTOCOL.md rewritten to the four-class
  checkpoint+raw contract (hello + exactly one neutral checkpoint per
  (re)connect + verbatim native-named raw lines + bye; neutral checkpoint
  field list with exclusions; stripped-subfield list; spike-H4 shapes
  documented: `tool_execution_update`, `after_provider_response`,
  `agent_end{messages,willContinue}`, `attribution:'agent'`, task
  `tool_result.details.progress/async`; no `/tmp` default, no 15 s
  Current/Unavailable mapping, no parent mapping, no alias vocabulary, no
  periodic/heartbeat text). Until this task lands, PROTOCOL.md remains
  evidence-only for raw shapes, never a contract. PROSE ONLY — no `.rs`
  files, no relay logic; `lib.rs` doc already landed in T7. Specs frozen:
  deviations become delta proposals, never silent edits.
- **Files:** `crates/dashboard/src/omp/DESIGN.md` (new),
  `dev/omp-extension/PROTOCOL.md` (prose only)
- **Depends on:** T10
- **Agent:** deepseek-flash
- **Verify:** CONTRACT↔spec R-number audit passes; no touched stable specs;
  `git status` shows zero `.rs` modifications from this task.

### T12: Final verification (after ALL code + prose)
- **What:** Conductor-owned final gate: full `make build && make test &&
  make clippy && make fmt` green, CONTRACT↔spec audit, §14 acceptance
  checklist walkthrough.
- **Files:** none (verification only)
- **Depends on:** T11
- **Agent:** deepseek-flash (reporting to conductor; conductor judges the gate)
- **Verify:** toolchain green + acceptance criteria all checked (G8).

**Dependency graph:**
```
T0 ──> T2 ─┐
T1 ────────┴─> T3 ─> T4 ──────────┐
T0 ──> T4A ────────────────────────┴─> T5 ─┐
T0 ──> T6 ─┬─> T7 ────────────────────────┼─> T9 ─> INTEGRATE ─> T10 ─> T11 ─> T12
            └─> T8 (parallel with T7) ─────┘
T1 ───────────────────────────────────────────> INTEGRATE (live checkpoint/raw source)
```

## 12. Gates / checkpoints
- G0 (spec-first, pre-T5-contract-seal): T0 QA plan regenerated from the
  checkpoint+raw contract incl. checkpoint-recovery/restart/precise-loss/
  no-fabrication/no-linkage cases; R22.2 no-badge/no-fabrication gate
  restated in the T5 contract — any Permission-shaped, Question-shaped, or
  subagent-identity/parent-correlation code fails review.
- G1 (post-T1): fold kept and reshaped to neutral state; hello→exactly-one-
  checkpoint→raw sequencing; fold-kept-while-disconnected + 10 s retry with
  no queue/replay; `message_update` + `tool_execution_update` dropped at
  the extension with zero per-token/progress emissions; no attention/badge/
  periodic/heartbeat output — evidenced.
- G2 (post-T2/T3): socket resolution + four-class + transport-bounds matrix
  green (R19, R23-transport: 64 KiB/30 s/32-conn/128 B/4096 B; pre-hello
  checkpoint drop).
- G3 (post-T4): lifecycle matrix green (R20–R21.1; 1,024 retired LRU;
  1,024-live/64-tool capacities at the shared reducer boundary;
  checkpoint-gated publish; tombstone-blocks-checkpoint; silent close emits
  no record and causes no lifecycle mutation).
- G3A (post-T4A, pre-T5): provider-neutral atomic checkpoint event matrix
  green: explicit receipt freshness without generic fallback; one atomic
  replacement/Snapshot even unchanged; exact field ownership + file clear;
  reducer bounds; no attention/unrelated-state synthesis; PublicationShell
  apply-once/retry behavior preserved.
- G4 (post-T5): mapping matrix green incl. checkpoint whole-state/
  epoch-establishment/freshness + drop/no-fabrication assertions
  (R22–R22.2; per-event mapping; per-turn-file/16/500 enforcement; no
  child correlation).
- G5 (post-T6/T7/T8): wiring + health/header matrix green (R18/R23/R24).
- G6 (post-T9): focused suites green incl. checkpoint-recovery and precise
  loss semantics; fail-half demonstrated by conductor on the
  pre-integration tree.
- G7 (post-integration, T10): live checkpoint+raw TUI + socket smoke green
  incl. fold-restore/restart/mid-turn-file/tombstone limits; throwaway
  scripts removed. (Not the final toolchain gate — T11 prose pending.)
- G8 (post-T11/T12): prose landed; full build/test/clippy/fmt +
  CONTRACT↔spec audit green; §14 acceptance all checked. FINAL.
- Escalation: refine-loop escalations, same-failure repeats, or credible
  spec conflict → advisor disposes; spec conflicts resolve for omp.md and
  are proposed as delta entries, never silent edits.

## 13. Ownership / write boundaries

- T0 owns the QA plan file only. T1 owns the relay file only
  (`dev/omp-extension/agentgrid-relay.ts` — PROTOCOL.md belongs to T11).
- T2 owns `src/omp/path.rs` only (identity-checked path prepare/remove
  seam). T3 owns `src/omp/listener.rs` + `src/omp/wire.rs` (calls T2's
  seam; owns accept/read behavior + four-class decode). T4 owns
  `src/omp/state.rs` (owns 1,024-retired-LRU only; live/tool capacities
  referenced at the shared reducer, never duplicated). T4A owns the existing
  shared `session_state/events.rs`, `events_tests.rs`, `machine.rs`, and
  `machine_tests.rs`, plus `publication_tests.rs` only if needed to prove the
  unchanged existing handoff; its tests are provider-neutral and it changes
  no publication API. T5 owns `src/omp/mapper.rs` + `src/omp/mod.rs` (single
  end-to-end mapper owner — no split: checkpoint/epoch/fragment/bounds state
  is shared).
- T6 owns `health.rs` + every audit-found caller (mechanical
  destructuring/fixture compile fixes only — no new test cases).
- T7 owns the `main.rs` wiring hunk + the `lib.rs` module-doc line, strictly
  after T6. T8 owns the mosaic header hunk (parallel with T7 allowed:
  disjoint files).
- T9 owns ALL NEW committed omp test files (`tests/omp_*.rs`,
  `src/omp/*_tests.rs`) — no other task creates or claims new test files
  (T6's mechanical updates to existing fixtures are compile fixes, not new
  tests).
- T10 owns throwaway smoke scripts (removed afterwards). T11 owns prose
  only (`DESIGN.md`, PROTOCOL.md four-class contract). T12 owns nothing
- R23 bound ownership, exactly once: T3 = 64 KiB/line, UTF-8/JSONL shape,
  30 s deadline, 32 connections, 128 B relay id / 4096 B cwd; T4 = 1,024
  retired ids LRU (1,024 live sessions + 64 open tools enforced at the
  shared reducer boundary per client.md R1.4 — referenced, not owned);
  T5 = per-turn one-primary-file / 16 actions / 500-char truncation +
  `mod.rs` channel-loop saturation behavior (stop adapter on
  saturated/closed sink, no unbounded buffering, no process termination
  per client.md R1.4); T1 = large-raw-subfield stripping only (untrusted
  by the adapter — never shaping, never attention/display derivation).
- Cross-boundary touches require hub coordination first. Builders never
  edit `docs/specs/**` (frozen), the Excalidraw diagram, or another task's
  files.

## 14. Acceptance criteria

- [ ] R18: no-extension run shows no omp sessions, omp-off, other harnesses
  live, no omp config touched (T6–T8 + T10 smoke).
- [ ] R19: resolution order holds both sides (T1+T2); multiplexed hellos
  isolate sessions by relay id; four line classes only with exactly one
  checkpoint immediately after each hello; fold kept while disconnected +
  10 s retry with hello + fresh checkpoint; no periodic snapshots, no
  heartbeat, no queue/replay (T1+T3, T10 smoke).
- [ ] R20–R20.1: pre-hello checkpoint/raw/bye dropped (T3); fence-at-hello
  + checkpoint-gated (or first-live-event) publish (T4); old-owner late
  data dropped; no duplicates; relay-id wording throughout.
- [ ] R21–R21.1: silent close publishes nothing and invents no closure;
  owner bye = exactly one `Gone`; tombstone blocks checkpoint/raw/bye;
  hello re-admits fresh gated on checkpoint; still-live restart reconnect
  restores its fold (tombstones cleared); 1,024 retired LRU, no age cap
  (T4 + T9 + T10).
- [ ] R22–R22.2: T4A's provider-neutral atomic checkpoint event owns exact
  replacement, file clear, receipt freshness, one Snapshot even unchanged,
  existing bounds, and no unrelated-state synthesis; T5 maps each checkpoint
  to exactly one such event (epoch establishment, neutral facts, no file
  list) and completes per-raw-event mapping per R22 (turns, tools with one
  primary file fact per turn, fragment join, prompts, model/text/usage);
  adapter-local epoch ordering; core-only Stale/Unknown; zero wait badges and
  zero fabricated approvals/identities/parents from omp, generic `task` tool
  only, asserted in shared T4A tests and omp-specific T9 tests.
- [ ] R23: every bound enforced by its single owner (§13 table) with the
  specified drop/close/refusal; 16-action ring (17th drops oldest);
  per-turn file scope; stripped bodies never shown; channel saturation
  stops adapter (T5 `mod.rs` loop, per client.md R1.4 — no unbounded
  buffering, no process termination); live/tool capacities at the shared
  reducer boundary; omp-only degradation; safe socket cleanup.
- [ ] R24–R24.1: independent reporter (T6); header pair + atomic omission
  (T8); restart/late-attach restore folded current state via checkpoint
  with no event history replayed; missed history never reconstructed;
  mid-turn file limitation observable; eviction/restart limitation
  observable (T9 + T10).
- [ ] Clean cutover: no aliases/shims; no version/incarnation fields; no
  shared Claude socket; no derived attention/badge/periodic state; T9 owns
  all new committed omp tests; full toolchain green only claimed at G8
  after T11 prose.

## 15. Run log

| Date | Event | Stage | Milestone | Session |
| 2026-09-22 | PLAN.md written (plan only, no execution) | Plan | M0 | OmpSpecAnalyst |
| 2026-09-22 | PLAN.md B1/B2 repair: T11 Files/Depends/Agent rows restored; duplicate stub §13 removed; order T11→T12→graph→§12→§13→§14→§15 | Plan | M0 | OmpSpecAnalyst |
| 2026-09-22 | PLAN.md thin-relay rewrite: snapshot design replaced end-to-end (T0 QA regen; T1 strip; T3 raw wire; T4 no-fold lifecycle; T5 single raw-event mapper owner; T10 raw-event smoke + loss limits; T11 thin PROTOCOL contract); diagram marked historical/superseded; mission/non-goals/decisions/schemas/gates/coverage/run log consistent | Plan | M0 | ThinRelayDesigner |
| 2026-09-22 | PLAN.md validator fixes: T1 drops `message_update` at the extension + G1 evidence; T6 closed caller list → audit obligation (seed list incl. shell/reclassify\*, shell/app.rs, all health_channel/HealthSnapshot sites); R23 channel saturation assigned to T5 mod.rs loop (client.md R1.4); T2/T3 path-seam split clarified | Plan | M0 | ThinRelayDesigner |
| 2026-09-22 | PLAN.md recovery-checkpoint rewrite: thin-relay model replaced with stateful per-invocation fold + hello→exactly-one-checkpoint→raw (T0 checkpoint/restart/file-limit/child-independence QA; T1 keep/reshape fold, 10 s retry, no queue/replay, message_update + tool_execution_update dropped; T3 four line classes + OmpCheckpoint schema; T4 checkpoint-gated publish, tombstone-blocks-checkpoint; T5 whole-state observation via EventCause::ExternalObservation, epoch establishment, per-turn one-primary-file, 16 actions, no child correlation; T9/T10 checkpoint-recovery + precise loss semantics; T11 four-class PROTOCOL target; relay-id wording; 16/per-turn/reducer-owned bounds; diagram banner enumerates raw/periodic/close→Gone/parent_id/R6.11/20-action mismatches; gates/acceptance/DAG/ownership consistent) | Plan | M0 | HybridPlanWriter |
| 2026-09-22 | session-start | Scoping | M0 | Bookkeeper |
| 2026-09-22 | decision: user approved delivery-profile.md v1 without revision | Scoping | M0 | Bookkeeper |
| 2026-09-22 | decision: Advisor granted definition-of-ready SCOPING SIGN-OFF; all checklist items confirmed, no blockers; scoping only, not decomposition-plan approval — stage transition Scoping → Decomposition | Decomposition | M0 | Bookkeeper |
| 2026-09-22 | decision: Advisor granted DECOMPOSITION-PLAN APPROVAL for decomposition.md; no blockers remain, architect contract authoring may proceed | Decomposition | M0 | Bookkeeper |
| 2026-09-22 | decision: Advisor approved stable inserted task T4A (provider-neutral atomic checkpoint event/reducer seam) with boundary/dependency/G3A corrections in PLAN.md and decomposition.md; corrected decomposition remains approved for contract authoring | Decomposition | M0 | Bookkeeper |
| 2026-09-22 | decision: contracts sealed at exact advisor-approved versions (T00 v1, T01 v2, T02 v1, T03 v3, T04 v1, T04A v2, T05 v3, T06 v2, T07 v2, T08 v1, T09 v3, T10 v2, T11 v2, T12 v2); advisor recommended sealing, architect luna-high Pass 3 overall PASS with no unresolved finding — stage transition Decomposition → Execution | Execution | M0 | Bookkeeper |
| 2026-09-22 | session-start | Execution | M0 | BookkeeperExec |
| 2026-09-22 | gate T0 · verdict: PASS · commit 311cf9daf7923db4c7bb4a699407dc525b2de02d (fast-forward); decision: none; deferred: none | Execution | M0 | BookkeeperExec |
| 2026-09-22 | gate T1 · verdict: PASS · commit 64d03fdbb5ab0b29b32b16228639533d727d58fe (fast-forward, rebased onto T0); decision: none; deferred: none | Execution | M0 | BookkeeperExec |
| 2026-09-22 | gate T2 · verdict: PASS · commit e3a57ba891e90e1039a82b04954999044799569f; decision: none; deferred: none | Execution | M0 | BookkeeperExec |
| 2026-09-22 | gate T6 · verdict: PASS · commit 32c0d44a737611f3cdf42729fa41584a755294ad; decision: none; deferred: none; scoped checks green; one pre-existing environment-coupled json_stream_state_change flake was reproduced without T6 and is not a T6 finding | Execution | M0 | BookkeeperExec |
| 2026-09-22 | decision: user approved RV-1 — registered reviewer spawn name luna-high maps to exact model openai-codex/gpt-5.6-luna:xhigh (raw model selectors are not valid spawn names), replacing the exhausted prior route to openai-codex-2/gpt-5.6-luna (usage_limit_reached); applies to T3/T4A retry reviews and all remaining task reviewers; implementer remains deepseek-flash, reviewer instances remain distinct | Execution | M0 | BookkeeperExec |
| 2026-09-22 | gate T8 · verdict: PASS · commit ee63fad5912adeee2ea47c8acd4633fdd6cc27f4 (registered reviewer luna-high routed to openai-codex/gpt-5.6-luna:xhigh); decision: none; deferred: none | Execution | M0 | BookkeeperExec |
| 2026-09-22 | gate T4A · verdict: PASS · commit bda57e29d7d88a6adebc6c0a65364ca71850b37c (fast-forwarded after T8; definitive reviewer registered luna-high routed to openai-codex/gpt-5.6-luna:xhigh; prior failed routes/substitute history preserved in report); decision: none beyond RV-1; deferred: none | Execution | M0 | BookkeeperExec |
| 2026-09-22 | gate T3 · verdict: PASS · commit a144a15cc6b0f70eb8f7cef98cecc3110d4be16a (fast-forwarded after T4A; definitive registered luna-high reviewer routed to openai-codex/gpt-5.6-luna:xhigh found a High F8 sanitizer leak missed by the substitute; correction verified with decoder 29-case and socket 102-check harnesses; no residual/deferral; RV-1 T3 retry complete); decision: none; deferred: none | Execution | M0 | BookkeeperExec |
| 2026-09-22 | gate T4 · verdict: PASS · commit d670f36559cda5555a24487e23f00c8494fb6bfb (fast-forwarded; registered reviewer luna-high routed to openai-codex/gpt-5.6-luna:xhigh, one clean pass); decision: none; deferred: none | Execution | M0 | BookkeeperExec |
| 2026-09-22 | gate T5 · verdict: PASS · commit b0cb5474ab4afddec2aadc9fd0abd37701a8e3dc (fast-forwarded; registered reviewer luna-high routed to openai-codex/gpt-5.6-luna:xhigh; 10 findings corrected); decision: none; deferred: none | Execution | M0 | BookkeeperExec |
| 2026-09-22 | escalation open (not a T5 defect): landed T04 methods `OmpLifecycle::on_disconnect` and `is_owner` have no caller; T03 emits no connection-close record, so wiring the module causes dead_code warnings and no explicit disconnect transition · brief: tasks/2026-09-21-agentgrid-omp-harness/escalation-T04-disconnect.md — stage transition Execution → Escalation | Escalation | M0 | BookkeeperExec |
| 2026-09-22 | escalation close (brief escalation-T04-disconnect.md): Advisor disposition DECOMPOSITION FLAW — correct now by removing unreachable T04 physical-liveness state/API; revise T04 contract to v2 touching `state.rs` only (remove `live`, `on_disconnect`, `is_owner`; current-owner bye uses ownership+tombstone state; silent close emits no record and mutates nothing; preserve fencing/publication/Gone/retirement/capacity behavior); T03/T05 gates remain valid; PLAN.md and decomposition.md authority wording already corrected — stage transition Escalation → Decomposition | Decomposition | M0 | BookkeeperExec |
| 2026-09-22 | decision: Advisor approved and sealed T04 contract v2 with version-matched Review Frame; T03 v3 and T05 v3 gates remain valid; T04 prior gate/commit d670f36559cda5555a24487e23f00c8494fb6bfb superseded pending narrow correction, history preserved — stage transition Decomposition → Execution | Execution | M0 | BookkeeperExec |
| 2026-09-22 | gate T4 v2 (superseding) · verdict: PASS · commit 5516986a705a9dffbf04d8240f98e2a042e7b97f (fast-forwarded after T5; registered reviewer luna-high routed to openai-codex/gpt-5.6-luna:xhigh, one clean pass); v1 gate/commit d670f36559cda5555a24487e23f00c8494fb6bfb retained as history; decision: none; deferred: none | Execution | M0 | BookkeeperExec |
| 2026-09-22 | gate T7 · verdict: PASS · commit 8bb67a155f2661918c455fcb8637d94bd3e44ae0 (fast-forwarded; registered reviewer luna-high routed to openai-codex/gpt-5.6-luna:xhigh, one clean pass; 18/18 actual runtime/socket smoke); decision: none; deferred: none | Execution | M0 | BookkeeperExec |
