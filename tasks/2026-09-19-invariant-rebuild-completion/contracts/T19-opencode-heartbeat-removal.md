# T19 — Remove OpenCode's synthetic heartbeat; attention-bearing turns carry their liveness (Milestone 4a, blocking)

**Contract version** — 4 (**sealed**; supersedes v3, which is in implementation). **v3→v4 (advisor
ruling, 2026-09-21, on runtime evidence): add Rule 3 — attestation-aware rollup.** Instrumenting two
throwaway worktrees (pre-T19 and `9feda68`) against Ajeesh's live server closed the causal chain and
showed the display bug is produced by **three** consumers of one bad assertion, not two: 11 of the 16
stale rows are seeded by Rule 1's door (22 `NotRequested → running=true` observations in 1000; the
seeds' newest message is a **user** message or their history is empty), and the other **5 are their
parents**, promoted to `Running` by `shell/reclassify.rs`'s R6 stage, which copies a running child's
`turn_started` and **live liveness basis** onto a parent whose own observations were `ClosedNow` —
applied, published as `needs_you`, and then overwritten. The epoch guard was proven innocent
(**0 `StaleTurnEpoch` drops**) and keys are stable (500 distinct ids, one key each). So Rules 1–2 fix
the seeds but not the 5 promoted parents: promotion treats "the child has an open turn" as a fact
when, under Rule 2, it may only be an uncertain one. Rule 3 makes the rollup consume the child's
**post-attestation effective classification** instead. Full evidence in
`escalation-T19-old-sessions-running.md`. **v2→v3 (advisor ruling, 2026-09-21, on Ajeesh's live
report): core model/source-truth gap, correct now — fix forward, not a new task and not a revert.** v2's
implementation satisfied its own acceptance, but its `W`-arm exemption rests on a premise that is
false: a REST observation that could not establish closure was being read as evidence that a turn
is **still open**. Measured live on the v2 build: 500 sessions, **16 `running` and visible**, ages
1.7 d–12.7 d, 9 rendered rows — against T18's proof of 500/500 `Idle` and zero rows on the same
server, i.e. pre-existing model state that the old unconditional age demotion was masking.
Traced: `is_running` defaults **true** for an inconclusive probe (`opencode/mapper.rs:2296-2301`),
so a session whose newest message is an unanswered **user** message maps to `OpenNow`, opens a
self-confirming `Phase::Running { TurnBasis::FirstObservedOpen }` that no path re-evaluates
(`machine.rs:1056-1091`), never expires under OpenCode's untimed admission (`snapshot.rs:311-312`),
and is now exempted (`shell/reclassify.rs:185-193`). The removed heartbeat never covered this class
(a `FirstObservedOpen` turn with no open tool is not heartbeat-eligible). v3 therefore fixes **two
distinct responsibilities** — the source assertion and the assertion's expiry — because either
alone leaves one false-state direction open. Full case:
`escalation-T19-old-sessions-running.md`. **T19's inverse rollback trigger is correctly engaged:
this blocks Milestone 4a's progress, and T14 and T17 stay undispatched until v3 gates.**

**Review Frame (advisor, v3 — reissued with the source-truth and attestation amendments)** — Context:
T19 v2 removed synthetic freshness but its `W` exemption exposed a pre-existing fabrication:
inconclusive REST probes default to `OpenNow`, and `FirstObservedOpen` carried no expiry of its
attestation, so historical sessions became indefinitely `Running`. Expectations: make REST turn
evidence explicit — unfinished assistant work may attest open, while user/absent/not-requested/failed
probes become visible `Unknown` unless another authoritative fact exists; carry open-attestation
provenance through the shared model; keep loss-detecting event-attested OpenCode turns visible beyond
`W`, but turn stale observation-only openness into visible `Unknown` after `W`; never hide by age,
invent activity, add a threshold, or branch on harness name; preserve active waits, closed-verdict
demotion, reconnect outcomes and JSON/TUI agreement; prove the live historical-session case. Depth:
full—wire-evidence taxonomy, admission/unknown policy, turn-basis migration, `W` boundary, both
projections, cold-start genuine-running positive control, reconnect/selective-failure paths,
hierarchical rollup and multi-child precedence, specs and both false-state directions are
load-bearing. (v4 adds the rollup/precedence clause on the advisor's instruction; the rest of the
frame is unchanged.)

**Rule 3 — attestation-aware rollup (v4).** R6 parent promotion must consume each child's
**post-attestation effective classification**, never the child's raw structural open turn or a
copied liveness basis:
- a child may promote its parent to `Running` **only when that child is currently and truthfully
  `Running`** after Rules 1–2;
- a child whose open assertion has expired to visible `Unknown` may roll up **at most visible
  `Unknown`** — it must never be upgraded back to `Running` at the parent;
- if **any** child is currently attested `Running`, the existing R6 `Running` promotion stands;
  if none is `Running` but at least one is `Unknown`, the parent may inherit `Unknown` under R6's
  rollup semantics; if neither, no promotion occurs;
- an `Unknown` rollup **must not overwrite a parent's own current, directly-evidenced attention**
  (`NeedsYou` or otherwise stronger);
- beyond that, R6's existing precedence among truthfully classified states is retained — this is
  not a licence to redesign hierarchy priority without a spec brief.

**The invariant is monotonic evidence: aggregation may preserve or weaken a child's certainty,
never strengthen `Unknown` into `Running`.**

**Rule 1 restatement (v4).** A newest **user** message is `Unknown` **at any age** when it is the
only state evidence — the wire says nothing about whether a turn is running for it. `NotRequested`
is a **fetch-control outcome, not a liveness fact**, and must not flow through any `is_running`
default (`true` or otherwise). Empty history and a failed probe are likewise Unknown/unavailable. An
explicitly **unfinished assistant** message may provide an observation-open assertion, which Rule 2
still bounds by `W`; past `W` with no newer evidence it is visible `Unknown`. **The mapper contract
must name these cases individually rather than retain a boolean `finished`/`not-finished` collapse.**

## The rules v3/v4 add

**Rule 1 — source truth: an inconclusive probe never asserts openness.** The REST turn decision must
stop collapsing to a default-true boolean and instead produce **explicit outcomes**. A newest
**unfinished assistant** message may assert observed-open **only if the wire explicitly identifies it
as unfinished assistant work**; a newest **user** message, an **absent** message, a `NotRequested`
probe and a **failed** probe are **Unknown/unavailable at any age** unless another authoritative field
proves openness. This is an independent source-truth decision: **age can never turn an unsupported
assertion into evidence.** A *fresh* unanswered-user session is still `Unknown` — visibly
attention-preserving under the approved unavailable-state posture — and is **not** `Running` merely
because it is fresh.

**Rule 2 — expiry: an open assertion carries its provenance and expires.** The shared model must carry
the **provenance/authority** of an open assertion:
- a REST `FirstObservedOpen` is current **only while its source evidence is inside `W`**; past `W`
  with no newer attestation it becomes the **visible `Unknown`** state — never `Idle`-hidden, never
  indefinitely `Running`;
- an **event-attested** turn on OpenCode's **loss-detecting** SSE path may remain `Running` beyond
  `W` until a terminal event or a disconnect-triggered authoritative resync changes it.

Expressed as a **harness-neutral authority/basis fact**, not a harness-name branch. **No new
threshold — `W` is the bound.** v2's active-human-wait rule and closed-verdict demotion are preserved.

**Why both:** the mapper correction stops the fabrication immediately; the attestation expiry handles
a genuinely conclusive REST-open observation that later goes stale. Either alone leaves one direction
open, and together they stop any future producer from collapsing "observed open once" into "attested
open forever" — without hiding old sessions by age.

**v1→v2 record (history).** v1's sealed rule deferred age-demotion only for
`AttentionState::Running`, and its equivalence argument claimed the removed heartbeat "was doing
nothing except keeping `last_updated` fresh". Both were falsified by the refine loop's probe: the
heartbeat's eligibility predicate never inspected the human wait
(`session_state/machine.rs:452-460`, `:470-497`), so it covered a **permission-waiting session
with an open turn/tool** — and `machine.attention()` masks exactly that case as
`AttentionState::NeedsYou` (`machine.rs:1478-1482`, returning *before* the liveness basis is
computed at `:1483`), a variant that carries only `kind` and `turn_ended` (`snapshot.rs:158-161`).
With the lane gone, an unmet permission wait ages out to `Idle`/hidden at `W` — the product's
primary attention signal, which delivery profile v1 calls non-deferrable. The advisor ruled this
a **modelling gap, not a wording gap**: `AttentionState` collapses presentation precedence and
liveness, so presentation may not erase adapter-asserted liveness. v2 owns the minimal shared
model change (advisor option 1) and adds the proofs its v1 shape could not make. The stopped v1
pass earned the **reproduction**, not review credit: v2 gets a reissued frame and a fresh full
pass. Full case: `escalation-T19.md`; supporting facts: `evidence/T19-mechanism-inventory.md`
and `evidence/T19-needsyou-inventory.md`.

**Review Frame (advisor, v2)** — Context: T19 removes OpenCode's synthetic heartbeat after v1
proved incomplete: `NeedsYou` can mask an open, heartbeat-eligible turn while discarding its
liveness basis, so a `Running`-only exemption loses the product's primary attention signal.
Expectations: carry the existing `LivenessBasis` through every `NeedsYou` producer; let the shared
`W` classifier preserve only attention whose basis still categorizes it live; keep active waits
visible without freshness/publication, while closed verdicts and expired leases still demote;
remove the OpenCode lane and hand T17 an explicit zero-OpenCode-caller inventory; preserve
reconnect outcomes and JSON wire shape; amend R3.4. Depth: full—model variant migration, every
constructor, active-wait versus closed-verdict distinction, timed versus untimed liveness, both
projections, resync closure, Claude non-regression, caller ownership, specs and rollback
directions are load-bearing.

**Why this task exists** — Invariant 4 is "zero periodic sweeps, zero synthetic heartbeats".
T14 removes OpenCode's periodic REST reconciliation sweep; T17 was written to remove the
30-second heartbeat as *Claude's* mechanism. That premise was false: the lane has a live OpenCode
caller (`opencode/mod.rs:460` spawn, body `:1340`, documented at `:426-430`), and the scheduler
is shared (`session_state/publication.rs`; `HEARTBEAT_INTERVAL` = 30 s, `machine.rs:294`). The
advisor ruled this an **unowned residual, not a carve-out**, and not deferrable. Root cause of the
miss (`decisions.md`): T15's *lease-caller* inventory was generalized into ownership of the shared
*heartbeat scheduler*. T17 v2 made this task a prerequisite; T17 v3 (same day) consumes the shared
surface this task defines.

## The general invariant this task establishes

**Every attention state that can be age-demoted while masking an open turn must retain the
adapter-asserted liveness basis; presentation precedence may not erase it.** The
`W` classifier then preserves only attention whose basis still categorizes it live. This is
harness-neutral: no harness-name branch, no boolean, no timestamp, no new threshold, no
fallback/default constructor, no JSON wire field.

## Current behaviour, stated exactly (all `file:line`, detail in the two evidence files)

- **Lease → demotion.** Claude admits with `Some(MAX_LIFETIME_MILLIS)` (`claude/mod.rs:612`),
  OpenCode with `None` (`opencode/mod.rs:1452`); stored once as
  `SessionState::max_lifetime_millis` (`machine.rs:437`, set `:737`), embedded by
  `liveness_basis()` (`machine.rs:502-522`) into a `LivenessBasis` carried as a **mandatory**
  field of `AttentionState::{Running,Stale}` (`snapshot.rs:129-131`, `:163-167`), consumed at
  render time by `shell/reclassify.rs:88-96`. `LivenessBasis::category` (`snapshot.rs:310-331`)
  never consults elapsed time for an untimed basis (`:311-312`) and compares against the bound
  otherwise (`:313-319`). Demotion depends on the **presence** of a lease, not on age alone.
- **The masking.** `attention()` (`machine.rs:1477-1502`) is a precedence chain: an active
  `HumanWait` returns `NeedsYou { kind, turn_ended: wait.since }` at `:1478-1482` **before**
  `liveness_basis()` is called; a closed `Phase::Idle { verdict: Some(..) }` returns the same
  variant from `:1493-1499` with nothing open and no wait. `NeedsYou` (`snapshot.rs:158-161`)
  carries no basis, so the two are indistinguishable to any consumer.
- **What the lane covered.** `heartbeat_eligible` (`machine.rs:452-460`) = event-started blocking
  turn OR any open blocking tool, lease-aware, **never inspecting the wait** — so a
  wait-bearing open turn was republished every 30 s (`publication.rs:600-631`) and a
  closed-verdict `NeedsYou` was not. That asymmetry is the fact the classifier must recover.
- **The W arm.** Demotes on effective age alone, exempting only `ObservationStatus::Unavailable`
  (`reclassify.rs:120-160`, `:143`), and never consults `liveness`.
- **Both projections.** `shell::reclassify` is the one classifier: the TUI calls it at render
  time, `--json` once (`json_stream/comparable.rs:127`; DTO from the reclassified set `:196-217`).
  The JSON DTO exposes only `state`/`needs_kind` for a needs-you session (`dto.rs:384-393`), and
  needs **no** change: the rule lives on the snapshot, upstream of DTO mapping.
- **Transport health is not per-session.** SSE liveness is process-global (`health.rs:34-67`,
  `:171-180`) and never reaches `SessionSnapshot`; `reclassify` sees only
  `Vec<SessionSnapshot>, now, window` (`reclassify.rs:80-84`). The session-level facts are the
  resync's observation outcomes.
- **Prior art / spec.** Lease-level notes exist (`snapshot.rs:273-276`, `:304-306`;
  `machine.rs:430-436`, `:468-469`; `registry.rs:211-214`; `reclassify.rs:22-24`) but concern the
  lease pass, orthogonal to `W`. For `W`, `overview.md` R3.4 (`:162-170`) states the **contrary**
  rule and must be amended. R3.4 `:189-192` also *documents* the heartbeat keeping a
  `NeedsYou`-badged open tool fresh — the case v1 missed.
- **Caller inventory (T17's prerequisite).** Live callers: OpenCode (`opencode/mod.rs:460` →
  `:1340` → `mapper.rs:1126`) and Claude (`claude/mod.rs:455` → `:536` → `mapper.rs:1061`).
  `heartbeat_eligible` one runtime caller (`publication.rs:564`), `heartbeat_eligible_now` one
  (`:621`), `displayed_last_updated` one (corrective branch `:644`, inside
  `heartbeat_tick_inner` `:600`, branch `:637-654`). No dead runtime caller.

## Boundaries — owns

- `crates/opencode-client/src/opencode.rs` — the typed probe outcome: `latest_message_finished`'s
  boolean collapse is replaced by an explicit outcome the adapter can map (unfinished-assistant
  evidence distinguished from user/absent/inconclusive/failed). Keep the client transport-shaped:
  no dashboard policy in it.
- `crates/dashboard/src/opencode/mapper.rs` — the REST turn decision (`is_running`,
  `observation_kind`, the three emission sites) now maps those explicit outcomes to
  open / closed / unknown per Rule 1, plus `CONTRACT` block. `publish_output`, the observation
  helpers, `map_sweep`'s fence logic and the dead sweep plumbing are not in scope.
- `crates/dashboard/src/opencode/mod.rs` — the two probe/fetch gates
  (`resync_message_fetch`, `fetch_and_commit_detail`) stop emitting `NotRequested` as a proxy for
  "probably open"; the heartbeat lane's removal from v2 stands. Divergence checker, permission
  backstop, SSE listener, retry lane and resync are otherwise not in scope.
- `crates/dashboard/src/snapshot.rs` — the shared basis gains the **open-assertion provenance/
  authority** fact Rule 2 needs (which kind of evidence attests the open turn, and whether that
  authority is loss-detecting or not), harness-neutrally. `AttentionState::NeedsYou`'s basis from v2
  stands.
- `crates/dashboard/src/session_state/machine.rs` — attention/turn construction only, to populate
  that provenance (and the `FirstObservedOpen` vs event-attested distinction); reducers, freshness
  semantics, lease/eligibility and `heartbeat_eligible*` remain out of scope.
- `crates/dashboard/src/shell/reclassify.rs` — the `W` arm (defer age-demotion only while the open
  assertion is **currently attested**; past `W` with no newer attestation, an observation-only open
  becomes the visible `Unknown` state) **and the R6 promotion stage** (consume each child's
  post-attestation effective classification per Rule 3; the promoted parent carries the child's
  *effective* state, never a raw open turn or copied basis). Module doc/guarantees in sync.
- `crates/dashboard/src/shell/{reclassify_tests,reclassify_lease_tests}.rs`, `opencode/{mapper_tests,mod_tests}.rs`,
  `session_state/machine_tests.rs`, and the JSON-projection tests — behaviour tests for Rules 1–2 and
  every preserved v2 direction, on both projections.
- `crates/dashboard/src/json_stream/change_detect.rs` — **test fixtures only**, as in v2, each edit
  justified line by line.
- Specs and `CONTRACT` blocks, in the same change (invoke `writing-specs` first):
  `overview.md` R3/R3.4 (the amended rule plus the unknown/open attestation semantics),
  `client.md` R1.3/R1.7/R4.1 (the OpenCode probe and turn-evidence rule), and whichever of
  `visuals.md` R6.9 / the JSON requirements the change makes inaccurate. No new R-number, no new
  threshold.
- `evidence/T19-v3-cold-start-proof.md` — the post-fix live proof required by acceptance 11.

**must not touch** — the Claude adapter, its lease, its heartbeat lane, `MAX_LIFETIME_MILLIS` or
T16's identity/probe lane (T17's scope); the shared heartbeat scheduler, its APIs and its tests
(T17 deletes them once this task removes the last OpenCode caller); the divergence checker's
logic and the sweep fence machinery (T14's); the permission-lane loop; `is_running`; admission
policy; `inventory.counts`, the JSON classification mapping, the JSON visibility rule
(`visible = state != Idle`) or any JSON wire shape; `W`'s value; the mosaic's weights.

Required behavior:

1. **No OpenCode synthetic publication.** No interval, no heartbeat handoff, no
   `heartbeat_republish` line on the OpenCode path. The Claude lane keeps working unchanged.
2. **The invariant holds.** Every attention state that can be age-demoted while masking an open
   turn carries the adapter-asserted liveness basis; no constructor discards it, and the `W`
   classifier preserves only attention whose basis still categorizes it live.
3. **Active waits stay visible.** A live human wait on an open turn/tool remains visible past `W`
   on both projections, with `last_updated` and `activity_revision` unchanged and no publication
   emitted. Displayed age keeps advancing truthfully; visibility does not depend on it.
4. **Closed verdicts still demote.** A `NeedsYou` produced by the closed-verdict branch carries a
   non-open basis, so `W` demotes it exactly as today. A historical badge may not be kept current.
5. **Expired leases still demote.** A lease-governed attention whose basis no longer categorizes
   it live demotes as before, and only the live category is exempted.
6. **No fabricated freshness.** T18's rule stands (source activity time for observations, receipt
   for real events); receipt never becomes activity; `activity_revision` never advances from
   visibility maintenance.
7. **Silence is not liveness, and transport health is not per-session.** The process-global SSE
   facet must not be consulted as per-session liveness. A disconnect is not proof the turn died;
   the sustaining facts are the open observation plus the transport/reconnect contract, with all
   three resync outcomes pinned: **healthy transport + open turn ⇒ stays visible**; **detected
   disconnect ⇒ the existing serialized authoritative resync runs** (T11/T13b, no new listener);
   **resync says closed ⇒ close/demote**; **resync cannot observe ⇒ the established per-session
   `Unknown`/unavailable outcome, never `Gone`**; **resync says open ⇒ remains visible**.
8. **The Claude lane and lease are untouched**, and the gate report states what the amended `W`
   rule changes for Claude (expected: nothing beyond the shared `NeedsYou` case, by the
   lease(10 min) < `W`(15 min) argument) with tests for the expired-lease and live-confirmation
   directions.
9. **The inventory T17 depends on.** The gate report carries an explicit current-caller
   inventory showing **no remaining OpenCode runtime caller** of the heartbeat scheduler or its
   corrective publication, listing every remaining caller (expected: Claude only).
10. **The `Failed`-tool wait is recorded, not fixed.** Append to `deferred.md`: scenario — a
    correlated tool finishes `Failed` while the wait and/or turn persist (`machine.rs:1249`
    clears only on `Succeeded`); consequence — a possibly stale `NeedsYou` can remain; assumption
    — failure does not prove the human request resolved; promotion — spec/harness evidence that
    failure terminates the request, or a live stale-permission observation. Must be called out at
    Milestone 6; does not block this task. Lifecycle correction is explicitly **not** folded in.
11. `make build && make test && make clippy && make fmt` all clean.
12. **Source truth for REST turn evidence (Rule 1).** The REST turn decision produces **explicit
    outcomes** instead of a default-true boolean: a newest **unfinished assistant** message attests
    observed-open **only when the wire explicitly identifies it as unfinished assistant work**; a
    newest **user** message, an **absent** message, a `NotRequested` probe and a **failed** probe
    yield **Unknown/unavailable at any age** unless another authoritative field proves openness. Age
    never converts an unsupported assertion into evidence, and a *fresh* unanswered-user session is
    `Unknown` — visibly attention-preserving under the approved unavailable-state posture — not
    `Running`.
13. **Open-assertion provenance and expiry (Rule 2).** The shared model carries the
    provenance/authority of an open assertion, harness-neutrally: a REST `FirstObservedOpen` is
    current only while its **source evidence is inside `W`**, and past `W` with no newer attestation
    it becomes the **visible `Unknown`** state — never `Idle`-hidden, never indefinitely `Running`;
    an **event-attested** turn on OpenCode's **loss-detecting** SSE path stays `Running` beyond `W`
    until a terminal event or a disconnect-triggered authoritative resync changes it.
14. **Nothing is hidden by age, and no second rule is invented.** No new threshold (`W` is the
    bound), no harness-name branch in the classifier, no fabricated activity or publication; v2's
    active-human-wait `NeedsYou` rule, its closed-verdict demotion, its three resync outcomes and its
    unchanged JSON wire shape all still hold.
15. **The REST turn decision names its cases (Rule 1, v4).** The mapper's contract enumerates them
    individually — unfinished-assistant (observation-open, bounded by Rule 2), user-newest (Unknown
    at any age), absent/empty (Unknown), probe failure (Unknown/unavailable), fetch-control
    (`NotRequested`, carrying **no** liveness claim) — with no boolean `finished`/`not-finished`
    collapse surviving anywhere on the path.
16. **The rollup consumes effective classification (Rule 3).** The R6 promotion stage reads each
    child's **post-attestation** state: `Running` only from a currently, truthfully `Running` child;
    `Unknown` at most from an expired/uncertain child; any truthfully `Running` child wins; no child
    uncertainty overwrites a parent's own current directly-evidenced attention; no promotion from
    closed/`Idle` children; R6's precedence among truthful states otherwise unchanged.

**Conventions** — repo `CLAUDE.md`: logs to stderr; the adapter owns harness interpretation;
`CONTRACT` blocks stay in sync with their `DESIGN.md`; spec R-numbers are stable — cite, never
renumber; no new deps without justification.

**Skills to read and apply** — `code-quality`, `software-design`, `writing-unit-tests`, and
`writing-specs` before any spec edit.

**Acceptance — done when**:

1. **The lane is gone.** Ownership removal proven by the current-caller inventory of behavior 9;
   no-synthetic-publication proven by a **deterministic behaviour test** driven by an explicit or
   fake clock — not a wall-clock wait, not a grep or source-text pin.
2. **Untimed active wait > `W`** (the v1 falsifier, now the primary positive control): an
   OpenCode session admitted untimed, an open tool requiring permission plus the matching
   `HumanAttentionRequested`, then reclassification beyond `W` ⇒ still `NeedsYou`, still visible
   on **both** projections, `last_updated` and `activity_revision` unchanged, no publication.
3. **Closed-verdict `NeedsYou` > `W` demotes** on both projections — the no-false-positive
   direction, with the basis carrying no open turn.
4. **Timed lease directions:** a lease-bound active wait stays visible inside the lease and
   demotes after lease expiry; the existing `Running` case still holds.
5. **No false positive elsewhere:** a session with no current-liveness attention whose source
   activity is older than `W` is `Idle`/not visible on both projections, counts consistent under
   their distinct populations (no `inventory.counts == layout.counts` assertion).
6. **Resync outcomes pinned** — one test each for closed ⇒ demote, cannot-observe ⇒ the
   established `Unknown`/unavailable outcome and no `Gone`, still-open ⇒ remains visible — with
   the fact each depends on named in code and in the report.
7. **Claude non-regression** and the shared-rule consequence stated (behavior 8), with its tests.
8. **JSON wire shape unchanged** — no field added, no `SCHEMA_VERSION` change; the `--json` R47
   agreement test still passes and both projections agree under the amended rule.
9. **Spec/`CONTRACT` sync** in the same change; `deferred.md` carries the `Failed`-tool item.
10. `make build && make test && make clippy && make fmt` all clean.
11. **Post-fix live proof** (`evidence/T19-v3-cold-start-proof.md`), read-only against Ajeesh's own
    server with `DASHBOARD_DISABLE_QUOTA=all`, asserting **per record, never per total**: the
    historical records previously rendered as `running` are **not** current `Running`; an
    observation-only open whose evidence is older than `W` is **visible `Unknown`** or truthfully
    closed/`Idle` according to its evidence; any genuinely **event-attested** live turn remains
    visible. No count-equality assertion (`inventory.counts` vs `layout.counts` populations differ).
    The recorded pre-fix measurement for contrast: 500 sessions, 16 `running` and visible, ages
    1.7–12.7 d, 9 rendered rows.
12. **Source-taxonomy tests.** An unfinished-assistant-attested open turn stays `Running`; a newest
    **user** message, an **absent** message, a `NotRequested` probe and a **failed** probe each yield
    the Unknown/unavailable outcome **at any age, including immediately fresh** — and the gate report
    shows the positive control (a session the server genuinely reports as running) still displaying
    as running.
13. **Provenance/expiry tests.** `FirstObservedOpen` inside `W` is visible `Running`; the same
    assertion past `W` with no newer attestation is visible `Unknown` on **both** projections, never
    `Idle`-hidden and never `Running`; an event-attested turn on the loss-detecting path stays
    `Running` past `W` until a terminal event or a disconnect-triggered resync closes it; and every
    v2 direction still passes (active-wait `NeedsYou` past `W`, closed-verdict demotion, the three
    resync outcomes, JSON/TUI agreement, unchanged wire shape).
14. **Rollup precedence tests (Rule 3), all five directions, on both projections:**
    (a) an event-attested — or freshly observation-attested — `Running` child promotes its parent to
    `Running`; (b) a stale observation-only child becomes `Unknown` and promotes the parent to **at
    most `Unknown`**; (c) with mixed children, any truthfully `Running` child wins, otherwise
    `Unknown` if any is present; (d) no child uncertainty overwrites a parent's own current
    directly-evidenced attention; (e) no promotion from closed/`Idle` children.
15. **Live proof, per record and per relationship.** `evidence/T19-v3-cold-start-proof.md` (same
    file, extended for v4) must show on Ajeesh's own server: the **11 seed children** are no longer
    current `Running`; the **5 parents** are not re-upgraded to `Running` solely by those children;
    and any genuinely current, attested session is still visible. Assert per record **and** per
    parent/child relationship — never a bare total of zero.

**Rollback trigger (binding)** — a single instance of a genuinely running session, or a live
attention-bearing wait, being hidden or demoted by the amended rule reverts this commit; one
instance, not a pattern. The inverse — a closed or historical session rendering as current, a
fabricated close/`Gone` where the truth is unknown, or an attention whose basis was discarded by
a constructor — blocks the commit.

**Gate** — report-only (refine-loop) — the change alters REST turn-evidence semantics, the shared
model's open-assertion provenance, the one window classifier both projections share, removes a live
publication lane, and amends the spec that states the classifier's authority; independent review is
mandatory. **v3 is a fix-forward follow-up commit on top of `9feda68`** (no revert of the landed
work), and its review is a **fresh full pass over the complete final candidate against v3** — v2's
passes earn no credit for v3.

**Dependencies** — after T18 (gated, `4976731`) and after v2's landed commit (`9feda68`). **T19 v3
gates T14 and T17**: the advisor ruled that both stay undispatched until v3 gates, because T14
dispatches against this classifier and T17 consumes the same rule; T14's precondition names v3's
attestation-aware classifier and requires its regressions unchanged (T14 does not redesign it), and
T17 v5 consumes the same authority/provenance model rather than duplicating it. **Serializes with
T14 and T17** on the OpenCode runtime and the shared `session_state` machinery. Milestone 4a cannot
close until v3 gates. It does **not** need Ajeesh's observation window: its falsification is a
false negative in the render/model path, deterministically testable on both projections. It gates
Milestone 4a's close.
