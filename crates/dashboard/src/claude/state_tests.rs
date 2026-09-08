use super::*;
use crate::claude::hook::{
    ClaudeHookRecord, ReceivedAt, SessionEndReason, SessionStartSource, ENVELOPE_PROTOCOL_VERSION,
};
use std::io;
use std::path::PathBuf;

/// A resolver that never touches the filesystem or spawns `git`: every
/// directory maps to itself. Keeps the transition tests fixture-only.
#[derive(Debug, Default, Clone, Copy)]
struct IdentityResolver;
impl DirResolver for IdentityResolver {
    fn resolve(&self, dir: &Path) -> io::Result<PathBuf> {
        Ok(dir.to_path_buf())
    }
}

/// A resolver that fails for exactly the directory marked in `failing`.
#[derive(Debug, Default, Clone)]
struct SelectiveResolver {
    failing: PathBuf,
}
impl DirResolver for SelectiveResolver {
    fn resolve(&self, dir: &Path) -> io::Result<PathBuf> {
        if dir == self.failing {
            Err(io::Error::new(
                io::ErrorKind::NotFound,
                "fixture dir missing",
            ))
        } else {
            Ok(dir.to_path_buf())
        }
    }
}

const R1: u64 = 1_700_000_000_100;
const R2: u64 = 1_700_000_000_200;
const R3: u64 = 1_700_000_000_300;
const R4: u64 = 1_700_000_000_400;

fn envelope(event: ClaudeEvent, session: &str, cwd: &str, received_at: u64) -> ClaudeIpcEnvelope {
    ClaudeIpcEnvelope {
        protocol_version: ENVELOPE_PROTOCOL_VERSION,
        record: ClaudeHookRecord {
            session_id: session.to_string(),
            cwd: cwd.to_string(),
            event,
            received_at: ReceivedAt(received_at),
        },
    }
}

fn start(session: &str, cwd: &str, received_at: u64) -> ClaudeIpcEnvelope {
    start_from(session, cwd, Some(SessionStartSource::Startup), received_at)
}

fn start_from(
    session: &str,
    cwd: &str,
    source: Option<SessionStartSource>,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::SessionStart {
            source,
            model: None,
        },
        session,
        cwd,
        received_at,
    )
}

fn prompt(session: &str, cwd: &str, text: &str, received_at: u64) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::UserPromptSubmit {
            prompt: text.to_string(),
        },
        session,
        cwd,
        received_at,
    )
}

fn pre_tool(
    session: &str,
    cwd: &str,
    tool_name: &str,
    agent_id: Option<&str>,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::PreToolUse {
            tool_name: tool_name.to_string(),
            tool_use_id: "call-1".to_string(),
            tool_input: "{}".to_string(),
            prompt_id: None,
            agent_id: agent_id.map(str::to_string),
            agent_type: None,
        },
        session,
        cwd,
        received_at,
    )
}

/// Like `pre_tool`, but with an explicit `tool_input` string — for tests
/// that need `action_line::render_action_line` to actually extract an
/// object (finding 2, items 5(a)-(e)/(g)/(h)/(i)).
fn pre_tool_with_input(
    session: &str,
    cwd: &str,
    tool_name: &str,
    tool_input: &str,
    agent_id: Option<&str>,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::PreToolUse {
            tool_name: tool_name.to_string(),
            tool_use_id: "call-1".to_string(),
            tool_input: tool_input.to_string(),
            prompt_id: None,
            agent_id: agent_id.map(str::to_string),
            agent_type: None,
        },
        session,
        cwd,
        received_at,
    )
}

fn stop(session: &str, cwd: &str, agent_id: Option<&str>, received_at: u64) -> ClaudeIpcEnvelope {
    stop_with_message(session, cwd, "done", agent_id, received_at)
}

fn stop_with_message(
    session: &str,
    cwd: &str,
    last_assistant_message: &str,
    agent_id: Option<&str>,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::Stop {
            last_assistant_message: last_assistant_message.to_string(),
            agent_id: agent_id.map(str::to_string),
            agent_type: None,
        },
        session,
        cwd,
        received_at,
    )
}

fn stop_failure(session: &str, cwd: &str, received_at: u64) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::StopFailure { error_type: None },
        session,
        cwd,
        received_at,
    )
}

fn permission_request(
    session: &str,
    cwd: &str,
    tool_use_id: &str,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::PermissionRequest {
            tool_name: "Bash".to_string(),
            tool_use_id: Some(tool_use_id.to_string()),
            tool_input: "{}".to_string(),
            prompt_id: None,
        },
        session,
        cwd,
        received_at,
    )
}

/// Like `permission_request`, but with an explicit `tool_name`/
/// `tool_input` — for the finding-4 test that checks the synthesized
/// `"allow: <command>"` text (item 10(b)).
fn permission_request_with_input(
    session: &str,
    cwd: &str,
    tool_name: &str,
    tool_input: &str,
    tool_use_id: &str,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::PermissionRequest {
            tool_name: tool_name.to_string(),
            tool_use_id: Some(tool_use_id.to_string()),
            tool_input: tool_input.to_string(),
            prompt_id: None,
        },
        session,
        cwd,
        received_at,
    )
}

fn permission_denied(
    session: &str,
    cwd: &str,
    tool_use_id: &str,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::PermissionDenied {
            tool_name: "Bash".to_string(),
            tool_use_id: tool_use_id.to_string(),
            denial_reason: Some("policy forbids it".to_string()),
        },
        session,
        cwd,
        received_at,
    )
}

fn post_tool(
    session: &str,
    cwd: &str,
    tool_name: &str,
    tool_use_id: &str,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::PostToolUse {
            tool_name: tool_name.to_string(),
            tool_use_id: tool_use_id.to_string(),
            tool_input: "{}".to_string(),
            tool_response: "ok".to_string(),
            prompt_id: None,
            agent_id: None,
            agent_type: None,
        },
        session,
        cwd,
        received_at,
    )
}

fn post_tool_failure(
    session: &str,
    cwd: &str,
    tool_use_id: &str,
    agent_id: Option<&str>,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::PostToolUseFailure {
            tool_name: "Bash".to_string(),
            tool_use_id: tool_use_id.to_string(),
            tool_input: "{}".to_string(),
            error: "failed".to_string(),
            error_type: None,
            agent_id: agent_id.map(str::to_string),
            agent_type: None,
        },
        session,
        cwd,
        received_at,
    )
}

fn elicitation(session: &str, cwd: &str, tool_use_id: &str, received_at: u64) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::Elicitation {
            tool_use_id: tool_use_id.to_string(),
            server_name: "my-mcp-server".to_string(),
            elicitation_request: "confirm deletion?".to_string(),
        },
        session,
        cwd,
        received_at,
    )
}

fn elicitation_result(
    session: &str,
    cwd: &str,
    tool_use_id: &str,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::ElicitationResult {
            tool_use_id: tool_use_id.to_string(),
            server_name: "my-mcp-server".to_string(),
            user_response: "yes, delete it".to_string(),
        },
        session,
        cwd,
        received_at,
    )
}

fn notification(session: &str, cwd: &str, received_at: u64) -> ClaudeIpcEnvelope {
    notification_typed(session, cwd, None, received_at)
}

fn notification_typed(
    session: &str,
    cwd: &str,
    notification_type: Option<&str>,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    notification_typed_with_message(session, cwd, notification_type, "idle", received_at)
}

/// Like `notification_typed`, but with an explicit `notification_message` —
/// for the tests proving the blank-body fix (a `Notification`-only
/// permission/question, with no `PermissionRequest`/`Elicitation`, must show
/// its own message rather than nothing).
fn notification_typed_with_message(
    session: &str,
    cwd: &str,
    notification_type: Option<&str>,
    notification_message: &str,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::Notification {
            notification_type: notification_type.map(str::to_string),
            notification_message: notification_message.to_string(),
            prompt_id: None,
        },
        session,
        cwd,
        received_at,
    )
}

#[test]
fn legacy_state_ignores_prompt_id_without_changing_any_transition() {
    let events = vec![
        pre_tool("sess-1", "/work/proj", "Bash", None, R1),
        post_tool("sess-1", "/work/proj", "Bash", "call-1", R2),
        permission_request("sess-1", "/work/proj", "call-1", R3),
        notification_typed_with_message(
            "sess-1",
            "/work/proj",
            Some("permission_prompt"),
            "waiting",
            R4,
        ),
    ];
    for event in events {
        let baseline = single_snapshot(ClaudeState::new(IdentityResolver).process(&event));
        let mut with_prompt = event.clone();
        match &mut with_prompt.record.event {
            ClaudeEvent::PreToolUse { prompt_id, .. }
            | ClaudeEvent::PostToolUse { prompt_id, .. }
            | ClaudeEvent::PermissionRequest { prompt_id, .. }
            | ClaudeEvent::Notification { prompt_id, .. } => {
                *prompt_id = Some("private-prompt".to_string());
            }
            _ => unreachable!("the fixture must use an affected legacy variant"),
        }
        let changed = single_snapshot(ClaudeState::new(IdentityResolver).process(&with_prompt));
        assert_eq!(changed, baseline, "legacy state must ignore prompt_id");
    }
}

fn subagent_start(session: &str, cwd: &str, agent_id: &str, received_at: u64) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::SubagentStart {
            agent_id: agent_id.to_string(),
            agent_type: Some("general-purpose".to_string()),
            agent_prompt: "investigate the flaky test".to_string(),
        },
        session,
        cwd,
        received_at,
    )
}

fn subagent_stop(session: &str, cwd: &str, agent_id: &str, received_at: u64) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::SubagentStop {
            agent_id: agent_id.to_string(),
            agent_type: None,
            last_assistant_message: "found it".to_string(),
            stop_reason: Some("completed".to_string()),
        },
        session,
        cwd,
        received_at,
    )
}

fn end(session: &str, cwd: &str, received_at: u64) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::SessionEnd {
            reason: Some(SessionEndReason::Other),
        },
        session,
        cwd,
        received_at,
    )
}

fn ts(millis: u64) -> Timestamp {
    Timestamp::from_epoch_millis(millis as i64)
}

fn single_snapshot(events: Vec<SessionEvent>) -> SessionSnapshot {
    match events.as_slice() {
        [SessionEvent::Snapshot(snapshot)] => (**snapshot).clone(),
        other => panic!("expected one snapshot, got {other:?}"),
    }
}

fn assert_no_content(snapshot: &SessionSnapshot) {
    assert_eq!(snapshot.current_action, None);
    assert_eq!(snapshot.wire_title, None);
    assert_eq!(snapshot.final_assistant_text, None);
    assert_eq!(snapshot.last_user_prompt, None);
    assert!(snapshot.files_touched.is_empty());
    assert!(snapshot.recent_actions.is_empty());
}

// --- Top-level lifecycle mapping (SessionStart/StopFailure/SessionEnd,
// unchanged from the original three-event contract) ---

#[test]
fn session_start_admits_idle_with_no_content() {
    let mut state = ClaudeState::new(IdentityResolver);
    let snapshot = single_snapshot(state.process(&start("sess-1", "/work/proj", R1)));

    assert_eq!(snapshot.session_id.harness, KIND);
    assert_eq!(snapshot.session_id.native_id, "sess-1");
    assert_eq!(snapshot.parent_id, None);
    assert_eq!(snapshot.project_id.as_path(), Path::new("/work/proj"));
    assert_eq!(
        snapshot.attention,
        AttentionState::Idle {
            last_update: ts(R1)
        }
    );
    assert_eq!(snapshot.created_at, ts(R1));
    assert_eq!(snapshot.last_updated, ts(R1));
    assert_no_content(&snapshot);
}

#[test]
fn tracked_session_start_resets_idle_for_every_reset_source() {
    for source in [
        Some(SessionStartSource::Startup),
        Some(SessionStartSource::Clear),
        Some(SessionStartSource::Fork),
        None,
    ] {
        let mut state = ClaudeState::new(IdentityResolver);
        state.process(&start("sess-1", "/work/proj", R1));
        state.process(&prompt("sess-1", "/work/proj", "go", R2));
        let snapshot =
            single_snapshot(state.process(&start_from("sess-1", "/work/proj", source, R3)));
        assert_eq!(
            snapshot.attention,
            AttentionState::Idle {
                last_update: ts(R3)
            },
            "reset source {source:?} must enter a new Idle projection"
        );
    }
}

#[test]
fn tracked_resume_compact_and_noop_notifications_preserve_idle_since() {
    let mut state = ClaudeState::new(IdentityResolver);
    let initial = single_snapshot(state.process(&start("sess-1", "/work/proj", R1)));
    assert_eq!(
        initial.attention,
        AttentionState::Idle {
            last_update: ts(R1)
        }
    );

    for event in [
        start_from("sess-1", "/work/proj", Some(SessionStartSource::Resume), R2),
        start_from(
            "sess-1",
            "/work/proj",
            Some(SessionStartSource::Compact),
            R3,
        ),
        notification("sess-1", "/work/proj", R4),
        permission_denied("sess-1", "/work/proj", "unmatched", R4 + 1),
        elicitation_result("sess-1", "/work/proj", "unmatched", R4 + 2),
    ] {
        let snapshot = single_snapshot(state.process(&event));
        assert_eq!(
            snapshot.attention,
            AttentionState::Idle {
                last_update: ts(R1)
            },
            "preserved Idle must retain its original receipt"
        );
    }
}

#[test]
fn unmatched_elicitation_result_preserves_needs_you() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&elicitation("sess-1", "/work/proj", "real", R1));
    let snapshot =
        single_snapshot(state.process(&elicitation_result("sess-1", "/work/proj", "other", R2)));
    assert_eq!(
        snapshot.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Question,
            turn_ended: ts(R1),
        }
    );
}

#[test]
fn post_tool_use_and_failure_clear_turn_ended_but_preserve_unrelated_pending_id() {
    for failure in [false, true] {
        let mut state = ClaudeState::new(IdentityResolver);
        state.process(&prompt("sess-1", "/work/proj", "go", R1));
        state.process(&permission_request("sess-1", "/work/proj", "real", R2));
        let event = if failure {
            post_tool_failure("sess-1", "/work/proj", "other", None, R3)
        } else {
            post_tool("sess-1", "/work/proj", "Bash", "other", R3)
        };
        let snapshot = single_snapshot(state.process(&event));
        assert_eq!(
            snapshot.attention,
            AttentionState::Running {
                turn_started: ts(R1)
            },
            "unmatched post-tool event must perform its own Running transition"
        );
        assert_eq!(
            state
                .sessions
                .get(&SessionId::new(KIND, "sess-1"))
                .and_then(|tracked| tracked.pending_tool_use_id.as_deref()),
            Some("real"),
            "unmatched post-tool event must retain the unrelated pending id"
        );
        let waiting = single_snapshot(state.process(&notification("sess-1", "/work/proj", R4)));
        assert_eq!(
            waiting.attention,
            AttentionState::Running {
                turn_started: ts(R1)
            },
            "pending correlation must not manufacture NeedsYou"
        );
    }
}

#[test]
fn post_tool_failure_without_pending_id_uses_receipt_fallback_without_inventing_pending_state() {
    let mut state = ClaudeState::new(IdentityResolver);
    let snapshot = single_snapshot(state.process(&post_tool_failure(
        "sess-1",
        "/work/proj",
        "call-1",
        None,
        R2,
    )));
    assert_eq!(
        snapshot.attention,
        AttentionState::Running {
            turn_started: ts(R2)
        }
    );
    assert_eq!(
        state
            .sessions
            .get(&SessionId::new(KIND, "sess-1"))
            .and_then(|tracked| tracked.pending_tool_use_id.as_deref()),
        None,
        "a post-tool failure without pending state must not invent one"
    );
}

#[test]
fn post_tool_failure_matching_pending_id_uses_retained_start_and_clears_pending() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    state.process(&permission_request("sess-1", "/work/proj", "real", R2));
    let snapshot = single_snapshot(state.process(&post_tool_failure(
        "sess-1",
        "/work/proj",
        "real",
        None,
        R3,
    )));
    assert_eq!(
        snapshot.attention,
        AttentionState::Running {
            turn_started: ts(R1)
        }
    );
}

#[test]
fn unrelated_subagent_post_tool_events_do_not_clear_top_level_pending() {
    for failure in [false, true] {
        let mut state = ClaudeState::new(IdentityResolver);
        state.process(&prompt("top", "/work/proj", "go", R1));
        state.process(&subagent_start("top", "/work/proj", "agent-1", R1));
        state.process(&permission_request("top", "/work/proj", "real", R2));
        let event = if failure {
            post_tool_failure("top", "/work/proj", "other", Some("agent-1"), R3)
        } else {
            let mut event = post_tool("top", "/work/proj", "Bash", "other", R3);
            if let ClaudeEvent::PostToolUse { agent_id, .. } = &mut event.record.event {
                *agent_id = Some("agent-1".to_string());
            }
            event
        };
        let subagent = single_snapshot(state.process(&event));
        assert_eq!(
            subagent.attention,
            AttentionState::Running {
                turn_started: ts(R1)
            }
        );
        let top = single_snapshot(state.process(&notification("top", "/work/proj", R4)));
        assert_eq!(
            top.attention,
            AttentionState::NeedsYou {
                kind: NeedsKind::Permission,
                turn_ended: ts(R2),
            },
            "unrelated subagent tool must not clear top-level pending state"
        );
    }
}

#[test]
fn stop_failure_as_first_event_admits_with_its_receipt_time() {
    let mut state = ClaudeState::new(IdentityResolver);
    let snapshot = single_snapshot(state.process(&stop_failure("sess-1", "/work/proj", R2)));

    assert_eq!(snapshot.created_at, ts(R2), "first event pins created_at");
    assert_eq!(
        snapshot.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Nudge,
            turn_ended: ts(R2)
        }
    );

    let events = state.process(&end("sess-1", "/work/proj", R3));
    assert!(matches!(events.as_slice(), [SessionEvent::Gone(id)] if id.native_id == "sess-1"));
}

#[test]
fn session_end_removes_state_and_emits_gone() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&start("sess-1", "/work/proj", R1));

    let events = state.process(&end("sess-1", "/work/proj", R3));
    assert!(matches!(events.as_slice(), [SessionEvent::Gone(id)] if id.native_id == "sess-1"));

    let fresh = single_snapshot(state.process(&start("sess-1", "/work/proj", R3)));
    assert_eq!(
        fresh.created_at,
        ts(R3),
        "re-admitted session restarts its clock"
    );
}

#[test]
fn session_end_for_a_never_seen_native_id_still_emits_gone() {
    let mut state = ClaudeState::new(IdentityResolver);
    let events = state.process(&end("never-seen", "/work/x", R3));
    assert!(matches!(events.as_slice(), [SessionEvent::Gone(id)] if id.native_id == "never-seen"));
}

// --- Activity mapping ---

#[test]
fn user_prompt_submit_starts_a_turn_and_records_the_prompt() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&start("sess-1", "/work/proj", R1));
    let snapshot =
        single_snapshot(state.process(&prompt("sess-1", "/work/proj", "fix the bug", R2)));
    assert_eq!(
        snapshot.attention,
        AttentionState::Running {
            turn_started: ts(R2)
        }
    );
    assert_eq!(snapshot.last_user_prompt.as_deref(), Some("fix the bug"));
}

#[test]
fn tool_events_are_running_and_populate_current_action() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    let snapshot = single_snapshot(state.process(&pre_tool_with_input(
        "sess-1",
        "/work/proj",
        "Edit",
        r#"{"file_path":"/work/proj/src/lib.rs"}"#,
        None,
        R2,
    )));
    assert_eq!(
        snapshot.attention,
        AttentionState::Running {
            turn_started: ts(R1)
        },
        "tool event reuses the turn's own start, not its own receipt"
    );
    assert_eq!(snapshot.current_action.as_deref(), Some("editing: lib.rs"));
    assert!(
        snapshot.recent_actions.is_empty(),
        "the first tool call of a turn has no previous current_action to push"
    );
}

// --- Finding 2, item 5(h)/5(i): the double-count bug and PostToolUse's
// non-effect on current_action/recent_actions ---

#[test]
fn two_consecutive_pre_tool_use_calls_ring_gains_only_the_first_line() {
    // Item 5(h): the ring gains exactly one entry (the first call's
    // line) and current_action reads the second call's line — proves
    // the double-count bug (pushing the bare tool name unconditionally
    // in addition to setting current_action) is fixed.
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    let first = single_snapshot(state.process(&pre_tool_with_input(
        "sess-1",
        "/work/proj",
        "Edit",
        r#"{"file_path":"/work/proj/src/lib.rs"}"#,
        None,
        R2,
    )));
    assert_eq!(first.current_action.as_deref(), Some("editing: lib.rs"));
    assert!(first.recent_actions.is_empty());

    let second = single_snapshot(state.process(&pre_tool_with_input(
        "sess-1",
        "/work/proj",
        "Bash",
        r#"{"command":"cargo test"}"#,
        None,
        R3,
    )));
    assert_eq!(
        second.current_action.as_deref(),
        Some("running: cargo test")
    );
    assert_eq!(
        second.recent_actions,
        vec!["editing: lib.rs".to_string()],
        "the ring holds only the first call's line — never a duplicate \
         of the second call's own current_action"
    );
}

#[test]
fn post_tool_use_following_pre_tool_use_leaves_current_and_recent_actions_untouched() {
    // Item 5(i): PostToolUse for the same call must not change
    // current_action or recent_actions at all — it only runs the
    // shared clear_pending_tool_use/attention-Running/routing logic.
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    let after_pre = single_snapshot(state.process(&pre_tool_with_input(
        "sess-1",
        "/work/proj",
        "Edit",
        r#"{"file_path":"/work/proj/src/lib.rs"}"#,
        None,
        R2,
    )));

    let after_post =
        single_snapshot(state.process(&post_tool("sess-1", "/work/proj", "Edit", "call-1", R3)));
    assert_eq!(
        after_post.current_action, after_pre.current_action,
        "PostToolUse must not change current_action"
    );
    assert_eq!(
        after_post.recent_actions, after_pre.recent_actions,
        "PostToolUse must not change recent_actions"
    );
}

#[test]
fn tool_event_without_a_prior_turn_falls_back_to_its_own_receipt() {
    let mut state = ClaudeState::new(IdentityResolver);
    let snapshot =
        single_snapshot(state.process(&pre_tool("sess-1", "/work/proj", "Edit", None, R1)));
    assert_eq!(
        snapshot.attention,
        AttentionState::Running {
            turn_started: ts(R1)
        }
    );
}

#[test]
fn recent_actions_ring_is_bounded_at_five_and_never_contains_current_action() {
    // Nine PreToolUse calls (tool-0..tool-8), each an unknown tool name
    // so every call renders "running: tool-N". Under the fixed
    // semantics, the ring holds only *previous* current_action values
    // (never the current one — snapshot.rs's own invariant) and stays
    // capped at 5.
    let mut state = ClaudeState::new(IdentityResolver);
    for (i, r) in (0..8).zip(R1..) {
        state.process(&pre_tool(
            "sess-1",
            "/work/proj",
            &format!("tool-{i}"),
            None,
            r,
        ));
    }
    let snapshot =
        single_snapshot(state.process(&pre_tool("sess-1", "/work/proj", "tool-8", None, R1 + 8)));
    assert_eq!(snapshot.current_action.as_deref(), Some("running: tool-8"));
    assert_eq!(snapshot.recent_actions.len(), 5);
    assert_eq!(
        snapshot.recent_actions,
        vec![
            "running: tool-3".to_string(),
            "running: tool-4".to_string(),
            "running: tool-5".to_string(),
            "running: tool-6".to_string(),
            "running: tool-7".to_string(),
        ],
        "the ring never includes tool-8, the current current_action"
    );
}

#[test]
fn permission_request_is_needs_you_permission() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    let snapshot = single_snapshot(state.process(&permission_request(
        "sess-1",
        "/work/proj",
        "call-perm",
        R2,
    )));
    assert_eq!(
        snapshot.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Permission,
            turn_ended: ts(R2)
        }
    );
}

#[test]
fn first_permission_request_then_matching_denial_starts_running_at_clear_receipt() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&permission_request("sess-1", "/work/proj", "call-perm", R1));

    let snapshot =
        single_snapshot(state.process(&permission_denied("sess-1", "/work/proj", "call-perm", R2)));
    assert_eq!(
        snapshot.attention,
        AttentionState::Running {
            turn_started: ts(R2)
        }
    );
}

#[test]
fn first_elicitation_then_matching_result_starts_running_at_clear_receipt() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&elicitation("sess-1", "/work/proj", "call-elicit", R1));

    let snapshot = single_snapshot(state.process(&elicitation_result(
        "sess-1",
        "/work/proj",
        "call-elicit",
        R2,
    )));
    assert_eq!(
        snapshot.attention,
        AttentionState::Running {
            turn_started: ts(R2)
        }
    );
}

#[test]
fn first_tool_event_retains_receipt_across_resume_and_compact() {
    for kind in ["pre", "post", "failure"] {
        let mut state = ClaudeState::new(IdentityResolver);
        let running = match kind {
            "pre" => {
                single_snapshot(state.process(&pre_tool("sess-1", "/work/proj", "Edit", None, R1)))
            }
            "post" => single_snapshot(state.process(&post_tool(
                "sess-1",
                "/work/proj",
                "Bash",
                "call-1",
                R1,
            ))),
            "failure" => single_snapshot(state.process(&post_tool_failure(
                "sess-1",
                "/work/proj",
                "call-1",
                None,
                R1,
            ))),
            _ => unreachable!(),
        };
        assert_eq!(
            running.attention,
            AttentionState::Running {
                turn_started: ts(R1)
            },
            "{kind} must retain its receipt as the turn basis"
        );

        for source in [SessionStartSource::Resume, SessionStartSource::Compact] {
            let snapshot = single_snapshot(state.process(&start_from(
                "sess-1",
                "/work/proj",
                Some(source),
                R2,
            )));
            assert_eq!(
                snapshot.attention,
                AttentionState::Running {
                    turn_started: ts(R1)
                },
                "{kind} basis must survive {source:?}"
            );
        }
    }
}

// --- R14 (advisor review round 2): generic tool_use_id exit-path ---

#[test]
fn approval_path_permission_request_then_post_tool_use_clears_to_running() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    let waiting = single_snapshot(state.process(&permission_request(
        "sess-1",
        "/work/proj",
        "call-approve",
        R2,
    )));
    assert_eq!(
        waiting.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Permission,
            turn_ended: ts(R2)
        }
    );
    assert_eq!(
        waiting.final_assistant_text.as_deref(),
        Some("allow: Bash"),
        "the fixture's tool_input (\"{{}}\") has no command field, so \
         this falls back to the bare tool name (item 7's fallback rule)"
    );

    // The same tool_use_id's PostToolUse (the tool actually running)
    // clears the pending permission and carries its own effect in the
    // same step — never stuck NeedsYou. Item 4: PostToolUse never sets
    // current_action, so it stays None here (no PreToolUse ever ran).
    let resumed = single_snapshot(state.process(&post_tool(
        "sess-1",
        "/work/proj",
        "Bash",
        "call-approve",
        R3,
    )));
    assert_eq!(
        resumed.attention,
        AttentionState::Running {
            turn_started: ts(R1)
        },
        "clearing reuses the turn's own start, not the clearing event's receipt"
    );
    assert_eq!(
        resumed.current_action, None,
        "PostToolUse never sets current_action (item 4)"
    );
    assert_eq!(
        resumed.final_assistant_text, None,
        "the approval path also clears the stale \"allow: X\" text \
         (item 9's rationale applies here too, not just \
         PermissionDenied/ElicitationResult — clear_pending_tool_use \
         clears it on any matching tool_use_id, whichever event carries \
         it)"
    );
}

#[test]
fn subagent_tool_call_clears_a_pending_permission_on_the_top_level_session() {
    // Regression: PermissionRequest/Elicitation carry no agent_id, so
    // pending_tool_use_id always lands on the TOP-level record — but a
    // tool event carrying agent_id routes to a *subagent* record. A
    // subagent's own permission-gated tool call must still clear the
    // top-level session's pending flag, or it gets stuck in NeedsYou
    // forever (the bug this test guards against).
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("top", "/work/proj", "go", R1));
    state.process(&subagent_start("top", "/work/proj", "agent-1", R1));
    let waiting =
        single_snapshot(state.process(&permission_request("top", "/work/proj", "call-1", R2)));
    assert_eq!(
        waiting.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Permission,
            turn_ended: ts(R2)
        }
    );

    // The subagent's own tool call (same tool_use_id — `pre_tool`'s
    // fixture hardcodes "call-1") routes to the SUBAGENT record, not
    // the top-level one that actually holds the pending flag.
    let subagent_snapshot =
        single_snapshot(state.process(&pre_tool("top", "/work/proj", "Edit", Some("agent-1"), R3)));
    assert_eq!(subagent_snapshot.session_id.native_id, "top:agent-1");
    assert_eq!(
        subagent_snapshot.attention,
        AttentionState::Running {
            turn_started: ts(R1)
        }
    );

    // The TOP-level session's own pending permission must have cleared
    // too. Observed via a Notification — which never changes attention
    // on its own — so the value below can only come from the clear
    // already applied by the subagent tool event above, not from this
    // event's own mapping.
    let top_after = single_snapshot(state.process(&notification("top", "/work/proj", R4)));
    assert_eq!(
        top_after.attention,
        AttentionState::Running {
            turn_started: ts(R1)
        },
        "top-level session must not be stuck in NeedsYou after a \
         subagent's permission-gated tool call"
    );
}

#[test]
fn denial_path_permission_request_then_permission_denied_clears_to_running() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    state.process(&permission_request("sess-1", "/work/proj", "call-deny", R2));

    let cleared =
        single_snapshot(state.process(&permission_denied("sess-1", "/work/proj", "call-deny", R3)));
    assert_eq!(
        cleared.attention,
        AttentionState::Running {
            turn_started: ts(R1)
        },
        "denial clears the pending permission back to Running, never stuck NeedsYou"
    );
}

#[test]
fn mismatched_tool_use_id_does_not_clear_the_pending_permission() {
    // PermissionDenied's only defined effect is the generic clear, so a
    // mismatched id must leave attention untouched — a clean way to
    // prove the wrong id has no effect at all, independent of any other
    // event kind's own attention mapping.
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    state.process(&permission_request("sess-1", "/work/proj", "call-real", R2));

    let still_waiting = single_snapshot(state.process(&permission_denied(
        "sess-1",
        "/work/proj",
        "call-other",
        R3,
    )));
    assert_eq!(
        still_waiting.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Permission,
            turn_ended: ts(R2)
        },
        "a denial for an unrelated tool_use_id must not clear this pending permission"
    );

    // The real matching id still clears afterward.
    let cleared =
        single_snapshot(state.process(&permission_denied("sess-1", "/work/proj", "call-real", R4)));
    assert_eq!(
        cleared.attention,
        AttentionState::Running {
            turn_started: ts(R1)
        }
    );
}

#[test]
fn elicitation_then_elicitation_result_clears_to_running() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    let waiting =
        single_snapshot(state.process(&elicitation("sess-1", "/work/proj", "call-elicit", R2)));
    assert_eq!(
        waiting.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Question,
            turn_ended: ts(R2)
        }
    );

    let cleared = single_snapshot(state.process(&elicitation_result(
        "sess-1",
        "/work/proj",
        "call-elicit",
        R3,
    )));
    assert_eq!(
        cleared.attention,
        AttentionState::Running {
            turn_started: ts(R1)
        }
    );
}

// --- AskUserQuestion: PreToolUse for a HUMAN_ANSWER_TOOL_NAMES tool sets
// NeedsYou{Question} instead of Running, reusing the generic tool_use_id
// clearing rule (2026-09-07) ---

#[test]
fn ask_user_question_pre_tool_use_sets_needs_you_question_not_running() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    let asking = single_snapshot(state.process(&pre_tool(
        "sess-1",
        "/work/proj",
        "AskUserQuestion",
        None,
        R2,
    )));
    assert_eq!(
        asking.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Question,
            turn_ended: ts(R2),
        },
        "AskUserQuestion hands the whole turn to a human with no permission \
         gate ever firing for it — PreToolUse must itself raise NeedsYou, \
         not Running"
    );
}

#[test]
fn ask_user_question_post_tool_use_with_matching_id_clears_to_running() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    state.process(&pre_tool(
        "sess-1",
        "/work/proj",
        "AskUserQuestion",
        None,
        R2,
    ));

    // Same tool_use_id ("call-1", per the pre_tool helper) as the pending
    // AskUserQuestion — the *existing generic* clear_pending_tool_use
    // mechanism (shared with PermissionRequest/Elicitation) must be what
    // clears this, not a new special case.
    let cleared = single_snapshot(state.process(&post_tool(
        "sess-1",
        "/work/proj",
        "AskUserQuestion",
        "call-1",
        R3,
    )));
    assert_eq!(
        cleared.attention,
        AttentionState::Running {
            turn_started: ts(R1)
        },
        "the human's answer (PostToolUse for the same tool_use_id) must \
         clear the pending question back to Running via the generic \
         exit-path rule"
    );
}

#[test]
fn pre_tool_use_for_an_ordinary_tool_still_sets_running() {
    // Regression guard on the branch added for HUMAN_ANSWER_TOOL_NAMES:
    // an ordinary tool (not in that list) must be unaffected.
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    let running =
        single_snapshot(state.process(&pre_tool("sess-1", "/work/proj", "Bash", None, R2)));
    assert_eq!(
        running.attention,
        AttentionState::Running {
            turn_started: ts(R1)
        }
    );
}

#[test]
fn mismatched_post_tool_use_id_does_not_clear_pending_ask_user_question() {
    // Mirrors post_tool_use_and_failure_clear_turn_ended_but_preserve_
    // unrelated_pending_id: PostToolUse's own start_running unconditionally
    // sets Running as *its own* effect regardless of tool_use_id, so the
    // observable proof that a mismatched id "did not clear" the pending
    // AskUserQuestion is that pending_tool_use_id itself survives — not
    // that attention stays NeedsYou (which PostToolUse always overrides
    // via its own transition). A later benign event confirms the pending
    // state was truly untouched, not just overridden: it does not
    // manufacture NeedsYou again.
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    state.process(&pre_tool(
        "sess-1",
        "/work/proj",
        "AskUserQuestion",
        None,
        R2,
    ));

    let after_mismatch = single_snapshot(state.process(&post_tool(
        "sess-1",
        "/work/proj",
        "Bash",
        "call-other",
        R3,
    )));
    assert_eq!(
        after_mismatch.attention,
        AttentionState::Running {
            turn_started: ts(R1)
        },
        "unmatched post-tool event must perform its own Running transition"
    );
    assert_eq!(
        state
            .sessions
            .get(&SessionId::new(KIND, "sess-1"))
            .and_then(|tracked| tracked.pending_tool_use_id.as_deref()),
        Some("call-1"),
        "a PostToolUse for an unrelated tool_use_id must not clear this \
         pending AskUserQuestion's tool_use_id"
    );

    let still_running = single_snapshot(state.process(&notification("sess-1", "/work/proj", R4)));
    assert_eq!(
        still_running.attention,
        AttentionState::Running {
            turn_started: ts(R1)
        },
        "pending correlation must not manufacture NeedsYou"
    );
}

// --- Finding 4 (T02): Question tile content correctness, items 10(a)-(e) ---

#[test]
fn user_prompt_submit_clears_a_prior_final_assistant_text() {
    // Item 10(a): a new turn's stale "previous answer" must not persist
    // into whatever NeedsYou state this new turn eventually reaches.
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    let stopped = single_snapshot(state.process(&stop_with_message(
        "sess-1",
        "/work/proj",
        "Which file would you like me to delete?",
        None,
        R2,
    )));
    assert_eq!(
        stopped.final_assistant_text.as_deref(),
        Some("Which file would you like me to delete?")
    );

    let next_turn =
        single_snapshot(state.process(&prompt("sess-1", "/work/proj", "delete a.txt", R3)));
    assert_eq!(
        next_turn.final_assistant_text, None,
        "the previous turn's answer must not survive into the new turn"
    );
}

#[test]
fn permission_request_sets_final_assistant_text_to_allow_command() {
    // Item 10(b).
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    let waiting = single_snapshot(state.process(&permission_request_with_input(
        "sess-1",
        "/work/proj",
        "Bash",
        r#"{"command":"rm -rf build"}"#,
        "call-1",
        R2,
    )));
    assert_eq!(
        waiting.final_assistant_text.as_deref(),
        Some("allow: rm -rf build")
    );
}

#[test]
fn elicitation_sets_final_assistant_text_to_the_raw_request_text() {
    // Item 10(c): already natural-language text, no extraction.
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    let waiting =
        single_snapshot(state.process(&elicitation("sess-1", "/work/proj", "call-elicit", R2)));
    assert_eq!(
        waiting.final_assistant_text.as_deref(),
        Some("confirm deletion?")
    );
}

#[test]
fn permission_denied_clears_final_assistant_text() {
    // Item 10(d).
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    state.process(&permission_request_with_input(
        "sess-1",
        "/work/proj",
        "Bash",
        r#"{"command":"rm -rf build"}"#,
        "call-deny",
        R2,
    ));
    let cleared =
        single_snapshot(state.process(&permission_denied("sess-1", "/work/proj", "call-deny", R3)));
    assert_eq!(cleared.final_assistant_text, None);
}

#[test]
fn elicitation_result_clears_final_assistant_text() {
    // Item 10(e).
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    state.process(&elicitation("sess-1", "/work/proj", "call-elicit", R2));
    let cleared = single_snapshot(state.process(&elicitation_result(
        "sess-1",
        "/work/proj",
        "call-elicit",
        R3,
    )));
    assert_eq!(cleared.final_assistant_text, None);
}

#[test]
fn mismatched_permission_denied_does_not_clear_an_unrelated_pending_question() {
    // Guards the conditional design of clear_pending_tool_use's new
    // final_assistant_text clear: an unrelated denial (wrong
    // tool_use_id) must not wipe a *different*, still-genuinely-pending
    // permission's question text.
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    state.process(&permission_request_with_input(
        "sess-1",
        "/work/proj",
        "Bash",
        r#"{"command":"rm -rf build"}"#,
        "call-real",
        R2,
    ));

    let still_waiting = single_snapshot(state.process(&permission_denied(
        "sess-1",
        "/work/proj",
        "call-other",
        R3,
    )));
    assert_eq!(
        still_waiting.final_assistant_text.as_deref(),
        Some("allow: rm -rf build"),
        "a denial for an unrelated tool_use_id must not clear this \
         session's actually-pending question text"
    );
}

#[test]
fn notification_only_refreshes_last_updated() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    let before =
        single_snapshot(state.process(&pre_tool("sess-1", "/work/proj", "Edit", None, R2)));
    let after = single_snapshot(state.process(&notification("sess-1", "/work/proj", R3)));
    assert_eq!(after.attention, before.attention, "attention is untouched");
    assert_eq!(after.current_action, before.current_action);
    assert_eq!(after.last_updated, ts(R3), "only last_updated advances");
}

// --- Item 1: Notification's notification_type drives attention ---

#[test]
fn notification_idle_prompt_needs_you_and_clears_turn_started() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    state.process(&pre_tool("sess-1", "/work/proj", "Edit", None, R2));

    let notified = single_snapshot(state.process(&notification_typed(
        "sess-1",
        "/work/proj",
        Some("idle_prompt"),
        R3,
    )));
    assert_eq!(
        notified.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Nudge,
            turn_ended: ts(R3)
        }
    );

    // turn_started was cleared: a later tool event (no new
    // UserPromptSubmit) falls back to its own receipt, exactly like
    // Stop's own bookkeeping.
    let resumed =
        single_snapshot(state.process(&pre_tool("sess-1", "/work/proj", "Bash", None, R4)));
    assert_eq!(
        resumed.attention,
        AttentionState::Running {
            turn_started: ts(R4)
        },
        "idle_prompt clears turn_started so a later tool event doesn't \
         resurrect the stale start time"
    );
}

/// Shared body for the two `notification_type` sub-types that leave
/// `turn_started` untouched (unlike `idle_prompt`) — split into
/// per-sub-type tests below (2026-09-07) because `permission_prompt` and
/// `agent_needs_input` now map to distinct `NeedsKind`s (`Permission` vs
/// `Question`) instead of a shared `question: true`.
fn assert_notification_needs_kind_keeps_turn_started(sub_type: &str, expected_kind: NeedsKind) {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    state.process(&pre_tool("sess-1", "/work/proj", "Edit", None, R2));

    let notified = single_snapshot(state.process(&notification_typed(
        "sess-1",
        "/work/proj",
        Some(sub_type),
        R3,
    )));
    assert_eq!(
        notified.attention,
        AttentionState::NeedsYou {
            kind: expected_kind,
            turn_ended: ts(R3)
        },
        "notification_type {sub_type:?} must set kind: {expected_kind:?}"
    );

    // Unlike idle_prompt, turn_started is untouched — the turn may
    // still be running with a subprocess waiting on the user. A
    // later tool event reuses the original turn start (R1), not
    // its own receipt.
    let resumed =
        single_snapshot(state.process(&pre_tool("sess-1", "/work/proj", "Bash", None, R4)));
    assert_eq!(
        resumed.attention,
        AttentionState::Running {
            turn_started: ts(R1)
        },
        "notification_type {sub_type:?} must not clear turn_started"
    );
}

#[test]
fn notification_permission_prompt_is_needs_you_permission_and_keeps_turn_started() {
    // Item 4 of the brief's test list's counterpart — permission_prompt's
    // own dedicated kind.
    assert_notification_needs_kind_keeps_turn_started("permission_prompt", NeedsKind::Permission);
}

#[test]
fn notification_agent_needs_input_is_needs_you_question_and_keeps_turn_started() {
    assert_notification_needs_kind_keeps_turn_started("agent_needs_input", NeedsKind::Question);
}

// --- Permission's own identity (2026-09-07 NeedsKind widening) ---

#[test]
fn notification_permission_prompt_alone_sets_final_assistant_text_from_its_own_message() {
    // Item 2: a Notification{permission_prompt} with no PermissionRequest
    // ever observed previously left final_assistant_text blank (nothing
    // ever wrote it). It must now fill in from the notification's own
    // message.
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    let notified = single_snapshot(state.process(&notification_typed_with_message(
        "sess-1",
        "/work/proj",
        Some("permission_prompt"),
        "Bash wants to run `rm -rf build` — allow?",
        R2,
    )));
    assert_eq!(
        notified.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Permission,
            turn_ended: ts(R2)
        }
    );
    assert_eq!(
        notified.final_assistant_text.as_deref(),
        Some("Bash wants to run `rm -rf build` — allow?")
    );
}

#[test]
fn permission_request_then_notification_permission_prompt_keeps_the_permission_request_text() {
    // Item 3(a): PermissionRequest's own unconditional write must survive
    // a later Notification{permission_prompt} for the same prompt — order
    // independence.
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    state.process(&permission_request_with_input(
        "sess-1",
        "/work/proj",
        "Bash",
        r#"{"command":"rm -rf build"}"#,
        "call-1",
        R2,
    ));
    let notified = single_snapshot(state.process(&notification_typed_with_message(
        "sess-1",
        "/work/proj",
        Some("permission_prompt"),
        "a plainer notification-only message",
        R3,
    )));
    assert_eq!(
        notified.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Permission,
            turn_ended: ts(R3)
        }
    );
    assert_eq!(
        notified.final_assistant_text.as_deref(),
        Some("allow: rm -rf build"),
        "PermissionRequest's detailed text must not be overwritten by a \
         later Notification's plainer message"
    );
}

#[test]
fn notification_permission_prompt_then_permission_request_ends_with_the_permission_request_text() {
    // Item 3(b): the reverse order — Notification arrives first (filling
    // final_assistant_text from its own message since nothing was set
    // yet), then PermissionRequest arrives and overwrites it up to its own
    // more detailed text.
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    let notified = single_snapshot(state.process(&notification_typed_with_message(
        "sess-1",
        "/work/proj",
        Some("permission_prompt"),
        "a plainer notification-only message",
        R2,
    )));
    assert_eq!(
        notified.final_assistant_text.as_deref(),
        Some("a plainer notification-only message")
    );

    let requested = single_snapshot(state.process(&permission_request_with_input(
        "sess-1",
        "/work/proj",
        "Bash",
        r#"{"command":"rm -rf build"}"#,
        "call-1",
        R3,
    )));
    assert_eq!(
        requested.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Permission,
            turn_ended: ts(R3)
        }
    );
    assert_eq!(
        requested.final_assistant_text.as_deref(),
        Some("allow: rm -rf build"),
        "PermissionRequest's own unconditional write must overwrite the \
         earlier Notification's plainer text"
    );
}

#[test]
fn notification_unrecognized_type_leaves_attention_unchanged() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    let before =
        single_snapshot(state.process(&pre_tool("sess-1", "/work/proj", "Edit", None, R2)));

    let after = single_snapshot(state.process(&notification_typed(
        "sess-1",
        "/work/proj",
        Some("some_future_sub_type"),
        R3,
    )));
    assert_eq!(
        after.attention, before.attention,
        "an unrecognized notification_type changes nothing but last_updated"
    );
    assert_eq!(after.last_updated, ts(R3));
}

#[test]
fn stop_ends_the_turn_and_clears_turn_started() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    state.process(&pre_tool("sess-1", "/work/proj", "Edit", None, R2));
    let stopped = single_snapshot(state.process(&stop("sess-1", "/work/proj", None, R3)));
    assert_eq!(
        stopped.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Nudge,
            turn_ended: ts(R3)
        }
    );
    assert_eq!(stopped.final_assistant_text.as_deref(), Some("done"));

    // turn_started was cleared: a later tool event (defensive, no new
    // UserPromptSubmit) falls back to its own receipt again.
    let resumed =
        single_snapshot(state.process(&pre_tool("sess-1", "/work/proj", "Bash", None, R4)));
    assert_eq!(
        resumed.attention,
        AttentionState::Running {
            turn_started: ts(R4)
        }
    );
}

#[test]
fn stop_already_clears_a_notification_driven_permission_needs_you_when_it_fires() {
    // Phase 2b assessment (escalated, not a new fix — see the implementer's
    // report): a top-level Stop unconditionally overwrites turn_ended/
    // final_assistant_text (see the arm above), so it already clears any
    // stale Notification-driven Permission state whenever Stop actually
    // fires — no code change was needed for that case. The gap the brief
    // described (a reject/abort with NO following event at all) can't be
    // closed from inside the Stop arm, since by definition nothing fires
    // in that case; this test only documents the already-correct behavior
    // for when Stop does fire.
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    let notified = single_snapshot(state.process(&notification_typed_with_message(
        "sess-1",
        "/work/proj",
        Some("permission_prompt"),
        "Bash wants to run `rm -rf build` — allow?",
        R2,
    )));
    assert_eq!(
        notified.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Permission,
            turn_ended: ts(R2)
        }
    );

    let stopped = single_snapshot(state.process(&stop_with_message(
        "sess-1",
        "/work/proj",
        "Never mind, done.",
        None,
        R3,
    )));
    assert_eq!(
        stopped.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Nudge,
            turn_ended: ts(R3)
        },
        "Stop already replaces a stale notification-driven Permission state \
         with its own attention mapping whenever it fires"
    );
    assert_eq!(
        stopped.final_assistant_text.as_deref(),
        Some("Never mind, done.")
    );
}

// --- Item 3: top-level Stop reuses the shared question heuristic ---

#[test]
fn top_level_stop_ending_in_a_question_sets_question_true() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&prompt("sess-1", "/work/proj", "go", R1));
    let stopped = single_snapshot(state.process(&stop_with_message(
        "sess-1",
        "/work/proj",
        "Which file would you like me to delete?",
        None,
        R2,
    )));
    assert_eq!(
        stopped.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Question,
            turn_ended: ts(R2)
        },
        "a top-level Stop whose text looks like a question sets question: true"
    );
}

// --- Subagent modeling ---

#[test]
fn subagent_start_creates_a_distinct_child_session() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&start("top", "/work/proj", R1));
    let snapshot =
        single_snapshot(state.process(&subagent_start("top", "/work/proj", "agent-1", R2)));

    assert_eq!(snapshot.session_id.harness, KIND);
    assert_eq!(snapshot.session_id.native_id, "top:agent-1");
    assert_eq!(
        snapshot.parent_id,
        Some(SessionId::new(KIND, "top".to_string()))
    );
    assert_eq!(
        snapshot.attention,
        AttentionState::Running {
            turn_started: ts(R2)
        }
    );
    assert_eq!(
        snapshot.last_user_prompt.as_deref(),
        Some("investigate the flaky test")
    );
    assert_eq!(
        snapshot.project_id.as_path(),
        Path::new("/work/proj"),
        "subagent shares the already-tracked parent's project identity"
    );
}

#[test]
fn subagent_tool_events_target_the_child_not_the_parent() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&start("top", "/work/proj", R1));
    state.process(&subagent_start("top", "/work/proj", "agent-1", R2));
    let snapshot =
        single_snapshot(state.process(&pre_tool("top", "/work/proj", "Edit", Some("agent-1"), R3)));

    assert_eq!(snapshot.session_id.native_id, "top:agent-1");
    assert_eq!(
        snapshot.current_action.as_deref(),
        Some("running: Edit"),
        "the fixture's tool_input (\"{{}}\") has no file_path field, so \
         this falls back to the bare tool name"
    );
    // The parent (top-level) session is untouched by the subagent's tool
    // event: a subsequent SessionEnd for it still cleanly tombstones,
    // independent of subagent state.
    let gone = state.process(&end("top", "/work/proj", R4));
    assert!(matches!(gone.as_slice(), [SessionEvent::Gone(id)] if id.native_id == "top"));
}

#[test]
fn subagent_created_defensively_before_subagent_start_is_observed() {
    // Event ordering isn't guaranteed (R17): a tool event with agent_id
    // can arrive before any SubagentStart for that agent_id.
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&start("top", "/work/proj", R1));
    let snapshot =
        single_snapshot(state.process(&pre_tool("top", "/work/proj", "Bash", Some("agent-2"), R2)));
    assert_eq!(snapshot.session_id.native_id, "top:agent-2");
    assert_eq!(
        snapshot.parent_id,
        Some(SessionId::new(KIND, "top".to_string()))
    );
    assert_eq!(snapshot.created_at, ts(R2));
}

#[test]
fn subagent_stop_tombstones_the_child_and_leaves_the_parent_tracked() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&start("top", "/work/proj", R1));
    state.process(&subagent_start("top", "/work/proj", "agent-1", R2));

    let events = state.process(&subagent_stop("top", "/work/proj", "agent-1", R3));
    assert_eq!(
        events,
        vec![SessionEvent::Gone(SessionId::new(
            KIND,
            "top:agent-1".to_string()
        ))]
    );

    // The parent is still tracked and its own SessionEnd still tombstones.
    let gone = state.process(&end("top", "/work/proj", R4));
    assert!(matches!(gone.as_slice(), [SessionEvent::Gone(id)] if id.native_id == "top"));
}

#[test]
fn subagent_stop_for_a_never_seen_agent_id_still_emits_gone() {
    let mut state = ClaudeState::new(IdentityResolver);
    let events = state.process(&subagent_stop("top", "/work/proj", "ghost", R1));
    assert_eq!(
        events,
        vec![SessionEvent::Gone(SessionId::new(
            KIND,
            "top:ghost".to_string()
        ))]
    );
}

#[test]
fn stop_with_agent_id_targets_the_subagent() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&start("top", "/work/proj", R1));
    state.process(&subagent_start("top", "/work/proj", "agent-1", R2));
    let snapshot = single_snapshot(state.process(&stop("top", "/work/proj", Some("agent-1"), R3)));
    assert_eq!(snapshot.session_id.native_id, "top:agent-1");
    assert_eq!(
        snapshot.attention,
        AttentionState::Idle {
            last_update: ts(R3)
        },
        "a finished subagent reads as done, not as blocking (item 2)"
    );
    assert_eq!(snapshot.final_assistant_text.as_deref(), Some("done"));
}

#[test]
fn subagent_stop_ending_in_a_question_still_goes_idle_not_needs_you() {
    // Item 3's question heuristic must not leak into item 2's path: a
    // subagent Stop always settles to Idle, even when its text would
    // trip looks_like_question for a top-level Stop.
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&start("top", "/work/proj", R1));
    state.process(&subagent_start("top", "/work/proj", "agent-1", R2));
    let snapshot = single_snapshot(state.process(&stop_with_message(
        "top",
        "/work/proj",
        "Which approach should I take?",
        Some("agent-1"),
        R3,
    )));
    assert_eq!(snapshot.session_id.native_id, "top:agent-1");
    assert_eq!(
        snapshot.attention,
        AttentionState::Idle {
            last_update: ts(R3)
        },
        "a subagent Stop is Idle regardless of whether its text looks \
         like a question"
    );
}

#[test]
fn duplicate_subagent_start_preserves_creation_time() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&start("top", "/work/proj", R1));
    state.process(&subagent_start("top", "/work/proj", "agent-1", R2));
    let second =
        single_snapshot(state.process(&subagent_start("top", "/work/proj", "agent-1", R3)));
    assert_eq!(second.created_at, ts(R2));
    assert_eq!(second.last_updated, ts(R3));
}

#[test]
fn same_agent_id_under_different_top_sessions_is_distinct() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&start("top-a", "/work/a", R1));
    state.process(&start("top-b", "/work/b", R1));
    state.process(&subagent_start("top-a", "/work/a", "agent-1", R2));
    state.process(&subagent_start("top-b", "/work/b", "agent-1", R2));

    let gone_a = state.process(&subagent_stop("top-a", "/work/a", "agent-1", R3));
    assert_eq!(
        gone_a,
        vec![SessionEvent::Gone(SessionId::new(
            KIND,
            "top-a:agent-1".to_string()
        ))]
    );
    // top-b's identically-named subagent is unaffected.
    let gone_b = state.process(&subagent_stop("top-b", "/work/b", "agent-1", R3));
    assert_eq!(
        gone_b,
        vec![SessionEvent::Gone(SessionId::new(
            KIND,
            "top-b:agent-1".to_string()
        ))]
    );
}

#[test]
fn project_resolution_failure_degrades_one_snapshot_and_continues() {
    let missing = PathBuf::from("/nowhere/project");
    let mut state = ClaudeState::new(SelectiveResolver {
        failing: missing.clone(),
    });

    let degraded = single_snapshot(state.process(&start("bad-cwd", "/nowhere/project", R1)));
    assert_eq!(
        degraded.project_id,
        ProjectId::from_uncanonicalized(&missing),
        "degraded project identity is the raw cwd, uncanonicalized"
    );

    let ok = single_snapshot(state.process(&start("good-cwd", "/work/proj", R2)));
    assert_eq!(ok.project_id.as_path(), Path::new("/work/proj"));
}

#[test]
fn sessions_are_keyed_under_the_claude_harness_kind() {
    let mut state = ClaudeState::new(IdentityResolver);
    state.process(&start("123", "/work/proj", R1));
    let tracked: Vec<&SessionId> = state.sessions.keys().collect();
    assert_eq!(tracked.len(), 1);
    assert_eq!(tracked[0].harness, KIND);
    assert_eq!(tracked[0].native_id, "123");
    assert_ne!(
        tracked[0].clone(),
        SessionId::new(crate::snapshot::HarnessKind("opencode"), "123")
    );
}
