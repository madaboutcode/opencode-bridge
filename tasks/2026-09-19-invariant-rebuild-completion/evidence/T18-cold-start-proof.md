# T18 — live cold-start proof (source-time truthfulness)

**Status:** run 2026-09-21 by the T18 implementer (`coder-t18c`), read-only, against
Ajeesh's own opencode2 server. Reproduces the finding's exact shape (cold-start
`agentgrid --json` resync over the server's unfiltered session list) and asserts
**per record**, not per total. Acceptance criterion 6 of contract v3.

**Provenance.** Every record below is the **final-state** measurement: the capture
predates the later pre-fix sensitivity experiment on `events.rs` (which was live only
for a unit-test compile/run, rebuilt no binary, and produced no live records — see the
gate report §7 and the conductor's query). No "after" record was taken with pre-fix
behaviour in the tree.

## Shape of the run

```
cargo build --workspace                     # debug binary, branch feat/invariant-rebuild-completion
DASHBOARD_DISABLE_QUOTA=all ./target/debug/agentgrid --json \
  > /tmp/t18-after.ndjson 2>/tmp/t18-after.err
# terminated with SIGTERM after 80s: 7 snapshot records + 1 shutdown record, exit 0
```

Server-side cross-check (read-only; the same endpoint the dashboard itself reads,
`opencode-client` `list_sessions`):

```
~/.opencode/bin/opencode2 pair                                 # URL + basic-auth, no mutation
curl -s -u <user>:<pass> http://127.0.0.1:49374/api/session?limit=500   # 500 sessions
```

`DASHBOARD_DISABLE_QUOTA=all` is required for a non-tty `--json` run (the
startup Keychain read blocks before the first record otherwise — recorded in
this run's `deferred.md`).

**No writes to the server.** The only HTTP the process issued was
`GET /api/session?limit=500` plus the SSE `GET /event`; no permission decision
was exercised. The two diagnostic lanes in this branch both ran
inspection-only and said so: the OpenCode divergence checker printed
`successful_comparisons=500 incomparable=0 under_report=0 over_report=0`, and
every non-empty Claude PID-vs-lease cell printed `disposition=RECORDED_ONLY`.
**No live Claude process was started, signalled or killed** — the run's Claude
side is a listen-only hook socket plus the `kill(pid, 0)` existence probe.

## Before (recorded pre-change, cited, not re-measured)

From `escalation-T18-falsified-recency.md` (conductor, 2026-09-20, HEAD `d7a77f5`,
same server, same command shape, `DASHBOARD_DISABLE_QUOTA=all`):

```
Run A: inventory.counts  projects=29 sessions=500 running=16 needs_you=484 idle=0 unknown=0
       layout.counts     projects=29 sessions=129 running=9  needs_you=120 idle=0 unknown=0
Run B: created_at ages   >7d=349  1d-7d=138  1h-1d=13  <1h=0   (oldest ~17.9d)
       last_activity_age_secs <15m for 500/500 (age = 1 second)
sample: {"id":"opencode:ses_f8034f737ffeVwN8Ej4e7RqJKq", ... "last_activity_at":1789873409757,
         "last_activity_age_secs":1, "created_at":1788850407627, ...,
         "classification":{"state":"needs_you","needs_kind":"nudge","visible":true}}
```

## After (this run)

Record timeline (`inventory.counts` → `layout.counts`), 2026-09-21T06:52:01.974Z …
06:52:26.170Z:

| seq | emitted_at | inv sessions | inv run/need/idle/unk | lay sessions | lay run/need/idle/unk |
|----|------------|--------------|----------------------|--------------|----------------------|
| 1 | 06:52:01.974Z | 0 | 0/0/0/0 | 0 | 0/0/0/0 |
| 2 | 06:52:16.019Z | 94 | 0/0/94/0 | 35 | 0/0/35/0 |
| 3 | 06:52:18.029Z | 155 | 0/0/155/0 | 51 | 0/0/51/0 |
| 4 | 06:52:20.038Z | 343 | 0/0/343/0 | 91 | 0/0/91/0 |
| 5 | 06:52:22.058Z | 431 | 0/0/431/0 | 108 | 0/0/108/0 |
| 6 | 06:52:24.094Z | 485 | 0/0/485/0 | 125 | 0/0/125/0 |
| 7 | 06:52:26.170Z | **500** | **0/0/500/0** | **129** | **0/0/129/0** |
| 8 | 06:53:20.990Z | `shutdown` record, exit 0 | | | |

Final record: `projects=29 sessions=500`. Verbatim excerpt of the finding's own
sample entry, re-read per record in the final snapshot:

```json
{"id":"opencode:ses_f8034f737ffeVwN8Ej4e7RqJKq","source":"opencode",
 "project_id":"dfa0d7dd7a9b5025","parent_id":"opencode:ses_f803ff71cffe9rkfkZx3Wx2Vrr",
 "name":"Velu-2","last_activity_at":1788850407628,"last_activity_age_secs":1123138,
 "created_at":1788850407627,"current_action":null,"wire_title":"Audit existing test paths",
 "model":"gpt-5.6-sol","recent_actions":[],
 "classification":{"state":"idle","needs_kind":null,"visible":false}}
```

`last_activity_age_secs` went `1` → `1123138` (≈13.0 days), and the record is now
`idle`, `visible: false`.

### Per-record assertions (the acceptance bar)

| # | Assertion | Result |
|---|-----------|--------|
| 1 | `last_activity_at` equals the server's own source activity time (`SessionInfo.time.updated`, exact ms) | **500/500 match, 0 mismatch, 0 not-on-server** |
| 2 | Every admitted record older than `W` (900s) is `idle` **and** `visible: false` | **500 older than W → 500 idle + invisible, 0 violations** |
| 3 | No record older than `W` appears as a current `NeedsYou` tile | **0 records within W, 0 `needs_you` anywhere** |
| 4 | Layout tiled rows carrying `state: idle` | **0** |
| 5 | Max `last_activity_age` over admitted records | **1,249,989.7 s ≈ 14.5 days** (was 1 s for all 500) |
| 6 | Records with `state: unknown` (unavailable observations) | 0 — no session's observation was unavailable during this run |

Per-record, not per-total: assertions 1 and 2 were evaluated on each of the 500
records of the final snapshot independently and the violation lists are empty.
The one arithmetic relationship that would betray a second classifier —
`inventory` minus `layout` — is exactly the nested-child population:

```
inventory sessions = 500   layout top-level sessions = 129   records with parent_id = 371
500 - 129 = 371  ✓  (the premise correction's predicted subagent-child population, confirmed live)
```

### Age distribution by `created_at` (final snapshot)

`>7d = 354`, `1d–7d = 146`, `1h–1d = 0`, `<1h = 0`. The before-run recorded
`>7d = 349`, `1d–7d = 138`, `1h–1d = 13`; the 13 records that were 1h–1d old on
2026-09-20 have crossed into `1d–7d` in the ~22 h since, and five new sessions
were created. Same server, same population shape, no fresh-activity records.

## Positive control (recent activity unaffected)

The live server had **no record within `W` during this run** — the newest
admitted record was already 1.49 days old at `emitted_at`, so a live
"genuinely recent activity still surfaces" observation is not obtainable from
this server without writing to it, which the acceptance explicitly forbids.

Per acceptance 6 ("If the server happens to have no recent record during the
run, the R47 test supplies that positive control and the report says so"), the
positive control is supplied by:

- `json_stream::change_detect::tests::r47_window_demotion_agrees_between_inventory_and_layout_projections`
  — a fixture session with a truthful old `last_updated` is `Idle`/`visible: false`
  in the inventory and absent from the layout's tiled set, **while in the same
  snapshot** a session whose wait closed a minute ago is `NeedsYou`/visible in
  both, with counts consistent under their distinct populations.
- `claude::tests::a_real_claude_session_start_drives_sequence_2_with_the_new_session_visible`
  and the R47 assertion above cover recent-ness end-to-end on both projections.

The live run's own negative direction is unaffected: `--json` emitted no
snapshot at all after the ramp (one record every 250 ms would have appeared had
a timestamp alone been treated as a change — R37).

## Verdict

**PASS.** Every historical session now reports the server's own activity time,
demotes through the existing `W` classifier to `Idle`, and stops rendering;
recent-ness is preserved by the R47 positive control; the admission set is
unchanged (500, unfiltered) and hidden rather than filtered away
(`inventory.counts.idle = 500`, all 500 records still present in `inventory`).
