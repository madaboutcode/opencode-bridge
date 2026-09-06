use super::*;
use serde_json::json;

fn event(kind: &str, data: Value) -> Event {
    Event {
        kind: kind.to_string(),
        session_id: data
            .get("sessionID")
            .and_then(Value::as_str)
            .map(str::to_string),
        seq: None,
        data: json!({ "type": kind, "data": data }),
    }
}

#[test]
fn input_started_then_called_produces_refresh_and_records_action() {
    let mut tracked = TrackedSession::default();
    let started = event(
        "session.tool.input.started",
        json!({"id": "call_1", "name": "edit", "sessionID": "ses_1"}),
    );
    assert!(!handle_sse_event(&started, &mut tracked));
    assert!(tracked.current_action.is_none());

    let called = event(
        "session.tool.called",
        json!({"id": "call_1", "input": {"path": "src/foo.rs"}, "sessionID": "ses_1"}),
    );
    assert!(handle_sse_event(&called, &mut tracked));
    assert_eq!(tracked.current_action.as_deref(), Some("editing: foo.rs"));
    assert_eq!(tracked.files_touched, vec!["src/foo.rs".to_string()]);
}

#[test]
fn tool_called_without_matching_started_does_not_refresh() {
    let mut tracked = TrackedSession::default();
    let called = event(
        "session.tool.called",
        json!({"id": "call_unseen", "input": {}, "sessionID": "ses_1"}),
    );
    assert!(!handle_sse_event(&called, &mut tracked));
    assert!(tracked.current_action.is_none());
}

#[test]
fn execution_started_resets_files_touched_and_requests_refresh() {
    let mut tracked = TrackedSession::default();
    tracked.files_touched.push("stale.rs".to_string());
    let started = event("session.execution.started", json!({"sessionID": "ses_1"}));
    assert!(handle_sse_event(&started, &mut tracked));
    assert!(tracked.files_touched.is_empty());
    assert!(tracked.turn_started.is_some());
}

#[test]
fn execution_terminal_events_request_refresh() {
    for kind in [
        "session.execution.succeeded",
        "session.execution.failed",
        "session.execution.interrupted",
    ] {
        let mut tracked = TrackedSession::default();
        let ev = event(kind, json!({"sessionID": "ses_1"}));
        assert!(
            handle_sse_event(&ev, &mut tracked),
            "{kind} should trigger a refresh"
        );
    }
}

#[test]
fn unrelated_event_kinds_do_not_refresh() {
    let mut tracked = TrackedSession::default();
    let ev = event(
        "session.usage.updated",
        json!({"sessionID": "ses_1", "cost": 0.01}),
    );
    assert!(!handle_sse_event(&ev, &mut tracked));
}
