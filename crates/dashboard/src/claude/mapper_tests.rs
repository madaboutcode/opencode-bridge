use super::*;

use crate::claude::hook::{ClaudeHookRecord, ReceivedAt, ENVELOPE_PROTOCOL_VERSION};
use crate::session_state::events::{CanonicalEventKind, ToolBehavior};
use crate::session_state::machine::{Diagnostic, MAX_LIFETIME_MILLIS, MAX_OPEN_TOOLS_PER_SESSION};
use crate::session_state::{Publication, SessionRegistry};
use crate::session_state::{PublicationOutput, PublicationShell, PublicationSink, SinkClosed};
use crate::snapshot::{HarnessKind, ProjectId, SessionId};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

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
    bind_for_envelope(mapper, registry, envelope);
    let transition = mapper
        .map_and_apply(registry, envelope, Instant::now())
        .expect("mapper admission")
        .expect("canonical event");
    if transition.publication == Publication::Gone {
        assert!(registry.finalize_gone(transition.target));
    }
    transition
}

fn bind_top(mapper: &mut ClaudeIngressMapper, registry: &mut SessionRegistry) {
    let key = registry.allocate_key();
    registry
        .admit_with_key(
            key,
            Descriptor::default(),
            Timestamp::from_epoch_millis(0),
            Some(MAX_LIFETIME_MILLIS),
        )
        .unwrap();
    assert!(mapper.bind_session("top", None, key));
    assert!(mapper.bind_identity(
        key,
        SessionId::new(HarnessKind("claude"), "top"),
        None,
        ProjectId::from_canonical(PathBuf::from("/work/project")),
    ));
}

fn bind_for_envelope(
    mapper: &mut ClaudeIngressMapper,
    registry: &mut SessionRegistry,
    envelope: &ClaudeIpcEnvelope,
) {
    let agent_id = match &envelope.record.event {
        ClaudeEvent::PreToolUse { agent_id, .. }
        | ClaudeEvent::PostToolUse { agent_id, .. }
        | ClaudeEvent::PostToolUseFailure { agent_id, .. }
        | ClaudeEvent::Stop { agent_id, .. } => agent_id.clone(),
        ClaudeEvent::SubagentStart { agent_id, .. }
        | ClaudeEvent::SubagentStop { agent_id, .. } => Some(agent_id.clone()),
        _ => None,
    };
    if mapper
        .key_for_native(&envelope.record.session_id, agent_id.as_deref())
        .is_none()
    {
        let key = registry.allocate_key();
        registry
            .admit_with_key(
                key,
                Descriptor::default(),
                Timestamp::from_epoch_millis(0),
                Some(MAX_LIFETIME_MILLIS),
            )
            .unwrap();
        assert!(mapper.bind_session(envelope.record.session_id.clone(), agent_id, key,));
    }
}

#[test]
fn question_tool_start_is_canonical_and_binding_is_created_only_after_apply() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    bind_top(&mut mapper, &mut registry);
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
    bind_top(&mut mapper, &mut registry);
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
    bind_top(&mut mapper, &mut registry);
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
    bind_top(&mut mapper, &mut registry);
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
    bind_top(&mut mapper, &mut registry);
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
    bind_top(&mut mapper, &mut registry);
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
    bind_top(&mut mapper, &mut registry);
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
    // Containment (`tasks/2026-09-14-invariant-rebuild/design.md`): a tool
    // starting with no preceding TurnStarted implicitly opens Running (D4),
    // and ToolFinished alone never closes it -- only an actual TurnEnded/
    // SessionEnded does. This test never sends the child's own SubagentStart
    // (-> TurnStarted) or SubagentStop (-> SessionEnded), so under the new
    // contract the child session legitimately stays Running after its tool
    // finishes -- matching production, where a real subagent's tool activity
    // stays open until SubagentStop, never an intervening TurnEnded.
    assert!(
        matches!(
            projection.attention,
            crate::snapshot::AttentionState::Running { .. }
        ),
        "expected Running (no TurnEnded/SessionEnded ever arrived), got {:?}",
        projection.attention
    );
    assert_eq!(mapper.binding_count(), 0, "terminal removes its binding");
}

#[test]
fn terminal_cleanup_uses_native_identity_not_canonical_target() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    bind_top(&mut mapper, &mut registry);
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
    bind_top(&mut mapper, &mut registry);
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
    // Containment (`tasks/2026-09-14-invariant-rebuild/design.md`): no
    // UserPromptSubmit/Stop ever arrives in this test, so under the new
    // contract the session stays Running (D4 implicitly opened it on the
    // first tool start; ToolFinished alone never closes it) rather than the
    // old accidental Idle. What this assertion actually needs to prove --
    // that clearing question-1's wait didn't leave a stale NeedsYou behind
    // -- still holds: NeedsYou would take precedence over Running in
    // attention() if any wait had survived, so Running here proves the wait
    // is gone.
    assert!(
        matches!(
            projection.attention,
            crate::snapshot::AttentionState::Running { .. }
        ),
        "expected Running (wait cleared, no TurnEnded ever arrived), got {:?}",
        projection.attention
    );
    assert_eq!(mapper.binding_count(), 0);
}

#[test]
fn successful_question_terminal_closes_wait_tool_and_binding() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    bind_top(&mut mapper, &mut registry);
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
    // Containment (`tasks/2026-09-14-invariant-rebuild/design.md`): no
    // UserPromptSubmit/Stop ever arrives in this test, so the session stays
    // Running (D4 implicitly opened it on the tool start; ToolFinished alone
    // never closes it) rather than the old accidental Idle. This still
    // proves the test's real claim -- the wait closed -- since NeedsYou
    // would take precedence over Running in attention() if it hadn't.
    assert!(
        matches!(
            projection.attention,
            crate::snapshot::AttentionState::Running { .. }
        ),
        "expected Running (wait cleared, no TurnEnded ever arrived), got {:?}",
        projection.attention
    );
    assert_eq!(mapper.binding_count(), 0);
}

#[test]
fn failed_question_terminal_does_not_emit_success_or_clear_wait() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    bind_top(&mut mapper, &mut registry);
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
    bind_top(&mut mapper, &mut registry);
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

    assert_eq!(
        mapper.map_envelope(&mut registry, &notification(Some("prompt-1"), 30)),
        Err(MapperError::UnboundRoute)
    );
}

#[test]
fn rejected_open_tool_start_receives_no_binding() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    bind_top(&mut mapper, &mut registry);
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
    bind_top(&mut mapper, &mut registry);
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

#[derive(Debug, Clone, Default)]
struct GenericSink;

impl PublicationSink for GenericSink {
    fn enqueue(&mut self, _output: PublicationOutput) -> Result<(), SinkClosed> {
        Ok(())
    }
}

#[derive(Debug, Clone)]
struct HandoffSink {
    events: Arc<Mutex<Vec<SessionEvent>>>,
    fail: bool,
}

impl HandoffSink {
    fn enqueue(&mut self, event: SessionEvent) -> Result<(), SinkClosed> {
        if self.fail {
            return Err(SinkClosed);
        }
        self.events.lock().unwrap().push(event);
        Ok(())
    }
}

#[test]
fn claude_binding_is_committed_only_from_a_successful_handoff_receipt() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    let key = registry.allocate_key();
    registry
        .admit_with_key(
            key,
            Descriptor::default(),
            Timestamp::from_epoch_millis(0),
            Some(MAX_LIFETIME_MILLIS),
        )
        .unwrap();
    assert!(mapper.bind_session("top", None, key));
    assert!(mapper.bind_identity(
        key,
        SessionId::new(HarnessKind("claude"), "top"),
        None,
        ProjectId::from_canonical(PathBuf::from("/work/project")),
    ));

    let mut shell = PublicationShell::new(GenericSink);
    let mut event_sink = HandoffSink {
        events: Arc::new(Mutex::new(Vec::new())),
        fail: true,
    };
    let start = pre("Bash", "tool-1", Some("prompt-1"), None, "{}", 10);
    assert!(matches!(
        mapper.map_and_publish(
            &mut registry,
            &mut shell,
            &start,
            Instant::now(),
            &mut |event| event_sink.enqueue(event),
        ),
        Err(super::HandoffError::Sink(SinkClosed))
    ));
    assert_eq!(mapper.binding_count(), 0);

    event_sink.fail = false;
    let receipt = mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &start,
            Instant::now(),
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap()
        .unwrap();
    assert!(receipt.tool_started.is_some());
    assert_eq!(mapper.binding_count(), 1);
}

#[test]
fn claude_identity_binding_resolves_child_snapshot_and_heartbeat_targets() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    let key = registry.allocate_key();
    registry
        .admit_with_key(
            key,
            Descriptor::default(),
            Timestamp::from_epoch_millis(0),
            Some(MAX_LIFETIME_MILLIS),
        )
        .unwrap();
    assert!(mapper.bind_session("top", Some("worker".to_owned()), key));
    assert!(mapper.bind_identity(
        key,
        SessionId::new(HarnessKind("claude"), "child-native"),
        Some(SessionId::new(HarnessKind("claude"), "parent-native")),
        ProjectId::from_canonical(PathBuf::from("/project")),
    ));
    assert_eq!(mapper.key_for_native("top", Some("worker")), Some(key));
    assert_eq!(
        mapper.identity_for_key(key).unwrap().session_id.native_id,
        "child-native"
    );

    let mut shell = PublicationShell::new(GenericSink);
    let events = Arc::new(Mutex::new(Vec::new()));
    let mut event_sink = HandoffSink {
        events: events.clone(),
        fail: false,
    };
    mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &pre("Bash", "child-tool", None, Some("worker"), "{}", 1),
            Instant::now(),
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap();
    let SessionEvent::Snapshot(snapshot) = events.lock().unwrap().first().cloned().unwrap() else {
        panic!("expected child snapshot");
    };
    assert_eq!(snapshot.session_id.native_id, "child-native");
    assert_eq!(snapshot.parent_id.unwrap().native_id, "parent-native");
    assert_eq!(snapshot.project_id.as_path(), PathBuf::from("/project"));

    mapper
        .heartbeat_tick(
            &registry,
            &mut shell,
            Instant::now() + crate::session_state::HEARTBEAT_INTERVAL,
            Timestamp::from_epoch_millis(3),
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap();
    let SessionEvent::Snapshot(heartbeat) = events.lock().unwrap().last().cloned().unwrap() else {
        panic!("expected heartbeat snapshot");
    };
    assert_eq!(heartbeat.session_id.native_id, "child-native");
    assert_eq!(heartbeat.parent_id.unwrap().native_id, "parent-native");
}

#[test]
fn map_and_publish_receipts_distinguish_overlapping_and_capacity_rejected_starts() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    bind_top(&mut mapper, &mut registry);
    let mut shell = PublicationShell::new(GenericSink);
    let mut event_sink = HandoffSink {
        events: Arc::new(Mutex::new(Vec::new())),
        fail: false,
    };
    let now = Instant::now();

    let first = mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &pre("AskUserQuestion", "question-1", Some("p1"), None, "{}", 1),
            now,
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap()
        .unwrap();
    assert!(first.tool_started.is_some());

    let overlapping = mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &pre("AskUserQuestion", "question-2", Some("p2"), None, "{}", 2),
            now,
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        overlapping.transition.diagnostic,
        Some(Diagnostic::OverlappingHumanWait)
    );
    assert!(overlapping.tool_started.is_some());

    for index in 0..MAX_OPEN_TOOLS_PER_SESSION - 2 {
        mapper
            .map_and_publish(
                &mut registry,
                &mut shell,
                &pre(
                    "Bash",
                    &format!("tool-{index}"),
                    Some(&format!("p-{index}")),
                    None,
                    "{}",
                    10 + index as u64,
                ),
                now,
                &mut |event| event_sink.enqueue(event),
            )
            .unwrap();
    }
    let rejected = mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &pre("Bash", "rejected", Some("rejected-prompt"), None, "{}", 100),
            now,
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        rejected.transition.diagnostic,
        Some(Diagnostic::OpenToolLimitExceeded)
    );
    assert!(rejected.tool_started.is_none());
    assert_eq!(mapper.binding_count(), MAX_OPEN_TOOLS_PER_SESSION);
}

#[test]
fn child_no_id_attention_and_gone_use_the_child_identity_lifecycle() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    let top = registry.allocate_key();
    registry
        .admit_with_key(
            top,
            Descriptor::default(),
            Timestamp::from_epoch_millis(0),
            Some(MAX_LIFETIME_MILLIS),
        )
        .unwrap();
    let child = registry.allocate_key();
    registry
        .admit_with_key(
            child,
            Descriptor::default(),
            Timestamp::from_epoch_millis(0),
            Some(MAX_LIFETIME_MILLIS),
        )
        .unwrap();
    assert!(mapper.bind_session("top", None, top));
    assert!(mapper.bind_session("top", Some("worker".to_owned()), child));
    assert!(mapper.bind_identity(
        child,
        SessionId::new(HarnessKind("claude"), "child"),
        Some(SessionId::new(HarnessKind("claude"), "parent")),
        ProjectId::from_canonical(PathBuf::from("/project")),
    ));

    let mut shell = PublicationShell::new(GenericSink);
    let mut event_sink = HandoffSink {
        events: Arc::new(Mutex::new(Vec::new())),
        fail: false,
    };
    let now = Instant::now();
    let started = mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &pre(
                "Bash",
                "child-tool",
                Some("child-prompt"),
                Some("worker"),
                "{}",
                1,
            ),
            now,
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap()
        .unwrap();
    assert_eq!(started.transition.target, child);
    let attention = mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &permission(Some("child-prompt"), "Bash", 2),
            now,
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap()
        .unwrap();
    assert_eq!(attention.transition.target, child);

    let gone = envelope(
        ClaudeEvent::SubagentStop {
            agent_id: "worker".to_owned(),
            agent_type: None,
            last_assistant_message: "done".to_owned(),
            stop_reason: None,
        },
        3,
    );
    event_sink.fail = true;
    assert!(matches!(
        mapper.map_and_publish(&mut registry, &mut shell, &gone, now, &mut |event| {
            event_sink.enqueue(event)
        },),
        Err(HandoffError::Sink(SinkClosed))
    ));
    assert!(registry.contains(child));
    assert!(mapper.identity_for_key(child).is_some());
    event_sink.fail = false;
    mapper
        .map_and_publish(&mut registry, &mut shell, &gone, now, &mut |event| {
            event_sink.enqueue(event)
        })
        .unwrap();
    assert!(!registry.contains(child));
    assert!(mapper.identity_for_key(child).is_none());
    assert!(matches!(
        event_sink.events.lock().unwrap().last(),
        Some(SessionEvent::Gone(_))
    ));
}

#[test]
fn successful_gone_retires_claude_key_and_requires_a_fresh_admission_key() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    let old = registry.allocate_key();
    registry
        .admit_with_key(
            old,
            Descriptor::default(),
            Timestamp::from_epoch_millis(0),
            Some(MAX_LIFETIME_MILLIS),
        )
        .unwrap();
    assert!(mapper.bind_session("top", None, old));
    assert!(mapper.bind_identity(
        old,
        SessionId::new(HarnessKind("claude"), "top"),
        None,
        ProjectId::from_canonical(PathBuf::from("/project")),
    ));
    let mut shell = PublicationShell::new(GenericSink);
    let mut event_sink = HandoffSink {
        events: Arc::new(Mutex::new(Vec::new())),
        fail: false,
    };
    mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &envelope(ClaudeEvent::SessionEnd { reason: None }, 1),
            Instant::now(),
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap();
    assert!(!registry.contains(old));
    assert_eq!(mapper.key_for_native("top", None), None);
    assert!(!mapper.bind_session("later", None, old));

    let fresh = registry.allocate_key();
    registry
        .admit_with_key(
            fresh,
            Descriptor::default(),
            Timestamp::from_epoch_millis(2),
            Some(MAX_LIFETIME_MILLIS),
        )
        .unwrap();
    assert!(mapper.bind_session("later", None, fresh));
}
