# Liveness-lease invariant rebuild — handoff

Provenance: recovered from Claude session `52e581cb-f472-4472-a498-f3db2916c162` (2026-09-14). No prior handoff exists for this rework.

## User direction

- "Find out where we are — the last change was a clusterfuck that ran for a day and did bad design. I have some design work done (just in design/plan/spec docs) — can't remember where — but that is supposed to be the new design. The current one is just a clusterfuck that uses timing and timeouts and is not very good — instead I had a new design based on detailing out the constraints."
- Correction, close to user's words: "wtf are you doing? I have only used the workspace-manager skill for worktrees — it is either in the current folder or in a workspace." Do not go hunting the filesystem root or outside the repo for the design docs.
- Decision requested: "use an /advisor opus agent — discuss and figure out the efficient way to implement the new design — reset to the state before the full day run? work on top of it or rebuild complete event processing portion of the project?"
- Pending at endpoint: the advisor's full verdict was relayed and the agent asked whether to (a) run the three fact-checks first or (b) discard T03's uncommitted diff first. User interrupted before answering. That choice is the immediate next action.

## What the session established

**Current HEAD is the timer design (Design A).** Branch `feat/liveness-lease`, HEAD `40a1d97`, with Design A commits `71e8f28`→`40a1d97`. Built on timers throughout: 45-min `MAX_LIFETIME` leases, 5s tombstone TTL, silence-timeout resync, 30s heartbeat loop, 60s reconcile sweep, render-time Stale/Idle demotion. `tasks/2026-09-10-liveness-lease/PLAN.md` / `decisions.md` show multiple re-cuts; `deferred.md` carries acknowledged data-model imprecisions the run chose to live with.

**The constraint-based replacement (Design B) already exists, uncommitted, untracked.** Found in-repo, not referenced by the day-long run:

- `tmp/state-tracking-invariants-design.md` — the new design. Four structural invariants replacing timers: (1) containment — `open_tools` exists only inside a `Running` variant so turn-close structurally drops orphans; (2) monotonic epoch — reject stale-epoch events instead of tombstones; (3) authoritative REST replacement — a `ClosedNow` REST observation clears `open_tools` outright (reverses `docs/specs/dashboard/client.md` R4 rule that forbade this); (4) reactive transport liveness — delete heartbeat/sweep, `Running` is display truth, reconnect does a REST handshake against `GET /api/session/active`.
- `tmp/opencode-vs-dashboard-resync-analysis.md` — evidence trail for invariant 3. Claims reverse-engineering of the `opencode2` binary shows it does `s.tools.clear()` plus full REST rebuild on reconnect, and pins the dashboard bug on the R4 rule.

**Advisor verdict (Opus, persistent, briefed on both docs plus PLAN/decisions/deferred): option (c), bounded — not full reset, not layered patch, not full rewrite.**

1. Invariant 1 (containment via enum) is unambiguously right; Design A's lease/tombstone/demotion machinery is scaffolding around orphan residue that should be unrepresentable.
2. Reject (a) full reset to `3d2d7b1`: would discard working reducer dispatch logic and the `Fence`/watermark fencing that Design B itself leans on, for no gain on a squash-merged feature branch.
3. Reject (b) incremental layering: the enum replaces the flat struct's fields outright; layering means two data models side by side, i.e. two refactors for one.
4. Scope of (c) is the state-model layer and direct dependents only, not transport: `session_state/machine.rs` (struct→enum, retarget, delete lease machinery), `opencode/mapper.rs` (`accept_sse` + `heartbeat_tick` drive new model; existing `Fence`/watermark stays — sequence-level, orthogonal), `claude/mod.rs` (drive new model, delete heartbeat loop), `session_state/publication.rs` + `session_state/registry.rs`, shell render layer (`shell/reclassify.rs`, `shell/live.rs`, `shell/app.rs` — demotion simplifies), `snapshot.rs` (`LivenessBasis`, `AttentionState::Running` payload, `Category`). SSE framing, REST client, hook listener, health reporting untouched.
5. Start from current HEAD, keep all 4 Design A commits as dead code the new implementation overwrites. Discard T03's uncommitted work — advisor judged it inert (gate report proved the mechanism unwired) and replaced, not fixable.
6. Process at solo-dev scale: one implementer, one review pass, handful of commits. Advisor called Design A's multi-milestone/escalation/bookkeeper overhead a failure independent of the timer architecture.

## Three unverified assumptions — check before coding (~30 min, not a spike)

These are advisor-flagged gaps in the `tmp/` doc, not yet investigated:

1. **Epoch implementability / necessity (Invariant 2).** Does any Claude hook payload carry an epoch/turn-identifier/sequence field to reject on? If not, epoch rejection is unimplementable on the Claude side. Separately: once containment holds, a stale `ToolStarted` arriving after `TurnEnded` has no `Running` variant to write to — epoch may be defense-in-depth rather than load-bearing. Needs a conscious call.
2. **`GET /api/session/active` reality (Invariant 4).** Does the endpoint exist on the opencode server, return the claimed active-only shape in claimed latency, and is it reachable from the existing `opencode-client` crate? If not, the opencode side falls back to the existing sweep.
3. **Claude `$PPID` semantics (Invariant 3).** Does the hook's `$PPID` reliably identify the Claude process, or a shell/tmux intermediary? If the latter outlives Claude, `kill(pid,0)` says "alive" indefinitely — same failure shape as the timeout, but unbounded instead of 45-minute-bounded. May need to be a fast-but-fallible optimization with a short backstop timeout rather than the sole signal.

Advisor's prescribed next artifact after the answers: one-page design contract — new `SessionState` enum variants, transition table, and the three answers — for advisor review before implementation.

## Repository map (read order for the receiver)

- `tmp/state-tracking-invariants-design.md` — owns the target design; start here.
- `tmp/opencode-vs-dashboard-resync-analysis.md` — owns the invariant-3 evidence; read second.
- `tasks/2026-09-10-liveness-lease/PLAN.md`, `decisions.md`, `deferred.md` — own what Design A built and why the advisor rejected it; skim for failure modes, do not build on them.
- `tasks/2026-09-10-liveness-lease/gates/T03-report.md` — owns the "T03 mechanism is inert" claim behind the discard recommendation.
- `crates/dashboard/src/session_state/machine.rs` + `machine_tests.rs` — primary surgical target.
- `crates/dashboard/src/opencode/mapper.rs` + `mapper_tests.rs` — secondary target; preserve `Fence`/watermark logic.
- Uncommitted working tree (T03 residue, per `git status`/`git diff --stat` at handoff time): the four code files above plus `tasks/2026-09-10-liveness-lease/decisions.md` and `deferred.md`. No stash entries.

## Endpoint and resume

- Endpoint: session ended by user interrupt (`[Request interrupted by user]`) immediately after the full verdict relay. Nothing was discarded, reset, or fact-checked. Working tree still holds T03's uncommitted diff on top of `40a1d97`.
- Immediate next action (user's call): either (1) discard T03 residue (`git checkout --` the files above) then run the three fact-checks (hook payload fields, `GET /api/session/active` existence/shape, `$PPID` semantics), or (2) run the fact-checks first. Advisor recommended discard-then-investigate-then-one-page-contract.
- Watch-out: do not treat the relayed advisor messages as user approval for anything, and do not reset history to `3d2d7b1` — the verdict explicitly rejects that.

*Freshness: 2026-09-14, from session `52e581cb` (abandoned, interrupted).*
