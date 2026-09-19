# T13c — Unavailable observation is displayed as unknown, not guessed

**Contract version** — 2 (sealed). v1→v2: **conductor boundary re-cut, no change
of substance to the task or its Review Frame.** v1's owns list could not
implement its own entry semantics: `NotRequested` is produced both when a probe
succeeded and reported a still-running turn (genuine known-running) and when the
probe/fetch failed and the failure was dropped rather than recorded
(`run_reconcile_sweep`'s per-session loop, `mod.rs:319-340`; the detail path,
`mod.rs:967-980`). Verified at those lines during T13c's pre-coding review. The
owns list therefore gains the producers' observation-outcome **plumbing** —
language, not structure; the sweep's own logic and its deletion stay T13/T14's.
This matches the advisor's recorded intent that the failed-observation
truthfulness behavior is T13c's and must not be absorbed by a neighbouring
boundary. The advisor's Review Frame is unchanged and remains in force; this
re-cut is a conductor decomposition correction, recorded in `decisions.md`, and
is confirmed with the advisor at the next milestone review.

**Review Frame (advisor, v1)** — Context: T13c adds explicit per-session Unknown
for unavailable evidence, the approved resolution of the no-false-state versus
no-lost-attention conflict, across model, TUI, and JSON. Expectations: enter only
from genuine unavailable observation; preserve details without showing Running or
Idle; clear only on newer evidence that establishes truth; reject late failures;
keep global health, parent reclassification, and exact-duration semantics
distinct; sync specs and both falsification directions. Depth: full — new public
state crosses state machine, ordering, rendering, JSON, and reconnect/sweep entry
seams; verify end-to-end observable transitions, not variant plumbing.

**Why this task exists** — T13a
(`evidence/T13a-reconnect-failure-adjudication.md` §2-§3) found that when a
session's message observation is unavailable — `MessageFetch::Failed` (probe
error, `crates/dashboard/src/opencode/mod.rs:288-300`) or `NotRequested` (omitted
full fetch, `mapper.rs:1821-1830`) — the mapper preserves text but infers
liveness from the absence and emits `ObservedTurn::OpenNow`
(`mapper.rs:2142-2173`, `2231-2238`). A finished session can therefore render as
`Running` for as long as its endpoint fails. Reading `client.md` R4 literally
instead ("a failed, malformed, or superseded response changes nothing", lines
452-457) preserves prior state, which can hide a session that has actually
started running as an ordinary `Idle`.

The advisor withheld this task's frame as a **profile challenge**: the two
non-deferrable bars in `delivery-profile.md` v1 — "No false state" and "No lost
attention signal" — cannot both be met by either behavior. Ajeesh ruled on
2026-09-19 (`decisions.md`, APPROVAL entry): an **observable unknown/degraded
per-session state** that neither fabricates `Running` nor presents the session as
an ordinary `Idle` row. The delivery profile carries the corresponding approved
amendment.

**Context** — goal: when the adapter cannot establish a session's current turn
state, say so in the product rather than resolving the uncertainty into a guessed
state · who uses it: the session card a user reads to decide whether a session
needs them, and the `--json` consumer that mirrors it · scale: per-session,
alongside the existing global connection-health marker (they are different facts
and must stay distinguishable) · criticality: release-bar correctness — both
directions of misreporting are non-deferrable, and this also makes T13's
observation window trustworthy.

**Boundaries** — owns:

- `crates/dashboard/src/snapshot.rs` — the per-session state/snapshot carrier for
  the new marker.
- `crates/dashboard/src/session_state/machine.rs` — only as needed to produce or
  clear the marker from the adapter's observation outcome.
- `crates/dashboard/src/opencode/mapper.rs` and `mapper_tests.rs` — the inference
  this task removes and the observation-outcome path that sets/clears the marker.
- `crates/dashboard/src/opencode/mod.rs` —
  (a) **observation-outcome plumbing in both producers**: `run_reconcile_sweep`'s
  per-session probe/full-fetch handling (`319-340`) and the detail-refresh path
  (`967-980`). The minimum change: record an unavailable observation distinctly
  instead of dropping it into `NotRequested`. Plumbing only — do not restructure
  the sweep's logic, and do not touch its deletion (T13/T14's);
  (b) **only** T13b's selective-failure reporting seam, so a selectively failing
  session's preserved snapshot carries the marker.
- `crates/dashboard/src/json_stream/dto.rs` — the `--json` representation.
- `crates/dashboard/src/mosaic/view.rs` (and `mosaic/block.rs` as needed) — the
  rendered form on the session card.
- `crates/dashboard/src/shell/reclassify.rs` — only as needed so render-time
  demotion neither converts the marker into ordinary `Idle` nor promotes a
  parent from it.
- The corresponding test files in those modules.
- `docs/specs/dashboard/client.md` (unavailable-observation semantics), plus
  `visuals.md` and `layout.md` for the rendered form — spec sync in the same
  change, per the delivery profile.

Required behavior:

1. **Entry.** When enumeration succeeds but a session's message observation is
   unavailable (probe error, or full fetch omitted/failed), that session's
   displayed state becomes an explicit unknown/degraded form, distinguishable in
   the session card from `Running`, `Idle`, `NeedsYou`, and `Stale`.
2. **No fabrication.** The unavailable case must not produce a `Running`
   inference (`ObservedTurn::OpenNow` from absence) — a finished session must not
   read as busy because its endpoint failed.
3. **No hiding.** The unavailable case must not surface as an ordinary `Idle`
   row. Prior substantive state and details may be retained alongside the marker
   — under this task, T13b's "preserve prior snapshot" means preserve prior
   substantive state/details while adding the Unknown marker. **T13c supersedes
   T13b on the presentation of uncertainty only**; T13b's isolation behavior is
   unchanged.
4. **Exit.** The marker clears only on a **newer successfully mapped harness
   event that establishes current session state** — a successful observation for
   that session, or a harness event off the SSE stream that actually establishes
   the truth being displayed. A permission or metadata event that does not
   establish that truth must not clear it. `SessionGone` retires the session as
   it does today.
5. **Ordering.** A late failure from an observation started before a newer
   successful observation must not re-set the marker over newer truth. Reuse an
   existing generation/fence for this — do not introduce a competing ordering
   mechanism (standing rule from the T11 escalation disposition).
6. **JSON.** `--json` distinguishes the marker from `running`/`idle` (by its own
   `state` value or an explicit field — the spec must name which), and the DTO
   mapping is tested at that boundary.
7. **Existing display honesty preserved.** The landed `turn_start_is_exact`
   behavior (a `FirstObservedOpen`-basis `Running` withholds its duration) must
   not regress.
8. The global connection-health marker's meaning is unchanged. `is_running`'s
   admission conservatism (T10) is unchanged — this task separates *display*
   truthfulness from the admission decision, and must not flip `is_running`.
9. **Producer distinction (v2).** `NotRequested` must mean only what it says:
   the producer observed the session and needed no further fetch (probe evidence
   of a still-running turn). A failed probe, a failed full fetch, or a failed
   session-info fetch must be recorded as an unavailable observation, not
   collapsed into `NotRequested`. A genuinely running session whose probe
   succeeded must keep displaying `Running` — the marker must not swallow
   known-running.

**must not touch** — T13b's isolation behavior, subscription handling, retry
cadence or lifecycle (only its selective-failure *reporting* seam may be touched,
and only to set or clear the Unknown marker); permission-lane reconciliation and
its ordering seam (T12's); `run_reconcile_sweep`'s structure or deletion beyond
the observation-outcome plumbing named in the owns list (T13/T14's);
`is_running`/finished-check logic (T10's).

**Conventions** — repo `CLAUDE.md`: domain language is `AttentionState`
(`Running`/`Blocked`/`NeedsYou`/`Idle`) with `Stale` added later; the state is
driven by harness-reported fact, never by prose-guessing — a marker derived at
render time from staleness rather than from the adapter's observation outcome is
a violation of that rule, not an implementation choice. `CONTRACT` blocks stay in
sync with the behavior they describe; cite spec R-numbers, never renumber;
`make build && make test && make clippy && make fmt` clean.

**Skills to read and apply** — `code-quality`, `software-design`,
`writing-unit-tests`.

**Acceptance — done when**:

1. **Direction A.** A session last observed `Running` whose turn finishes while
   its observations are unavailable is not displayed as `Running` — it displays
   the unknown/degraded form. (Falsifies the current behavior.)
2. **Direction B.** A session last observed `Idle` whose turn actually starts
   while its observations are unavailable is not displayed as an ordinary `Idle`
   row — it displays the unknown/degraded form. (Falsifies the literal R4
   reading.)
3. **Exit and ordering.** A newer successfully mapped harness event that
   establishes current session state clears the marker to the true state, while
   an event that does not establish that truth (e.g. a permission or metadata
   event) does not; a late failure from an older observation does not re-set it.
4. **JSON.** The DTO distinguishes the marker from `running`/`idle` in the form
   the spec names, with a test at the DTO boundary.
5. **Render-time demotion.** Through the real `reclassify` path the marker is
   neither demoted to `Idle` nor used to promote a parent, and the
   `turn_start_is_exact` withholding behavior still holds.
6. **Counter-falsification (v2).** A session whose probe succeeded and reported a
   still-running turn displays `Running`, not the marker — the producer
   distinction does not over-apply. A probe failure and a full-fetch failure are
   covered separately, each producing the marker rather than `Running`.
7. `client.md` — and `visuals.md`/`layout.md` where the rendering changed — state
   the entry/exit rules and the rendered form.
8. No change to T13b's isolation, subscription or retry lifecycle, permission-lane
   code, the sweep's structure or deletion, or `is_running`.
9. `make build && make test && make clippy && make fmt` all clean.

**Known limitation to state in the gate report (not a defect to fix here):** while
the marker is shown, the session's true state is genuinely unknown, so a session
that starts running during a persistent endpoint failure is visibly *unknown*
rather than visibly running. That is the deliberate cost of not guessing — and it
is what Ajeesh approved; the recovery path is T13b's isolated retry, and a
persistently failing endpoint shows a persistently visible marker rather than a
silent wrong answer.

**Gate** — report-only (refine-loop) — user-visible state-truthfulness change
spanning model, render and JSON; not eligible for review-skipping.

**Dependencies** — after T13b (shared `mapper.rs`/`opencode` write surface), before
T13. T13 remains blocked until both T13b and T13c gate.
