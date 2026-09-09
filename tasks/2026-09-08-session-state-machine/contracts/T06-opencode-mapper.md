# T06 — OpenCode ingress/reconciliation mapper

**Contract version** — 3

**Context** — goal: `opencode/mapper.rs` (`OpenCodeIngressMapper`,
`OpenCodeRefreshFence`, `map_sse_fragment`, `map_rest_observation`) — owns
all SSE/REST decoding, session demux, fragment assembly, action rendering,
question classification, stale/superseded-response rejection, and the
`durable.seq` ordering fence, emitting `session_state::events::CanonicalEvent`
only after a frame or response passes it · who uses it: feeds T04's
`session_state::registry`; live wiring into the running `OpencodeAdapter`
is T07's job (M4), not this task's · scale: every OpenCode session's SSE
stream + REST polling, ordinary ~8 concurrent · criticality: the only
correctness barrier against replayed/out-of-order SSE and REST races
corrupting shared session state — an ordering bug here is silent
corruption, not a crash.

**Delivery profile** — `tasks/2026-09-08-session-state-machine/delivery-profile.md` version 1 · task override: none

**Boundaries** — owns: `crates/dashboard/src/opencode/mapper.rs` and
`mapper_tests.rs` (new files). Also owns the narrow `mod mapper;` declaration
in `opencode/mod.rs` required to enroll this new private mapper; do not
otherwise change `mod.rs`. Must not touch: the existing
`crates/dashboard/src/opencode/{reconcile.rs,session_state.rs,action_line.rs}`
and their test files — this is the current per-adapter state logic this
run's design supersedes, but removal/rewiring is T07's job (M4), not this
task's. If this task's tests need to exercise real captured SSE/REST
shapes, add fixtures under this task's own test file rather than editing
`reconcile.rs`/`session_state.rs`. Also must not touch:
`crates/dashboard/src/claude/**` (T05's independent write surface),
`crates/dashboard/src/session_state/{events.rs,machine.rs,registry.rs,publication.rs}`
(T03/T04, already gated — read their public surface, don't edit; a genuine
gap is a stop-and-report, not a silent edit), `crates/dashboard/src/adapter.rs`,
`crates/dashboard/src/snapshot.rs`.

**Conventions** — `make build && make test && make clippy && make fmt` must
pass (project CLAUDE.md). Module gets a `CONTRACT` doc block (GUARANTEES /
EXPECTS / FAILURE BEHAVIOR / DOES NOT / KNOWN LIMITATIONS) matching this
run's existing modules' shape. Core never sees raw harness wire format
(project CLAUDE.md) — no SSE/REST/`seq`/generation/token type, and no raw
name or raw argument, may cross into `session_state::events`. Every
`GUARANTEE`, `EXPECTS` violation, and failure behavior gets a test (project
CLAUDE.md, "Testing").

**Skills to read and apply** — `software-design`, `code-quality`, `writing-unit-tests`

**Acceptance — done when**

1. `map_sse_fragment` demuxes by session ID, joins `input.started {id,name}`
   with `called {id,input}` on the shared native ID only, and renders the
   action; an unmatched `called` (no prior `input.started` with that ID)
   emits no `ToolStarted`. `progress`/`success` affect only their own
   actual ID; REST never emits a per-tool terminal.
2. **`durable.seq` fence, exact per design §7.2:** every valid
   session-scoped SSE envelope carries `durable.seq`; the mapper retains
   the greatest accepted sequence per admitted native session and rejects
   any frame with `seq` missing or `<= last_source_seq` before any
   fragment/canonical mutation — no fragment, canonical event, snapshot, or
   refresh side effect for a rejected frame. Every valid session-scoped
   frame advances the watermark even when its kind isn't otherwise
   consumed. A forward gap is accepted without inventing missing events and
   schedules a fenced detail refresh (the refresh trigger itself, not a
   real REST call, is this task's scope — actual REST scheduling wiring is
   adapter-runtime, T07).
 3. **Local operation fence, exact per design §7.2:** one private monotonic
    `operation_seq` per session governs SSE commits, detail requests/commits,
    sweep/list operations, and route-generation transitions. A newer sweep
    invalidates every older detail response; a newer detail request, accepted
    detail response, SSE input, or route transition invalidates an older
    sweep's per-session absence decision. The mapper tracks input/detail/sweep
    watermarks and tokens without allowing any operation or response
    watermark to move backward. Accepted-response commit and canonical
    enqueue are one serialized path. A rejected, superseded, failed, or
    malformed response emits no canonical event, no absence tombstone, no
    state mutation.
4. REST detail/list maps only descriptor and turn-level observed facts
   (`SessionObserved` with `Keep`/`Set`/`Clear` + `NoTurnFact`/`OpenNow`/
   `ClosedNow`) — never fabricates `ToolFinished`, never clears a
   tool-backed human wait. A dependent fetch failure maps to `Keep`, never
   `Clear`; message-fetch failure leaves existing assistant text
   unchanged.
5. The captured `question` flow: `session.tool.success` carrying the same
   call ID maps to `ToolFinished(Succeeded)` and clears only the correlated
   wait (mirrors T05's item 5 constraint — do not emit `Succeeded` for a
   failed/cancelled outcome). Question cancellation remains unresolved,
   consistent with `deferred.md` item 1 — not fixed here.
 6. Absence-tombstone eligibility, exact per design §7.2: a sweep emits
    absence only when it is the newest valid sweep, complete, and no newer
    conflicting operation exists. Its baseline captures the active admission
    set, each route's `SessionKey` and admission generation, and the relevant
    per-session watermarks. A route absent at sweep start, or whose key or
    generation changes before commit, is immune to that sweep's absence
    result; routes admitted or re-admitted after sweep start cannot be
    tombstoned by it. Completeness is proven by the returned count against
    the requested page size (design doc line ~807-808's `len == 500`
    wording): `sessions.len() < limit` is complete; `sessions.len() ==
    limit` is capped/incomplete — listed records are upserted, no absence
    tombstone emitted.
    An eligible tombstone transitions `Active` to `Quarantined` rather than
    deleting all route knowledge. Late SSE in quarantine may only trigger a
    fenced detail refresh and never directly re-admits or emits a canonical
    event. Only a successful current REST response proving existence
    transitions quarantine back to `Active` with a fresh `SessionKey`, route
    generation, source watermark, and fragment state; all old-generation
    detail/sweep tokens remain ineligible. The private absence-tombstone
    decision becomes `SessionEvent::Gone` only at the adapter publication
    boundary — it is not itself a canonical shared event (that boundary is
    T07's, this task returns the private decision only).
7. The OpenCode-private name-fragment map is bounded:
   `MAX_TOOL_NAME_FRAGMENTS_PER_SESSION = 256`, global max `8192`. Retains
   only the observed `input.started` name → `called` join direction, never
   reverse/called fragments. The newest excess fragment is dropped,
   existing fragments remain, no `ToolStarted` is fabricated.
8. Design §11.1's OpenCode-relevant scenarios and §5.5's fragment-bound
   case have passing tests: `input.started`+`called` join on matching ID
    only; unmatched `called` emits nothing; a newer SSE input invalidates
    older detail, a newer detail invalidates prior detail, a newer sweep
    invalidates older detail, newer detail/SSE invalidates sweep absence, and
    route-generation changes fence both; missing/duplicate/decreasing
    `durable.seq`
   rejected before mutation, forward gap accepted with a scheduled refresh
   and no invented facts; reconnect replay cannot reopen a completed tool;
   identical duplicate starts and repeated terminals are idempotent, a
    conflicting duplicate start mutates nothing; rejected/failed/malformed
    responses emit nothing and preserve text on message-fetch failure while
    preserving all fence state; a capped list (`sessions.len() == limit`)
    upserts without a tombstone; a sweep cannot tombstone a route admitted
    after it starts;
    tombstone quarantine retains enough state for fenced late-SSE refresh;
    only current REST proof re-admits with a fresh key/generation; old
    generation detail/sweep responses are rejected; repeated question success,
    conflicting duplicate starts, and progress isolation are idempotent;
    per-session and global fragment-map bounds reject newest-excess without
    fabricating a tool.
9. `make build && make test && make clippy && make fmt` pass on the run
   branch.

**Gate** — report-only (refine-loop)

**Dependencies** — T03, T04 (both gated; consumes their public types
read-only). Independent write surface from T05 — may run in parallel with
it once both contracts are sealed.

## Review Frame

**Context:** OpenCode mapper — SSE/REST decoding, fragment assembly, and the dual ordering fence (durable.seq + local operation_seq). First task touching OpenCode in this run; no prior M1/M2 work to build on. Silent corruption on an ordering bug. (Frame v3; contract v3.)

**Expectations:** durable.seq is a strict per-session watermark — missing/duplicate/decreasing frames rejected before any mutation. One per-session operation order governs SSE, detail, sweep, and route-generation transitions: newer sweep invalidates older detail, while newer detail/SSE/route activity invalidates an older sweep's absence decision; watermarks never regress. REST never fabricates ToolFinished. Absence baselines are generation-bound to routes active at sweep start. A tombstone retains quarantine state; late SSE can only trigger fenced refresh, and current REST proof alone re-admits with a fresh key, generation, watermark, and fragment state. Deferred item 1 (question cancellation) is not acceptance criteria.

**Depth:** High. New ground with no prior run coverage — cross-kind ordering, generation-protected sweep baselines, and post-tombstone quarantine are load-bearing and their failure mode is silent corruption. Focus on: watermark reject-before-mutate ordering and non-regression, operation-seq invalidation symmetry across detail/sweep/SSE, reconnect-replay idempotency, route-generation transitions, tombstone quarantine and REST-proven fresh re-admission, stale-token exclusion, and fragment-map bounds. Give the fence logic the same scrutiny T03's reducer received.
