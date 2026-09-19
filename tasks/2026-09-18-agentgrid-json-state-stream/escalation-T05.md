# Escalation — T05 (post-gate): SIGINT hang, reproducible

**Opened:** 2026-09-19, after M2 was already signed off. Not a refine-loop escalation
(T05's refine-loop passed clean, 1 pass, no residuals) — this is new evidence
surfacing after the gate, found while stress-verifying the advisor's flaky-test
follow-up from M2 sign-off. Per `stages/milestone.md`: "if a task's gate was
wrong, that's an escalation, not a quiet milestone re-review." M3 decomposition
is paused pending this adjudication.

**Files/area in play:** `crates/dashboard/src/json_stream/sink.rs` (T05,
commit `7ad4414`) — specifically `run`'s `tokio::select! { ctrl_c(), sleep(WAKE_INTERVAL) }`
loop. `crates/dashboard/tests/json_stream_state_change.rs` (also T05,
same commit) is the test that surfaces it, but I believe the test is accurately
reporting a real production defect, not a test-only artifact — see evidence below.

**Calibration:** delivery-profile.md v1.1 · T05 contract version 1 / Review
Frame "as of" contract version 1 (unchanged since gate).

**The finding:** `idling_through_a_wake_interval_with_no_change_emits_no_second_line`
(one of T05's two required process-level tests, both of which passed at gate
time) fails intermittently with "agentgrid --json did not exit within 10s of
SIGINT." This is not a slow-shutdown timeout — I confirmed the child process
is **genuinely leaked**: still running, doing nothing, minutes after the test
process gave up and moved on. Reproduced 3 times across ~14 runs of that one
test in isolation (~20% rate); the sibling positive-case test
(`a_real_claude_session_start_drives_sequence_2...`, same `sigint_and_wait_exit_zero`
helper) showed 0 failures in 5 runs, but 5 trials at a ~20% true rate has >50%
chance of showing zero failures — I don't have evidence the positive case is
actually safe, only that it's harder to trigger with this test's specific
timing profile.

**My hypothesis:** `run`'s loop calls `tokio::signal::ctrl_c()` fresh on every
iteration, inside `tokio::select!`, with a synchronous `build_turn(...)` call
between iterations (outside the `select!`, not covered by it). When the
`sleep(WAKE_INTERVAL)` branch wins a given iteration, the `ctrl_c()` future
from that iteration is dropped (tokio `select!`'s losing-branch cancellation),
and a new one isn't constructed until the loop comes back around through
`build_turn` and re-enters `select!`. If a SIGINT lands in that gap — no
`ctrl_c()` future currently exists — I believe it can be missed: the process
then has nothing left to ever wake it for a second SIGINT (the test sends
exactly one), so it loops on 2-second wake/no-op cycles forever. The idle
test's timing (SIGINT sent right at the boundary of an already-multi-cycle
idle period) hits this gap more often than the positive-case test's timing
(SIGINT sent shortly after an emit) by chance, not by a different underlying
risk. I have not proven tokio's exact internal signal-coalescing guarantee
either way — I'm reporting reproducible behavior and a plausible mechanism,
not a confirmed root cause at the tokio-internals level.

**Evidence and consequence:** if my hypothesis is right, this is a real defect
a user can hit: run `agentgrid --json`, let it idle, press Ctrl-C — roughly
1-in-5 chance (this test's observed rate; real-world rate unverified but the
mechanism doesn't depend on anything test-specific) the process never exits
and must be `kill -9`'d. That's a direct violation of R11 (SIGINT exits 0),
an acceptance criterion both T02 and T05 were gated against as met. Consequence
is annoying-not-dangerous for an interactive user (an orphaned harmless
process) but is a real reliability defect in shipped behavior, and would also
explain the pre-existing T02 gate's SIGINT test being simple/immediate rather
than idle-then-interrupt — that test's timing profile may simply never have
exercised this gap.

**Contested views:** none yet — this is the first report, not a disagreement
between agents. I have not asked anyone to re-litigate T05's original review;
I'm bringing new post-gate evidence, per the stage file's own instruction not
to quietly re-review passed work.

**Pass count:** N/A — not a refine-loop escalation. T05 passed its own loop
in 1 pass.

**What I have not done:** attempted a fix. `sink.rs` is gated, signed-off
code; M2 is signed off. I judged this needs your disposition before anyone
touches it — whether this is "correct now" (targeted fix + re-verification),
a contract-ambiguous case (T05's contract didn't anticipate this), or
something else you see that I don't.
