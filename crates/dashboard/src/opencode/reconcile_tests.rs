use super::*;
use crate::adapter::SessionEvent;
use crate::project_identity::DirResolver;
use opencode_client::{SessionLocation, SessionTime};
use std::io;
use std::path::PathBuf;

/// A resolver that never touches the filesystem or spawns `git` — every
/// directory maps to itself. Keeps these tests fixture-only, no
/// dependency on this repo's own working tree.
#[derive(Default, Clone, Copy)]
struct IdentityResolver;
impl DirResolver for IdentityResolver {
    fn resolve(&self, dir: &Path) -> io::Result<PathBuf> {
        Ok(dir.to_path_buf())
    }
}

fn fixture_session(
    id: &str,
    outcome: Option<&str>,
    updated: i64,
    idle: Option<i64>,
) -> SessionInfo {
    SessionInfo {
        id: id.to_string(),
        outcome: outcome.map(str::to_string),
        time: SessionTime {
            created: 1_000,
            updated,
            idle,
        },
        cost: 0.0,
        tokens: serde_json::json!({}),
        title: Some(format!("title-{id}")),
        location: Some(SessionLocation {
            directory: "/tmp/project-a".to_string(),
        }),
        project_id: None,
        subpath: None,
        parent_id: None,
    }
}

#[test]
fn running_session_gets_running_attention_state() {
    let info = fixture_session("ses_1", None, 2_000, None);
    let mut sessions = HashMap::new();
    let mut cache = ProjectIdentityCache::new(IdentityResolver);
    let snap = upsert_snapshot(&mut sessions, &mut cache, &info, None);
    assert!(matches!(snap.attention, AttentionState::Running { .. }));
}

#[test]
fn stopped_session_with_question_text_gets_needs_you_question() {
    let info = fixture_session("ses_2", Some("succeeded"), 5_000, Some(5_000));
    let messages = vec![Message {
        kind: "assistant".to_string(),
        time: opencode_client::MessageTime { created: 4_000 },
        content: vec![opencode_client::MessagePart {
            kind: "text".to_string(),
            text: Some("Which file should I delete?".to_string()),
        }],
        error: None,
    }];
    let mut sessions = HashMap::new();
    let mut cache = ProjectIdentityCache::new(IdentityResolver);
    let snap = upsert_snapshot(&mut sessions, &mut cache, &info, Some(&messages));
    match snap.attention {
        AttentionState::NeedsYou { kind, turn_ended } => {
            assert_eq!(kind, NeedsKind::Question);
            assert_eq!(turn_ended, Timestamp::from_epoch_millis(5_000));
        }
        other => panic!("expected NeedsYou, got {other:?}"),
    }
    assert_eq!(
        snap.final_assistant_text.as_deref(),
        Some("Which file should I delete?")
    );
}

#[test]
fn stopped_session_without_question_text_gets_plain_needs_you() {
    let info = fixture_session("ses_3", Some("succeeded"), 5_000, Some(5_000));
    let messages = vec![Message {
        kind: "assistant".to_string(),
        time: opencode_client::MessageTime { created: 4_000 },
        content: vec![opencode_client::MessagePart {
            kind: "text".to_string(),
            text: Some("Done, all tests pass.".to_string()),
        }],
        error: None,
    }];
    let mut sessions = HashMap::new();
    let mut cache = ProjectIdentityCache::new(IdentityResolver);
    let snap = upsert_snapshot(&mut sessions, &mut cache, &info, Some(&messages));
    match snap.attention {
        AttentionState::NeedsYou { kind, .. } => assert_eq!(kind, NeedsKind::Nudge),
        other => panic!("expected NeedsYou, got {other:?}"),
    }
}

#[test]
fn pending_question_wins_over_wire_running_state() {
    // The wire still says running (outcome absent) — this is exactly what
    // opencode reports while its built-in `question` tool sits unanswered
    // — but the adapter's own tracked state has seen that tool call, and
    // that harness-reported fact must win.
    let info = fixture_session("ses_q", None, 2_000, None);
    let session_id = SessionId::new(KIND, "ses_q".to_string());
    let project_id = ProjectId::from_uncanonicalized(Path::new("/tmp/project-a"));
    let tracked = TrackedSession {
        awaiting_question_since: Some(Timestamp::from_epoch_millis(1_500)),
        ..Default::default()
    };

    let snap = build_snapshot(&session_id, &project_id, &info, &tracked, None);

    match snap.attention {
        AttentionState::NeedsYou { kind, turn_ended } => {
            assert_eq!(kind, NeedsKind::Question);
            assert_eq!(turn_ended, Timestamp::from_epoch_millis(1_500));
        }
        other => panic!("expected NeedsYou, got {other:?}"),
    }
}

#[test]
fn running_session_with_no_pending_question_is_unaffected() {
    let info = fixture_session("ses_r", None, 2_000, None);
    let session_id = SessionId::new(KIND, "ses_r".to_string());
    let project_id = ProjectId::from_uncanonicalized(Path::new("/tmp/project-a"));
    let tracked = TrackedSession::default();

    let snap = build_snapshot(&session_id, &project_id, &info, &tracked, None);

    assert!(matches!(snap.attention, AttentionState::Running { .. }));
}

#[test]
fn completed_turn_question_heuristic_is_unaffected_by_pending_question_field() {
    // A finished turn's own `looks_like_question` path over the final
    // assistant text must still work exactly as before when there is no
    // pending `question` tool call recorded.
    let info = fixture_session("ses_done", Some("succeeded"), 5_000, Some(5_000));
    let session_id = SessionId::new(KIND, "ses_done".to_string());
    let project_id = ProjectId::from_uncanonicalized(Path::new("/tmp/project-a"));
    let tracked = TrackedSession::default();
    let messages = vec![Message {
        kind: "assistant".to_string(),
        time: opencode_client::MessageTime { created: 4_000 },
        content: vec![opencode_client::MessagePart {
            kind: "text".to_string(),
            text: Some("Which file should I delete?".to_string()),
        }],
        error: None,
    }];

    let snap = build_snapshot(&session_id, &project_id, &info, &tracked, Some(&messages));

    match snap.attention {
        AttentionState::NeedsYou { kind, turn_ended } => {
            assert_eq!(kind, NeedsKind::Question);
            assert_eq!(turn_ended, Timestamp::from_epoch_millis(5_000));
        }
        other => panic!("expected NeedsYou, got {other:?}"),
    }
}

#[test]
fn parent_id_carries_through_to_snapshot() {
    let mut info = fixture_session("ses_child", None, 2_000, None);
    info.parent_id = Some("ses_parent".to_string());
    let mut sessions = HashMap::new();
    let mut cache = ProjectIdentityCache::new(IdentityResolver);
    let snap = upsert_snapshot(&mut sessions, &mut cache, &info, None);
    assert_eq!(snap.parent_id.unwrap().native_id, "ses_parent");
}

// --- AC6: reconcile sweep alone, no SSE, still produces a correct
// snapshot on the next pass ---

#[test]
fn sweep_alone_reflects_a_session_that_only_ever_arrived_via_sweep() {
    // Simulates a dashboard that just started (or reconnected) with no
    // SSE history at all for this session — `sessions` starts empty,
    // nothing but two consecutive sweeps ever touches it.
    let mut sessions = HashMap::new();
    let mut cache = ProjectIdentityCache::new(IdentityResolver);
    let messages = HashMap::new();

    let first = vec![fixture_session("ses_a", None, 1_000, None)];
    let events1 = sweep(&mut sessions, &mut cache, &first, &messages);
    assert_eq!(events1.len(), 1);
    assert!(
        matches!(&events1[0], SessionEvent::Snapshot(s) if matches!(s.attention, AttentionState::Running { .. }))
    );

    // The session's turn ends between sweeps; SSE never told us —
    // only the next sweep's fresh SessionInfo did.
    let second = vec![fixture_session(
        "ses_a",
        Some("succeeded"),
        3_000,
        Some(3_000),
    )];
    let events2 = sweep(&mut sessions, &mut cache, &second, &messages);
    assert_eq!(events2.len(), 1);
    match &events2[0] {
        SessionEvent::Snapshot(s) => {
            assert!(matches!(s.attention, AttentionState::NeedsYou { .. }));
            assert_eq!(s.last_updated, Timestamp::from_epoch_millis(3_000));
        }
        other => panic!("expected a snapshot, got {other:?}"),
    }
}

// --- AC7: tombstone fires when a previously-known session vanishes ---

#[test]
fn sweep_emits_gone_tombstone_for_a_vanished_session() {
    let mut sessions = HashMap::new();
    let mut cache = ProjectIdentityCache::new(IdentityResolver);
    let messages = HashMap::new();

    let first = vec![
        fixture_session("ses_a", None, 1_000, None),
        fixture_session("ses_b", None, 1_000, None),
    ];
    let events1 = sweep(&mut sessions, &mut cache, &first, &messages);
    assert_eq!(events1.len(), 2);
    assert_eq!(sessions.len(), 2);

    // ses_b no longer appears in GET /api/session.
    let second = vec![fixture_session("ses_a", None, 2_000, None)];
    let events2 = sweep(&mut sessions, &mut cache, &second, &messages);

    let gone_ids: Vec<&SessionId> = events2
        .iter()
        .filter_map(|e| match e {
            SessionEvent::Gone(id) => Some(id),
            _ => None,
        })
        .collect();
    assert_eq!(gone_ids.len(), 1);
    assert_eq!(gone_ids[0].native_id, "ses_b");

    let snapshot_ids: Vec<&SessionId> = events2
        .iter()
        .filter_map(|e| match e {
            SessionEvent::Snapshot(s) => Some(&s.session_id),
            _ => None,
        })
        .collect();
    assert_eq!(snapshot_ids.len(), 1);
    assert_eq!(snapshot_ids[0].native_id, "ses_a");

    // The tombstoned session is dropped from tracked state — it can't
    // leak its claim forever (visuals.md R6.8's release-path concern).
    assert_eq!(sessions.len(), 1);
    assert!(!sessions.contains_key(gone_ids[0]));
}

#[test]
fn sweep_does_not_tombstone_a_session_still_present() {
    let mut sessions = HashMap::new();
    let mut cache = ProjectIdentityCache::new(IdentityResolver);
    let messages = HashMap::new();

    let first = vec![fixture_session("ses_a", None, 1_000, None)];
    sweep(&mut sessions, &mut cache, &first, &messages);

    let second = vec![fixture_session("ses_a", None, 2_000, None)];
    let events2 = sweep(&mut sessions, &mut cache, &second, &messages);

    assert!(events2
        .iter()
        .all(|e| matches!(e, SessionEvent::Snapshot(_))));
}

#[test]
fn upsert_snapshot_never_tombstones_other_sessions() {
    // The SSE fast path calls upsert_snapshot for one session at a
    // time; it must never behave like a sweep that treats every other
    // tracked session as gone.
    let mut sessions = HashMap::new();
    let mut cache = ProjectIdentityCache::new(IdentityResolver);
    let messages = HashMap::new();
    let first = vec![
        fixture_session("ses_a", None, 1_000, None),
        fixture_session("ses_b", None, 1_000, None),
    ];
    sweep(&mut sessions, &mut cache, &first, &messages);
    assert_eq!(sessions.len(), 2);

    let updated_a = fixture_session("ses_a", None, 2_000, None);
    upsert_snapshot(&mut sessions, &mut cache, &updated_a, None);

    assert_eq!(sessions.len(), 2, "ses_b must still be tracked");
}
