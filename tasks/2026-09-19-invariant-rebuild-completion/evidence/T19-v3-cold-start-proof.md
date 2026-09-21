# T19 live cold-start proof — v3 rules and the v4 rollup

**Status:** run 2026-09-21 by the T19 implementer (`coder-t19`), read-only, against Ajeesh's own
opencode2 server, on the v4 candidate. Reproduces the escalation's exact shape (cold-start
`agentgrid --json` resync over the server's unfiltered session list) and asserts **per record**,
never per total. Acceptance criteria 11 (v3) and 15 (v4) of contract v4.

**Two captures.** The v3 sections below record the run taken with Rules 1–2 in place (11 `unknown`
records, 0 `running`). The **v4 extension** at the end records the run taken with Rule 3's
attestation-aware rollup also in place — same server, same command, same session population — and
carries the per-record **and per parent/child relationship** assertions acceptance 15 requires.

**Provenance.** Measured on the final v3 binary (post-rename of the client's evidence taxonomy;
behaviourally identical to the build reviewed). The earlier capture, taken minutes before on the
same tree with only the variant *name* different, produced the same counts and the same per-record
verdicts — so no "after" record here predates a behaviour change.

## Shape of the run

```
cargo build --workspace                      # debug binary, branch feat/invariant-rebuild-completion
DASHBOARD_DISABLE_QUOTA=all gtimeout -s TERM 80 ./target/debug/agentgrid --json \
  > /tmp/t19v3final.ndjson 2>/tmp/t19v3final.err
# terminated by the timeout (exit 124) after 80s: 10 snapshot records + 1 shutdown record
```

`DASHBOARD_DISABLE_QUOTA=all` is required for a non-tty `--json` run (the startup Keychain read
blocks before the first record otherwise — recorded in this run's `deferred.md`).

**No writes to the server.** The only HTTP the process issued was `GET /api/session?limit=500` plus
the SSE `GET /event`; no permission decision was exercised. The two diagnostic lanes ran
inspection-only: the OpenCode divergence checker logged its summary, and every Claude PID-vs-lease
cell printed `disposition=RECORDED_ONLY` (**0** in the two `BLOCKS_T17` attention-bearing cells).
**No live Claude process was started, signalled or killed** — the Claude side is a listen-only hook
socket plus the `kill(pid, 0)` existence probe.

Server-side cross-check (read-only; `opencode2 pair` for credentials, then the same endpoint the
dashboard itself reads): `GET /api/session?limit=500` → **500 sessions**, matching the dashboard's
own admission set. The `--json` `schema_version` stayed **3** — the wire shape is unchanged.

## Before (recorded pre-fix, cited, not re-measured)

From `escalation-T19-old-sessions-running.md` (conductor, 2026-09-21, post-T19 build `d055e01`,
same server, same command shape):

```
inventory.counts: sessions 500 · running 16 · idle 484 · needs_you 0 · unknown 0
layout.counts:    sessions 129 · 9 rows rendered
16 running sessions: last_activity_age_secs 150 545 s (1.7 d) … 1 101 456 s (12.7 d)
                     current_action empty, needs_kind null
```

## After (this run)

Record timeline (`inventory.counts` → `layout.counts`), final record `emitted_at`
`2026-09-21T09:56:45.426Z`:

| seq | inv sessions | inv run/need/idle/unk | lay sessions | lay run/need/idle/unk |
|----|--------------|----------------------|--------------|----------------------|
| 1 | 0 | 0/0/0/0 | 0 | 0/0/0/0 |
| 2 | 0 | 0/0/0/0 | 0 | 0/0/0/0 |
| 3 | 98 | 0/0/94/4 | 37 | 0/0/35/2 |
| 4 | 144 | 0/0/136/8 | 51 | 0/0/48/3 |
| 5 | 219 | 0/0/211/8 | 78 | 0/0/74/4 |
| 6 | 306 | 0/0/297/9 | 101 | 0/0/97/4 |
| 7 | 384 | 0/0/373/11 | 116 | 0/0/112/4 |
| 8 | 432 | 0/0/421/11 | 121 | 0/0/117/4 |
| 9 | 477 | 0/0/466/11 | 123 | 0/0/119/4 |
| 10 | **500** | **0/0/489/11** | **129** | **0/0/125/4** |
| 11 | `shutdown` record, exit 124 (timeout TERM) | | | |

### Per-record assertions (the acceptance bar)

| # | Assertion | Result |
|---|-----------|--------|
| 1 | No admitted record is a current `Running` (the escalation's 16) | **0 running in every one of the 10 snapshot records** |
| 2 | Every record older than `W` (900 s) is *not* `Running` | **500/500 older than `W`; 0 running** — applies to every snapshot record |
| 3 | No `Idle` record is `visible` (the demotion direction is unchanged) | **0 `idle`+visible anywhere** |
| 4 | Every `unknown` record is `visible` (never hidden by age) | **0 `unknown`+invisible anywhere** |
| 5 | Tiled rows carrying `state: running` | **0** |
| 6 | Records with `state: unknown`, and whether they are tiled | **11 admitted, 4 tiled — all visible** |
| 7 | Max / min `last_activity_age` over admitted records | **1 261 048.5 s ≈ 14.6 d** / **140 199.8 s ≈ 1.6 d** |
| 8 | Fresh records (within `W`) | **0** — this server had none during the run (see positive control) |
| 9 | The escalation's own sample record (`ses_f8034f737ffeVwN8Ej4e7RqJKq`) | was `running`; now `idle`, `visible: false`, age ≈ 13.1 d |

Assertions 1–4 were evaluated on **each** record of **each** snapshot independently; the violation
lists are empty. No count-equality between `inventory.counts` and `layout.counts` is asserted — the
populations differ by the nested-subagent set (500 admitted vs 129 top-level), as T18 recorded.

### Why each of the 11 `unknown` records is unknown (per record, from the server)

Each row: the record's own age, and the server's own newest message for that session (read-only
`GET /api/session/{id}/message?limit=1`):

| session | age (d) | server's newest message | which rule makes it unknown |
|---|---|---|---|
| `ses_f45ae0a9fffe6lt64GbF3wkX2I` | 1.8 | (none) | Rule 1 — an absent history attests nothing |
| `ses_f7e5bcb98ffeKPMQk2E9z8cVU8` | 12.8 | (none) | Rule 1 — absent |
| `ses_f4c63275dffeclecphBQuQwFgV` | 3.1 | `user` | Rule 1 — an unanswered request says nothing about a running turn |
| `ses_f5f702259ffeRyO2QxD7IOnVOz` | 6.8 | `user` | Rule 1 |
| `ses_f5f7d7d0fffeh6Df5BH1CWLPDL` | 6.8 | `user` | Rule 1 |
| `ses_f4f7356c1ffecxsXaeX13sdaLd` | 3.7 | `user` | Rule 1 |
| `ses_f5f7d7d10ffeYmMuqISBKilJNn` | 6.8 | `user` | Rule 1 |
| `ses_f570a9f9bffecQnzAUyMftiVNU` | 5.1 | `compaction` | Rule 1 — a non-assistant kind attests nothing |
| `ses_f7b495b9cffengS3xfX29VspF8` | 12.2 | `assistant` (no `finish`/`error`) | Rule 2 — the wire *does* attest open work, but that reading is 12 days outside `W` and nothing newer attests it |
| `ses_f45d84a26ffek6z6wlIhBP5Fgr` | 1.8 | `assistant` (unfinished) | Rule 2 |
| `ses_f7d985ef0ffeRPqpreqOhhyr9f` | 12.6 | `assistant` (unfinished) | Rule 2 |

Both rules are therefore exercised by real records on the live server: **8 by Rule 1** (no reading
attests openness in the first place) and **3 by Rule 2** (the reading attested it once, and has
outlived its evidence). Each is shown as unknown and **visible**, never hidden as `idle` and never
claimed as `running`.

## Positive control (a genuinely running turn still displays as running)

This server had **no record within `W`** during the run (min age 1.6 d), so a live "genuinely
running session still surfaces" observation is not obtainable without writing to the server, which
the acceptance forbids — the same limitation T18 recorded.

The positive control is therefore supplied, and named as such:

- `opencode_client::opencode::tests::latest_turn_evidence_reports_a_streaming_assistant_message_as_unfinished`
  — a newest assistant message with no terminal mark is `UnfinishedAssistant`.
- `opencode::mapper::tests::detail_reports_open_for_unfinished_assistant_evidence` and
  `rest_turn_decision_taxonomy_never_assumes_openness` — that reading is the one that maps to
  `ObservedTurn::OpenNow`, with every other reading mapping to the unavailable outcome.
- `shell::reclassify::lease_tests::event_attested_turn_stays_running_past_the_window_until_a_terminal_closes_it`
  — such a turn displays as `running`/visible on both projections, including beyond `W`, and drops
  to `idle`/invisible only once its terminal arrives.
- `shell::reclassify::lease_tests::observation_only_open_becomes_visible_unknown_past_the_window_on_both_projections`
  and `opencode::tests::resync_says_open_stays_visible_and_expires_into_unknown` — the observation-only
  variant stays visible as `running` inside `W` and becomes visible `unknown` past it.

Server-side corroboration that the live population simply had no such session: the three records
whose newest message *is* unfinished assistant work are all weeks old (Table above), so Rule 2 —
not Rule 1 — is what makes them unknown, and none of them is a live turn.

## Verdict

**PASS.** The 16 sessions the escalation caught rendering as `running` are now either `idle` and
invisible (their newest evidence is terminal work) or — for the 11 whose turn state genuinely cannot
be established, or whose only open reading has outlived `W` — the explicit, visible `unknown` state.
No record is a current `Running`, nothing is hidden by age, the admission set is unchanged (500,
unfiltered), and the `--json` wire shape is unchanged (`schema_version` 3).

---

# v4 extension — Rule 3 (attestation-aware rollup)

Same server, same command (`DASHBOARD_DISABLE_QUOTA=all gtimeout -s TERM 80 ./target/debug/agentgrid
--json`), final record `emitted_at` `2026-09-21T10:07:24.561Z`, with Rule 3 implemented.

```
inventory.counts: sessions 500 · running 0 · idle 484 · needs_you 0 · unknown 16
layout.counts:    sessions 129 · running 0 · idle 120 · needs_you 0 · unknown 9
```

The 16 non-`idle` rows are exactly **the escalation's 16**: the **11 seed children** (Rules 1–2) plus
the **5 parents** R6 had promoted to `Running` (Rule 3). All 16 are non-`Running`; every one of the
16 is the visible `unknown` state, and none is hidden as `idle`.

### Per-record assertions

| # | Assertion | Result |
|---|-----------|--------|
| 1 | No admitted record is a current `Running` | **0 of 500** in the final record (and 0 in every earlier snapshot record of the run) |
| 2 | The 11 seed children are not current `Running` | **11/11 `unknown`, all `visible: true`, none a parent** |
| 3 | The 5 promoted parents are not current `Running` | **5/5 `unknown`, all `visible: true`** |
| 4 | Every `unknown` record is `visible` | **0 `unknown`+invisible** |
| 5 | No `Idle` record is `visible` | **0 `idle`+visible** |
| 6 | Tiled rows with `state: running` | **0** |
| 7 | Tiled `unknown` rows | **9** (the 11 seeds and 5 parents include nested children that tile under a parent, so the tiled count is lower by construction) |

### Per parent/child relationship assertions

Every parent/child edge in the final snapshot was checked individually:

| Assertion | Result |
|---|---|
| Parent/child edges in the admitted set | **366** |
| Edges with a `running` side (parent **or** child) | **0** |
| Parents present in the snapshot whose own state is `running` | **0** (57 parents: 52 `idle`, 5 `unknown`) |
| Parents that rolled uncertainty up from a child | **5** — each one exactly the escalation's promoted rows |

The five rolled-up parents, each with the child/children it inherited uncertainty from, and each
parent's **own** newest message read from the server (proving the parent has no open turn of its own
— its rollup is the child's uncertainty, never an upgraded `Running`):

| parent | own state | own newest message | unknown children it rolled up |
|---|---|---|---|
| `ses_f7dd1b5b6ffekaZxSN86s8IK3B` | `unknown`, visible | `assistant` (terminal) | `ses_f7d985ef0ffeRPqpreqOhhyr9f` |
| `ses_f578bd5f6ffetduI1wRB9JLJ7s` | `unknown`, visible | `assistant` (terminal) | `ses_f570a9f9bffecQnzAUyMftiVNU` |
| `ses_f502af7bbffewaUSO0AVLeRGgl` | `unknown`, visible | `assistant` (terminal) | `ses_f4f7356c1ffecxsXaeX13sdaLd` |
| `ses_f7d74057bffewm7EEw2hDKDnEU` | `unknown`, visible | `assistant` (terminal) | `ses_f7b495b9cffengS3xfX29VspF8` |
| `ses_f5fd3c690ffeRJEGJ2svOc4SAu` | `unknown`, visible | `assistant` (terminal) | `ses_f5f7d7d0fffeh6Df5BH1CWLPDL`, `ses_f5f7d7d10ffeYmMuqISBKilJNn`, `ses_f5f702259ffeRyO2QxD7IOnVOz` |

Read as the Rule 3 invariant requires: each parent's own evidence says **closed** and its children's
evidence says **unknown**, so the parent rolls up **`Unknown`** — the only direction that does not
strengthen certainty. Under the v2 build these same five rows were promoted to `Running` and
rendered as current, which is the escalation's second half.

### Positive control

Unchanged from the v3 section: this server had no record within `W` during either run (min age
1.6 d), so no live "genuinely running session" existed to observe. The positive control is the unit
suite named in the section above, including the new Rule 3 directions
(`rollup_promotes_running_from_a_currently_running_child`,
`rollup_prefers_a_truthful_running_child_over_an_uncertain_one`, and
`event_attested_turn_stays_running_past_the_window_until_a_terminal_closes_it`).

## Verdict (v4)

**PASS.** With Rule 3 in place, the same live server shows **0 running** and **0 edges with a running
side**, the 11 seeds are visible `unknown`, and the 5 previously-promoted parents roll up to visible
`unknown` instead of `Running` — per record and per parent/child relationship, not as a bare total.
The admission set is unchanged (500), nothing is hidden by age, and the wire shape is unchanged
(`schema_version` 3).
