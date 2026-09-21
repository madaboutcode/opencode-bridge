# T18 — Source-time truthfulness for REST observations (Milestone 4a, blocking)

**Contract version** — 3 (sealed). **v2→v3, premise correction (conductor's error,
reviewer's evidence, advisor's revised ruling):** v2 owned a second scope item —
"the existing active window must also govern JSON classification, visibility and
counts" — on the strength of the conductor's reading of a live count difference
(`inventory.counts` 484 `needs_you` vs `layout.counts` 129). That reading is
withdrawn. The JSON path **already** runs the one window classifier
(`json_stream/comparable.rs:127` `reclassify(sessions, now, window)`, inventory
built from `reclassified` at `:129-132`, `from_observation(.., &snapshot.attention)`
at `:196`, `visible = state != Idle` at `:212`, the same `window` passed at
`sink.rs:225`); it showed 500 visible / 0 idle only because defect (a) had already
stamped every `last_updated` to the receipt instant, leaving nothing to demote. The
count difference is **scope, not contradiction**: `inventory.counts` folds every
discovered record including subagent children (`dto.rs::fold_counts`) while
`layout.counts` counts the top-level rendered tile population
(`compute_header_counts(&projects)`, `mosaic/mod.rs:273-300`, which never touches
`.subs`) — 500 − 129 = 371 subagent children. The advisor withdrew its coupled-
failure premise: **there is one implementation defect**, the sibling metadata event
advancing freshness from receipt time. (b) is discharged by (a) plus the R47
agreement test plus spec explicitness; no `json_stream` behaviour change, no change
to `inventory.counts` or JSON classification, and no second expiry mechanism. v2's
Review Frame is replaced and the acceptance language that required JSON count
changes is removed. Full record: `escalation-T18-premise-correction.md`, run-log
row 409.

**Review Frame (advisor, v3 — supersedes the v2 frame)** — "Context: T18 fixes one
root defect: sibling resync metadata replaces truthful source activity with receipt
time, making historical sessions current across otherwise-correct windowed TUI and
JSON projections. Expectations: advance canonical freshness only from explicit
source activity evidence across every producer; preserve receipt time solely for
ordering; prove both projections consume truthful age under their distinct
populations; retain old records as Idle and not visible without filtering
admission; protect recent waits. Depth: full—shared event semantics, cross-harness
producers, sibling ordering, count-scope specs, end-to-end projections, and live
cold-start proof are load-bearing."

**Delivery profile** — `tasks/2026-09-19-invariant-rebuild-completion/delivery-profile.md`
version 1 (with its approved amendment) · task override: none. Release bar item
**"No false state"** names this defect class directly; the finding below is a live
instance of it, not a hypothetical.

**Why this task exists** — Ajeesh reported agentgrid showing old opencode sessions
at startup. Reproduced live by the conductor against his own server
(`agentgrid --json`, branch `feat/invariant-rebuild-completion` at `d7a77f5`),
recorded with its cause-pinning addendum in `escalation-T18-falsified-recency.md`:

- the cold-start resync admits the **unfiltered** session list — **500** sessions
  (the server's own cap) across 29 projects; by real creation time **349 are older
  than 7 days**, 138 are 1–7 days, 13 are 1h–1d, **none under an hour** (oldest
  ≈ 17.9 days);
- **all 500** report `last_activity_age_secs: 1` — active a second ago;
- **484** classify `needs_you` (`needs_kind: nudge`) with `visible: true`; the same
  snapshot's `layout.counts` shows **129** rows (120 `needs_you`, 9 `running`) —
  both figures truthful once the ages are, differing only by population.

The spec already states the rule the code breaks. `overview.md` **R3**: a session
counts as active "from its latest evidenced freshness: **source-authoritative
activity time for a state observation**, local receipt time for a real harness
event, or firing time for an eligible synthetic heartbeat. **Merely listing,
reconciling, or enqueueing an old session is not activity and does not refresh
it.**" `client.md` **R1.4**: "For a real event, freshness is its local receipt
time. For an external state observation, freshness is the **source-authoritative
update time** represented by that observation; OpenCode REST uses
`SessionInfo.time.updated`."

The single defect, pinned at source level:

- `session_state/events.rs:288-297` — `CanonicalEvent::freshness_at()` returns
  `source_updated_at` for `SessionObserved` and `self.observed_at` for every other
  kind.
- Each opencode REST observation emits **two** events — the observation from
  `observation_kind` (which does set a truthful `source_updated_at =
  info.time.updated`, `mapper.rs:2237`) and a `SessionMetadataUpdated` from
  `metadata_kind` (`mapper.rs:2249+`), **which carries no source timestamp at
  all**.
- The metadata event therefore falls back to `observed_at` — the receipt instant
  (`opencode/mod.rs:1068`, `:1324`, `:921` = `Timestamp::now()`) — and
  `machine.rs:816-820` advances `freshness_at` to it, overwriting the truthful
  value its own sibling set microseconds earlier.
- That value becomes `SessionSnapshot::last_updated` (`publication.rs:520-524` →
  `adapter_identity.rs:56`), i.e. the JSON `last_activity_at`, and
  `shell/reclassify.rs:125-156` demotes on `now - s.last_updated > window` (`W` =
  15 min, `shell/window.rs:8`) — so with a truthful `last_updated` those sessions
  demote to `Idle` and stop rendering. The falsified value is the only reason they
  render.

All three REST sites are affected, not just the resync: Detail
(`mapper.rs:1798-1799`), Sweep (`mapper.rs:1911-1912`), `resync_session`
(`mapper.rs:2012-2013`).

Pre-existing vs. this run: the enumerated set, the `ClosedNow`/verdict mapping and
the freshness fallback all predate the run (the sweep published through the same
machine). The run changed the **timing** — the old sweep's first pass only
*requested admission* and deferred a new route's observation to its next pass
(`mapper.rs:1863-1876` requires the route to exist without a baseline, so a
first-pass route produced `AdmissionRequired` only), so nothing wrong was published
until ~60s in; T13's serialized initial resync publishes immediately. The run moved
the wrong state from "a minute in" to "t≈1s" and did not create it.

Advisor verdict: **CORRECT NOW** — a retained-path blocker for Milestone 4a, not a
deferral.

**Context** — goal: a REST observation's freshness is the harness's own activity
time, never the dashboard's receipt time presented as activity · who uses it:
Ajeesh's TUI and any `--json` consumer, and the reviewers of T14 and Milestone 4a ·
scale: the opencode adapter's three observation emission sites, the harness-neutral
canonical event shape and every producer of it, and the specs that state these
rules · criticality: non-deferrable — the live instance of the release bar's "No
false state", on the very path T14 keeps and Milestone 4a would otherwise close
over.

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
- `crates/dashboard/src/claude/transcript_state.rs` — **comment-only** accuracy fix
  where an existing comment describes the behaviour being changed (the stale
  "freshness_at advances observed_at" note at `:208`-ish). No behaviour change;
  list it explicitly in the gate report as documentation-only.
- `crates/dashboard/src/json_stream/*` — **the R47 agreement test only, no
  behaviour change.** The test must give a session a truthful old `last_updated`
  and assert it becomes `Idle`/`visible: false` in the inventory projection, that
  the layout projection agrees, and that the counts remain consistent under their
  distinct populations. Do not change `inventory.counts`, classification, or the
  visibility rule.
- Tests in the touched modules, including `opencode/mapper_tests.rs`,
  `opencode/mod_tests.rs`, `session_state/machine_tests.rs`/`events_tests.rs`
  where they pin the derivation, `claude/mapper_tests.rs`, and the `json_stream`
  R47 test.
- Specs, amended in the same change (per the delivery profile's spec-sync rule),
  documenting **existing** behaviour rather than changing semantics:
  `docs/specs/dashboard/client.md` R1.4 (source-time clarification for multi-event
  observations); `docs/specs/dashboard/overview.md` R3/R3.4 (an expired verdict must
  not be reported as current, on any surface); and the JSON requirements
  `tasks/2026-09-18-agentgrid-json-state-stream.requirements.md` — clarify R28/R29
  on **both** dimensions: (i) inventory and layout classification/counts are
  computed after the same active-window reclassification, and (ii) their
  populations differ — inventory counts all discovered records including nested
  subagent children, while layout counts the top-level rendered tile population;
  "same aggregate semantics as the TUI" means the same state and window
  definitions, not identical totals — cross-referencing R47.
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
5. **Truthful age reaches every surface through the existing window.** A historical
   finished session admitted at cold start reports `last_activity_at` equal to the
   server's own `time.updated`, demotes through the **existing** `W` to `Idle`, and
   therefore neither renders as current nor is reported as a current `needs_you`.
   Both projections already run that classifier (`shell/reclassify.rs` via the TUI,
   `json_stream/comparable.rs:127` via `--json`) — this task proves it, it does not
   add to it.
6. **No second expiry mechanism, no admission filter.** Do not add a window
   application, verdict-age rule, threshold or classifier to the JSON path or
   anywhere else, and do not filter admission by age: enumeration stays unfiltered
   (disconnect-window closure depends on admitting every listed session) and old
   records stay admitted, truthfully labelled `Idle`/not visible, never filtered
   away to hide a falsified state.
7. **Recent activity is unaffected.** A session with real recent activity — a turn
   that closed a minute ago, a waiting permission gate, a running turn — surfaces
   exactly as it does today, on both surfaces. The fix must not weaken the
   attention signal in the false-negative direction.
8. **The shared machine stays harness-neutral.** It consumes canonical evidence
   time under its existing monotonic rule (`machine.rs:816-820`); it does not learn
   opencode timestamp policy, does not change freshness semantics for Claude, and
   its lease/eligibility judgments keep reading `observed_at`. Any canonical shape
   change migrates **every** caller and adds no second freshness rule.
9. **Child sessions rendered as top-level rows** (the finding's sample entry
   carried a `parent_id`) are observed and recorded, **not** fixed here — the
   advisor scoped them out; the count-scope clarification above documents the
   distinction they create.
10. **Spec sync in the same change**, as listed in Boundaries. No new R-number, no
    new threshold.

**must not touch** — `json_stream` behaviour (`inventory.counts`, classification,
the visibility rule) beyond the R47 test; the window's demotion *rule* itself and
`W`'s value (`shell/window.rs`), the mosaic's weights; `session_state/machine.rs`'s
reducers, freshness-advance rule, lease or eligibility logic (consuming the
explicit value it is given is in scope; changing how it is consumed is not); the
Claude lease, `MAX_LIFETIME_MILLIS` and the heartbeat scheduler (T17's scope) and
T16's identity capture/probe lane; the sweep's fence/baseline/tombstone machinery
(T14 deletes it — do not disturb it here); admission policy, `is_running`, the
permission backstop; the unknown/unavailable display semantics themselves.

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
4. **Both directions, both projections.** The **R47 agreement test**: a session with
   a truthful old `last_updated` is `Idle` and `visible: false` in the inventory
   projection and absent from the layout's tiled set, with counts consistent under
   their distinct populations; and a session with recent activity (closed a minute
   ago / waiting gate / running) still surfaces on both. No assertion may require
   `inventory.counts` to equal `layout.counts`.
5. **Nothing else moved.** `inventory.counts`, JSON classification, the visibility
   rule, the single window classifier and the state machine's own semantics are
   unchanged; a test or the report shows the JSON path still calls the one
   `reclassify`.
6. **Live cold-start proof** (`evidence/T18-cold-start-proof.md`), run against
   Ajeesh's own server with the same shape as the finding: number admitted, age
   distribution, `last_activity_age_secs` for historical sessions, `needs_you`
   counts, rendered counts — before and after, on the same server. Assert **per
   record**, not per total: `last_activity_at` matches the server's own source
   activity time within the defined precision; every historical record older than
   `W` is `Idle`, `visible: false`, and does not appear as a current `NeedsYou`
   tile; any genuinely recent waiting record remains `NeedsYou`. Count differences
   caused solely by nested-versus-top-level population are expected and must not be
   asserted away. If the server happens to have no recent record during the run,
   the R47 test supplies that positive control and the report says so. REST reads
   only; the dashboard must not write to the server, and **no live Claude process is
   started, signalled or killed**. `DASHBOARD_DISABLE_QUOTA=all` is required for a
   non-tty `--json` run (see the run's `deferred.md`); a short `| tail`-style
   capture is sufficient — receipt-window length is irrelevant to this proof.
7. **No regression on the reactive path or the Claude side**: reconnect resync,
   cold-start resync, selective failure isolation, the unknown display and the
   permission backstop tests pass unchanged; Claude's metadata tests pass with the
   migrated producer and no Claude freshness behavior changes except where it
   becomes truthful.
8. **Machine untouched by policy**: no OpenCode timestamp rule inside
   `session_state/machine.rs`; lease/eligibility judgments still read `observed_at`
   (a test pinning this is welcome).
9. Specs amended in the same change (R1.4, R3/R3.4, JSON R28/R29/R47), no new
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
both projections, counts and specs; independent review is mandatory.

**Dependencies** — after T13 (`8408434`) and T13c (`04b0e6e`). **T18 gates before
T14 and before Milestone 4a closes**: T14 removes evidence machinery while
retaining this path, and landing the deletion first would make a safety-net-removal
milestone knowingly carry a "No false state" violation. No parallel mutation of the
same opencode surface — T14 must not run concurrently — and, because this task also
migrates Claude's metadata producer, it must not run concurrently with T17.
Ajeesh's existing observation window is **preserved** for T14's liveness permission
and is not repeated for it (checker divergences are unaffected by display state);
T14 additionally requires this task's live cold-start proof.

---

## Addendum — resume/inheritance dispatch (2026-09-21, conductor, advisor-approved)

**Status.** Contract v3 above is **normative and unchanged**: no requirement,
boundary, acceptance criterion, gate mode or behavior changes. This addendum adds
only the resumed dispatch's provenance rules and gate-evidence requirements, and
replaces the Review Frame for this dispatch.

**Inherited state.** T18 was cancelled mid-flight on 2026-09-19 at Ajeesh's
instruction, ungated and uncommitted. Its work-in-progress sits in the working tree
and is snapshotted at `evidence/T18-wip-unreviewed.diff` — **12 files, 526 lines,
`Makefile` deliberately excluded**. That snapshot has **zero gate credit, zero
evidence credit and zero review credit**: there is no `gates/T18-report.md` and no
`evidence/T18-cold-start-proof.md`, and the cancelled loop's own review activity
does not count for anything. It is an untrusted implementation proposal.

Two named provenance risks in it: (a) `json_stream/change_detect.rs` carries ~46
added lines although v3 gives `json_stream/*` ownership of the **R47 agreement test
only**, with no behaviour change; (b) `claude/mapper_tests.rs` is unmodified, so the
Claude metadata-producer migration may carry no producer-level test.

Still binding from the cancelled dispatch (run-log row 411): both
`SessionObservationUnavailable` sub-cases must be implemented and pinned — `info`
present with the message fetch failed ⇒ the Unavailable event carries that
response's own `info.time.updated`; `info` itself unavailable ⇒ tracked route does
not advance freshness, untracked route is not admitted. Do not infer that the
snapshot already covers either case.

**Advisor verdict (sol, 2026-09-21).** APPROVED TO INHERIT AND FINISH, WITH A RESET
GATE — inheritance is conditional line by line; a hunk whose provenance cannot be
established against v3 is discarded or rewritten. If provenance is too entangled to
account for reliably, discard the affected file or the whole snapshot and
reconstruct from this sealed contract; "inherit" is never a sunk-cost commitment.

**Inheritance conditions.** (1) Begin from this contract, never from the WIP's
apparent intent; for every inherited logical hunk name the v3 requirement or
necessary mechanical migration it satisfies, confirm it stays inside the
owns/`must not touch` boundary, and reason through its behavior independently —
compiling, or already being there, is not justification. (2) A **fresh** refine-loop
from **pass 1**; the fresh reviewer reviews the **complete final candidate** against
v3, not the delta added after resumption. (3) Drop any hunk without a v3
requirement, permitted documentation update, or necessary caller migration; where
the inherited design conflicts with v3, replace it rather than patch around it.
(4) `json_stream/change_detect.rs` must be dispositioned explicitly before
retention: it may stay only as test-only work implementing the R47 proof, with no
production behavior change, no second classifier, no count-semantic change and no
visibility-rule change. (5) The Claude producer migration is incomplete until a
**direct Claude mapper-level test** pins that transcript-derived metadata with no
evidenced activity time does not substitute receipt time while still delivering its
metadata facts — a shared-event or machine test does not discharge this. (6) All
three OpenCode REST emission sites and every canonical producer are re-audited as a
set, with `observed_at` preserved as transport/ordering fact. (7) The unchanged v3
acceptance suite applies in full, including the live read-only cold-start proof; no
live Claude process is started, signalled or killed.

**Additional gate-report evidence required** (beyond `templates/report.md` and v3's
list): an **`Inherited WIP audit`** section naming `evidence/T18-wip-unreviewed.diff`
and its zero-credit status, with a file-by-file and logical-hunk ledger — kept /
rewritten / dropped, the exact v3 requirement or mechanical migration justifying
each kept or reworked hunk, and the test or proof covering it ("reviewed the prior
work" is insufficient; this replaces the `source`-pointer line, under the repo rule
that ledger lines and rows need not cite their source in-run); a
before-WIP→final disposition summary accounting for all 12 snapshot files, including
files restored or removed; the ~46-line `change_detect.rs` disposition; the Claude
producer entry with its mapper-level test; the v3 provenance matrix over every
canonical kind at every affected emission site (both unavailable sub-cases and the
Claude no-activity-evidence case included); a reviewer statement that this was a
fresh full pass over the complete final diff against v3 relying on no cancelled-loop
reasoning or partial findings; and the normal v3 evidence (targeted tests, unchanged
reactive-path/Claude regressions, full `make` checks, spec/`CONTRACT` disposition,
`evidence/T18-cold-start-proof.md` with per-record source-time comparison and the
recent-attention positive control or its stated fixture substitute).

**Review Frame (replaces the v3 frame for this dispatch; product/correctness frame
otherwise identical)** — "Context: T18 fixes one root defect: sibling resync
metadata replaces truthful source activity with receipt time, making historical
sessions current across otherwise-correct windowed TUI and JSON projections. The
resumed implementation inherits an ungated, unproved 12-file WIP snapshot; that
snapshot is an untrusted proposal, not evidence or prior review. Expectations:
advance canonical freshness only from explicit source activity evidence across every
producer; preserve receipt time solely for ordering; prove both projections consume
truthful age under their distinct populations; retain old records as Idle and not
visible without filtering admission; protect recent waits. Audit every inherited
logical hunk against contract v3 before retaining it, account for every snapshotted
file, remove anything without a v3 requirement or necessary migration, prove
`json_stream` remains behaviorally unchanged beyond the R47 test, directly test the
Claude metadata producer, and cover both unavailable-observation subcases. Review
begins at pass 1 over the complete final diff; no cancelled-loop reasoning, review,
or evidence is credited. Depth: full—shared event semantics, cross-harness
producers, sibling ordering, unavailable paths, count-scope specs, end-to-end
projections, live cold-start proof, and inherited-code provenance are load-bearing."

**Inputs and their standing.** This contract is normative.
`escalation-T18-falsified-recency.md`, `escalation-T18-premise-correction.md`, the
PLAN run log (through row 412) and
`tasks/2026-09-19-invariant-rebuild-completion.handoff.md` are rationale/provenance
inputs only — they carry the premise correction and the unavailable-path history, and
they may not override the sealed contract.
