use super::*;
use crate::snapshot::{HarnessKind, NeedsKind, ObservationStatus, ProjectId, SessionId};
use std::path::PathBuf;

fn snap(last_updated_ms: i64, attention: AttentionState) -> SessionSnapshot {
    SessionSnapshot {
        session_id: SessionId::new(HarnessKind("test"), "s1"),
        project_id: ProjectId::from_canonical(PathBuf::from("/tmp/p")),
        parent_id: None,
        observation: ObservationStatus::Current,
        attention,
        current_action: None,
        wire_title: None,
        model: None,
        usage: None,
        final_assistant_text: None,
        last_user_prompt: None,
        files_touched: vec![],
        recent_actions: vec![],
        created_at: Timestamp::from_epoch_millis(0),
        last_updated: Timestamp::from_epoch_millis(last_updated_ms),
    }
}

fn snap_child(
    id: &'static str,
    parent: Option<&'static str>,
    last_updated_ms: i64,
    attention: AttentionState,
) -> SessionSnapshot {
    SessionSnapshot {
        session_id: SessionId::new(HarnessKind("test"), id),
        parent_id: parent.map(|p| SessionId::new(HarnessKind("test"), p)),
        ..snap(last_updated_ms, attention)
    }
}

#[test]
fn a_stale_parent_with_a_fresh_child_stays_active() {
    // Real case: opencode never bumps a parent's own `updated` when a
    // subagent under it works — parent sits 88 minutes stale, child
    // updated 3 minutes ago. The parent must not be marked Idle.
    let now = Timestamp::from_epoch_millis(90 * 60_000);
    let parent = snap_child(
        "parent",
        None,
        2 * 60_000, // 88 minutes ago
        AttentionState::running_at(Timestamp::from_epoch_millis(0)),
    );
    let child = snap_child(
        "child",
        Some("parent"),
        87 * 60_000, // 3 minutes ago
        AttentionState::running_at(Timestamp::from_epoch_millis(87 * 60_000)),
    );
    let out = reclassify(vec![parent, child], now, Window::Minutes(15));
    let parent_out = out
        .iter()
        .find(|s| s.session_id.native_id == "parent")
        .unwrap();
    assert!(
        matches!(parent_out.attention, AttentionState::Running { .. }),
        "parent must stay active because its child is inside the window"
    );
    // The parent's own last_updated is untouched — still honest.
    assert_eq!(
        parent_out.last_updated,
        Timestamp::from_epoch_millis(2 * 60_000)
    );
}

#[test]
fn a_parent_with_only_stale_children_still_goes_idle() {
    // The child is Running, but stale (outside the window) — R6 keys on a
    // child's own *displayed* attention, which the window pass demotes this
    // child to Idle before R6 ever looks at it. A subagent whose own last
    // update is this old (e.g. one that crashed without a matching `Stop`)
    // must not keep promoting its parent forever.
    let now = Timestamp::from_epoch_millis(90 * 60_000);
    let parent = snap_child(
        "parent",
        None,
        2 * 60_000, // 88 minutes ago
        AttentionState::running_at(Timestamp::from_epoch_millis(0)),
    );
    let child = snap_child(
        "child",
        Some("parent"),
        2 * 60_000, // also 88 minutes ago — no fresh child to rescue it
        AttentionState::running_at(Timestamp::from_epoch_millis(0)),
    );
    let out = reclassify(vec![parent, child], now, Window::Minutes(15));
    let parent_out = out
        .iter()
        .find(|s| s.session_id.native_id == "parent")
        .unwrap();
    assert!(matches!(parent_out.attention, AttentionState::Idle { .. }));
}

#[test]
fn a_childs_own_classification_ignores_its_parents_freshness() {
    // A child with no children of its own gets no effective-timestamp
    // widening from this mechanism — only immediate children rescue a
    // parent, never the reverse (R10: no nesting beyond one level).
    let now = Timestamp::from_epoch_millis(90 * 60_000);
    let parent = snap_child(
        "parent",
        None,
        87 * 60_000, // fresh: 3 minutes ago
        AttentionState::running_at(Timestamp::from_epoch_millis(87 * 60_000)),
    );
    let child = snap_child(
        "child",
        Some("parent"),
        2 * 60_000, // stale: 88 minutes ago
        AttentionState::running_at(Timestamp::from_epoch_millis(0)),
    );
    let out = reclassify(vec![parent, child], now, Window::Minutes(15));
    let child_out = out
        .iter()
        .find(|s| s.session_id.native_id == "child")
        .unwrap();
    assert!(matches!(child_out.attention, AttentionState::Idle { .. }));
}

#[test]
fn session_older_than_window_becomes_idle() {
    let now = Timestamp::from_epoch_millis(20 * 60_000); // 20m mark
    let s = snap(
        0, // last updated at t=0, i.e. 20 minutes ago
        AttentionState::NeedsYou {
            kind: NeedsKind::Nudge,
            turn_ended: Timestamp::from_epoch_millis(0),
        },
    );
    let out = reclassify(vec![s], now, Window::Minutes(10));
    assert!(matches!(out[0].attention, AttentionState::Idle { .. }));
}

#[test]
fn session_inside_window_is_left_alone() {
    let now = Timestamp::from_epoch_millis(5 * 60_000);
    let s = snap(
        0,
        AttentionState::running_at(Timestamp::from_epoch_millis(0)),
    );
    let out = reclassify(vec![s], now, Window::Minutes(10));
    assert!(matches!(out[0].attention, AttentionState::Running { .. }));
}

#[test]
fn exactly_at_the_boundary_is_still_active_not_idle() {
    // now - last_updated == window exactly: the contract's cutoff is
    // "more than W minutes old", not "at least W minutes old".
    let now = Timestamp::from_epoch_millis(10 * 60_000);
    let s = snap(
        0,
        AttentionState::running_at(Timestamp::from_epoch_millis(0)),
    );
    let out = reclassify(vec![s], now, Window::Minutes(10));
    assert!(matches!(out[0].attention, AttentionState::Running { .. }));
}

#[test]
fn show_all_never_reclassifies_anything_regardless_of_age() {
    let now = Timestamp::from_epoch_millis(10_000 * 60_000);
    let s = snap(
        0,
        AttentionState::NeedsYou {
            kind: NeedsKind::Nudge,
            turn_ended: Timestamp::from_epoch_millis(0),
        },
    );
    let out = reclassify(vec![s], now, Window::All);
    assert!(matches!(out[0].attention, AttentionState::NeedsYou { .. }));
}

#[test]
fn r6_needs_you_parent_with_a_running_child_is_displayed_running() {
    // R6: a running subagent forces the parent's own badge to Running, even
    // though the parent's own last event was an ordinary NeedsYou.
    let now = Timestamp::from_epoch_millis(0);
    let parent = snap_child(
        "parent",
        None,
        0,
        AttentionState::NeedsYou {
            kind: NeedsKind::Nudge,
            turn_ended: Timestamp::from_epoch_millis(0),
        },
    );
    let child = snap_child(
        "child",
        Some("parent"),
        0,
        AttentionState::running_at(Timestamp::from_epoch_millis(5)),
    );
    let out = reclassify(vec![parent, child], now, Window::All);
    let parent_out = out
        .iter()
        .find(|s| s.session_id.native_id == "parent")
        .unwrap();
    assert!(matches!(
        parent_out.attention,
        AttentionState::Running { .. }
    ));
}

#[test]
fn r6_parent_with_no_running_children_is_unchanged() {
    let now = Timestamp::from_epoch_millis(0);
    let parent = snap_child(
        "parent",
        None,
        0,
        AttentionState::NeedsYou {
            kind: NeedsKind::Nudge,
            turn_ended: Timestamp::from_epoch_millis(0),
        },
    );
    let child_needs_you = snap_child(
        "child1",
        Some("parent"),
        0,
        AttentionState::NeedsYou {
            kind: NeedsKind::Nudge,
            turn_ended: Timestamp::from_epoch_millis(0),
        },
    );
    let child_idle = snap_child(
        "child2",
        Some("parent"),
        0,
        AttentionState::Idle {
            last_update: Timestamp::from_epoch_millis(0),
        },
    );
    let out = reclassify(vec![parent, child_needs_you, child_idle], now, Window::All);
    let parent_out = out
        .iter()
        .find(|s| s.session_id.native_id == "parent")
        .unwrap();
    assert!(matches!(
        parent_out.attention,
        AttentionState::NeedsYou { .. }
    ));
}

#[test]
fn r6_overrides_window_demotion_to_idle() {
    // The parent's own last_updated is stale enough to be demoted to Idle
    // by the window rule on its own — but the child is fresh (inside the
    // window) and still Running by the time R6 looks at it, so R6 must
    // override the demotion instead of leaving the parent Idle. (Note:
    // R3.3's freshest-child widening, tested separately above, already
    // keeps a parent's *own prior* attention from being demoted whenever
    // any child is fresh, regardless of the child's attention type. This
    // test's parent starts as NeedsYou specifically to isolate R6's own
    // effect — turning that surviving NeedsYou into Running — from R3.3's.)
    let now = Timestamp::from_epoch_millis(90 * 60_000);
    let parent = snap_child(
        "parent",
        None,
        2 * 60_000, // 88 minutes ago
        AttentionState::NeedsYou {
            kind: NeedsKind::Nudge,
            turn_ended: Timestamp::from_epoch_millis(2 * 60_000),
        },
    );
    let child = snap_child(
        "child",
        Some("parent"),
        87 * 60_000, // 3 minutes ago — inside the window
        AttentionState::running_at(Timestamp::from_epoch_millis(87 * 60_000)),
    );
    let out = reclassify(vec![parent, child], now, Window::Minutes(15));
    let parent_out = out
        .iter()
        .find(|s| s.session_id.native_id == "parent")
        .unwrap();
    assert!(matches!(
        parent_out.attention,
        AttentionState::Running { .. }
    ));
}

#[test]
fn r6_promoted_parent_carries_the_earliest_running_childs_turn_started() {
    let now = Timestamp::from_epoch_millis(0);
    let parent = snap_child(
        "parent",
        None,
        0,
        AttentionState::Idle {
            last_update: Timestamp::from_epoch_millis(0),
        },
    );
    let child_a = snap_child(
        "child_a",
        Some("parent"),
        0,
        AttentionState::running_at(Timestamp::from_epoch_millis(50)),
    );
    let child_b = snap_child(
        "child_b",
        Some("parent"),
        0,
        AttentionState::running_at(Timestamp::from_epoch_millis(10)),
    );
    let out = reclassify(vec![parent, child_a, child_b], now, Window::All);
    let parent_out = out
        .iter()
        .find(|s| s.session_id.native_id == "parent")
        .unwrap();
    assert_eq!(
        parent_out.attention,
        AttentionState::running_at(Timestamp::from_epoch_millis(10))
    );
}
#[test]
fn unavailable_observation_is_not_demoted_or_parent_promoted() {
    let now = Timestamp::from_epoch_millis(90 * 60_000);
    let mut parent = snap_child(
        "parent",
        None,
        0,
        AttentionState::Idle {
            last_update: Timestamp::from_epoch_millis(0),
        },
    );
    let mut child = snap_child(
        "child",
        Some("parent"),
        0,
        AttentionState::running_at(Timestamp::from_epoch_millis(0)),
    );
    parent.observation = ObservationStatus::Unavailable;
    child.observation = ObservationStatus::Unavailable;
    let out = reclassify(vec![parent, child], now, Window::Minutes(1));
    let parent_out = out
        .iter()
        .find(|s| s.session_id.native_id == "parent")
        .unwrap();
    assert_eq!(parent_out.observation, ObservationStatus::Unavailable);
    assert!(matches!(parent_out.attention, AttentionState::Idle { .. }));
}
