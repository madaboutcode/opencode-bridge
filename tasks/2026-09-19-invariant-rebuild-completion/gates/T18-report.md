# T18 — gate report

**Task:** T18 — source-time truthfulness for REST observations (Milestone 4a, blocking)
**Contract:** `contracts/T18-source-time-truthfulness.md` **v3 (sealed)** + its
2026-09-21 resume/inheritance addendum (normative for this dispatch).
**Implementer:** `coder-t18c` · **Reviewer:** `reviewer-t18` (binding `luna`) ·
**Gate mode:** refine-loop, report-only.

**Conformance:** **YES** — the reviewer's explicit verdict: "Pass-2 verdict:
conformance YES against all ten v3 criteria and addendum conditions; residuals
NONE; frame challenge NONE; contested dispositions NONE."

**Fresh-pass statement** — reviewer, verbatim (addendum condition: a reviewer
statement that this was a fresh full pass over the complete final diff against v3
relying on no cancelled-loop reasoning or partial findings):

> "I performed a fresh full pass over the complete final candidate/diff against
> contract v3 and the 2026-09-21 addendum, independently re-checking all ten
> acceptance criteria, inheritance conditions, provenance paths, tests, specs, and
> cold-start evidence; I relied on no cancelled-loop reasoning, review, or partial
> findings."
**Calibration:** delivery profile **v1** (with its approved 2026-09-19 amendment) ·
contract **v3 (sealed)** + its 2026-09-21 addendum · Review Frame: the **addendum's
replaced frame** for this dispatch (the v3 frame is not the one this review ran
under). The reviewer's fresh-pass statement above is its verbatim own words. The
reviewer separately confirmed it
"read and independently validated all four spec/doc areas plus Claude DESIGN and the
three CONTRACT blocks. They document the implemented source-time/no-receipt behavior
and existing one-window/distinct-population semantics, add no threshold or new
requirement semantics, and preserve R-numbering. Treat §8 as reviewer-validated."
**Passes:** **2** of a maximum 2.
- *Pass 1* — one above-the-line finding: the reviewer read
  `session_state/events.rs:320-323` while it temporarily carried the implementer's
  **pre-fix sensitivity experiment** (`SessionMetadataUpdated` returning
  `Some(self.observed_at)` under a `// TEMP PRE-FIX SIMULATION` marker), which
  violates the contract and the direct Claude test. Correct catch and a real
  defect *as the tree stood at that instant*, though it was introduced after
  handover and reverted within minutes. **Fixed:** restored to
  `=> *source_updated_at`; `grep -rn "TEMP PRE-FIX"` over the changed tree returns
  nothing. The experiment's purpose was worth keeping, so its outcome became the
  runtime-seam reproduction test (§7): with only that arm reverted, the cold-start
  resync test fails with the companion's receipt instant. Pass 1 raised no other
  finding.
- *Pass 2* — verification framing over the fix **plus the delta added after
  handover** (`opencode/mod_tests.rs`'s strengthened cold-start assertion and its
  `published.len() >= 2` coverage guard), which the reviewer ruled "a behavioral
  non-vacuity guard proving metadata companion publishes, not plumbing over-pin, and
  each snapshot source time matches". Clean.
**Residuals:** none. (Explicitly: no above-the-line item remains unfixed, so there is
no escalation trigger and no third pass is sought.)
**Challenges:** none. The reviewer raised no challenge to the delivery profile or the
addendum's Review Frame.
**Contested:** none. No finding was skipped, so no disposition contested.

---

## 1. What changed

One root defect: each opencode REST observation emits **two** canonical events — a
truthful `SessionObserved` (source time = `SessionInfo.time.updated`) and a
`SessionMetadataUpdated` companion carrying no source timestamp at all, which
therefore fell back to the envelope's receipt instant (`observed_at`) and overwrote
its own sibling's truthful freshness microseconds later. That falsified value became
`SessionSnapshot::last_updated` and the only reason a 13-day-old session rendered as
a current `NeedsYou` row.

The fix makes source-activity evidence **explicit and mandatory** on every
observation-derived event and removes receipt time's ability to masquerade as
activity, without touching the window's rule, the classifier, counts, admission, or
the machine's freshness semantics:

- `session_state/events.rs` — `CanonicalEvent::freshness_at()` returns
  `Option<Timestamp>`: `Some(source time)` for `SessionObserved`, `Some`/`None` per
  what the source evidenced for `SessionObservationUnavailable` and
  `SessionMetadataUpdated`, and `Some(observed_at)` only for genuine lifecycle
  kinds. Two variants gained the field; one (`SessionObservationUnavailable`) became
  a struct variant.
- `session_state/machine.rs` — `apply` consumes the `Option` under the *same*
  monotonic rule (advance when `incoming > current`, `None` → no advance). No
  harness policy, no second freshness rule; `observed_at` still drives every
  lease/eligibility judgment.
- `opencode/mapper.rs` — both events at all three REST sites (Detail, Sweep,
  `resync_session`) report the one response's own `time.updated` via a named
  `source_activity_at` helper; the two `SessionObservationUnavailable` sub-cases are
  distinguished (session response present ⇒ `Some(time.updated)`; session response
  absent ⇒ `None`).
- `claude/mapper.rs` — the transcript metadata companion carries explicit
  **no-activity evidence** (`None`): a transcript re-read receipt is transport
  timing, and Claude inherits no OpenCode timestamp policy.
- Specs, `CONTRACT` blocks and `claude/DESIGN.md` updated in the same change;
  `json_stream/*` gains the R47 agreement test only.

## 2. Inherited WIP audit

**Source of the inherited material:** `evidence/T18-wip-unreviewed.diff` — the
cancelled 2026-09-19 loop's work-in-progress. **12 files, 526 changed lines,
`Makefile` deliberately excluded.** Per the addendum it carries **zero gate credit,
zero evidence credit and zero review credit**: there is no prior `gates/T18-report.md`,
no prior `evidence/T18-cold-start-proof.md`, and the cancelled loop's review activity
counts for nothing. Every hunk below was re-derived from contract v3, not from the
snapshot's apparent intent.

**Snapshot state on arrival:** it did not compile. `events.rs`'s `freshness_at`
`match` was syntactically malformed (a `SessionMetadataUpdated` arm opened with a
`SessionObservationUnavailable` arm nested inside it and a duplicated
`source_updated_at` binding — the reviewer independently observed this before
handover), `machine_tests.rs` read `t2.publication` twice after a move (E0382), the
new machine assertion expected `Publication::Snapshot` where the fixed semantics
produce `Silent`, and the `SessionObservationUnavailable` variant was left as a unit
variant at four call sites. The snapshot also **never touched** the two
`SessionObservationUnavailable` construction sites, so both unavailable sub-cases
were unimplemented. "It is already in the tree" justified nothing.

### File-by-file ledger (kept / rewritten / dropped)

Ledger lines name the v3 requirement or mechanical migration each change serves and
the test that covers it; per the repo rule, ledger rows need not cite a source
in-repo.

**1. `crates/dashboard/src/claude/DESIGN.md`** — *kept (verbatim)*
- Hunk A (`~249`): companions carry explicit no-activity evidence; a re-read receipt
  is transport timing, not proof of activity → **kept**. v3 owns: "Module `CONTRACT`
  blocks and any `DESIGN.md` in the touched modules" + required behaviour 3.
  Covered by `claude::mapper_tests::transcript_metadata_companion_delivers_facts_without_substituting_receipt_time`.
- Hunk B (`~287`): the deferred R17 policy bullet split into "primary hook events use
  their receipt time as activity evidence" vs "transcript metadata companions carry
  none" → **kept (verbatim)**. Same requirement; same test.

**2. `crates/dashboard/src/claude/mapper.rs`** — *kept + extended*
- Hunk A: `emit_metadata`'s doc comment ("a transcript re-read receipt is transport
  evidence, not proof that the session was active") → **kept verbatim**.
- Hunk B: `source_updated_at: None` on the `SessionMetadataUpdated` companion →
  **kept**. v3 required behaviour 3: "every producer of the canonical metadata kind
  provides a real source timestamp or an explicit no-activity-evidence value — no
  producer may fall through to receipt time."
- **Added (not in the snapshot):** a CONTRACT GUARANTEE paragraph on `ClaudeIngressMapper`
  stating the no-activity-evidence rule (v3 owns: `CONTRACT` blocks in touched modules).
- Covered by the new mapper-level test named under hunk A.

**3. `crates/dashboard/src/claude/transcript_state.rs`** — *kept but rewritten*
- The `is_tracked` doc parenthetical claimed the reason for the gate was that
  `freshness_at` advanced on `observed_at`. → The direction was right but the
  replacement wording in the snapshot made the gate's rationale a non-sequitur
  ("it does not advance … *therefore* emitting would republish"). **Rewritten** to
  state the current mechanics honestly: an untracked session's companion would be
  `Keep` on every field and carry no activity evidence, so it is a guaranteed no-op
  — pure noise. v3 owns: "**comment-only** accuracy fix … No behaviour change; list
  it explicitly in the gate report as documentation-only." **This file's change is
  documentation-only** — verified by `git diff`: the only changed lines are inside
  the `///` doc comment above `pub(crate) fn is_tracked`.

**4. `crates/dashboard/src/json_stream/change_detect.rs`** — *rewritten (test-only)*
- See §3 for the explicit disposition of the ~46 added lines.

**5. `crates/dashboard/src/opencode/mapper.rs`** — *kept + extended + one site added*
- `observation_kind` doc comment → **kept, extended** with "both this kind and
  `metadata_kind` are derived from the one response, so both report
  `source_activity_at`".
- `SessionObserved { source_updated_at: source_activity_at(info) }` → **kept**: a
  mechanical extraction of the pre-existing `Timestamp::from_epoch_millis(info.time.updated)`
  into the named, cited helper. Same value, no semantic change.
- `metadata_kind` → `source_updated_at: Some(source_activity_at(info))` → **kept**.
  v3 required behaviour 1 + acceptance 1.
- New `source_activity_at` helper → **kept, doc rewritten** (the snapshot's doc
  discussed `time.idle`, which this helper never reads; replaced with the citation
  and the fact that `time.updated` is a required field so no fallback exists here).
- **Added (missing from the snapshot):** the two `SessionObservationUnavailable`
  construction sites — `map_detail`'s `Err` branch ⇒ `source_updated_at: None`, and
  `observation_kind`'s `MessageFetch::Failed` early return ⇒
  `Some(source_activity_at(info))`. v3 required behaviour 4 + acceptance 3 + run-log
  row 411. Covered by §5's provenance matrix.
- **Added:** a CONTRACT GUARANTEE bullet stating the one-observation-one-activity-time
  rule for all three REST sites.

**6. `crates/dashboard/src/opencode/mapper_tests.rs`** — *kept + extended*
- `rest_observation_preserves_source_updated_time_separately_from_receipt_time`:
  `Some(time(10))` → **kept** (mechanical, `Option`); **extended** with the sibling
  metadata agreement assertion (acceptance 1/3, receipt `time(999)` ≫ source `time(10)`).
- `detail_refresh_emits_session_metadata_updated_with_typed_model_and_usage`: the
  `source_updated_at == Some(time(10))` pin and the
  `observation.freshness_at() == metadata.freshness_at()` assertion → **kept verbatim**.
- `reconnect_resync_invalidates_an_older_in_flight_sweep`: both resync events pinned
  to `Some(time(10))` → **kept verbatim** (covers the `resync_session` site).
- `failed_and_malformed_sweep_preserve_fence_state` → **extended** with the Sweep
  site's sibling agreement (acceptance 1 covers all three sites).
- `message_fetch_failure_maps_keep_for_existing_text` → **extended**: pins
  `SessionObservationUnavailable { source_updated_at: Some(time(10)) }` with
  `observed_at = time(999)` (unavailable sub-case A).
- `failed_and_malformed_detail_emit_nothing_and_can_not_clear_text` → **extended**:
  pins `freshness_at() == None` for the `info`-unavailable sub-case B and
  `admissions.is_empty()`.
- **Added:** `sweep_admits_an_untracked_route_from_its_listing_time_not_from_an_observation`
  — the only site that can admit admits from the listing's own `time.created`, and an
  untracked route produces no observation event to admit from (acceptance 3's
  untracked half).

**7. `crates/dashboard/src/session_state/events.rs`** — *kept + rewritten*
- CONTRACT GUARANTEE bullet on explicit source-activity evidence → **kept, reworded**
  (the snapshot's wording did not name the failure mode; mine names the no-receipt-fallback
  rule and cites `overview.md` R3 / `client.md` R1.4).
- `SessionObservationUnavailable { source_updated_at: Option<Timestamp> }` → **kept**.
- `SessionMetadataUpdated { source_updated_at: Option<Timestamp>, … }` → **kept**.
- `freshness_at() -> Option<Timestamp>` → **rewritten**: the snapshot's `match` did not
  parse (§2). Mine has four separate arms implementing exactly the intended derivation.
- v3 owns: "the minimal shape change needed to carry explicit source-activity
  evidence on observation-derived events and to derive `freshness_at()` from it."

**8. `crates/dashboard/src/session_state/machine.rs`** — *kept + rewritten*
- Module-doc sentence ("an observation with no source activity evidence leaves
  freshness unchanged") → **kept, rewrapped** to the file's comment width.
- `apply`'s freshness advance → **rewritten**: the snapshot bound `incoming_freshness`,
  computed the predicate twice (`is_some_and` for the flag, `.filter()` for the write)
  and could diverge from itself; replaced by a single guarded `match` that writes and
  yields the flag in one place. Mechanical consumption of `Option<Timestamp>`; the
  monotonic rule is unchanged, no harness branch is added, and `observed_at` is
  untouched. v3 `must not touch`: "machine.rs's reducers, freshness-advance rule,
  lease or eligibility logic (consuming the explicit value it is given is in scope;
  changing how it is consumed is not)" — this is *consuming the explicit value*, and
  the addendum explicitly permits "a necessary caller migration" as justification.
  Covered by `metadata_observation_freshness_follows_source_time_while_lease_follows_receipt`
  and the untouched lease tests.
- `reduce`'s `SessionObservationUnavailable` arm → **kept** (mechanical `{ source_updated_at: _ }`).
- `reduce`'s `SessionMetadataUpdated` arm → the snapshot used `..`; replaced with an
  explicit `source_updated_at: _` to match the neighbouring `SessionObserved` arm and
  so a future field addition cannot drift in silently.

**9. `crates/dashboard/src/session_state/machine_tests.rs`** — *kept + rewritten + added*
- `source_updated_at: None` plumbing across six metadata constructions → **kept**
  (mechanical; the variant gained a required field).
- New assertion in `session_metadata_updated_sets_facts_without_touching_attention_or_phase`
  (`p.freshness_at == ts(0)`) → **kept verbatim**.
- The two `SessionObservationUnavailable` constructions in existing test bodies were
  left as unit variants by the snapshot → **rewritten** to `{ source_updated_at: None }`.
- `session_metadata_observation_that_changes_nothing_does_not_renew_lease`: the
  snapshot's added `expect_snapshot(t2.publication)` assertion was **wrong** — an
  unevidenced, all-`Keep` observation now publishes nothing, so it is
  `Publication::Silent`; the snapshot also read the moved `t2.publication` twice
  (E0382). **Rewritten** to assert `Silent`, with the comment recording that the
  "must not manufacture a machine-time demotion" hazard the old attention assertion
  guarded disappears by construction once the event publishes nothing at all.
- **Added:** `unavailable_observation_advances_freshness_only_when_its_response_evidenced_a_time`
  (both unavailable sub-cases at the machine level: `None` → freshness frozen while
  the receipt still governs the lease; `Some(t)` → freshness `t`, not the receipt) and
  `metadata_observation_freshness_follows_source_time_while_lease_follows_receipt`
  (acceptance 2 + 8: freshness `ts(10)` while the lease reads receipt `ts(999)`, plus
  `Silent` + frozen freshness for an unevidenced companion).
- v3 owns: "`session_state/machine_tests.rs`/`events_tests.rs` where they pin the
  derivation."

**10. `docs/specs/dashboard/client.md` R1.4** — *kept, reworded*
- The multi-event clarification, the no-activity-evidence sentence and the
  receipt-never-replaces-it sentence → **kept**; reworded for accuracy ("several
  companion facts", "every snapshot derived from it", "does not advance freshness **at
  all**") and the paragraph re-wrapped. v3 owns: "`docs/specs/dashboard/client.md`
  R1.4 (source-time clarification for multi-event observations)". No new R-number, no
  new threshold. `writing-specs` invoked before the edit (see §8).

**11. `docs/specs/dashboard/overview.md` R3 / R3.4** — *kept verbatim*
- R3's "every surface … applies this same freshness window" + scenario extended to TUI
  and JSON; R3.4's "sole screen-presence **and current-classification** authority" +
  "JSON classification, visibility, and aggregate counts use the same post-window
  result as the TUI". Documents behaviour that already held (`json_stream/comparable.rs:127`
  already calls the one `reclassify`). v3 owns that spec bullet. No new R-number.

**12. `tasks/2026-09-18-agentgrid-json-state-stream.requirements.md` R28/R29/R47** —
*kept, extended*
- R28/R29 clarifications on both dimensions (same post-window reclassification;
  distinct populations — inventory includes nested subagent records, layout is the
  top-level rendered tile set) → **kept**; R29 **extended** with the `(R47)`
  cross-reference the contract asks for. R47's own clarification → **kept**. No new
  R-number, no renumbering.

### Before-WIP → final disposition of all 12 snapshot files

| # | Snapshot file | Disposition |
|---|---|---|
| 1 | `crates/dashboard/src/claude/DESIGN.md` | retained, hunks kept verbatim |
| 2 | `crates/dashboard/src/claude/mapper.rs` | retained, hunks kept; CONTRACT bullet added |
| 3 | `crates/dashboard/src/claude/transcript_state.rs` | retained, doc hunk rewritten |
| 4 | `crates/dashboard/src/json_stream/change_detect.rs` | retained, test hunk **rewritten** (assertions were wrong); production part dropped (there was none) |
| 5 | `crates/dashboard/src/opencode/mapper.rs` | retained; helper doc rewritten; two unavailable construction sites **added** (absent from snapshot) |
| 6 | `crates/dashboard/src/opencode/mapper_tests.rs` | retained, hunks kept; four test extensions added |
| 7 | `crates/dashboard/src/session_state/events.rs` | retained, `freshness_at` **rewritten** (snapshot did not parse) |
| 8 | `crates/dashboard/src/session_state/machine.rs` | retained, `apply` **rewritten** |
| 9 | `crates/dashboard/src/session_state/machine_tests.rs` | retained, two hunks **rewritten**; two tests added |
| 10 | `docs/specs/dashboard/client.md` | retained, reworded |
| 11 | `docs/specs/dashboard/overview.md` | retained verbatim |
| 12 | `tasks/2026-09-18-agentgrid-json-state-stream.requirements.md` | retained, R29 extended |

**Retained** 12/12 · **restored to HEAD** 0 · **removed** 0 · **dropped hunks** 0
(every snapshot hunk had a v3 requirement, a permitted documentation update or a
necessary mechanical migration). Two files **outside** the snapshot were touched
because v3 requirements had no covering test and the owns list names them
explicitly:
- `crates/dashboard/src/session_state/events_tests.rs` — new
  `freshness_at_never_substitutes_receipt_time_for_source_evidence`, the direct pin
  on the derivation itself (owns: "`session_state/machine_tests.rs`/`events_tests.rs`
  where they pin the derivation").
- `crates/dashboard/src/opencode/mod_tests.rs` — `initial_resync_admits_preexisting_session_before_sse`
  strengthened to drain **every** snapshot the cold-start resync publishes and assert
  each reports the server's own `time.updated` (owns: "Tests in the touched modules,
  including … `opencode/mod_tests.rs`"). This is the runtime-seam reproduction of the
  finding: it fails pre-fix with the companion's receipt instant, verified by
  reverting only the `SessionMetadataUpdated` freshness arm (see §7).

## 3. `json_stream/change_detect.rs` disposition (addendum condition 4)

v3 gives `json_stream/*` ownership of **the R47 agreement test only, with no behaviour
change**. Explicit disposition of the inherited ~46 added lines:

- **Production behaviour: unchanged.** `git diff -U0` on this file yields exactly two
  hunks, both inside the `#[cfg(test)] mod tests` module that begins at line 64 (the
  hunks begin at lines 68 and 542). Zero non-test lines changed.
- **No second classifier**: the test calls the same `comparable::build_snapshot_core`
  the wire path uses, which itself calls `reclassify` exactly once (that module's own
  CONTRACT GUARANTEE).
- **No count-semantic change**: `inventory.counts` still comes from `dto::fold_counts`
  over every discovered record; `layout.counts` still comes from
  `mosaic::compute_header_counts` — neither function is touched.
- **No visibility-rule change**: `visible = state != Idle` is untouched.
- **The inherited test body was wrong and was rewritten**, not kept. It asserted
  `inventory.counts.needs_you == 0` and `layout.projects.is_empty()` while its own
  fixture contained a session only 60 s old inside a 15-minute window — so it could
  not have passed, and it also could not discharge R28/R29's population distinction
  because it had no nested child. The rewritten test:
  - gives a session a truthful old `last_updated` (16 min) and asserts it is `Idle`,
    `visible: false` in `inventory`, absent from the layout's tiled set, with its
    `last_activity_at` unchanged;
  - adds a **nested subagent child** so the two populations genuinely differ
    (`inventory.counts.sessions = 3` vs `layout.counts.sessions = 2`, 371-style
    parent/child difference), with `assert_ne!` rather than any equality requirement;
  - keeps the **positive control** in the same snapshot: a wait closed 60 s ago is
    `NeedsYou`/visible in both projections;
  - asserts no layout row renders `state: idle` and that the child appears under its
    parent rather than as a tiled row.
  The child is deliberately a *waiting* child, not a running one: `reclassify`'s R6
  promotion raises a parent with a running child to `Running`, which would have masked
  the parent's own badge (found by running it — the first version of my rewrite failed
  exactly there).
- **No `inventory.counts == layout.counts` assertion exists** (acceptance 4).

## 4. Claude producer entry (addendum condition 5)

The Claude metadata producer is `ClaudeIngressMapper::emit_metadata`
(`claude/mapper.rs`), the only construction site of `SessionMetadataUpdated` on the
Claude side (`grep` confirms exactly two production construction sites repo-wide:
`claude/mapper.rs:1020` and `opencode/mapper.rs:2253`). It now sets
`source_updated_at: None`.

A **direct Claude mapper-level test** is the required discharge, and the snapshot did
not have one (`claude/mapper_tests.rs` was unmodified):

`claude::mapper_tests::transcript_metadata_companion_delivers_facts_without_substituting_receipt_time`

- Establishes the parent's activity with a real `UserPromptSubmit` hook at receipt
  `1_000` and asserts `last_updated == 1_000` (receipt time *is* the basis for a real
  harness event — the "recent activity unaffected" direction).
- Then registers the child's transcript and drives a transcript re-read at receipt
  `600_000` (child usage written between the two), which is the only event the parent
  receives — an `ExternalObservation` metadata companion.
- Asserts the metadata fact **landed** (`usage.input_tokens == 10`) **and** the
  parent's `last_updated` is **still `1_000`** — pre-fix this read `600_000`.
- A shared-event or machine test would not discharge this: the pin is that this
  producer hands the canonical union `None`.

## 5. Provenance matrix — every canonical kind at every affected emission site

`observed_at` is preserved everywhere as the transport receipt / ordering fact; what
changed is only the **freshness basis** each event reports.

| Site | Event kind | Source-activity decision | Where | Test |
|---|---|---|---|---|
| opencode Detail (session response + messages available) | `SessionObserved` | `Some(info.time.updated)` | `observation_kind` → `source_activity_at` | `rest_observation_preserves_source_updated_time_separately_from_receipt_time` (receipt `999` ≫ source `10`) |
| opencode Detail (session response available, **message fetch failed**) | `SessionObservationUnavailable` | `Some(info.time.updated)` — sub-case **A** | `observation_kind` early return | `message_fetch_failure_maps_keep_for_existing_text` (`Some(time(10))` at receipt `999`); machine-level twin in `unavailable_observation_advances_freshness_only_when_its_response_evidenced_a_time` |
| opencode Detail (**session response itself unavailable**) | `SessionObservationUnavailable` | `None` — sub-case **B** | `map_detail` `Err` branch | `failed_and_malformed_detail_emit_nothing_and_can_not_clear_text` (`freshness_at() == None`, no admissions); machine-level twin as above |
| opencode Detail / Sweep / `resync_session` (available) | `SessionMetadataUpdated` | `Some(info.time.updated)` — **the same value as its sibling** | `metadata_kind` → `source_activity_at` | `detail_refresh_emits_session_metadata_updated_with_typed_model_and_usage` (Detail), `failed_and_malformed_sweep_preserve_fence_state` (Sweep), `reconnect_resync_invalidates_an_older_in_flight_sweep` (resync) — each asserts sibling equality; plus the runtime seam, `opencode::tests::initial_resync_admits_preexisting_session_before_sse`, which drains *every* snapshot the cold-start resync publishes and asserts each reports `time.updated` |
| opencode Sweep, route **not yet admitted** | — (no observation emitted) | not admitted from age-unknown evidence; admission request carries the listing's own `info.time.created`, never `observed_at` | `map_sweep` `AdmissionRequired` (the only `admissions.push` in the crate) | `sweep_admits_an_untracked_route_from_its_listing_time_not_from_an_observation` |
| Claude transcript companion (`emit_metadata`, top-level and parent-rollup paths) | `SessionMetadataUpdated` | `None` — explicit **no-activity-evidence** | `claude/mapper.rs` | `transcript_metadata_companion_delivers_facts_without_substituting_receipt_time` |
| Every lifecycle kind, both harnesses (`TurnStarted`, `ToolStarted`, `ToolProgressed`, `ToolFinished`, `HumanAttentionRequested/Resolved`, `TurnEnded`, `SessionStarted`, `SessionEnded`) | lifecycle | `Some(observed_at)` — unchanged | `events.rs` `_` arm | `freshness_at_never_substitutes_receipt_time_for_source_evidence`; unchanged from HEAD, so the untouched reactive-path suites cover them |
| opencode SSE fragments / permission events | lifecycle | `Some(observed_at)` — unchanged | unchanged | unchanged repo/`claude` reactive-path suites |

Both unavailable sub-cases are implemented **and** pinned at both levels (mapper and
machine), as run-log row 411 requires — the inheritance snapshot covered neither.

## 6. Acceptance criteria — v3's ten, with the addendum's conditions

1. **Provenance per site and per producer** — §5 traces all three REST emission sites
   and the Claude producer; `detail_refresh_emits_…`, `failed_and_malformed_sweep_preserve_fence_state`
   and `reconnect_resync_invalidates_an_older_in_flight_sweep` each pin that the
   metadata event carries **the same source activity time as its sibling observation**,
   with receipts (`time(1)`, `time(3)`, `time(2)`, `time(999)`) distinct from the
   source time (`time(10)`).
2. **Receipt time cannot become activity** — `session_metadata_observation_that_changes_nothing_does_not_renew_lease`
   (freshness frozen at `ts(0)`, `Publication::Silent`, lease unrenewed) and
   `metadata_observation_freshness_follows_source_time_while_lease_follows_receipt`
   (freshness `ts(10)`, lease `ts(999)`, `activity_revision` untouched) pin both the
   no-advance rule and that `observed_at`'s ordering/lease meaning is unchanged.
3. **Edge paths pinned by test** — `rest_observation_preserves_source_updated_time_separately_from_receipt_time`
   (request clock `999` ≫ `time.updated` `10` ⇒ freshness `10`);
   `unavailable_observation_advances_freshness_only_when_its_response_evidenced_a_time`
   (tracked route ⇒ T13c `Unavailable`, freshness frozen when the response never
   arrived); `sweep_admits_an_untracked_route_from_its_listing_time_not_from_an_observation`
   (untracked ⇒ not admitted from age-unknown evidence, and no observation exists to
   admit from). No path substitutes `now`.
4. **Both directions, both projections** — the R47 agreement test (§3) proves a
   truthful old `last_updated` ⇒ `Idle`/`visible: false` in `inventory` and absent from
   the layout's tiled set, counts consistent under their distinct populations (3 vs 2,
   asserted **unequal**), while a wait closed a minute ago is `NeedsYou` on both.
5. **Nothing else moved** — `git diff` touches no line of `inventory.counts`,
   `dto::fold_counts`, `compute_header_counts`, the visibility rule or
   `shell/reclassify.rs`; `json_stream/comparable.rs` still calls `reclassify` exactly
   once (its CONTRACT GUARANTEE, unchanged), and `json_stream/*`'s only change is inside
   `mod tests`.
6. **Live cold-start proof** — `evidence/T18-cold-start-proof.md`: read-only
   `agentgrid --json` against Ajeesh's own server, 500 admitted, **500/500
   `last_activity_at` exactly equal to the server's own `time.updated`**, 500/500
   older-than-`W` records `Idle` + `visible: false`, 0 violations, 0 `needs_you`, 0
   layout rows, before-state cited from `escalation-T18-falsified-recency.md`. The
   server had **no record within `W`** during the run, so the recent-attention positive
   control is supplied by the R47 test as acceptance 6 permits, and the report says so.
   REST reads only; no live Claude process started, signalled or killed.
7. **No regression on the reactive path or the Claude side** — `make test` green
   (811 lib tests + every integration suite, 0 failures), including reconnect resync,
   cold-start resync, selective failure isolation, the unknown display, the permission
   backstop and the Claude metadata tests.
8. **Machine untouched by policy** — `session_state/machine.rs` gains no harness
   identifier, branch or timestamp rule; the diff is the `Option` consumption, two arm
   patterns, one doc line. `metadata_observation_freshness_follows_source_time_while_lease_follows_receipt`
   pins that lease/eligibility still read `observed_at`.
9. **Specs amended in the same change** — R1.4, R3/R3.4, JSON R28/R29/R47; no new
   R-number, no new threshold; `CONTRACT` blocks (`events.rs`, `opencode/mapper.rs`,
   `claude/mapper.rs`) and `claude/DESIGN.md` in sync.
10. **`make build && make test && make clippy && make fmt`** — all clean (§7).

## 7. Verification run

| Command | Result |
|---|---|
| `cargo fmt -p dashboard` + `make fmt` | `cargo fmt --check` clean |
| `make clippy` (`--all-targets -- -D warnings`) | clean, no warnings |
| `make build` | clean |
| `make test` | **811 lib tests + all integration suites, 0 failed** |
| live `agentgrid --json`, read-only, 80 s | 500/500 per-record source-time match, 0 window violations, clean `shutdown`, exit 0 |

**Evidence provenance (conductor's query).** One transient experiment was
visible in the working tree for a few minutes *after* the reviewer's handover:
`session_state/events.rs`'s `SessionMetadataUpdated` arm temporarily restored
`Some(self.observed_at)` under a `// TEMP PRE-FIX SIMULATION` marker, used to
prove that the newly added cold-start regression assertion is genuinely
pre-fix-sensitive. **No live measurement was ever taken with it active**: it was
live only for one unit-test compile/run (which failed as intended:
`left: Timestamp(1789973977189)` = the companion's receipt instant vs
`right: Timestamp(10)` = the server's own `time.updated`), no binary was rebuilt
during it, and the live cold-start capture in `evidence/T18-cold-start-proof.md`
was produced before it existed and remains the final-state measurement. The arm
was reverted to `=> *source_updated_at`; `grep -rn "TEMP PRE-FIX"` over the
changed tree returns nothing, and the report/verification numbers above are all
from the restored revision. Recorded as the pass-1 finding in the header.

### Reproduction coverage for the reported defect

The finding's own path now has a permanent regression test that fails pre-fix:
`opencode::tests::initial_resync_admits_preexisting_session_before_sse` (cold-start
resync through the real `run_sse_loop`) drains **every** snapshot the resync
publishes and asserts each reports `info.time.updated` — verified to fail when only
the `SessionMetadataUpdated` freshness arm is reverted, with the pre-fix value being
the receipt instant. Further pre-fix-sensitive tests:
`claude::mapper_tests::transcript_metadata_companion_delivers_facts_without_substituting_receipt_time`,
`session_state::machine::tests::metadata_observation_freshness_follows_source_time_while_lease_follows_receipt`,
`…::unavailable_observation_advances_freshness_only_when_its_response_evidenced_a_time`
and the three mapper sibling-agreement pins.

## 8. Spec / documentation discipline

`skill://writing-specs` was read and applied before any spec edit, per
`docs/specs/CLAUDE.md`'s mandatory gate, together with `code-quality` and
`writing-unit-tests` for the implementation. No spec file gained an R-number or a
threshold. Spec edits *document* behaviour that already held or that v3's existing
R-text already required (R1.4 already said an external observation's freshness is its
source-authoritative update time; the new sentence only makes explicit that a
companion with no such time therefore has none to offer). The skill's
separate-validator step could not be run as written — `task` spawn is disabled for
this implementer seat (`Allowed: none`) — so the independent `luna` reviewer
(`reviewer-t18`) was asked to validate the four spec/documentation diffs as part of
its pass rather than delegating it to a `clerk` agent. That substitution is recorded
here rather than silently skipped.

**Documentation-only changes, listed explicitly** (v3 asks for these):
- `crates/dashboard/src/claude/transcript_state.rs` — `is_tracked`'s doc comment only.
- `crates/dashboard/src/claude/DESIGN.md` — prose only.
- `crates/dashboard/src/session_state/events.rs`, `opencode/mapper.rs`,
  `claude/mapper.rs` — `CONTRACT`/doc comments alongside the behaviour changes.

## 9. Deferred

None. No credible, bounded concern above the line was left unfixed, and no new
deferral was appended to `deferred.md`. (The run's pre-existing `--json` non-tty quota
hang, the T03 `$PPID` pipeline caveat and the T13c styling follow-up are already
recorded there and are untouched by this change.)

## 10. Rejected

- **A recency bound on the `ClosedNow` verdict** (the escalation's question 1b) —
  rejected by v3's premise correction: the verdict is not falsified, the *freshness*
  was; once freshness is truthful the verdict is demoted by the existing `W`. Adding a
  verdict-age rule would be a second expiry mechanism, which `must not touch` forbids.
- **Filtering admission by age** (question 1c) — rejected: enumeration stays
  unfiltered because disconnect-window closure depends on admitting every listed
  session (required behaviour 6, and the live proof shows the 500 records are still
  admitted, just truthfully `Idle`).
- **Giving the metadata companion `Some(observed_at)`** as a "harmless" second
  timestamp — rejected: that is exactly the defect, and required behaviour 2 forbids
  a metadata event advancing freshness when its source evidenced nothing.
