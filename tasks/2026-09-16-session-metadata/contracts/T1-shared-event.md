# T1 — shared: the event, the type, the reducer arm, the liveness narrowing

Authoritative design: `../design.md`. Read it. This file states only the
boundary and the evidence; the design states the behaviour and the reasons.

## Outcome owned

Phase P1 of the design, and nothing else: `CanonicalEventKind::SessionMetadataUpdated`,
the `Usage` type, the reducer arm that applies it, the `SessionSnapshot` fields,
and the rule-2 liveness narrowing.

## Ownership boundary

May write: `crates/dashboard/src/session_state/`, `crates/dashboard/src/snapshot.rs`,
and whatever mechanically must follow (struct literals in fixtures/tests).

May not write: `crates/dashboard/src/claude/`, `crates/dashboard/src/opencode/`.
Those are T2 and T3.

## Settled constraints

- Design rules 1 and 2 are non-negotiable. Rule 1 is a structural requirement,
  not a convention: the arm for this kind must be unable to write `Phase` or
  attention, not merely refrain from it.
- `ObservedField<T>` already exists and already has the right semantics. Do not
  introduce a parallel one.
- Rule 2 changes behaviour shared with the liveness-lease work this branch
  exists for. Existing lease tests are evidence about intent — if one now fails,
  that is a finding to report, not a test to edit into agreement.

## Evidence required

1. `make build && make test && make clippy && make fmt`, with output.
2. A test proving `SessionMetadataUpdated` does not renew `last_activity_at`.
3. A test proving an opencode `SessionObserved` that changes state still does.
4. A test proving the arm cannot reach `Phase`/`AttentionState`.
5. For any existing test assertion changed or removed: which one, and why.

## Escalate rather than decide

- Any change to `Usage`'s agreed field set (four fields) — including additions.
- Any existing lease/liveness assertion that rule 2 breaks.
- Anything that would require touching an adapter to make P1 compile.
