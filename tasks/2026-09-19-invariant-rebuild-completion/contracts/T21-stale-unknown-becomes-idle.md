# T21 — Stale unattested OpenCode observations are Idle, not visible Unknown

**Contract version** — 1 (sealed 2026-09-21/22). Gate: report-only (refine-loop). This is a
post-4a-sign-off corrective task; the Milestone 6 whole-run review must revalidate 4a with it.

**Review Frame (advisor, v1)** — Context: this task deliberately trades stale-Unknown visibility for
bounded clutter, accepting a named false-negative risk. Expectations: change one shared effective
classifier at exactly W; retain visible Unknown inside W and classify only stale unattested
observations Idle; keep attested running, active waits, hierarchy certainty, and Claude's pending
loss-blind authority unchanged; make TUI/JSON states, visibility, and counts agree; sync the approved
profile and specs. Depth: full on provenance, W boundaries, rollup, both projections, and false
negatives; reject TUI-only filtering, harness-name branching, or absolute Unknown removal.

**Ajeesh's approval** — asked and given, 2026-09-21/22. He first said "do not show unknown - wtf is
unknown?", and after the boundary was stated to him explicitly in substance he confirmed it with
"sure". The boundary he approved, verbatim in substance: **Unknown renders only inside the active
window `W` for transient unavailability; stale unattested observations outside `W` become Idle
(hidden).** The advisor required this confirmation before sealing and it is recorded in
`decisions.md` under an `APPROVAL:` heading and in `delivery-profile.md`'s amendment.

**The approved posture amendment** (advisor-drafted, approved by Ajeesh — see the profile):

> When OpenCode's current turn cannot be attested from the available REST evidence, the shared
> effective classification uses the existing active window W. Inside W, the session remains visibly
> `Unknown` in TUI and JSON so a newly submitted prompt or transient observation failure does not
> disappear while truth is being established. Outside W, that stale unattested observation is
> effectively `Idle`: it is hidden and counted Idle consistently across TUI layout/counts and JSON
> inventory/layout/per-session records. This is an uncertainty policy, not a claim that the harness
> reported the turn closed. Accepted risk: because OpenCode may be silent beyond W and its API omits
> persisted terminal truth, a genuinely active or attention-bearing but unattested session may be
> demoted and hidden. Ajeesh accepts that false-negative risk to prevent unbounded historical Unknown
> records occupying the dashboard. It narrowly supersedes T13c's rule that unavailable state remains
> visible until newer evidence, only for stale OpenCode unattested observations outside W, and T19
> v3/v4's visible-Unknown-past-W outcome and "hidden-by-age" blocker for that same class. It does not
> supersede T19's typed attestation rule, active-wait liveness, the attestation-aware rollup
> invariant, or T17 v5's pending loss-blind Claude semantics. Reversal: one observed genuinely active
> or attention-bearing session hidden by this rule restores visible Unknown for the stale-unattested
> class and reopens the evidence basis.

**Why this task exists** — the live measurement behind the decision (conductor, 2026-09-21/22,
against Ajeesh's own server):

- `time.updated` is a **creation** timestamp on the running build (`0.0.0-beta-17823`): measured
  across three real turns of 0.9 s, 23 s and 80 s, the epoch moved by at most 37 ms and never during
  the turn. Age therefore cannot distinguish "dead" from "mid-turn".
- The session object's wire key set is exactly `cost, id, location, model, projectID, time, title,
  tokens`; `outcome` and `time.idle` are **not serialized at all** (0/500) although the server's own
  SQLite store carries `time_idle`/`idle_outcome` for 486 of the newest 500 sessions. The terminal
  truth exists; the API the dashboard reads does not expose it.
- Consequently the dashboard's `unknown` is honest but unbounded: sixteen long-dead sessions (mostly
  debris from earlier live probes — `t10-probe`, `T08-list-sessions-probe`, `cc-bridge:…`) rendered
  as nine tiles for days. Ajeesh's decision is to bound it by the window.

**Boundaries** — owns:

- The **shared effective classifier** — whichever single code path produces the state, visibility and
  counts that both projections consume (`crates/dashboard/src/shell/reclassify.rs` is where the
  window is applied today; `crates/dashboard/src/json_stream/comparable.rs`, `mosaic/view.rs` and
  `snapshot.rs` consume its result). One decision, every consumer.
- `crates/dashboard/src/json_stream/dto.rs` and the JSON requirements document
  (`tasks/2026-09-18-agentgrid-json-state-stream.requirements.md`) **only** where the effective
  classification, visibility rule or counts change.
- Specs: `docs/specs/dashboard/visuals.md` (R6.7/R6.9/R6.10 — the explicit-unknown requirement and
  its window boundary), `layout.md` (R5.3/visibility and counts), `client.md` (R4), `overview.md`
  (R3/R3.3/R3.4), each only as far as the new rule changes what a consumer observes. T20's freshly
  synced wording is in scope where it now contradicts this rule.
- Tests: the W boundary (just inside, exactly at, just outside), every unattested evidence class
  (newest user message, non-assistant newest, empty history, failed probe, unissued probe), an
  attested running turn, an active permission wait, a parent rollup case, and both projections.

**must not touch** — T19's typed attestation rule (what may attest an open turn:
`LatestTurnEvidence::UnfinishedAssistant` only); the active-wait liveness rule (a permission wait
stays `NeedsYou` while its carried basis is live); the attestation-aware rollup **invariant** that
aggregation may preserve or weaken certainty but never strengthen `Unknown` into `Running`; the
Claude adapter and its pending loss-blind authority (T17 v5); the permission backstop; the harness
adapters' evidence production; `is_running` (already deleted). No harness-name branching.

Required behavior:

1. **One shared classifier.** The effective classification is computed once and every consumer-facing
   projection agrees on state, visibility and counts. TUI-only filtering is explicitly rejected: the
   machine may retain raw uncertainty internally, but no consumer-facing surface may disagree with
   another.
2. **Inside `W`, `Unknown` survives** — and only for an unattested observation inside `W` (a
   just-submitted prompt whose turn has not registered, or a transient observation failure). It stays
   visible, as today.
3. **Outside `W`, an unattested observation is `Idle`** — hidden from the layout, counted idle, in the
   TUI layout and counts and in the JSON inventory, layout and per-session records.
4. **Outside `W`, no session renders `Unknown` at all.** This includes an `Unknown` produced by the
   hierarchy rollup (a parent whose child is uncertain) and a stale observation-only open whose
   attestation evidence has aged past `W` (T19 v3's "visible Unknown past W" outcome for that class is
   superseded by this amendment). The rollup *invariant* is untouched — nothing is strengthened into
   `Running`; the stale result is simply no longer rendered as `Unknown`.
5. **Attested liveness is untouched.** An event-attested open turn stays `Running` past `W` (T19's
   liveness authority); an active permission wait stays `NeedsYou` while its carried basis is live.
   Only *unattested* or *stale-attested* material changes.
6. **The profile and specs move in the same change**, and the amended profile is referenced, not
   restated in code.

**Conventions** — repo `CLAUDE.md` (adapter owns harness interpretation; `CONTRACT` blocks in sync;
spec R-numbers cited, never renumbered; all logs to stderr); `docs/specs/CLAUDE.md` (consumer lens —
no function, constant or file names in spec prose). Skills: `code-quality`, `writing-specs`.

**Acceptance — done when**:

1. A single shared classifier decides the effective state; tests prove the TUI projection and the JSON
   projection produce identical state, visibility and counts for the same input.
2. Boundary tests at just-inside / exactly-at / just-outside `W` for an unattested observation:
   visible `Unknown` inside, `Idle` (hidden, counted idle) at and outside.
3. Each unattested evidence class is covered by a test (newest user message, non-assistant newest,
   empty history, failed probe, unissued probe).
4. Rollup and stale-observation-only-open cases covered: outside `W` they are `Idle`, not `Unknown`;
   inside `W` they keep today's behaviour.
5. Attested liveness regression tests unchanged and passing: an event-attested turn stays `Running`
   past `W`; an active permission wait stays `NeedsYou` while live.
6. `docs/specs/dashboard/{client,visuals,layout,overview}.md` and, where the effective classification
   or counts changed, the JSON requirements document state the amended rule; no requirement still
   promises an unbounded visible `Unknown`; `delivery-profile.md` carries the amendment.
7. **Live corroboration** (read-only, authorized): a capture against Ajeesh's own server shows the
   nine stale tiles gone — `layout.counts.unknown == 0` and every previously-`unknown` row either
   absent or counted `idle` — while `running` and `needs_you` classification is unchanged from the
   pre-change capture (`evidence/window-2026-09-21-post-fix-capture.ndjson` is the "before" record).
   Paste the raw counts.
8. `make build && make test && make clippy && make fmt` clean.

**Dependencies** — after T20 (`0ddd478`) and after Milestone 4a's sign-off, whose state-truth policy
this amends. The Milestone 6 whole-run review must explicitly revalidate 4a with this amendment
rather than treat it as spec sync. Independent of T17 (Claude semantics untouched).
