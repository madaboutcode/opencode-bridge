# T09 — Can a permission event be lost on a healthy SSE connection?

## Verdict

**(c) Inconclusive from available material.** Nothing in this repository
states or denies that opencode2 can drop a `permission.asked`/
`permission.replied` frame while the SSE connection stays fully healthy
(no disconnect, no keepalive timeout). The two design documents T07
identified as the source of the permission lane's no-sequence-number
design never ask this question in that specific form — they reason about
*reconnect*-triggered gaps, not about a mid-stream drop on a connection
that never breaks. What would resolve it is named at the end.

## What "healthy connection" does and doesn't guarantee

TCP guarantees in-order, uncorrupted delivery of bytes the server actually
writes to the socket. It says nothing about whether the *application*
(opencode2's event-emission code) writes a given event to that socket in
the first place. A bounded internal broadcast/pub-sub channel that sheds
messages under backpressure, or a code path that only emits a permission
event to some subscribers, would produce exactly the scenario the contract
describes — a healthy TCP connection, no reconnect, a missing event — and
none of this repository's material confirms or rules out that opencode2's
server is built this way.

## Boundary-listed sources checked

**`SPEC.md`** (bridge spec, not the dashboard's permission lane, but the
only place in-repo that states a transport-reliability philosophy for
SSE): "SSE is a **latency optimization, not the correctness mechanism.**
Correctness comes from polling opencode (the source of truth); SSE just
makes notifications fast." (`SPEC.md:395-397`). Its "Missed-event /
reconnect guard" section frames the failure mode entirely as "The SSE
stream can drop **and reconnect**, and a terminal event could land in the
gap" (`SPEC.md:341`), and its robustness §7.3 backstop is stated to cover
"any missed event (half-open TCP, opencode restart, frame parse error)"
(`SPEC.md:407-409`) — three causes, all connection- or parse-level, none
of them "the server silently dropped one event while the connection and
parse both stayed fine." This section is about the bridge's own terminal
session-event tracking, a different code path and event family from the
dashboard's `permission.asked`/`replied` lane, so it is background on this
codebase's general assumptions, not direct evidence about the permission
lane.

**`docs/internal/opencode-wire-behavior-2026-08-27.md`** and
**`docs/internal/opencode-sse-event-catalog-2026-09-01.md`**: grepped for
drop/reliability/backpressure/ordering/best-effort language. The only hit
(`opencode-wire-behavior-2026-08-27.md:127`, "best-effort") is about a
cheap LLM possibly ignoring a reply-tag instruction, unrelated to
transport delivery. Neither document discusses SSE delivery guarantees or
event-loss mechanisms at all.

**`crates/opencode-client/src/sse.rs`** doc comments: the only
drop-related language is at `sse.rs:53-56`, about a frame that "parses as
JSON but carries no recognizable `type` field" or fails JSON parsing — a
*client-side* parsing decision ("the caller decides whether/how to log
this rather than the transport silently dropping it"). This governs
whether *our* code silently discards a malformed frame it already
received; it says nothing about whether opencode2's server ever declines
to send a frame in the first place.

## The two design documents T07 named

**`tasks/2026-09-10-turn-boundary-fence-race-implementation.plan.md`
§6/§7**: this plan is about a different race entirely — stale REST
responses overwriting newer live SSE state during detail/sweep/permission
*reconcile* fetches (§1, §6 "Snapshot timing," §7 "Permission mapper
test"). It never discusses whether opencode2 can fail to emit a permission
event; its "Stale outcome" pre-decision (§6: "SSE is the newer source of
truth; the periodic sweep remains the recovery path for REST-only facts")
presupposes SSE delivery *within its own race model*, not backpressure
loss server-side.

**`tasks/2026-09-09-opencode-permission-detection.design.md` §7**
(`PermissionLane` contract) plus its problem-model framing in §1/§2: this
is the actual design source, and it comes closest to the question without
answering it:

- §1 states the external system is "not ours, may change shape without
  notice. Treated as an assumption, not a guarantee, throughout"
  (`...design.md:56-58`) — a blanket disclaimer about the whole opencode
  wire protocol, not a specific finding about event-loss mechanics.
- The reasoning given for why these two events skip the sequence gate is
  a wire-format fact, not a reliability argument: "opencode emits
  `permission.asked`/`permission.replied` SSE events, but both lack a
  `durable` envelope" (`...design.md:5-7`). This explains why no sequence
  number *exists to check* — it is not a statement that the events
  themselves are guaranteed to arrive.
- Every failure scenario the design analyzes in §7/§9 is keyed to
  **reconnect** or **sweep-discovery of an already-gated session**:
  "Between a reconnect and the next successful (non-stale) reconciliation
  fetch, the pending set reflects pre-disconnect knowledge" (Known
  Limitations, `...design.md:397-399`); the "Outage test" is "opencode2
  goes offline mid-gate → existing `run_sse_loop` backoff/reconnect
  fires" (`...design.md:499-501`); the motivating incident and §9's first
  scenario is a session "already sitting at a gate before agentgrid ever
  attached to it" (`...design.md:478-489`) — i.e., a session observed
  late, not a frame dropped mid-stream from an already-attached,
  never-disconnected session.
- §8's assumptions table has one row about `GET
  /api/session/{id}/permission` staleness ("The permission-list endpoint
  reflects current server state at response time, not a stale/
  eventually-consistent cache" — invalidated by "Staleness observed in
  the field," with "No fallback beyond re-verifying against opencode
  directly if this is ever observed — flagged, not solved, since there's
  currently no evidence it happens," `...design.md:473`). This is about
  the REST reconcile endpoint's own consistency, not about SSE frame
  delivery, and is explicitly flagged as unresolved by the designers
  themselves — the closest the document comes to admitting a gap in its
  knowledge of opencode2's guarantees, but about a different call than
  the SSE stream.

None of this material shows the designers asked "can opencode2 drop a
permission event server-side while the SSE connection stays healthy" and
answered it either way. What they did reason about and design against is
narrower: reconnect gaps, and sessions not yet observed. The periodic
sweep they built (`run_reconcile_sweep`, unconditional per session per
pass — the same mechanism T07's evidence describes at
`tasks/2026-09-19-invariant-rebuild-completion/evidence/T07-permission-reconcile-subsumption.md:66-75`)
would, as a side effect, also eventually recover from a healthy-connection
silent drop — but T07's own evidence already established this is
incidental self-healing on a timer, not a designed detection mechanism for
that specific scenario, since the permission lane (per
`crates/dashboard/src/opencode/mapper_permission.rs`'s module doc, read
for corroboration though it sits outside this contract's strict
boundary list) has no way to notice a gap in this event family at all.

## What would resolve this

- **opencode2's own server documentation or source** describing its
  internal event-emission path (bounded broadcast channel? per-subscriber
  queue with drop-on-full? fan-out that could silently skip a slow
  reader?) — not available in this repository ("No opencode2 server
  source is available in this repository," confirmed by the contract and
  by this investigation finding no such source under the repo root).
- **A live test forcing high SSE backpressure or load**: open many
  permission gates in rapid succession while deliberately slow-reading the
  SSE stream (e.g., a client that pauses `next()` calls), and check
  whether `GET /session/{id}/permission` ever shows a gate that no
  `permission.asked` frame was ever received for, on a connection that
  never disconnected or hit its idle timeout. This would give a direct,
  empirical yes/no.
- **A question to opencode2's own maintainers or external docs** about
  the event stream's delivery guarantees under load — outside this
  repository's material by definition, but the most direct source if it
  exists.

## Scope answer

Per the contract's stated purpose: this does not establish that Milestone
4a needs its own mechanism for permission-event loss, nor does it clear
that concern as unreachable. It leaves the question open pending one of
the three resolutions above. In the meantime, T07's evidence already
establishes that the existing periodic permission-reconcile sweep is the
only mechanism in the current design that would ever recover from this
scenario if it turns out to be real — the same fact holds regardless of
which way this specific question resolves.
