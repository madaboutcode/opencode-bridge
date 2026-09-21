# T19 — Remove OpenCode's synthetic heartbeat; attention-bearing turns carry their liveness (Milestone 4a, blocking)

**Contract version** — 2 (**sealed**). **v1→v2 (advisor ruling, 2026-09-21): contract/decomposition
incomplete, correct now.** v1's sealed rule deferred age-demotion only for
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

- `crates/dashboard/src/snapshot.rs` — `AttentionState::NeedsYou` gains the existing
  `LivenessBasis` field; its doc states the invariant above. Variant size: mind
  `clippy::large_enum_variant` (currently allowed on `PublicationOutput`, verify here).
- `crates/dashboard/src/session_state/machine.rs` — **attention construction only**: populate
  the basis in **both** `NeedsYou` producers (`:1478-1482` from the machine's current liveness
  basis; `:1493-1499` from the same basis, which reports no open turn), plus the module doc and
  the attention/`NeedsYou` tests. **Migrate every constructor explicitly** — no default, no
  `Default` impl, no `..`-style silent fill. Reducers, freshness semantics, lease/eligibility
  logic and `heartbeat_eligible*` are **not** in scope.
- `crates/dashboard/src/shell/reclassify.rs` — the `W` arm: defer age-demotion only for attention
  whose basis still categorizes it live (the `Running` case via its basis, and `NeedsYou` via the
  basis this task adds). The lease pass (`:88-118`) is otherwise untouched, as is the rest of the
  file. Module `CONTRACT` block in sync.
- `crates/dashboard/src/shell/reclassify_tests.rs`, `reclassify_lease_tests.rs` — behaviour tests
  for the four proofs below.
- `crates/dashboard/src/opencode/mod.rs` — remove the heartbeat lane: the spawn (`:460`), the
  `run_heartbeat_loop` body (`:1340`), interval/shutdown wiring, and the module doc's heartbeat
  entry (`:426-430`). Divergence checker, permission backstop, SSE listener, retry lane and
  resync are **not** in scope (T14 owns the checker's deletion), and `is_running`/admission are
  untouched.
- `crates/dashboard/src/opencode/mapper.rs` — remove the `heartbeat_tick` handoff (`:1126`) and
  anything existing only to serve it; the module `CONTRACT` block in the same change. (Editorial
  correction, 2026-09-21: the sealed text named a module `DESIGN.md` here, but the `opencode/`
  module has none — only `claude/`, `logging/` and the crate root do — so this is a
  `CONTRACT`-block-only obligation, not a design-doc edit.) `publish_output`, the observation
  helpers and `map_sweep`'s fences are not in scope.
- `crates/dashboard/src/opencode/{mapper_tests,mod_tests}.rs` — replace the heartbeat tests and
  the removed lane's doc claims with behaviour tests; no test may pin the removed timer.
- `crates/dashboard/src/json_stream/change_detect.rs` — **test fixtures only**, where an existing
  emission test asserted over a session the amended `W` no longer demotes. Each such edit is
  justified line by line in the gate report; **no production line, no wire field, no
  `SCHEMA_VERSION` change**.
- Specs, in the same change (invoke `writing-specs` first, per `docs/specs/CLAUDE.md`):
  `docs/specs/dashboard/overview.md` R3.4 — required, it states the contrary rule today — plus
  R3 (`:108-170`), and whichever of `visuals.md` R6.9 / `client.md` R1.7 the change makes
  inaccurate. No new R-number, no new threshold.
- `deferred.md` — append the `Failed`-tool wait item in the advisor's terms (below).
- Whichever docs/`DESIGN.md` the `NeedsYou` shape change makes inaccurate.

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

**Rollback trigger (binding)** — a single instance of a genuinely running session, or a live
attention-bearing wait, being hidden or demoted by the amended rule reverts this commit; one
instance, not a pattern. The inverse — a closed or historical session rendering as current, a
fabricated close/`Gone` where the truth is unknown, or an attention whose basis was discarded by
a constructor — blocks the commit.

**Gate** — report-only (refine-loop) — the change alters the shared model variant, the one window
classifier both projections share, removes a live publication lane, and amends the spec that
states the classifier's authority; independent review is mandatory, and the v2 pass is a **fresh
full pass over the complete final candidate** (v1's stopped pass earns no review credit).

**Dependencies** — after T18 (gated, `4976731`). **Before T14 and before T17**: T14's window
evidence should be gathered on a build with no synthetic heartbeats, and T17 may only delete the
shared scheduler once this task has removed its last OpenCode caller; T17 additionally **consumes
this task's shared `NeedsYou` liveness surface and must not create a second predicate**.
**Serializes with T14 and T17** on the OpenCode runtime and the shared `session_state` machinery
— never concurrent. It does **not** need Ajeesh's observation window: its falsification is a
false negative in the render/model path, deterministically testable on both projections. It gates
Milestone 4a's close.
