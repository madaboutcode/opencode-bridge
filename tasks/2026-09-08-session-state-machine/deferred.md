# Deferred — Session State Machine Run

## Question-tool failure and cancellation

- Scenario: Claude `AskUserQuestion` or OpenCode `question` fails or is cancelled instead of succeeding.
- Consequence: the first implementation has no capture-backed generic resolution guarantee for that path.
- Deferral assumption: successful answer is the supported initial workflow; unsupported terminal facts are not invented.
- Promotion trigger: capture an actual failure/cancellation payload or make that path release-critical in the approved delivery profile.

## Uncorrelated Claude permission resolution

- Scenario: real `PermissionRequest` has no tool ID and its captured
  `prompt_id + tool_name` identifies zero or multiple accepted open tools, so
  the adapter safely leaves it uncorrelated.
- Consequence: that uncorrelated permission wait cannot be resolved by an
  ID-bearing event and may remain during the same open turn; it retires at a
  new turn, explicit turn end, stronger correlated wait, or session end.
- Deferral assumption: unique prompt/tool matches and the correlated
  `AskUserQuestion` path are supported without a latest-tool guess.
- Promotion trigger: capture the allow and deny sequences with enough fields/order to establish a safe resolution rule.

## Concurrent human waits

- Scenario: one session emits a second human-blocking request while the first remains unresolved.
- Consequence: v1 does not represent both or define a UI precedence rule.
- Deferral assumption: no supported captured workflow currently demonstrates this case.
- Promotion trigger: an actual supported-harness capture demonstrates concurrent waits.

## Claude parallel-tool ordering

- Scenario: multiple Claude tool calls overlap and finish out of start order.
- Consequence: ID-specific reducer behavior is designed, but actual delivery ordering remains unverified.
- Deferral assumption: pure reducer tests protect ID isolation while capture evidence is absent.
- Promotion trigger: capture a parallel Claude tool run or observe an ordering defect in use.

## Uncorrelated PermissionRequest clobbers a different correlated wait

- Scenario: an uncorrelated `PermissionRequest` (no `tool_use_id`) arrives on
  a session that already has a different, ID-correlated pending wait open
  (e.g. an `AskUserQuestion` `PreToolUse` that already set
  `pending_tool_use_id`) — the uncorrelated event's write overwrites that
  slot.
- Consequence: the correlated wait loses its ID, so the matching
  `PostToolUse`/`PermissionDenied` that should clear it no longer finds
  anything to match — a permanent incorrect `NeedsYou` badge the designed
  resolution mechanism cannot clear. Distinct from deferred item 2
  (uncorrelated resolution): item 2's worst case is a stale badge until a
  lifecycle boundary; this is data corruption of a wait that was otherwise
  resolvable.
- Deferral assumption: T03's shared machine replaces `pending_tool_use_id`
  with the one-wait model and ID-keyed open-tool set, which eliminates this
  single-slot overwrite entirely — not fixed in the current `state.rs` code
  this run is about to supersede.
- Promotion trigger: if the old `state.rs` code path survives past T07.
- Source: T02 (found incidentally during decoder correction; advisor
  adjudication 2026-09-08, see `decisions.md`).

## Long-running process admission exhaustion

- Scenario: one agentgrid process retains 1,024 distinct sessions because
  removal evidence never arrives, especially from replay-less Claude hooks.
- Consequence: later sessions are rejected until a gone message frees a slot
  or the user restarts agentgrid; dismissal does not free machine state.
- Deferral assumption: ordinary scale is about eight concurrent sessions,
  agentgrid state is intentionally process-local, and silent loss of existing
  state is worse than visible rejection at the hard bound.
- Promotion trigger: observed capacity warnings, a requirement for months-long
  uninterrupted operation, or approval to add an explicit purge/stale-machine
  policy that revises the current indefinite-retention/no-eviction contract.
