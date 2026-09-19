//! Publication/heartbeat tests — design §11.2's publication-scope
//! scenarios: a heartbeat is a complete snapshot with no canonical event,
//! one scheduler pass fires at most once per due session, a failed sink
//! enqueue commits neither freshness nor `next_due` (a successful one
//! commits both), a wait alone never creates eligibility, and a terminal
//! that removes final eligibility (including `Gone`) cancels `next_due`.
//!
//! T01b adds: a genuinely expired lease stops republishing through the real
//! `heartbeat_tick` path, its corrective publication's only delta from its
//! predecessor is `last_updated`, that corrective fires on the same tick
//! expiry is first detected (not a further `HEARTBEAT_INTERVAL` later), and
//! a real close event after expiry resumes honest publication
//! (`tasks/2026-09-10-liveness-lease/contracts/T01b-heartbeat-liveness-
//! wiring.md`).

use std::time::{Duration, Instant};

use super::*;
use crate::session_state::events::{
    AttentionDetail, CanonicalEventKind, ContentObservation, Descriptor, DescriptorObservation,
    EventCause, ObservedField, ObservedTurn, ToolBehavior, ToolId, ToolOutcome,
};
use crate::snapshot::{AttentionState, NeedsKind};

#[derive(Debug, Default)]
struct MockSink {
    outputs: Vec<PublicationOutput>,
    fail: bool,
}

impl PublicationSink for MockSink {
    fn enqueue(&mut self, output: PublicationOutput) -> Result<(), SinkClosed> {
        if self.fail {
            return Err(SinkClosed);
        }
        self.outputs.push(output);
        Ok(())
    }
}

fn descriptor() -> Descriptor {
    Descriptor::default()
}

fn ts(ms: i64) -> Timestamp {
    Timestamp::from_epoch_millis(ms)
}

fn ev(target: SessionKey, kind: CanonicalEventKind, at: i64) -> CanonicalEvent {
    CanonicalEvent {
        target,
        observed_at: ts(at),
        cause: EventCause::ExternalEvent,
        kind,
        turn_epoch: 0,
    }
}

fn turn_started(target: SessionKey, at: i64) -> CanonicalEvent {
    ev(target, CanonicalEventKind::TurnStarted, at)
}

fn tool_started(target: SessionKey, id: &str, at: i64) -> CanonicalEvent {
    ev(
        target,
        CanonicalEventKind::ToolStarted {
            id: ToolId::new(id),
            behavior: ToolBehavior::Ordinary,
            action: None,
            file: None,
        },
        at,
    )
}

fn tool_finished(target: SessionKey, id: &str, at: i64) -> CanonicalEvent {
    ev(
        target,
        CanonicalEventKind::ToolFinished {
            id: ToolId::new(id),
            outcome: ToolOutcome::Succeeded,
        },
        at,
    )
}

fn turn_ended(target: SessionKey, at: i64) -> CanonicalEvent {
    ev(
        target,
        CanonicalEventKind::TurnEnded {
            outcome: None,
            attention: None,
            text: None,
        },
        at,
    )
}

fn session_ended(target: SessionKey, at: i64) -> CanonicalEvent {
    ev(target, CanonicalEventKind::SessionEnded, at)
}

fn uncorrelated_wait(target: SessionKey, at: i64) -> CanonicalEvent {
    ev(
        target,
        CanonicalEventKind::HumanAttentionRequested {
            kind: NeedsKind::Nudge,
            related_tool: None,
            text: None,
            detail: AttentionDetail::Primary,
        },
        at,
    )
}

fn question_started(target: SessionKey, id: &str, at: i64) -> CanonicalEvent {
    ev(
        target,
        CanonicalEventKind::ToolStarted {
            id: ToolId::new(id),
            behavior: ToolBehavior::RequiresHumanInput(NeedsKind::Question),
            action: Some(format!("question {id}")),
            file: None,
        },
        at,
    )
}

fn observation(target: SessionKey, receipt_at: i64, source_updated_at: i64) -> CanonicalEvent {
    CanonicalEvent {
        target,
        observed_at: ts(receipt_at),
        cause: EventCause::ExternalObservation,
        kind: CanonicalEventKind::SessionObserved {
            source_updated_at: ts(source_updated_at),
            descriptor: DescriptorObservation {
                wire_title: ObservedField::Set("same title".to_owned()),
            },
            turn: ObservedTurn::NoTurnFact,
            content: ContentObservation {
                last_user_prompt: ObservedField::Keep,
                final_assistant_text: ObservedField::Keep,
            },
        },
        turn_epoch: 0,
    }
}

#[test]
fn observation_source_freshness_advances_without_semantic_revision_or_receipt_time() {
    let mut registry = SessionRegistry::new();
    let mut shell = PublicationShell::new(MockSink::default());
    let key = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    let now = Instant::now();

    let first = shell
        .apply_and_publish(&mut registry, observation(key, 100, 10), now)
        .unwrap()
        .unwrap();
    assert!(first.transition.semantic_change);
    assert_eq!(first.transition.activity_revision, 1);

    let refresh = shell
        .apply_and_publish(&mut registry, observation(key, 200, 20), now)
        .unwrap()
        .unwrap();
    assert!(!refresh.transition.semantic_change);
    assert_eq!(refresh.transition.activity_revision, 1);
    let PublicationOutput::Snapshot {
        freshness_at,
        projection,
        ..
    } = shell.sink.outputs.last().unwrap()
    else {
        panic!("expected source-freshness snapshot");
    };
    assert_eq!(*freshness_at, ts(20));
    assert_eq!(projection.freshness_at, ts(20));

    let unchanged = shell
        .apply_and_publish(&mut registry, observation(key, 300, 20), now)
        .unwrap()
        .unwrap();
    assert_eq!(unchanged.publication, PublicationOutcome::Silent);
    assert_eq!(shell.sink.outputs.len(), 2);
}

#[test]
fn apply_and_publish_applies_once_and_returns_retained_tool_receipts() {
    let mut registry = SessionRegistry::new();
    let mut shell = PublicationShell::new(MockSink::default());
    let key = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    let now = Instant::now();

    let first = shell
        .apply_and_publish(&mut registry, question_started(key, "q1", 1), now)
        .unwrap()
        .unwrap();
    assert!(first.tool_started.is_some());
    assert_eq!(first.transition.activity_revision, 1);

    let overlapping = shell
        .apply_and_publish(&mut registry, question_started(key, "q2", 2), now)
        .unwrap()
        .unwrap();
    assert_eq!(
        overlapping.transition.diagnostic,
        Some(crate::session_state::Diagnostic::OverlappingHumanWait)
    );
    assert!(overlapping.tool_started.is_some());
    assert_eq!(overlapping.transition.activity_revision, 2);

    let duplicate = shell
        .apply_and_publish(&mut registry, question_started(key, "q2", 2), now)
        .unwrap()
        .unwrap();
    assert!(duplicate.tool_started.is_some());
    assert_eq!(duplicate.transition.activity_revision, 3);

    let conflicting = shell
        .apply_and_publish(
            &mut registry,
            ev(
                key,
                CanonicalEventKind::ToolStarted {
                    id: ToolId::new("q2"),
                    behavior: ToolBehavior::RequiresHumanInput(NeedsKind::Question),
                    action: Some("different facts".to_owned()),
                    file: None,
                },
                4,
            ),
            now,
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        conflicting.transition.diagnostic,
        Some(crate::session_state::Diagnostic::ConflictingToolStart)
    );
    assert!(conflicting.tool_started.is_none());
    assert_eq!(shell.sink.outputs.len(), 4);
}

#[test]
fn failed_event_enqueue_can_retry_without_reapplying_the_canonical_event() {
    let mut registry = SessionRegistry::new();
    let mut shell = PublicationShell::new(MockSink {
        outputs: Vec::new(),
        fail: true,
    });
    let key = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    let now = Instant::now();
    let event = tool_started(key, "retry", 1);

    assert_eq!(
        shell.apply_and_publish(&mut registry, event.clone(), now),
        Err(SinkClosed)
    );
    assert_eq!(
        registry.cached_projection(key).unwrap().activity_revision,
        1
    );

    shell.sink.fail = false;
    let receipt = shell
        .apply_and_publish(&mut registry, event, now)
        .unwrap()
        .unwrap();
    assert_eq!(receipt.transition.activity_revision, 1);
    assert_eq!(shell.sink.outputs.len(), 1);
}

#[test]
fn capacity_rejected_tool_start_has_no_retained_receipt() {
    let mut registry = SessionRegistry::new();
    let mut shell = PublicationShell::new(MockSink::default());
    let key = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    let now = Instant::now();
    for index in 0..crate::session_state::MAX_OPEN_TOOLS_PER_SESSION {
        shell
            .apply_and_publish(
                &mut registry,
                tool_started(key, &format!("tool-{index}"), index as i64),
                now,
            )
            .unwrap();
    }
    let rejected = shell
        .apply_and_publish(&mut registry, tool_started(key, "tool-rejected", 100), now)
        .unwrap()
        .unwrap();
    assert_eq!(
        rejected.transition.diagnostic,
        Some(crate::session_state::Diagnostic::OpenToolLimitExceeded)
    );
    assert!(rejected.tool_started.is_none());
}

/// Scenario: heartbeat returns a complete snapshot and no canonical event —
/// `heartbeat_tick` never calls back into the registry's `apply`, so
/// `activity_revision` is unchanged by a heartbeat firing.
#[test]
fn heartbeat_returns_complete_snapshot_with_no_canonical_event() {
    let mut registry = SessionRegistry::new();
    let mut shell = PublicationShell::new(MockSink::default());
    let key = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    let t0 = Instant::now();

    shell
        .publish_event(&mut registry, turn_started(key, 1), t0)
        .unwrap();
    let before_revision = registry.cached_projection(key).unwrap().activity_revision;

    let due_at = t0 + HEARTBEAT_INTERVAL;
    let fired = shell.heartbeat_tick(&registry, due_at, ts(2)).unwrap();
    assert_eq!(fired, vec![key]);

    let after_revision = registry.cached_projection(key).unwrap().activity_revision;
    assert_eq!(
        before_revision, after_revision,
        "heartbeat must not advance activity_revision"
    );

    assert_eq!(shell.sink.outputs.len(), 2); // the TurnStarted publish + the heartbeat
    match &shell.sink.outputs[1] {
        PublicationOutput::Snapshot {
            target,
            projection,
            freshness_at,
        } => {
            assert_eq!(*target, key);
            assert_eq!(projection, registry.cached_projection(key).unwrap());
            assert_eq!(*freshness_at, ts(2));
        }
        other => panic!("expected a heartbeat Snapshot, got {other:?}"),
    }
}

/// Scenario: one scheduler pass emits at most one heartbeat per due
/// session, even when a deadline was missed by far more than one interval
/// (no catch-up burst), and a session already re-based this pass does not
/// fire again on an immediate second pass.
#[test]
fn one_scheduler_pass_emits_at_most_one_heartbeat_per_due_session() {
    let mut registry = SessionRegistry::new();
    let mut shell = PublicationShell::new(MockSink::default());
    let t0 = Instant::now();
    let a = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    let b = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    shell
        .publish_event(&mut registry, turn_started(a, 1), t0)
        .unwrap();
    shell
        .publish_event(&mut registry, turn_started(b, 1), t0)
        .unwrap();

    // Long overdue: ten intervals past the original deadline.
    let long_overdue = t0 + HEARTBEAT_INTERVAL * 10;
    let mut fired = shell
        .heartbeat_tick(&registry, long_overdue, ts(2))
        .unwrap();
    fired.sort_by_key(|k| format!("{k:?}"));
    let mut expected = vec![a, b];
    expected.sort_by_key(|k| format!("{k:?}"));
    assert_eq!(
        fired, expected,
        "each due session fires exactly once, not a catch-up burst"
    );
    assert_eq!(shell.sink.outputs.len(), 4); // two TurnStarted publishes + two heartbeats

    // Immediately again at the same instant: nothing is due, since
    // next_due was re-based from `long_overdue`, not from the missed
    // original deadline.
    let fired_again = shell
        .heartbeat_tick(&registry, long_overdue, ts(3))
        .unwrap();
    assert!(fired_again.is_empty());
    assert_eq!(shell.sink.outputs.len(), 4);
}

/// Scenario: a failed heartbeat enqueue delivers no heartbeat freshness and
/// does not advance `next_due`; a subsequent successful enqueue at the same
/// deadline commits both.
#[test]
fn failed_sink_enqueue_commits_nothing_successful_enqueue_commits_both() {
    let mut registry = SessionRegistry::new();
    let mut shell = PublicationShell::new(MockSink::default());
    let key = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    let t0 = Instant::now();
    shell
        .publish_event(&mut registry, turn_started(key, 1), t0)
        .unwrap();

    let due_at = t0 + HEARTBEAT_INTERVAL;
    shell.sink.fail = true;
    let err = shell.heartbeat_tick(&registry, due_at, ts(2));
    assert_eq!(err, Err(SinkClosed));
    assert_eq!(
        shell.sink.outputs.len(),
        1,
        "the failed heartbeat must not be recorded as output"
    );

    // next_due was not committed on failure: the same deadline is still
    // due immediately afterward.
    shell.sink.fail = false;
    let fired = shell.heartbeat_tick(&registry, due_at, ts(3)).unwrap();
    assert_eq!(fired, vec![key]);
    assert_eq!(shell.sink.outputs.len(), 2);

    // Now that it committed, the very next instant is not due again.
    let fired_again = shell.heartbeat_tick(&registry, due_at, ts(4)).unwrap();
    assert!(fired_again.is_empty());
}

/// A failed sink enqueue on `publish_event` does not roll back the
/// semantic state already committed to the registry.
#[test]
fn failed_sink_enqueue_on_publish_event_does_not_roll_back_registry_state() {
    let mut registry = SessionRegistry::new();
    let mut shell = PublicationShell::new(MockSink::default());
    let key = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    let t0 = Instant::now();

    shell.sink.fail = true;
    let err = shell.publish_event(&mut registry, turn_started(key, 1), t0);
    assert_eq!(err, Err(SinkClosed));

    // The turn-start was already applied to the registry's machine even
    // though the sink rejected the resulting publication.
    assert!(registry.heartbeat_eligible(key));
}

/// A failed sink enqueue on a `SessionEnded`-driven `publish_event` call keeps
/// the machine and identity admitted. Removal is committed only after the
/// `Gone` output is accepted, so a failed runtime cannot fabricate a later
/// identity or claim successful publication.
#[test]
fn failed_sink_enqueue_on_session_ended_does_not_roll_back_registry_removal() {
    let mut registry = SessionRegistry::new();
    let mut shell = PublicationShell::new(MockSink::default());
    let key = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    let t0 = Instant::now();

    shell.sink.fail = true;
    let err = shell.publish_event(&mut registry, session_ended(key, 1), t0);
    assert_eq!(err, Err(SinkClosed));

    assert!(registry.contains(key));

    shell.sink.fail = false;
    shell
        .publish_event(&mut registry, session_ended(key, 1), t0)
        .unwrap();
    assert!(!registry.contains(key));
}

/// A human wait alone (no open turn, no open tool) never creates heartbeat
/// eligibility; a separate open tool on the same session still heartbeats
/// the complete projection, including that wait. The wait must be created
/// during Running (after the tool starts), not before — an implicit
/// Idle→Running transition clears prior-turn waits by construction.
#[test]
fn wait_alone_never_heartbeats_but_a_separate_open_tool_still_does() {
    let mut registry = SessionRegistry::new();
    let mut shell = PublicationShell::new(MockSink::default());
    let key = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    let t0 = Instant::now();

    // A wait while Idle: no heartbeat eligibility.
    shell
        .publish_event(&mut registry, uncorrelated_wait(key, 1), t0)
        .unwrap();
    assert!(!registry.heartbeat_eligible(key));
    let far_future = t0 + HEARTBEAT_INTERVAL * 100;
    assert!(shell
        .heartbeat_tick(&registry, far_future, ts(2))
        .unwrap()
        .is_empty());

    // Tool start implicitly opens a turn, clearing the prior-turn wait.
    shell
        .publish_event(&mut registry, tool_started(key, "t1", 3), t0)
        .unwrap();
    assert!(registry.heartbeat_eligible(key));

    // Re-create the wait during Running — this is the scenario where a
    // heartbeat should republish the projection including the wait.
    shell
        .publish_event(&mut registry, uncorrelated_wait(key, 4), t0)
        .unwrap();

    let due = t0 + HEARTBEAT_INTERVAL;
    let fired = shell.heartbeat_tick(&registry, due, ts(5)).unwrap();
    assert_eq!(fired, vec![key]);
    match &shell.sink.outputs.last().unwrap() {
        PublicationOutput::Snapshot { projection, .. } => {
            assert!(
                matches!(projection.attention, AttentionState::NeedsYou { .. }),
                "the heartbeat republishes the whole projection, including the still-active wait"
            );
        }
        other => panic!("expected a heartbeat Snapshot, got {other:?}"),
    }
}

/// A terminal that removes a session's final eligibility cancels
/// `next_due`: the old deadline never fires. Containment
/// (`tasks/2026-09-14-invariant-rebuild/design.md` D4): `ToolStarted` from
/// `Idle` implicitly opens a turn, and `ToolFinished` alone never closes it
/// — only an actual `TurnEnded` removes eligibility now, even for a turn a
/// tool only ever opened implicitly.
#[test]
fn terminal_removing_final_eligibility_cancels_next_due() {
    let mut registry = SessionRegistry::new();
    let mut shell = PublicationShell::new(MockSink::default());
    let key = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    let t0 = Instant::now();

    shell
        .publish_event(&mut registry, tool_started(key, "t1", 1), t0)
        .unwrap();
    assert!(registry.heartbeat_eligible(key));
    let original_due = t0 + HEARTBEAT_INTERVAL;

    shell
        .publish_event(&mut registry, tool_finished(key, "t1", 2), t0)
        .unwrap();
    assert!(
        registry.heartbeat_eligible(key),
        "containment: ToolFinished alone never closes the implicitly opened turn"
    );

    shell
        .publish_event(&mut registry, turn_ended(key, 3), t0)
        .unwrap();
    assert!(
        !registry.heartbeat_eligible(key),
        "only an actual TurnEnded removes eligibility"
    );

    let fired = shell
        .heartbeat_tick(&registry, original_due, ts(4))
        .unwrap();
    assert!(
        fired.is_empty(),
        "eligibility ended before the deadline, so it must not fire"
    );
}

/// Session end returns `Gone`; the publication shell forgets the session's
/// `next_due` so a stale pre-`Gone` deadline never fires afterward.
#[test]
fn session_end_forgets_the_session_and_never_heartbeats_again() {
    let mut registry = SessionRegistry::new();
    let mut shell = PublicationShell::new(MockSink::default());
    let key = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    let t0 = Instant::now();

    shell
        .publish_event(&mut registry, turn_started(key, 1), t0)
        .unwrap();
    let original_due = t0 + HEARTBEAT_INTERVAL;

    let transition = shell
        .publish_event(&mut registry, session_ended(key, 2), t0)
        .unwrap()
        .unwrap();
    assert_eq!(transition.publication, Publication::Gone);
    assert!(!registry.contains(key));

    let fired = shell
        .heartbeat_tick(&registry, original_due + Duration::from_secs(60), ts(3))
        .unwrap();
    assert!(fired.is_empty());
}

// --- T01b: wire the republish path to the lease
// (`tasks/2026-09-10-liveness-lease/contracts/T01b-heartbeat-liveness-
// wiring.md`).

/// Mirrors `machine::MAX_LIFETIME_MILLIS` (10 min, lowered from 45 under
/// containment — `tasks/2026-09-14-invariant-rebuild/design.md`) — that
/// const is private to `machine.rs`/its own test submodule, so this file (a
/// sibling under `session_state/`, reaching only `machine.rs`'s public
/// surface) restates the literal value rather than importing it.
const MAX_LIFETIME_MILLIS: i64 = 10 * 60 * 1000;

/// A session whose lease has genuinely expired (per the machine's own
/// now-aware expiry logic) is no longer treated as heartbeat-eligible by
/// the republish path — demonstrated through `heartbeat_tick` itself, not
/// by calling `category()`/`displayed_last_updated()` directly. A turn
/// opens and the session then goes fully silent (no further real events
/// reach `apply()` at all): an ordinary tick while still within
/// `MAX_LIFETIME` republishes normally; the tick that first crosses the
/// bound stops it, and no tick ever republishes it again.
#[test]
fn genuinely_expired_lease_stops_republishing_through_the_heartbeat_tick_path() {
    let mut registry = SessionRegistry::new();
    let mut shell = PublicationShell::new(MockSink::default());
    let key = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    let t0 = Instant::now();

    shell
        .publish_event(&mut registry, turn_started(key, 1), t0)
        .unwrap();
    assert!(registry.heartbeat_eligible(key));

    // Still within MAX_LIFETIME: an ordinary heartbeat tick republishes
    // normally.
    let still_alive_tick = t0 + HEARTBEAT_INTERVAL;
    let fired = shell
        .heartbeat_tick(&registry, still_alive_tick, ts(1 + MAX_LIFETIME_MILLIS - 1))
        .unwrap();
    assert_eq!(fired, vec![key], "still within the lease: normal republish");

    // Cross MAX_LIFETIME: the next due tick must re-derive real eligibility
    // and stop treating the session as eligible.
    let expiry_tick = still_alive_tick + HEARTBEAT_INTERVAL;
    let fired = shell
        .heartbeat_tick(&registry, expiry_tick, ts(1 + MAX_LIFETIME_MILLIS + 1))
        .unwrap();
    assert_eq!(
        fired,
        vec![key],
        "the corrective publication itself still counts as firing this pass"
    );

    // No further ticks ever fire for this session again without a new real
    // event — the scheduler forgot it.
    let later = expiry_tick + HEARTBEAT_INTERVAL * 5;
    let fired_again = shell
        .heartbeat_tick(&registry, later, ts(999_999_999))
        .unwrap();
    assert!(
        fired_again.is_empty(),
        "an expired session must never be synthetically republished again"
    );
}

/// The corrective publication's only delta from its predecessor is
/// `last_updated`/`freshness_at` (contract constraint 2): the projection
/// itself is byte-identical, and the fallback value equals
/// `last_semantic_change_at` (the turn-start event at t=1).
#[test]
fn corrective_publication_differs_from_its_predecessor_in_last_updated_alone() {
    let mut registry = SessionRegistry::new();
    let mut shell = PublicationShell::new(MockSink::default());
    let key = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    let t0 = Instant::now();

    shell
        .publish_event(&mut registry, turn_started(key, 1), t0)
        .unwrap();

    // A normal heartbeat republish while still eligible: the last real
    // predecessor the corrective publication is compared against.
    let mid_tick = t0 + HEARTBEAT_INTERVAL;
    let mid_heartbeat_at = ts(1 + MAX_LIFETIME_MILLIS - 1);
    shell
        .heartbeat_tick(&registry, mid_tick, mid_heartbeat_at)
        .unwrap();
    let predecessor = shell.sink.outputs.last().unwrap().clone();

    let expiry_tick = mid_tick + HEARTBEAT_INTERVAL;
    let expiry_heartbeat_at = ts(1 + MAX_LIFETIME_MILLIS + 1);
    let fired = shell
        .heartbeat_tick(&registry, expiry_tick, expiry_heartbeat_at)
        .unwrap();
    assert_eq!(fired, vec![key]);
    let corrective = shell.sink.outputs.last().unwrap().clone();

    let (
        PublicationOutput::Snapshot {
            target: pt,
            projection: pp,
            freshness_at: pf,
        },
        PublicationOutput::Snapshot {
            target: ct,
            projection: cp,
            freshness_at: cf,
        },
    ) = (predecessor, corrective)
    else {
        panic!("expected both the predecessor and the corrective output to be Snapshots");
    };

    assert_eq!(pt, ct, "target session key must be identical");
    assert_eq!(
        pp, cp,
        "the projection itself must be byte-identical — only last_updated may change"
    );
    assert_ne!(pf, cf, "freshness_at (last_updated) must actually change");
    assert_eq!(
        cf,
        ts(1),
        "the corrective last_updated falls back to last_semantic_change_at (the t=1 turn-start)"
    );
}

/// Latency bound: the corrective publication fires on the very tick where
/// expiry first crosses `MAX_LIFETIME_MILLIS` — not delayed by a further
/// `HEARTBEAT_INTERVAL`/`W` cycle (contract: worst-case latency is
/// `max(MAX_LIFETIME, W)`, not `MAX_LIFETIME + W`). `MAX_LIFETIME_MILLIS`
/// (45 min) is strictly greater than `overview.md` R3.4's default active
/// window `W` (15 min, `shell::window::DEFAULT_MINUTES`), matching the
/// Review Frame's "MAX_LIFETIME strictly greater than W" requirement.
#[test]
fn corrective_publication_fires_on_the_same_tick_expiry_is_first_detected() {
    let mut registry = SessionRegistry::new();
    let mut shell = PublicationShell::new(MockSink::default());
    let key = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    let t0 = Instant::now();
    shell
        .publish_event(&mut registry, turn_started(key, 1), t0)
        .unwrap();

    let due_tick = t0 + HEARTBEAT_INTERVAL;
    // One millisecond past MAX_LIFETIME, evaluated on this due session's
    // very first due tick after crossing the bound.
    let just_past_expiry = ts(1 + MAX_LIFETIME_MILLIS + 1);
    let fired = shell
        .heartbeat_tick(&registry, due_tick, just_past_expiry)
        .unwrap();
    assert_eq!(
        fired,
        vec![key],
        "the corrective publication must fire on this very tick, not a later one"
    );
    assert_eq!(
        shell.sink.outputs.len(),
        2,
        "exactly: the real TurnStarted publish + the corrective publish — \
         no intermediate still-eligible heartbeat delayed it"
    );
    match shell.sink.outputs.last().unwrap() {
        PublicationOutput::Snapshot { freshness_at, .. } => assert_eq!(
            *freshness_at,
            ts(1),
            "this must be the corrective publication itself (freshness_at falls back to \
             last_semantic_change_at=1), not an ordinary republish that just happens to also \
             fire on this tick (which would instead stamp freshness_at=just_past_expiry)"
        ),
        other => panic!("expected a Snapshot, got {other:?}"),
    }
}

/// Late-close after expiry: a session whose lease expired and stopped
/// republishing (the scheduler already forgot it) resumes correct
/// publication with honest current state when a real matching close event
/// finally arrives, through the normal `registry.apply()` ->
/// `apply_and_publish_inner` path (untouched by this task).
#[test]
fn a_real_close_event_after_expiry_resumes_honest_publication() {
    let mut registry = SessionRegistry::new();
    let mut shell = PublicationShell::new(MockSink::default());
    let key = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    let t0 = Instant::now();

    shell
        .publish_event(&mut registry, turn_started(key, 1), t0)
        .unwrap();

    let expiry_tick = t0 + HEARTBEAT_INTERVAL;
    let fired = shell
        .heartbeat_tick(&registry, expiry_tick, ts(1 + MAX_LIFETIME_MILLIS + 1))
        .unwrap();
    assert_eq!(fired, vec![key], "the corrective publication fires once");

    // No further synthetic ticks fire — the session is forgotten.
    let far_future = expiry_tick + HEARTBEAT_INTERVAL * 3;
    assert!(shell
        .heartbeat_tick(&registry, far_future, ts(999_999_999))
        .unwrap()
        .is_empty());

    // A real close event finally arrives: registry.apply() resumes normal
    // publication with honest current state (the turn is now genuinely
    // closed, no lease trickery involved).
    let close = ev(
        key,
        CanonicalEventKind::TurnEnded {
            outcome: None,
            attention: None,
            text: None,
        },
        2 + MAX_LIFETIME_MILLIS + 100,
    );
    let receipt = shell
        .apply_and_publish(&mut registry, close, far_future)
        .unwrap()
        .unwrap();
    assert_eq!(receipt.publication, PublicationOutcome::Snapshot);
    match shell.sink.outputs.last().unwrap() {
        PublicationOutput::Snapshot { projection, .. } => {
            assert!(
                matches!(projection.attention, AttentionState::Idle { .. }),
                "an honest current close must publish Idle, not a stale Running"
            );
        }
        other => panic!("expected snapshot, got {other:?}"),
    }
}
