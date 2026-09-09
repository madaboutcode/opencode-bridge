use std::collections::HashMap;

use opencode_client::sse::Event;
use opencode_client::{Message, MessagePart, MessageTime, SessionInfo, SessionTime};
use serde_json::json;

use crate::session_state::events::{
    CanonicalEventKind, ContentObservation, ObservedField, ObservedTurn, ToolBehavior, ToolOutcome,
};
use crate::session_state::{
    Descriptor, PublicationOutput, PublicationShell, PublicationSink, SessionRegistry, SinkClosed,
};
use crate::snapshot::{HarnessKind, NeedsKind, ProjectId, SessionId, Timestamp};
use std::path::PathBuf;
use std::time::Instant;

use super::{
    HandoffError, MessageFetch, OpenCodeIngressMapper, RestFailure, RestObservation,
    MAX_TOOL_NAME_FRAGMENTS_GLOBAL, MAX_TOOL_NAME_FRAGMENTS_PER_SESSION,
};
use crate::session_state::events::SessionKey;

fn key(id: u64) -> SessionKey {
    SessionKey::new(id)
}

fn time(millis: i64) -> Timestamp {
    Timestamp::from_epoch_millis(millis)
}

fn raw_event(session: &str, seq: Option<i64>, kind: &str, data: serde_json::Value) -> Event {
    Event {
        kind: kind.to_string(),
        session_id: Some(session.to_string()),
        seq,
        data,
    }
}

fn input_started(session: &str, seq: i64, id: &str, name: &str) -> Event {
    raw_event(
        session,
        Some(seq),
        "session.tool.input.started",
        json!({
            "data": {"sessionID": session, "id": id, "name": name}
        }),
    )
}

fn called(session: &str, seq: i64, id: &str, input: serde_json::Value) -> Event {
    raw_event(
        session,
        Some(seq),
        "session.tool.called",
        json!({
            "data": {"sessionID": session, "id": id, "input": input}
        }),
    )
}

fn tool_signal(session: &str, seq: i64, kind: &str, id: &str) -> Event {
    raw_event(
        session,
        Some(seq),
        kind,
        json!({"data": {"sessionID": session, "id": id}}),
    )
}

fn info(id: &str, outcome: Option<&str>, idle: Option<i64>, updated: i64) -> SessionInfo {
    SessionInfo {
        id: id.to_string(),
        outcome: outcome.map(str::to_string),
        time: SessionTime {
            created: 100,
            updated,
            idle,
        },
        cost: 0.0,
        tokens: json!({}),
        title: Some("title".to_string()),
        location: None,
        project_id: None,
        subpath: None,
        parent_id: None,
    }
}

fn messages(text: &str) -> Vec<Message> {
    vec![
        Message {
            kind: "user".to_string(),
            time: MessageTime { created: 1 },
            content: vec![MessagePart {
                kind: "text".to_string(),
                text: Some("choose".to_string()),
            }],
            error: None,
        },
        Message {
            kind: "assistant".to_string(),
            time: MessageTime { created: 2 },
            content: vec![MessagePart {
                kind: "text".to_string(),
                text: Some(text.to_string()),
            }],
            error: None,
        },
    ]
}

fn bind(mapper: &mut OpenCodeIngressMapper, native_id: &str, id: u64) {
    assert!(mapper.bind_session(native_id, key(id)));
}

#[derive(Debug, Default)]
struct GenericSink;

impl PublicationSink for GenericSink {
    fn enqueue(&mut self, _output: PublicationOutput) -> Result<(), SinkClosed> {
        Ok(())
    }
}

#[derive(Debug, Default)]
struct EventSink {
    events: Vec<crate::adapter::SessionEvent>,
    fail_gone_once: bool,
}

impl EventSink {
    fn enqueue(&mut self, event: crate::adapter::SessionEvent) -> Result<(), SinkClosed> {
        if matches!(event, crate::adapter::SessionEvent::Gone(_)) && self.fail_gone_once {
            self.fail_gone_once = false;
            return Err(SinkClosed);
        }
        self.events.push(event);
        Ok(())
    }
}

#[test]
fn caller_supplied_routes_are_bidirectional_and_readmission_requires_a_fresh_key() {
    let mut mapper = OpenCodeIngressMapper::new();
    let key1 = key(1);
    bind(&mut mapper, "ses_a", 1);
    assert_eq!(mapper.key_for_native("ses_a"), Some(key1));
    assert!(
        !mapper.bind_session("ses_b", key1),
        "a key cannot alias a route"
    );
    assert!(mapper.bind_identity(
        key1,
        SessionId::new(HarnessKind("opencode"), "ses_a"),
        None,
        ProjectId::from_canonical(PathBuf::from("/project")),
    ));
    assert_eq!(
        mapper.identity_for_key(key1).unwrap().session_id.native_id,
        "ses_a"
    );
    let mut registry = SessionRegistry::new();
    registry
        .admit_with_key(key1, Descriptor::default(), time(0))
        .unwrap();
    let mut shell = PublicationShell::new(GenericSink);
    let mut event_sink = EventSink::default();
    mapper
        .publish_output(
            &mut registry,
            &mut shell,
            super::MapperOutput {
                events: vec![super::CanonicalEvent {
                    target: key1,
                    observed_at: time(1),
                    cause: super::EventCause::ExternalEvent,
                    kind: CanonicalEventKind::TurnStarted,
                }],
                ..super::MapperOutput::default()
            },
            Instant::now(),
            time(2),
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap();
    let crate::adapter::SessionEvent::Snapshot(snapshot) = event_sink.events[0].clone() else {
        panic!("expected OpenCode snapshot");
    };
    assert_eq!(snapshot.session_id.native_id, "ses_a");
    assert_eq!(snapshot.project_id.as_path(), PathBuf::from("/project"));

    let mut quarantined = quarantined_with_current_proof();
    assert!(quarantined.complete_re_admission("ses_a", key(2)));
    assert_eq!(quarantined.key_for_native("ses_a"), Some(key(2)));
    assert!(!quarantined.bind_session("ses_b", key(1)));
    assert!(!quarantined.complete_re_admission("ses_a", key(1)));
}

#[test]
fn re_admission_rejects_an_active_key_alias_without_changing_either_route() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    bind(&mut mapper, "ses_b", 2);
    let sweep = mapper.begin_sweep();
    let output = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(vec![]),
        messages: HashMap::new(),
        observed_at: time(1),
        limit: 1,
        cursor: Some("done".to_owned()),
    });
    assert_eq!(output.tombstones.len(), 2);

    let detail = mapper.begin_detail_refresh("ses_a").unwrap();
    let proof = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_owned(),
        token: detail.token,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(2),
    });
    assert_eq!(proof.re_admissions.len(), 1);

    assert!(!mapper.complete_re_admission("ses_a", key(2)));
    assert_eq!(mapper.key_for_native("ses_a"), Some(key(1)));
    assert_eq!(mapper.key_for_native("ses_b"), Some(key(2)));
}

#[test]
fn failed_partial_gone_retry_skips_successful_events_and_retains_identity() {
    let mut mapper = OpenCodeIngressMapper::new();
    let old = key(1);
    bind(&mut mapper, "ses_a", 1);
    let mut registry = SessionRegistry::new();
    registry
        .admit_with_key(old, Descriptor::default(), time(0))
        .unwrap();
    assert!(mapper.bind_identity(
        old,
        SessionId::new(HarnessKind("opencode"), "ses_a"),
        None,
        ProjectId::from_canonical(PathBuf::from("/project")),
    ));
    let output = super::MapperOutput {
        events: vec![super::CanonicalEvent {
            target: old,
            observed_at: time(1),
            cause: super::EventCause::ExternalEvent,
            kind: CanonicalEventKind::TurnStarted,
        }],
        tombstones: vec![super::AbsenceTombstone {
            native_id: "ses_a".to_owned(),
            key: old,
        }],
        ..super::MapperOutput::default()
    };
    let mut shell = PublicationShell::new(GenericSink);
    let mut event_sink = EventSink {
        events: Vec::new(),
        fail_gone_once: true,
    };
    let now = Instant::now();
    assert_eq!(
        mapper.publish_output(
            &mut registry,
            &mut shell,
            output.clone(),
            now,
            time(1),
            &mut |event| event_sink.enqueue(event),
        ),
        Err(HandoffError::Sink(SinkClosed))
    );
    assert_eq!(event_sink.events.len(), 1);
    assert!(matches!(
        event_sink.events[0],
        crate::adapter::SessionEvent::Snapshot(_)
    ));
    assert!(registry.contains(old));
    assert!(mapper.identity_for_key(old).is_some());

    let receipts = mapper
        .publish_output(
            &mut registry,
            &mut shell,
            output,
            now,
            time(2),
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap();
    assert!(receipts.is_empty(), "the successful event must not replay");
    assert_eq!(event_sink.events.len(), 2);
    assert!(matches!(
        event_sink.events[1],
        crate::adapter::SessionEvent::Gone(_)
    ));
    assert!(!registry.contains(old));
    assert_eq!(mapper.key_for_native("ses_a"), None);
    assert!(mapper.identity_for_key(old).is_none());
    assert!(!mapper.bind_session("ses_b", old));
    assert!(mapper.bind_session("ses_b", key(2)));
}

#[test]
fn opencode_heartbeat_uses_the_bound_core_identity() {
    let mut mapper = OpenCodeIngressMapper::new();
    let key = key(1);
    bind(&mut mapper, "ses_a", 1);
    let mut registry = SessionRegistry::new();
    registry
        .admit_with_key(key, Descriptor::default(), time(0))
        .unwrap();
    assert!(mapper.bind_identity(
        key,
        SessionId::new(HarnessKind("opencode"), "ses_a"),
        Some(SessionId::new(HarnessKind("opencode"), "parent")),
        ProjectId::from_canonical(PathBuf::from("/project")),
    ));
    let mut shell = PublicationShell::new(GenericSink);
    let mut event_sink = EventSink::default();
    let now = Instant::now();
    mapper
        .publish_output(
            &mut registry,
            &mut shell,
            super::MapperOutput {
                events: vec![super::CanonicalEvent {
                    target: key,
                    observed_at: time(1),
                    cause: super::EventCause::ExternalEvent,
                    kind: CanonicalEventKind::TurnStarted,
                }],
                ..super::MapperOutput::default()
            },
            now,
            time(1),
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap();
    mapper
        .heartbeat_tick(
            &registry,
            &mut shell,
            now + crate::session_state::HEARTBEAT_INTERVAL,
            time(2),
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap();
    let crate::adapter::SessionEvent::Snapshot(snapshot) =
        event_sink.events.last().unwrap().clone()
    else {
        panic!("expected heartbeat snapshot");
    };
    assert_eq!(snapshot.session_id.native_id, "ses_a");
    assert_eq!(snapshot.parent_id.unwrap().native_id, "parent");
    assert_eq!(snapshot.project_id.as_path(), PathBuf::from("/project"));
}

#[test]
fn successful_gone_retires_opencode_key_and_fresh_binding_succeeds() {
    let mut mapper = OpenCodeIngressMapper::new();
    let old = key(1);
    bind(&mut mapper, "ses_a", 1);
    let mut registry = SessionRegistry::new();
    registry
        .admit_with_key(old, Descriptor::default(), time(0))
        .unwrap();
    assert!(mapper.bind_identity(
        old,
        SessionId::new(HarnessKind("opencode"), "ses_a"),
        None,
        ProjectId::from_canonical(PathBuf::from("/project")),
    ));
    let mut shell = PublicationShell::new(GenericSink);
    let mut event_sink = EventSink::default();
    mapper
        .publish_output(
            &mut registry,
            &mut shell,
            super::MapperOutput {
                tombstones: vec![super::AbsenceTombstone {
                    native_id: "ses_a".to_owned(),
                    key: old,
                }],
                ..super::MapperOutput::default()
            },
            Instant::now(),
            time(1),
            &mut |event| event_sink.enqueue(event),
        )
        .unwrap();
    assert!(matches!(
        event_sink.events.as_slice(),
        [crate::adapter::SessionEvent::Gone(_)]
    ));
    assert!(!mapper.bind_session("ses_b", old));
    assert!(mapper.bind_session("ses_b", key(2)));
}

fn quarantined_with_current_proof() -> OpenCodeIngressMapper {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let sweep = mapper.begin_sweep();
    let tombstone = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(vec![]),
        messages: HashMap::new(),
        observed_at: time(1),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert_eq!(tombstone.tombstones.len(), 1);

    let detail = mapper.begin_detail_refresh("ses_a").expect("proof detail");
    let proof = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: detail.token,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(2),
    });
    assert_eq!(proof.re_admissions.len(), 1);
    mapper
}

#[test]
fn input_started_and_called_join_on_native_session_and_render_action() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);

    assert!(mapper
        .map_sse_fragment(&input_started("ses_a", 1, "call_a", "shell"), time(1))
        .events
        .is_empty());
    assert!(mapper
        .map_sse_fragment(&input_started("ses_a", 2, "call_a", "shell"), time(2))
        .events
        .is_empty());
    let output = mapper.map_sse_fragment(
        &called("ses_a", 3, "call_a", json!({"command": "cargo\ntest"})),
        time(3),
    );

    assert_eq!(output.events.len(), 1);
    assert!(matches!(
        output.events[0].kind,
        CanonicalEventKind::ToolStarted {
            id: ref actual,
            behavior: ToolBehavior::Ordinary,
            action: Some(ref action),
            ..
        } if actual == &crate::session_state::events::ToolId::new("call_a")
            && action == "cargo · test"
    ));
}

#[test]
fn unmatched_called_does_not_emit_or_retain_reverse_fragment() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);

    let output = mapper.map_sse_fragment(
        &called("ses_a", 1, "unknown", json!({"command": "echo hi"})),
        time(1),
    );
    assert!(output.events.is_empty());

    let output = mapper.map_sse_fragment(
        &called("ses_a", 2, "unknown", json!({"command": "echo again"})),
        time(2),
    );
    assert!(output.events.is_empty());
}

#[test]
fn same_call_id_does_not_join_across_sessions() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    bind(&mut mapper, "ses_b", 2);
    mapper.map_sse_fragment(&input_started("ses_a", 1, "call", "shell"), time(1));

    let output = mapper.map_sse_fragment(
        &called("ses_b", 1, "call", json!({"command": "echo wrong"})),
        time(2),
    );
    assert!(output.events.is_empty());
}

#[test]
fn missing_duplicate_and_decreasing_seq_reject_before_fragment_mutation() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    mapper.map_sse_fragment(&input_started("ses_a", 1, "call", "shell"), time(1));

    let duplicate = input_started("ses_a", 1, "call", "edit");
    assert!(mapper
        .map_sse_fragment(&duplicate, time(2))
        .events
        .is_empty());
    let decreasing = input_started("ses_a", 0, "other", "edit");
    assert!(mapper
        .map_sse_fragment(&decreasing, time(3))
        .events
        .is_empty());

    let output = mapper.map_sse_fragment(
        &called("ses_a", 2, "call", json!({"command": "echo preserved"})),
        time(4),
    );
    assert!(matches!(
        output.events[0].kind,
        CanonicalEventKind::ToolStarted { .. }
    ));

    let missing = raw_event(
        "ses_a",
        None,
        "session.tool.input.started",
        json!({"data": {"sessionID": "ses_a", "id": "bad", "name": "shell"}}),
    );
    assert!(mapper.map_sse_fragment(&missing, time(5)).events.is_empty());
}

#[test]
fn forward_gap_accepts_current_frame_and_schedules_one_refresh() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    mapper.map_sse_fragment(&input_started("ses_a", 10, "call", "shell"), time(1));
    let output = mapper.map_sse_fragment(
        &raw_event(
            "ses_a",
            Some(12),
            "session.unknown",
            json!({"data": {"sessionID": "ses_a"}}),
        ),
        time(2),
    );
    assert!(output.events.is_empty());
    assert_eq!(output.detail_refreshes.len(), 1);
}

#[test]
fn every_valid_frame_advances_source_watermark_even_when_unsupported() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    mapper.map_sse_fragment(
        &raw_event(
            "ses_a",
            Some(4),
            "session.unsupported",
            json!({"data": {"sessionID": "ses_a"}}),
        ),
        time(1),
    );
    let old = input_started("ses_a", 3, "call", "shell");
    assert!(mapper.map_sse_fragment(&old, time(2)).events.is_empty());
    let current = input_started("ses_a", 5, "call", "shell");
    assert!(mapper.map_sse_fragment(&current, time(3)).events.is_empty());
    let output = mapper.map_sse_fragment(
        &called("ses_a", 6, "call", json!({"command": "echo ok"})),
        time(4),
    );
    assert_eq!(output.events.len(), 1);
}

#[test]
fn newer_sse_invalidates_older_detail_response() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let detail = mapper.begin_detail_refresh("ses_a").expect("detail token");
    mapper.map_sse_fragment(&input_started("ses_a", 1, "call", "shell"), time(1));

    let output = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: detail.token,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(2),
    });
    assert!(output.events.is_empty());
}

#[test]
fn newer_detail_invalidates_prior_detail() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let first = mapper.begin_detail_refresh("ses_a").expect("first");
    let second = mapper.begin_detail_refresh("ses_a").expect("second");

    let old = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: first.token,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(1),
    });
    assert!(old.events.is_empty());
    let current = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: second.token,
        info: Ok(info("ses_a", Some("success"), Some(20), 10)),
        messages: MessageFetch::Succeeded(messages("done")),
        observed_at: time(2),
    });
    assert_eq!(current.events.len(), 1);
}

#[test]
fn newer_sweep_invalidates_older_sweep_response() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let first = mapper.begin_sweep();
    let second = mapper.begin_sweep();

    let old = mapper.map_rest_observation(RestObservation::Sweep {
        token: first,
        sessions: Ok(vec![]),
        messages: HashMap::new(),
        observed_at: time(1),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert!(old.tombstones.is_empty());
    let current = mapper.map_rest_observation(RestObservation::Sweep {
        token: second,
        sessions: Ok(vec![]),
        messages: HashMap::new(),
        observed_at: time(2),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert_eq!(current.tombstones.len(), 1);
}

#[test]
fn newer_detail_response_blocks_absence_from_an_older_sweep() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let sweep = mapper.begin_sweep();
    let detail = mapper.begin_detail_refresh("ses_a").expect("detail");
    let detail_output = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: detail.token,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(1),
    });
    assert_eq!(detail_output.events.len(), 1);
    let sweep_output = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(vec![]),
        messages: HashMap::new(),
        observed_at: time(2),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert!(sweep_output.tombstones.is_empty());
}

#[test]
fn newer_sse_invalidates_sweep_absence() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let sweep = mapper.begin_sweep();

    let input = mapper.map_sse_fragment(
        &raw_event(
            "ses_a",
            Some(1),
            "session.unsupported",
            json!({"data": {"sessionID": "ses_a"}}),
        ),
        time(1),
    );
    assert!(input.events.is_empty());

    let output = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(vec![]),
        messages: HashMap::new(),
        observed_at: time(2),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert!(output.tombstones.is_empty());
}

#[test]
fn sweep_absence_is_fenced_per_session() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    bind(&mut mapper, "ses_b", 2);
    let sweep = mapper.begin_sweep();

    mapper.map_sse_fragment(
        &raw_event(
            "ses_a",
            Some(1),
            "session.unsupported",
            json!({"data": {"sessionID": "ses_a"}}),
        ),
        time(1),
    );

    let output = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(vec![]),
        messages: HashMap::new(),
        observed_at: time(2),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert_eq!(output.tombstones.len(), 1);
    assert_eq!(output.tombstones[0].native_id, "ses_b");

    let a_detail = mapper
        .begin_detail_refresh("ses_a")
        .expect("A remains active");
    let a_output = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: a_detail.token,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(3),
    });
    assert_eq!(a_output.events.len(), 1);
}

#[test]
fn newer_sweep_rejects_older_detail_without_regressing_watermarks() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let old_detail = mapper.begin_detail_refresh("ses_a").expect("old detail");
    let old_operation = old_detail.token.operation_seq;
    let sweep = mapper.begin_sweep();

    let stale = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: old_detail.token,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(1),
    });
    assert!(stale.events.is_empty());

    let session = mapper.fence.sessions.get("ses_a").expect("session fence");
    assert_eq!(session.last_detail_commit, 0);
    assert_eq!(session.response_watermark, 0);
    assert!(session.operation_watermark > old_operation);

    let current = mapper
        .begin_detail_refresh("ses_a")
        .expect("current detail");
    assert!(current.token.operation_seq > sweep.operation_seq());
    let accepted = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: current.token,
        info: Ok(info("ses_a", Some("success"), Some(20), 10)),
        messages: MessageFetch::Succeeded(messages("current")),
        observed_at: time(2),
    });
    assert_eq!(accepted.events.len(), 1);
}

#[test]
fn route_admitted_after_sweep_start_is_not_tombstoned() {
    let mut mapper = OpenCodeIngressMapper::new();
    let sweep = mapper.begin_sweep();
    bind(&mut mapper, "ses_late", 1);

    let output = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(vec![]),
        messages: HashMap::new(),
        observed_at: time(1),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert!(output.tombstones.is_empty());

    let detail = mapper.begin_detail_refresh("ses_late").expect("detail");
    let accepted = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_late".to_string(),
        token: detail.token,
        info: Ok(info("ses_late", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(2),
    });
    assert_eq!(accepted.events.len(), 1);
}

#[test]
fn failed_and_malformed_detail_emit_nothing_and_can_not_clear_text() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let failed = mapper.begin_detail_refresh("ses_a").expect("detail");
    let before_failure_sessions = format!("{:?}", mapper.fence.sessions);
    let output = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: failed.token,
        info: Err(RestFailure::Transport),
        messages: MessageFetch::Succeeded(messages("must not appear")),
        observed_at: time(1),
    });
    assert!(output.events.is_empty());
    assert_eq!(
        format!("{:?}", mapper.fence.sessions),
        before_failure_sessions
    );
    assert!(mapper.fence.pending_sweep.is_none());

    let before_malformed = format!("{mapper:?}");
    let malformed = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: failed.token,
        info: Ok(info("other", None, None, 10)),
        messages: MessageFetch::Succeeded(vec![]),
        observed_at: time(2),
    });
    assert!(malformed.events.is_empty());
    assert_eq!(format!("{mapper:?}"), before_malformed);

    let accepted = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: failed.token,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(3),
    });
    assert_eq!(accepted.events.len(), 1);
}

#[test]
fn failed_and_malformed_sweep_preserve_fence_state() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let sweep = mapper.begin_sweep();

    let before_failure_sessions = format!("{:?}", mapper.fence.sessions);
    let failed = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Err(RestFailure::Transport),
        messages: HashMap::new(),
        observed_at: time(1),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert!(failed.events.is_empty());
    assert!(failed.tombstones.is_empty());
    assert_eq!(
        format!("{:?}", mapper.fence.sessions),
        before_failure_sessions
    );
    assert!(mapper.fence.pending_sweep.is_none());

    let before_malformed = format!("{mapper:?}");
    let malformed = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(vec![info("", None, None, 10)]),
        messages: HashMap::new(),
        observed_at: time(2),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert!(malformed.events.is_empty());
    assert!(malformed.tombstones.is_empty());
    assert_eq!(format!("{mapper:?}"), before_malformed);

    let accepted = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(vec![info("ses_a", None, None, 10)]),
        messages: HashMap::new(),
        observed_at: time(3),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert_eq!(accepted.events.len(), 1);
}

#[test]
fn message_fetch_failure_maps_keep_for_existing_text() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let detail = mapper.begin_detail_refresh("ses_a").expect("detail");
    let output = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: detail.token,
        info: Ok(info("ses_a", Some("success"), Some(20), 10)),
        messages: MessageFetch::Failed(RestFailure::Transport),
        observed_at: time(1),
    });
    assert!(matches!(
        output.events[0].kind,
        CanonicalEventKind::SessionObserved {
            content: ContentObservation {
                final_assistant_text: ObservedField::Keep,
                last_user_prompt: ObservedField::Keep,
            },
            ..
        }
    ));
}

#[test]
fn question_success_finishes_only_the_matching_started_tool() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    mapper.map_sse_fragment(&input_started("ses_a", 1, "question", "question"), time(1));
    mapper.map_sse_fragment(
        &called(
            "ses_a",
            2,
            "question",
            json!({"questions": [{"question": "Pick one"}]}),
        ),
        time(2),
    );
    let output = mapper.map_sse_fragment(
        &tool_signal("ses_a", 3, "session.tool.success", "question"),
        time(3),
    );
    assert!(matches!(
        output.events[0].kind,
        CanonicalEventKind::ToolFinished {
            outcome: ToolOutcome::Succeeded,
            ..
        }
    ));

    let unrelated = mapper.map_sse_fragment(
        &tool_signal("ses_a", 4, "session.tool.success", "other"),
        time(4),
    );
    assert!(unrelated.events.is_empty());
}

#[test]
fn repeated_question_success_is_idempotent() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    mapper.map_sse_fragment(&input_started("ses_a", 1, "question", "question"), time(1));
    mapper.map_sse_fragment(
        &called(
            "ses_a",
            2,
            "question",
            json!({"questions": [{"question": "Pick one"}]}),
        ),
        time(2),
    );
    let first = mapper.map_sse_fragment(
        &tool_signal("ses_a", 3, "session.tool.success", "question"),
        time(3),
    );
    let repeated = mapper.map_sse_fragment(
        &tool_signal("ses_a", 4, "session.tool.success", "question"),
        time(4),
    );
    assert_eq!(first.events.len(), 1);
    assert!(repeated.events.is_empty());
}

#[test]
fn conflicting_duplicate_start_preserves_the_original_name() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    mapper.map_sse_fragment(&input_started("ses_a", 1, "call", "shell"), time(1));
    mapper.map_sse_fragment(&input_started("ses_a", 2, "call", "edit"), time(2));

    let output = mapper.map_sse_fragment(
        &called("ses_a", 3, "call", json!({"command": "echo preserved"})),
        time(3),
    );
    assert!(matches!(
        output.events[0].kind,
        CanonicalEventKind::ToolStarted {
            action: Some(ref action),
            ..
        } if action == "echo preserved"
    ));
}

#[test]
fn progress_isolated_by_session_and_started_call_id() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    bind(&mut mapper, "ses_b", 2);
    mapper.map_sse_fragment(&input_started("ses_a", 1, "call", "shell"), time(1));
    mapper.map_sse_fragment(
        &called("ses_a", 2, "call", json!({"command": "echo a"})),
        time(2),
    );

    let other_session = mapper.map_sse_fragment(
        &tool_signal("ses_b", 1, "session.tool.progress", "call"),
        time(3),
    );
    assert!(other_session.events.is_empty());

    let own_call = mapper.map_sse_fragment(
        &tool_signal("ses_a", 3, "session.tool.progress", "call"),
        time(4),
    );
    assert!(matches!(
        own_call.events[0].kind,
        CanonicalEventKind::ToolProgressed { .. }
    ));

    let unknown_call = mapper.map_sse_fragment(
        &tool_signal("ses_a", 4, "session.tool.progress", "unknown"),
        time(5),
    );
    assert!(unknown_call.events.is_empty());
}

#[test]
fn reconnect_replay_cannot_reopen_completed_tool_and_conflict_is_ignored() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    mapper.map_sse_fragment(&input_started("ses_a", 1, "call", "shell"), time(1));
    mapper.map_sse_fragment(
        &called("ses_a", 2, "call", json!({"command": "echo first"})),
        time(2),
    );
    mapper.map_sse_fragment(
        &tool_signal("ses_a", 3, "session.tool.success", "call"),
        time(3),
    );
    mapper.map_sse_fragment(&input_started("ses_a", 4, "call", "edit"), time(4));
    let replay = mapper.map_sse_fragment(
        &called("ses_a", 5, "call", json!({"path": "wrong.rs"})),
        time(5),
    );
    assert!(replay.events.is_empty());
}

#[test]
fn rest_never_fabricates_a_tool_terminal() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let detail = mapper.begin_detail_refresh("ses_a").expect("detail");
    let output = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: detail.token,
        info: Ok(info("ses_a", Some("success"), Some(20), 10)),
        messages: MessageFetch::Succeeded(messages("done")),
        observed_at: time(1),
    });
    assert!(output
        .events
        .iter()
        .all(|event| matches!(event.kind, CanonicalEventKind::SessionObserved { .. })));
}

#[test]
fn incomplete_sweep_below_limit_tombstones_a_missing_route() {
    // Below the requested page size (sessions.len() < limit) strictly
    // proves completeness, so a previously-known route absent from the
    // page is genuinely gone.
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let sweep = mapper.begin_sweep();
    let sessions: Vec<SessionInfo> = (0..499)
        .map(|i| info(&format!("extra_{i}"), None, None, 10))
        .collect();
    let output = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(sessions),
        messages: HashMap::new(),
        observed_at: time(1),
        limit: 500,
        cursor: None,
    });
    assert_eq!(output.tombstones.len(), 1);
    assert_eq!(output.tombstones[0].native_id, "ses_a");
}

#[test]
fn capped_limit_500_list_upserts_but_does_not_tombstone() {
    // sessions.len() == limit (the production page size) still cannot
    // prove completeness: listed sessions upsert, but a previously-known
    // route missing from the page must not be tombstoned.
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    bind(&mut mapper, "ses_missing", 2);
    let sweep = mapper.begin_sweep();
    let mut sessions: Vec<SessionInfo> = (0..499)
        .map(|i| info(&format!("extra_{i}"), None, None, 10))
        .collect();
    sessions.push(info("ses_a", None, None, 10));
    assert_eq!(sessions.len(), 500);
    let output = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(sessions),
        messages: HashMap::new(),
        observed_at: time(1),
        limit: 500,
        cursor: None,
    });
    assert_eq!(output.events.len(), 1);
    assert!(output.tombstones.is_empty());
}

#[test]
fn late_sse_after_tombstone_requires_current_detail_proof_before_readmission() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let sweep = mapper.begin_sweep();
    let tombstone = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(vec![]),
        messages: HashMap::new(),
        observed_at: time(1),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert_eq!(tombstone.tombstones.len(), 1);
    assert_eq!(tombstone.tombstones[0].native_id, "ses_a");

    let pre_late = mapper
        .begin_detail_refresh("ses_a")
        .expect("pre-late detail");

    let late = mapper.map_sse_fragment(&input_started("ses_a", 99, "late", "shell"), time(2));
    assert!(late.events.is_empty());
    assert_eq!(late.detail_refreshes.len(), 1);

    let stale = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: pre_late.token,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(3),
    });
    assert!(stale.re_admissions.is_empty());

    let current = mapper
        .begin_detail_refresh("ses_a")
        .expect("current detail");
    let proof = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: current.token,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(4),
    });
    assert_eq!(proof.re_admissions.len(), 1);

    assert!(!mapper.complete_re_admission("ses_a", key(1)));
    assert!(mapper.complete_re_admission("ses_a", key(2)));
    let admitted = mapper.map_sse_fragment(&input_started("ses_a", 1, "fresh", "shell"), time(5));
    assert!(admitted.events.is_empty());
    let joined = mapper.map_sse_fragment(
        &called("ses_a", 2, "fresh", json!({"command": "echo fresh"})),
        time(6),
    );
    assert_eq!(joined.events.len(), 1);
}

#[test]
fn old_quarantine_sweep_cannot_tombstone_a_re_admitted_route() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);

    let first_sweep = mapper.begin_sweep();
    let tombstone = mapper.map_rest_observation(RestObservation::Sweep {
        token: first_sweep,
        sessions: Ok(vec![]),
        messages: HashMap::new(),
        observed_at: time(1),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert_eq!(tombstone.tombstones.len(), 1);

    // This sweep begins while the route is quarantined, so its baseline does
    // not contain ses_a.  Re-admission after the request must not turn an
    // absent record into a new tombstone.
    let old_sweep = mapper.begin_sweep();
    let proof = mapper.begin_detail_refresh("ses_a").expect("proof detail");
    let proof_output = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: proof.token,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(2),
    });
    assert_eq!(proof_output.re_admissions.len(), 1);
    assert!(!mapper.complete_re_admission("ses_a", key(2)));

    let failed = mapper.map_rest_observation(RestObservation::Sweep {
        token: old_sweep,
        sessions: Err(RestFailure::Transport),
        messages: HashMap::new(),
        observed_at: time(3),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert!(failed.events.is_empty());
    assert!(mapper.complete_re_admission("ses_a", key(2)));

    let output = mapper.map_rest_observation(RestObservation::Sweep {
        token: old_sweep,
        sessions: Ok(vec![info("ses_a", Some("success"), Some(20), 10)]),
        messages: HashMap::new(),
        observed_at: time(3),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert!(output.events.is_empty());
    assert!(output.re_admissions.is_empty());
    assert!(output.tombstones.is_empty());
}

#[test]
fn complete_absence_invalidates_old_proof_but_new_proof_re_admits() {
    let mut mapper = quarantined_with_current_proof();
    let sweep = mapper.begin_sweep();
    assert!(!mapper.complete_re_admission("ses_a", key(2)));
    let absence = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(vec![]),
        messages: HashMap::new(),
        observed_at: time(3),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert!(absence.events.is_empty());
    assert!(absence.tombstones.is_empty());
    assert!(!mapper.complete_re_admission("ses_a", key(2)));

    let late = mapper.map_sse_fragment(&input_started("ses_a", 1, "late", "shell"), time(4));
    assert!(late.events.is_empty());

    let current = mapper
        .begin_detail_refresh("ses_a")
        .expect("new proof detail");
    let proof = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: current.token,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(5),
    });
    assert_eq!(proof.re_admissions.len(), 1);
    assert!(mapper.complete_re_admission("ses_a", key(2)));

    let active = mapper.begin_detail_refresh("ses_a").expect("active detail");
    let observed = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: active.token,
        info: Ok(info("ses_a", Some("success"), Some(20), 10)),
        messages: MessageFetch::Succeeded(messages("fresh")),
        observed_at: time(6),
    });
    assert_eq!(observed.events.len(), 1);
}

#[test]
fn newer_detail_request_blocks_old_proof_until_successful_retry() {
    let mut mapper = quarantined_with_current_proof();
    let newer = mapper.begin_detail_refresh("ses_a").expect("new detail");
    assert!(!mapper.complete_re_admission("ses_a", key(2)));

    let failed = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: newer.token,
        info: Err(RestFailure::Transport),
        messages: MessageFetch::NotRequested,
        observed_at: time(3),
    });
    assert!(failed.events.is_empty());
    assert!(!mapper.complete_re_admission("ses_a", key(2)));

    let proof = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: newer.token,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(4),
    });
    assert_eq!(proof.re_admissions.len(), 1);
    assert!(mapper.complete_re_admission("ses_a", key(2)));
}

#[test]
fn late_sse_invalidates_old_proof_until_its_fenced_refresh_succeeds() {
    let mut mapper = quarantined_with_current_proof();
    let late = mapper.map_sse_fragment(&input_started("ses_a", 1, "late", "shell"), time(3));
    assert!(late.events.is_empty());
    assert_eq!(late.detail_refreshes.len(), 1);
    assert!(!mapper.complete_re_admission("ses_a", key(2)));

    let refresh = late.detail_refreshes[0].token;
    let proof = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: refresh,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(4),
    });
    assert_eq!(proof.re_admissions.len(), 1);
    assert!(mapper.complete_re_admission("ses_a", key(2)));
}

#[test]
fn failed_sweep_preserves_a_quarantine_proof() {
    let mut mapper = quarantined_with_current_proof();
    let sweep = mapper.begin_sweep();
    assert!(!mapper.complete_re_admission("ses_a", key(2)));
    let output = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Err(RestFailure::Transport),
        messages: HashMap::new(),
        observed_at: time(3),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert!(output.events.is_empty());
    assert!(mapper.complete_re_admission("ses_a", key(2)));
}

#[test]
fn malformed_sweep_preserves_a_quarantine_proof() {
    let mut mapper = quarantined_with_current_proof();
    let sweep = mapper.begin_sweep();
    assert!(!mapper.complete_re_admission("ses_a", key(2)));
    let output = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(vec![info("", None, None, 10)]),
        messages: HashMap::new(),
        observed_at: time(3),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert!(output.events.is_empty());
    assert!(mapper.complete_re_admission("ses_a", key(2)));
}

#[test]
fn capped_incomplete_sweep_preserves_a_quarantine_proof() {
    // The page hits its requested limit without ses_a in it, so
    // sessions.len() >= limit keeps this sweep capped/incomplete; the
    // pending re-admission proof must survive rather than being purged as
    // if a complete sweep had proven the route genuinely absent.
    let mut mapper = quarantined_with_current_proof();
    let sweep = mapper.begin_sweep();
    assert!(!mapper.complete_re_admission("ses_a", key(2)));
    let output = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(vec![info("other_ses", None, None, 10)]),
        messages: HashMap::new(),
        observed_at: time(3),
        limit: 1,
        cursor: None,
    });
    assert!(output.events.is_empty());
    assert!(output.tombstones.is_empty());
    assert!(mapper.complete_re_admission("ses_a", key(2)));
}

#[test]
fn superseded_sweep_preserves_a_quarantine_proof() {
    let mut mapper = quarantined_with_current_proof();
    let old = mapper.begin_sweep();
    let current = mapper.begin_sweep();
    let output = mapper.map_rest_observation(RestObservation::Sweep {
        token: old,
        sessions: Ok(vec![]),
        messages: HashMap::new(),
        observed_at: time(3),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert!(output.events.is_empty());
    assert!(!mapper.complete_re_admission("ses_a", key(2)));

    let failed = mapper.map_rest_observation(RestObservation::Sweep {
        token: current,
        sessions: Err(RestFailure::Transport),
        messages: HashMap::new(),
        observed_at: time(4),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert!(failed.events.is_empty());
    assert!(mapper.complete_re_admission("ses_a", key(2)));
}

#[test]
fn old_generation_detail_token_is_rejected_after_fresh_readmission() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let sweep = mapper.begin_sweep();
    let tombstone = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(vec![]),
        messages: HashMap::new(),
        observed_at: time(1),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert_eq!(tombstone.tombstones.len(), 1);

    let old_detail = mapper.begin_detail_refresh("ses_a").expect("old detail");
    let proof = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: old_detail.token,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(2),
    });
    assert_eq!(proof.re_admissions.len(), 1);
    assert!(mapper.complete_re_admission("ses_a", key(2)));

    let stale = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: old_detail.token,
        info: Ok(info("ses_a", Some("success"), Some(20), 10)),
        messages: MessageFetch::Succeeded(messages("stale")),
        observed_at: time(3),
    });
    assert!(stale.events.is_empty());

    let current = mapper.begin_detail_refresh("ses_a").expect("fresh detail");
    let accepted = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: current.token,
        info: Ok(info("ses_a", Some("success"), Some(20), 10)),
        messages: MessageFetch::Succeeded(messages("fresh")),
        observed_at: time(4),
    });
    assert_eq!(accepted.events.len(), 1);
}

#[test]
fn per_session_fragment_bound_drops_newest_without_evicting_existing() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    for sequence in 1..=(MAX_TOOL_NAME_FRAGMENTS_PER_SESSION as i64) {
        mapper.map_sse_fragment(
            &input_started("ses_a", sequence, &format!("call-{sequence}"), "shell"),
            time(sequence),
        );
    }
    mapper.map_sse_fragment(
        &input_started(
            "ses_a",
            (MAX_TOOL_NAME_FRAGMENTS_PER_SESSION + 1) as i64,
            "newest",
            "shell",
        ),
        time(300),
    );
    let retained = mapper.map_sse_fragment(
        &called("ses_a", 300 + 1, "call-1", json!({"command": "echo kept"})),
        time(301),
    );
    assert_eq!(retained.events.len(), 1);
    let excess = mapper.map_sse_fragment(
        &called("ses_a", 302, "newest", json!({"command": "echo no"})),
        time(302),
    );
    assert!(excess.events.is_empty());
}

#[test]
fn global_fragment_bound_drops_newest_across_sessions() {
    let mut mapper = OpenCodeIngressMapper::new();
    let session_count = MAX_TOOL_NAME_FRAGMENTS_GLOBAL / MAX_TOOL_NAME_FRAGMENTS_PER_SESSION;
    for session_index in 0..session_count {
        let native = format!("ses-{session_index}");
        bind(&mut mapper, &native, session_index as u64);
        for fragment in 0..MAX_TOOL_NAME_FRAGMENTS_PER_SESSION {
            let sequence = (fragment + 1) as i64;
            mapper.map_sse_fragment(
                &input_started(&native, sequence, &format!("call-{fragment}"), "shell"),
                time(sequence),
            );
        }
    }
    bind(&mut mapper, "ses-overflow", 9999);
    let accepted =
        mapper.map_sse_fragment(&input_started("ses-overflow", 1, "first", "shell"), time(1));
    assert!(accepted.events.is_empty());
    let called = mapper.map_sse_fragment(
        &called("ses-overflow", 2, "first", json!({"command": "echo no"})),
        time(2),
    );
    assert!(called.events.is_empty());
}

#[test]
fn observation_uses_typed_clear_set_and_closed_turn_facts() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let detail = mapper.begin_detail_refresh("ses_a").expect("detail");
    let output = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: detail.token,
        info: Ok(info("ses_a", Some("success"), Some(20), 10)),
        messages: MessageFetch::Succeeded(messages("Do you agree?")),
        observed_at: time(1),
    });
    assert!(matches!(
        output.events[0].kind,
        CanonicalEventKind::SessionObserved {
            descriptor: crate::session_state::events::DescriptorObservation {
                wire_title: ObservedField::Set(_)
            },
            turn: ObservedTurn::ClosedNow {
                outcome: Some(crate::session_state::events::TurnOutcome::Succeeded),
                attention: Some(NeedsKind::Question),
                ..
            },
            ..
        }
    ));
}
