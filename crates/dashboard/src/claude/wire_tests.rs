use super::*;
use crate::claude::hook::{
    parse_hook_input, serialize_envelope, ClaudeHookRecord, ParseOutcome, ProcessIdentity,
    ReceivedAt, SessionEndReason, SessionStartSource, MAX_HOOK_INPUT_BYTES,
};

const RECEIVED: u64 = 1_700_000_000_000;

fn accepted(input: &str) -> ClaudeHookRecord {
    match parse_hook_input(input, ReceivedAt(RECEIVED)) {
        ParseOutcome::Accepted(record) => record,
        ParseOutcome::Dropped(reason) => panic!("expected accepted hook input, got {reason:?}"),
    }
}

fn wire(source: Option<&str>) -> String {
    let json = format!(
        "{{\"hook_event_name\":\"SessionStart\",\"session_id\":\"sess-1\",\"cwd\":\"/work/proj\"{}}}",
        match source {
            Some(source) => format!(",\"source\":\"{source}\""),
            None => String::new(),
        }
    );
    serialize_envelope(&accepted(&json)).expect("ordinary envelope must fit")
}

fn assert_rejected(line: &str, expected: DecodeError) {
    assert_eq!(decode_envelope(line), Err(expected), "line {line:?}");
}

#[test]
fn decodes_a_hook_serialized_start_envelope_round_trip() {
    let line = wire(Some("startup"));
    let decoded = decode_envelope(&line).expect("decode round trip");
    assert_eq!(decoded.protocol_version, ENVELOPE_PROTOCOL_VERSION);
    assert_eq!(decoded.record.session_id, "sess-1");
    assert_eq!(decoded.record.cwd, "/work/proj");
    assert_eq!(decoded.record.received_at, ReceivedAt(RECEIVED));
    assert_eq!(
        decoded.record.event,
        ClaudeEvent::SessionStart {
            source: Some(SessionStartSource::Startup),
            transcript_path: None,
        }
    );
}

#[test]
fn trailing_newline_is_accepted_and_embedded_newline_is_not() {
    let line = wire(None);
    assert!(decode_envelope(&line).is_ok());
    assert!(decode_envelope(line.trim_end()).is_ok());
    assert_rejected(&format!("{line}\n"), DecodeError::OutOfBounds);
}

/// Every one of the fifteen allowlisted events round-trips through
/// `hook::parse_hook_input` -> `serialize_envelope` -> `decode_envelope`
/// with every R14 field it carries surviving intact.
#[test]
fn every_allowlisted_event_round_trips_with_its_r14_fields() {
    let cases: Vec<(&str, ClaudeEvent)> = vec![
        (
            r#"{"hook_event_name":"SessionStart","session_id":"s","cwd":"/w","source":"resume","transcript_path":"/home/u/.claude/projects/-w/sess.jsonl"}"#,
            ClaudeEvent::SessionStart {
                source: Some(SessionStartSource::Resume),
                transcript_path: Some("/home/u/.claude/projects/-w/sess.jsonl".to_string()),
            },
        ),
        (
            r#"{"hook_event_name":"SessionStart","session_id":"s","cwd":"/w"}"#,
            ClaudeEvent::SessionStart {
                source: None,
                transcript_path: None,
            },
        ),
        (
            r#"{"hook_event_name":"UserPromptSubmit","session_id":"s","cwd":"/w","prompt":"fix the bug"}"#,
            ClaudeEvent::UserPromptSubmit {
                prompt: "fix the bug".to_string(),
            },
        ),
        (
            r#"{"hook_event_name":"PreToolUse","session_id":"s","cwd":"/w","tool_name":"Edit","tool_use_id":"c1","tool_input":{"path":"a"},"agent_id":"a1","agent_type":"general-purpose"}"#,
            ClaudeEvent::PreToolUse {
                tool_name: "Edit".to_string(),
                tool_use_id: "c1".to_string(),
                tool_input: "{\"path\":\"a\"}".to_string(),
                prompt_id: None,
                agent_id: Some("a1".to_string()),
                agent_type: Some("general-purpose".to_string()),
            },
        ),
        (
            r#"{"hook_event_name":"PostToolUse","session_id":"s","cwd":"/w","tool_name":"Bash","tool_use_id":"c2","tool_input":{"cmd":"ls"},"tool_response":"ok"}"#,
            ClaudeEvent::PostToolUse {
                tool_name: "Bash".to_string(),
                tool_use_id: "c2".to_string(),
                tool_input: "{\"cmd\":\"ls\"}".to_string(),
                tool_response: "ok".to_string(),
                prompt_id: None,
                agent_id: None,
                agent_type: None,
            },
        ),
        (
            r#"{"hook_event_name":"PostToolUseFailure","session_id":"s","cwd":"/w","tool_name":"Bash","tool_use_id":"c3","tool_input":{},"error":"boom","error_type":"nonzero_exit"}"#,
            ClaudeEvent::PostToolUseFailure {
                tool_name: "Bash".to_string(),
                tool_use_id: "c3".to_string(),
                tool_input: "{}".to_string(),
                error: "boom".to_string(),
                error_type: Some("nonzero_exit".to_string()),
                agent_id: None,
                agent_type: None,
            },
        ),
        (
            r#"{"hook_event_name":"PermissionRequest","session_id":"s","cwd":"/w","tool_name":"Bash","tool_use_id":"c9","tool_input":{"cmd":"rm"}}"#,
            ClaudeEvent::PermissionRequest {
                tool_name: "Bash".to_string(),
                tool_use_id: Some("c9".to_string()),
                tool_input: "{\"cmd\":\"rm\"}".to_string(),
                prompt_id: None,
            },
        ),
        (
            r#"{"hook_event_name":"PermissionDenied","session_id":"s","cwd":"/w","tool_name":"Bash","tool_use_id":"c9","denial_reason":"policy"}"#,
            ClaudeEvent::PermissionDenied {
                tool_name: "Bash".to_string(),
                tool_use_id: "c9".to_string(),
                denial_reason: Some("policy".to_string()),
            },
        ),
        (
            r#"{"hook_event_name":"PermissionDenied","session_id":"s","cwd":"/w","tool_name":"Bash","tool_use_id":"c9"}"#,
            ClaudeEvent::PermissionDenied {
                tool_name: "Bash".to_string(),
                tool_use_id: "c9".to_string(),
                denial_reason: None,
            },
        ),
        (
            r#"{"hook_event_name":"Elicitation","session_id":"s","cwd":"/w","tool_use_id":"c10","server_name":"mcp","elicitation_request":"confirm?"}"#,
            ClaudeEvent::Elicitation {
                tool_use_id: "c10".to_string(),
                server_name: "mcp".to_string(),
                elicitation_request: "confirm?".to_string(),
            },
        ),
        (
            r#"{"hook_event_name":"ElicitationResult","session_id":"s","cwd":"/w","tool_use_id":"c10","server_name":"mcp","user_response":"yes"}"#,
            ClaudeEvent::ElicitationResult {
                tool_use_id: "c10".to_string(),
                server_name: "mcp".to_string(),
                user_response: "yes".to_string(),
            },
        ),
        (
            r#"{"hook_event_name":"Notification","session_id":"s","cwd":"/w","notification_type":"permission","message":"waiting"}"#,
            ClaudeEvent::Notification {
                notification_type: Some("permission".to_string()),
                notification_message: "waiting".to_string(),
                prompt_id: None,
            },
        ),
        (
            r#"{"hook_event_name":"Stop","session_id":"s","cwd":"/w","last_assistant_message":"done","agent_id":"a9"}"#,
            ClaudeEvent::Stop {
                last_assistant_message: "done".to_string(),
                agent_id: Some("a9".to_string()),
                agent_type: None,
            },
        ),
        (
            r#"{"hook_event_name":"StopFailure","session_id":"s","cwd":"/w","error_type":"timeout"}"#,
            ClaudeEvent::StopFailure {
                error_type: Some("timeout".to_string()),
            },
        ),
        (
            r#"{"hook_event_name":"SubagentStart","session_id":"s","cwd":"/w","agent_id":"a1","agent_type":"general-purpose","agent_prompt":"investigate","transcript_path":"/home/u/.claude/projects/-w/sess.jsonl"}"#,
            ClaudeEvent::SubagentStart {
                agent_id: "a1".to_string(),
                agent_type: Some("general-purpose".to_string()),
                agent_prompt: Some("investigate".to_string()),
                transcript_path: Some("/home/u/.claude/projects/-w/sess.jsonl".to_string()),
            },
        ),
        (
            r#"{"hook_event_name":"SubagentStop","session_id":"s","cwd":"/w","agent_id":"a1","last_assistant_message":"found it","stop_reason":"completed"}"#,
            ClaudeEvent::SubagentStop {
                agent_id: "a1".to_string(),
                agent_type: None,
                last_assistant_message: "found it".to_string(),
                stop_reason: Some("completed".to_string()),
            },
        ),
        (
            r#"{"hook_event_name":"SessionEnd","session_id":"s","cwd":"/w","reason":"other"}"#,
            ClaudeEvent::SessionEnd {
                reason: Some(SessionEndReason::Other),
            },
        ),
        (
            r#"{"hook_event_name":"SessionEnd","session_id":"s","cwd":"/w"}"#,
            ClaudeEvent::SessionEnd { reason: None },
        ),
    ];
    for (input, expected) in cases {
        let line = serialize_envelope(&accepted(input)).expect("ordinary envelope must fit");
        let decoded = decode_envelope(&line).expect("decode");
        assert_eq!(decoded.record.event, expected, "input {input}");
    }
}

fn assert_optional_fixture(
    input: String,
    expected_event: ClaudeEvent,
    optional_fields: &[(&str, bool)],
) {
    let line = serialize_envelope(&accepted(&input)).expect("ordinary envelope must fit");
    assert!(line.ends_with('\n'));
    assert!(!line[..line.len() - 1].contains('\n'));
    let wire: Value = serde_json::from_str(line.trim_end_matches('\n')).expect("valid wire");
    let event = wire["record"]["event"].as_object().expect("event object");
    for (field, present) in optional_fields {
        assert_eq!(
            event.contains_key(*field),
            *present,
            "field {field:?} in {line}"
        );
    }

    let expected = ClaudeIpcEnvelope {
        protocol_version: ENVELOPE_PROTOCOL_VERSION,
        record: ClaudeHookRecord {
            process_identity: ProcessIdentity::default(),
            session_id: "s".to_owned(),
            cwd: "/w".to_owned(),
            event: expected_event,
            received_at: ReceivedAt(RECEIVED),
        },
    };
    let decoded = decode_envelope(&line).expect("decode optional fixture");
    assert_eq!(decoded, expected, "input {input}");

    // The hook serializer omits None, so mutate the already serialized
    // envelope to exercise serde's explicit-null Option decoding directly.
    for (field, _) in optional_fields {
        let mut null_wire: Value =
            serde_json::from_str(line.trim_end_matches('\n')).expect("valid wire");
        null_wire["record"]["event"][*field] = Value::Null;
        let null_line = format!("{}\n", serde_json::to_string(&null_wire).unwrap());

        let mut null_expected = expected.clone();
        let mut null_event =
            serde_json::to_value(&null_expected.record.event).expect("typed event JSON");
        null_event[field] = Value::Null;
        null_expected.record.event =
            serde_json::from_value(null_event).expect("null optional field is valid");

        assert_eq!(
            decode_envelope(&null_line).expect("decode explicit-null fixture"),
            null_expected,
            "explicit null for {field:?} in {null_line}"
        );
    }
}

type OptionalFixture = (String, ClaudeEvent, Vec<(&'static str, bool)>);

#[test]
fn every_optional_combination_round_trips_and_omits_none() {
    let optional = |key: &str, value: &str, present: bool| {
        if present {
            format!(",\"{key}\":\"{value}\"")
        } else {
            String::new()
        }
    };
    let mut cases: Vec<OptionalFixture> = Vec::new();

    for source_present in [false, true] {
        cases.push((
            format!(
                "{{\"hook_event_name\":\"SessionStart\",\"session_id\":\"s\",\"cwd\":\"/w\"{}{}",
                optional("source", "resume", source_present),
                "}"
            ),
            ClaudeEvent::SessionStart {
                source: source_present.then_some(SessionStartSource::Resume),
                transcript_path: None,
            },
            vec![("source", source_present)],
        ));
    }

    for (agent_id_present, agent_type_present) in
        [(false, false), (false, true), (true, false), (true, true)]
    {
        let fields = format!(
            "{}{}",
            optional("agent_id", "agent-a", agent_id_present),
            optional("agent_type", "worker", agent_type_present)
        );
        cases.push((
            format!(
                "{{\"hook_event_name\":\"PreToolUse\",\"session_id\":\"s\",\"cwd\":\"/w\",\"tool_name\":\"Edit\",\"tool_use_id\":\"c1\",\"tool_input\":{{}}{fields}}}"
            ),
            ClaudeEvent::PreToolUse {
                tool_name: "Edit".to_owned(),
                tool_use_id: "c1".to_owned(),
                tool_input: "{}".to_owned(),
                prompt_id: None,
                agent_id: agent_id_present.then_some("agent-a".to_owned()),
                agent_type: agent_type_present.then_some("worker".to_owned()),
            },
            vec![("agent_id", agent_id_present), ("agent_type", agent_type_present)],
        ));
        cases.push((
            format!(
                "{{\"hook_event_name\":\"PostToolUse\",\"session_id\":\"s\",\"cwd\":\"/w\",\"tool_name\":\"Edit\",\"tool_use_id\":\"c2\",\"tool_input\":{{}},\"tool_response\":\"ok\"{fields}}}"
            ),
            ClaudeEvent::PostToolUse {
                tool_name: "Edit".to_owned(),
                tool_use_id: "c2".to_owned(),
                tool_input: "{}".to_owned(),
                tool_response: "ok".to_owned(),
                prompt_id: None,
                agent_id: agent_id_present.then_some("agent-a".to_owned()),
                agent_type: agent_type_present.then_some("worker".to_owned()),
            },
            vec![("agent_id", agent_id_present), ("agent_type", agent_type_present)],
        ));
    }

    for (error_type_present, agent_id_present, agent_type_present) in [
        (false, false, false),
        (false, false, true),
        (false, true, false),
        (false, true, true),
        (true, false, false),
        (true, false, true),
        (true, true, false),
        (true, true, true),
    ] {
        let fields = format!(
            "{}{}{}",
            optional("error_type", "tool-error", error_type_present),
            optional("agent_id", "agent-a", agent_id_present),
            optional("agent_type", "worker", agent_type_present)
        );
        cases.push((
            format!(
                "{{\"hook_event_name\":\"PostToolUseFailure\",\"session_id\":\"s\",\"cwd\":\"/w\",\"tool_name\":\"Edit\",\"tool_use_id\":\"c3\",\"tool_input\":{{}},\"error\":\"boom\"{fields}}}"
            ),
            ClaudeEvent::PostToolUseFailure {
                tool_name: "Edit".to_owned(),
                tool_use_id: "c3".to_owned(),
                tool_input: "{}".to_owned(),
                error: "boom".to_owned(),
                error_type: error_type_present.then_some("tool-error".to_owned()),
                agent_id: agent_id_present.then_some("agent-a".to_owned()),
                agent_type: agent_type_present.then_some("worker".to_owned()),
            },
            vec![
                ("error_type", error_type_present),
                ("agent_id", agent_id_present),
                ("agent_type", agent_type_present),
            ],
        ));
    }

    for present in [false, true] {
        cases.push((
            format!(
                "{{\"hook_event_name\":\"PermissionDenied\",\"session_id\":\"s\",\"cwd\":\"/w\",\"tool_name\":\"Edit\",\"tool_use_id\":\"c4\"{}}}",
                optional("denial_reason", "policy", present)
            ),
            ClaudeEvent::PermissionDenied {
                tool_name: "Edit".to_owned(),
                tool_use_id: "c4".to_owned(),
                denial_reason: present.then_some("policy".to_owned()),
            },
            vec![("denial_reason", present)],
        ));
        cases.push((
            format!(
                "{{\"hook_event_name\":\"Notification\",\"session_id\":\"s\",\"cwd\":\"/w\"{},\"message\":\"waiting\"}}",
                optional("notification_type", "permission", present)
            ),
            ClaudeEvent::Notification {
                notification_type: present.then_some("permission".to_owned()),
                notification_message: "waiting".to_owned(),
                prompt_id: None,
            },
            vec![("notification_type", present)],
        ));
        cases.push((
            format!(
                "{{\"hook_event_name\":\"StopFailure\",\"session_id\":\"s\",\"cwd\":\"/w\"{}}}",
                optional("error_type", "timeout", present)
            ),
            ClaudeEvent::StopFailure {
                error_type: present.then_some("timeout".to_owned()),
            },
            vec![("error_type", present)],
        ));
        cases.push((
            format!(
                "{{\"hook_event_name\":\"SubagentStart\",\"session_id\":\"s\",\"cwd\":\"/w\",\"agent_id\":\"agent-a\"{},\"agent_prompt\":\"investigate\"}}",
                optional("agent_type", "worker", present)
            ),
            ClaudeEvent::SubagentStart {
                agent_id: "agent-a".to_owned(),
                agent_type: present.then_some("worker".to_owned()),
                agent_prompt: Some("investigate".to_owned()),
                transcript_path: None,
            },
            vec![("agent_type", present)],
        ));
        cases.push((
            format!(
                "{{\"hook_event_name\":\"SessionEnd\",\"session_id\":\"s\",\"cwd\":\"/w\"{}}}",
                optional("reason", "other", present)
            ),
            ClaudeEvent::SessionEnd {
                reason: present.then_some(SessionEndReason::Other),
            },
            vec![("reason", present)],
        ));
    }

    for (agent_type_present, stop_reason_present) in
        [(false, false), (false, true), (true, false), (true, true)]
    {
        let fields = format!(
            "{}{}",
            optional("agent_type", "worker", agent_type_present),
            optional("stop_reason", "completed", stop_reason_present)
        );
        cases.push((
            format!(
                "{{\"hook_event_name\":\"SubagentStop\",\"session_id\":\"s\",\"cwd\":\"/w\",\"agent_id\":\"agent-a\",\"last_assistant_message\":\"done\"{fields}}}"
            ),
            ClaudeEvent::SubagentStop {
                agent_id: "agent-a".to_owned(),
                agent_type: agent_type_present.then_some("worker".to_owned()),
                last_assistant_message: "done".to_owned(),
                stop_reason: stop_reason_present.then_some("completed".to_owned()),
            },
            vec![
                ("agent_type", agent_type_present),
                ("stop_reason", stop_reason_present),
            ],
        ));
    }

    for (agent_id_present, agent_type_present) in
        [(false, false), (false, true), (true, false), (true, true)]
    {
        let fields = format!(
            "{}{}",
            optional("agent_id", "agent-a", agent_id_present),
            optional("agent_type", "worker", agent_type_present)
        );
        cases.push((
            format!(
                "{{\"hook_event_name\":\"Stop\",\"session_id\":\"s\",\"cwd\":\"/w\",\"last_assistant_message\":\"done\"{fields}}}"
            ),
            ClaudeEvent::Stop {
                last_assistant_message: "done".to_owned(),
                agent_id: agent_id_present.then_some("agent-a".to_owned()),
                agent_type: agent_type_present.then_some("worker".to_owned()),
            },
            vec![("agent_id", agent_id_present), ("agent_type", agent_type_present)],
        ));
    }

    assert_eq!(cases.len(), 36);
    for (input, expected, optional_fields) in cases {
        assert_optional_fixture(input, expected, &optional_fields);
    }
}

#[test]
fn malformed_json_and_shapes_are_rejected() {
    for line in [
        "",
        "   ",
        "not json",
        "{\"protocol_version\":",
        "[]",
        "null",
        "42",
        "\"a string\"",
        // Missing protocol_version.
        "{\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"stop_failure\"},\"received_at\":1}}",
        // protocol_version of the wrong type.
        "{\"protocol_version\":\"1\",\"record\":{}}",
        "{\"protocol_version\":1.0,\"record\":{}}",
        // record not an object.
        "{\"protocol_version\":1,\"record\":[1]}",
        // session_id wrong type.
        "{\"protocol_version\":1,\"record\":{\"session_id\":5,\"cwd\":\"/w\",\"event\":{\"kind\":\"session_start\"},\"received_at\":1}}",
        // cwd missing.
        "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"event\":{\"kind\":\"session_start\"},\"received_at\":1}}",
        // event not an object.
        "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":\"session_start\",\"received_at\":1}}",
        // received_at wrong type / missing.
        "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"session_start\"},\"received_at\":\"now\"}}",
        "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"session_start\"}}}",
        // PreToolUse missing a required field.
        "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"pre_tool_use\",\"tool_name\":\"Edit\"},\"received_at\":1}}",
    ] {
        assert_rejected(line, DecodeError::Malformed);
    }
}

#[test]
fn unknown_or_missing_protocol_versions_are_rejected() {
    assert_rejected(
        "{\"protocol_version\":2,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"session_start\"},\"received_at\":1}}",
        DecodeError::UnknownVersion,
    );
    assert_rejected(
        "{\"protocol_version\":99,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"session_end\"},\"received_at\":1}}",
        DecodeError::UnknownVersion,
    );
}

#[test]
fn unknown_event_kinds_are_rejected() {
    for kind in [
        "session_stop",
        "SessionStart", // the hook-event name, not the envelope kind
        "user_prompt_submit_v2",
        "worktree_create",
        "",
    ] {
        assert_rejected(
            &format!("{{\"protocol_version\":1,\"record\":{{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{{\"kind\":\"{kind}\"}},\"received_at\":1}}}}"),
            DecodeError::UnknownEvent,
        );
    }
}

#[test]
fn unverified_metadata_and_oversized_labels_are_rejected() {
    // source outside the closed SessionStartSource set.
    assert_rejected(
        "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"session_start\",\"source\":\"forked-over-ssh\"},\"received_at\":1}}",
        DecodeError::Malformed,
    );
    // source present but not a string.
    assert_rejected(
        "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"session_start\",\"source\":5},\"received_at\":1}}",
        DecodeError::Malformed,
    );
    // reason outside the closed SessionEndReason set.
    assert_rejected(
        "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"session_end\",\"reason\":\"user_abandoned\"},\"received_at\":1}}",
        DecodeError::Malformed,
    );
    // a required label over MAX_LABEL_LEN.
    let long_label = "i".repeat(MAX_LABEL_LEN + 1);
    assert_rejected(
        &format!(
            "{{\"protocol_version\":1,\"record\":{{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{{\"kind\":\"pre_tool_use\",\"tool_name\":\"{long_label}\",\"tool_use_id\":\"c\",\"tool_input\":\"{{}}\"}},\"received_at\":1}}}}"
        ),
        DecodeError::OutOfBounds,
    );
    // stop_failure's sensitive label (hook never emits it) is never read:
    // the kind still decodes, and the label exists nowhere on the result.
    let line = "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"stop_failure\",\"error\":\"SENTINEL_ERROR\"},\"received_at\":1}}";
    let decoded = decode_envelope(line).expect("stop_failure decodes");
    assert_eq!(
        decoded.record.event,
        ClaudeEvent::StopFailure { error_type: None }
    );
    assert!(!format!("{:?}", decoded).contains("SENTINEL_ERROR"));
}

#[test]
fn prompt_id_is_bounds_checked_on_every_correlation_variant() {
    let prompt_id = "p".repeat(MAX_LABEL_LEN + 1);
    let lines = [
        format!(
            "{{\"protocol_version\":1,\"record\":{{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{{\"kind\":\"pre_tool_use\",\"tool_name\":\"Bash\",\"tool_use_id\":\"c\",\"tool_input\":\"{{}}\",\"prompt_id\":\"{prompt_id}\"}},\"received_at\":1}}}}"
        ),
        format!(
            "{{\"protocol_version\":1,\"record\":{{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{{\"kind\":\"post_tool_use\",\"tool_name\":\"Bash\",\"tool_use_id\":\"c\",\"tool_input\":\"{{}}\",\"tool_response\":\"ok\",\"prompt_id\":\"{prompt_id}\"}},\"received_at\":1}}}}"
        ),
        format!(
            "{{\"protocol_version\":1,\"record\":{{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{{\"kind\":\"permission_request\",\"tool_name\":\"Bash\",\"tool_input\":\"{{}}\",\"prompt_id\":\"{prompt_id}\"}},\"received_at\":1}}}}"
        ),
        format!(
            "{{\"protocol_version\":1,\"record\":{{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{{\"kind\":\"notification\",\"message\":\"waiting\",\"prompt_id\":\"{prompt_id}\"}},\"received_at\":1}}}}"
        ),
    ];
    for line in lines {
        assert_rejected(&line, DecodeError::OutOfBounds);
    }
}

#[test]
fn out_of_bounds_ids_paths_and_received_at_are_rejected() {
    for session_id in ["", "   ", &"i".repeat(MAX_SESSION_ID_LEN + 1)] {
        assert_rejected(
            &format!("{{\"protocol_version\":1,\"record\":{{\"session_id\":\"{session_id}\",\"cwd\":\"/w\",\"event\":{{\"kind\":\"session_start\"}},\"received_at\":1}}}}"),
            DecodeError::OutOfBounds,
        );
    }
    for cwd in ["", "   ", &"p".repeat(MAX_CWD_LEN + 1)] {
        assert_rejected(
            &format!("{{\"protocol_version\":1,\"record\":{{\"session_id\":\"s\",\"cwd\":\"{cwd}\",\"event\":{{\"kind\":\"session_start\"}},\"received_at\":1}}}}"),
            DecodeError::OutOfBounds,
        );
    }

    let bounded_id = "é".repeat(MAX_SESSION_ID_LEN / 2);
    let bounded_id_line = format!(
        "{{\"protocol_version\":1,\"record\":{{\"session_id\":\"{bounded_id}\",\"cwd\":\"/w\",\"event\":{{\"kind\":\"session_start\"}},\"received_at\":1}}}}"
    );
    assert!(decode_envelope(&bounded_id_line).is_ok());

    let oversized_id = "é".repeat(MAX_SESSION_ID_LEN / 2 + 1);
    let oversized_id_line = format!(
        "{{\"protocol_version\":1,\"record\":{{\"session_id\":\"{oversized_id}\",\"cwd\":\"/w\",\"event\":{{\"kind\":\"session_start\"}},\"received_at\":1}}}}"
    );
    assert_rejected(&oversized_id_line, DecodeError::OutOfBounds);

    let bounded_cwd = "é".repeat(MAX_CWD_LEN / 2);
    let bounded_cwd_line = format!(
        "{{\"protocol_version\":1,\"record\":{{\"session_id\":\"s\",\"cwd\":\"{bounded_cwd}\",\"event\":{{\"kind\":\"session_start\"}},\"received_at\":1}}}}"
    );
    assert!(decode_envelope(&bounded_cwd_line).is_ok());

    let oversized_cwd = "é".repeat(MAX_CWD_LEN / 2 + 1);
    let oversized_cwd_line = format!(
        "{{\"protocol_version\":1,\"record\":{{\"session_id\":\"s\",\"cwd\":\"{oversized_cwd}\",\"event\":{{\"kind\":\"session_start\"}},\"received_at\":1}}}}"
    );
    assert_rejected(&oversized_cwd_line, DecodeError::OutOfBounds);

    // received_at beyond the shared i64 Timestamp range.
    assert_rejected(
        "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"session_start\"},\"received_at\":18446744073709551615}}",
        DecodeError::OutOfBounds,
    );
}

#[test]
fn oversized_or_empty_transcript_path_is_rejected_on_both_carrying_events() {
    let oversized = "/".repeat(MAX_TRANSCRIPT_PATH_LEN + 1);
    for kind in ["session_start", "subagent_start"] {
        let extra = if kind == "subagent_start" {
            ",\"agent_id\":\"a1\""
        } else {
            ""
        };
        let line = format!(
            "{{\"protocol_version\":1,\"record\":{{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{{\"kind\":\"{kind}\"{extra},\"transcript_path\":\"{oversized}\"}},\"received_at\":1}}}}"
        );
        assert_rejected(&line, DecodeError::OutOfBounds);

        let empty_line = format!(
            "{{\"protocol_version\":1,\"record\":{{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{{\"kind\":\"{kind}\"{extra},\"transcript_path\":\"\"}},\"received_at\":1}}}}"
        );
        assert_rejected(&empty_line, DecodeError::OutOfBounds);
    }

    let bounded = "/".repeat(MAX_TRANSCRIPT_PATH_LEN);
    let ok_line = format!(
        "{{\"protocol_version\":1,\"record\":{{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{{\"kind\":\"session_start\",\"transcript_path\":\"{bounded}\"}},\"received_at\":1}}}}"
    );
    assert!(decode_envelope(&ok_line).is_ok());
}

#[test]
fn oversized_lines_are_rejected_before_parsing() {
    let pad = "x".repeat(MAX_HOOK_INPUT_BYTES + 1);
    let line = format!(
        "{{\"protocol_version\":1,\"record\":{{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{{\"kind\":\"session_start\"}},\"received_at\":1,\"pad\":\"{pad}\"}}}}"
    );
    assert!(line.len() > MAX_ENVELOPE_BYTES);
    assert_rejected(&line, DecodeError::OutOfBounds);
    // A hook-produced max-bounded record must still fit (see hook tests
    // for the serializer side); here just prove the bound is the
    // encoder's own.
    let max = accepted(&format!(
        "{{\"hook_event_name\":\"SessionStart\",\"session_id\":\"{}\",\"cwd\":\"{}\"}}",
        "i".repeat(MAX_SESSION_ID_LEN),
        "/".repeat(MAX_CWD_LEN),
    ));
    let line = serialize_envelope(&max).expect("maximum ASCII envelope must fit");
    assert!(line.len() <= MAX_ENVELOPE_BYTES);
    assert!(decode_envelope(&line).is_ok());
}

#[test]
fn extra_unallowlisted_keys_are_never_read() {
    let line = "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"session_start\"},\"received_at\":7,\"transcript_path\":\"SENTINEL_TRANSCRIPT\",\"payload\":{\"prompt\":\"SENTINEL_PROMPT\"}}}";
    let decoded = decode_envelope(line).expect("extra keys must not invalidate the record");
    assert_eq!(decoded.record.session_id, "s");
    assert_eq!(decoded.record.cwd, "/w");
    assert_eq!(decoded.protocol_version, ENVELOPE_PROTOCOL_VERSION);
    // The unallowlisted values exist nowhere on the typed record.
    assert!(!format!("{:?}", decoded).contains("SENTINEL"));
}

#[test]
fn rejected_inputs_never_expose_values_in_the_error() {
    assert_rejected("SENTINEL_MALFORMED{", DecodeError::Malformed);
    let line = format!(
        "{{\"protocol_version\":1,\"record\":{{\"session_id\":\"{}\",\"cwd\":\"/w\",\"event\":{{\"kind\":\"unknown\"}},\"received_at\":1}}}}",
        "SENTINEL_ID"        );
    let err = decode_envelope(&line).unwrap_err();
    assert_eq!(err, DecodeError::UnknownEvent);
    assert!(!format!("{err:?}").contains("SENTINEL"));
}

#[test]
fn duplicate_keys_use_the_final_value_at_each_wire_object_level() {
    let base = "\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"session_start\"},\"received_at\":1";
    let root = format!("{{\"protocol_version\":2,\"protocol_version\":1,\"record\":{{{base}}}}}");
    assert!(decode_envelope(&root).is_ok());

    let root_record = "{\"protocol_version\":1,\"record\":{\"session_id\":\"discarded\",\"cwd\":\"/w\",\"event\":{\"kind\":\"session_start\"},\"received_at\":1},\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"session_start\"},\"received_at\":1}}";
    assert_eq!(decode_envelope(root_record).unwrap().record.session_id, "s");

    let record = format!(
        "{{\"protocol_version\":1,\"record\":{{\"session_id\":\"discarded\",\"session_id\":\"s\",{base}}}}}"
    );
    assert_eq!(decode_envelope(&record).unwrap().record.session_id, "s");

    let event = "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"session_start\",\"source\":\"startup\",\"source\":\"resume\"},\"received_at\":1}}";
    let decoded = decode_envelope(event).unwrap();
    assert_eq!(
        decoded.record.event,
        ClaudeEvent::SessionStart {
            source: Some(SessionStartSource::Resume),
            transcript_path: None,
        }
    );

    let record_event = "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"session_start\"},\"event\":{\"kind\":\"session_end\"},\"received_at\":1}}";
    assert_eq!(
        decode_envelope(record_event).unwrap().record.event,
        ClaudeEvent::SessionEnd { reason: None }
    );

    let known_kind = "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"unknown\",\"kind\":\"session_start\"},\"received_at\":1}}";
    assert!(decode_envelope(known_kind).is_ok());
    let unknown_kind = "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"session_start\",\"kind\":\"unknown\"},\"received_at\":1}}";
    assert_rejected(unknown_kind, DecodeError::UnknownEvent);
}

#[test]
fn duplicate_typed_fields_keep_the_last_value() {
    let line = "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"pre_tool_use\",\"tool_name\":\"first\",\"tool_name\":\"last\",\"tool_use_id\":\"id\",\"tool_input\":\"{}\"},\"received_at\":1}}";
    let decoded = decode_envelope(line).unwrap();
    let ClaudeEvent::PreToolUse { tool_name, .. } = decoded.record.event else {
        panic!("expected pre_tool_use");
    };
    assert_eq!(tool_name, "last");
}

/// Fixtures for the three payload shapes real captured Claude sessions carry
/// but were previously dropped (`tasks/spikes/2026-09-08-question-tool-
/// events.md`; `claude.md` R14).
mod real_payload_shape_fixtures {
    use super::*;

    /// A real `PermissionRequest` for e.g. `AskUserQuestion` carries no
    /// `tool_use_id` at all. The wire decoder must accept an envelope with
    /// the field absent, not reject it as malformed.
    #[test]
    fn permission_request_without_tool_use_id_decodes() {
        let line = "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"permission_request\",\"tool_name\":\"Bash\",\"tool_input\":\"{}\"},\"received_at\":1}}";
        let decoded = decode_envelope(line).expect("absent tool_use_id must decode");
        assert_eq!(
            decoded.record.event,
            ClaudeEvent::PermissionRequest {
                tool_name: "Bash".to_string(),
                tool_use_id: None,
                tool_input: "{}".to_string(),
                prompt_id: None,
            }
        );
    }

    /// Regression: a `PermissionRequest` envelope that does carry
    /// `tool_use_id` must keep decoding exactly as before.
    #[test]
    fn permission_request_with_tool_use_id_still_decodes() {
        let line = "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"permission_request\",\"tool_name\":\"Bash\",\"tool_use_id\":\"c1\",\"tool_input\":\"{}\"},\"received_at\":1}}";
        let decoded = decode_envelope(line).expect("present tool_use_id must decode");
        assert_eq!(
            decoded.record.event,
            ClaudeEvent::PermissionRequest {
                tool_name: "Bash".to_string(),
                tool_use_id: Some("c1".to_string()),
                tool_input: "{}".to_string(),
                prompt_id: None,
            }
        );
    }

    /// A real `Notification` payload names its text field `message`, not
    /// `notification_message`. The wire decoder's `ClaudeEvent` alias must
    /// accept an envelope carrying that raw name directly.
    #[test]
    fn notification_using_the_message_field_name_decodes() {
        let line = "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"notification\",\"message\":\"waiting for approval\"},\"received_at\":1}}";
        let decoded = decode_envelope(line).expect("the message alias must decode");
        assert_eq!(
            decoded.record.event,
            ClaudeEvent::Notification {
                notification_type: None,
                notification_message: "waiting for approval".to_string(),
                prompt_id: None,
            }
        );
    }

    /// A real `PostToolUse` completion (e.g. `AskUserQuestion`) carries an
    /// object `tool_response`. `hook::parse_hook_input` serializes it to
    /// compact JSON text before it ever reaches the wire, so the full
    /// hook -> envelope -> wire round trip must decode that text intact.
    #[test]
    fn post_tool_use_object_tool_response_round_trips_as_serialized_text() {
        let raw = r#"{"hook_event_name":"PostToolUse","session_id":"s","cwd":"/w","tool_name":"AskUserQuestion","tool_use_id":"call_ask","tool_input":{"questions":[]},"tool_response":{"answers":{"Pick one":"Delta"}}}"#;
        let record = accepted(raw);
        let line = serialize_envelope(&record).expect("ordinary envelope must fit");
        let decoded = decode_envelope(&line).expect("object tool_response must decode");
        assert_eq!(
            decoded.record.event,
            ClaudeEvent::PostToolUse {
                tool_name: "AskUserQuestion".to_string(),
                tool_use_id: "call_ask".to_string(),
                tool_input: "{\"questions\":[]}".to_string(),
                tool_response: "{\"answers\":{\"Pick one\":\"Delta\"}}".to_string(),
                prompt_id: None,
                agent_id: None,
                agent_type: None,
            }
        );
    }
}

#[test]
fn serde_json_recursion_boundary_is_128_containers() {
    fn nested(depth: usize) -> String {
        let mut value = "0".to_owned();
        for _ in 0..depth {
            value = format!("[{value}]");
        }
        value
    }
    // serde_json's default limit is reached when attempting the 128th
    // nested container (the deepest successfully parsed value is 127).
    // This is intentionally measured against the library's unchanged
    // parser policy rather than raising the limit for the envelope.
    for (depth, expected) in [(127, true), (128, false)] {
        let parsed: Result<Value, _> = serde_json::from_str(&nested(depth));
        assert_eq!(parsed.is_ok(), expected, "standalone depth {depth}");
    }

    // The envelope itself consumes parser levels before the ignored extra
    // value is reached. Its first failing depth must still be category-only.
    for (depth, expected) in [(125, true), (126, false)] {
        let line = format!(
            "{{\"protocol_version\":1,\"record\":{{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{{\"kind\":\"session_start\"}},\"received_at\":1,\"extra\":{}}}}}",
            nested(depth)
        );
        assert!(line.len() < MAX_ENVELOPE_BYTES);
        assert_eq!(decode_envelope(&line).is_ok(), expected);
        if !expected {
            assert_eq!(decode_envelope(&line), Err(DecodeError::Malformed));
        }
    }
}
#[test]
fn process_identity_round_trips_and_capture_failure_stays_explicit() {
    let input =
        r#"{"hook_event_name":"SessionStart","session_id":"s","cwd":"/w","source":"startup"}"#;
    let known = crate::claude::hook::parse_hook_input_with_identity(
        input,
        ReceivedAt(RECEIVED),
        ProcessIdentity::known(42, "Sun Sep 20 10:00:00 2026"),
    );
    let ParseOutcome::Accepted(record) = known else {
        panic!("known identity fixture must parse");
    };
    let decoded = decode_envelope(&serialize_envelope(&record).unwrap()).unwrap();
    assert_eq!(
        decoded.record.process_identity,
        ProcessIdentity::known(42, "Sun Sep 20 10:00:00 2026")
    );

    let unknown = crate::claude::hook::parse_hook_input_with_identity(
        input,
        ReceivedAt(RECEIVED),
        ProcessIdentity::Unknown {
            reason: crate::claude::hook::IdentityUnknownReason::UnsupportedParent,
        },
    );
    let ParseOutcome::Accepted(record) = unknown else {
        panic!("intentional capture failure must remain deliverable");
    };
    assert!(matches!(
        decode_envelope(&serialize_envelope(&record).unwrap())
            .unwrap()
            .record
            .process_identity,
        ProcessIdentity::Unknown {
            reason: crate::claude::hook::IdentityUnknownReason::UnsupportedParent
        }
    ));
}

#[test]
fn malformed_or_out_of_bounds_process_identity_is_rejected() {
    let malformed = r#"{"protocol_version":1,"record":{"session_id":"s","cwd":"/w","event":{"kind":"session_start"},"received_at":1,"process_identity":{"status":"known","pid":"42","birth":"birth"}}}"#;
    assert_rejected(malformed, DecodeError::Malformed);

    let out_of_bounds = r#"{"protocol_version":1,"record":{"session_id":"s","cwd":"/w","event":{"kind":"session_start"},"received_at":1,"process_identity":{"status":"known","pid":0,"birth":"birth"}}}"#;
    assert_rejected(out_of_bounds, DecodeError::OutOfBounds);
}

#[test]
fn older_envelope_without_identity_maps_to_explicit_unknown() {
    let line = r#"{"protocol_version":1,"record":{"session_id":"s","cwd":"/w","event":{"kind":"session_start"},"received_at":1}}"#;
    let decoded = decode_envelope(line).unwrap();
    assert_eq!(
        decoded.record.process_identity,
        ProcessIdentity::Unknown {
            reason: crate::claude::hook::IdentityUnknownReason::MissingFromEnvelope
        }
    );
}
