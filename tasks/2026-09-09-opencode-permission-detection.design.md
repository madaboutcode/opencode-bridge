# opencode permission-prompt detection — Design

Source: agentgrid showed an opencode session sitting at opencode's own
"Permission required" TUI prompt as plain `Running`. Root cause chain
confirmed by live capture (`crates/dashboard/src/logging/DESIGN.md`,
commit `f923c48`): opencode emits `permission.asked`/`permission.replied`
SSE events, but both lack a `durable` envelope, so `opencode/mapper.rs`'s
`map_sse_fragment` seq-gate (`let Some(seq) = event.seq else { return
MapperOutput::default(); }`, ~line 950) drops them before any kind-based
interpretation runs.

This doc follows `~/.claude/skills/software-design`'s process end to end,
on the advisor's instruction to re-derive the earlier ad hoc scoping
conversation through the actual methodology rather than accept it as-is.

**Revision note (this pass):** the first version of this document was
reviewed and withheld — five findings, all preserved and closed below:
a reconcile/live-stream race (§7, `PermissionLane`), an unbounded
stuck-badge path plus a misclassified `404` in the failure model (§7),
a genuine contradiction between set-cardinality and per-gate correlation
semantics (§7), an unnamed coupling between the two lanes plus an
unspecified per-turn-vs-all-gates retirement question (§4, §8, §9), and
an unverified claim that this design actually catches the reported
incident (§9, now verified against source — see the sweep-discovery
finding below, which changed §6's recommendation).

## 1. Problem model

**User-visible outcome.** A session with at least one genuinely pending
opencode permission gate shows `NeedsYou(Permission)`, never `Running`.
Once no gate is pending — resolved, its turn ended in error, the session
ended, or connectivity was lost long enough that the adapter can no
longer trust its own view — the badge clears.

**Actors.** opencode2 server (event/REST source), the opencode adapter
(`crates/dashboard/src/opencode/`), `session_state` core (shared
reducer, harness-agnostic), `mosaic` (renderer), the human who acts on
the badge.

**Primary entities.** A permission gate (`per_id`, tied to a specific
tool call via `source.id`), a session's set of currently-pending gates.

**Workflow.** A gate opens; zero or more additional gates may open
concurrently on the same session; each gate resolves independently
(allow/deny) or is force-closed by its turn ending in error, the session
ending, or a stream disconnect invalidating prior knowledge.

**Invariants.**
- A session with ≥1 pending gate must never show `Running`. (The bug.)
- A session with 0 pending gates must not show a stuck `Permission`
  badge indefinitely. (The opposite failure — less dangerous, still
  wrong.)
- Core never sees raw harness wire format; the adapter is the only place
  that knows opencode's JSON shapes (project convention, `CLAUDE.md`).

**External system.** opencode2's HTTP+SSE protocol — not ours, may
change shape without notice. Treated as an assumption, not a guarantee,
throughout.

**Unknowns, not guessed at:** whether any opencode event kind besides
`permission.asked`/`replied` also lacks `durable`; what `AttentionState`
a reject-induced turn-error currently resolves to; whether other
ephemeral (non-durable) event families exist beyond permissions.

**Stripped as accidental complexity** (solution-shaped, not
requirements): "use a HashMap", "bypass the seq gate", "reuse `ToolId`"
— set aside for candidate generation below.

## 2. Discovery memo

**Volatility map.** Most likely to change in 12 months: opencode's own
permission wire shape (the `PermissionV2Reply` naming implies a V1
existed and changed already) and the set of *other* ephemeral,
non-durable event kinds opencode might add. Least likely to change: the
generic `session_state` reducer's `HumanAttentionRequested/Resolved`
contract — already shared and proven by the Claude adapter. The boundary
that should contain the likely change is the opencode adapter's
translation layer; core and mosaic must never need to change if
opencode's JSON shape does.

**Core vs shell.** Pure logic: "given a pending-gate set and one fact
(asked/replied/turn-error/reconcile), what's the new set, and did
cardinality just cross zero." Shell: SSE parsing, the seq-gate's
REST-race arbitration, HTTP calls, reconnect detection. Today's
`map_sse_fragment` conflates the shell concern (sequencing/gap/REST-race
bookkeeping, `SessionFence`'s actual job) with kind dispatch. Pending-gate
tracking is new pure logic and belongs in neither the fence's sequencing
state nor scattered across dispatch — it's its own small pure
component.

**Failure domains.** SSE disconnect/reconnect must degrade gracefully —
never a permanent false badge. A malformed permission payload: drop and
log, never panic, never wedge session state. An abandoned session with
gates never resolved: the pending-gate table must be bounded, not grow
forever. Blast radius: a bug in permission tracking must not touch
`SessionFence.accept_sse`'s sequencing/gap correctness for ordinary
events (independently confirmed safe — `accept_sse` is self-contained
and untouched by any path that doesn't call it).

**Data lifecycle** (entity: one permission gate). Opened
(`permission.asked`, `per_id` + `source.id` known) → joined by 0..N
concurrent siblings → resolved individually (`permission.replied`) or
force-closed (turn error / session end / reconnect invalidation) →
retired. The *session-level* effect (`NeedsYou` asserted/cleared) is a
pure function of the pending-set's cardinality crossing zero — not of
any individual gate's identity.

**State ownership.** The opencode adapter alone owns "which gates are
pending" (core never sees wire format). Not persisted — adapter-local,
in-memory, fully re-derivable from the server (matches this project's
"don't add disk state" constraint). This is where the investigation
found something the earlier ad hoc pass missed: opencode exposes `GET
/api/session/{id}/permission`, returning the server's authoritative
current pending list. State ownership doesn't have to mean "the adapter
is the sole source of truth forever between events" — it can mean "the
adapter caches the server's truth, refreshed on the same triggers that
already refresh other cached facts in this file." Idempotency/dedup
naturally keys on `per_id`, opencode's own identity for a gate.

## 3. Layer stack (existing, confirmed unchanged by this feature)

```
opencode2 HTTP/SSE server        -> external, not ours
opencode-client (sse.rs, Client) -> raw transport: Event{kind,session_id,seq,data}; REST calls
opencode adapter (mapper.rs)     -> opencode-specific interpretation + sequencing/gap/REST-race
                                     arbitration (SessionFence) for durable events
session_state (machine.rs, ...)  -> harness-agnostic: HumanAttentionRequested/Resolved -> AttentionState
mosaic (view.rs, block.rs, ...)  -> render: AttentionState -> tile visuals (already generic)
```

This feature fits entirely inside the existing "opencode adapter" layer.
No new layer, no change to `session_state` or `mosaic` — both are
already generic across harnesses (confirmed by tracing Claude's existing
permission pipeline end to end during investigation).

## 4. Candidate decompositions

### Candidate 1 — Carve-out inside the existing sequencing fence

Extend `SessionFence`/`map_sse_fragment` with an allowlist check for the
two permission kinds; add a `pending_permissions` map and a
`per_id -> source.id` correlation table as new fields on the existing
fence struct; reuse the existing quarantine check; emit
`HumanAttentionRequested/Resolved` from the same dispatch function.

- Ownership: `SessionFence` now owns two unrelated concerns —
  sequencing/gap arbitration (its original job) and permission
  bookkeeping (new).
- Boundary: none new; everything stays inside `mapper.rs`'s existing
  types.
- Pattern: none named — ad hoc extension.
- Trade-off: cheapest to write. But single responsibility erodes: the
  next ephemeral event kind repeats the same bolt-on inside the same
  struct that also guards ordinary tool-call ordering — raising the
  reasoning burden for anyone touching sequencing later, for a reason
  unrelated to sequencing.

### Candidate 2 — Two admission lanes, one dispatcher

Recognizes the data-lifecycle finding as a real structural split:
opencode's wire protocol has a durable/sequenced family (session
lifecycle, tool execution — ordering matters, dedup is seq-based) and an
ephemeral/id-correlated family (permission asked/replied — ordering
across *different* gates doesn't matter, dedup is domain-id-based).

- `SequencedLane` — today's `SessionFence`, responsibility unchanged.
- `PermissionLane` (new, small) — owns exactly one session's pending-gate
  set + `per_id -> source.id` correlation. One sentence: "tracks which
  permission gates are currently open for one session."
- A thin dispatcher in `map_sse_fragment` routes a frame to whichever
  lane matches its kind. **Correction from review:** the lanes never call
  into each other's types, but they are not fully mutually ignorant — a
  turn ending in error is a `SequencedLane` outcome, and it must retire
  any pending permission wait (§4's original "neither lane needs to know
  the other exists" overstated this; restated precisely below, §4 end).
  `PermissionLane`'s output translates to
  `CanonicalEventKind::HumanAttentionRequested/Resolved` through the same
  call site `SequencedLane`'s output already uses — no duplicated
  translation step.
- Pattern: Strategy / pipeline-lane split, per event-kind admission.
- Trade-off: one new small file/type, clean single-responsibility
  boundary, cheap deletion test. Slightly more ceremony than Candidate 1
  for exactly two kinds today — but two structurally-alike kinds already
  showed up in one investigation pass; this isn't a hypothetical future,
  it's the second data point already in hand.

### Candidate 3 — Reconciliation-first (REST is truth, SSE is a nudge)

Treat `GET /api/session/{id}/permission` as authoritative; on every
existing trigger that already calls `fetch_and_commit_detail` (unknown
route, gap, quarantine refresh) — and on reconnect — also fetch and diff
the permission list. `permission.asked/replied` become nudges to refresh
rather than being parsed for their own content.

- Ownership: opencode server is sole owner of "what's pending"; adapter
  never maintains independently-derived truth, only a cache.
- Boundary: one new REST call in `opencode-client`, wired into the
  existing refresh path.
- Pattern: read-through cache / reconciliation loop — the same shape
  this codebase's own reconcile-sweep already uses as "the correctness
  backstop regardless" of what the stream says (existing code comment,
  `run_sse_loop`).
- Trade-off: strongest correctness story, immune to lost events by
  construction. Cost: pure-REST for every single ask/reply adds a
  round-trip of latency before the badge can appear — directly regresses
  the requirement this whole effort exists for ("show `NeedsYou`
  immediately"). In practice this ends up being Candidate 2 plus a REST
  reconciliation call layered on top for the reconnect/gap case
  specifically, not a wholesale replacement of the streaming path.

**The precise coupling (closing the review finding):** the dispatcher —
which already has to route every frame somewhere — carries exactly one
named fan-out rule: a sequenced `TurnEnded{outcome: Failed | Interrupted}`
is forwarded to `PermissionLane.on_turn_ended()` as a retirement trigger,
in addition to its normal `SequencedLane` handling. This is a one-way,
named edge at the dispatch boundary. Neither lane's own type references
the other; `SequencedLane`'s internals are unmodified by this edge
existing. The deletion test in §9 is restated accordingly.

This also raises a question the first pass didn't specify: does a turn
error retire *all* currently-pending gates, or only the ones opened
during that turn? Every gate carries `source.messageID`. Retiring
everything is only correct if a session never runs two turns
concurrently — otherwise it's a false clear for the other turn's still-
open gate, the exact failure class this feature exists to remove. This
is recorded as a tracked assumption in §8, not assumed silently.

## 5. Comparison

**Engineering quality:** 2 > 3(pure) > 1. Candidate 1 erodes an existing
type's single responsibility. Candidate 2 leaves every existing type's
responsibility intact and adds one new, narrowly-scoped one. Candidate 3
in pure form trades a boundary violation of a different kind — this one
adapter fact becomes poll-driven while every other fact in the same
adapter is stream-driven, an inconsistency of its own.

**Simplicity:** Candidate 1 types out fastest but is the "simplicity
that won't survive the first requirement change" the skill warns about —
a third ephemeral event kind, or three-vs-two concurrent gates, forces
edits scattered through the same overloaded function. Candidate 2 costs
one new ~100-line file for a boundary that holds under both of those
changes. Pure Candidate 3 isn't simpler, just differently shaped, and is
the most expensive to build correctly (new REST call, retry/backoff,
changed timing guarantees).

## 6. Recommendation

**Candidate 2 for the streaming path** (fast, matches "show `NeedsYou`
immediately"), **with Candidate 3's reconciliation idea grafted onto
every existing discovery/refresh trigger** — not just
`fetch_and_commit_detail` (gap, quarantine refresh, unknown-SSE-route
admission), but also `run_reconcile_sweep`
(`crates/dashboard/src/opencode/mod.rs:197`), verified by reading the
source to be a *separate* mechanism: a periodic, bulk `list_sessions()`
sweep that admits every session the mapper doesn't yet know about. This
is the actual path that discovers a session that was already sitting at
a gate before agentgrid ever attached to it — the literal reported
incident. `fetch_and_commit_detail` alone does not cover that case: it
only runs for a *known* session's gap/quarantine refresh or for a route
first observed via a live SSE frame. A session already gated at attach
time may never produce a fresh SSE frame the adapter can key off before
the sweep admits it. **Both triggers need the permission-list fetch, and
the sweep path is the higher-priority one** — this is why the design's
first validation scenario (§9) is now the sweep-discovery case, ahead of
the ordinary happy path.

This replaces "clear pending waits on reconnect and hope the badge is
self-correcting" (the advisor's earlier approved fallback, made without
knowledge of the endpoint) with "reconcile against the authoritative
source, on every trigger that already exists for discovering or
refreshing a session's state, using mechanisms this codebase already
trusts for exactly this class of gap."

**Trade-off accepted:** one new small type, one new REST call added to
two existing call sites (not one), and both the already-rare
gap/reconnect path and the periodic sweep now fetch one more thing per
session. **Stated accurately, correcting an earlier claim in this same
section:** the sweep already pays a per-session `list_messages` call,
but only for *non-running* sessions — §8's safety decision to fetch the
permission list *unconditionally*, including running sessions (since a
gated session's own `status` field isn't yet confirmed to differ from
plain `running`), means this genuinely adds one new per-sweep call for a
population that previously paid nothing. That's a real added cost, not
free parity with an existing one — almost certainly fine at this
dashboard's scale, but the assumption and this recommendation must agree
with each other rather than one understating the other.

**What would change my mind:** if `GET /api/session/{id}/permission`
turns out unreliable, slow, or itself sometimes stale — fall back to
Candidate 2's plain "clear on reconnect," which stays on record as the
simpler, already-approved alternative.

## 7. Component contracts (intended — finalized in code at implementation)

### `PermissionLane`

State held per native session: the pending gate-id set; a
**generation counter** (`u64`, incremented on every locally-applied
mutation — asked/replied/turn-error-retire/session-removal); and an
**asserted correlation** (`Option<ToolId>`) — the one correlation string
core is currently holding for this session's wait, held fixed for the
lifetime of a single non-empty episode regardless of which individual
gates open or close within it. This field is what closes the review's
contradiction finding: `Opened`/`Retired` are about the *episode*
(cardinality crossing zero), but the string emitted with each must be
stable across the whole episode, not recomputed from whichever gate
happens to close last.

**GUARANTEES**
- Tracks exactly the set of gate ids opened and not yet retired for one
  native session.
- Emits `Opened{correlation}` only on the empty→non-empty transition,
  where `correlation` becomes the episode's asserted correlation
  (deterministically chosen — e.g. the triggering gate's `source.id`, or
  for a reconcile-discovered multi-gate episode, the lexicographically
  first `source.id` among the discovered gates). **`source.id` is
  preferred but not guaranteed present** — `source` carries a
  discriminant (`type: "tool"` observed; other variants may exist) and
  may itself be absent. When `source` is missing or `source.type` isn't
  `"tool"`, fall back to the gate's own `per_id`. Whichever string is
  chosen for a gate at `asked`-time is the same string used if that gate
  is later the sole reason for a `replied`-triggered no-op check — the
  adapter's own table guarantees this, not opencode. Emits
  `Retired{correlation}` only on the non-empty→empty transition, always
  using the episode's *asserted* correlation — never a newly-computed
  one, even if the gate that most recently closed had a different id.
  A second concurrent gate opening or closing while the set stays
  non-empty emits nothing.
- Duplicate `permission.asked` for an already-tracked id: no-op.
- `permission.replied` referencing an untracked or already-retired id:
  no-op, never a panic (this is the documented, expected shape of
  opencode's own sibling-gate auto-resolution, confirmed live).
- Every accept/drop decision is logged (prior cycle's drop-record-per-
  guard rule applies here too).
- **Reconcile responses never race a live event past correctness
  (closes the review's race finding).** A reconcile fetch captures
  `generation` at issue time. On response, the lane applies it only if
  `generation` is unchanged since — i.e., no `asked`/`replied`/turn-error
  was locally applied while the fetch was in flight. If the generation
  moved, the response is discarded whole (never partially merged) and
  logged as stale; the live stream is definitionally more current than a
  snapshot taken before it. This is the same watermark-arbitration
  discipline `SessionFence.operation_seq`/`can_commit_detail` already
  uses for ordinary detail-refresh races in this file — reused, not
  reinvented. **A stale-discard sets a one-bit "reconcile wanted" flag**
  for that session. Since sweep now fetches every session's permission
  list unconditionally every pass (§8), this flag mainly tightens
  detection latency rather than closing an unbounded gap — worst case
  without it is already one `RECONCILE_INTERVAL`, because sweep would
  have re-fetched anyway. It matters more for
  `fetch_and_commit_detail`'s own one-shot, event-driven call site: that
  function doesn't loop or retry on its own, so without the flag a
  discarded response there is simply lost until the next sweep tick:
  the flag lets the very next eligible trigger (another gap, or the next
  sweep pass, whichever comes first) treat this session as
  unconditionally worth reconciling again, rather than waiting out a
  full interval on a busy session that keeps advancing its own
  generation.
- A successful (non-stale) reconcile may add gates the stream never
  reported (the sweep-discovery case, §6/§9) — this is a legitimate
  empty→non-empty transition like any other and asserts a fresh
  correlation. It may also remove gates the stream never resolved
  (resolved while disconnected) — a legitimate non-empty→empty
  transition using the already-asserted correlation.
- **Cap behavior is drop-new.** At the table's bound (mirrors this
  file's existing `MAX_TOOL_NAME_FRAGMENTS_PER_SESSION` pattern; exact
  number TBD at implementation), a newly-observed gate id beyond the cap
  is not tracked, and this is logged. Drop-new is chosen over evicting an
  existing tracked id because evicting a still-pending gate risks a
  false `Retired` — the dangerous direction (§1's invariant) — while
  failing to track one more gate merely keeps an already-correct
  `NeedsYou` badge on.

**EXPECTS**
- Called only with events already confirmed to belong to this native
  session (upstream dispatch's responsibility).
- The same correlation string is used for a gate's contribution to
  `Opened` and to its own resolution — guaranteed by the adapter's own
  `per_id -> source.id` table, not by opencode itself.

**FAILURE BEHAVIOR**
- Malformed/unparseable payload: drop + log, no state change.
- Table growth: capped and drop-new past the cap (above); cleared
  entirely on session removal.
- See the reconciliation contract below for REST-specific failure
  handling — it is intentionally *not* folded into this lane's own
  failure behavior, since success/failure/absence of a session are
  facts about the transport and the server, not about gate tracking.

**DOES NOT**
- Decide tile visuals (mosaic's job, already generic).
- Persist anything to disk.
- Know Claude exists.
- Scope turn-error retirement by `messageID` in v1 (§4, §8 — a tracked
  assumption, not a silent omission).

**KNOWN LIMITATIONS**
- Between a reconnect and the next successful (non-stale) reconciliation
  fetch, the pending set reflects pre-disconnect knowledge.

### Reconciliation extension: `fetch_and_commit_detail` and `run_reconcile_sweep`

Both existing functions gain the same one additional REST call and the
same three-way response handling — named explicitly, not left as a
binary success/failure (closing the review's misclassification finding):

**GUARANTEES**
- `PermissionReconcile::Current(gates)` — the ordinary 200 response,
  including an empty list. Applied via `PermissionLane`'s
  generation-fenced replace (above). This is the only path that both
  adds sweep-discovered gates and clears gates resolved while
  disconnected.
- `PermissionReconcile::SessionGone` (404) — treated as authoritative,
  not as a failure. Routed to this adapter's *existing* session-removal
  path (the same one a tombstone/quarantine already drives), which tears
  down `PermissionLane`'s state for that session as a side effect of
  normal removal — not a special case invented inside the lane.
- `PermissionReconcile::TransportFailed` — the only outcome that counts
  toward a bounded failure counter (below). `Current` and `SessionGone`
  both reset the counter to zero, since both mean the server was
  successfully reached.

**FAILURE BEHAVIOR**
- A single `TransportFailed` keeps the existing pending set as-is
  (stale, not wiped). Whether it counts toward the bound below depends
  on where it came from (second bullet) — this distinction closes a
  review finding: the naive version attached the bound to the wrong
  failure.
- **The counter only advances on sweep-paced attempts.**
  `run_reconcile_sweep` is naturally rate-limited by
  `RECONCILE_INTERVAL`; a `TransportFailed` from a sweep-issued fetch
  increments the per-session counter. A `TransportFailed` from
  `fetch_and_commit_detail` (event-driven, can fire many times in a
  burst under a gap storm) updates staleness bookkeeping but **never**
  increments the counter — it has no natural pacing of its own, and
  counting it would let a one-second connectivity blip burn through N
  and clear a live badge. This reuses `RECONCILE_INTERVAL`'s existing
  pacing instead of inventing a second timer.
- **A global failure counts too, at the right level.** If
  `run_reconcile_sweep`'s own `list_sessions()` call fails outright
  (today's existing `Err` branch, `opencode/mod.rs`), every
  currently-tracked session's `PermissionLane` receives one
  `TransportFailed` as if its own per-session fetch had failed — this is
  what closes the review's "the bound is attached to the wrong failure"
  finding: without this, a total-outage scenario never reaches a
  per-session fetch at all, the per-session counter never advances, and
  a genuinely pending badge would sit forever despite the bound existing.
  No new state or mechanism — the existing sweep-failure branch just
  fans one more signal out to every tracked lane, at the same sweep
  pacing.
- **Bounded, not indefinite (closes the review's unbounded-badge
  finding):** after N consecutive counted `TransportFailed` results
  (exact N TBD at implementation, e.g. 3), the pending set is cleared
  defensively and the counter resets. This trades a theoretical false
  negative (a gate that's still genuinely pending, on a session or a
  server the adapter can no longer successfully reach) for eliminating a
  permanent false-positive badge — and it is self-healing: any further
  live `permission.asked` re-asserts the badge normally the moment the
  stream delivers one. The original `KNOWN LIMITATIONS` claim of "a
  bounded window, not a permanent gap" is now actually true of the
  contract, not just asserted by it — both the wrong-failure-level gap
  and the burst-clearing gap are closed by the two rules above.

## 8. Assumptions

| Assumption | Invalidated by | Fallback |
|---|---|---|
| `per_id`/`source.id` remain the correlation identity | opencode protocol version change | Parsing isolated to `PermissionLane`; a shape change is a local edit (validated by the change test below) |
| `GET /api/session/{id}/permission` is safe on the existing gap/reconnect *and* sweep cadence | Rate limiting discovered at implementation | Fall back to plain clear-on-reconnect (Candidate 2's base form) |
| Pending-gate count stays small under normal use | A session that churns through many gates without ever resolving | Cap (drop-new) + clear-on-session-end already covers this |
| opencode's turn-error-on-reject is stable | opencode later makes reject a graceful in-turn continuation | Turn-error retire trigger just fires less often — harmless |
| **One active turn per opencode session at a time** — both observed concurrent gates in live testing shared a single `messageID` | opencode is confirmed to run genuinely concurrent turns on one session | Scope turn-error retirement to gates whose `source.messageID` matches the ending turn — the data is already present on every gate, so this is a filter added to the retire-all call, not a redesign |
| The permission-list endpoint reflects current server state at response time, not a stale/eventually-consistent cache | Staleness observed in the field | Generation-fencing (§7) already discards a reconcile response superseded by a *local* live event; it does not protect against the server itself returning stale data with nothing local to contradict it. No fallback beyond re-verifying against opencode directly if this is ever observed — flagged, not solved, since there's currently no evidence it happens |
| `SessionInfo.status` for a gated session is not reliably distinguishable from `running` | Confirmed otherwise during implementation | The sweep's permission-list fetch runs unconditionally per session (not gated by `is_running`, unlike the existing `list_messages` optimization) — the safe default regardless of which status string opencode actually reports while gated |

## 9. Validation and failure analysis

- **Sweep-discovered, already-gated session (the reported incident,
  verified — now the first scenario, not an afterthought):** agentgrid
  starts (or a session becomes visible to it) after the gate already
  opened. `run_reconcile_sweep` admits the unknown route
  (`opencode/mod.rs:197`, confirmed by reading the source to have no
  dependency on a live SSE frame ever having arrived for that session)
  and its new per-session permission-list fetch finds a non-empty
  pending set on the very first pass — asserting `NeedsYou(Permission)`
  immediately, with no live event required. This is the case the whole
  effort exists for; without the sweep-path fetch (missed in the first
  version of this document), the design would not have fixed the
  reported bug.
- **Happy path:** gate opens → `Opened` → `NeedsYou(Permission)` →
  allowed → `Retired` → cleared. Composes cleanly.
- **Concurrent-gates race with reconcile:** gate A opens; a
  gap/quarantine reconcile fetch starts; while it's in flight, A
  resolves via live `permission.replied` (generation advances, set
  empties, `Retired` fires); the in-flight fetch's response (still
  showing A pending) lands after — discarded as stale per the
  generation check, never reinstating the badge. This is the scenario
  the first version of this document missed entirely.
- **Outage test:** opencode2 goes offline mid-gate → existing
  `run_sse_loop` backoff/reconnect fires → reconciliation returns
  `Current` (still pending → keep badge, fresh generation) or the gate
  resolved while disconnected (→ clear). A string of `TransportFailed`
  responses clears the badge defensively after the bound, self-healing
  on the next real event. A `SessionGone` (404) routes to existing
  session-removal handling. Contained; no cascade into sequencing.
- **Change test** ("opencode adds a third ephemeral kind"): add one
  sibling lane or extend `PermissionLane`'s dispatch; `SequencedLane`
  and existing mapper code untouched — one component changes.
  (Candidate 1 would instead touch the shared fence struct again.)
- **Testability test:** `PermissionLane`'s transition logic is pure — a
  sequence of `{asked(id), replied(id), turn_error, reconcile(gen,
  outcome)}` inputs and set/generation/correlation/emission outputs. No
  HTTP, no tokio, plain data — including the generation-fencing and
  stale-discard behavior, which needs no real clock or real request.
- **Deletion test (restated per the coupling finding):** remove opencode
  permission detection = delete `PermissionLane`, its dispatch line, the
  one named turn-error fan-out line in the dispatcher, and the
  reconciliation REST call at both call sites. `SequencedLane`'s own
  internals are provably untouched (never references the new type); the
  shared dispatcher loses one line. Core/mosaic unaffected — already
  generic, pre-existing.

## 10. Open questions

- Exact bound for the pending-gate table, and exact N for the
  consecutive-`TransportFailed` bound — pick concrete numbers at
  implementation (e.g. mirror `MAX_TOOL_NAME_FRAGMENTS_PER_SESSION` for
  the former; 3 consecutive failures for the latter), not a boundary
  question.
- **Confirmed, not open:** a reject-induced turn error currently
  resolves to `AttentionState::Idle` (`opencode/mapper.rs`'s
  `session.execution.failed` arm hardcodes `attention: None`, and
  `machine.rs::attention()` falls through to `Idle` once no wait and no
  open turn/tools remain). This is a **pre-existing gap in general
  turn-failure reporting** — any failed turn looks like an idle
  completion today, not something introduced by this feature. Once this
  feature correctly retires the permission wait on turn-error (§4),
  reject will newly surface this existing gap for that one case instead
  of masking it behind a wait that never cleared. Flagged for Ajeesh's
  own prioritization; out of scope here per this project's own
  scope-discipline convention — not fixed silently, not expanded into.
- Whether the new REST call needs new types in `opencode-client` or can
  reuse existing patterns there — implementation detail, not a boundary
  question.
- Whether `PermissionLane` is its own file or a struct inside
  `mapper.rs` — naming/organization call for implementation; the
  boundary is settled either way.
