use super::*;
use crate::naming::LiveSession;
use crate::snapshot::HarnessKind;
use std::collections::HashMap;
use std::path::PathBuf;

const KIND: HarnessKind = HarnessKind("test");

fn no_activity(
) -> HashMap<SessionId, [crate::mosaic::ActivityCell; crate::mosaic::ACTIVITY_BUCKETS]> {
    HashMap::new()
}

fn sid(id: &str) -> SessionId {
    SessionId::new(KIND, id)
}

fn pid(path: &str) -> ProjectId {
    ProjectId::from_canonical(PathBuf::from(path))
}

fn base_snapshot(
    session_id: SessionId,
    project_id: ProjectId,
    attention: AttentionState,
) -> SessionSnapshot {
    SessionSnapshot {
        session_id,
        project_id,
        parent_id: None,
        attention,
        current_action: None,
        wire_title: None,
        final_assistant_text: None,
        last_user_prompt: None,
        files_touched: vec![],
        recent_actions: vec![],
        created_at: Timestamp::from_epoch_millis(0),
        last_updated: Timestamp::from_epoch_millis(0),
    }
}

#[test]
fn groups_by_project_in_first_appearance_order() {
    let now = Timestamp::from_epoch_millis(10_000);
    let mut naming = NamingClaimMap::new();
    let sessions = vec![
        base_snapshot(
            sid("s1"),
            pid("/tmp/proj-b"),
            AttentionState::Running {
                turn_started: Timestamp::from_epoch_millis(0),
            },
        ),
        base_snapshot(
            sid("s2"),
            pid("/tmp/proj-a"),
            AttentionState::Running {
                turn_started: Timestamp::from_epoch_millis(0),
            },
        ),
        base_snapshot(
            sid("s3"),
            pid("/tmp/proj-b"),
            AttentionState::Running {
                turn_started: Timestamp::from_epoch_millis(0),
            },
        ),
    ];
    naming.claim_batch(vec![
        LiveSession {
            project_id: pid("/tmp/proj-b"),
            session_id: sid("s1"),
            created_at: Timestamp::from_epoch_millis(0),
        },
        LiveSession {
            project_id: pid("/tmp/proj-a"),
            session_id: sid("s2"),
            created_at: Timestamp::from_epoch_millis(1),
        },
        LiveSession {
            project_id: pid("/tmp/proj-b"),
            session_id: sid("s3"),
            created_at: Timestamp::from_epoch_millis(2),
        },
    ]);

    let projects = build_projects(&sessions, &naming, now, &no_activity());
    assert_eq!(projects.len(), 2);
    assert_eq!(projects[0].name, "proj-b");
    assert_eq!(projects[0].sessions.len(), 2);
    assert_eq!(projects[1].name, "proj-a");
    assert_eq!(projects[1].sessions.len(), 1);
}

#[test]
fn subagents_fold_into_parent_not_a_separate_project_entry() {
    let now = Timestamp::from_epoch_millis(10_000);
    let naming = NamingClaimMap::new();
    let parent = base_snapshot(
        sid("parent"),
        pid("/tmp/proj"),
        AttentionState::Running {
            turn_started: Timestamp::from_epoch_millis(0),
        },
    );
    let mut child = base_snapshot(
        sid("child"),
        pid("/tmp/proj"),
        AttentionState::Running {
            turn_started: Timestamp::from_epoch_millis(0),
        },
    );
    child.parent_id = Some(sid("parent"));
    child.current_action = Some("editing: foo.rs".into());

    let projects = build_projects(&[parent, child], &naming, now, &no_activity());
    assert_eq!(projects.len(), 1);
    assert_eq!(
        projects[0].sessions.len(),
        1,
        "subagent must not appear as a top-level session"
    );
    assert_eq!(projects[0].sessions[0].subs.len(), 1);
    assert_eq!(projects[0].sessions[0].subs[0].action, "editing: foo.rs");
}

#[test]
fn elapsed_time_is_computed_at_call_time_from_stored_timestamp() {
    let naming = NamingClaimMap::new();
    let snap = base_snapshot(
        sid("s1"),
        pid("/tmp/proj"),
        AttentionState::Running {
            turn_started: Timestamp::from_epoch_millis(0),
        },
    );

    let projects_early = build_projects(
        std::slice::from_ref(&snap),
        &naming,
        Timestamp::from_epoch_millis(5_000),
        &no_activity(),
    );
    assert_eq!(projects_early[0].sessions[0].age, "5s");

    let projects_later = build_projects(
        &[snap],
        &naming,
        Timestamp::from_epoch_millis(65_000),
        &no_activity(),
    );
    assert_eq!(projects_later[0].sessions[0].age, "1m");
}

#[test]
fn idle_subagents_are_excluded_from_the_parent_subs_list() {
    let now = Timestamp::from_epoch_millis(10_000);
    let naming = NamingClaimMap::new();
    let parent = base_snapshot(
        sid("parent"),
        pid("/tmp/proj"),
        AttentionState::Running {
            turn_started: Timestamp::from_epoch_millis(0),
        },
    );
    let mut finished_child = base_snapshot(
        sid("finished"),
        pid("/tmp/proj"),
        AttentionState::Idle {
            last_update: Timestamp::from_epoch_millis(0),
        },
    );
    finished_child.parent_id = Some(sid("parent"));
    let mut live_child = base_snapshot(
        sid("live"),
        pid("/tmp/proj"),
        AttentionState::Running {
            turn_started: Timestamp::from_epoch_millis(0),
        },
    );
    live_child.parent_id = Some(sid("parent"));

    let projects = build_projects(
        &[parent, finished_child, live_child],
        &naming,
        now,
        &no_activity(),
    );
    assert_eq!(
        projects[0].sessions[0].subs.len(),
        1,
        "an idle (finished) subagent must not appear in the parent's subs list"
    );
    assert_eq!(projects[0].sessions[0].subs[0].nick, sid("live").native_id);
}

#[test]
fn question_and_plain_needs_you_map_to_distinct_states() {
    let naming = NamingClaimMap::new();
    let now = Timestamp::from_epoch_millis(120_000);
    let question = base_snapshot(
        sid("q"),
        pid("/tmp/proj"),
        AttentionState::NeedsYou {
            kind: NeedsKind::Question,
            turn_ended: Timestamp::from_epoch_millis(0),
        },
    );
    let plain = base_snapshot(
        sid("p"),
        pid("/tmp/proj"),
        AttentionState::NeedsYou {
            kind: NeedsKind::Nudge,
            turn_ended: Timestamp::from_epoch_millis(0),
        },
    );
    let projects = build_projects(&[question, plain], &naming, now, &no_activity());
    assert_eq!(projects[0].sessions[0].state, State::Question);
    assert_eq!(projects[0].sessions[1].state, State::NeedsYou);
    assert_eq!(projects[0].sessions[0].wait_m, Some(2));
}

#[test]
fn permission_needs_kind_maps_to_its_own_distinct_state() {
    // Item 8: NeedsKind::Permission must reach its own State::Permission —
    // never collapsed into State::Question or State::NeedsYou.
    let naming = NamingClaimMap::new();
    let now = Timestamp::from_epoch_millis(120_000);
    let permission = base_snapshot(
        sid("perm"),
        pid("/tmp/proj"),
        AttentionState::NeedsYou {
            kind: NeedsKind::Permission,
            turn_ended: Timestamp::from_epoch_millis(0),
        },
    );
    let projects = build_projects(&[permission], &naming, now, &no_activity());
    assert_eq!(projects[0].sessions[0].state, State::Permission);
    assert_eq!(projects[0].sessions[0].wait_m, Some(2));
}
