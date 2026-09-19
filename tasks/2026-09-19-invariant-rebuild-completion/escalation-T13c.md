# T13c escalation — PROFILE CHALLENGE (advisor withheld; routed to Ajeesh)

**Status:** open, 2026-09-19. T13c is unsealed and blocked; T13 stays blocked
behind T13b (sealed) and T13c. T12 is unaffected and still in flight. No code
change is pending on this — only a product posture decision.

## Advisor's withheld verdict (verbatim, T13c frame request, 2026-09-19)

> WITHHELD — PROFILE CHALLENGE. Do not seal T13c as-is, and I will not frame the
> stated limitation as accepted. Preserving the entire prior state solves the
> documented false-Running case only by permitting the symmetric
> false-Idle/lost-attention case. T13b's retry lane bounds recovery after
> recovery, but it does not make a persistent failure bounded, and the approved
> profile says a lost attention signal is non-deferrable regardless of
> frequency. R4's "failed observation changes nothing" and the delivery profile's
> no-lost-attention bar are in genuine tension when the prior state may be Idle
> and current truth is Running.
>
> The draft's falsification coverage is one-sided: criterion 1 starts from a
> finished turn and proves no false Running. Before sealing, add the symmetric
> scenario — prior committed Idle, actual turn starts, observation unavailable —
> and require an explicit product disposition. The honest choices are: (a) Ajeesh
> materially accepts stale prior state, including possible false Idle, as the
> approved interpretation during an explicitly degraded observation; or (b)
> introduce an observable unknown/degraded session state that neither fabricates
> Running nor hides the session as ordinary Idle. Keeping conservative OpenNow is
> the third posture, but it knowingly violates R4/no-false-state and likewise
> needs material approval.
>
> This is not an implementation detail the reviewer can adjudicate and not a
> bounded limitation under delivery-profile v1. Route it to Ajeesh. After his
> choice, revise Required behavior 1–2, the known-limitation section, and
> acceptance to cover both prior-Running/actually-finished and
> prior-Idle/actually-running cases. Then return the revised contract and I will
> issue the ≤90-word Review Frame. The owns list may also need the
> presentation/state-model files if option (b) is chosen; the current
> mapper/mod-only ownership is adequate only for option (a) or (c).

## What the dispute is about

T13a (`evidence/T13a-reconnect-failure-adjudication.md`, §2-§3) established that
when a session's message observation is unavailable — `MessageFetch::Failed`
(probe error) or `NotRequested` (omitted full fetch) — the mapper today keeps the
text but treats the turn as running (`ObservedTurn::OpenNow`,
`mapper.rs:2142-2173`, `2231-2238`). So a finished session can render as
`Running` for as long as its endpoint fails.

The conductor's draft T13c
(`contracts/T13c-failed-observation-truthfulness.md`, unsealed) implemented the
advisor's earlier instruction — preserve the entire prior committed state — which
makes code match `client.md` R4's own rule ("A failed, malformed, or superseded
response changes nothing and emits no snapshot or gone message",
`docs/specs/dashboard/client.md:452-457`). The advisor then withheld: that
reading introduces the symmetric failure. If the prior state was `Idle` and the
session has actually started running, an unavailable observation now shows
`Idle` — a hidden attention need, which the delivery profile calls non-deferrable.

Both bars — "No false state" and "No lost attention signal" — are non-deferrable
in `delivery-profile.md` v1, and this is a case where they cannot both be
satisfied by either existing behavior.

## The three postures

| Posture | Behavior on an unavailable observation | Cost | Fails which bar |
|---|---|---|---|
| (a) Preserve prior state | session keeps its last committed state, possibly `Idle` | smallest; mapper/mod only | can hide a session that is actually running |
| (b) Observable unknown/degraded | session is shown as explicitly degraded/unknown | largest — state model, TUI badge, `--json` DTO, specs | neither (that is the point) |
| (c) Keep today's assume-running | finished session can show `Running` | none now | "No false state", and contradicts R4's own text |

## Question put to Ajeesh

Which posture is the approved product behavior for an unavailable observation —
with the understanding that option (a) is the literal reading of the existing
spec and option (b) is new user-visible scope. Conductor recommended (b).

## After the ruling

- (a) or (c): reseal T13c within the current mapper/mod ownership, add the
  symmetric falsification scenario, and record Ajeesh's material acceptance in
  `decisions.md` with an `APPROVAL:` heading.
- (b): re-cut T13c's owns list to include the state model, the TUI render path,
  the `--json` DTO, and the specs naming the new state; then reseal.
- Either way: the delivery profile gains an amendment note, and T13's checker
  design follows the chosen posture for classifying an unavailable observation.
