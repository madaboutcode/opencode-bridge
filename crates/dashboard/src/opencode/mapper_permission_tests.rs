use super::*;

fn gate(id: &str, correlation: &str) -> PermissionGate {
    PermissionGate {
        id: id.to_string(),
        correlation: correlation.to_string(),
    }
}

#[test]
fn happy_path_opens_then_retires_on_single_gate() {
    let mut lane = PermissionLane::default();
    assert_eq!(
        lane.on_asked("g1", "tool-1".to_string()),
        PermissionDecision::Opened(ToolId::new("tool-1"))
    );
    assert_eq!(
        lane.on_replied("g1"),
        PermissionDecision::Retired(ToolId::new("tool-1"))
    );
}

#[test]
fn duplicate_asked_is_a_noop() {
    let mut lane = PermissionLane::default();
    lane.on_asked("g1", "tool-1".to_string());
    let generation_after_open = lane.generation();
    assert_eq!(
        lane.on_asked("g1", "tool-1".to_string()),
        PermissionDecision::NoOp
    );
    assert_eq!(lane.generation(), generation_after_open);
}

#[test]
fn replied_for_untracked_or_retired_id_is_a_noop_never_panics() {
    let mut lane = PermissionLane::default();
    assert_eq!(lane.on_replied("never-asked"), PermissionDecision::NoOp);

    lane.on_asked("g1", "tool-1".to_string());
    lane.on_replied("g1");
    assert_eq!(lane.on_replied("g1"), PermissionDecision::NoOp);
}

#[test]
fn concurrent_gates_hold_the_badge_until_both_clear_using_the_asserted_correlation() {
    let mut lane = PermissionLane::default();
    assert_eq!(
        lane.on_asked("g1", "tool-1".to_string()),
        PermissionDecision::Opened(ToolId::new("tool-1"))
    );
    // A second concurrent gate must not re-emit Opened.
    assert_eq!(
        lane.on_asked("g2", "tool-2".to_string()),
        PermissionDecision::Tracked
    );
    // Resolving the first must not clear the badge while g2 is still open,
    // and must not emit Retired early.
    assert_eq!(lane.on_replied("g1"), PermissionDecision::Tracked);
    // Retiring the last gate always uses the *episode's* asserted
    // correlation (tool-1, the one chosen when the episode opened) even
    // though tool-1's own gate already closed and tool-2 is the one
    // actually closing the episode now.
    assert_eq!(
        lane.on_replied("g2"),
        PermissionDecision::Retired(ToolId::new("tool-1"))
    );
}

#[test]
fn turn_ended_retires_all_pending_gates_at_once() {
    let mut lane = PermissionLane::default();
    lane.on_asked("g1", "tool-1".to_string());
    lane.on_asked("g2", "tool-2".to_string());
    assert_eq!(
        lane.on_turn_ended(),
        PermissionDecision::Retired(ToolId::new("tool-1"))
    );
    // Nothing left to retire.
    assert_eq!(lane.on_turn_ended(), PermissionDecision::NoOp);
}

#[test]
fn turn_ended_on_an_empty_lane_is_a_noop() {
    let mut lane = PermissionLane::default();
    assert_eq!(lane.on_turn_ended(), PermissionDecision::NoOp);
}

#[test]
fn cap_drops_new_gates_without_evicting_existing_ones() {
    let mut lane = PermissionLane::default();
    for i in 0..MAX_PENDING_PERMISSIONS_PER_SESSION {
        let id = format!("g{i}");
        lane.on_asked(&id, format!("tool-{i}"));
    }
    // The table is now at the cap; one more must be dropped-new.
    assert_eq!(
        lane.on_asked("overflow", "tool-overflow".to_string()),
        PermissionDecision::Capped
    );
    // The first gate opened the episode; it is still tracked and resolving
    // it does not falsely clear the badge (the other 255 are still open).
    assert_eq!(lane.on_replied("g0"), PermissionDecision::Tracked);
}

#[test]
fn generation_bumps_on_every_locally_applied_mutation_only() {
    let mut lane = PermissionLane::default();
    assert_eq!(lane.generation(), 0);
    lane.on_asked("g1", "tool-1".to_string());
    assert_eq!(lane.generation(), 1);
    // A duplicate ask is a no-op: no generation bump.
    lane.on_asked("g1", "tool-1".to_string());
    assert_eq!(lane.generation(), 1);
    lane.on_asked("g2", "tool-2".to_string());
    assert_eq!(lane.generation(), 2);
    lane.on_replied("g1");
    assert_eq!(lane.generation(), 3);
}

#[test]
fn reconcile_response_superseded_by_a_live_event_is_discarded_whole() {
    let mut lane = PermissionLane::default();
    // A gap/quarantine reconcile fetch is issued while the lane is empty;
    // the caller captures generation 0.
    let captured = lane.generation();
    // Meanwhile a live permission.asked lands and resolves before the
    // reconcile response arrives — generation moves twice.
    lane.on_asked("g1", "tool-1".to_string());
    assert_eq!(
        lane.on_replied("g1"),
        PermissionDecision::Retired(ToolId::new("tool-1"))
    );
    // The stale reconcile response (which still shows g1 pending) must be
    // discarded whole, never reinstating the badge.
    let outcome = lane.apply_reconcile(captured, vec![gate("g1", "tool-1")]);
    assert_eq!(outcome, PermissionReconcileOutcome::Stale);
    assert!(lane.reconcile_wanted());
    // The live stream's Retired stands: the lane is empty.
    assert_eq!(lane.on_turn_ended(), PermissionDecision::NoOp);
}

#[test]
fn reconcile_discovers_a_gate_the_stream_never_reported_sweep_discovery() {
    // The sweep-discovery scenario's pure-logic half: a session already
    // gated before this lane ever saw a live event. First reconcile pass at
    // generation 0 discovers a non-empty set — a legitimate empty->non-empty
    // transition exactly like a live `asked`.
    let mut lane = PermissionLane::default();
    let captured = lane.generation();
    let outcome = lane.apply_reconcile(captured, vec![gate("g1", "tool-1"), gate("g2", "tool-2")]);
    assert_eq!(
        outcome,
        PermissionReconcileOutcome::Applied {
            decision: PermissionDecision::Opened(ToolId::new("tool-1")),
            capped: false,
        }
    );
}

#[test]
fn reconcile_clears_a_gate_resolved_while_disconnected() {
    let mut lane = PermissionLane::default();
    lane.on_asked("g1", "tool-1".to_string());
    let captured = lane.generation();
    // The server shows the gate already resolved (empty list) while this
    // lane still thinks it's pending — e.g. resolved during a disconnect.
    let outcome = lane.apply_reconcile(captured, vec![]);
    assert_eq!(
        outcome,
        PermissionReconcileOutcome::Applied {
            decision: PermissionDecision::Retired(ToolId::new("tool-1")),
            capped: false,
        }
    );
}

#[test]
fn reconcile_identical_to_current_state_is_a_noop_and_clears_reconcile_wanted() {
    let mut lane = PermissionLane::default();
    lane.on_asked("g1", "tool-1".to_string());
    // Force reconcile_wanted on via a stale discard first.
    let stale_capture = lane.generation() - 1;
    let _ = lane.apply_reconcile(stale_capture, vec![]);
    assert!(lane.reconcile_wanted());

    let current = lane.generation();
    let outcome = lane.apply_reconcile(current, vec![gate("g1", "tool-1")]);
    assert_eq!(
        outcome,
        PermissionReconcileOutcome::Applied {
            decision: PermissionDecision::NoOp,
            capped: false,
        }
    );
    assert!(!lane.reconcile_wanted());
}

#[test]
fn reconcile_caps_the_discovered_set_deterministically_by_id() {
    let mut lane = PermissionLane::default();
    let mut gates = Vec::new();
    for i in 0..(MAX_PENDING_PERMISSIONS_PER_SESSION + 5) {
        gates.push(gate(&format!("g{i:04}"), &format!("tool-{i:04}")));
    }
    let outcome = lane.apply_reconcile(lane.generation(), gates);
    match outcome {
        PermissionReconcileOutcome::Applied { decision, capped } => {
            assert!(capped);
            assert!(matches!(decision, PermissionDecision::Opened(_)));
        }
        other => panic!("expected Applied, got {other:?}"),
    }
}

#[test]
fn sweep_paced_transport_failure_counts_toward_the_bound_and_defensively_clears() {
    let mut lane = PermissionLane::default();
    lane.on_asked("g1", "tool-1".to_string());

    for _ in 0..(PERMISSION_RECONCILE_FAILURE_BOUND - 1) {
        assert_eq!(
            lane.on_reconcile_transport_failed(true, PERMISSION_RECONCILE_FAILURE_BOUND),
            PermissionDecision::NoOp
        );
    }
    // The Nth consecutive sweep-paced failure clears the badge defensively.
    assert_eq!(
        lane.on_reconcile_transport_failed(true, PERMISSION_RECONCILE_FAILURE_BOUND),
        PermissionDecision::Retired(ToolId::new("tool-1"))
    );
    // Self-healing: the counter reset, and a fresh ask re-asserts normally.
    assert_eq!(
        lane.on_asked("g2", "tool-2".to_string()),
        PermissionDecision::Opened(ToolId::new("tool-2"))
    );
}

#[test]
fn event_driven_transport_failure_never_counts_toward_the_bound() {
    let mut lane = PermissionLane::default();
    lane.on_asked("g1", "tool-1".to_string());

    // Many more than the bound, but every one is event-driven (sweep_paced:
    // false) — a burst under a gap storm must never burn through the bound
    // and clear a live badge.
    for _ in 0..(PERMISSION_RECONCILE_FAILURE_BOUND * 5) {
        assert_eq!(
            lane.on_reconcile_transport_failed(false, PERMISSION_RECONCILE_FAILURE_BOUND),
            PermissionDecision::NoOp
        );
    }
    assert!(lane.reconcile_wanted());
    // The badge is still up — resolving it normally still works.
    assert_eq!(
        lane.on_replied("g1"),
        PermissionDecision::Retired(ToolId::new("tool-1"))
    );
}

#[test]
fn transport_failure_on_an_already_empty_lane_is_a_noop() {
    let mut lane = PermissionLane::default();
    assert_eq!(
        lane.on_reconcile_transport_failed(true, 1),
        PermissionDecision::NoOp
    );
}
