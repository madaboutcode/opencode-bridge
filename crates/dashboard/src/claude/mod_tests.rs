//! Shared-machine adapter coverage (T08). These tests drive the real
//! `ClaudeAdapter::run` task end to end — envelopes in, `SessionEvent`s out —
//! proving the runtime reaches `ClaudeIngressMapper::map_and_publish`/
//! `heartbeat_tick` and the shared `session_state` reducer, not the
//! superseded private `ClaudeState` reducer this task removed. Assertions
//! use the shared reducer's actual semantics (`session_state::machine.rs`),
//! which differ in places from the old adapter's private behavior — see
//! `duplicate_session_start_does_not_reset_idle_basis_like_the_old_reducer_did`.

use super::*;
use crate::adapter::SessionEvent;
use crate::project_identity::{DirResolver, GitDirResolver};
use crate::snapshot::{AttentionState, NeedsKind, SessionId, Timestamp};
use std::path::Path;
use std::time::Duration;

const R1: u64 = 1_700_000_000_100;
const R2: u64 = 1_700_000_000_200;
const R3: u64 = 1_700_000_000_300;
const R4: u64 = 1_700_000_000_400;
const R5: u64 = 1_700_000_000_500;
const R6: u64 = 1_700_000_000_600;

fn dir() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .to_string_lossy()
        .to_string()
}

/// The real directory used as `cwd` in these tests is this repo's own
/// dashboard crate directory (exists, inside a git repo), so the real
/// `GitDirResolver` yields the canonical repo root.
fn repo_root() -> std::path::PathBuf {
    GitDirResolver
        .resolve(Path::new(env!("CARGO_MANIFEST_DIR")))
        .expect("resolve manifest dir")
}

fn envelope(session: &str, event: ClaudeEvent, received_at: u64) -> ClaudeIpcEnvelope {
    envelope_with_identity(session, event, received_at, ProcessIdentity::default())
}

fn envelope_with_identity(
    session: &str,
    event: ClaudeEvent,
    received_at: u64,
    process_identity: ProcessIdentity,
) -> ClaudeIpcEnvelope {
    ClaudeIpcEnvelope {
        protocol_version: ENVELOPE_PROTOCOL_VERSION,
        record: ClaudeHookRecord {
            process_identity,
            session_id: session.to_string(),
            cwd: dir(),
            event,
            received_at: ReceivedAt(received_at),
        },
    }
}

fn start_envelope(session: &str, received_at: u64) -> ClaudeIpcEnvelope {
    start_envelope_with_transcript(session, None, received_at)
}

fn start_envelope_with_transcript(
    session: &str,
    transcript_path: Option<&str>,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        session,
        ClaudeEvent::SessionStart {
            source: Some(SessionStartSource::Startup),
            transcript_path: transcript_path.map(str::to_owned),
        },
        received_at,
    )
}

fn end_envelope(session: &str, received_at: u64) -> ClaudeIpcEnvelope {
    envelope(
        session,
        ClaudeEvent::SessionEnd {
            reason: Some(SessionEndReason::Other),
        },
        received_at,
    )
}

fn prompt_envelope(session: &str, prompt: &str, received_at: u64) -> ClaudeIpcEnvelope {
    envelope(
        session,
        ClaudeEvent::UserPromptSubmit {
            prompt: prompt.to_string(),
        },
        received_at,
    )
}

#[allow(clippy::too_many_arguments)]
fn pre_tool_envelope(
    session: &str,
    tool_name: &str,
    tool_use_id: &str,
    tool_input: &str,
    agent_id: Option<&str>,
    prompt_id: Option<&str>,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        session,
        ClaudeEvent::PreToolUse {
            tool_name: tool_name.to_string(),
            tool_use_id: tool_use_id.to_string(),
            tool_input: tool_input.to_string(),
            prompt_id: prompt_id.map(str::to_string),
            agent_id: agent_id.map(str::to_string),
            agent_type: None,
        },
        received_at,
    )
}

fn post_tool_envelope(
    session: &str,
    tool_name: &str,
    tool_use_id: &str,
    agent_id: Option<&str>,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        session,
        ClaudeEvent::PostToolUse {
            tool_name: tool_name.to_string(),
            tool_use_id: tool_use_id.to_string(),
            tool_input: "{}".to_string(),
            tool_response: "{}".to_string(),
            prompt_id: None,
            agent_id: agent_id.map(str::to_string),
            agent_type: None,
        },
        received_at,
    )
}

fn stop_envelope(
    session: &str,
    message: &str,
    agent_id: Option<&str>,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        session,
        ClaudeEvent::Stop {
            last_assistant_message: message.to_string(),
            agent_id: agent_id.map(str::to_string),
            agent_type: None,
        },
        received_at,
    )
}

fn subagent_start_envelope(
    session: &str,
    agent_id: &str,
    agent_type: Option<&str>,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    subagent_start_envelope_with_transcript(session, agent_id, agent_type, None, received_at)
}

#[allow(clippy::too_many_arguments)]
fn subagent_start_envelope_with_transcript(
    session: &str,
    agent_id: &str,
    agent_type: Option<&str>,
    transcript_path: Option<&str>,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        session,
        ClaudeEvent::SubagentStart {
            agent_id: agent_id.to_string(),
            agent_type: agent_type.map(str::to_owned),
            agent_prompt: None,
            transcript_path: transcript_path.map(str::to_owned),
        },
        received_at,
    )
}

fn subagent_stop_envelope(
    session: &str,
    agent_id: &str,
    message: &str,
    received_at: u64,
) -> ClaudeIpcEnvelope {
    envelope(
        session,
        ClaudeEvent::SubagentStop {
            agent_id: agent_id.to_string(),
            agent_type: None,
            last_assistant_message: message.to_string(),
            stop_reason: None,
        },
        received_at,
    )
}

fn snapshot_of(event: &SessionEvent) -> &crate::snapshot::SessionSnapshot {
    match event {
        SessionEvent::Snapshot(snapshot) => snapshot,
        SessionEvent::Gone(id) => panic!("expected a snapshot, got Gone({id:?})"),
    }
}

/// Asserts `attention` is `Running` with exactly `expected_turn_started` —
/// deliberately ignoring T01c's opaque `liveness` field, which these tests
/// never exercised (it always renews with real machine-internal activity,
/// e.g. `last_activity_at`/an open tool's `started_at`, so it legitimately
/// differs from a synthetic `AttentionState::running_at` fixture value even
/// when `turn_started` — the property under test here — correctly does not).
fn assert_running_at(attention: AttentionState, expected_turn_started: Timestamp, msg: &str) {
    match attention {
        AttentionState::Running { turn_started, .. } => {
            assert_eq!(turn_started, expected_turn_started, "{msg}");
        }
        other => panic!("{msg}: expected Running, got {other:?}"),
    }
}

#[test]
fn kind_is_claude() {
    let (_tx, adapter) = ClaudeAdapter::channel();
    assert_eq!(adapter.kind(), HarnessKind("claude"));
}

#[tokio::test]
async fn adapter_stops_cleanly_when_the_input_channel_closes() {
    let (tx, adapter) = ClaudeAdapter::channel();
    let (event_tx, _event_rx) = tokio::sync::mpsc::unbounded_channel();
    let handle = Box::new(adapter).run(event_tx);
    drop(tx);
    tokio::time::timeout(Duration::from_secs(5), handle)
        .await
        .expect("adapter must stop within the timeout")
        .expect("adapter task panicked");
}

#[tokio::test]
async fn adapter_drops_unknown_protocol_records_and_keeps_running() {
    let (tx, adapter) = ClaudeAdapter::channel();
    let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    let handle = Box::new(adapter).run(event_tx);

    let mut bad = start_envelope("sess-bad", R1);
    bad.protocol_version = 99;
    tx.send(bad).unwrap();
    tx.send(end_envelope("sess-1", R3)).unwrap();
    drop(tx);

    let gone = event_rx
        .recv()
        .await
        .expect("only the valid record produces an event");
    assert_eq!(gone, SessionEvent::Gone(SessionId::new(KIND, "sess-1")));
    assert_eq!(event_rx.recv().await, None, "bad record emitted no event");
    handle.await.expect("adapter task must end cleanly");
}

/// Proves acceptance §1's whole top-level lifecycle through the real
/// runtime: admission/identity binding, ordinary lifecycle, and the final
/// `Gone` — all through `ClaudeIngressMapper::map_and_publish`, never the
/// removed `ClaudeState` reducer.
#[tokio::test]
async fn top_level_lifecycle_reaches_the_shared_machine() {
    let (tx, adapter) = ClaudeAdapter::channel();
    let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    let handle = Box::new(adapter).run(event_tx);

    tx.send(start_envelope("sess-1", R1)).unwrap();
    tx.send(prompt_envelope("sess-1", "please fix the bug", R2))
        .unwrap();
    tx.send(pre_tool_envelope(
        "sess-1", "Bash", "t1", "{}", None, None, R3,
    ))
    .unwrap();
    tx.send(post_tool_envelope("sess-1", "Bash", "t1", None, R4))
        .unwrap();
    tx.send(stop_envelope("sess-1", "All tests passed.", None, R5))
        .unwrap();
    tx.send(end_envelope("sess-1", R6)).unwrap();
    drop(tx);

    let started = snapshot_of(&event_rx.recv().await.unwrap()).clone();
    assert_eq!(started.session_id, SessionId::new(KIND, "sess-1"));
    assert_eq!(started.project_id.as_path(), repo_root());
    assert_eq!(started.parent_id, None);
    assert_eq!(
        started.attention,
        AttentionState::Idle {
            last_update: Timestamp::from_epoch_millis(R1 as i64)
        }
    );
    assert_eq!(started.created_at, Timestamp::from_epoch_millis(R1 as i64));

    let prompted = snapshot_of(&event_rx.recv().await.unwrap()).clone();
    assert_running_at(
        prompted.attention,
        Timestamp::from_epoch_millis(R2 as i64),
        "the turn's display basis must be its own start time",
    );

    let tool_started = snapshot_of(&event_rx.recv().await.unwrap()).clone();
    assert_running_at(
        tool_started.attention,
        Timestamp::from_epoch_millis(R2 as i64),
        "an ordinary open tool does not change the turn's own display basis",
    );
    assert_eq!(
        tool_started.current_action.as_deref(),
        Some(crate::claude::action_line::render_action_line("Bash", "{}").as_str())
    );

    let tool_finished = snapshot_of(&event_rx.recv().await.unwrap()).clone();
    assert_running_at(
        tool_finished.attention,
        Timestamp::from_epoch_millis(R2 as i64),
        "a finished tool does not change the turn's own display basis",
    );

    let stopped = snapshot_of(&event_rx.recv().await.unwrap()).clone();
    // T19: badge identity; the carried liveness basis is pinned by the
    // machine's own attention tests (see `AttentionState`'s doc).
    let AttentionState::NeedsYou {
        kind, turn_ended, ..
    } = stopped.attention
    else {
        panic!("expected a needs-you badge, got {:?}", stopped.attention);
    };
    assert_eq!(kind, NeedsKind::Nudge);
    assert_eq!(turn_ended, Timestamp::from_epoch_millis(R5 as i64));
    assert_eq!(
        stopped.final_assistant_text.as_deref(),
        Some("All tests passed.")
    );

    let ended = event_rx.recv().await.unwrap();
    assert_eq!(ended, SessionEvent::Gone(SessionId::new(KIND, "sess-1")));

    assert_eq!(event_rx.recv().await, None, "adapter emits nothing else");
    handle.await.expect("adapter task must end cleanly");
}

/// Proves acceptance §1's child-identity binding: a subagent route is
/// admitted under its own key, carries `parent_id`, shares the top-level
/// session's project identity, and its own `SubagentStop` tombstones only
/// the child — never the parent.
#[tokio::test]
async fn subagent_route_binds_child_identity_and_shares_project() {
    let (tx, adapter) = ClaudeAdapter::channel();
    let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    let handle = Box::new(adapter).run(event_tx);

    tx.send(start_envelope("sess-1", R1)).unwrap();
    tx.send(subagent_start_envelope(
        "sess-1",
        "agent-a",
        Some("worker"),
        R2,
    ))
    .unwrap();
    tx.send(subagent_stop_envelope("sess-1", "agent-a", "found it", R3))
        .unwrap();
    drop(tx);

    let top = snapshot_of(&event_rx.recv().await.unwrap()).clone();
    assert_eq!(top.session_id, SessionId::new(KIND, "sess-1"));

    let child = snapshot_of(&event_rx.recv().await.unwrap()).clone();
    assert_eq!(child.session_id, SessionId::new(KIND, "sess-1:agent-a"));
    assert_eq!(child.parent_id, Some(SessionId::new(KIND, "sess-1")));
    assert_eq!(child.project_id, top.project_id);
    assert_eq!(
        child.wire_title.as_deref(),
        Some("worker"),
        "agent_type from SubagentStart becomes wire_title"
    );

    let gone = event_rx.recv().await.unwrap();
    assert_eq!(
        gone,
        SessionEvent::Gone(SessionId::new(KIND, "sess-1:agent-a")),
        "SubagentStop tombstones only the child"
    );

    assert_eq!(event_rx.recv().await, None);
    handle.await.expect("adapter task must end cleanly");
}

/// Proves acceptance §1's "successful question completion": an
/// `AskUserQuestion` `PreToolUse` opens a correlated human wait, and its
/// matching `PostToolUse` closes both the tool and the wait, returning to
/// `Running` — driven entirely by the shared reducer's one-wait/tool-finish
/// rule (`session_state::machine.rs`), not any Claude-private tracking.
#[tokio::test]
async fn ask_user_question_start_then_answer_round_trips_through_needs_you() {
    let (tx, adapter) = ClaudeAdapter::channel();
    let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    let handle = Box::new(adapter).run(event_tx);

    tx.send(start_envelope("sess-1", R1)).unwrap();
    tx.send(prompt_envelope("sess-1", "pick one", R2)).unwrap();
    tx.send(pre_tool_envelope(
        "sess-1",
        "AskUserQuestion",
        "t1",
        r#"{"questions":[{"question":"Which file?"}]}"#,
        None,
        Some("prompt-1"),
        R3,
    ))
    .unwrap();
    tx.send(post_tool_envelope(
        "sess-1",
        "AskUserQuestion",
        "t1",
        None,
        R4,
    ))
    .unwrap();
    drop(tx);

    let _started = event_rx.recv().await.unwrap();
    let _prompted = event_rx.recv().await.unwrap();

    let asked = snapshot_of(&event_rx.recv().await.unwrap()).clone();
    // T19: badge identity; the carried liveness basis is pinned by the
    // machine's own attention tests (see `AttentionState`'s doc).
    let AttentionState::NeedsYou {
        kind, turn_ended, ..
    } = asked.attention
    else {
        panic!("expected a needs-you badge, got {:?}", asked.attention);
    };
    assert_eq!(kind, NeedsKind::Question);
    assert_eq!(turn_ended, Timestamp::from_epoch_millis(R3 as i64));

    let answered = snapshot_of(&event_rx.recv().await.unwrap()).clone();
    assert_running_at(
        answered.attention,
        Timestamp::from_epoch_millis(R2 as i64),
        "the matching PostToolUse closes the tool and clears the correlated wait",
    );

    assert_eq!(event_rx.recv().await, None);
    handle.await.expect("adapter task must end cleanly");
}

/// The removed `ClaudeState` reducer reset its `Idle` basis to every
/// duplicate `SessionStart`'s own receipt time. The shared reducer's `Idle`
/// basis is `last_semantic_change_at` — a repeated, semantically identical
/// `SessionStart` is a no-op transition, so `Idle`'s basis stays at the
/// session's first receipt. A regression to the old reducer would make this
/// assertion fail (it would instead observe `R2`).
#[tokio::test]
async fn duplicate_session_start_does_not_reset_idle_basis_like_the_old_reducer_did() {
    let (tx, adapter) = ClaudeAdapter::channel();
    let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    let handle = Box::new(adapter).run(event_tx);

    tx.send(start_envelope("sess-1", R1)).unwrap();
    tx.send(start_envelope("sess-1", R2)).unwrap();
    drop(tx);

    let first = snapshot_of(&event_rx.recv().await.unwrap()).clone();
    let second = snapshot_of(&event_rx.recv().await.unwrap()).clone();

    assert_eq!(
        first.attention,
        AttentionState::Idle {
            last_update: Timestamp::from_epoch_millis(R1 as i64)
        }
    );
    assert_eq!(
        second.attention,
        AttentionState::Idle {
            last_update: Timestamp::from_epoch_millis(R1 as i64)
        },
        "an identical repeated SessionStart is a semantic no-op for the shared reducer"
    );
    assert_eq!(
        second.last_updated,
        Timestamp::from_epoch_millis(R2 as i64),
        "real-event freshness still advances on every accepted event"
    );

    handle.await.expect("adapter task must end cleanly");
}

/// Proves the 30-second heartbeat lane is wired to the same task-local
/// mapper/registry/publication state: an open turn is heartbeat-eligible
/// (`session_state::machine.rs`), so the runtime's own heartbeat branch must
/// eventually publish one synthetic complete snapshot without any further
/// input. This test waits up to two real `HEARTBEAT_INTERVAL` periods: the
/// adapter's polling cadence is anchored to task start, not to when a
/// session actually becomes eligible, so a session that becomes eligible a
/// hair after one polling tick is only guaranteed to be caught by the next
/// one, up to `2 * HEARTBEAT_INTERVAL` later. This cannot be sped up without
/// mocking `std::time::Instant`, which the sealed `session_state` module
/// does not support.
#[tokio::test]
async fn open_turn_heartbeats_through_the_adapter() {
    let (tx, adapter) = ClaudeAdapter::channel();
    let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    let handle = Box::new(adapter).run(event_tx);

    tx.send(start_envelope("sess-1", R1)).unwrap();
    tx.send(prompt_envelope("sess-1", "long running task", R2))
        .unwrap();

    let _started = event_rx.recv().await.unwrap();
    let prompted = snapshot_of(&event_rx.recv().await.unwrap()).clone();

    // Up to two polling periods (see the doc comment above) plus a margin
    // for wall-clock jitter from the hundreds of other tests this shares a
    // CI machine with.
    let heartbeat = tokio::time::timeout(Duration::from_secs(75), event_rx.recv())
        .await
        .expect("a heartbeat snapshot must publish within 75s of an eligible open turn")
        .expect("sink still open");
    let heartbeat = snapshot_of(&heartbeat).clone();
    assert_eq!(
        heartbeat.attention, prompted.attention,
        "a heartbeat republishes the complete current projection, unchanged \
         (including T01c's opaque liveness basis, not just turn_started)"
    );

    drop(tx);
    handle.await.expect("adapter task must end cleanly");
}
struct FixtureProbe;

impl ProcessProbe for FixtureProbe {
    fn probe(&self, identity: &ProcessIdentity) -> ProbeObservation {
        match identity {
            ProcessIdentity::Known { birth, .. } if birth == "alive" => ProbeObservation::Exists {
                birth: "alive".to_owned(),
            },
            ProcessIdentity::Known { birth, .. } if birth == "dead" => ProbeObservation::NoProcess,
            ProcessIdentity::Known { birth, .. } if birth == "recycled" => {
                ProbeObservation::Exists {
                    birth: "other".to_owned(),
                }
            }
            ProcessIdentity::Known { .. } => ProbeObservation::PermissionDenied,
            ProcessIdentity::Unknown { .. } => ProbeObservation::OtherError,
        }
    }
}

#[test]
fn darwin_probe_maps_errno_and_birth_sampling_conservatively() {
    assert_eq!(
        map_kill_result(KillZeroResult::Exists, Some("birth".to_owned())),
        ProbeObservation::Exists {
            birth: "birth".to_owned()
        }
    );
    assert_eq!(
        map_kill_result(KillZeroResult::Exists, None),
        ProbeObservation::ExitedBetweenReads
    );
    assert_eq!(
        map_kill_result(KillZeroResult::Errno(ESRCH), None),
        ProbeObservation::NoProcess
    );
    assert_eq!(
        map_kill_result(KillZeroResult::Errno(ESRCH), Some("reappeared".to_owned())),
        ProbeObservation::ExitedBetweenReads
    );
    assert_eq!(
        map_kill_result(KillZeroResult::Errno(EPERM), None),
        ProbeObservation::PermissionDenied
    );
    assert_eq!(
        map_kill_result(KillZeroResult::Errno(97), None),
        ProbeObservation::OtherError
    );
    assert_eq!(
        map_kill_result(KillZeroResult::OtherError, None),
        ProbeObservation::OtherError
    );
}

#[test]
fn process_probe_classes_are_mutually_exclusive_and_conservative() {
    let same = ProcessIdentity::known(42, "alive");
    assert_eq!(
        classify_process_probe(
            &same,
            false,
            &ProbeObservation::Exists {
                birth: "alive".to_owned()
            }
        ),
        ProcessProbeClass::PidAlive
    );
    assert_eq!(
        classify_process_probe(&same, false, &ProbeObservation::NoProcess),
        ProcessProbeClass::PidDead
    );
    assert_eq!(
        classify_process_probe(
            &same,
            false,
            &ProbeObservation::Exists {
                birth: "other".to_owned()
            }
        ),
        ProcessProbeClass::RecycledPid
    );
    for observation in [
        ProbeObservation::PermissionDenied,
        ProbeObservation::OtherError,
        ProbeObservation::ExitedBetweenReads,
    ] {
        assert_eq!(
            classify_process_probe(&same, false, &observation),
            ProcessProbeClass::Incomparable
        );
    }
    assert_eq!(
        classify_process_probe(&same, true, &ProbeObservation::NoProcess),
        ProcessProbeClass::Incomparable,
        "route identity changes during a probe cannot become a stale death claim"
    );
    assert_eq!(
        classify_process_probe(
            &ProcessIdentity::Unknown {
                reason: IdentityUnknownReason::UnsupportedParent
            },
            false,
            &ProbeObservation::NoProcess,
        ),
        ProcessProbeClass::Incomparable
    );
}

#[test]
fn checker_cross_product_coverage_fixture_is_explicit() {
    let routes = vec![
        ProbeRoute {
            native: NativeRoute {
                session_id: "alive".to_owned(),
                agent_id: None,
            },
            identity: ProcessIdentity::known(1, "alive"),
            identity_changed: false,
            lease: RawLeaseCategory::AttentionBearing,
        },
        ProbeRoute {
            native: NativeRoute {
                session_id: "dead".to_owned(),
                agent_id: None,
            },
            identity: ProcessIdentity::known(2, "dead"),
            identity_changed: false,
            lease: RawLeaseCategory::AttentionBearing,
        },
        ProbeRoute {
            native: NativeRoute {
                session_id: "recycled".to_owned(),
                agent_id: Some("child".to_owned()),
            },
            identity: ProcessIdentity::known(3, "recycled"),
            identity_changed: false,
            lease: RawLeaseCategory::ExpiredOrStale,
        },
        ProbeRoute {
            native: NativeRoute {
                session_id: "recycled-attention".to_owned(),
                agent_id: None,
            },
            identity: ProcessIdentity::known(4, "recycled"),
            identity_changed: false,
            lease: RawLeaseCategory::AttentionBearing,
        },
        ProbeRoute {
            native: NativeRoute {
                session_id: "alive-expired".to_owned(),
                agent_id: None,
            },
            identity: ProcessIdentity::known(5, "alive"),
            identity_changed: false,
            lease: RawLeaseCategory::ExpiredOrStale,
        },
        ProbeRoute {
            native: NativeRoute {
                session_id: "unknown".to_owned(),
                agent_id: None,
            },
            identity: ProcessIdentity::Unknown {
                reason: IdentityUnknownReason::UnsupportedParent,
            },
            identity_changed: false,
            lease: RawLeaseCategory::Unknown,
        },
    ];
    let before = routes.clone();
    let mut coverage = CheckerCoverage::default();
    let mut stderr = Vec::new();
    run_checker_pass(&routes, &FixtureProbe, &mut coverage, &mut stderr);
    coverage.log_summary_to(&mut stderr);
    assert_eq!(routes, before, "checker must not mutate route fixtures");
    assert_eq!(coverage.cells.values().sum::<u64>(), 6);
    assert_eq!(coverage.safety_findings, 1);
    assert_eq!(coverage.recycled_safety_findings, 1);
    assert_eq!(coverage.alive_expired_or_stale, 1);
    let output = String::from_utf8(stderr).unwrap();
    assert!(output.contains("PID_DEAD_WHILE_ATTENTION_BEARING=1"));
    assert!(output.contains("RECYCLED_PID_WHILE_ATTENTION_BEARING=1"));
    assert!(output
        .contains("probe=RECYCLED_PID lease=expired_or_stale count=1 disposition=RECORDED_ONLY"));
    assert!(output
        .contains("probe=RECYCLED_PID lease=attention_bearing count=1 disposition=BLOCKS_T17"));
    assert!(output.contains("probe=INCOMPARABLE lease=unknown count=1"));

    let empty = CheckerCoverage::default();
    let mut empty_output = Vec::new();
    empty.log_summary_to(&mut empty_output);
    assert_eq!(empty.safety_findings, 0);
    assert_eq!(empty.recycled_safety_findings, 0);
    assert!(
        empty.cells.is_empty(),
        "zero findings without cells is not coverage"
    );
    assert!(!String::from_utf8(empty_output)
        .unwrap()
        .contains("PID_DEAD_WHILE_ATTENTION_BEARING=1"));
}

#[test]
fn checker_pass_does_not_mutate_real_adapter_or_publication_state() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    let mut project_cache = ProjectIdentityCache::new(GitDirResolver);
    let mut bindings = HashMap::new();
    let identity = ProcessIdentity::known(42, "alive");
    let start = envelope_with_identity(
        "checker-state",
        ClaudeEvent::SessionStart {
            source: None,
            transcript_path: None,
        },
        R1,
        identity,
    );
    assert!(ensure_route(
        &mut mapper,
        &mut registry,
        &mut project_cache,
        &mut bindings,
        &start
    ));
    let mut shell = PublicationShell::new(NullSink);
    let mut published = Vec::new();
    let mut enqueue = |event: SessionEvent| {
        published.push(event);
        Ok(())
    };
    mapper
        .map_and_publish(
            &mut registry,
            &mut shell,
            &start,
            std::time::Instant::now(),
            &mut enqueue,
        )
        .expect("state fixture must publish");

    let routes = probe_routes(&mapper, &registry, &bindings);
    let mapper_before = format!("{mapper:?}");
    let registry_before = format!("{registry:?}");
    let shell_before = format!("{shell:?}");
    let bindings_before = bindings.clone();
    let published_before = published.clone();
    let routes_before = routes.clone();
    let mut coverage = CheckerCoverage::default();
    let mut stderr = Vec::new();
    run_checker_pass(&routes, &FixtureProbe, &mut coverage, &mut stderr);

    assert_eq!(format!("{mapper:?}"), mapper_before);
    assert_eq!(format!("{registry:?}"), registry_before);
    assert_eq!(format!("{shell:?}"), shell_before);
    assert_eq!(bindings, bindings_before);
    assert_eq!(published, published_before);
    assert_eq!(routes, routes_before);
    assert_eq!(coverage.cells.values().sum::<u64>(), routes.len() as u64);
}
#[test]
fn route_identity_binding_is_isolated_and_contradictions_are_incomparable() {
    let mut mapper = ClaudeIngressMapper::new();
    let mut registry = SessionRegistry::new();
    let mut project_cache = ProjectIdentityCache::new(GitDirResolver);
    let mut bindings = HashMap::new();
    let parent_identity = ProcessIdentity::known(10, "parent");
    let child_identity = ProcessIdentity::known(11, "child");

    let parent = envelope_with_identity(
        "session",
        ClaudeEvent::SessionStart {
            source: None,
            transcript_path: None,
        },
        R1,
        parent_identity.clone(),
    );
    assert!(ensure_route(
        &mut mapper,
        &mut registry,
        &mut project_cache,
        &mut bindings,
        &parent
    ));
    let child = envelope_with_identity(
        "session",
        ClaudeEvent::SubagentStart {
            agent_id: "worker".to_owned(),
            agent_type: None,
            agent_prompt: None,
            transcript_path: None,
        },
        R2,
        child_identity.clone(),
    );
    assert!(ensure_route(
        &mut mapper,
        &mut registry,
        &mut project_cache,
        &mut bindings,
        &child
    ));

    let contradictory = envelope_with_identity(
        "session",
        ClaudeEvent::SessionStart {
            source: None,
            transcript_path: None,
        },
        R3,
        ProcessIdentity::known(99, "recycled"),
    );
    assert!(ensure_route(
        &mut mapper,
        &mut registry,
        &mut project_cache,
        &mut bindings,
        &contradictory
    ));
    assert_eq!(
        bindings
            .get(&NativeRoute {
                session_id: "session".to_owned(),
                agent_id: None,
            })
            .map(|(_, changed)| *changed),
        Some(true)
    );
    assert_eq!(
        bindings
            .get(&NativeRoute {
                session_id: "session".to_owned(),
                agent_id: Some("worker".to_owned()),
            })
            .map(|(identity, changed)| (identity.clone(), *changed)),
        Some((child_identity, false))
    );
    let routes = probe_routes(&mapper, &registry, &bindings);
    assert_eq!(routes.len(), 2);
    assert!(routes
        .iter()
        .any(|route| route.native.agent_id.is_none() && route.identity_changed));
    assert!(routes.iter().any(|route| {
        route.native.agent_id.as_deref() == Some("worker")
            && !route.identity_changed
            && route.identity == ProcessIdentity::known(11, "child")
    }));
    assert_eq!(parent_identity, ProcessIdentity::known(10, "parent"));
}
