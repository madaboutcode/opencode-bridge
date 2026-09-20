# T18 — Source-time truthfulness and cross-surface verdict expiry (Milestone 4a, blocking)

**Contract version** — 2 (sealed). v1→v2 after the advisor revised its own
ruling: v1 scoped the fix to the canonical freshness contract (a) and explicitly
allowed `inventory.counts`/`classification.state` to keep reporting the machine's
pre-demotion `needs_you` for long-finished sessions as "truthful, invisible data".
The live evidence contradicts that allowance — the JSON surface reports **484
`needs_you`** while the TUI renders **120** — so v2 owns the pair: (a) canonical
source-time truthfulness **and** (b) expiry of an attention verdict on every
surface that reports classification, visibility or counts. The advisor's revised
frame replaces v1's.

**Review Frame (advisor, v2 — supersedes the v1 frame)** — "Context: T18 repairs
coupled truth failures: resync metadata overwrites source age with receipt time,
while expired closed-turn verdicts remain NeedsYou in JSON after the TUI window
hides them. Expectations: advance canonical freshness only from explicit source
activity evidence across every producer; preserve receipt time solely for
ordering; apply the existing active window consistently to TUI and JSON
classification and counts; retain old records without current attention; prove
recent waiting sessions remain visible. Depth: full—shared event semantics,
cross-harness producers, sibling ordering, projections, counts, and live cold
start are load-bearing."

**Delivery profile** — `tasks/2026-09-19-invariant-rebuild-completion/delivery-profile.md`
version 1 (with its approved amendment) · task override: none. Release bar item
**"No false state"** names this defect class directly; the finding below is a live
instance of it, not a hypothetical.

**Why this task exists** — Ajeesh reported agentgrid showing old opencode
sessions at startup. Reproduced live by the conductor against his own server
(`agentgrid --json`, branch `feat/invariant-rebuild-completion` at `d7a77f5`),
recorded with its cause-pinning addendum in `escalation-T18-falsified-recency.md`:

- the cold-start resync admits the **unfiltered** session list — **500** sessions
  (the server's own cap) across 29 projects; by real creation time **349 are older
  than 7 days**, 138 are 1–7 days, 13 are 1h–1d, **none under an hour** (oldest
  ≈ 17.9 days);
- **all 500** report `last_activity_age_secs: 1` — active a second ago;
- **484** classify `needs_you` (`needs_kind: nudge`) with `visible: true`, while
  the same snapshot's `layout.counts` shows **129** rows (120 `needs_you`, 9
  `running`).

Two coupled causes, pinned at source level:

**(a) Receipt time overwrites source time.** `session_state/events.rs:288-297` —
`CanonicalEvent::freshness_at()` returns `source_updated_at` for
`SessionObserved` and `self.observed_at` for every other kind. Each opencode REST
observation emits **two** events: the observation from `observation_kind` (which
does set a truthful `source_updated_at = info.time.updated`, `mapper.rs:2237`) and
a `SessionMetadataUpdated` from `metadata_kind` (`mapper.rs:2249+`), which carries
**no source timestamp at all**. The metadata event therefore falls back to
`observed_at` — the receipt instant (`opencode/mod.rs:1068`, `:1324`, `:921` =
`Timestamp::now()`) — and `machine.rs:816-820` advances `freshness_at` to it,
overwriting the truthful value its own sibling set microseconds earlier. That value
becomes `SessionSnapshot::last_updated` (`publication.rs:520-524` →
`adapter_identity.rs:56`), i.e. the JSON `last_activity_at`, and
`shell/reclassify.rs:125-156` demotes on `now - s.last_updated > window` (`W` =
15 min, `shell/window.rs:8`) — so with a truthful `last_updated` those sessions
demote to `Idle` and are hidden. The falsified value is the only reason they
render.

All three REST sites are affected, not just the resync: Detail
(`mapper.rs:1798-1799`), Sweep (`mapper.rs:1911-1912`), `resync_session`
(`mapper.rs:2012-2013`).

**(b) The JSON surface never applies `W`.** `classification` is projected from the
machine's pre-demotion state (`json_stream/comparable.rs:202-206`;
`visible = state != Idle`, `comparable.rs:212`), so an expired closed-turn verdict
stays `needs_you` + `visible: true` in `inventory` and in `inventory.counts`,
while the same snapshot's `layout` (window-applied) shows the truth. That
contradicts the JSON requirements the same run wrote: **R22** ("classification
exposes the result used by the TUI, including visibility"), **R41** ("reuse the
existing active-window classification … rather than implementing a second
classifier"), **R46** ("which ones the default 15-minute TUI would show") and
**R47** ("the historical-session regression can be tested by comparing the
inventory session age/classification with its layout visibility"), and
`overview.md` **R3.4** ("`W` is the sole screen-presence authority, and no
attention state overrides it … regardless of what its latest badge says").

Pre-existing vs. this run: the enumerated set, the `ClosedNow`/verdict mapping and
the freshness fallback predate the run (the sweep published through the same
machine). The run changed the **timing** — the old sweep's first pass only
*requested admission* and deferred a new route's observation to its next pass
(`mapper.rs:1863-1876` requires the route to exist without a baseline, so a
first-pass route produced `AdmissionRequired` only), so nothing wrong was published
until ~60s in; T13's serialized initial resync publishes immediately. The run moved
the wrong state from "a minute in" to "t≈1s" and did not create it.

Advisor verdict: **CORRECT NOW** — a retained-path blocker for Milestone 4a, not a
deferral.

**Context** — goal: freshness on every surface comes only from explicit
harness/source evidence, and an attention verdict older than the existing active
window is not reported as current on any surface · who uses it: Ajeesh's TUI and
any `--json` consumer, and the reviewers of T14 and Milestone 4a · scale: the
opencode adapter's three observation emission sites, the harness-neutral canonical
event shape and every producer of it, the JSON classification/counts projection,
and the specs that state these rules · criticality: non-deferrable — the live
instance of the release bar's "No false state", on the very path T14 keeps and
Milestone 4a would otherwise close over.

**Boundaries** — owns:

- `crates/dashboard/src/opencode/mapper.rs` — the three REST-observation emission
  sites (`map_rest_observation`'s Detail arm events at 1798-1799, the Sweep arm at
  1911-1912, `resync_session` at 2012-2013) and the helpers that build them
  (`observation_kind` 2174, `metadata_kind` 2249), plus any source-time helper the
  fix introduces. `map_sweep`'s fence/baseline/admission logic is **not** in scope
  beyond the observation it emits.
- `crates/dashboard/src/session_state/events.rs` — the **minimal** shape change
  needed to carry explicit source-activity evidence on observation-derived events
  and to derive `freshness_at()` from it. `observed_at` keeps its meaning; the
  machine consumes only the explicit canonical freshness and gains **no**
  harness-specific branch.
- `crates/dashboard/src/claude/mapper.rs` (and its tests) — migrate the metadata
  companion producer to the changed shape. Claude inherits no OpenCode timestamp
  policy: its companions are transcript-derived observations, transcript re-read
  receipt is **not** automatically activity, and where the transcript evidences no
  time the event must carry explicit no-activity-evidence rather than `now` (state
  what it does, in code and in the report).
- `crates/dashboard/src/json_stream/*` (`comparable.rs`, `dto.rs`) — classification,
  visibility and counts computed through the **same** window rule the TUI applies,
  reusing the one existing classifier (`shell/reclassify.rs`) rather than a second
  implementation (JSON requirements R41). The JSON stream must produce class
  `Idle` — or the surface's own not-visible representation — for a session the
  window demotes, in `classification` and in `inventory.counts`, consistent with
  `layout`.
- `crates/dashboard/src/shell/reclassify.rs` — **visibility/placement only**, if
  reuse from the JSON path requires it (the earlier run's accepted precedent: a
  behaviour-preserving `fn` → `pub(crate) fn` widening). Its demotion rule, the
  lease-category mapping and its callers' behaviour must be byte-for-byte
  unchanged in meaning; exactly one window classifier may exist (R41).
- Tests in the touched modules, including `opencode/mapper_tests.rs`,
  `opencode/mod_tests.rs`, `session_state/machine_tests.rs`/`events_tests.rs`
  where they pin the derivation, `claude/mapper_tests.rs`, and the `json_stream`
  tests (including the R47 comparison of inventory age/classification against
  layout visibility).
- Specs, amended in the same change (per the delivery profile's spec-sync rule):
  `docs/specs/dashboard/client.md` R1.4 (source-time clarification for multi-event
  observations), `docs/specs/dashboard/overview.md` R3/R3.4 (the window's authority
  extended from screen presence to every surface that reports classification or
  counts), and the JSON requirements
  `tasks/2026-09-18-agentgrid-json-state-stream.requirements.md` (R22/R41/R46/R47
  made explicit that classification and counts are the post-window result).
  **Invoke the `writing-specs` skill before editing any spec** (`docs/specs/CLAUDE.md`).
  R-numbers are stable: cite, never renumber; no new R-number and no new threshold.
- Module `CONTRACT` blocks and any `DESIGN.md` in the touched modules.
- `evidence/T18-cold-start-proof.md` — the live proof record required below.

Required behavior:

1. **One REST observation, one activity time.** Every canonical event derived from
   a single REST observation carries that observation's harness-reported activity
   time as its freshness basis — for opencode, the session response's own
   `time.updated` (`client.md` R1.4, `overview.md` R3). The authoritative timestamp
   is identified and cited in code.
2. **Receipt time is transport fact, never activity.** `observed_at` keeps its
   existing meaning (the instant the dashboard observed the response, used by
   lease/eligibility judgments and ordering). A metadata event whose source
   evidences no activity time must **not** advance session freshness at all;
   it still delivers its metadata facts.
3. **Every site and every producer, consistently.** All three opencode REST sites
   are covered, not only the resync, and every producer of the canonical metadata
   kind provides a real source timestamp or an explicit no-activity-evidence value
   — no producer may fall through to receipt time. The gate report traces each.
4. **Never substitute `now`.** If a response carries no trustworthy activity time,
   the freshness basis must not be the receipt instant: a **tracked** route follows
   the established unavailable/unknown policy (T13c, `ObservationStatus::
   Unavailable`), and an **untracked** route is not admitted from age-unknown
   evidence (it may be admitted later, on an observation that carries a time). Each
   such edge path is stated in code and in the report — including the existing
   `time.idle`/`time.updated` fallback `observation_kind` already uses for
   `ClosedNow`'s `status_since`.
5. **Truthful age reaches every surface.** A historical finished session admitted at
   cold start reports `last_activity_at` equal to the server's own `time.updated`
   (`last_activity_age_secs` matching it), demotes through the **existing** `W` to
   `Idle`, and therefore neither renders as current nor is reported as a current
   `needs_you` anywhere.
6. **Expiry applies on every surface, by the one existing rule.** Once a closed
   turn's truthful activity age exceeds the existing `W`, no surface — TUI state,
   JSON `classification`, visibility, `inventory.counts` or `layout.counts` — may
   report it as current `NeedsYou`; the verdict may remain as historical detail, but
   the reported classification is the window's demotion. The rule is the **existing**
   active window applied at the shared classification/projection boundary, never a
   second OpenCode-specific timer inside `observation_kind` and never a new
   threshold. `W` remains the only age policy.
7. **No admission filter.** Enumeration stays unfiltered — disconnect-window
   closure depends on admitting every listed session — and old records stay
   admitted, truthfully labelled (e.g. `Idle`/not visible/not current), not filtered
   away to hide a falsified state.
8. **Recent activity is unaffected.** A session with real recent activity — a turn
   that closed a minute ago, a waiting permission gate, a running turn — surfaces
   exactly as it does today, on both surfaces. The fix must not weaken the
   attention signal in the false-negative direction.
9. **The shared machine stays harness-neutral.** It consumes canonical evidence
   time under its existing monotonic rule (`machine.rs:816-820`); it does not learn
   opencode timestamp policy, does not change freshness semantics for Claude, and
   its lease/eligibility judgments keep reading `observed_at`. Any canonical shape
   change migrates **every** caller and adds no second freshness rule.
10. **Child sessions rendered as top-level rows** (the finding's sample entry
    carried a `parent_id`) are observed and recorded, **not** fixed here — the
    advisor scoped them out.
11. **Spec sync in the same change**, as listed in Boundaries. No new R-number, no
    new threshold.

**must not touch** — the window's demotion *rule* itself and `W`'s value
(`shell/window.rs`), the mosaic's weights; `session_state/machine.rs`'s reducers,
freshness-advance rule, lease or eligibility logic (consuming the explicit value it
is given is in scope; changing how it is consumed is not); the Claude lease,
`MAX_LIFETIME_MILLIS` and the heartbeat scheduler (T17's scope) and T16's identity
capture/probe lane; the sweep's fence/baseline/tombstone machinery (T14 deletes it
— do not disturb it here); admission policy, `is_running`, the permission backstop;
the unknown/unavailable display semantics themselves.

**Conventions** — repo `CLAUDE.md`: logs to stderr, stdout is the protocol/display
channel; the adapter owns all harness-wire interpretation; spec R-numbers are
stable identifiers — cite, never renumber; `CONTRACT` blocks stay in sync with
their `DESIGN.md`; `make build && make test && make clippy && make fmt` clean.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`, and
`writing-specs` before any spec edit.

**Acceptance — done when**:

1. **Provenance per site and per producer.** The gate report traces all three REST
   emission sites and the Claude metadata producer to the source-evidence decision
   each now makes, and a test pins that the metadata event derived from one
   observation carries **the same source activity time as its sibling
   observation**, not the receipt instant.
2. **Receipt time cannot become activity.** A test proves a metadata event with no
   source activity evidence does not advance session freshness while still
   delivering its facts, and that `observed_at` semantics (ordering / lease
   eligibility) are unchanged.
3. **Edge paths pinned by test.** With a request-time clock clearly later than the
   session's own `time.updated`, the resulting freshness is the session's time, not
   the clock; where no trustworthy time exists, the tracked-route path yields the
   established unavailable/unknown outcome and an untracked route is not admitted —
   no path substitutes `now`.
4. **Both directions, both surfaces.** A finished session with an old `time.updated`
   admitted at cold start ends `Idle` through `W` and is neither rendered nor
   reported as current `needs_you` — asserted on the JSON `classification` **and**
   `inventory.counts`/`layout.counts` consistency (the R47 comparison), as well as
   on the render path; while a session with recent activity (closed a minute ago /
   waiting gate / running) still surfaces on both.
5. **One classifier.** The JSON path uses the same window classification the TUI
   uses; a test pins that the two surfaces agree for a set of sessions inside and
   outside `W` (no second classifier, no duplicated threshold).
6. **Live cold-start proof** (`evidence/T18-cold-start-proof.md`), run against
   Ajeesh's own server with the same shape as the finding: number admitted, age
   distribution, `last_activity_age_secs` for historical sessions, `needs_you`
   counts, rendered counts — before and after, on the same server. The checks that
   matter: historical sessions report their real age, are `Idle`/not visible in
   **both** layout and inventory classification/counts, and a genuinely recent
   waiting session remains `NeedsYou`. REST reads only; the dashboard must not write
   to the server, and **no live Claude process is started, signalled or killed**.
   `DASHBOARD_DISABLE_QUOTA=all` is required for a non-tty `--json` run (see the
   `deferred.md` entry); a short `| tail`-style capture is sufficient — receipt-window
   length is irrelevant to this proof.
7. **No regression on the reactive path or the Claude side**: reconnect resync,
   cold-start resync, selective failure isolation, the unknown display and the
   permission backstop tests pass unchanged; Claude's metadata tests pass with the
   migrated producer and no Claude freshness behavior changes except where it
   becomes truthful.
8. **Machine untouched by policy**: no OpenCode timestamp rule inside
   `session_state/machine.rs`; lease/eligibility judgments still read `observed_at`
   (a test pinning this is welcome).
9. Specs amended in the same change (R1.4, R3/R3.4, JSON R22/R41/R46/R47), no new
   R-number, no new threshold; `CONTRACT`/`DESIGN.md` blocks in sync.
10. `make build && make test && make clippy && make fmt` all clean.

**Rollback trigger (binding)** — a single instance of a session that is genuinely
active (a real event inside `W`, or a lease-eligible turn) being hidden, demoted or
dropped from counts by the new basis reverts this commit; one instance, not a
pattern. The inverse — a historical session still rendering as current, or still
reported as current `needs_you` on either surface, after the fix — blocks the
commit rather than reverting it.

**Gate** — report-only (refine-loop). Ruled by the advisor: the task crosses
canonical event semantics, every metadata producer, state freshness consumption,
the render/JSON projections, counts and specs; independent review is mandatory.

**Dependencies** — after T13 (`8408434`) and T13c (`04b0e6e`). **T18 gates before
T14 and before Milestone 4a closes**: T14 removes evidence machinery while
retaining this path, and landing the deletion first would make a safety-net-removal
milestone knowingly carry a "No false state" violation. No parallel mutation of the
same opencode surface — T14 must not run concurrently — and, because this task also
migrates Claude's metadata producer, it must not run concurrently with T17.
Ajeesh's existing observation window is **preserved** for T14's liveness permission
and is not repeated for it (checker divergences are unaffected by display state);
T14 additionally requires this task's live cold-start proof.
