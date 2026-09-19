# T11 escalation brief — credible Review Frame challenge (resync vs still-active sweep)

Written 2026-09-19 by the conductor for the advisor's disposition. The
implementer escalated per protocol (credible frame challenge → stop, no commit).

## Calibration

- Delivery profile v1 (approved 2026-09-19).
- Contract / Review Frame: T11 v3 (frame re-issued this session by the advisor;
  the v1-labelled frame it replaced still said "epoch reset").
- Gate mode: report-only (refine-loop). Passes: 2.

## Files / area in play

- `crates/dashboard/src/opencode/mod.rs` — `run_sse_loop`'s reconnect path,
  the new resync entry point, `fetch_and_commit_detail` (SSE detail lane).
- `crates/dashboard/src/opencode/mapper.rs` — `SessionFence`,
  `can_apply_sweep_route`, `sweep_snapshot`/watermark checks,
  `resync_session`, retained-fencing ownership notes.
- `docs/specs/dashboard/client.md` — R1.7 and R4 (spec sync, criterion 9).
- Tests: `crates/dashboard/src/opencode/{mod_tests,mapper_tests}.rs`.

## What the loop found

Pass 1 (independent reviewer, whole diff vs HEAD, inherited predecessor work
included) returned overall correctness `incorrect`: criteria 1, 2, 3, 4, 6, 8, 9
pass; criterion 5 partial. Two findings:

1. **A third mutating REST writer the frame's model omits.** The contract's
   serialization argument covers "REST resync completes before the new SSE
   subscription begins", and concludes that non-concurrency makes wholesale
   state replacement safe without fencing. It does not cover
   `run_reconcile_sweep`, which this task deliberately leaves running until
   T13/T14. A sweep that captures its baseline (`sweep_snapshot` +
   `can_apply_sweep_route`'s watermark comparison, mapper.rs:952-966) before the
   resync and commits after it can still pass that check and publish an older
   REST observation over the resync's newer one. Supported scenario: a turn
   finishes during an SSE disconnect; the resync publishes `ClosedNow`; the
   in-flight sweep re-publishes `OpenNow`; the session shows `Running` for up to
   the next event or sweep tick.
2. **Misattributed retained-fence owner (criterion 5).** The retained-fencing
   note attributed the whole watermark machinery to `run_reconcile_sweep`;
   `begin_detail_refresh_at`/`can_commit_detail` are used only by the SSE detail
   lane (`fetch_and_commit_detail`). As written, T13/T14 could delete the detail
   fence along with the sweep and break R4's detail-supersession guarantee.

Pass 2: both fixed and verified; CONFORMANT on all nine criteria; no residuals
above the line. No contested classification — reviewer and implementer agree.

## What the implementer did about it

- Resync now advances an **independent response generation** (without consuming
  `operation_seq`), which invalidates any sweep baseline captured before the
  resync; a regression test proves the older sweep cannot overwrite newer
  resync truth.
- Sweep-fence and SSE-detail-fence owners are now named **separately** in the
  code's retained-fencing note.
- Beyond the contract's letter: an incomplete list/message resync now retries
  before the SSE resubscription instead of subscribing over partial state (with
  a control-flow test).

Evidence: 7 reconnect/resync tests and 133 OpenCode-module tests pass locally;
`git diff --check` clean on owned paths. Workspace-wide criterion 7
(`make build && make test && make clippy && make fmt`) has not been run yet —
deliberately deferred to the conductor's integration step, and the commit is
withheld pending your verdict.

## Why it is an escalation rather than a pass

The implementer's brief (per the conductor's protocol) says a credible
Review Frame challenge stops the loop with no commit: the frame is the advisor's
artifact, not something the implementer or the conductor may amend. So a defect
that is already fixed and re-verified still arrives here, because disposing of
the *frame's* incompleteness is your call.

## Conductor's hypothesis

The loop converged — this is not a failure to converge. The open question is
judgment, not evidence: whether the fix's shape is the right disposal (an
independent generation that invalidates sweep baselines, versus e.g. having the
sweep re-check state under the same serialization point), and whether the
missing-third-writer gap in the frame model should be corrected prospectively,
since T12's sealed frame and T13/T14's drafts inherit the same
sweep-is-still-running context.

Conductor's own read, for you to test rather than endorse: the false-`Running`
window is a transient false-positive that hides nothing and self-corrects within
one sweep tick, so it is below the profile's "lost attention signal" bar; but it
does contradict "no false state" for that window, which is why it warranted a
fix rather than a deferral. The independent-generation fix looks structurally
preferable to defending on the sweep side, because it protects the resync's
state without adding a second consumer of the fencing the task is trying to
retire.

## Requested verdict

1. **Disposition of the frame challenge** — is the frame's serialization model
   the thing to amend, and is the implemented fix a sound disposal of the gap it
   left? Does T11 commit as-is once workspace-wide criterion 7 passes?
2. **Prospective frame correction** — does T12's sealed Review Frame need a
   refresh (or an explicit note) so its reviewer does not inherit the same
   incomplete "one REST writer" model? T13/T14 are undrafted; state the
   constraint they must carry.
3. **The beyond-the-letter retry behaviour** — in-scope robustness inside T11's
   owned path, or scope creep to record and stop?
4. **The deferred below-line item** (persistent per-session message-endpoint
   failure blocking the whole resync, harmless only while the sweep still runs)
   — is the recorded promotion trigger adequate for the pre-T14 decision?
