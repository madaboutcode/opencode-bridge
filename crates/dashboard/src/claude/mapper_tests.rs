use super::*;

use crate::claude::hook::{ClaudeHookRecord, ReceivedAt, ENVELOPE_PROTOCOL_VERSION};
use crate::session_state::events::{CanonicalEventKind, ToolBehavior};
use crate::session_state::machine::{Diagnostic, MAX_OPEN_TOOLS_PER_SESSION};
use crate::session_state::{Publication, SessionRegistry};

fn envelope(event: ClaudeEvent, received_at: u64) -> ClaudeIpcEnvelope {
    ClaudeIpcEnvelope {
        protocol_version: ENVELOPE_PROTOCOL_VERSION,
        record: ClaudeHookRecord {
            session_id: "top".to_owned(),
            cwd: "/work/project".to_owned(),
            event,
            received_at: ReceivedAt(received_at),
        },
    }
}

fn pre(
    tool_name: &str,
    tool_use_id: &str,
    prompt_id: Option<&str>,
    agent_id: Option<&str>,
    tool_input: &str,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::PreToolUse {
            tool_name: tool_name.to_owned(),
            tool_use_id: tool_use_id.to_owned(),
            tool_input: tool_input.to_owned(),
            prompt_id: prompt_id.map(str::to_owned),
            agent_id: agent_id.map(str::to_owned),
            agent_type: None,
        },
        received_at,
    )
}

fn post(tool_name: &str, tool_use_id: &str, received_at: u64) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::PostToolUse {
            tool_name: tool_name.to_owned(),
            tool_use_id: tool_use_id.to_owned(),
            tool_input: "{}".to_owned(),
            tool_response: "{}".to_owned(),
            prompt_id: None,
            agent_id: None,
            agent_type: None,
        },
        received_at,
    )
}

fn permission(prompt_id: Option<&str>, tool_name: &str, received_at: u64) -> ClaudeIpcEnvelope {
    permission_with_id(None, prompt_id, tool_name, received_at)
}

fn permission_with_id(
    tool_use_id: Option<&str>,
    prompt_id: Option<&str>,
    tool_name: &str,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::PermissionRequest {
            tool_name: tool_name.to_owned(),
            tool_use_id: tool_use_id.map(str::to_owned),
            tool_input: "{}".to_owned(),
            prompt_id: prompt_id.map(str::to_owned),
        },
        received_at,
    )
}

fn notification(prompt_id: Option<&str>, received_at: u64) -> ClaudeIpcEnvelope {
    envelope(
        ClaudeEvent::Notification {
            notification_type: Some("permission_prompt".to_owned()),
            notification_message: "Claude needs permission".to_owned(),
            prompt_id: prompt_id.map(str::to_owned),
        },
        received_at,
    )
}

fn apply(
    mapper: &mut ClaudeIngressMapper,
    registry: &mut SessionRegistry,
    envelope: &ClaudeIpcEnvelope,
) -> Transition {
    mapper
        .map_and_apply(registry, envelope, Instant::now())
        .expect("mapper admission")
        .expect("canonical event")
}

#[test]
fn question_tool_start_is_canonical_and_binding_is_created_only_after_apply() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    let event = mapper
        .map_envelope(
            &mut registry,
            &pre(
                "AskUserQuestion",
                "tool-1",
                Some("prompt-1"),
                None,
                r#"{"questions":[{"question":"Which?"}]}"#,
                10,
            ),
        )
        .unwrap()
        .expect("tool start event");

    assert_eq!(
        mapper.binding_count(),
        0,
        "mapping stages, but does not bind"
    );
    let CanonicalEventKind::ToolStarted {
        id,
        behavior,
        action,
        file,
    } = &event.kind
    else {
        panic!("expected ToolStarted, got {:?}", event.kind);
    };
    assert_eq!(id, &ToolId::new("tool-1"));
    assert_eq!(
        *behavior,
        ToolBehavior::RequiresHumanInput(NeedsKind::Question)
    );
    assert_eq!(action.as_deref(), Some("running: AskUserQuestion"));
    assert_eq!(*file, None);
    mapper.apply_event(&mut registry, event, Instant::now());
    assert_eq!(mapper.binding_count(), 1);
}

#[test]
fn no_id_permission_uses_unique_prompt_and_tool_match() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    apply(
        &mut mapper,
        &mut registry,
        &pre("Bash", "tool-1", Some("prompt-1"), None, "{}", 10),
    );

    let event = mapper
        .map_envelope(&mut registry, &permission(Some("prompt-1"), "Bash", 20))
        .unwrap()
        .unwrap();
    let target = event.target;
    assert!(matches!(
        event.kind,
        CanonicalEventKind::HumanAttentionRequested {
            related_tool: Some(_),
            detail: AttentionDetail::Primary,
            ..
        }
    ));
    mapper.apply_event(&mut registry, event, Instant::now());
    assert!(registry.contains(target));
}

#[test]
fn explicit_permission_id_does_not_fall_back_to_prompt_correlation() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    apply(
        &mut mapper,
        &mut registry,
        &pre("Bash", "tool-a", Some("prompt-a"), None, "{}", 10),
    );

    let explicit_id = mapper
        .map_envelope(
            &mut registry,
            &permission_with_id(Some("different-tool"), Some("prompt-a"), "Bash", 20),
        )
        .unwrap()
        .unwrap();
    assert!(matches!(
        explicit_id.kind,
        CanonicalEventKind::HumanAttentionRequested {
            related_tool: None,
            ..
        }
    ));

    let no_id = mapper
        .map_envelope(&mut registry, &permission(Some("prompt-a"), "Bash", 21))
        .unwrap()
        .unwrap();
    assert!(matches!(
        no_id.kind,
        CanonicalEventKind::HumanAttentionRequested {
            related_tool: Some(_),
            ..
        }
    ));
}

#[test]
fn ambiguous_prompt_candidates_stay_uncorrelated() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    apply(
        &mut mapper,
        &mut registry,
        &pre("Bash", "tool-1", Some("prompt-1"), None, "{}", 10),
    );
    apply(
        &mut mapper,
        &mut registry,
        &pre("Bash", "tool-2", Some("prompt-1"), None, "{}", 11),
    );

    let event = mapper
        .map_envelope(&mut registry, &permission(Some("prompt-1"), "Bash", 20))
        .unwrap()
        .unwrap();
    assert!(matches!(
        event.kind,
        CanonicalEventKind::HumanAttentionRequested {
            related_tool: None,
            ..
        }
    ));
}

#[test]
fn prompt_correlation_is_scoped_to_the_native_session() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    let mut other_session = pre("Bash", "tool-b", Some("shared-prompt"), None, "{}", 10);
    other_session.record.session_id = "other".to_owned();
    apply(&mut mapper, &mut registry, &other_session);

    let event = mapper
        .map_envelope(
            &mut registry,
            &permission(Some("shared-prompt"), "Bash", 20),
        )
        .unwrap()
        .unwrap();
    assert!(matches!(
        event.kind,
        CanonicalEventKind::HumanAttentionRequested {
            related_tool: None,
            ..
        }
    ));
}

#[test]
fn notification_uses_unique_prompt_but_marks_text_as_fallback() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    apply(
        &mut mapper,
        &mut registry,
        &pre("Bash", "tool-1", Some("prompt-1"), None, "{}", 10),
    );

    let event = mapper
        .map_envelope(&mut registry, &notification(Some("prompt-1"), 20))
        .unwrap()
        .unwrap();
    assert!(matches!(
        event.kind,
        CanonicalEventKind::HumanAttentionRequested {
            related_tool: Some(_),
            detail: AttentionDetail::Fallback,
            text: Some(_),
            ..
        }
    ));
}

#[test]
fn matching_post_without_agent_id_routes_to_bound_child_and_cleans_binding() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    apply(
        &mut mapper,
        &mut registry,
        &pre(
            "Bash",
            "tool-child",
            Some("prompt-child"),
            Some("worker"),
            r#"{"command":"cargo test"}"#,
            10,
        ),
    );
    let transition = apply(&mut mapper, &mut registry, &post("Bash", "tool-child", 20));
    let Publication::Snapshot(projection) = transition.publication else {
        panic!("expected child terminal snapshot");
    };
    assert_eq!(
        projection.attention,
        crate::snapshot::AttentionState::Idle {
            last_update: crate::snapshot::Timestamp::from_epoch_millis(20),
        }
    );
    assert_eq!(mapper.binding_count(), 0, "terminal removes its binding");
}

#[test]
fn terminal_cleanup_uses_native_identity_not_canonical_target() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    let start_a = mapper
        .map_envelope(
            &mut registry,
            &pre("Bash", "tool-a", Some("prompt-a"), None, "{}", 10),
        )
        .unwrap()
        .unwrap();
    let top_target = start_a.target;
    mapper.apply_event(&mut registry, start_a, Instant::now());
    apply(
        &mut mapper,
        &mut registry,
        &pre("Bash", "tool-b", Some("prompt-b"), None, "{}", 11),
    );
    assert_eq!(mapper.binding_count(), 2);

    let terminal = envelope(
        ClaudeEvent::PostToolUse {
            tool_name: "Bash".to_owned(),
            tool_use_id: "tool-a".to_owned(),
            tool_input: "{}".to_owned(),
            tool_response: "{}".to_owned(),
            prompt_id: None,
            agent_id: Some("worker".to_owned()),
            agent_type: None,
        },
        20,
    );
    apply(&mut mapper, &mut registry, &terminal);
    assert_eq!(
        mapper.binding_count(),
        1,
        "only tool-a's binding is removed"
    );

    let surviving = mapper
        .map_envelope(&mut registry, &permission(Some("prompt-b"), "Bash", 21))
        .unwrap()
        .unwrap();
    assert!(matches!(
        surviving.kind,
        CanonicalEventKind::HumanAttentionRequested {
            related_tool: Some(_),
            ..
        }
    ));

    let late_id_event = mapper
        .map_envelope(
            &mut registry,
            &envelope(
                ClaudeEvent::Elicitation {
                    tool_use_id: "tool-a".to_owned(),
                    server_name: "server".to_owned(),
                    elicitation_request: "answer".to_owned(),
                },
                22,
            ),
        )
        .unwrap()
        .unwrap();
    assert_eq!(late_id_event.target, top_target);
    assert!(matches!(
        late_id_event.kind,
        CanonicalEventKind::HumanAttentionRequested {
            related_tool: None,
            ..
        }
    ));
}

#[test]
fn overlapping_human_tool_keeps_its_binding_but_preserves_the_first_wait() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    apply(
        &mut mapper,
        &mut registry,
        &pre(
            "AskUserQuestion",
            "question-1",
            Some("prompt-1"),
            None,
            "{}",
            10,
        ),
    );

    let second = apply(
        &mut mapper,
        &mut registry,
        &pre(
            "AskUserQuestion",
            "question-2",
            Some("prompt-2"),
            None,
            "{}",
            20,
        ),
    );
    assert_eq!(
        second.diagnostic,
        Some(Diagnostic::OverlappingHumanWait),
        "the second wait is refused, not the second open tool"
    );
    assert_eq!(mapper.binding_count(), 2);

    let second_terminal = apply(
        &mut mapper,
        &mut registry,
        &post("AskUserQuestion", "question-2", 30),
    );
    let Publication::Snapshot(projection) = second_terminal.publication else {
        panic!("expected second question terminal snapshot");
    };
    assert_eq!(
        projection.attention,
        crate::snapshot::AttentionState::NeedsYou {
            kind: NeedsKind::Question,
            turn_ended: crate::snapshot::Timestamp::from_epoch_millis(10),
        }
    );
    assert_eq!(mapper.binding_count(), 1);

    let first_terminal = apply(
        &mut mapper,
        &mut registry,
        &post("AskUserQuestion", "question-1", 40),
    );
    let Publication::Snapshot(projection) = first_terminal.publication else {
        panic!("expected first question terminal snapshot");
    };
    assert!(matches!(
        projection.attention,
        crate::snapshot::AttentionState::Idle { .. }
    ));
    assert_eq!(mapper.binding_count(), 0);
}

#[test]
fn successful_question_terminal_closes_wait_tool_and_binding() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    apply(
        &mut mapper,
        &mut registry,
        &pre(
            "AskUserQuestion",
            "question-1",
            Some("prompt-1"),
            None,
            r#"{"questions":[{"question":"Which?"}]}"#,
            10,
        ),
    );
    assert_eq!(mapper.binding_count(), 1);

    let terminal = apply(
        &mut mapper,
        &mut registry,
        &post("AskUserQuestion", "question-1", 20),
    );
    let Publication::Snapshot(projection) = terminal.publication else {
        panic!("expected successful question terminal snapshot");
    };
    assert!(matches!(
        projection.attention,
        crate::snapshot::AttentionState::Idle { .. }
    ));
    assert_eq!(mapper.binding_count(), 0);
}

#[test]
fn failed_question_terminal_does_not_emit_success_or_clear_wait() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    apply(
        &mut mapper,
        &mut registry,
        &pre(
            "AskUserQuestion",
            "tool-1",
            Some("prompt-1"),
            None,
            "{}",
            10,
        ),
    );
    let failure = envelope(
        ClaudeEvent::PostToolUseFailure {
            tool_name: "AskUserQuestion".to_owned(),
            tool_use_id: "tool-1".to_owned(),
            tool_input: "{}".to_owned(),
            error: "cancelled".to_owned(),
            error_type: None,
            agent_id: None,
            agent_type: None,
        },
        20,
    );
    let transition = apply(&mut mapper, &mut registry, &failure);
    let Publication::Snapshot(projection) = transition.publication else {
        panic!("expected failed terminal snapshot");
    };
    assert_eq!(
        projection.attention,
        crate::snapshot::AttentionState::NeedsYou {
            kind: NeedsKind::Question,
            turn_ended: crate::snapshot::Timestamp::from_epoch_millis(10),
        }
    );
    assert_eq!(mapper.binding_count(), 0);
}

#[test]
fn session_removal_cleans_all_private_bindings() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    apply(
        &mut mapper,
        &mut registry,
        &pre("Bash", "tool-1", Some("prompt-1"), None, "{}", 10),
    );
    let end = envelope(ClaudeEvent::SessionEnd { reason: None }, 20);
    let transition = apply(&mut mapper, &mut registry, &end);
    assert_eq!(transition.publication, Publication::Gone);
    assert_eq!(mapper.binding_count(), 0);
    assert!(registry.is_empty());

    let event = mapper
        .map_envelope(&mut registry, &notification(Some("prompt-1"), 30))
        .unwrap()
        .unwrap();
    assert!(matches!(
        event.kind,
        CanonicalEventKind::HumanAttentionRequested {
            related_tool: None,
            ..
        }
    ));
}

#[test]
fn rejected_open_tool_start_receives_no_binding() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    for index in 0..MAX_OPEN_TOOLS_PER_SESSION {
        let tool_id = format!("tool-{index}");
        let prompt_id = format!("prompt-{index}");
        apply(
            &mut mapper,
            &mut registry,
            &pre("Bash", &tool_id, Some(&prompt_id), None, "{}", index as u64),
        );
    }
    assert_eq!(mapper.binding_count(), MAX_OPEN_TOOLS_PER_SESSION);

    let rejected = apply(
        &mut mapper,
        &mut registry,
        &pre(
            "AskUserQuestion",
            "rejected-question",
            Some("rejected-prompt"),
            None,
            "{}",
            100,
        ),
    );
    assert_eq!(rejected.diagnostic, Some(Diagnostic::OpenToolLimitExceeded));
    assert_eq!(mapper.binding_count(), MAX_OPEN_TOOLS_PER_SESSION);

    let event = mapper
        .map_envelope(
            &mut registry,
            &permission(Some("rejected-prompt"), "AskUserQuestion", 110),
        )
        .unwrap()
        .unwrap();
    assert!(matches!(
        event.kind,
        CanonicalEventKind::HumanAttentionRequested {
            related_tool: None,
            ..
        }
    ));
}

#[test]
fn malformed_bounded_tool_input_uses_generic_action_without_raw_json() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    let event = mapper
        .map_envelope(
            &mut registry,
            &pre(
                "Bash",
                "tool-1",
                None,
                None,
                r#"{"command":"unterminated""#,
                10,
            ),
        )
        .unwrap()
        .unwrap();
    let CanonicalEventKind::ToolStarted { action, file, .. } = event.kind else {
        panic!("expected ToolStarted");
    };
    assert_eq!(action.as_deref(), Some("running: Bash"));
    assert_eq!(file, None);
}
