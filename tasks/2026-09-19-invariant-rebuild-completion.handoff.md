<!-- Freshness: written 2026-09-20 by the conductor session that ran T18's diagnosis
     and dispatch (session ID not available in this environment). Supersedes the
     2026-09-19 handoff at this same path, whose still-valid cargo is carried below. -->

# Handoff — invariant-rebuild-completion (`/conductor` run)

## Resume command

`/conductor`, pointing at `tasks/2026-09-19-invariant-rebuild-completion/`.
`PLAN.md` there is the authoritative record (read it first: milestone list, run log
rows through **411**, next-action line). `tmp/conductor/2026-09-19-invariant-rebuild-completion.run-state.md`
is the state file. This brief adds only what those cannot tell a fresh session.

## What does NOT survive this session

- **The advisor (`sol`), `bookkeeper-2` (`deepseek-flash`), `coder-t18` and
  `reviewer-t18` are gone.** Respawn the advisor and bookkeeper per the conductor
  skill's session-start step; seed the advisor from `advisor-brief.md` +
  `delivery-profile.md` + `decisions.md` + `deferred.md`. Ajeesh's standing choice:
  **keep the advisor on `sol` and wait for its provider usage limit rather than
  substituting a weaker model.**
- **T18 was cancelled mid-flight, ungated and uncommitted.** Its work-in-progress is
  in the working tree and snapshotted at
  `tasks/2026-09-19-invariant-rebuild-completion/evidence/T18-wip-unreviewed.diff`
  (12 files, 526 lines, Makefile excluded). There is **no** `gates/T18-report.md`
  and **no** `evidence/T18-cold-start-proof.md`. Treat the snapshot as untrusted
  direction, not as reviewable work — it has had no gate and no live proof run.
- Any reasoning held only in this session's conversation is now in the run record at
  rows 407-411 (finding, cause pin, premise correction, contract v2→v3, the
  Unavailable adjudication) plus the two escalation briefs named below.

## User direction (still in force)

- Ajeesh's original complaint, still the standard to hold work to: **"why do we still
  have REST polling"**. His design constraint, verbatim: *"sse disconnected?
  sync+resubscribe - treat it exactly like the first time. only this time we have
  state and that state is replaced with the rest sync."* One narrow approved
  exception only: the permission-lane backstop (T12) — do not widen it.
- This session: he reported **"showing old opencode sessions?"**, then directed
  **"check --json - see how many sessions it is showing those are old sessions - nto
  active in some time"**. He authorized the conductor to run `agentgrid --json`
  against his live server for that diagnosis. He then asked **"is this done? what do
  you want from me"** — the answer is the one open ask below.
- Standing constraints: **no live Claude process may be started, signalled or killed
  by a task**; live probes against his own opencode2 server are read-only REST;
  **never stage** `Makefile`, `dev/`, `crates/opencode-client/examples/raw_event_tap.rs`
  (deliberately unrelated); **leave `tasks/2026-09-10-liveness-lease/` alone**;
  `tmp/` is gitignored; **do not merge to `main` until a milestone closes cleanly and
  he asks**; `make build && make test && make clippy && make fmt` must be clean.
- Milestone 4b's Claude-half deletions need **real Claude Code sessions with agentgrid
  hooks firing** during the window — no comparisons means no permission.

## The one open ask (his action, not a task)

The observation window that authorizes both remaining deletions. He was given:

```bash
make install
agentgrid 2>/tmp/agentgrid-window.log        # TUI unaffected; both checkers log to stderr
grep 'divergence summary' /tmp/agentgrid-window.log | tail -3       # opencode checker
grep 'PID-vs-lease summary' /tmp/agentgrid-window.log | tail -3     # Claude checker
```

Deletion conditions: opencode sweep → zero `UNDER-REPORT`, `successful_comparisons`
above zero, no `UNRESOLVED` repeating for one session across passes (any single
`UNDER-REPORT` blocks it). Claude lease → adequate comparable coverage, zero
`PID_DEAD_WHILE_ATTENTION_BEARING` and zero `RECYCLED_PID_WHILE_ATTENTION_BEARING`.
He was told the run can pause permanently if a window isn't practical — the checkers
then stay as harmless read-only observers and the timers stay in the product.
**T18 gates T14 regardless**, so the window is not the critical path yet.

## Where the work stands

| Item | State |
|---|---|
| T11 reconnect resync | done, gated, `d3feb84` |
| T12 permission backstop | done, gated, `713fecb` |
| T13a/T13b/T13c | done, gated, `81f6573` / `cf09ae2` / `04b0e6e` |
| T13 sweep demotion | done, gated, `8408434` (follow-up `806d2f0`) |
| T15/T16 Claude liveness | done, gated, `d1a67d5` / `98150f1` |
| **T18 source-time truthfulness** | **in flight, cancelled, ungated, contract v3 sealed** |
| T14 sweep deletion | sealed, report-only, blocked on the window **and on T18** |
| T17 Claude lease removal | sealed, report-only, blocked on the window |
| Milestone 4a / 4b review, Milestone 6 | not started |

Record commits end at **98dea41**; branch `feat/invariant-rebuild-completion`;
`main` is at `c5e5a74` (earlier run's merge, untouched since).

## T18 in detail — what the finding is, and what remains

**Defect (single root cause, pinned at source level).** Each opencode REST observation
emits two canonical events: the turn observation from `observation_kind` (which sets a
truthful `source_updated_at = info.time.updated`, `opencode/mapper.rs:2237`) and a
`SessionMetadataUpdated` from `metadata_kind` (`mapper.rs:2249+`) that carries **no
source timestamp at all**. `CanonicalEvent::freshness_at()` (`session_state/events.rs:288-297`)
therefore falls through to `observed_at` — the receipt instant (`opencode/mod.rs:1068`,
`:1324`, `:921` = `Timestamp::now()`) — and `machine.rs:816-820` advances freshness to
it, overwriting its own sibling's truthful value. That becomes
`SessionSnapshot::last_updated` (`publication.rs:520-524` → `adapter_identity.rs:56`) and
defeats the window demotion (`shell/reclassify.rs:125-156`; `W` = 15 min,
`shell/window.rs:8`). All three REST sites are affected: Detail (`mapper.rs:1798-1799`),
Sweep (`1911-1912`), `resync_session` (`2012-2013`).

**Measured, on his live server (pre-change):** 500 sessions admitted (the server's cap)
across 29 projects; 349 older than 7 days by creation time, newest 8.1h; **all 500 report
`last_activity_age_secs: 1`**; 484 classify `needs_you` with `visible: true`;
`layout.counts` = 129.

**Premise correction (conductor's error, recorded at row 409 / row 411 and in
`escalation-T18-premise-correction.md`).** The conductor first told the advisor the JSON
surface "never applies the window" and that 484 vs 129 was self-contradiction. The
reviewer falsified that: the JSON path **already** runs the one classifier
(`json_stream/comparable.rs:127` `reclassify(sessions, now, window)`, inventory built from
`reclassified` at `:129-132`, `from_observation(.., &snapshot.attention)` at `:196`,
`visible = state != Idle` at `:212`, same window at `sink.rs:225`). It showed nothing
hidden only because every `last_updated` had already been stamped to now. The count gap is
**scope**: `inventory.counts` folds all discovered records including subagent children
(`dto.rs::fold_counts`) while `layout.counts` is `compute_header_counts(&projects)` which
never touches `.subs` (`mosaic/mod.rs:273-300`) — 500 − 129 = **371 subagent children**.
The advisor withdrew its coupled-failure premise; contract v3 has **one** implementation
defect, and `json_stream/*` owns the R47 agreement test only (no behaviour change).

**Also ruled and required (row 411):** `SessionObservationUnavailable` must not stamp
receipt time as activity. Two sub-cases in `observation_kind` (owned code): `info` present
with the message fetch failed (early return at `mapper.rs:2179-2181`, reachable from the
reconnect resync at `mod.rs:895`) → must carry the response's own `info.time.updated`,
with a pinning test; `info` itself failed → v3 req 4 applies (tracked route: no freshness
advance; untracked route: no admission). The gate report's provenance trace must enumerate
**every canonical kind per emission site** with the freshness basis each takes.

**What the WIP already contains** (`evidence/T18-wip-unreviewed.diff`): `Option
source_updated_at` on `SessionMetadataUpdated`; OpenCode metadata stamped from
`info.time.updated`; Claude transcript companions passing `None`; the machine consuming
the optional freshness; `+46` lines in `json_stream/change_detect.rs`; `machine_tests.rs`
and `opencode/mapper_tests.rs` updates; `claude/DESIGN.md`, `transcript_state.rs` comment
fix; and spec amendments in `docs/specs/dashboard/client.md`, `overview.md`, and
`tasks/2026-09-18-agentgrid-json-state-stream.requirements.md`.

**What is not obviously done:** no gate report; no live cold-start proof; `change_detect.rs`'s
+46 lines are unverified against the "no `json_stream` behaviour change" rule (the R47 test
was expected, but `change_detect.rs` was not named in the owns list — check what they are);
`claude/mapper_tests.rs` is **unmodified**, so the Claude producer migration may have no
test; and the Unavailable sub-case-1 fix may not have been applied before cancellation.

**Immediate next action.** Respawn the advisor and bookkeeper, then either (a) hand the
snapshot to a fresh implementer + reviewer to finish and gate T18 against contract **v3**,
or (b) discard it and re-dispatch T18 from the sealed contract. (a) is cheaper and the
snapshot is legible; do not commit it without a gate. Then: record, and if T18 passes,
T14 follows (with the window), then Milestone 4a review, 4b review, Milestone 6.

## Agent learning with no better durable home

- **How to reproduce the measurement** (the incoming session will likely need it for
  T18's live proof): build the debug binary, run `DASHBOARD_DISABLE_QUOTA=all
  ./target/debug/agentgrid --json`, capture a few NDJSON records, and compare
  `inventory.counts` against `layout.counts` and read `last_activity_age_secs` per
  session. First record is an empty inventory; the populated records ramp
  (0 → 186 → 288 → 375 → 488 → 500) over ~57s, so wait for the plateau. Per-record ages,
  not totals, are the meaningful signal — see the scope distinction above.
- **Non-tty `--json` startup hang** (recorded in the run's `deferred.md`): without
  `DASHBOARD_DISABLE_QUOTA`, two runs produced **no stdout within 12s**; with `=all`,
  first record at ~1.3s. `quota/mod.rs:22-26` documents the blocking macOS Keychain read.
  This contradicts the json-state-stream run's deferral note that `--json` was moved off
  the quota poller.
- `--json` `schema_version` is now **3** (T13 removed sweep-freshness fields).
- The old sweep's cold-start behaviour, for anyone reading the regression history: its
  first pass only *requested admission* and deferred a new route's observation to the
  next pass (`mapper.rs:1863-1876` requires the route to exist without a baseline), so
  nothing wrong was published until ~60s in — T13's serialized initial resync publishes
  immediately, which is why this display defect moved to t≈1s. The run did not create it.

## Repository map (remaining work)

| Path | What it owns / notice |
|---|---|
| `tasks/2026-09-19-invariant-rebuild-completion/` | Run record: `PLAN.md` + run log (authoritative), `decisions.md` (append-only), `deferred.md`, `contracts/T01-T18`, `gates/`, `evidence/`, two T18 escalation briefs |
| `crates/dashboard/src/opencode/mapper.rs` | The three REST emission sites + `observation_kind`/`metadata_kind` — T18's core; `map_sweep`'s fence/baseline logic is T14's deletion target |
| `crates/dashboard/src/session_state/events.rs` | `CanonicalEvent` kinds and `freshness_at()` — the freshness contract |
| `crates/dashboard/src/session_state/machine.rs` | Consumes canonical freshness; **must not learn harness policy** (lease/eligibility read `observed_at`) |
| `crates/dashboard/src/json_stream/` | `comparable.rs` (window classifier + `visible`), `dto.rs` (`fold_counts`), `sink.rs` — already correct; T18 adds only the R47 test |
| `crates/dashboard/src/shell/reclassify.rs`, `window.rs` | The one window classifier and `W`'s default; shared with the JSON path |
| `crates/dashboard/src/mosaic/mod.rs` | `compute_header_counts` — layout counts cover top-level tiles only |
| `crates/dashboard/src/claude/` | T16's identity/probe lane and T17's lease; T18 touches only `mapper.rs`'s metadata producer (+ a comment in `transcript_state.rs`) |
| `docs/specs/dashboard/`, `tasks/2026-09-18-agentgrid-json-state-stream.requirements.md` | The specs T18 amends; `docs/specs/CLAUDE.md` requires the `writing-specs` skill before any edit |

## Carried forward from the previous handoff (still true)

- **Milestone 6 obligations, easy to miss:** (1) retest the standalone `FirstObservedOpen`
  display fix under the landed Invariant 4 regime; (2) two **pre-existing** failures in
  `crates/dashboard/tests/json_stream_state_change.rs` found at the Milestone 0→main merge
  and confirmed via `git stash` to predate this run — check them before final sign-off.
- Deliberately untouched dirt, unchanged all session: modified `Makefile`, `dev/`,
  `crates/opencode-client/examples/raw_event_tap.rs`, and several unrelated task
  directories. Leave exactly as found.
- Before attributing any red test to new work, `git stash` to separate pre-existing from
  introduced failures.
