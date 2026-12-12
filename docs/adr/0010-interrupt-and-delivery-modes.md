# ADR-0010: Interrupt is a control request to the target's integration; delivery modes are chosen so messages survive an abort

Status: accepted
Date: 2026-10-08

## Context
Both harnesses abort from the integration (F14, F16, verified). Claude's abort leaves the foreground Bash running (F14). OMP `nextTurn` messages are stranded after an abort until the next human prompt, while `steer` is delivered first (F15); an idle OMP needs `triggerTurn:true` (F13).

## Decision
Interrupt goes to the target inbox as a control request; the integration calls the harness abort and answers `completed` only after the harness reports the turn stopped, listing main, tools and native children as stopped, active or unknown (on Claude the Bash shows as still running). OMP delivery uses `steer` while busy and `triggerTurn:true` when idle; Claude uses `$.prompt.submit`. Results say when a message queued before the interrupt will precede the correction.

## Options considered
- Herdr `send-keys esc/ctrl+c`: no confirmation of what stopped; discards queued input (F40).
- Do nothing: R20 unmet.

## Consequences
Interrupt-then-correct is honest but not clean on either harness; that is reported, not hidden.

## Amendment 2026-10-09 (walking skeleton)
OMP delivery changes to `sendMessage(rendered, {deliverAs:"followUp", triggerTurn:true})` in every state, with no idle/busy branch. Evidence (`tasks/2026-10-08-agentgrid-coordination-spikes/e2e/report.md` S9, `e2e2/report.md` run G): `steer` to an idle session started no turn; `triggerTurn:true` alone sent a busy session's foreground bash to the background; followUp + triggerTurn started a turn when idle and, when busy, let the bash finish and ran the message in the next turn. An idle/busy reading (F7) is no longer needed. A followUp message sent after an OMP abort (the correction in interrupt-then-correct) has not been tested yet; F15 found `nextTurn` stranded in that case.

## Amendment 2026-10-10 (walking skeleton stage 3)
Tested (`tasks/2026-10-08-agentgrid-coordination-spikes/e2e3/report.md` check 1): an OMP session in a foreground `sleep 40` was interrupted (verdict `completed`, main idle, bash `aborted`), then a correction was sent 2.1 s and, in a second run, 150 ms later. Each time followUp + triggerTurn started a turn within 7 ms and the model answered the correction; nothing was stranded. Reason: the OMP interrupt answers `completed` only once main is idle, so the correction takes the idle path. A correction would strand only if an interrupt answered while the turn was still running, which this design does not do.
