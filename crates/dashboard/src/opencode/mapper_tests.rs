use std::collections::HashMap;

use opencode_client::opencode::{Tokens, TokensCache};
use opencode_client::sse::Event;
use opencode_client::{Message, MessagePart, MessageTime, ModelRef, SessionInfo, SessionTime};
use serde_json::json;

use crate::session_state::events::{
    CanonicalEventKind, ObservedField, ObservedTurn, ToolBehavior, ToolOutcome,
};
use crate::session_state::{
    Descriptor, PublicationOutput, PublicationShell, PublicationSink, SessionRegistry, SinkClosed,
};
use crate::snapshot::{HarnessKind, NeedsKind, ProjectId, SessionId, Timestamp, Usage};
use std::path::PathBuf;
use std::time::Instant;

use super::{
    DetailSnapshot, HandoffError, LatestTurnEvidence, MapperOutput, MessageFetch,
    OpenCodeIngressMapper, PermissionGate, PermissionReconcileFetch, RestFailure, RestObservation,
    MAX_TOOL_NAME_FRAGMENTS_GLOBAL, MAX_TOOL_NAME_FRAGMENTS_PER_SESSION,
};
use crate::session_state::events::{AttentionDetail, SessionKey, ToolId};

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
        tokens: Tokens::default(),
        title: Some("title".to_string()),
        model: None,
        location: None,
        project_id: None,
        subpath: None,
        parent_id: None,
    }
}

/// A finished turn's message pair — every existing caller pairs this with a
/// nominally-"success" `info(...)`, so the assistant message carries a
/// terminal `finish` (T19 v3 Rule 1: that is the field the turn decision
/// reads; without it the fixture would read back as unattested assistant
/// work regardless of what `info` says).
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
            finish: None,
        },
        Message {
            kind: "assistant".to_string(),
            time: MessageTime { created: 2 },
            content: vec![MessagePart {
                kind: "text".to_string(),
                text: Some(text.to_string()),
            }],
            error: None,
            finish: Some("stop".to_string()),
        },
    ]
}

/// One message with neither `finish` nor `error` — the shape an outstanding
/// message has on the wire (a user request, or assistant work still open).
fn unmarked_message(kind: &str, at: i64) -> Message {
    Message {
        kind: kind.to_string(),
        time: MessageTime { created: at },
        content: vec![],
        error: None,
        finish: None,
    }
}

/// T10 regression: on the real server, `outcome` and `time.idle` never
/// populate at all (`evidence/T08-list-sessions-completed-shape.md`) — the
/// exact `info(..., None, None, ...)` shape below. The old turn decision read
/// those fields directly and always concluded "running" here, regardless of
/// the session's actual state. The message reading must decide instead, so a
/// finished turn is reported `ClosedNow` even though `outcome`/`idle` are
/// absent.
#[test]
fn detail_reports_closed_when_outcome_and_idle_are_absent_but_the_latest_message_is_terminal() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let detail = mapper.begin_detail_refresh("ses_a").expect("detail");
    let output = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: detail.token,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::Succeeded(messages("done")),
        observed_at: time(1),
    });
    assert!(matches!(
        output.events[0].kind,
        CanonicalEventKind::SessionObserved {
            turn: ObservedTurn::ClosedNow { .. },
            ..
        }
    ));
}

/// Mirror of the above in the other direction (T19 v3 Rule 1): the same
/// `outcome`/`idle`-absent `info`, with the one reading that attests an open
/// turn — a cheap probe whose newest message is an assistant message the wire
/// has not marked terminal. Must stay `OpenNow`.
#[test]
fn detail_reports_open_for_unfinished_assistant_evidence() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let detail = mapper.begin_detail_refresh("ses_a").expect("detail");
    let output = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: detail.token,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::Probed(LatestTurnEvidence::UnfinishedAssistant),
        observed_at: time(1),
    });
    assert!(matches!(
        output.events[0].kind,
        CanonicalEventKind::SessionObserved {
            turn: ObservedTurn::OpenNow { .. },
            ..
        }
    ));
}

/// T19 v3 Rule 1: an inconclusive probe establishes nothing and never asserts
/// openness — `NotRequested` (no message request was made at all) is the
/// established per-session unavailable outcome, however fresh the observation
/// is. This is the direction T10 had backwards: "not proven finished" used to
/// read as "still running".
#[test]
fn detail_reports_unavailable_when_no_message_request_was_made() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let detail = mapper.begin_detail_refresh("ses_a").expect("detail");
    let output = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: detail.token,
        info: Ok(info("ses_a", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(1),
    });
    assert!(matches!(
        output.events[0].kind,
        CanonicalEventKind::SessionObservationUnavailable { .. }
    ));
}

/// T19 v3 Rule 1, the whole source taxonomy in one place: only an unfinished
/// assistant reading attests an open turn; every other reading establishes
/// nothing and yields the per-session unavailable outcome. `observed_at` is
/// deliberately as fresh as the fixture gets, because age plays no part — an
/// unsupported assertion is not evidence even a millisecond after it was made.
#[test]
fn rest_turn_decision_taxonomy_never_assumes_openness() {
    use LatestTurnEvidence::*;

    #[derive(Debug, PartialEq)]
    enum Expected {
        Open,
        Closed,
        Unavailable,
    }

    let fresh = time(10);
    let cases = vec![
        (MessageFetch::Probed(UnfinishedAssistant), Expected::Open),
        (MessageFetch::Probed(FinishedAssistant), Expected::Closed),
        (
            MessageFetch::Probed(NonAssistantMessage),
            Expected::Unavailable,
        ),
        (MessageFetch::Probed(Absent), Expected::Unavailable),
        (MessageFetch::NotRequested, Expected::Unavailable),
        (
            MessageFetch::Failed(RestFailure::Transport),
            Expected::Unavailable,
        ),
        (MessageFetch::Succeeded(messages("done")), Expected::Closed),
        (
            MessageFetch::Succeeded(vec![unmarked_message("user", 1)]),
            Expected::Unavailable,
        ),
        (MessageFetch::Succeeded(vec![]), Expected::Unavailable),
    ];

    for (fetch, expected) in cases {
        let mut mapper = OpenCodeIngressMapper::new();
        bind(&mut mapper, "ses_a", 1);
        let detail = mapper.begin_detail_refresh("ses_a").expect("detail");
        let output = mapper.map_rest_observation(RestObservation::Detail {
            native_id: "ses_a".to_string(),
            token: detail.token,
            info: Ok(info("ses_a", None, None, 10)),
            messages: fetch.clone(),
            observed_at: fresh,
        });
        let actual = match &output.events[0].kind {
            CanonicalEventKind::SessionObserved {
                turn: ObservedTurn::OpenNow { observed_open_at },
                ..
            } => {
                assert_eq!(*observed_open_at, fresh);
                Expected::Open
            }
            CanonicalEventKind::SessionObserved {
                turn: ObservedTurn::ClosedNow { .. },
                ..
            } => Expected::Closed,
            CanonicalEventKind::SessionObservationUnavailable { .. } => Expected::Unavailable,
            other => panic!("unexpected observation kind for {fetch:?}: {other:?}"),
        };
        assert_eq!(actual, expected, "for {fetch:?}");
    }
}

fn bind(mapper: &mut OpenCodeIngressMapper, native_id: &str, id: u64) {
    assert!(mapper.bind_session(native_id, key(id)));
}

/// `permission.asked`'s real wire shape — verified live against a real
/// opencode2 server (`tasks/2026-09-09-opencode-permission-detection.design.md`'s
/// implementation notes): no `durable` envelope at all, gate id at
/// `/data/id`, tool correlation at `/data/source/id` (`source.type ==
/// "tool"`).
fn permission_asked(session: &str, gate_id: &str, tool_call_id: &str) -> Event {
    raw_event(
        session,
        None,
        "permission.asked",
        json!({
            "data": {
                "id": gate_id,
                "sessionID": session,
                "action": "shell",
                "resources": ["echo hi"],
                "save": ["echo *"],
                "source": {"type": "tool", "messageID": "msg_1", "id": tool_call_id},
            }
        }),
    )
}

/// `permission.replied`'s real wire shape — note the gate id field is named
/// `requestID` here, unlike `permission.asked`'s `id`.
fn permission_replied(session: &str, gate_id: &str, reply: &str) -> Event {
    raw_event(
        session,
        None,
        "permission.replied",
        json!({
            "data": {"sessionID": session, "requestID": gate_id, "reply": reply}
        }),
    )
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
        .admit_with_key(key1, Descriptor::default(), time(0), None)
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
                    turn_epoch: 0,
                }],
                ..super::MapperOutput::default()
            },
            Instant::now(),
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
        .admit_with_key(old, Descriptor::default(), time(0), None)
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
            turn_epoch: 0,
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
        .publish_output(&mut registry, &mut shell, output, now, &mut |event| {
            event_sink.enqueue(event)
        })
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
fn successful_gone_retires_opencode_key_and_fresh_binding_succeeds() {
    let mut mapper = OpenCodeIngressMapper::new();
    let old = key(1);
    bind(&mut mapper, "ses_a", 1);
    let mut registry = SessionRegistry::new();
    registry
        .admit_with_key(old, Descriptor::default(), time(0), None)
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

/// OC-P1 (liveness lease, T01, reassigned to M1 per `decisions.md` "OC-P1
/// reassigned to M1"): every rejected `accept_sse`-driving call (unadmitted
/// route, negative seq, duplicate seq, decreasing/regressed seq) leaves
/// `SessionFence::last_activity_at` completely unchanged; every accepted
/// call sets it to exactly its own receipt-time `now` (ported from
/// `tasks/2026-09-10-liveness-lease/spikes/spike_opencode_lease.py`,
/// property 1).
#[test]
fn oc_p1_rejected_frames_never_touch_last_activity_at_accepted_frames_set_it_exactly() {
    let mut mapper = OpenCodeIngressMapper::new();

    // Unadmitted route: no SessionFence exists at all to be touched.
    assert!(mapper
        .map_sse_fragment(&input_started("ses_unbound", 1, "call", "shell"), time(999))
        .events
        .is_empty());
    assert!(!mapper.fence.sessions.contains_key("ses_unbound"));

    bind(&mut mapper, "ses_a", 1);
    let sentinel = mapper.fence.sessions.get("ses_a").unwrap().last_activity_at;
    assert_eq!(
        sentinel,
        time(0),
        "an admitted-but-never-accepted session starts at the epoch-0 sentinel"
    );

    // Negative seq: dropped before accept_sse's own body runs.
    let negative = raw_event(
        "ses_a",
        Some(-1),
        "session.tool.input.started",
        json!({"data": {"sessionID": "ses_a", "id": "call", "name": "shell"}}),
    );
    assert!(mapper
        .map_sse_fragment(&negative, time(1))
        .events
        .is_empty());
    assert_eq!(
        mapper.fence.sessions.get("ses_a").unwrap().last_activity_at,
        sentinel
    );

    // First accepted frame: sets last_activity_at to exactly its own now.
    mapper.map_sse_fragment(&input_started("ses_a", 1, "call", "shell"), time(100));
    assert_eq!(
        mapper.fence.sessions.get("ses_a").unwrap().last_activity_at,
        time(100)
    );

    // Duplicate seq: rejected, last_activity_at unchanged from the prior accept.
    let duplicate = input_started("ses_a", 1, "other_call", "shell");
    assert!(mapper
        .map_sse_fragment(&duplicate, time(200))
        .events
        .is_empty());
    assert_eq!(
        mapper.fence.sessions.get("ses_a").unwrap().last_activity_at,
        time(100),
        "a duplicate seq must leave last_activity_at exactly at the prior accepted value"
    );

    // Decreasing/regressed seq: same.
    let decreasing = input_started("ses_a", 0, "other_call2", "shell");
    assert!(mapper
        .map_sse_fragment(&decreasing, time(300))
        .events
        .is_empty());
    assert_eq!(
        mapper.fence.sessions.get("ses_a").unwrap().last_activity_at,
        time(100)
    );

    // A later accepted frame renews it again, to exactly its own now.
    mapper.map_sse_fragment(
        &called("ses_a", 2, "call", json!({"command": "echo ok"})),
        time(400),
    );
    assert_eq!(
        mapper.fence.sessions.get("ses_a").unwrap().last_activity_at,
        time(400)
    );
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
    let detail_snapshot = mapper.detail_snapshot("ses_a");
    mapper.map_sse_fragment(&input_started("ses_a", 1, "call", "shell"), time(1));
    let detail = mapper
        .begin_detail_refresh_at("ses_a", detail_snapshot)
        .expect("detail token");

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
fn detail_started_for_unknown_route_is_dropped_after_concurrent_admission() {
    let mut mapper = OpenCodeIngressMapper::new();
    let snapshot = mapper.detail_snapshot("ses_late");
    assert!(matches!(snapshot, DetailSnapshot::Absent));

    // A sweep (or another ingress path) wins the route admission while the
    // original REST response is still in flight. That response may not
    // establish state for the newly admitted route.
    bind(&mut mapper, "ses_late", 1);
    assert!(mapper
        .begin_detail_refresh_at("ses_late", snapshot)
        .is_none());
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
    assert_eq!(current.events.len(), 2);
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
    assert_eq!(detail_output.events.len(), 2);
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
    let sweep_snapshot = mapper.sweep_snapshot();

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
    let sweep = mapper.begin_sweep_at(sweep_snapshot);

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
    assert_eq!(a_output.events.len(), 2);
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
    assert_eq!(accepted.events.len(), 2);
}

#[test]
fn route_admitted_after_sweep_start_is_not_tombstoned() {
    let mut mapper = OpenCodeIngressMapper::new();
    let sweep_snapshot = mapper.sweep_snapshot();
    bind(&mut mapper, "ses_late", 1);
    let sweep = mapper.begin_sweep_at(sweep_snapshot);

    let output = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(vec![info("ses_late", None, None, 10)]),
        messages: HashMap::new(),
        observed_at: time(1),
        limit: 1,
        cursor: Some("done".to_string()),
    });
    assert!(output.tombstones.is_empty());
    assert!(output.events.is_empty());

    let detail = mapper.begin_detail_refresh("ses_late").expect("detail");
    let accepted = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_late".to_string(),
        token: detail.token,
        info: Ok(info("ses_late", None, None, 10)),
        messages: MessageFetch::NotRequested,
        observed_at: time(2),
    });
    assert_eq!(accepted.events.len(), 2);
}

#[test]
fn failed_and_malformed_detail_emit_nothing_and_can_not_clear_text() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let failed = mapper.begin_detail_refresh("ses_a").expect("detail");
    let output = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: failed.token,
        info: Err(RestFailure::Transport),
        messages: MessageFetch::Succeeded(messages("must not appear")),
        observed_at: time(1),
    });
    assert!(matches!(
        output.events.first().map(|event| &event.kind),
        Some(CanonicalEventKind::SessionObservationUnavailable { .. })
    ));
    assert_eq!(output.events.len(), 1);
    // T18: the session response never arrived, so this observation evidences
    // no activity time at all. Receipt time (this observation's `observed_at`)
    // must not stand in for it, and no route may be admitted from it.
    assert_eq!(
        output.events[0].freshness_at(),
        None,
        "an unavailable session response carries no source activity time"
    );
    assert!(
        output.admissions.is_empty(),
        "an age-unknown observation must never admit a route"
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
    assert!(accepted.events.is_empty());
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
    assert_eq!(accepted.events.len(), 2);
    assert_eq!(
        accepted.events[0].freshness_at(),
        Some(time(10)),
        "a sweep observation reports the session response's own time.updated"
    );
    assert_eq!(
        accepted.events[1].freshness_at(),
        accepted.events[0].freshness_at(),
        "one sweep response's metadata companion shares its observation's activity time"
    );
}

/// T18 acceptance 3's untracked-route half, at the only site that can admit:
/// a route the mapper has not admitted yet produces no observation event at
/// all — `observation_kind`/`metadata_kind` run only for routes already in
/// the fence — so an age-unknown observation can never be the evidence a
/// route is admitted from. The one admission request this mapper produces is
/// the sweep's listing entry, evidenced by that listing's own `time.created`;
/// the route is observed later, on a response that carries a time.
#[test]
fn sweep_admits_an_untracked_route_from_its_listing_time_not_from_an_observation() {
    let mut mapper = OpenCodeIngressMapper::new();
    let sweep = mapper.begin_sweep();
    let output = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(vec![info("ses_new", None, None, 10)]),
        messages: HashMap::from([(
            "ses_new".to_string(),
            MessageFetch::Failed(RestFailure::Transport),
        )]),
        observed_at: time(999),
        limit: 500,
        cursor: None,
    });

    assert_eq!(output.admissions.len(), 1);
    assert_eq!(
        output.admissions[0].created_at,
        time(100),
        "the only evidence an admission may rest on is the listing's own time, \
         never the observation's receipt"
    );
    assert!(
        output.events.is_empty(),
        "an untracked route produces no observation, so no age-unknown \
         observation can admit it"
    );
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
        observed_at: time(999),
    });
    // T18: the session response itself *did* arrive, so it carries real
    // harness activity (its own `time.updated`) even though the dependent
    // message fetch failed — and never the receipt instant, which here is
    // deliberately much later.
    match output.events.first().map(|event| &event.kind) {
        Some(CanonicalEventKind::SessionObservationUnavailable { source_updated_at }) => {
            assert_eq!(*source_updated_at, Some(time(10)));
        }
        other => panic!("expected SessionObservationUnavailable, got {other:?}"),
    }
    assert_eq!(output.events[0].freshness_at(), Some(time(10)));
}

#[test]
fn rest_observation_preserves_source_updated_time_separately_from_receipt_time() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let detail = mapper.begin_detail_refresh("ses_a").expect("detail");
    let output = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: detail.token,
        info: Ok(info("ses_a", Some("success"), Some(10), 10)),
        messages: MessageFetch::Probed(LatestTurnEvidence::UnfinishedAssistant),
        observed_at: time(999),
    });

    let event = output.events.first().expect("observation event");
    assert_eq!(event.observed_at, time(999));
    assert_eq!(event.freshness_at(), Some(time(10)));
    assert!(matches!(
        event.kind,
        CanonicalEventKind::SessionObserved {
            source_updated_at,
            ..
        } if source_updated_at == time(10)
    ));

    // T18 acceptance 1/3: the metadata companion derived from this same
    // response reports the same source activity time as its sibling — one
    // observation, one activity time — even though its own receipt is 999.
    let metadata = output
        .events
        .iter()
        .find(|event| {
            matches!(
                event.kind,
                CanonicalEventKind::SessionMetadataUpdated { .. }
            )
        })
        .expect("a metadata companion for the same response");
    assert_eq!(metadata.observed_at, time(999));
    assert_eq!(
        metadata.freshness_at(),
        Some(time(10)),
        "the metadata sibling must not re-date the session to the receipt instant"
    );
    assert_eq!(metadata.freshness_at(), event.freshness_at());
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

/// `tasks/2026-09-16-session-metadata/contracts/T3-opencode-metadata.md`
/// evidence item 2: a REST detail refresh emits `SessionMetadataUpdated`
/// alongside `SessionObserved`, mapping each real `tokens`/`model` JSON key
/// to its `Usage`/model field. The `SessionInfo` here is built with the
/// exact field names and nesting verified live against a real opencode2
/// server (`opencode2 api get /api/session`, v0.0.0-beta-19234):
///
/// ```json
/// {"model":{"id":"gpt-5.6-sol","providerID":"openai","variant":"medium"},
///  "tokens":{"input":843,"output":35,"reasoning":165216,
///            "cache":{"read":11648,"write":3}}}
/// ```
///
/// mapping: `tokens.input` -> `Usage.input_tokens`, `tokens.output` ->
/// `Usage.output_tokens`, `tokens.reasoning` -> `Usage.reasoning_tokens`,
/// `tokens.cache.read` -> `Usage.cache_read_tokens`, `tokens.cache.write` ->
/// `Usage.cache_creation_tokens`, `model.id` -> the model string (`model.
/// providerID`/`variant` are not surfaced — `Usage`/the model fact carry no
/// provider or variant slot). Title stays `Keep` on this event —
/// `SessionObserved`'s own `descriptor.wire_title` (asserted by other tests)
/// is the one place that fact is asserted.
#[test]
fn detail_refresh_emits_session_metadata_updated_with_typed_model_and_usage() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let detail = mapper.begin_detail_refresh("ses_a").expect("detail");
    let mut session = info("ses_a", Some("success"), Some(20), 10);
    session.model = Some(ModelRef {
        id: "gpt-5.6-sol".to_string(),
        provider_id: "openai".to_string(),
    });
    session.tokens = Tokens {
        input: 843,
        output: 35,
        reasoning: 165216,
        cache: TokensCache {
            read: 11648,
            write: 3,
        },
    };
    let output = mapper.map_rest_observation(RestObservation::Detail {
        native_id: "ses_a".to_string(),
        token: detail.token,
        info: Ok(session),
        messages: MessageFetch::Succeeded(messages("done")),
        observed_at: time(1),
    });

    assert_eq!(output.events.len(), 2);
    let metadata = output
        .events
        .iter()
        .find(|event| {
            matches!(
                event.kind,
                CanonicalEventKind::SessionMetadataUpdated { .. }
            )
        })
        .expect("a SessionMetadataUpdated event must be present");
    match &metadata.kind {
        CanonicalEventKind::SessionMetadataUpdated {
            source_updated_at,
            title,
            model,
            usage,
        } => {
            assert_eq!(*source_updated_at, Some(time(10)));
            assert_eq!(*title, ObservedField::Keep);
            assert_eq!(*model, ObservedField::Set("gpt-5.6-sol".to_string()));
            assert_eq!(
                *usage,
                ObservedField::Set(Usage {
                    input_tokens: 843,
                    output_tokens: 35,
                    cache_read_tokens: 11648,
                    cache_creation_tokens: 3,
                    reasoning_tokens: 165216,
                })
            );
        }
        other => panic!("expected SessionMetadataUpdated, got {other:?}"),
    }
    let observation = output
        .events
        .iter()
        .find(|event| matches!(event.kind, CanonicalEventKind::SessionObserved { .. }))
        .expect("a SessionObserved sibling must be present");
    assert_eq!(
        observation.freshness_at(),
        metadata.freshness_at(),
        "metadata and observation siblings must share the REST source activity time"
    );
}

/// A session response with no `model` yet (opencode's own default JSON
/// shape today has no such fact for a brand new session) must map to
/// `Keep`, never `Clear` — an adapter must not encode "unknown" as proven
/// absence.
#[test]
fn detail_refresh_keeps_model_when_absent_rather_than_clearing_it() {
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

    let metadata = output
        .events
        .iter()
        .find(|event| {
            matches!(
                event.kind,
                CanonicalEventKind::SessionMetadataUpdated { .. }
            )
        })
        .expect("a SessionMetadataUpdated event must be present");
    match &metadata.kind {
        CanonicalEventKind::SessionMetadataUpdated { model, .. } => {
            assert_eq!(*model, ObservedField::Keep);
        }
        other => panic!("expected SessionMetadataUpdated, got {other:?}"),
    }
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
    assert!(output.events.iter().all(|event| matches!(
        event.kind,
        CanonicalEventKind::SessionObserved { .. }
            | CanonicalEventKind::SessionMetadataUpdated { .. }
    )));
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
    assert_eq!(output.events.len(), 2);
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
    assert_eq!(observed.events.len(), 2);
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
    assert_eq!(accepted.events.len(), 2);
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

// --- Permission-gate detection (PermissionLane dispatch) ---
//
// `permission.asked`/`permission.replied` carry no `durable.seq` at all
// (verified live), so they bypass the durable-sequence gate entirely via a
// named allowlist — these tests exercise that dispatch path end to end,
// using the real wire shapes captured against a live opencode2 server.

#[test]
fn permission_asked_with_no_seq_still_opens_a_wait() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let output = mapper.map_sse_fragment(&permission_asked("ses_a", "per_1", "call_1"), time(1));
    assert_eq!(output.events.len(), 1);
    assert_eq!(
        output.events[0].kind,
        CanonicalEventKind::HumanAttentionRequested {
            kind: NeedsKind::Permission,
            related_tool: Some(ToolId::new("per_1")),
            text: None,
            detail: AttentionDetail::Primary,
        }
    );
}

#[test]
fn permission_replied_resolves_the_wait_opened_by_asked() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    mapper.map_sse_fragment(&permission_asked("ses_a", "per_1", "call_1"), time(1));
    let output = mapper.map_sse_fragment(&permission_replied("ses_a", "per_1", "once"), time(2));
    assert_eq!(
        output.events[0].kind,
        CanonicalEventKind::HumanAttentionResolved {
            related_tool: ToolId::new("per_1"),
        }
    );
}

#[test]
fn permission_reject_reply_resolves_the_wait_like_any_other_reply() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    mapper.map_sse_fragment(&permission_asked("ses_a", "per_1", "call_1"), time(1));
    let output = mapper.map_sse_fragment(&permission_replied("ses_a", "per_1", "reject"), time(2));
    assert_eq!(
        output.events[0].kind,
        CanonicalEventKind::HumanAttentionResolved {
            related_tool: ToolId::new("per_1"),
        }
    );
}

#[test]
fn concurrent_permission_gates_hold_the_badge_until_both_clear() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let opened = mapper.map_sse_fragment(&permission_asked("ses_a", "per_1", "call_1"), time(1));
    assert_eq!(opened.events.len(), 1);

    // A second concurrent gate on the same session must not re-emit Opened.
    let second_ask =
        mapper.map_sse_fragment(&permission_asked("ses_a", "per_2", "call_2"), time(2));
    assert!(second_ask.events.is_empty());

    // Resolving the first must not clear the badge while the second is open.
    let first_reply =
        mapper.map_sse_fragment(&permission_replied("ses_a", "per_1", "once"), time(3));
    assert!(first_reply.events.is_empty());

    // Retiring the last gate uses the episode's originally asserted
    // correlation (call_1), even though call_1's own gate already closed.
    let second_reply =
        mapper.map_sse_fragment(&permission_replied("ses_a", "per_2", "once"), time(4));
    assert_eq!(
        second_reply.events[0].kind,
        CanonicalEventKind::HumanAttentionResolved {
            related_tool: ToolId::new("per_1"),
        }
    );
}

#[test]
fn permission_events_for_an_unbound_route_are_dropped() {
    let mut mapper = OpenCodeIngressMapper::new();
    let output = mapper.map_sse_fragment(&permission_asked("ses_a", "per_1", "call_1"), time(1));
    assert!(output.events.is_empty());
}

#[test]
fn permission_events_for_a_quarantined_route_are_dropped() {
    let mut mapper = quarantined_with_current_proof();
    let output = mapper.map_sse_fragment(&permission_asked("ses_a", "per_1", "call_1"), time(1));
    assert!(output.events.is_empty());
}

#[test]
fn interrupted_turn_retires_a_still_open_permission_gate_with_no_reply_ever_sent() {
    // Live-verified shape of the actual reported gap this fan-out closes:
    // interrupting a session with an open gate never emits a matching
    // `permission.replied` at all — only `session.execution.interrupted`.
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let opened = mapper.map_sse_fragment(&permission_asked("ses_a", "per_1", "call_1"), time(1));
    assert_eq!(opened.events.len(), 1);

    let output = mapper.map_sse_fragment(
        &tool_signal("ses_a", 1, "session.execution.interrupted", "unused"),
        time(2),
    );
    assert_eq!(output.events.len(), 2);
    assert!(matches!(
        output.events[0].kind,
        CanonicalEventKind::TurnEnded {
            outcome: Some(crate::session_state::events::TurnOutcome::Interrupted),
            ..
        }
    ));
    assert_eq!(
        output.events[1].kind,
        CanonicalEventKind::HumanAttentionResolved {
            related_tool: ToolId::new("per_1"),
        }
    );
}

#[test]
fn failed_turn_retires_a_still_open_permission_gate() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    mapper.map_sse_fragment(&permission_asked("ses_a", "per_1", "call_1"), time(1));
    let output = mapper.map_sse_fragment(
        &tool_signal("ses_a", 1, "session.execution.failed", "unused"),
        time(2),
    );
    assert!(output.events.iter().any(|e| e.kind
        == CanonicalEventKind::HumanAttentionResolved {
            related_tool: ToolId::new("per_1"),
        }));
}

#[test]
fn succeeded_turn_does_not_retire_a_still_open_permission_gate() {
    // Only Failed/Interrupted fan out — a plain successful turn end must
    // never touch a correlated permission wait (design §4's precise
    // coupling names exactly these two outcomes).
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    mapper.map_sse_fragment(&permission_asked("ses_a", "per_1", "call_1"), time(1));
    let output = mapper.map_sse_fragment(
        &tool_signal("ses_a", 1, "session.execution.succeeded", "unused"),
        time(2),
    );
    assert!(!output
        .events
        .iter()
        .any(|e| matches!(e.kind, CanonicalEventKind::HumanAttentionResolved { .. })));
}

/// Invariant 2 (T05): `permission.asked`/`permission.replied` carry no
/// `durable.seq` at all -- T02's actual OpenCode falsification case, the one
/// lane the SSE ordering gate cannot reach. This simulates the gap it
/// describes: turn 1's own `permission.asked` is *mapped* while turn 1 is
/// current (stamped epoch 1), but its delivery to the shared registry is
/// delayed past turn 2's own `session.execution.started` (epoch 2).
#[test]
fn stale_permission_event_rejected_after_later_turn_started() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let mut registry = SessionRegistry::new();
    registry
        .admit_with_key(key(1), Descriptor::default(), time(0), None)
        .unwrap();
    assert!(mapper.bind_identity(
        key(1),
        SessionId::new(HarnessKind("opencode"), "ses_a"),
        None,
        ProjectId::from_canonical(PathBuf::from("/project")),
    ));
    let mut shell = PublicationShell::new(GenericSink);
    let mut event_sink = EventSink::default();

    let turn1_started = mapper.map_sse_fragment(
        &tool_signal("ses_a", 1, "session.execution.started", "unused"),
        time(0),
    );
    assert_eq!(turn1_started.events[0].turn_epoch, 1);
    mapper
        .publish_output(
            &mut registry,
            &mut shell,
            turn1_started,
            Instant::now(),
            &mut |e| event_sink.enqueue(e),
        )
        .unwrap();

    // Mapped now, while turn 1 is current (epoch 1) -- held aside rather
    // than published, simulating the permission lane's un-seq-gated delivery
    // lagging behind a faster SSE connection.
    let stale = mapper.map_sse_fragment(&permission_asked("ses_a", "per_1", "call_1"), time(1));
    assert_eq!(stale.events[0].turn_epoch, 1);

    let turn1_ended = mapper.map_sse_fragment(
        &tool_signal("ses_a", 2, "session.execution.succeeded", "unused"),
        time(2),
    );
    mapper
        .publish_output(
            &mut registry,
            &mut shell,
            turn1_ended,
            Instant::now(),
            &mut |e| event_sink.enqueue(e),
        )
        .unwrap();

    let turn2_started = mapper.map_sse_fragment(
        &tool_signal("ses_a", 3, "session.execution.started", "unused"),
        time(3),
    );
    assert_eq!(turn2_started.events[0].turn_epoch, 2);
    mapper
        .publish_output(
            &mut registry,
            &mut shell,
            turn2_started,
            Instant::now(),
            &mut |e| event_sink.enqueue(e),
        )
        .unwrap();

    let events_before = event_sink.events.len();
    let receipts = mapper
        .publish_output(&mut registry, &mut shell, stale, Instant::now(), &mut |e| {
            event_sink.enqueue(e)
        })
        .unwrap();
    assert_eq!(
        receipts[0].transition.diagnostic,
        Some(crate::session_state::machine::Diagnostic::StaleTurnEpoch)
    );
    assert_eq!(
        event_sink.events.len(),
        events_before,
        "turn 1's stale permission request must not surface as turn 2's attention"
    );
}

#[test]
fn permission_reconcile_discovers_a_gate_the_stream_never_reported() {
    // The sweep-discovery scenario end to end through the mapper's public
    // reconcile entry points: a session with no prior permission activity
    // gets a `Current` response showing a pending gate on its very first
    // reconcile pass.
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let token = mapper
        .begin_permission_reconcile("ses_a")
        .expect("bound, non-quarantined route");
    let output = mapper.apply_permission_reconcile(
        "ses_a",
        token,
        PermissionReconcileFetch::Current(vec![PermissionGate {
            id: "per_1".to_string(),
            correlation: "call_1".to_string(),
        }]),
        time(1),
    );
    // The lane's own logic passes through whatever correlation the caller
    // (mod.rs's wire translation) already computed for the gate — here
    // deliberately distinct from the gate's `id` to prove that plumbing,
    // not the wire-side "always use `id`" choice tested separately below.
    assert_eq!(
        output.events[0].kind,
        CanonicalEventKind::HumanAttentionRequested {
            kind: NeedsKind::Permission,
            related_tool: Some(ToolId::new("call_1")),
            text: None,
            detail: AttentionDetail::Primary,
        }
    );
}

#[test]
fn permission_reconcile_session_gone_tombstones_via_the_existing_removal_path() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let token = mapper.begin_permission_reconcile("ses_a").unwrap();
    let output = mapper.apply_permission_reconcile(
        "ses_a",
        token,
        PermissionReconcileFetch::SessionGone,
        time(1),
    );
    assert_eq!(output.tombstones.len(), 1);
    assert_eq!(output.tombstones[0].native_id, "ses_a");
    assert!(output.events.is_empty());
}

#[test]
fn permission_reconcile_stale_after_a_local_mutation_is_discarded() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let snapshot = mapper.detail_snapshot("ses_a");
    // A live event lands after the token was captured but before the
    // response arrives.
    mapper.map_sse_fragment(&permission_asked("ses_a", "per_1", "call_1"), time(1));
    let token = mapper
        .begin_permission_reconcile_at("ses_a", Some(snapshot))
        .unwrap();
    let output = mapper.apply_permission_reconcile(
        "ses_a",
        token,
        PermissionReconcileFetch::Current(vec![]),
        time(2),
    );
    assert!(output.events.is_empty());
    // The live-opened wait must still stand — never reinstated to empty by
    // the stale response.
    let replied = mapper.map_sse_fragment(&permission_replied("ses_a", "per_1", "once"), time(3));
    assert_eq!(
        replied.events[0].kind,
        CanonicalEventKind::HumanAttentionResolved {
            related_tool: ToolId::new("per_1"),
        }
    );
}

#[test]
fn permission_reconcile_started_before_resync_cannot_overwrite_newer_truth() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    mapper.map_sse_fragment(&permission_asked("ses_a", "per_1", "call_1"), time(1));
    let token = mapper
        .begin_permission_reconcile("ses_a")
        .expect("bound, non-quarantined route");

    let resync = mapper.resync_session(
        "ses_a",
        &info("ses_a", None, None, 10),
        &MessageFetch::NotRequested,
        time(2),
    );
    assert_eq!(resync.events.len(), 2);

    let stale = mapper.apply_permission_reconcile(
        "ses_a",
        token,
        PermissionReconcileFetch::Current(vec![]),
        time(3),
    );
    assert!(
        stale.events.is_empty(),
        "a permission response whose baseline predates resync must be discarded"
    );
    let replied = mapper.map_sse_fragment(&permission_replied("ses_a", "per_1", "once"), time(4));
    assert_eq!(
        replied.events[0].kind,
        CanonicalEventKind::HumanAttentionResolved {
            related_tool: ToolId::new("per_1"),
        },
        "discarding the stale response must preserve the live permission gate"
    );
}

#[test]
fn first_permission_rest_commit_invalidates_an_overlapping_response() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let older = mapper
        .begin_permission_reconcile("ses_a")
        .expect("bound, non-quarantined route");
    let newer = mapper
        .begin_permission_reconcile("ses_a")
        .expect("same current baseline");

    let current = mapper.apply_permission_reconcile(
        "ses_a",
        newer,
        PermissionReconcileFetch::Current(vec![]),
        time(1),
    );
    assert!(current.events.is_empty());

    let stale = mapper.apply_permission_reconcile(
        "ses_a",
        older,
        PermissionReconcileFetch::Current(vec![PermissionGate {
            id: "per_stale".to_string(),
            correlation: "per_stale".to_string(),
        }]),
        time(2),
    );
    assert!(
        stale.events.is_empty(),
        "only the first permission response from a shared baseline may commit"
    );
    let replied =
        mapper.map_sse_fragment(&permission_replied("ses_a", "per_stale", "once"), time(3));
    assert!(
        replied.events.is_empty(),
        "the later stale response must not have opened a permission gate"
    );
}

#[test]
fn permission_commit_does_not_invalidate_disjoint_sweep_status_baseline() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let sweep_snapshot = mapper.sweep_snapshot();
    let sweep = mapper.begin_sweep_at(sweep_snapshot);
    let permission = mapper
        .begin_permission_reconcile("ses_a")
        .expect("bound, non-quarantined route");

    let permission_output = mapper.apply_permission_reconcile(
        "ses_a",
        permission,
        PermissionReconcileFetch::Current(vec![]),
        time(1),
    );
    assert!(permission_output.events.is_empty());

    let sweep_output = mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep,
        sessions: Ok(vec![info("ses_a", None, None, 10)]),
        messages: HashMap::new(),
        observed_at: time(2),
        limit: 500,
        cursor: None,
    });
    assert_eq!(
        sweep_output.events.len(),
        2,
        "permission-only state must not invalidate the sweep's status/metadata baseline"
    );
}

#[test]
fn permission_reconcile_stale_session_gone_does_not_tombstone_after_live_mutation() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let snapshot = mapper.detail_snapshot("ses_a");
    mapper.map_sse_fragment(&permission_asked("ses_a", "per_1", "call_1"), time(1));
    let token = mapper
        .begin_permission_reconcile_at("ses_a", Some(snapshot))
        .unwrap();

    let output = mapper.apply_permission_reconcile(
        "ses_a",
        token,
        PermissionReconcileFetch::SessionGone,
        time(2),
    );
    assert!(output.tombstones.is_empty());
    assert!(output.events.is_empty());
    let replied = mapper.map_sse_fragment(&permission_replied("ses_a", "per_1", "once"), time(3));
    assert_eq!(replied.events.len(), 1);
}

#[test]
fn permission_reconcile_stale_transport_failure_does_not_mutate_after_live_mutation() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    mapper.map_sse_fragment(&permission_asked("ses_a", "per_1", "call_1"), time(1));
    for _ in 0..(super::PERMISSION_RECONCILE_FAILURE_BOUND - 1) {
        let token = mapper.begin_permission_reconcile("ses_a").unwrap();
        let output = mapper.apply_permission_reconcile(
            "ses_a",
            token,
            PermissionReconcileFetch::TransportFailed {
                periodic_paced: true,
            },
            time(1),
        );
        assert!(output.events.is_empty());
    }

    // Capture the stale response while the live gate is still present and
    // the next failure would visibly clear it if the generation fence were
    // removed.
    let snapshot = mapper.detail_snapshot("ses_a");
    let token = mapper
        .begin_permission_reconcile_at("ses_a", Some(snapshot))
        .unwrap();
    mapper.map_sse_fragment(&permission_asked("ses_a", "per_2", "call_2"), time(2));

    let output = mapper.apply_permission_reconcile(
        "ses_a",
        token,
        PermissionReconcileFetch::TransportFailed {
            periodic_paced: true,
        },
        time(2),
    );
    assert!(output.tombstones.is_empty());
    assert!(output.events.is_empty());
    let first_replied =
        mapper.map_sse_fragment(&permission_replied("ses_a", "per_1", "once"), time(3));
    assert!(first_replied.events.is_empty());
    let last_replied =
        mapper.map_sse_fragment(&permission_replied("ses_a", "per_2", "once"), time(4));
    assert_eq!(last_replied.events.len(), 1);
}

#[test]
fn permission_reconcile_against_a_since_removed_route_is_discarded() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let token = mapper.begin_permission_reconcile("ses_a").unwrap();
    mapper.remove_session("ses_a");
    bind(&mut mapper, "ses_a", 2);
    let output = mapper.apply_permission_reconcile(
        "ses_a",
        token,
        PermissionReconcileFetch::Current(vec![PermissionGate {
            id: "per_1".to_string(),
            correlation: "call_1".to_string(),
        }]),
        time(1),
    );
    // Must never leak a stale-route reconcile onto the fresh route bound to
    // the same native id.
    assert!(output.events.is_empty());
}

#[test]
fn permission_reconcile_periodic_transport_failure_eventually_clears_the_badge() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    mapper.map_sse_fragment(&permission_asked("ses_a", "per_1", "call_1"), time(1));

    let mut last = MapperOutput::default();
    for _ in 0..super::PERMISSION_RECONCILE_FAILURE_BOUND {
        let token = mapper.begin_permission_reconcile("ses_a").unwrap();
        last = mapper.apply_permission_reconcile(
            "ses_a",
            token,
            PermissionReconcileFetch::TransportFailed {
                periodic_paced: true,
            },
            time(2),
        );
    }
    assert_eq!(
        last.events[0].kind,
        CanonicalEventKind::HumanAttentionResolved {
            related_tool: ToolId::new("per_1"),
        }
    );
}

#[test]
fn permission_reconcile_event_driven_transport_failure_never_clears_the_badge() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    mapper.map_sse_fragment(&permission_asked("ses_a", "per_1", "call_1"), time(1));

    for _ in 0..(super::PERMISSION_RECONCILE_FAILURE_BOUND * 5) {
        let token = mapper.begin_permission_reconcile("ses_a").unwrap();
        let output = mapper.apply_permission_reconcile(
            "ses_a",
            token,
            PermissionReconcileFetch::TransportFailed {
                periodic_paced: false,
            },
            time(2),
        );
        assert!(output.events.is_empty());
    }
    let replied = mapper.map_sse_fragment(&permission_replied("ses_a", "per_1", "once"), time(3));
    assert_eq!(
        replied.events[0].kind,
        CanonicalEventKind::HumanAttentionResolved {
            related_tool: ToolId::new("per_1"),
        }
    );
}

/// T11 acceptance #4: an already-tracked session's epoch counter is
/// *preserved*, not reset, across a reconnect resync — and, more than the
/// counter's own value, the downstream `SessionMachine` must actually
/// accept the resync's event rather than reject it as stale. This is the
/// exact failure a naive "reset to 0" implementation would produce: turn 2
/// already recorded `current_turn_epoch: 2` in the registry, so an event
/// stamped `turn_epoch: 0` would be silently dropped
/// (`Diagnostic::StaleTurnEpoch`) and the resync's "correct current state"
/// would never reach the published snapshot.
#[test]
fn resync_preserves_epoch_and_downstream_machine_accepts_it() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let mut registry = SessionRegistry::new();
    registry
        .admit_with_key(key(1), Descriptor::default(), time(0), None)
        .unwrap();
    assert!(mapper.bind_identity(
        key(1),
        SessionId::new(HarnessKind("opencode"), "ses_a"),
        None,
        ProjectId::from_canonical(PathBuf::from("/project")),
    ));
    let mut shell = PublicationShell::new(GenericSink);
    let mut event_sink = EventSink::default();

    // Advance to epoch 2 (two real turns), publishing each through the
    // registry so `SessionMachine::current_turn_epoch` actually reaches 2 —
    // not just the mapper's own local counter.
    for seq in [1, 2, 3] {
        let kind = match seq {
            1 | 3 => "session.execution.started",
            _ => "session.execution.succeeded",
        };
        let output = mapper.map_sse_fragment(&tool_signal("ses_a", seq, kind, "unused"), time(0));
        mapper
            .publish_output(
                &mut registry,
                &mut shell,
                output,
                Instant::now(),
                &mut |e| event_sink.enqueue(e),
            )
            .unwrap();
    }

    let resync = mapper.resync_session(
        "ses_a",
        &info("ses_a", Some("success"), Some(10), 10),
        &MessageFetch::Succeeded(messages("done")),
        time(5),
    );
    assert_eq!(
        resync.events[0].turn_epoch, 2,
        "resync must carry the session's real current epoch, not reset it"
    );

    let events_before = event_sink.events.len();
    let receipts = mapper
        .publish_output(
            &mut registry,
            &mut shell,
            resync,
            Instant::now(),
            &mut |e| event_sink.enqueue(e),
        )
        .unwrap();
    assert!(
        receipts.iter().all(|r| r.transition.diagnostic
            != Some(crate::session_state::machine::Diagnostic::StaleTurnEpoch)),
        "a preserved epoch must never be rejected as stale by the downstream machine"
    );
    assert!(
        event_sink.events.len() > events_before,
        "the resync's observation must actually publish, not be silently dropped"
    );
}

/// T11 acceptance #6: reconnect resync does not allocate from the fenced
/// operation sequence. It may advance the independent response generation
/// needed to invalidate an older in-flight sweep, but the next fenced
/// allocation must still receive the immediately following sequence value.
#[test]
fn resync_session_never_advances_the_fenced_operation_sequence() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    bind(&mut mapper, "ses_b", 2);

    // Binding itself consumes operation-sequence slots (establishing each
    // route's initial watermark) — irrelevant to what this test proves, so
    // take a fenced baseline *after* binding and only compare against the
    // next fenced allocation, isolating whatever happens in between.
    let baseline = mapper.begin_sweep().operation_seq();

    for _ in 0..5 {
        mapper.resync_session(
            "ses_a",
            &info("ses_a", None, None, 10),
            &MessageFetch::NotRequested,
            time(1),
        );
        mapper.resync_session(
            "ses_b",
            &info("ses_b", Some("success"), Some(10), 10),
            &MessageFetch::Succeeded(messages("done")),
            time(1),
        );
    }

    let next_fenced_allocation = mapper.begin_sweep();
    assert_eq!(
        next_fenced_allocation.operation_seq(),
        baseline + 1,
        "no resync_session call between the two fenced allocations may have \
         consumed an operation-sequence slot"
    );
}

/// A periodic sweep that began before reconnect resync must not overwrite the
/// resync's newer REST truth afterward. The reconnect path invalidates the
/// sweep baseline without allocating a fenced operation-sequence token.
#[test]
fn reconnect_resync_invalidates_an_older_in_flight_sweep() {
    let mut mapper = OpenCodeIngressMapper::new();
    bind(&mut mapper, "ses_a", 1);
    let snapshot = mapper.sweep_snapshot();
    let old_sweep = mapper.begin_sweep_at(snapshot);

    let resync = mapper.resync_session(
        "ses_a",
        &info("ses_a", Some("success"), Some(10), 10),
        &MessageFetch::Succeeded(messages("done")),
        time(2),
    );
    assert_eq!(resync.events.len(), 2);
    assert_eq!(resync.events[0].freshness_at(), Some(time(10)));
    assert_eq!(resync.events[1].freshness_at(), Some(time(10)));
    let stale = mapper.map_rest_observation(RestObservation::Sweep {
        token: old_sweep,
        sessions: Ok(vec![info("ses_a", None, None, 1)]),
        messages: HashMap::new(),
        observed_at: time(3),
        limit: 500,
        cursor: None,
    });
    assert!(
        stale.events.is_empty(),
        "a sweep fetched before resync must fail its route baseline"
    );
}

/// T11 acceptance #3 (T06's falsification case) at the mapper boundary: a
/// session admitted from a resync whose turn started *and* finished
/// entirely during the disconnect window — the caller has never seen an
/// SSE frame for it — must resync as closed, not stuck open. `resync_session`
/// itself does not admit (that is the caller's `admit_route` job, mirroring
/// cold start); this proves the observation it produces immediately after
/// admission is correct for a session whose only evidence is REST.
#[test]
fn resync_reports_closed_for_a_session_first_observed_already_finished() {
    let mut mapper = OpenCodeIngressMapper::new();
    assert!(mapper.key_for_native("ses_new").is_none());
    bind(&mut mapper, "ses_new", 1);
    assert!(mapper.bind_identity(
        key(1),
        SessionId::new(HarnessKind("opencode"), "ses_new"),
        None,
        ProjectId::from_canonical(PathBuf::from("/project")),
    ));

    let output = mapper.resync_session(
        "ses_new",
        &info("ses_new", Some("success"), Some(10), 10),
        &MessageFetch::Succeeded(messages("done")),
        time(1),
    );
    assert!(matches!(
        output.events[0].kind,
        CanonicalEventKind::SessionObserved {
            turn: ObservedTurn::ClosedNow { .. },
            ..
        }
    ));
    assert_eq!(
        output.events[0].turn_epoch, 0,
        "a freshly admitted session starts at epoch 0"
    );
}
