# Finding: resync falsifies recency — old sessions render as `NeedsYou`

Status: reported by Ajeesh, reproduced live by the conductor, mechanism traced by a
read-only scout. Not yet a contract. Frame ruling requested (questions at the end).

## What Ajeesh reported

"is the startup bug fixed (showing old opencode sessions?)" and, when asked to
verify, "check --json — see how many sessions it is showing those are old
sessions — not active in some time".

## Live measurements (conductor, `agentgrid --json` against the maintainer's own
opencode2 server, branch feat/invariant-rebuild-completion, HEAD d7a77f5,
debug binary, `DASHBOARD_DISABLE_QUOTA=all`)

Run A (75s):

```
emitted_at 2026-09-20T03:02:39.980Z
inventory.counts timeline over the run: 0 -> 186 -> 288 -> 375 -> 488 -> 500
admitted: projects=29 sessions=500 running=16 needs_you=484 idle=0 unknown=0
layout.counts (rendered): projects=29 sessions=129 running=9 needs_you=120 idle=0 unknown=0
```

Run B (35s sample), ages computed against the record's own `emitted_at`:

```
created_at ages of the 500 admitted sessions: >7d = 349, 1d-7d = 138, 1h-1d = 13, <1h = 0
                                               (oldest 428.6h ~ 17.9d, newest 8.1h)
reported last_activity_age_secs:               <15m = 500 / 500  (age = 1 second)
```

One entry verbatim:

```json
{"id":"opencode:ses_f8034f737ffeVwN8Ej4e7RqJKq","source":"opencode",
 "project_id":"dfa0d7dd7a9b5025","parent_id":"opencode:ses_f803ff71cffe9rkfkZx3Wx2Vrr",
 "name":"Velu-3","last_activity_at":1789873409757,"last_activity_age_secs":1,
 "created_at":1788850407627,"current_action":null,"wire_title":"Audit existing test paths",
 "model":"gpt-5.6-sol","recent_actions":[],
 "classification":{"state":"needs_you","needs_kind":"nudge","visible":true}}
```

`created_at` ≈ 2026-09-08, `last_activity_at` ≈ now, `last_activity_age_secs` = 1.
The session is 12 days old and is rendered as active-now and needing a nudge.
(Note `parent_id` is set — this is a subagent child session, admitted as a top-level row.)

## Mechanism (scout, cited)

1. Initial SSE connect runs the full resync before subscribing:
   `crates/dashboard/src/opencode/mod.rs:736-772` -> `run_reconnect_resync`
   (`mod.rs:856-928`), which enumerates via the unfiltered `client.list_sessions()`
   (`mod.rs:861`) and admits every untracked native id (`mod.rs:911-913`) — no
   running-state filter.
2. `mapper.rs::resync_session` (`1998-2036`) emits **both** `SessionObserved` and
   `SessionMetadataUpdated` for each admitted session.
3. `mapper.rs::observation_kind` (`2189-2242`) maps a finished session to
   `ObservedTurn::ClosedNow` carrying a `NeedsKind` verdict.
4. `session_state/machine.rs`: `ClosedNow -> Phase::Idle { verdict }` (`1062-1071`);
   `attention()` returns `NeedsYou` for a `Some(verdict)` (`1481-1486`), `Idle`
   otherwise (`1487-1490`).
5. **Freshness overwrite:** `machine.rs::apply` advances `state.freshness_at` for
   *any* event (`816-819`) and publishes an external observation on
   `semantic_change OR freshness_advanced` (`906-909`). That freshness becomes
   `SessionSnapshot::last_updated` (`publication.rs:520-524` ->
   `adapter_identity.rs:56`) and hence the JSON `last_activity_at`.
6. **Why the window doesn't save it:** the active-window demotion
   (`shell/reclassify.rs:125-156`) demotes anything older than `W` to `Idle`;
   `W` defaults to 15 minutes (`shell/window.rs:8`). It cannot fire, because the
   metadata event has just stamped freshness to *now*. `Idle` would be hidden
   (`json_stream/comparable.rs:212` — `visible = state != Idle`;
   `mosaic/layout.rs:64-70` gives Idle rows zero weight).

Pre-existing vs. this run: the enumerated set, the `ClosedNow`/verdict mapping and the
freshness rule all predate the run (the old sweep published through the same machine).
What the run changed is timing — the old sweep fenced each freshly-bound route's first
observation to its next pass (`mapper.rs:1863-1876`), so at startup nothing was
published until ~60s in; T13's initial resync publishes immediately. The run moved the
wrong behaviour from "after a minute" to "at t≈1s" and did not create it.

Secondary observation, same runs: the first `--json` record is an empty inventory
(0 sessions, `sequence: 1`), and the populated records then ramp 186 -> 288 -> 375 ->
488 -> 500 over ~57s, i.e. the cold-start resync admits in project-sized batches.

## Questions for the advisor

1. **Owns / doesn't own** for the fix task: which of these are in scope —
   (a) the resync must stamp the observation with the session's *own* activity time
   from the list payload instead of the receipt instant, so age is truthful;
   (b) a `NeedsKind` verdict must be bounded by the session's own recency (a nudge
   from 12 days ago is not a nudge) rather than firing unconditionally on `ClosedNow`;
   (c) long-finished sessions must not be admitted/rendered at all (an age bound at
   admission or at reclassification)? Which of these is the invariant, which is the
   symptom?
2. Does the age bound (if any) belong to the spec's attention rules (`overview.md` /
   `client.md`) — i.e. is this a spec gap that needs an R-number, or is it a bug
   against existing truthfulness rules?
3. **Gate mode**: retained-path correctness change touching the mapper, the state
   machine's freshness semantics and possibly the reclassification — refine-loop with
   a reviewer, or bare?
4. **Ordering**: does the T14 deletion or the Milestone 4a close serialize behind this,
   or may T14 land first given the sweep is already non-mutating?
5. Does this invalidate the observation window (the checkers' divergences are unaffected
   by display state, but the window's purpose is "no false state in the product")?

---

## Cause pinned at source level (added after the brief was written)

The freshness overwrite described above has a specific cause:

- `session_state/events.rs:288-297` — `CanonicalEvent::freshness_at()` returns `source_updated_at` for `SessionObserved` and `self.observed_at` for every other kind.
- `opencode/mapper.rs:1998-2036` (`resync_session`) emits two events per admitted session: the observation from `observation_kind`, which carries a truthful `source_updated_at = info.time.updated` (`mapper.rs:2237`), and a `SessionMetadataUpdated` from `metadata_kind` (`mapper.rs:2249+`), which carries no source timestamp at all.
- The metadata event therefore falls back to `observed_at` (the receipt instant, `opencode/mod.rs:1068`/`1324` = `Timestamp::now()`), and `session_state/machine.rs:816-820` advances `freshness_at` to it — overwriting the truthful value its sibling set microseconds earlier.
- `shell/reclassify.rs:125-156` demotes on `now - s.last_updated > window` (`W` = 15 min, `shell/window.rs:8`), so with a truthful `last_updated` these sessions would be demoted to `Idle` and hidden; the falsified value is the only reason they render.
- Consequence for scope: `inventory.counts`/`classification.state` keep pre-demotion state (the window demotion is render-time), so this surface would still report `needs_you` for day-old closed turns even after the freshness fix. `observation_kind` (`mapper.rs:2194-2203`) also sets a closed turn's attention to `Some(Nudge|Question)` unconditionally, with no recency bound, while `ClosedNow.status_since` (`mapper.rs:2209-2218`) carries the true old close time.
