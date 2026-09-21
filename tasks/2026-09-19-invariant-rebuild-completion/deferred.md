## T03 shell-pipeline $PPID caveat — retest trigger

**Scenario:** T03's live `$PPID` test (evidence/T03-ppid-live-test.md) confirmed `$PPID` in a Claude Code hook payload resolves directly to the Claude process itself when the hook command is a single simple command — true of every hook definition in this codebase today. A hook command written as a shell pipeline was not tested and would force a persistent forked shell as the intermediary.

**Consequence:** If a future hook command is ever written as a shell pipeline, Milestone 4b's `kill(pid, 0)` liveness check would test the wrong process (the forked shell, not Claude) — silently wrong liveness reporting, not a crash.

**Assumption:** No hook command in this codebase is a shell pipeline today (verified as part of T03). Milestone 4b proceeds as designed on this assumption.

**Promotion trigger:** If a Claude hook command is ever written as a shell pipeline, retest `$PPID` resolution before trusting `kill(pid, 0)` against it.

## T11 reconnect resync — persistent per-session REST failure

- **Scenario:** One session's message-history endpoint fails persistently while
  session listing and SSE remain healthy. **Consequence:** reconnect resync
  retries as a whole and withholds SSE for every session; the still-active
  periodic sweep preserves state truth at T11, but deleting that sweep would
  turn this into a lost-attention risk. **Assumption:** opencode2's documented
  session message endpoint recovers; persistent selective failure has not been
  observed. **Promotion trigger (corrected by the advisor's T11 escalation
  disposition, 2026-09-19 — T13, not T14, is the danger boundary):** T13 must
  not begin, and the sweep must not be demoted, until this item is adjudicated:
  either persistent selective message-fetch failure is shown to lie outside the
  supported server contract — with that assumption and a rollback trigger
  recorded — or reconnect failure handling changes so one bad session cannot
  indefinitely suppress every session's live attention signals. Any repeated
  selective message-fetch failure or under-reporting divergence observed earlier
  reopens the whole-resync retry policy immediately. **Source task:** T11.

**Promoted 2026-09-19 (trigger fired, T13a):** documentation neither permits nor excludes the failure (`evidence/T13a-reconnect-failure-adjudication.md` §1 — "undetermined by documentation"), and the landed code withholds the single global SSE subscription for every session when any one session's message fetch errors (`crates/dashboard/src/opencode/mod.rs:443-469`, `527-605`). Promoted to T13b (selective reconnect-resync failure isolation), which must land before T13. Proceeding to T13 without it would require explicit maintainer acceptance of an undocumented lost-attention risk, not an "endpoint recovers" assumption.

## T13c unknown-card emphasis — cosmetic follow-up

- **Scenario:** An unavailable-observation card has `age_secs == 0` internally
  while its displayed age is withheld, so the `unknown` state block may retain
  bold freshness styling. **Consequence:** the marker remains explicit and
  truthful, but its dim styling is less visually restrained than intended.
  **Assumption:** typography does not obscure the distinct `unknown` word,
  glyph, or unavailable detail line for the supported terminal sizes.
  **Promotion trigger:** a visual review shows the bold treatment makes
  `unknown` resemble a confirmed active state. **Source task:** T13c.

## T13 divergence checker — logging binding not fd-captured

**Deferred (from gates/T13-report.md, 2026-09-19):** The single production `eprint!("{}", …)` binding is inspection-only, not fd-captured, so an extra `println!` added alongside the sink write would not be caught — the emitters themselves are enforced. This is below the line; no further review round is opened.

**Source task:** T13.

## agentgrid --json startup hang without DASHBOARD_DISABLE_QUOTA — live defect

- **Scenario:** `agentgrid --json` on a non-tty with `DASHBOARD_DISABLE_QUOTA` unset produced **no stdout at all within 12s** on two runs; with `DASHBOARD_DISABLE_QUOTA=all` its first record appeared at ~1.3s on three runs. **Consequence:** a scripted/CI `--json` consumer can hang before the first record; this contradicts the earlier json-state-stream run's deferral note claiming `--json` was moved off the quota poller and is unaffected — `quota/mod.rs:22-26` documents the blocking Keychain read. **Assumption:** unrelated to T18's timestamp truthfulness; the live proof in T18's acceptance sets the env var explicitly. **Promotion trigger:** any consumer hitting the hang without the env var, or the next run that touches `main.rs`'s startup path. **Source task:** T18 (found while reproducing the T18 finding; not in T18's scope).

## A correlated tool finishing `Failed` does not clear its human wait — unresolved truthfulness concern

- **Scenario:** a human wait correlated to a tool (`related_tool`) where that tool finishes with
  `Failed`. `on_tool_finished` (`session_state/machine.rs:1239-1253`) clears the wait only when
  `outcome == Succeeded` and the id matches (`:1249-1253`), so the wait and the resulting
  `NeedsYou` badge persist while the turn stays open — and with an untimed (OpenCode) admission
  the turn fact never expires. **Consequence:** a `NeedsYou` whose underlying tool is already gone
  can remain on screen; under T19 v2's amended rule it also inherits the open-turn liveness basis,
  so `W` will no longer demote it. **Assumption:** failure of the tool does not prove the human
  request was resolved — the wait may still be genuinely outstanding, and changing the clearing
  rule could itself lose attention. This is **pre-existing**, not introduced by T19: the removed
  heartbeat preserved the same behaviour. **Promotion trigger:** spec or harness evidence that a
  failed correlated tool terminates its human request, or a live stale-permission observation.
  **Must be called out at Milestone 6.** Deliberately **not** fixed in T19 (the advisor ruled the
  lifecycle correction out of scope — option 1 preserves the old heartbeat eligibility semantics).
  **Source:** T19 escalation, `escalation-T19.md`; inventory `evidence/T19-needsyou-inventory.md` §D.

## T19 `Failed`-tool wait is not resolved — lifecycle follow-up

- **Scenario:** A correlated human-wait's tool finishes `Failed` while the wait
  and/or the turn persist — `session_state::machine.rs`'s `on_tool_finished`
  clears the active wait only on `ToolOutcome::Succeeded`
  (`crates/dashboard/src/session_state/machine.rs:1249`), so the `NeedsYou`
  badge can outlive the request that produced it. **Consequence:** a possibly
  stale `NeedsYou` can remain, and since T19's amended `W` rule keeps a
  `NeedsYou` visible for as long as its carried liveness basis still
  categorizes it live, a *live* open turn behind a doomed wait stays on screen
  where `W` would previously have aged it out. **Assumption:** a failed tool
  does not prove the human request resolved — treating the failure as a
  resolution would risk losing attention, which is why the advisor ruled the
  lifecycle correction must not be folded into T19. **Promotion trigger:**
  spec or harness evidence that a failure terminates the request, or a live
  stale-permission observation. Must be called out at Milestone 6; it does not
  block T19. **Source task:** T19.

## T21 show-all (`a`) still renders `unknown` at any age

- **Scenario:** Ajeesh presses `a` (`R8`'s show-all). `shell::reclassify` treats `Window::All` as
  "every session counts as active regardless of age" and reclassifies nothing, so a days-old session
  whose current turn cannot be attested still renders as a visible `unknown` tile. **Consequence:**
  the unbounded-`unknown` clutter T21 removed from the default window is still reachable in show-all
  mode. **Assumption:** show-all is an explicit "show everything at face value" override (`R8`,
  pinned by the pre-existing `show_all_never_reclassifies_anything_regardless_of_age` test), and the
  approved amendment is phrased over the active window `W` — which `All` makes effectively unbounded,
  so nothing is "outside `W`" there and the amendment's premise never holds; bounding `All` too would
  have been a widening of the approved posture, which the contract forbids. **Promotion trigger:**
  show-all becoming a routine mode, or a live observation of stale `unknown` tiles there being read
  as current activity. **Source task:** T21.
