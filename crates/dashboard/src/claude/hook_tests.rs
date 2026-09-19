use super::*;
use serde_json::Map;
use std::sync::Mutex;

/// Serializes env-dependent tests; no other test in this binary touches
/// process environment.
static ENV_LOCK: Mutex<()> = Mutex::new(());

const RECEIVED: ReceivedAt = ReceivedAt(1_700_000_000_000);

fn accepted(outcome: ParseOutcome) -> ClaudeHookRecord {
    match outcome {
        ParseOutcome::Accepted(record) => record,
        ParseOutcome::Dropped(reason) => panic!("expected accepted, got {reason:?}"),
    }
}

/// Builds a minimal valid payload for `event_name` plus `fields`, always
/// including `session_id`/`cwd`. Neither `transcript_path` nor
/// `agent_transcript_path` is injected by default (unlike before
/// 2026-09-16): the first now legitimately survives on two of the fifteen
/// event kinds, so a blanket sentinel used by every other test in this file
/// would assert a fact those tests don't care about. Tests that care about
/// either field pass it explicitly via `fields`.
fn payload(event_name: &str, fields: &[(&str, Value)]) -> String {
    let mut map = Map::new();
    map.insert("hook_event_name".into(), Value::from(event_name));
    map.insert(
        "session_id".into(),
        Value::from("00000000-0000-0000-0000-000000000000"),
    );
    map.insert("cwd".into(), Value::from("/work/project"));
    for (key, value) in fields {
        map.insert((*key).into(), value.clone());
    }
    serde_json::to_string(&Value::Object(map)).unwrap()
}

fn drop_reason(input: &str) -> DropReason {
    match parse_hook_input(input, RECEIVED) {
        ParseOutcome::Dropped(reason) => reason,
        ParseOutcome::Accepted(_) => panic!("expected a drop"),
    }
}

// -- Round trips: each of the 12 events keeps its own R14 fields ---------

#[test]
fn session_start_round_trips_source() {
    let record = accepted(parse_hook_input(
        &payload("SessionStart", &[("source", Value::from("startup"))]),
        RECEIVED,
    ));
    assert_eq!(record.session_id, "00000000-0000-0000-0000-000000000000");
    assert_eq!(record.cwd, "/work/project");
    assert_eq!(
        record.event,
        ClaudeEvent::SessionStart {
            source: Some(SessionStartSource::Startup),
            transcript_path: None,
        }
    );

    let wire = serialize_envelope(&record).unwrap();
    assert!(wire.contains("startup"));
    assert!(!wire.contains("transcript"));
}

#[test]
fn session_start_optional_fields_may_be_absent_or_null() {
    let absent = accepted(parse_hook_input(&payload("SessionStart", &[]), RECEIVED));
    assert_eq!(
        absent.event,
        ClaudeEvent::SessionStart {
            source: None,
            transcript_path: None,
        }
    );

    let null = accepted(parse_hook_input(
        &payload(
            "SessionStart",
            &[("source", Value::Null), ("transcript_path", Value::Null)],
        ),
        RECEIVED,
    ));
    assert_eq!(
        null.event,
        ClaudeEvent::SessionStart {
            source: None,
            transcript_path: None,
        }
    );
}

#[test]
fn session_start_round_trips_transcript_path() {
    let record = accepted(parse_hook_input(
        &payload(
            "SessionStart",
            &[(
                "transcript_path",
                Value::from("/home/u/.claude/projects/-w/sess.jsonl"),
            )],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::SessionStart {
            source: None,
            transcript_path: Some("/home/u/.claude/projects/-w/sess.jsonl".to_string()),
        }
    );
}

/// `claude.md` R14/R15's "(path)" field-drop rule: unlike every other
/// oversized or empty field in this module, an out-of-bounds
/// `transcript_path` drops only itself — the event, and its other fields,
/// still cross intact. Never truncated (see the "may not be truncated"
/// contract note): `bounded_text` is never applied to this field.
#[test]
fn oversized_or_empty_transcript_path_drops_only_the_field() {
    let oversized = "/".repeat(MAX_TRANSCRIPT_PATH_LEN + 1);
    for value in [Value::from(oversized.as_str()), Value::from("")] {
        let record = accepted(parse_hook_input(
            &payload(
                "SessionStart",
                &[
                    ("source", Value::from("startup")),
                    ("transcript_path", value),
                ],
            ),
            RECEIVED,
        ));
        assert_eq!(
            record.event,
            ClaudeEvent::SessionStart {
                source: Some(SessionStartSource::Startup),
                transcript_path: None,
            },
            "an out-of-bounds transcript_path must drop only itself"
        );
    }

    // Exactly at the bound still survives.
    let bounded = "/".repeat(MAX_TRANSCRIPT_PATH_LEN);
    let record = accepted(parse_hook_input(
        &payload("SessionStart", &[("transcript_path", Value::from(bounded))]),
        RECEIVED,
    ));
    assert!(matches!(
        record.event,
        ClaudeEvent::SessionStart {
            transcript_path: Some(_),
            ..
        }
    ));
}

/// R14/R15's "(path)" field-drop rule: unlike every other typed field in
/// this module, a wrong JSON type is not a reason to drop the whole event —
/// it drops only this one field, the same as an out-of-bounds or empty
/// value.
#[test]
fn transcript_path_of_the_wrong_json_type_drops_only_the_field() {
    let record = accepted(parse_hook_input(
        &payload(
            "SessionStart",
            &[
                ("source", Value::from("startup")),
                ("transcript_path", Value::from(5)),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::SessionStart {
            source: Some(SessionStartSource::Startup),
            transcript_path: None,
        }
    );
}

#[test]
fn session_start_rejects_unverified_source_values() {
    assert_eq!(
        drop_reason(&payload(
            "SessionStart",
            &[("source", Value::from("forked-over-ssh"))]
        )),
        DropReason::InvalidMetadata
    );
}

#[test]
fn user_prompt_submit_round_trips_prompt() {
    let record = accepted(parse_hook_input(
        &payload(
            "UserPromptSubmit",
            &[("prompt", Value::from("fix the bug"))],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::UserPromptSubmit {
            prompt: "fix the bug".to_string()
        }
    );
    let wire = serialize_envelope(&record).unwrap();
    assert!(wire.contains("fix the bug"));
}

#[test]
fn user_prompt_submit_requires_prompt() {
    assert_eq!(
        drop_reason(&payload("UserPromptSubmit", &[])),
        DropReason::MalformedInput
    );
}

#[test]
fn pre_tool_use_round_trips_all_fields() {
    let record = accepted(parse_hook_input(
        &payload(
            "PreToolUse",
            &[
                ("tool_name", Value::from("Edit")),
                ("tool_use_id", Value::from("call_1")),
                ("tool_input", serde_json::json!({"file_path": "src/lib.rs"})),
                ("agent_id", Value::from("agent-1")),
                ("agent_type", Value::from("general-purpose")),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::PreToolUse {
            tool_name: "Edit".to_string(),
            tool_use_id: "call_1".to_string(),
            tool_input: "{\"file_path\":\"src/lib.rs\"}".to_string(),
            prompt_id: None,
            agent_id: Some("agent-1".to_string()),
            agent_type: Some("general-purpose".to_string()),
        }
    );
    assert_eq!(record.event.agent_id(), Some("agent-1"));
    let wire = serialize_envelope(&record).unwrap();
    assert!(wire.contains("src/lib.rs"));
    assert!(wire.contains("agent-1"));
}

#[test]
fn pre_tool_use_requires_tool_name_and_use_id_and_input() {
    assert_eq!(
        drop_reason(&payload(
            "PreToolUse",
            &[
                ("tool_use_id", Value::from("call_1")),
                ("tool_input", serde_json::json!({}))
            ]
        )),
        DropReason::MalformedInput
    );
    assert_eq!(
        drop_reason(&payload(
            "PreToolUse",
            &[
                ("tool_name", Value::from("Edit")),
                ("tool_input", serde_json::json!({}))
            ]
        )),
        DropReason::MalformedInput
    );
    assert_eq!(
        drop_reason(&payload(
            "PreToolUse",
            &[
                ("tool_name", Value::from("Edit")),
                ("tool_use_id", Value::from("call_1")),
            ]
        )),
        DropReason::MalformedInput
    );
    // tool_input present but not a JSON object.
    assert_eq!(
        drop_reason(&payload(
            "PreToolUse",
            &[
                ("tool_name", Value::from("Edit")),
                ("tool_use_id", Value::from("call_1")),
                ("tool_input", Value::from("not an object")),
            ]
        )),
        DropReason::MalformedInput
    );
}

#[test]
fn pre_tool_use_has_no_agent_context_when_absent() {
    let record = accepted(parse_hook_input(
        &payload(
            "PreToolUse",
            &[
                ("tool_name", Value::from("Bash")),
                ("tool_use_id", Value::from("call_2")),
                ("tool_input", serde_json::json!({"command": "ls"})),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(record.event.agent_id(), None);
}

#[test]
fn prompt_id_is_an_optional_bounded_label_on_correlation_events() {
    let cases = [
        (
            "PreToolUse",
            vec![
                ("tool_name", Value::from("Bash")),
                ("tool_use_id", Value::from("call-pre")),
                ("tool_input", serde_json::json!({})),
                ("prompt_id", Value::from("prompt-1")),
            ],
        ),
        (
            "PostToolUse",
            vec![
                ("tool_name", Value::from("Bash")),
                ("tool_use_id", Value::from("call-post")),
                ("tool_input", serde_json::json!({})),
                ("tool_response", Value::from("ok")),
                ("prompt_id", Value::from("prompt-1")),
            ],
        ),
        (
            "PermissionRequest",
            vec![
                ("tool_name", Value::from("Bash")),
                ("tool_input", serde_json::json!({})),
                ("prompt_id", Value::from("prompt-1")),
            ],
        ),
        (
            "Notification",
            vec![
                ("message", Value::from("waiting")),
                ("prompt_id", Value::from("prompt-1")),
            ],
        ),
    ];
    for (event_name, fields) in cases {
        let record = accepted(parse_hook_input(&payload(event_name, &fields), RECEIVED));
        let wire = serialize_envelope(&record).expect("prompt_id fixture fits");
        assert!(wire.contains("prompt-1"));
        let prompt_id = match record.event {
            ClaudeEvent::PreToolUse { prompt_id, .. }
            | ClaudeEvent::PostToolUse { prompt_id, .. }
            | ClaudeEvent::PermissionRequest { prompt_id, .. }
            | ClaudeEvent::Notification { prompt_id, .. } => prompt_id,
            _ => unreachable!("fixture event name and typed event diverged"),
        };
        assert_eq!(
            prompt_id.as_deref(),
            Some("prompt-1"),
            "{event_name} lost prompt_id"
        );
    }
}

#[test]
fn prompt_id_over_the_label_bound_drops_each_correlation_event() {
    let too_long = Value::from("p".repeat(MAX_LABEL_LEN + 1));
    let cases = [
        (
            "PreToolUse",
            vec![
                ("tool_name", Value::from("Bash")),
                ("tool_use_id", Value::from("call-pre")),
                ("tool_input", serde_json::json!({})),
                ("prompt_id", too_long.clone()),
            ],
        ),
        (
            "PostToolUse",
            vec![
                ("tool_name", Value::from("Bash")),
                ("tool_use_id", Value::from("call-post")),
                ("tool_input", serde_json::json!({})),
                ("tool_response", Value::from("ok")),
                ("prompt_id", too_long.clone()),
            ],
        ),
        (
            "PermissionRequest",
            vec![
                ("tool_name", Value::from("Bash")),
                ("tool_input", serde_json::json!({})),
                ("prompt_id", too_long.clone()),
            ],
        ),
        (
            "Notification",
            vec![("message", Value::from("waiting")), ("prompt_id", too_long)],
        ),
    ];
    for (event_name, fields) in cases {
        assert_eq!(
            drop_reason(&payload(event_name, &fields)),
            DropReason::InvalidLabel,
            "{event_name} must validate prompt_id",
        );
    }
}

#[test]
fn post_tool_use_round_trips_response() {
    let record = accepted(parse_hook_input(
        &payload(
            "PostToolUse",
            &[
                ("tool_name", Value::from("Bash")),
                ("tool_use_id", Value::from("call_3")),
                ("tool_input", serde_json::json!({"command": "cargo test"})),
                ("tool_response", Value::from("all tests passed")),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::PostToolUse {
            tool_name: "Bash".to_string(),
            tool_use_id: "call_3".to_string(),
            tool_input: "{\"command\":\"cargo test\"}".to_string(),
            tool_response: "all tests passed".to_string(),
            prompt_id: None,
            agent_id: None,
            agent_type: None,
        }
    );
    let wire = serialize_envelope(&record).unwrap();
    assert!(wire.contains("all tests passed"));
}

/// Spec R14: "`tool_response` (bounded JSON value: object or string)" — a
/// real `AskUserQuestion` completion carries an object, e.g.
/// `{"answers": {...}}` (`tasks/spikes/2026-09-08-question-tool-events.md`).
/// This must be accepted as a serialized JSON string, mirroring how
/// `tool_input` handles an object, not dropped as malformed.
#[test]
fn post_tool_use_accepts_an_object_tool_response() {
    let record = accepted(parse_hook_input(
        &payload(
            "PostToolUse",
            &[
                ("tool_name", Value::from("AskUserQuestion")),
                ("tool_use_id", Value::from("call_ask")),
                ("tool_input", serde_json::json!({"questions": []})),
                (
                    "tool_response",
                    serde_json::json!({"answers": {"Pick one": "Delta"}}),
                ),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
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

#[test]
fn post_tool_use_requires_tool_response() {
    assert_eq!(
        drop_reason(&payload(
            "PostToolUse",
            &[
                ("tool_name", Value::from("Bash")),
                ("tool_use_id", Value::from("call_3")),
                ("tool_input", serde_json::json!({})),
            ]
        )),
        DropReason::MalformedInput
    );
}

#[test]
fn post_tool_use_failure_round_trips_error_fields() {
    let record = accepted(parse_hook_input(
        &payload(
            "PostToolUseFailure",
            &[
                ("tool_name", Value::from("Bash")),
                ("tool_use_id", Value::from("call_4")),
                ("tool_input", serde_json::json!({"command": "false"})),
                ("error", Value::from("exit code 1")),
                ("error_type", Value::from("nonzero_exit")),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::PostToolUseFailure {
            tool_name: "Bash".to_string(),
            tool_use_id: "call_4".to_string(),
            tool_input: "{\"command\":\"false\"}".to_string(),
            error: "exit code 1".to_string(),
            error_type: Some("nonzero_exit".to_string()),
            agent_id: None,
            agent_type: None,
        }
    );
}

#[test]
fn permission_request_round_trips_tool_name_use_id_and_input() {
    let record = accepted(parse_hook_input(
        &payload(
            "PermissionRequest",
            &[
                ("tool_name", Value::from("Bash")),
                ("tool_use_id", Value::from("call_9")),
                ("tool_input", serde_json::json!({"command": "rm -rf /"})),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::PermissionRequest {
            tool_name: "Bash".to_string(),
            tool_use_id: Some("call_9".to_string()),
            tool_input: "{\"command\":\"rm -rf /\"}".to_string(),
            prompt_id: None,
        }
    );
    assert_eq!(record.event.tool_use_id(), Some("call_9"));
}

/// Spec R14: "optional `tool_use_id` (label when present)" — a real
/// `PermissionRequest` for e.g. `AskUserQuestion` carries no `tool_use_id`
/// at all (`tasks/spikes/2026-09-08-question-tool-events.md`). This must be
/// accepted, not dropped as malformed.
#[test]
fn permission_request_accepts_absent_tool_use_id() {
    let record = accepted(parse_hook_input(
        &payload(
            "PermissionRequest",
            &[
                ("tool_name", Value::from("Bash")),
                ("tool_input", serde_json::json!({"command": "rm -rf /"})),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::PermissionRequest {
            tool_name: "Bash".to_string(),
            tool_use_id: None,
            tool_input: "{\"command\":\"rm -rf /\"}".to_string(),
            prompt_id: None,
        }
    );
    assert_eq!(record.event.tool_use_id(), None);
    let wire = serialize_envelope(&record).unwrap();
    assert!(!wire.contains("tool_use_id"));
}

#[test]
fn permission_request_rejects_an_oversized_tool_use_id() {
    assert_eq!(
        drop_reason(&payload(
            "PermissionRequest",
            &[
                ("tool_name", Value::from("Bash")),
                ("tool_use_id", Value::from("c".repeat(MAX_LABEL_LEN + 1))),
                ("tool_input", serde_json::json!({})),
            ]
        )),
        DropReason::InvalidLabel
    );
}

#[test]
fn permission_denied_round_trips_with_and_without_reason() {
    let record = accepted(parse_hook_input(
        &payload(
            "PermissionDenied",
            &[
                ("tool_name", Value::from("Bash")),
                ("tool_use_id", Value::from("call_9")),
                ("denial_reason", Value::from("policy forbids rm -rf")),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::PermissionDenied {
            tool_name: "Bash".to_string(),
            tool_use_id: "call_9".to_string(),
            denial_reason: Some("policy forbids rm -rf".to_string()),
        }
    );
    assert_eq!(record.event.tool_use_id(), Some("call_9"));

    let without_reason = accepted(parse_hook_input(
        &payload(
            "PermissionDenied",
            &[
                ("tool_name", Value::from("Bash")),
                ("tool_use_id", Value::from("call_9")),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        without_reason.event,
        ClaudeEvent::PermissionDenied {
            tool_name: "Bash".to_string(),
            tool_use_id: "call_9".to_string(),
            denial_reason: None,
        }
    );
}

#[test]
fn permission_denied_requires_tool_name_and_use_id() {
    assert_eq!(
        drop_reason(&payload(
            "PermissionDenied",
            &[("tool_use_id", Value::from("call_9"))]
        )),
        DropReason::MalformedInput
    );
    assert_eq!(
        drop_reason(&payload(
            "PermissionDenied",
            &[("tool_name", Value::from("Bash"))]
        )),
        DropReason::MalformedInput
    );
}

#[test]
fn elicitation_round_trips_all_fields() {
    let record = accepted(parse_hook_input(
        &payload(
            "Elicitation",
            &[
                ("tool_use_id", Value::from("call_10")),
                ("server_name", Value::from("my-mcp-server")),
                ("elicitation_request", Value::from("confirm deletion?")),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::Elicitation {
            tool_use_id: "call_10".to_string(),
            server_name: "my-mcp-server".to_string(),
            elicitation_request: "confirm deletion?".to_string(),
        }
    );
    assert_eq!(record.event.tool_use_id(), Some("call_10"));
}

#[test]
fn elicitation_requires_all_fields() {
    assert_eq!(
        drop_reason(&payload(
            "Elicitation",
            &[
                ("server_name", Value::from("my-mcp-server")),
                ("elicitation_request", Value::from("confirm?")),
            ]
        )),
        DropReason::MalformedInput
    );
    assert_eq!(
        drop_reason(&payload(
            "Elicitation",
            &[
                ("tool_use_id", Value::from("call_10")),
                ("elicitation_request", Value::from("confirm?")),
            ]
        )),
        DropReason::MalformedInput
    );
    assert_eq!(
        drop_reason(&payload(
            "Elicitation",
            &[
                ("tool_use_id", Value::from("call_10")),
                ("server_name", Value::from("my-mcp-server")),
            ]
        )),
        DropReason::MalformedInput
    );
}

#[test]
fn elicitation_result_round_trips_all_fields() {
    let record = accepted(parse_hook_input(
        &payload(
            "ElicitationResult",
            &[
                ("tool_use_id", Value::from("call_10")),
                ("server_name", Value::from("my-mcp-server")),
                ("user_response", Value::from("yes, delete it")),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::ElicitationResult {
            tool_use_id: "call_10".to_string(),
            server_name: "my-mcp-server".to_string(),
            user_response: "yes, delete it".to_string(),
        }
    );
    assert_eq!(record.event.tool_use_id(), Some("call_10"));
}

// The real Claude payload names the text field `message`, not
// `notification_message` (`tasks/spikes/2026-09-08-question-tool-events.md`)
// — `notification_message` is this crate's own `ClaudeEvent` field name.
#[test]
fn notification_round_trips_type_and_message() {
    let record = accepted(parse_hook_input(
        &payload(
            "Notification",
            &[
                ("notification_type", Value::from("permission")),
                ("message", Value::from("waiting for approval")),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::Notification {
            notification_type: Some("permission".to_string()),
            notification_message: "waiting for approval".to_string(),
            prompt_id: None,
        }
    );
}

#[test]
fn notification_requires_message_but_not_type() {
    let record = accepted(parse_hook_input(
        &payload("Notification", &[("message", Value::from("idle"))]),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::Notification {
            notification_type: None,
            notification_message: "idle".to_string(),
            prompt_id: None,
        }
    );
    assert_eq!(
        drop_reason(&payload("Notification", &[])),
        DropReason::MalformedInput
    );
    // The old (wrong) raw key name is no longer read at all — a payload
    // carrying only it is treated as missing the required field.
    assert_eq!(
        drop_reason(&payload(
            "Notification",
            &[("notification_message", Value::from("idle"))]
        )),
        DropReason::MalformedInput
    );
}

#[test]
fn stop_round_trips_final_message_and_agent_context() {
    let record = accepted(parse_hook_input(
        &payload(
            "Stop",
            &[
                ("last_assistant_message", Value::from("done")),
                ("agent_id", Value::from("agent-9")),
                ("agent_type", Value::from("explore")),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::Stop {
            last_assistant_message: "done".to_string(),
            agent_id: Some("agent-9".to_string()),
            agent_type: Some("explore".to_string()),
        }
    );
    assert_eq!(record.event.agent_id(), Some("agent-9"));
}

#[test]
fn stop_failure_round_trips_error_type_and_omits_error_text() {
    let record = accepted(parse_hook_input(
        &payload(
            "StopFailure",
            &[
                ("error_type", Value::from("timeout")),
                ("error", Value::from("SENTINEL_ERROR")),
                ("last_assistant_message", Value::from("SENTINEL_ASSISTANT")),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::StopFailure {
            error_type: Some("timeout".to_string())
        }
    );
    let wire = serialize_envelope(&record).unwrap();
    assert!(!wire.contains("SENTINEL"));
}

#[test]
fn stop_failure_error_type_may_be_absent() {
    let record = accepted(parse_hook_input(&payload("StopFailure", &[]), RECEIVED));
    assert_eq!(record.event, ClaudeEvent::StopFailure { error_type: None });
}

#[test]
fn subagent_start_round_trips_identity_and_prompt() {
    let record = accepted(parse_hook_input(
        &payload(
            "SubagentStart",
            &[
                ("agent_id", Value::from("agent-42")),
                ("agent_type", Value::from("general-purpose")),
                ("agent_prompt", Value::from("investigate the flaky test")),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::SubagentStart {
            agent_id: "agent-42".to_string(),
            agent_type: Some("general-purpose".to_string()),
            agent_prompt: Some("investigate the flaky test".to_string()),
            transcript_path: None,
        }
    );
    assert_eq!(record.event.agent_id(), Some("agent-42"));
}

#[test]
fn subagent_start_requires_agent_id() {
    assert_eq!(
        drop_reason(&payload(
            "SubagentStart",
            &[("agent_prompt", Value::from("go"))]
        )),
        DropReason::MalformedInput
    );
}

#[test]
fn subagent_start_accepts_without_agent_prompt() {
    let record = accepted(parse_hook_input(
        &payload("SubagentStart", &[("agent_id", Value::from("a"))]),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::SubagentStart {
            agent_id: "a".to_string(),
            agent_type: None,
            agent_prompt: None,
            transcript_path: None,
        }
    );
}

#[test]
fn subagent_start_round_trips_the_parents_transcript_path() {
    let record = accepted(parse_hook_input(
        &payload(
            "SubagentStart",
            &[
                ("agent_id", Value::from("agent-42")),
                (
                    "transcript_path",
                    Value::from("/home/u/.claude/projects/-w/sess.jsonl"),
                ),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::SubagentStart {
            agent_id: "agent-42".to_string(),
            agent_type: None,
            agent_prompt: None,
            transcript_path: Some("/home/u/.claude/projects/-w/sess.jsonl".to_string()),
        }
    );
}

#[test]
fn subagent_stop_round_trips_identity_and_stop_reason() {
    let record = accepted(parse_hook_input(
        &payload(
            "SubagentStop",
            &[
                ("agent_id", Value::from("agent-42")),
                ("agent_type", Value::from("general-purpose")),
                ("last_assistant_message", Value::from("found the bug")),
                ("stop_reason", Value::from("completed")),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::SubagentStop {
            agent_id: "agent-42".to_string(),
            agent_type: Some("general-purpose".to_string()),
            last_assistant_message: "found the bug".to_string(),
            stop_reason: Some("completed".to_string()),
        }
    );
}

#[test]
fn session_end_reason_is_accepted() {
    for (raw, expected) in [
        ("clear", SessionEndReason::Clear),
        ("resume", SessionEndReason::Resume),
        ("logout", SessionEndReason::Logout),
        ("prompt_input_exit", SessionEndReason::PromptInputExit),
        ("other", SessionEndReason::Other),
    ] {
        let record = accepted(parse_hook_input(
            &payload("SessionEnd", &[("reason", Value::from(raw))]),
            RECEIVED,
        ));
        assert_eq!(
            record.event,
            ClaudeEvent::SessionEnd {
                reason: Some(expected)
            },
            "reason {raw}"
        );
    }
}

#[test]
fn session_end_reason_may_be_absent() {
    let record = accepted(parse_hook_input(&payload("SessionEnd", &[]), RECEIVED));
    assert_eq!(record.event, ClaudeEvent::SessionEnd { reason: None });
}

#[test]
fn session_end_rejects_unverified_reason_values() {
    assert_eq!(
        drop_reason(&payload(
            "SessionEnd",
            &[("reason", Value::from("user_abandoned"))]
        )),
        DropReason::InvalidMetadata
    );
}

// -- Bounds: truncation and label length -----------------------------

#[test]
fn bounded_fields_are_truncated_with_a_marker_not_dropped() {
    let huge = "x".repeat(MAX_FIELD_BYTES + 500);
    let record = accepted(parse_hook_input(
        &payload("UserPromptSubmit", &[("prompt", Value::from(huge.clone()))]),
        RECEIVED,
    ));
    let ClaudeEvent::UserPromptSubmit { prompt } = record.event else {
        panic!("expected UserPromptSubmit");
    };
    assert!(prompt.len() < huge.len(), "prompt must be truncated");
    assert!(
        prompt.ends_with(TRUNCATION_MARKER),
        "truncated prompt must carry the marker: {prompt}"
    );
    assert!(prompt.len() <= MAX_FIELD_BYTES + TRUNCATION_MARKER.len());
}

#[test]
fn bounded_field_at_or_under_the_cap_is_not_marked() {
    let exact = "y".repeat(MAX_FIELD_BYTES);
    let record = accepted(parse_hook_input(
        &payload(
            "UserPromptSubmit",
            &[("prompt", Value::from(exact.clone()))],
        ),
        RECEIVED,
    ));
    let ClaudeEvent::UserPromptSubmit { prompt } = record.event else {
        panic!("expected UserPromptSubmit");
    };
    assert_eq!(prompt, exact);
    assert!(!prompt.contains(TRUNCATION_MARKER));
}

#[test]
fn truncation_cuts_at_a_valid_utf8_boundary() {
    // Each 'é' is 2 UTF-8 bytes; a naive byte-cut at MAX_FIELD_BYTES
    // would land mid-character since MAX_FIELD_BYTES is even but the
    // content here is offset by one leading ASCII byte.
    let huge = format!("a{}", "é".repeat(MAX_FIELD_BYTES));
    let record = accepted(parse_hook_input(
        &payload("UserPromptSubmit", &[("prompt", Value::from(huge))]),
        RECEIVED,
    ));
    let ClaudeEvent::UserPromptSubmit { prompt } = record.event else {
        panic!("expected UserPromptSubmit");
    };
    // Must still be valid UTF-8 (guaranteed by the type) and end with
    // the marker.
    assert!(prompt.ends_with(TRUNCATION_MARKER));
}

#[test]
fn oversized_label_drops_the_whole_event() {
    assert_eq!(
        drop_reason(&payload(
            "PreToolUse",
            &[
                ("tool_name", Value::from("i".repeat(MAX_LABEL_LEN + 1))),
                ("tool_use_id", Value::from("call_1")),
                ("tool_input", serde_json::json!({})),
            ]
        )),
        DropReason::InvalidLabel
    );
    // An optional label over the bound also drops the whole event.
    assert_eq!(
        drop_reason(&payload(
            "PreToolUse",
            &[
                ("tool_name", Value::from("Edit")),
                ("tool_use_id", Value::from("call_1")),
                ("tool_input", serde_json::json!({})),
                ("agent_id", Value::from("a".repeat(MAX_LABEL_LEN + 1))),
            ]
        )),
        DropReason::InvalidLabel
    );
}

#[test]
fn label_at_exactly_the_bound_is_accepted() {
    let max_label = "i".repeat(MAX_LABEL_LEN);
    let record = accepted(parse_hook_input(
        &payload(
            "PreToolUse",
            &[
                ("tool_name", Value::from(max_label.clone())),
                ("tool_use_id", Value::from("call_1")),
                ("tool_input", serde_json::json!({})),
            ],
        ),
        RECEIVED,
    ));
    assert_eq!(
        record.event,
        ClaudeEvent::PreToolUse {
            tool_name: max_label,
            tool_use_id: "call_1".to_string(),
            tool_input: "{}".to_string(),
            prompt_id: None,
            agent_id: None,
            agent_type: None,
        }
    );
}

#[test]
fn wrong_type_label_is_invalid_label() {
    assert_eq!(
        drop_reason(&payload(
            "PreToolUse",
            &[
                ("tool_name", serde_json::json!(5)),
                ("tool_use_id", Value::from("call_1")),
                ("tool_input", serde_json::json!({})),
            ]
        )),
        DropReason::MalformedInput
    );
    assert_eq!(
        drop_reason(&payload(
            "PreToolUse",
            &[
                ("tool_name", Value::from("Edit")),
                ("tool_use_id", Value::from("call_1")),
                ("tool_input", serde_json::json!({})),
                ("agent_id", serde_json::json!(5)),
            ]
        )),
        DropReason::InvalidLabel
    );
}

// -- Allowlist and identity/envelope bounds (unchanged from T02) ------

#[test]
fn malformed_json_is_dropped() {
    for input in [
        "",
        "not json",
        "{\"hook_event_name\":",
        "[1,2,3]",
        "null",
        "42",
    ] {
        assert_eq!(
            parse_hook_input(input, RECEIVED),
            ParseOutcome::Dropped(DropReason::MalformedInput),
            "payload {input:?}"
        );
    }
}

#[test]
fn missing_event_name_is_dropped() {
    let input = "{\"session_id\":\"s\",\"cwd\":\"/w\"}";
    assert_eq!(
        parse_hook_input(input, RECEIVED),
        ParseOutcome::Dropped(DropReason::MalformedInput)
    );
}

#[test]
fn events_outside_the_r13_allowlist_are_dropped_without_forwarding() {
    // Real hook events outside this dashboard's scope
    // (`claude.md` R13): reviewed and deliberately excluded, not
    // pending verification like the fifteen above.
    for name in [
        "TaskCreated",
        "ConfigChange",
        "WorktreeCreate",
        "PreCompact",
        "CwdChanged",
    ] {
        let mut map = Map::new();
        map.insert("hook_event_name".into(), Value::from(name));
        map.insert("session_id".into(), Value::from("s"));
        map.insert("cwd".into(), Value::from("/w"));
        map.insert("prompt".into(), Value::from("SENTINEL_PROMPT"));
        let input = serde_json::to_string(&Value::Object(map)).unwrap();
        match parse_hook_input(&input, RECEIVED) {
            ParseOutcome::Dropped(DropReason::UnknownEvent) => {}
            other => panic!("{name}: expected unknown-event drop, got {other:?}"),
        }
    }
}

#[test]
fn oversized_input_is_dropped_before_parsing() {
    let input = format!("{{\"pad\":\"{}\"}}", "x".repeat(MAX_HOOK_INPUT_BYTES + 1));
    assert_eq!(
        parse_hook_input(&input, RECEIVED),
        ParseOutcome::Dropped(DropReason::OversizedInput)
    );
}

/// R15 (advisor review round 2): a legitimately large single tool
/// result — e.g. a `Read` of a big file — must be accepted and
/// truncated, not dropped whole, as long as the raw payload stays under
/// the 2 MiB whole-payload cap. This supersedes the old test that
/// proved the 256 KiB cap; that cap could still wrongly whole-drop a
/// payload this size.
#[test]
fn a_large_but_under_cap_raw_payload_is_accepted_and_truncated_not_dropped() {
    // 1.5 MiB tool_response: well under MAX_HOOK_INPUT_BYTES (2 MiB),
    // well over MAX_FIELD_BYTES (4096).
    let huge_response = "x".repeat(1_500_000);
    let input = payload(
        "PostToolUse",
        &[
            ("tool_name", Value::from("Read")),
            ("tool_use_id", Value::from("call_big")),
            ("tool_input", serde_json::json!({"file_path": "big.log"})),
            ("tool_response", Value::from(huge_response.clone())),
        ],
    );
    assert!(
        input.len() > 1_500_000 && input.len() < MAX_HOOK_INPUT_BYTES,
        "fixture must exercise the 'large but under cap' band, got {} bytes",
        input.len()
    );
    let record = accepted(parse_hook_input(&input, RECEIVED));
    let ClaudeEvent::PostToolUse {
        ref tool_response, ..
    } = record.event
    else {
        panic!("expected PostToolUse");
    };
    assert!(
        tool_response.len() < huge_response.len(),
        "tool_response must be truncated"
    );
    assert!(tool_response.ends_with(TRUNCATION_MARKER));
    assert!(tool_response.len() <= MAX_FIELD_BYTES + TRUNCATION_MARKER.len());
    // The delivered envelope itself must still fit the (unchanged) wire
    // bound — only the raw whole-payload cap moved.
    let wire = serialize_envelope(&record).expect("truncated envelope must fit");
    assert!(wire.len() <= MAX_ENVELOPE_BYTES);
}

#[test]
fn invalid_session_ids_are_dropped() {
    for session_id in ["", "   ", &"i".repeat(MAX_SESSION_ID_LEN + 1)] {
        let mut map = Map::new();
        map.insert("hook_event_name".into(), Value::from("SessionStart"));
        map.insert("session_id".into(), Value::from(session_id));
        map.insert("cwd".into(), Value::from("/w"));
        let input = serde_json::to_string(&Value::Object(map)).unwrap();
        assert_eq!(
            parse_hook_input(&input, RECEIVED),
            ParseOutcome::Dropped(DropReason::InvalidSessionId),
            "session_id {session_id:?}"
        );
    }
}

#[test]
fn missing_session_id_is_malformed() {
    let input = "{\"hook_event_name\":\"SessionStart\",\"cwd\":\"/w\"}";
    assert_eq!(
        parse_hook_input(input, RECEIVED),
        ParseOutcome::Dropped(DropReason::MalformedInput)
    );
}

#[test]
fn invalid_cwds_are_dropped() {
    for cwd in ["", "   ", &"p".repeat(MAX_CWD_LEN + 1)] {
        let mut map = Map::new();
        map.insert("hook_event_name".into(), Value::from("SessionStart"));
        map.insert("session_id".into(), Value::from("s"));
        map.insert("cwd".into(), Value::from(cwd));
        let input = serde_json::to_string(&Value::Object(map)).unwrap();
        assert_eq!(
            parse_hook_input(&input, RECEIVED),
            ParseOutcome::Dropped(DropReason::InvalidCwd),
            "cwd {cwd:?}"
        );
    }
}

#[test]
fn identity_bounds_are_measured_in_utf8_bytes() {
    let bounded = serde_json::json!({
        "hook_event_name": "SessionStart",
        "session_id": "é".repeat(MAX_SESSION_ID_LEN / 2),
        "cwd": "é".repeat(MAX_CWD_LEN / 2),
    })
    .to_string();
    assert!(matches!(
        parse_hook_input(&bounded, RECEIVED),
        ParseOutcome::Accepted(_)
    ));

    let oversized_id = serde_json::json!({
        "hook_event_name": "SessionStart",
        "session_id": "é".repeat(MAX_SESSION_ID_LEN / 2 + 1),
        "cwd": "/w",
    })
    .to_string();
    assert_eq!(
        parse_hook_input(&oversized_id, RECEIVED),
        ParseOutcome::Dropped(DropReason::InvalidSessionId)
    );

    let oversized_cwd = serde_json::json!({
        "hook_event_name": "SessionStart",
        "session_id": "s",
        "cwd": "é".repeat(MAX_CWD_LEN / 2 + 1),
    })
    .to_string();
    assert_eq!(
        parse_hook_input(&oversized_cwd, RECEIVED),
        ParseOutcome::Dropped(DropReason::InvalidCwd)
    );
}

#[test]
fn escaped_envelope_overflow_is_dropped_without_serialization_panic() {
    // A control character JSON-escapes to `\u00XX` (6 bytes) rather than
    // 1, so a single MAX_FIELD_BYTES-sized bounded field — which fits the
    // field's own truncation bound, measured in raw bytes before
    // escaping — is still enough to blow the serialized-envelope bound.
    let huge = "\u{1}".repeat(MAX_FIELD_BYTES);
    let input = serde_json::json!({
        "hook_event_name": "UserPromptSubmit",
        "session_id": "s",
        "cwd": "/w",
        "prompt": huge,
    })
    .to_string();
    assert_eq!(
        parse_hook_input(&input, RECEIVED),
        ParseOutcome::Dropped(DropReason::OversizedEnvelope)
    );

    let record = ClaudeHookRecord {
        process_identity: ProcessIdentity::default(),
        session_id: "s".to_owned(),
        cwd: "/w".to_owned(),
        event: ClaudeEvent::UserPromptSubmit {
            prompt: "\u{1}".repeat(MAX_FIELD_BYTES),
        },
        received_at: RECEIVED,
    };
    assert_eq!(
        serialize_envelope(&record),
        Err(EnvelopeSerializeError::Oversized)
    );
}

#[test]
fn wrong_field_types_are_malformed_or_invalid() {
    // session_id as a number
    let num_id = "{\"hook_event_name\":\"SessionStart\",\"session_id\":123,\"cwd\":\"/w\"}";
    assert_eq!(
        parse_hook_input(num_id, RECEIVED),
        ParseOutcome::Dropped(DropReason::MalformedInput)
    );
    // hook_event_name as a number
    let num_name = "{\"hook_event_name\":5,\"session_id\":\"s\",\"cwd\":\"/w\"}";
    assert_eq!(
        parse_hook_input(num_name, RECEIVED),
        ParseOutcome::Dropped(DropReason::MalformedInput)
    );
}

#[test]
fn envelope_is_versioned_newline_delimited_and_bounded() {
    let record = accepted(parse_hook_input(
        &payload("SessionStart", &[("source", Value::from("startup"))]),
        RECEIVED,
    ));
    let wire = serialize_envelope(&record).expect("ordinary envelope must fit the bound");
    assert!(
        wire.ends_with('\n'),
        "envelope not newline-delimited: {wire:?}"
    );
    assert_eq!(wire.matches('\n').count(), 1);
    assert!(wire.len() <= MAX_ENVELOPE_BYTES);
    assert!(!wire.contains("transcript_path"));
    let value: Value = serde_json::from_str(wire.trim_end()).unwrap();
    assert_eq!(
        value["protocol_version"],
        Value::from(ENVELOPE_PROTOCOL_VERSION)
    );
    assert_eq!(
        value["record"]["session_id"],
        "00000000-0000-0000-0000-000000000000"
    );
    assert_eq!(value["record"]["cwd"], "/work/project");
    assert_eq!(value["record"]["event"]["kind"], "session_start");
    assert_eq!(value["record"]["event"]["source"], "startup");
    assert_eq!(value["record"]["received_at"], Value::from(RECEIVED.0));
    let mut keys: Vec<String> = value["record"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "cwd",
            "event",
            "process_identity",
            "received_at",
            "session_id"
        ]
    );
}

#[test]
fn envelope_wire_bytes_use_the_declared_order_and_compact_shape() {
    let record = ClaudeHookRecord {
        process_identity: ProcessIdentity::default(),
        session_id: "s".to_owned(),
        cwd: "/w".to_owned(),
        event: ClaudeEvent::PreToolUse {
            tool_name: "Edit".to_owned(),
            tool_use_id: "call-1".to_owned(),
            tool_input: "{\"path\":\"a\"}".to_owned(),
            prompt_id: None,
            agent_id: None,
            agent_type: Some("general".to_owned()),
        },
        received_at: RECEIVED,
    };
    assert_eq!(
        serialize_envelope(&record).unwrap(),
        "{\"protocol_version\":1,\"record\":{\"session_id\":\"s\",\"cwd\":\"/w\",\"event\":{\"kind\":\"pre_tool_use\",\"tool_name\":\"Edit\",\"tool_use_id\":\"call-1\",\"tool_input\":\"{\\\"path\\\":\\\"a\\\"}\",\"agent_type\":\"general\"},\"received_at\":1700000000000,\"process_identity\":{\"status\":\"unknown\",\"reason\":\"missing_from_envelope\"}}}\n"
    );
}

#[test]
fn envelope_omits_rejected_and_absent_fields_for_every_event_kind() {
    let failed = accepted(parse_hook_input(
        &payload("StopFailure", &[("error", Value::from("SENTINEL_ERROR"))]),
        RECEIVED,
    ));
    let failed_wire = serialize_envelope(&failed).expect("ordinary envelope must fit");
    assert!(!failed_wire.contains("SENTINEL_ERROR"));
    let failed_value: Value = serde_json::from_str(failed_wire.trim_end()).unwrap();
    assert_eq!(
        failed_value["record"]["event"],
        serde_json::json!({"kind": "stop_failure"})
    );

    let ended = accepted(parse_hook_input(
        &payload("SessionEnd", &[("reason", Value::from("other"))]),
        RECEIVED,
    ));
    let ended_wire = serialize_envelope(&ended).expect("ordinary envelope must fit");
    let ended_value: Value = serde_json::from_str(ended_wire.trim_end()).unwrap();
    assert_eq!(
        ended_value["record"]["event"],
        serde_json::json!({"kind": "session_end", "reason": "other"})
    );
}

/// All fifteen R13 event names, in the same order the pre-2026-09-16
/// version of this suite's single leak-guard test used.
const ALL_FIFTEEN_EVENT_NAMES: [&str; 15] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionRequest",
    "PermissionDenied",
    "Elicitation",
    "ElicitationResult",
    "Notification",
    "Stop",
    "StopFailure",
    "SubagentStart",
    "SubagentStop",
    "SessionEnd",
];

/// The minimal required fields for `name`, shared by both leak-guard tests
/// below so each only has to add the one field it's actually checking.
fn required_fields_for(name: &str) -> Vec<(&'static str, Value)> {
    match name {
        "PreToolUse" | "PermissionRequest" => vec![
            ("tool_name", Value::from("Edit")),
            ("tool_use_id", Value::from("c")),
            ("tool_input", serde_json::json!({})),
        ],
        "PostToolUse" => vec![
            ("tool_name", Value::from("Edit")),
            ("tool_use_id", Value::from("c")),
            ("tool_input", serde_json::json!({})),
            ("tool_response", Value::from("ok")),
        ],
        "PostToolUseFailure" => vec![
            ("tool_name", Value::from("Edit")),
            ("tool_use_id", Value::from("c")),
            ("tool_input", serde_json::json!({})),
            ("error", Value::from("boom")),
        ],
        "PermissionDenied" => vec![
            ("tool_name", Value::from("Edit")),
            ("tool_use_id", Value::from("c")),
            ("denial_reason", Value::from("no")),
        ],
        "Elicitation" => vec![
            ("tool_use_id", Value::from("c")),
            ("server_name", Value::from("mcp")),
            ("elicitation_request", Value::from("confirm?")),
        ],
        "ElicitationResult" => vec![
            ("tool_use_id", Value::from("c")),
            ("server_name", Value::from("mcp")),
            ("user_response", Value::from("yes")),
        ],
        "UserPromptSubmit" => vec![("prompt", Value::from("hi"))],
        "Notification" => vec![("message", Value::from("hi"))],
        "Stop" => vec![("last_assistant_message", Value::from("done"))],
        "SubagentStart" => vec![("agent_id", Value::from("a"))],
        "SubagentStop" => vec![
            ("agent_id", Value::from("a")),
            ("last_assistant_message", Value::from("done")),
        ],
        _ => vec![],
    }
}

/// `agent_transcript_path` is unaffected by the 2026-09-16 spec amendment:
/// it still never crosses on any event, including `SubagentStop`, the one
/// event whose real hook payload actually carries it. This is the half of
/// the old `transcript_paths_never_survive_any_event_kind` test that is
/// still true for every one of the fifteen event kinds.
#[test]
fn agent_transcript_path_never_survives_any_event_kind() {
    const SENTINEL_AGENT_TRANSCRIPT_PATH: &str = "/work/project/.claude/agent-transcript.jsonl";
    for name in ALL_FIFTEEN_EVENT_NAMES {
        let mut fields = required_fields_for(name);
        fields.push((
            "agent_transcript_path",
            Value::from(SENTINEL_AGENT_TRANSCRIPT_PATH),
        ));
        let record = accepted(parse_hook_input(&payload(name, &fields), RECEIVED));
        let wire = serialize_envelope(&record).expect("ordinary envelope must fit");
        assert!(
            !wire.contains(SENTINEL_AGENT_TRANSCRIPT_PATH),
            "{name}: agent_transcript_path leaked into {wire}"
        );
    }
}

/// `transcript_path` crosses on exactly `SessionStart` and `SubagentStart`
/// (`claude.md` R14, amended 2026-09-16) and is still dropped, exactly as
/// before the amendment, on every other event kind. This is the half of the
/// old `transcript_paths_never_survive_any_event_kind` test that the
/// amendment made false for two of the fifteen kinds.
#[test]
fn transcript_path_survives_only_on_session_start_and_subagent_start() {
    const SENTINEL_TRANSCRIPT_PATH: &str = "/work/project/.claude/transcript.jsonl";
    for name in ALL_FIFTEEN_EVENT_NAMES {
        let mut fields = required_fields_for(name);
        fields.push(("transcript_path", Value::from(SENTINEL_TRANSCRIPT_PATH)));
        let record = accepted(parse_hook_input(&payload(name, &fields), RECEIVED));
        let wire = serialize_envelope(&record).expect("ordinary envelope must fit");
        let should_survive = matches!(name, "SessionStart" | "SubagentStart");
        assert_eq!(
            wire.contains(SENTINEL_TRANSCRIPT_PATH),
            should_survive,
            "{name}: transcript_path survival was {}, expected {should_survive}",
            wire.contains(SENTINEL_TRANSCRIPT_PATH)
        );
    }
}

#[test]
fn received_at_now_is_epoch_millis() {
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock is before the Unix epoch")
        .as_millis() as u64;
    let now = ReceivedAt::now().epoch_millis();
    let after = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock is before the Unix epoch")
        .as_millis() as u64;
    assert!(
        before <= now && now <= after,
        "receipt time {now} outside [{before}, {after}]"
    );
}

#[tokio::test]
// clippy's await-holding-lock heuristic flags holding `ENV_LOCK` across
// the `deliver` await. This is safe by construction: `ENV_LOCK` only
// serializes this binary's env-mutating tests (all sync and brief), the
// awaited delivery never touches the lock, and holding it prevents a
// race where another env test changes the socket path between set and
// poll. Scope-allow with that reasoning recorded.
#[allow(clippy::await_holding_lock)]
async fn deliver_uses_the_configured_default_path_when_absent() {
    let _guard = ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let prev = env::var_os(SOCKET_ENV_VAR);
    let path = std::env::temp_dir().join(format!(
        "dashboard-claude-deliver-absent-{}.sock",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    env::set_var(SOCKET_ENV_VAR, &path);

    let record = accepted(parse_hook_input(&payload("SessionStart", &[]), RECEIVED));
    let outcome = deliver(&record).await;
    assert_eq!(outcome, DeliveryOutcome::ListenerAbsent);

    match prev {
        Some(value) => env::set_var(SOCKET_ENV_VAR, value),
        None => env::remove_var(SOCKET_ENV_VAR),
    }
}

#[tokio::test]
// Same env-lock reasoning as the test above: ENV_LOCK serializes this
// binary's env-mutating tests and delivery never touches the lock.
#[allow(clippy::await_holding_lock)]
async fn deliver_without_any_user_scoped_location_is_unavailable() {
    let _guard = ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let prev_socket = env::var_os(SOCKET_ENV_VAR);
    let prev_xdg = env::var_os("XDG_RUNTIME_DIR");
    let prev_home = env::var_os("HOME");
    env::remove_var(SOCKET_ENV_VAR);
    env::remove_var("XDG_RUNTIME_DIR");
    env::remove_var("HOME");

    let record = accepted(parse_hook_input(&payload("SessionStart", &[]), RECEIVED));
    let started = std::time::Instant::now();
    let outcome = deliver(&record).await;
    // No user-scoped location -> the harmless best-effort unavailable
    // drop, immediately, with no shared fallback attempted.
    assert_eq!(outcome, DeliveryOutcome::ListenerUnavailable);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "no-location delivery must return immediately"
    );

    match prev_socket {
        Some(value) => env::set_var(SOCKET_ENV_VAR, value),
        None => env::remove_var(SOCKET_ENV_VAR),
    }
    match prev_xdg {
        Some(value) => env::set_var("XDG_RUNTIME_DIR", value),
        None => env::remove_var("XDG_RUNTIME_DIR"),
    }
    match prev_home {
        Some(value) => env::set_var("HOME", value),
        None => env::remove_var("HOME"),
    }
}

#[test]
fn socket_path_is_user_scoped_with_precedence_and_no_shared_fallback() {
    let _guard = ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let prev_socket = env::var_os(SOCKET_ENV_VAR);
    let prev_xdg = env::var_os("XDG_RUNTIME_DIR");
    let prev_home = env::var_os("HOME");

    // 1. Explicit override wins even when the others are set.
    env::set_var(SOCKET_ENV_VAR, "/run/user/1000/override.sock");
    env::set_var("XDG_RUNTIME_DIR", "/run/user/1001");
    env::set_var("HOME", "/home/alice");
    assert_eq!(
        claude_socket_path(),
        Some(PathBuf::from("/run/user/1000/override.sock"))
    );

    // 2. XDG_RUNTIME_DIR wins when no override.
    env::remove_var(SOCKET_ENV_VAR);
    assert_eq!(
        claude_socket_path(),
        Some(PathBuf::from("/run/user/1001/dashboard-claude.sock"))
    );

    // 3. HOME fallback when neither override nor runtime dir is set.
    env::remove_var("XDG_RUNTIME_DIR");
    assert_eq!(
        claude_socket_path(),
        Some(PathBuf::from(
            "/home/alice/.local/state/dashboard/claude.sock"
        ))
    );

    // 4. No user-scoped location at all -> None; there is never a
    //    shared (e.g. OS temp dir) fallback.
    env::remove_var("HOME");
    assert_eq!(claude_socket_path(), None);

    // Restore the process environment for the rest of the binary.
    match prev_socket {
        Some(value) => env::set_var(SOCKET_ENV_VAR, value),
        None => env::remove_var(SOCKET_ENV_VAR),
    }
    match prev_xdg {
        Some(value) => env::set_var("XDG_RUNTIME_DIR", value),
        None => env::remove_var("XDG_RUNTIME_DIR"),
    }
    match prev_home {
        Some(value) => env::set_var("HOME", value),
        None => env::remove_var("HOME"),
    }
}
