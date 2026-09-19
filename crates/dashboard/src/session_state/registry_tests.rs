//! Registry tests — design §11.2's registry-scope scenarios: the 1025th
//! admission is rejected without evicting existing machines, `Gone` frees a
//! slot, stale/unadmitted routing never touches a machine, and the cached
//! projection this module hands `publication.rs` stays correct. Reducer-
//! internal rules are T03's `machine_tests.rs` — not re-tested here.

use std::time::Instant;

use super::*;
use crate::session_state::events::{
    CanonicalEventKind, ContentObservation, DescriptorObservation, EventCause, ObservedField,
    ObservedTurn, ToolBehavior, ToolId,
};
use crate::session_state::machine::MAX_LIFETIME_MILLIS;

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

fn unchanged_observation(target: SessionKey) -> CanonicalEvent {
    CanonicalEvent {
        target,
        observed_at: ts(0),
        cause: EventCause::ExternalObservation,
        kind: CanonicalEventKind::SessionObserved {
            source_updated_at: ts(0),
            descriptor: DescriptorObservation {
                wire_title: ObservedField::Keep,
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

fn expect_snapshot(publication: &Publication) -> &SessionProjection {
    match publication {
        Publication::Snapshot(projection) => projection,
        other => panic!("expected Publication::Snapshot, got {other:?}"),
    }
}

/// Scenario: the 1025th machine admission is rejected without evicting
/// existing machines.
#[test]
fn admission_at_capacity_is_rejected_without_evicting_existing_machines() {
    let mut registry = SessionRegistry::new();
    let mut keys = Vec::with_capacity(MAX_SESSION_MACHINES);
    for _ in 0..MAX_SESSION_MACHINES {
        keys.push(
            registry
                .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
                .expect("admits within capacity"),
        );
    }
    assert_eq!(registry.len(), MAX_SESSION_MACHINES);

    let rejected = registry.admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS));
    assert_eq!(rejected, Err(AdmissionError::AtCapacity));
    assert_eq!(registry.len(), MAX_SESSION_MACHINES);
    for key in keys {
        assert!(
            registry.contains(key),
            "existing machine must not be evicted"
        );
    }
}

#[test]
fn caller_allocates_fresh_keys_and_stale_keys_cannot_be_reused() {
    let mut registry = SessionRegistry::new();
    let key = registry.allocate_key();
    registry
        .admit_with_key(key, descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .expect("caller-allocated key admits");
    assert_eq!(
        registry.admit_with_key(key, descriptor(), ts(1), Some(MAX_LIFETIME_MILLIS)),
        Err(AdmissionError::KeyAlreadyAdmitted)
    );
    registry
        .apply(ev(key, CanonicalEventKind::SessionEnded, 1), Instant::now())
        .expect("admitted key accepts Gone");
    assert!(registry.finalize_gone(key));

    let fresh = registry.allocate_key();
    assert_ne!(key, fresh, "a later route generation needs a fresh key");
    registry
        .admit_with_key(fresh, descriptor(), ts(2), Some(MAX_LIFETIME_MILLIS))
        .expect("fresh key re-admits");
    assert!(!registry.contains(key));
    assert!(registry.contains(fresh));
}

/// Scenario: `Gone` frees a slot; the registry actually removes the
/// machine, and a later admission attempt for the same logical session can
/// then retry and succeed (no identity was reserved on rejection).
#[test]
fn gone_frees_a_slot_and_a_later_admission_retries_successfully() {
    let mut registry = SessionRegistry::new();
    let mut keys = Vec::with_capacity(MAX_SESSION_MACHINES);
    for _ in 0..MAX_SESSION_MACHINES {
        keys.push(
            registry
                .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
                .expect("admits within capacity"),
        );
    }
    assert_eq!(
        registry.admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS)),
        Err(AdmissionError::AtCapacity)
    );

    let now = Instant::now();
    let victim = keys[0];
    let transition = registry
        .apply(ev(victim, CanonicalEventKind::SessionEnded, 1), now)
        .expect("victim is admitted");
    assert_eq!(transition.publication, Publication::Gone);
    assert_eq!(registry.len(), MAX_SESSION_MACHINES);
    assert!(registry.contains(victim));
    assert!(registry.finalize_gone(victim));
    assert_eq!(registry.len(), MAX_SESSION_MACHINES - 1);
    assert!(!registry.contains(victim));

    let retried = registry.admit(descriptor(), ts(2), Some(MAX_LIFETIME_MILLIS));
    assert!(
        retried.is_ok(),
        "a slot freed by Gone must be usable by a later admission"
    );
    assert_eq!(registry.len(), MAX_SESSION_MACHINES);
}

/// Routing an event at an unadmitted (never-admitted, or already-removed)
/// key touches no machine: `apply` returns `None`, and every other
/// session's state is untouched.
#[test]
fn apply_on_unadmitted_key_returns_none_and_touches_nothing_else() {
    let mut registry = SessionRegistry::new();
    let now = Instant::now();
    let live = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    registry.apply(ev(live, CanonicalEventKind::TurnStarted, 1), now);
    let before = registry.cached_projection(live).cloned();

    let never_admitted = SessionKey::new(999_999);
    let result = registry.apply(ev(never_admitted, CanonicalEventKind::TurnStarted, 2), now);
    assert!(result.is_none());
    assert_eq!(registry.len(), 1);
    assert_eq!(registry.cached_projection(live).cloned(), before);

    // A key that *was* admitted but is now gone behaves the same way.
    let transition = registry
        .apply(ev(live, CanonicalEventKind::SessionEnded, 3), now)
        .unwrap();
    assert_eq!(transition.publication, Publication::Gone);
    assert!(registry.finalize_gone(live));
    let result = registry.apply(ev(live, CanonicalEventKind::TurnStarted, 4), now);
    assert!(result.is_none());
    assert!(registry.is_empty());
}

/// The registry caches the latest `Snapshot` projection and leaves the
/// cache untouched on a `Silent` publication (an unchanged
/// `ExternalObservation`) — `publication.rs`'s heartbeat path depends on
/// this staying the last real snapshot, never a stale/cleared value.
#[test]
fn apply_caches_the_latest_snapshot_and_a_silent_publication_leaves_it_unchanged() {
    let mut registry = SessionRegistry::new();
    let now = Instant::now();
    let key = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    assert_eq!(registry.cached_projection(key), None);

    let transition = registry
        .apply(ev(key, CanonicalEventKind::TurnStarted, 1), now)
        .unwrap();
    let expected = expect_snapshot(&transition.publication).clone();
    assert_eq!(registry.cached_projection(key), Some(&expected));

    let silent = registry.apply(unchanged_observation(key), now).unwrap();
    assert_eq!(silent.publication, Publication::Silent);
    assert_eq!(registry.cached_projection(key), Some(&expected));
}

/// `heartbeat_eligible` reflects an open turn — exactly the signal
/// `publication.rs` needs, without exposing the machine's own
/// (transition-only) `next_heartbeat_due` instant. Containment
/// (`tasks/2026-09-14-invariant-rebuild/design.md` D4): a tool can no longer
/// be open independently of a turn — `ToolStarted` from `Idle` implicitly
/// opens one, so "open turn or open tool" collapses to "open turn." That
/// also means `ToolFinished` alone never closes eligibility -- only an
/// actual `TurnEnded` does, even when the turn was only ever opened
/// implicitly by a tool.
#[test]
fn heartbeat_eligible_tracks_open_turn_including_one_a_tool_implicitly_opened() {
    let mut registry = SessionRegistry::new();
    let now = Instant::now();
    let key = registry
        .admit(descriptor(), ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    assert!(!registry.heartbeat_eligible(key));

    registry.apply(ev(key, CanonicalEventKind::TurnStarted, 1), now);
    assert!(registry.heartbeat_eligible(key));

    registry.apply(
        ev(
            key,
            CanonicalEventKind::TurnEnded {
                outcome: None,
                attention: None,
                text: None,
            },
            2,
        ),
        now,
    );
    assert!(!registry.heartbeat_eligible(key));

    registry.apply(
        ev(
            key,
            CanonicalEventKind::ToolStarted {
                id: ToolId::new("t1"),
                behavior: ToolBehavior::Ordinary,
                action: None,
                file: None,
            },
            3,
        ),
        now,
    );
    assert!(
        registry.heartbeat_eligible(key),
        "D4: ToolStarted from Idle implicitly opens a turn"
    );

    registry.apply(
        ev(
            key,
            CanonicalEventKind::ToolFinished {
                id: ToolId::new("t1"),
                outcome: crate::session_state::events::ToolOutcome::Succeeded,
            },
            4,
        ),
        now,
    );
    assert!(
        registry.heartbeat_eligible(key),
        "containment: ToolFinished alone never closes the (implicitly opened) turn"
    );

    registry.apply(
        ev(
            key,
            CanonicalEventKind::TurnEnded {
                outcome: None,
                attention: None,
                text: None,
            },
            5,
        ),
        now,
    );
    assert!(
        !registry.heartbeat_eligible(key),
        "only an actual TurnEnded closes eligibility"
    );
}

/// A key that was never admitted is never heartbeat-eligible.
#[test]
fn heartbeat_eligible_is_false_for_an_unadmitted_key() {
    let registry = SessionRegistry::new();
    assert!(!registry.heartbeat_eligible(SessionKey::new(42)));
}
