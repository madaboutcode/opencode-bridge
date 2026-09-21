use super::*;

use crate::claude::hook::{
    ClaudeHookRecord, ProcessIdentity, ReceivedAt, SessionStartSource, ENVELOPE_PROTOCOL_VERSION,
};
use crate::session_state::events::{CanonicalEventKind, ToolBehavior};
use crate::session_state::machine::{Diagnostic, MAX_LIFETIME_MILLIS, MAX_OPEN_TOOLS_PER_SESSION};
use crate::session_state::{Publication, SessionRegistry};
use crate::session_state::{PublicationOutput, PublicationShell, PublicationSink, SinkClosed};
use crate::snapshot::{
    AttentionState, Category, HarnessKind, ProjectId, SessionId, SessionSnapshot,
};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

fn envelope(event: ClaudeEvent, received_at: u64) -> ClaudeIpcEnvelope {
    ClaudeIpcEnvelope {
        protocol_version: ENVELOPE_PROTOCOL_VERSION,
        record: ClaudeHookRecord {
            process_identity: ProcessIdentity::default(),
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
    // T19: this assertion is about the badge identity; the carried liveness
    // basis is `AttentionState`'s (its doc states the invariant) and is
    // pinned by the machine's own attention tests.
    let crate::snapshot::AttentionState::NeedsYou {
        kind, turn_ended, ..
    } = projection.attention
    else {
        panic!("expected a needs-you badge, got {:?}", projection.attention);
    };
    assert_eq!(kind, NeedsKind::Question);
    assert_eq!(
        turn_ended,
        crate::snapshot::Timestamp::from_epoch_millis(10)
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
    // T19: this assertion is about the badge identity; the carried liveness
    // basis is `AttentionState`'s (its doc states the invariant) and is
    // pinned by the machine's own attention tests.
    let crate::snapshot::AttentionState::NeedsYou {
        kind, turn_ended, ..
    } = projection.attention
    else {
        panic!("expected a needs-you badge, got {:?}", projection.attention);
    };
    assert_eq!(kind, NeedsKind::Question);
    assert_eq!(
        turn_ended,
        crate::snapshot::Timestamp::from_epoch_millis(10)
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

// -- T2 (tasks/2026-09-16-session-metadata): transcript-derived metadata --

/// Admits and binds a child route ahead of its `SubagentStart`, mirroring
/// `mod.rs::ensure_route`'s defensive pre-admission in the real adapter
/// (`map_envelope`'s `SubagentStart` arm expects the route to already be
/// bound, same as every other event kind).
fn bind_child(mapper: &mut ClaudeIngressMapper, registry: &mut SessionRegistry, agent_id: &str) {
    let key = registry.allocate_key();
    registry
        .admit_with_key(
            key,
            Descriptor::default(),
            Timestamp::from_epoch_millis(0),
            Some(MAX_LIFETIME_MILLIS),
        )
        .unwrap();
    assert!(mapper.bind_session("top", Some(agent_id.to_owned()), key));
    assert!(mapper.bind_identity(
        key,
        SessionId::new(HarnessKind("claude"), agent_id),
        Some(SessionId::new(HarnessKind("claude"), "top")),
        ProjectId::from_canonical(PathBuf::from("/work/project")),
    ));
}

fn snapshot_for(events: &Arc<Mutex<Vec<SessionEvent>>>, native_id: &str) -> SessionSnapshot {
    events
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find_map(|event| match event {
            SessionEvent::Snapshot(snapshot) if snapshot.session_id.native_id == native_id => {
                Some((**snapshot).clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no snapshot ever published for {native_id:?}"))
}

/// Acceptance criteria 1 and 3: a top-level session's tile shows its real
/// `ai-title`, and its usage is the `message.id`-keyed fold, not a naive
/// per-line sum -- exercised with `transcript_decode`'s own measured
/// duplication fixture (design rule 3).
#[test]
fn top_level_session_gets_title_model_and_correctly_folded_usage_from_its_transcript() {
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
    let events = Arc::new(Mutex::new(Vec::new()));
    let mut event_sink = HandoffSink {
        events: events.clone(),
        fail: false,
    };

    let dir = tempfile::tempdir().unwrap();
    let transcript = dir.path().join("top.jsonl");
    std::fs::write(
        &transcript,
        format!(
            "{{\"type\":\"ai-title\",\"aiTitle\":\"Fix the flaky retry test\"}}\n{}",
            crate::claude::transcript_decode::MULTI_BLOCK_MESSAGE_FIXTURE.join("\n") + "\n"
        ),
    )
    .unwrap();

    mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &envelope(
                ClaudeEvent::SessionStart {
                    source: Some(SessionStartSource::Startup),
                    transcript_path: Some(transcript.to_str().unwrap().to_owned()),
                },
                10,
            ),
            Instant::now(),
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap();

    let snapshot = snapshot_for(&events, "top");
    assert_eq!(
        snapshot.wire_title.as_deref(),
        Some("Fix the flaky retry test")
    );
    assert_eq!(snapshot.model.as_deref(), Some("claude-sonnet-5"));
    let usage = snapshot.usage.expect("usage established");
    // The fixture's three lines are one message.id stamped with the same
    // input:100/output:50 usage each -- a naive per-line sum would be
    // 300/150 (the measured 1.65x-2.67x inflation design rule 3 exists to
    // prevent).
    assert_eq!(usage.input_tokens, 100);
    assert_eq!(usage.output_tokens, 50);
}

/// Acceptance criterion 2: a subagent's tile shows its sidecar title
/// (falling back `description` -> `name` -> `agentType`) and its model,
/// while it is still running -- both established at `SubagentStart`, per
/// design rule 4, never waiting for `SubagentStop`.
#[test]
fn subagent_gets_sidecar_title_and_model_while_still_running() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    bind_top(&mut mapper, &mut registry);
    let mut shell = PublicationShell::new(GenericSink);
    let events = Arc::new(Mutex::new(Vec::new()));
    let mut event_sink = HandoffSink {
        events: events.clone(),
        fail: false,
    };

    let dir = tempfile::tempdir().unwrap();
    let parent_transcript = dir.path().join("top.jsonl");
    std::fs::write(&parent_transcript, "").unwrap();
    let subagents_dir = dir.path().join("top").join("subagents");
    std::fs::create_dir_all(&subagents_dir).unwrap();
    std::fs::write(
        subagents_dir.join("agent-worker.meta.json"),
        r#"{"agentType":"general-purpose","description":"Investigate the flaky retry test"}"#,
    )
    .unwrap();
    std::fs::write(
        subagents_dir.join("agent-worker.jsonl"),
        "{\"type\":\"assistant\",\"message\":{\"id\":\"m1\",\"model\":\"claude-haiku-5\",\"usage\":{\"input_tokens\":1,\"output_tokens\":1}}}\n",
    )
    .unwrap();

    bind_child(&mut mapper, &mut registry, "worker");
    mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &envelope(
                ClaudeEvent::SubagentStart {
                    agent_id: "worker".to_owned(),
                    agent_type: Some("general-purpose".to_owned()),
                    agent_prompt: None,
                    transcript_path: Some(parent_transcript.to_str().unwrap().to_owned()),
                },
                10,
            ),
            Instant::now(),
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap();

    let snapshot = snapshot_for(&events, "worker");
    assert_eq!(
        snapshot.wire_title.as_deref(),
        Some("Investigate the flaky retry test"),
        "sidecar description must win over the agent_type fallback"
    );
    assert_eq!(snapshot.model.as_deref(), Some("claude-haiku-5"));
    assert!(
        matches!(snapshot.attention, AttentionState::Running { .. }),
        "the subagent must still be Running when its metadata is established"
    );
}

/// Design rule 5, from the mapper side: a child's activity updates its
/// parent's rolled-up usage even though the parent's own events never
/// observe the child's transcript. Design rule 2: that rollup update is
/// liveness-neutral -- an unchanged re-observation of the same child usage
/// must not renew the *parent's* liveness lease, or a dead session's stale
/// bytes could hand it a fresh `MAX_LIFETIME` extension it never earned.
#[test]
fn parent_rollup_renews_liveness_on_real_change_but_not_on_an_unchanged_reread() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    bind_top(&mut mapper, &mut registry);
    let mut shell = PublicationShell::new(GenericSink);
    let events = Arc::new(Mutex::new(Vec::new()));
    let mut event_sink = HandoffSink {
        events: events.clone(),
        fail: false,
    };
    let now = Instant::now();

    // Open a turn on the parent so its liveness lease is meaningful (design
    // rule 2: "only meaningful while Running").
    mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &envelope(
                ClaudeEvent::UserPromptSubmit {
                    prompt: "go".to_owned(),
                },
                0,
            ),
            now,
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap();

    let dir = tempfile::tempdir().unwrap();
    let parent_transcript = dir.path().join("top.jsonl");
    std::fs::write(&parent_transcript, "").unwrap();
    let subagents_dir = dir.path().join("top").join("subagents");
    std::fs::create_dir_all(&subagents_dir).unwrap();
    let child_transcript = subagents_dir.join("agent-worker.jsonl");

    bind_child(&mut mapper, &mut registry, "worker");
    mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &envelope(
                ClaudeEvent::SubagentStart {
                    agent_id: "worker".to_owned(),
                    agent_type: None,
                    agent_prompt: None,
                    transcript_path: Some(parent_transcript.to_str().unwrap().to_owned()),
                },
                10,
            ),
            now,
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap();

    // Genuine new usage: the parent's rollup changes, so its lease renews.
    std::fs::write(
        &child_transcript,
        "{\"type\":\"assistant\",\"message\":{\"id\":\"m1\",\"model\":\"x\",\"usage\":{\"input_tokens\":10,\"output_tokens\":1}}}\n",
    )
    .unwrap();
    mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &pre("Bash", "call-1", None, Some("worker"), "{}", 20),
            now,
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap();

    let parent_after_growth = snapshot_for(&events, "top");
    assert_eq!(parent_after_growth.usage.unwrap().input_tokens, 10);
    let AttentionState::Running {
        liveness: liveness_after_growth,
        ..
    } = parent_after_growth.attention
    else {
        panic!("expected the parent Running after genuine child activity");
    };
    // Just inside the lease bound measured from the growth event's own
    // timestamp (20): only reachable if that event actually renewed
    // `last_activity_at` to 20 -- if the lease had incorrectly stayed at
    // the parent's earlier `UserPromptSubmit` (received_at 0), this same
    // query time would already be expired.
    let just_within_lease_of_growth = Timestamp::from_epoch_millis(20 + MAX_LIFETIME_MILLIS - 1);
    assert_eq!(
        liveness_after_growth.category(just_within_lease_of_growth),
        Category::Running,
        "genuine child usage growth must renew the parent's lease"
    );
    let far_future = Timestamp::from_epoch_millis(20 + MAX_LIFETIME_MILLIS * 3);

    // A genuine rewrite -- a fresh inode via write-then-rename-over, not
    // `std::fs::write` onto the existing file (which reuses the same inode
    // at the same length and would leave the tailer nothing new to read at
    // all, proving nothing about the fold). The replacement's content
    // folds to the exact same per-message.id total (design rule 3's
    // idempotency) via extra whitespace that changes the bytes without
    // changing what `transcript_decode` extracts, so the tailer genuinely
    // resyncs from zero and the fold genuinely recomputes -- the reducer's
    // own equality check is what must hold here, not an unexercised no-op.
    let replacement = subagents_dir.join("agent-worker.jsonl.new");
    std::fs::write(
        &replacement,
        "{\"type\": \"assistant\", \"message\":{\"id\":\"m1\",\"model\":\"x\",\"usage\":{\"input_tokens\":10,\"output_tokens\":1}}}\n",
    )
    .unwrap();
    std::fs::rename(&replacement, &child_transcript).unwrap();
    mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &pre(
                "Bash",
                "call-2",
                None,
                Some("worker"),
                "{}",
                far_future.epoch_millis() as u64,
            ),
            now,
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap();

    let parent_after_reread = snapshot_for(&events, "top");
    assert_eq!(
        parent_after_reread.usage.unwrap().input_tokens,
        10,
        "usage must still read correctly, unchanged"
    );
    let AttentionState::Running {
        liveness: liveness_after_reread,
        ..
    } = parent_after_reread.attention
    else {
        panic!("expected the parent still Running (badge) after the unchanged re-read");
    };
    assert_eq!(
        liveness_after_reread.category(far_future),
        Category::Stale,
        "an unchanged transcript re-read alone must not renew the parent's liveness lease"
    );
}

/// T18 (addendum inheritance condition 5): the Claude metadata *producer*'s
/// own pin, directly at the mapper — a shared-event or machine-level test
/// does not discharge this. A transcript companion is an
/// `ExternalObservation` whose source is a file re-read, and a re-read
/// receipt is transport timing, not proof of harness activity: the companion
/// therefore carries explicit no-activity evidence, so receipt time can never
/// become the session's activity time (`overview.md` R3, `client.md` R1.4).
/// The same companion must still deliver its metadata facts.
///
/// The parent's age is established by a real hook event (receipt 1_000), then
/// a later transcript re-read at receipt 600_000 changes its rolled-up usage.
/// The fact must land and the age must not move; pre-fix, the companion's
/// receipt time overwrote the parent's truthful freshness.
#[test]
fn transcript_metadata_companion_delivers_facts_without_substituting_receipt_time() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    bind_top(&mut mapper, &mut registry);
    let mut shell = PublicationShell::new(GenericSink);
    let events = Arc::new(Mutex::new(Vec::new()));
    let mut event_sink = HandoffSink {
        events: events.clone(),
        fail: false,
    };
    let now = Instant::now();

    // A real hook event is genuine activity evidence: receipt time *is* the
    // freshness basis here (overview.md R3's "local receipt time for a real
    // harness event"), and it stays so after the re-read below.
    mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &envelope(
                ClaudeEvent::UserPromptSubmit {
                    prompt: "go".to_owned(),
                },
                1_000,
            ),
            now,
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap();
    assert_eq!(
        snapshot_for(&events, "top").last_updated,
        Timestamp::from_epoch_millis(1_000),
        "a real hook event establishes freshness from its own receipt time"
    );

    let dir = tempfile::tempdir().unwrap();
    let parent_transcript = dir.path().join("top.jsonl");
    std::fs::write(&parent_transcript, "").unwrap();
    let subagents_dir = dir.path().join("top").join("subagents");
    std::fs::create_dir_all(&subagents_dir).unwrap();
    let child_transcript = subagents_dir.join("agent-worker.jsonl");

    bind_child(&mut mapper, &mut registry, "worker");
    mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &envelope(
                ClaudeEvent::SubagentStart {
                    agent_id: "worker".to_owned(),
                    agent_type: None,
                    agent_prompt: None,
                    transcript_path: Some(parent_transcript.to_str().unwrap().to_owned()),
                },
                1_100,
            ),
            now,
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap();
    // The SubagentStart companion established no new parent fact, so with no
    // source activity evidence it must publish nothing and date nothing.
    assert_eq!(
        snapshot_for(&events, "top").last_updated,
        Timestamp::from_epoch_millis(1_000),
        "a companion carrying no source activity must not advance the parent's freshness"
    );

    std::fs::write(
        &child_transcript,
        "{\"type\":\"assistant\",\"message\":{\"id\":\"m1\",\"model\":\"x\",\"usage\":{\"input_tokens\":10,\"output_tokens\":1}}}\n",
    )
    .unwrap();
    mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &pre("Bash", "call-1", None, Some("worker"), "{}", 600_000),
            now,
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap();

    let parent = snapshot_for(&events, "top");
    assert_eq!(
        parent.usage.map(|usage| usage.input_tokens),
        Some(10),
        "the transcript companion must still deliver its metadata facts"
    );
    assert_eq!(
        parent.last_updated,
        Timestamp::from_epoch_millis(1_000),
        "a transcript re-read receipt (600_000) must never replace the parent's \
         evidenced activity time with a receipt time"
    );
}

/// Invariant 2 (T05): a stale-epoch event delivered to the registry after a
/// later turn has already started is rejected, not applied and left to
/// self-correct on the next real event. Simulates the concurrent hook
/// connections `claude/listener.rs` admits (`evidence/T02-epoch-and-seam.md`
/// §2, no preserved firing order): turn 1's own `Notification` is *mapped*
/// while turn 1 is still current (stamped epoch 1), but its delivery to the
/// shared registry is delayed past turn 2's own `UserPromptSubmit` (epoch 2).
#[test]
fn stale_turn_epoch_rejected_after_later_turn_started() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    bind_top(&mut mapper, &mut registry);

    apply(
        &mut mapper,
        &mut registry,
        &envelope(
            ClaudeEvent::UserPromptSubmit {
                prompt: "go".to_owned(),
            },
            0,
        ),
    );

    // Mapped now, while turn 1 is current (epoch 1) -- but held aside rather
    // than applied, simulating a hook connection whose delivery to the
    // shared registry lags behind a faster-arriving later connection.
    let stale = mapper
        .map_envelope(&mut registry, &notification(None, 5))
        .unwrap()
        .unwrap();
    assert_eq!(stale.turn_epoch, 1);

    apply(
        &mut mapper,
        &mut registry,
        &envelope(
            ClaudeEvent::Stop {
                last_assistant_message: "done".to_owned(),
                agent_id: None,
                agent_type: None,
            },
            10,
        ),
    );
    apply(
        &mut mapper,
        &mut registry,
        &envelope(
            ClaudeEvent::UserPromptSubmit {
                prompt: "again".to_owned(),
            },
            20,
        ),
    );

    let transition = registry
        .apply(stale.clone(), Instant::now())
        .expect("registry still admits this session");
    assert_eq!(transition.diagnostic, Some(Diagnostic::StaleTurnEpoch));
    assert!(
        !transition.semantic_change,
        "a stale-epoch event must not change state"
    );
    assert!(
        !transition.activity_advanced,
        "a stale-epoch event must not advance activity"
    );
    assert_eq!(transition.publication, Publication::Silent);

    // Turn 2 shows no trace of the rejected turn-1 notification.
    let followup = apply(
        &mut mapper,
        &mut registry,
        &pre("Bash", "tool-2", None, None, "{}", 21),
    );
    let Publication::Snapshot(projection) = followup.publication else {
        panic!("expected a snapshot for turn 2's tool start");
    };
    assert!(
        !matches!(projection.attention, AttentionState::NeedsYou { .. }),
        "the rejected turn-1 notification must not surface as turn 2's attention -- got {:?}",
        projection.attention
    );
}
