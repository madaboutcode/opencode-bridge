<!-- Freshness: written 2026-09-21 by the conductor session that gated T19 v2→v3→v4
     (session ID not available in this environment). Supersedes the 2026-09-20 handoff at
     this same path; its still-valid cargo is carried below where it still passes the
     governing test. Re-read PLAN.md's run log first — it is the authoritative record. -->

# Handoff — invariant-rebuild-completion (`/conductor` run)

## Resume command

`/conductor`, pointing at `tasks/2026-09-19-invariant-rebuild-completion/`. `PLAN.md` there is the
authoritative record (milestones, run log, next-action line);
`tmp/conductor/2026-09-19-invariant-rebuild-completion.run-state.md` is the state file.
This brief carries only what those cannot tell a fresh session.

**Endpoint:** branch `feat/invariant-rebuild-completion` at `f8fd0ae` (record commit `0b631fc`).
`main` is at `c5e5a74`, untouched — **do not merge until a milestone closes cleanly and Ajeesh
asks.** Tree dirt, deliberate and never to be staged: modified `Makefile`, untracked `dev/`,
`crates/opencode-client/examples/raw_event_tap.rs`, `tasks/2026-09-10-liveness-lease*`.

**This session's role bindings (Ajeesh named them):** implementer `deepseek-flash`, reviewer `luna`,
advisor `sol`, bookkeeper `luna`. The advisor seat is `sol` by his standing choice — wait for its
provider limit rather than substituting a weaker model. None of the agents survive the session:
respawn the advisor from `advisor-brief.md` + `delivery-profile.md` + `decisions.md` + `deferred.md`
+ this brief, and the bookkeeper from the conductor skill's bookkeeper reference.

## Ajeesh's direction (material, still in force)

- The standard to hold work to, verbatim: **"why do we still have REST polling"**, and his design
  constraint **"sse disconnected? sync+resubscribe - treat it exactly like the first time. only this
  time we have state and that state is replaced with the rest sync."** One narrow approved exception
  exists (the permission-lane backstop). Do not widen it.
- He asked, mid-session: **"is it okay to remove the claude heartbeat? claude has fewer events -
  evaluate - for eg; when the ai is generating output, there is nothing going on in the session"**
  — that question produced T17's v4/v5 amendments.
- He reported: **"little shit is showing opencode session that have had no activity in a while"** and
  later **"check log"**. That report produced T19 v3/v4.
- He invoked the **debugging skill** for that report ("use") and directed **"work with a sol
  advisor"**.
- He is starting **another workstream: a third harness adapter (`oh-my-pi`)**. Conductor's recorded
  recommendation: branch off `d055e01`/`f8fd0ae` (i.e. this branch's tip) in a **separate worktree**,
  not `main` — `main` is 87+ commits behind on the exact seam a new adapter implements against
  (canonical events, liveness basis, `reclassify`), and T17 v5 introduces the loss-detecting vs
  loss-blind **liveness-authority** distinction a third harness must declare. Spec first:
  `docs/specs/dashboard/claude.md` is the harness-spec analogue; `docs/specs/CLAUDE.md` gates it
  (`writing-specs`).
- Pre-existing ask, unchanged and still his to make: the **observation window** that permits T14 and
  T17 (commands and pass conditions below).

## What landed this session

| Item | State |
|---|---|
| **T19 v2** (`9feda68`) | OpenCode's 30-second synthetic heartbeat lane removed; `AttentionState::NeedsYou` carries the `LivenessBasis`; zero OpenCode callers left (T17's prerequisite) |
| **T19 v3** (`4041906`/contract) | Rules 1–2: REST openness must be attested, not assumed; observation-only opens expire into visible `Unknown` |
| **T19 v4** (`f8fd0ae`) | Rule 3: attestation-aware R6 rollup (`ChildRollup::merge`); typed `LatestTurnEvidence` replacing the boolean collapse; `is_open`/`is_running` deleted |
| T14 (sweep deletion) | Sealed; precondition now **T19 v4 landed**; undispatched, blocked on the window |
| T17 | Recut to **v5**; consumes T19 v4's authority/provenance model (no second promotion rule); undispatched, blocked on the window |
| Milestone 4a / 4b reviews, Milestone 6 | Not started |

Note the sequencing that is now *load-bearing*: **T19 v4 must gate before T14 dispatches** (T14
retains this classifier) and **before T17** (it consumes the same model). Milestone 4a cannot close
until T14 lands.

## Findings with no better durable home

**1. The debugging chain behind T19 v3/v4** (full detail: `escalation-T19-old-sessions-running.md`,
`decisions.md` 2026-09-21 entries). The live symptom — 16 of 500 sessions rendering as `running`,
ages 1.7–12.7 days, 9 rows — had **two** mechanisms feeding one display class:
- **Rule 1's door (11 of 16):** `resync_message_fetch` returns `NotRequested` precisely when the
  `limit=1` probe does not read *finished*, and the old `is_running(NotRequested) = true` read
  "we did not fetch" as "still running". The seeds' newest message is a **user** message, or their
  history is empty. Measured: exactly 22 `NotRequested → running=true` observations in 1000.
- **R6 promotion (5 of 16):** those five are the *parents* of the seeds. Their own observations were
  `ClosedNow` and were built, applied, and published as `Snapshot/NeedsYou` — and the display still
  said `running`, because `reclassify`'s final stage promotes a parent to `Running` copying a running
  child's `turn_started` **and live basis**, overwriting the correct verdict in the same frame. Hence
  `needs_you: 0` at every step of the record series.
- **Proven innocent by measurement, not argument:** the epoch guard (**0 `StaleTurnEpoch` drops**) and
  key churn (500 distinct ids, one stable key each). Pre-T19 the same sessions were all `idle` with
  0 visible — the old unconditional age demotion was the only thing hiding them.

**2. How to reproduce/verify any classifier change here (the method that worked).** Create a throwaway
worktree at the commit under test (`git worktree add /tmp/ag-x <sha>`), build
`cargo build -p dashboard --bin agentgrid`, run it read-only against Ajeesh's server with
`DASHBOARD_DISABLE_QUOTA=all ./target/debug/agentgrid --json > out.ndjson` for ~120 s (the resync
ramps 0→500 over ~60-90 s; take the **last** record), then assert **per record and per
parent/child edge**, never on totals. To see *why* a session is classified as it is, add temporary
`eprintln!` instrumentation in `opencode/mapper.rs` (native id → key → built kind),
`session_state/registry.rs` (what the machine received), and `session_state/machine.rs` (phase in/out,
publication, attention) — that three-point trace localized both mechanisms. **Remove the worktrees
when done** (`git worktree remove --force`), never commit the instrumentation. Post-fix measurement at
`f8fd0ae`: 500 sessions, `running 0 · idle 484 · unknown 16`, layout `running 0 · unknown 9`, all 16
former offenders `unknown`+visible, 0 of 7 edges with a running side.

**3. The window is not a proof of this class of bug — say so when T14 dispatches.** The divergence
checker compares a REST-derived observation against the reactive state **through the same mapper**, so
an interpretation bug (fabricated `OpenNow`) produces agreement on both sides: the window showed
`successful_comparisons=500 under_report=0` *while* 16 sessions were misrendered. Only its
zero-write/permission conditions are evidence; it cannot falsify classification.

**4. Agent spawn policy was broken for user-level agents and is now fixed.** The four definitions in
`~/.omp/agent/agents/` had no `spawns` field, so a spawned `deepseek-flash` implementer could not
spawn its own reviewer (`Allowed: none`). Added `spawns: "*"` to `deepseek-flash.md`, `luna.md`,
`muse.md`, `sol.md`; verified live (a probe agent spawned a `scout` child successfully). Bounded by
`task.maxRecursionDepth` (default 2). If a future implementer reports it cannot spawn, check that file
first, and remember the fix applies only to agents spawned **after** the edit.

**5. The `--json` non-tty quota hang** (`deferred.md`): without `DASHBOARD_DISABLE_QUOTA=all`, no
stdout within 12 s; with it, first record ~1.3 s. Always set it for scripted captures.

## Where T14 and T17 stop, and what unblocks them

Both are sealed, both blocked on **the same** observation window, which must be gathered on the
`f8fd0ae` build:

```
make install
agentgrid 2>/tmp/agentgrid-window.log        # normal session; TUI unaffected, both checkers log to stderr
grep 'divergence summary' /tmp/agentgrid-window.log | tail -3     # opencode checker
grep 'PID-vs-lease summary' /tmp/agentgrid-window.log | tail -3   # Claude checker
```

Permission conditions: **T14** zero `UNDER-REPORT`, at least some `successful_comparisons`, no
`UNRESOLVED` repeating for one session across passes (one `UNDER-REPORT` blocks it). **T17** adequate
comparable coverage with zero `PID_DEAD_WHILE_ATTENTION_BEARING` and zero
`RECYCLED_PID_WHILE_ATTENTION_BEARING` — and note the Claude half needs **real Claude Code sessions
with agentgrid hooks firing** during the window; a sample with zero comparable Claude sessions
permits nothing (that happened: every cell `count=0`). A 2026-09-21 sample exists at
`evidence/window-2026-09-21-sample1.{md,log}` but is **supporting evidence only** — the binary behind
it was built from a tree carrying uncommitted T19 work.

The run can also be parked permanently at Ajeesh's word: the checkers then stay as harmless read-only
observers and the timers stay in the product. Ask before spending more of his time on it.

## Carried forward (still valid)

- **Milestone 6 obligations:** (1) call out the deferred `Failed`-tool wait item (a correlated tool
  finishing `Failed` does not clear its human wait — `machine.rs:1249` clears only on `Succeeded`;
  recorded in `deferred.md`, deliberately not fixed in T19); (2) retest the standalone
  `FirstObservedOpen` display fix under the landed Invariant 4 regime; (3) the two "pre-existing"
  `tests/json_stream_state_change.rs` failures were **diagnosed this session as not currently
  reproducible** — the archived failure was a SIGINT-timing race in the `--json` shutdown loop
  (handler recreated per `select!` iteration), now pinned once
  (`evidence/m6-preexisting-json-stream-failures.md`); repair ownership is the shutdown path, not any
  task in this run.
- **Open UX question for Ajeesh, unresolved:** the ruled fix makes the 16 historical rows **visible
  `unknown`** (9 tiles) where the pre-T19 build hid them entirely. That is the advisor's intended
  "state the uncertainty, never hide it by age" outcome, and it means his dashboard now shows nine
  unknown tiles for long-dead sessions. He has not been asked to confirm he wants visibility rather
  than suppression; ask before anyone "fixes" it back to hidden.
- **A second, stale run exists** (`tasks/2026-09-18-agentgrid-e2e-certification/`, branch
  `feat/agentgrid-e2e-80-20`, last touched 09-18, parked at an escalation). Not part of this run —
  worth parking or closing explicitly rather than carrying three active lines.
- **The divergence checker's probe helper** was renamed/re-documented in T19 v4 because it referenced
  the deleted client function (it decides no turn and attests nothing); T14 deletes the checker.
- **`Window::All` carries no numeric `W`**, so the Rule 2 expiry runs in the windowed arm only —
  recorded as a disclosure in T19's gate report, not a silent widening.
- Before attributing any red test to new work, separate pre-existing from introduced (`git stash`
  or a worktree at the parent commit).
