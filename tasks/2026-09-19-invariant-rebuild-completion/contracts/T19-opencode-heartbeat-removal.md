# T19 — Remove OpenCode's synthetic heartbeat; open-turn visibility from authoritative facts (Milestone 4a, blocking)

**Contract version** — 1 (**sealed**). Draft 2 carried the current-behaviour inventory that
closed the mechanism/boundary conflict draft 1 left open; the advisor withheld the frame until
that inventory existed, then approved sealing with the frame below. No implementer was
dispatched against a draft.

**Review Frame (advisor, v1)** — Context: T19 removes OpenCode's live caller of the shared
30-second synthetic heartbeat without letting a genuinely open, silent turn age out of view;
OpenCode already carries an untimed liveness basis, while Claude remains lease-governed until
T17. Expectations: delete only the OpenCode heartbeat spawn/loop/handoff; make the existing W
classifier defer age-demotion only for `Running` attention whose existing `LivenessBasis` still
categorizes it `Running`; never refresh freshness, publish a snapshot, or advance activity
revision; preserve closed/historical demotion; pin closed, unavailable and still-open reconnect
outcomes; prove the shared rule is unreachable for lease-expired Claude; amend R3.4 and deliver
the no-OpenCode-caller inventory T17 needs. Depth: full—shared-classifier semantics, both
projections, transport/resync closure, Claude non-regression, caller ownership, spec
truthfulness and both false-negative/false-positive rollback directions are load-bearing.

**Mechanism ruling (advisor, 2026-09-21)** — the policy stays in `shell/reclassify.rs`'s W arm:
`LivenessBasis::category(now)` already answers the liveness question correctly, and moving
screen-presence/window policy into `category` or `snapshot.rs` would conflate two judgments,
widen consumers and disturb T17's ownership. The W arm defers age-demotion only for
`AttentionState::Running` whose existing liveness category is `Running`. `session_state/` and
`snapshot.rs` are **read-only** — a settled boundary, not a preferred one; contrary
implementation discovery is an escalation.

**Why this task exists** — Invariant 4 is "zero periodic sweeps, zero synthetic heartbeats".
T14 removes OpenCode's periodic REST reconciliation sweep; T17 was written to remove the
30-second synthetic heartbeat as *Claude's* mechanism. That premise was false: **the
heartbeat lane has a live OpenCode caller today**, `crates/dashboard/src/opencode/mod.rs:460`
(spawn) with its body at `:1340`, listed in that module's doc at `:426-430`. The scheduler it
drives is shared (`session_state/publication.rs`; `HEARTBEAT_INTERVAL` = 30 s,
`session_state/machine.rs:294`). As the run stood, T17's current-caller inventory would have
found that caller and retained the scheduler, closing the run with a live 30-second synthetic
publication lane and Invariant 4 unclosed. The advisor ruled this an **unowned residual, not a
deliberate carve-out** (T14's transport-timer exemption covers keepalive/request-timeout/
reconnect-backoff timers, not a timer-driven synthetic publication), corrected now rather than
deferred. Root cause of the miss (recorded in `decisions.md`): T15's correct *lease-caller*
inventory was generalized into ownership of the shared *heartbeat scheduler* — different
inventories. T17 v1→v2 makes this task a prerequisite and turns a remaining caller into an
escalation.

**How the heartbeat works today, stated exactly** — every 30 seconds, for each
heartbeat-eligible session (open turn; `SessionRegistry::heartbeat_eligible`,
`registry.rs:344`), the lane republishes that session's **already-cached** projection as a
complete snapshot with a refreshed outer freshness stamp: no canonical event, no reducer call,
`activity_revision` unchanged (`session_state/publication.rs:446/463/600`; the
`heartbeat_republish` log line at `logging/mod.rs:257-270`). Its only product is display
freshness. It exists because the window demotes on age alone (below).

---

## Current-behaviour inventory (2026-09-21, read-only, `file:line`)

This section is the answer to the advisor's withheld-frame conditions (a)–(c). It is the
factual basis for the resolved mechanism below; the implementer does not have to re-derive it.

**(a) How a lease currently demotes a tile.** Claude admits every route with the lease:
`admit_with_key(key, descriptor, created_at, Some(MAX_LIFETIME_MILLIS))`
(`claude/mod.rs:612`). OpenCode admits with `None` (`opencode/mod.rs:1452`) — its persistent
SSE stream is trusted and carries no lease timeout (`registry.rs:210-214` states the contract).
The `Option` is stored once per machine as `SessionState::max_lifetime_millis`
(`session_state/machine.rs:437`, set at `:737`, never mutated), embedded into a `LivenessBasis`
by `machine.liveness_basis()` (`machine.rs:502-522`, the lease as fifth argument at `:513`,
`:520`), carried by value as a **mandatory** field of `AttentionState::Running` /
`AttentionState::Stale` (`snapshot.rs:129-131`, `:163-167`), copied verbatim into
`SessionSnapshot::attention` (`adapter_identity.rs:47`). At render time `shell::reclassify`
calls `liveness.category(now)` (`shell/reclassify.rs:88-96`) and rewrites `Running` → `Stale`
(`:97-105`) or → `Idle` (`:106-114`). `LivenessBasis::category` (`snapshot.rs:310-331`)
encodes the lease as the private `max_lifetime_millis_or_untimed` (`snapshot.rs:277`,
`UNTIMED = i64::MIN` at `:281`): for an untimed basis it consults elapsed time **never**
(`:311-312`), for a lease-bound basis it compares `now - last_activity_at <= max` (`:313-319`).
**So the demotion depends on the presence of a lease, not on elapsed time alone.**

**(b) The fact that distinguishes a lease-less OpenCode turn from a lease-governed Claude
turn.** It is already in the snapshot, privately: `attention.liveness`
(`snapshot.rs:131`) with `max_lifetime_millis_or_untimed` = `UNTIMED` for OpenCode and
`600000` for Claude. Fields are private and there is **no public accessor for lease
presence** — but the one public-in-crate judgment over it, `LivenessBasis::category(now)`,
already returns `Running` for any age while a turn or tool is open on an untimed basis. There
is **no dedicated snapshot field** for the admission parameter; the only publicly readable
harness distinguisher is `session_id.harness` (`snapshot.rs:78-81`), a source-name fact this
contract forbids the classifier from branching on. `observation: ObservationStatus`
(`snapshot.rs:390`) is independent of the lease, and `last_updated` is freshness. **No new
`session_state` surface is needed.**

**(c) Reach to both projections.** `shell::reclassify` is the single window classifier and
`--json` calls the same function once (`json_stream/comparable.rs:127`, DTO built from the
reclassified set at `:196-217`); the TUI calls it at render time. The **W arm**
(`reclassify.rs:120-160`) demotes on effective age alone — exempting only
`ObservationStatus::Unavailable` (`:143`) — and, crucially, **does not consult `liveness`
before demoting**, even after the lease pass has just decided the session is `Running`. No
serialized DTO field exposes the lease, and none needs to: the classification outcome
(`running`/`stale`/`needs_you`/`idle` — `dto.rs:373-393`) is shared by both projections, so a
rule expressed inside the existing classifier reaches both with no wire change.

**OpenCode transport health is not per-session.** SSE liveness is reported through
`OpencodeReporter`/`RawObs` (`health.rs:34-67`) by the SSE loop
(`opencode/mod.rs:792-793`, `:806`, `:819-826`) and derived into a **process-global** facet
(`health.rs:171-180`) that reaches the TUI header and `--json`'s `health.opencode.state`
(`dto.rs:250-266`), never `inventory`/`layout` and never `SessionSnapshot`
(`snapshot.rs:380-435`). The classifier receives only `Vec<SessionSnapshot>`, `now`, `window`
(`reclassify.rs:80-84`). **A per-session transport flag therefore cannot be the sustaining
fact; the per-session facts are the observation outcomes the resync produces.**

**No prior art for the policy; the spec says the opposite.** The lease-level note that an
untimed basis never expires on time alone exists in code and comments (`snapshot.rs:273-276`,
`:304-306`, `machine.rs:430-436`, `:468-469`, `registry.rs:211-214`, `reclassify.rs:22-24`) —
but that is the lease pass, orthogonal to the W arm. For W, `docs/specs/dashboard/overview.md`
R3.4 (`:162-170`) states the contrary rule explicitly: "`W` is the sole screen-presence and
current-classification authority, and no attention state overrides it… Nothing an adapter
reports exempts a session from `W`." **That sentence must be amended by this task**; it is the
spec the change makes inaccurate.

**Caller inventory (for T17).** Both adapters are live heartbeat callers:
opencode (`opencode/mod.rs:460` spawn → `:1340` loop → `mapper.rs:1126` → `shell.heartbeat_tick_with`),
claude (`claude/mod.rs:455` interval → `:536` arm → `mapper.rs:1061` → `shell.heartbeat_tick_with`).
`heartbeat_eligible` has one runtime caller (`publication.rs:564`), `heartbeat_eligible_now`
one (`publication.rs:621`), `displayed_last_updated` one (the corrective branch,
`publication.rs:644`); the corrective path itself runs inside `heartbeat_tick_inner` for both
harnesses. No dead runtime caller exists.

---

## The resolved mechanism and boundary

The advisor's endorsed policy — **"activity age must not erase a turn whose adapter has
current authoritative liveness; each adapter owns how that liveness is established"** — is
expressible **entirely from the fact already in the snapshot**, harness-neutrally, with no
source-name branch and no new `session_state` surface:

- **Rule:** in `shell/reclassify.rs`'s W arm, a session is not age-demoted while its attention
  is `Running` **and** `liveness.category(now) == Category::Running`. The `Running` verdict is
  the adapter's own assertion of current liveness: for OpenCode it is the trusted-transport
  untimed basis (`snapshot.rs:311-312`), which is exactly "an open turn backed by a trusted
  transport".
- **Why this is not a fabrication.** The exemption is a render/projection-time judgment: no
  publication, no freshness write, `activity_revision` untouched. The displayed age for a
  silent running turn continues to advance truthfully from real activity — that is intended
  and is T18's rule; visibility simply no longer depends on it.
- **Why it is equivalent to what the removed lane achieved, for OpenCode.** The 30-second
  republish was, for an untimed open turn, doing nothing but keeping `last_updated` fresh
  enough to survive the W arm. Exempting that same session in the W arm reproduces the
  visibility exactly, without touching freshness.
- **Why Claude is provably unchanged before T17.** A lease-governed turn is demoted by the
  **lease pass** at 10 minutes (`MAX_LIFETIME_MILLIS`, `machine.rs:322`) → `Stale`/`Idle`, as
  today; and because 10 min < `W` = 15 min, no lease-governed turn can still be within its
  lease while exceeding `W`. So the new W-arm exemption is unreachable for a Claude session:
  only `Running`-per-`category` sessions are exempted, and a lease-governed session reading
  `Running` is by construction younger than the lease, hence younger than `W`. Claude's
  lease expiry remains authoritative until T17 replaces it.
- **The spec amendment is part of the task** — R3.4's "no attention state overrides it" is
  replaced by the harness-neutral rule above (an adapter-asserted current liveness is a fact
  the window defers to; nothing else is).

**Boundaries** — owns:

- `crates/dashboard/src/shell/reclassify.rs` — the W arm's exemption rule, and the module
  `CONTRACT` block. Nothing else in the file.
- `crates/dashboard/src/opencode/mod.rs` — remove the heartbeat lane: the spawn at `:460`,
  the `run_heartbeat_loop` body at `:1340`, its interval/shutdown wiring, and the module doc's
  heartbeat entry at `:426-430`. The divergence checker, permission backstop, SSE listener,
  retry lane and resync are **not** in scope (T14 owns the checker's deletion).
- `crates/dashboard/src/opencode/mapper.rs` — remove the `heartbeat_tick` handoff (`:1126`)
  and anything that exists only to serve it; `CONTRACT` block and `DESIGN.md` in the same
  change. `publish_output`, the observation helpers and `map_sweep`'s fence logic are not in
  scope.
- `crates/dashboard/src/opencode/mapper_tests.rs`, `mod_tests.rs` — replace the heartbeat
  tests and the module doc's claims with behaviour tests for this contract. **No test may be
  left pinning the removed timer.**
- Specs, in the same change (invoke `writing-specs` before editing any spec, per
  `docs/specs/CLAUDE.md`): `docs/specs/dashboard/overview.md` R3.4 (required, see above) and
  whichever of R3 (`:108-170`), `visuals.md` R6.9 or `client.md` R1.7 the change makes
  inaccurate. No new R-number, no new threshold.
- `crates/dashboard/src/session_state/` and `snapshot.rs` — **read-only**: the inventory shows
  the fact needed already exists and `LivenessBasis::category` already answers correctly for
  an untimed basis. If you conclude a `session_state`/`snapshot.rs` surface must change, that
  is an **escalation**, not a wider boundary (the advisor's words: inability to express the
  fact is a contract amendment, not implementer improvisation).

**must not touch** — the Claude adapter, its lease, its heartbeat lane, `MAX_LIFETIME_MILLIS`
or T16's identity/probe lane (T17's scope); the divergence checker's logic and the sweep's
fence/baseline machinery (T14's); the permission-lane loop; `is_running`; admission policy;
`inventory.counts`, the JSON classification mapping or the JSON visibility rule
(`visible = state != Idle`); `W`'s value; the mosaic's weights; the shared heartbeat
scheduler, its APIs and its tests (T17 deletes them once this task removes the last OpenCode
caller).

Required behavior:

1. **No OpenCode synthetic publication.** No 30-second interval, no heartbeat handoff, no
   `heartbeat_republish` line on the OpenCode path; nothing republishes a cached projection on
   the OpenCode adapter's behalf. The Claude lane keeps working unchanged.
2. **A genuinely running session stays visible across silence.** A session whose attention is
   `Running` with an adapter-asserted current liveness remains `Running` and visible after more
   than `W` with no event of any kind — with `last_updated` **unchanged** and no publication
   emitted for it. Displayed age continues to advance truthfully; visibility does not depend
   on it.
3. **No fabricated freshness or activity.** Freshness remains the source-authoritative
   activity time (`overview.md` R3, `client.md` R1.4 — T18's rule); receipt time never becomes
   activity; `activity_revision` is never advanced by keeping a session visible.
4. **Historical and closed sessions still demote.** A session not `Running`-with-current-
   liveness whose source activity is older than `W` becomes `Idle`/not visible exactly as
   today — on the TUI and on `--json`, which share this classifier.
5. **Silence is not liveness, and transport health is not a per-session fact.** The process-
   global SSE health facet must not be consulted as per-session liveness. A done disconnect is
   **not** proof the turn died; the sustaining fact is the open observation plus the transport/
   reconnect contract, and the per-session outcome must follow the resync. Pin all three
   outcomes: **healthy transport + authoritative open turn ⇒ stays visible** (behavior 2);
   **detected disconnect ⇒ the existing serialized authoritative resync runs** (T11/T13b's
   path — not a new mechanism, and no new listener); **resync says closed ⇒ close/demote**;
   **resync cannot observe ⇒ the established per-session `Unknown`/unavailable outcome**
   (T13c), **never `Gone` and never a fabricated close**; **resync says open ⇒ remains
   visible**. Where a path has no such fact, that is the escalation.
6. **The Claude lane and its lease are untouched.** State in the gate report what the new W-arm
   rule changes for a Claude session — expected: nothing, by the lease(10 min) < `W`(15 min)
   argument in the resolved mechanism — and prove it with a test that a lease-expired Claude
   turn still demotes exactly as before.
7. **The inventory T17 depends on.** The gate report states, as an explicit current-caller
   inventory, that after this change **no OpenCode runtime caller** of
   `PublicationShell::heartbeat_tick`/the scheduler/its corrective publication remains, and
   lists every remaining caller (expected: the Claude lane only).
8. **Tests replaced, not dropped**, including the doc-level claims about the removed lane.
9. `make build && make test && make clippy && make fmt` all clean.

**Conventions** — repo `CLAUDE.md`: logs to stderr; the adapter owns harness interpretation;
`CONTRACT` blocks stay in sync with their `DESIGN.md`; spec R-numbers are stable — cite, never
renumber; no new deps without justification.

**Skills to read and apply** — `code-quality`, `software-design`, `writing-unit-tests`, and
`writing-specs` before any spec edit.

**Acceptance — done when**:

1. **The lane is gone.** Ownership removal is proven by the explicit current-caller inventory
   (behavior 7): after this change no OpenCode runtime caller of the heartbeat scheduler or its
   corrective publication exists. No-synthetic-publication is proven by a **deterministic
   behaviour test** — a fake/virtual clock or an equivalent explicit-time driver, not a
   wall-clock wait — showing that an eligible OpenCode session produces no publication of any
   kind across at least two former heartbeat intervals. Do not pin source text or grep output
   as the proof.
2. **No false negative, both surfaces.** With an authoritative open turn and simulated elapsed
   time beyond `W`, the session is still `Running` and visible in the TUI model's rendered set
   and in `--json`'s projection, with `last_updated` and `activity_revision` unchanged from the
   moment the turn opened.
3. **No false positive, both surfaces.** A session with no current-liveness `Running`
   attention whose source activity is older than `W` is `Idle`/not visible on both
   projections, with counts consistent under their distinct populations (no
   `inventory.counts == layout.counts` assertion).
4. **The three resync outcomes are pinned.** One test each: closed ⇒ demote, unobservable ⇒
   the established `Unknown`/unavailable outcome and no `Gone`, open ⇒ remains visible; and
   the report names the precise fact each depends on.
5. **Claude unchanged, proven.** A lease-expired Claude turn still demotes as before, and the
   gate report states the consequence of the shared rule for Claude with that test as evidence.
6. **T17's prerequisite holds.** The current-caller inventory of behavior 7 is in the report
   and shows no OpenCode caller remaining.
7. **Spec/CONTRACT sync** in the same change (R3.4 amended), and the `--json` R47 agreement
   test still passes under the new rule.
8. `make build && make test && make clippy && make fmt` all clean.

**Rollback trigger (binding)** — a single instance of a genuinely running OpenCode session
being hidden or demoted by the new rule reverts this commit; one instance, not a pattern. The
inverse — a closed or historical session still rendering as current after the change, or a
fabricated close/`Gone` on a path where the truth is unknown — blocks the commit.

**Gate** — report-only (refine-loop) — the change alters the one window classifier both
projections share, removes a live publication lane, and amends the spec that states the
classifier's authority; independent review is mandatory.

**Dependencies** — after T18 (gated, `4976731`). **Before T14 and before T17**: T14's window
evidence should be gathered on a build with no synthetic heartbeats (corrected rationale: the
republish writes no canonical state, so it does not logically invalidate already-valid
divergence evidence — post-T19 is simply the clean final configuration), and T17 may only
delete the shared scheduler once this task has removed its last OpenCode caller. **Serializes
with T14 and T17** on the OpenCode runtime and the shared `session_state` machinery — never
concurrent. It does **not** need Ajeesh's observation window: its falsification is a false
negative in the render/model path, deterministically testable on both projections, not a
reconciliation divergence that only live evidence can exclude. It gates Milestone 4a's close.
