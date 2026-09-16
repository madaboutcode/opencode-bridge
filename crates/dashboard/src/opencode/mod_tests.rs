//! Shared-machine runtime coverage (T08). These tests drive the real
//! runtime helpers (`admit_route`, `commit_and_signal`, `run_heartbeat_loop`)
//! against the sealed T06 `OpenCodeIngressMapper` and shared
//! `session_state` registry/publication seam. The detail-refresh regression
//! below also drives `handle_sse_frame_inner` through a controlled local HTTP
//! fixture, so the real Client and REST ordering are covered without an
//! external OpenCode service.

use super::*;
use crate::health::{derive_opencode, health_channel, OpencodeState, SWEEP_FRESH};
use crate::project_identity::{DirResolver, GitDirResolver};
use crate::shell::{reclassify::reclassify, window::Window};
use crate::snapshot::{AttentionState, SessionId};
use opencode_client::opencode::Tokens;
use opencode_client::{SessionLocation, SessionTime};
use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

fn dir() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .to_string_lossy()
        .to_string()
}

fn repo_root() -> std::path::PathBuf {
    GitDirResolver
        .resolve(Path::new(env!("CARGO_MANIFEST_DIR")))
        .expect("resolve manifest dir")
}

fn info(
    id: &str,
    outcome: Option<&str>,
    idle: Option<i64>,
    updated: i64,
    created: i64,
) -> SessionInfo {
    SessionInfo {
        id: id.to_string(),
        outcome: outcome.map(str::to_string),
        time: SessionTime {
            created,
            updated,
            idle,
        },
        cost: 0.0,
        tokens: Tokens::default(),
        title: Some("title".to_string()),
        model: None,
        location: Some(SessionLocation { directory: dir() }),
        project_id: None,
        subpath: None,
        parent_id: None,
    }
}

fn wire_info(session: &SessionInfo) -> serde_json::Value {
    serde_json::json!({
        "id": session.id,
        "outcome": session.outcome,
        "time": {
            "created": session.time.created,
            "updated": session.time.updated,
            "idle": session.time.idle,
        },
        "cost": session.cost,
        "tokens": session.tokens,
        "title": session.title,
        "model": session.model,
        "location": session.location.as_ref().map(|location| {
            serde_json::json!({"directory": location.directory})
        }),
        "projectID": session.project_id,
        "subpath": session.subpath,
        "parentID": session.parent_id,
    })
}

fn event(session: &str, seq: i64, kind: &str) -> opencode_client::sse::Event {
    opencode_client::sse::Event {
        kind: kind.to_string(),
        session_id: Some(session.to_string()),
        seq: Some(seq),
        data: serde_json::json!({"data": {"sessionID": session}}),
    }
}

async fn controlled_detail_server(
    stale: SessionInfo,
    fresh: SessionInfo,
) -> (
    String,
    oneshot::Receiver<()>,
    oneshot::Sender<()>,
    tokio::task::JoinHandle<()>,
) {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind fixture");
    let address = listener.local_addr().expect("fixture address");
    let (reached_tx, reached_rx) = oneshot::channel();
    let (release_tx, release_rx) = oneshot::channel();
    let first = Arc::new(AtomicBool::new(true));
    let reached_tx = Arc::new(std::sync::Mutex::new(Some(reached_tx)));
    let release_rx = Arc::new(std::sync::Mutex::new(Some(release_rx)));
    let task = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let stale = stale.clone();
            let fresh = fresh.clone();
            let first = Arc::clone(&first);
            let reached_tx = Arc::clone(&reached_tx);
            let release_rx = Arc::clone(&release_rx);
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut buffer = [0_u8; 1024];
                while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                    let Ok(read) = stream.read(&mut buffer).await else {
                        return;
                    };
                    if read == 0 {
                        return;
                    }
                    request.extend_from_slice(&buffer[..read]);
                }
                let path = String::from_utf8_lossy(&request)
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("")
                    .to_string();
                let is_first_detail = path == "/api/session/ses_1"
                    && first
                        .compare_exchange(true, false, Ordering::SeqCst, Ordering::SeqCst)
                        .is_ok();
                if is_first_detail {
                    reached_tx
                        .lock()
                        .unwrap()
                        .take()
                        .expect("single blocked detail")
                        .send(())
                        .expect("test still waiting for blocked detail");
                    let receiver = release_rx.lock().unwrap().take().expect("single release");
                    receiver.await.expect("release detail");
                }
                let body = match path.as_str() {
                    "/api/session/ses_1" => {
                        serde_json::json!({
                            "data": wire_info(if is_first_detail { &stale } else { &fresh })
                        })
                    }
                    "/api/session/ses_1/message" => serde_json::json!({"data": []}),
                    "/api/session/ses_1/permission" => serde_json::json!({"data": []}),
                    _ => serde_json::json!({"data": []}),
                };
                let body = body.to_string();
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(), body
                );
                let _ = stream.write_all(response.as_bytes()).await;
            });
        }
    });
    (
        format!("http://{address}/api"),
        reached_rx,
        release_tx,
        task,
    )
}

/// The detail request started by the first live turn must not be allowed to
/// close a newer live turn merely because its response arrives later.
#[tokio::test]
async fn stale_detail_response_cannot_close_newer_live_turn() {
    let stale = info("ses_1", Some("success"), Some(10), 10, 1);
    let fresh = info("ses_1", None, None, 20, 1);
    let (base_url, reached, release, server) = controlled_detail_server(stale, fresh).await;
    let client = Arc::new(Client::new(
        "opencode2".to_string(),
        opencode_client::Creds {
            base_url,
            username: "u".to_string(),
            password: "p".to_string(),
        },
    ));
    let shared = Arc::new(Shared::new());
    let (sink, mut events) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();

    {
        let mut runtime = shared.lock();
        assert!(admit_route(
            &mut runtime,
            "ses_1",
            &info("ses_1", None, None, 1, 1),
            false
        ));
    }

    let first_event = event("ses_1", 1, "session.execution.started");
    let first_client = Arc::clone(&client);
    let first_shared = Arc::clone(&shared);
    let first_sink = sink.clone();
    let first = tokio::spawn(async move {
        handle_sse_frame_inner(&first_client, &first_shared, &first_event, &first_sink).await
    });
    tokio::time::timeout(std::time::Duration::from_secs(2), reached)
        .await
        .expect("timed out waiting for the fixture to receive the original detail request")
        .expect("fixture dropped the original detail handshake");

    // These are newer live boundaries, and must commit while the original
    // detail request is still in flight.
    handle_sse_frame_inner(
        &client,
        &shared,
        &event("ses_1", 2, "session.execution.succeeded"),
        &sink,
    )
    .await;
    handle_sse_frame_inner(
        &client,
        &shared,
        &event("ses_1", 3, "session.execution.started"),
        &sink,
    )
    .await;

    release.send(()).expect("release original detail request");
    tokio::time::timeout(std::time::Duration::from_secs(2), first)
        .await
        .expect("timed out waiting for the original SSE handler after releasing detail")
        .expect("original SSE handler panicked");

    let mut latest_snapshot = None;
    while let Ok(event) = events.try_recv() {
        if let SessionEvent::Snapshot(snapshot) = event {
            latest_snapshot = Some(snapshot);
        }
    }
    let snapshot = latest_snapshot.expect("final published snapshot");
    assert!(
        matches!(snapshot.attention, AttentionState::Running { .. }),
        "newer live turn must remain visibly running: {:?}",
        snapshot.attention
    );

    let runtime = shared.lock();
    let key = runtime.mapper.key_for_native("ses_1").expect("bound route");
    assert!(
        runtime.registry.heartbeat_eligible(key),
        "stale REST detail must not close the newer live turn"
    );
    server.abort();
}

#[test]
fn kind_is_opencode() {
    let creds = opencode_client::Creds {
        base_url: "http://127.0.0.1:0/api".to_string(),
        username: "u".to_string(),
        password: "p".to_string(),
    };
    let adapter = OpencodeAdapter::new(Client::new("opencode2".to_string(), creds));
    assert_eq!(adapter.kind(), KIND);
}

#[test]
fn successful_sweep_while_reconnecting_derives_reconnecting() {
    let (opencode, _, receiver) = health_channel();
    let now = Instant::now();

    opencode.note_sweep_ok(now - SWEEP_FRESH);
    opencode.set_reconnecting(true);

    assert_eq!(
        derive_opencode(&receiver.borrow(), now),
        OpencodeState::SseReconnecting
    );
}

/// Proves acceptance §2: a route this runtime hasn't seen yet is admitted
/// and bound — with resolved project identity — before its first
/// observation is mapped, and that observation publishes through the one
/// serialized `publish_output` handoff.
#[tokio::test]
async fn admit_route_then_sweep_observation_publishes_first_snapshot() {
    let shared = Shared::new();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    let running = info("ses_1", None, None, 1_000, 1_000);
    let observed_at = Timestamp::now();

    let stopped = {
        let mut runtime = shared.lock();
        assert!(admit_route(&mut runtime, "ses_1", &running, false));
        let token = runtime.mapper.begin_sweep();
        let output = runtime.mapper.map_rest_observation(RestObservation::Sweep {
            token,
            sessions: Ok(vec![running.clone()]),
            messages: HashMap::new(),
            observed_at,
            limit: 500,
            cursor: None,
        });
        commit_and_signal(&shared, &mut runtime, &output, &tx)
    };
    assert!(!stopped);

    let event = rx.recv().await.expect("first observation publishes");
    let SessionEvent::Snapshot(snapshot) = event else {
        panic!("expected a snapshot");
    };
    assert_eq!(snapshot.session_id, SessionId::new(KIND, "ses_1"));
    assert_eq!(snapshot.project_id.as_path(), repo_root());
    assert_eq!(
        snapshot.last_updated,
        Timestamp::from_epoch_millis(running.time.updated),
        "cold-start publication must preserve OpenCode's source activity time"
    );
    let classified = reclassify(
        vec![*snapshot],
        Timestamp::from_epoch_millis(running.time.updated + 16 * 60_000),
        Window::Minutes(15),
    );
    assert!(
        matches!(classified[0].attention, AttentionState::Idle { .. }),
        "an old session must be outside W immediately after cold-start reconciliation"
    );
}

/// Proves acceptance §4: a closed sink is a typed stop condition — the
/// runtime records it and signals every other task sharing this `Shared`
/// (`Shared::stop`) instead of silently continuing.
#[tokio::test]
async fn sink_closed_stops_the_runtime_and_signals_shared_stop() {
    let shared = Shared::new();
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    drop(rx);

    let running = info("ses_1", None, None, 1_000, 1_000);
    let stopped = {
        let mut runtime = shared.lock();
        assert!(admit_route(&mut runtime, "ses_1", &running, false));
        let token = runtime.mapper.begin_sweep();
        let output = runtime.mapper.map_rest_observation(RestObservation::Sweep {
            token,
            sessions: Ok(vec![running.clone()]),
            messages: HashMap::new(),
            observed_at: Timestamp::now(),
            limit: 500,
            cursor: None,
        });
        let stopped = commit_and_signal(&shared, &mut runtime, &output, &tx);
        assert!(runtime.stopped);
        stopped
    };
    assert!(stopped);
    assert!(
        *shared.stop.subscribe().borrow(),
        "the stop signal must be observable to any task subscribing after the fact"
    );
}

/// Proves acceptance §2's quarantine re-admission: a native route the mapper
/// has proven current again after a tombstone is re-admitted only with a
/// fresh `SessionKey`, and the retired key never resurfaces.
#[test]
fn admit_route_completes_a_rest_proven_re_admission_with_a_fresh_key() {
    let mut runtime = Runtime::new();
    let first = info("ses_1", Some("success"), Some(500), 500, 100);
    assert!(admit_route(&mut runtime, "ses_1", &first, false));
    let old_key = runtime.mapper.key_for_native("ses_1").expect("bound");

    // Compute (but do not commit) a sweep that no longer lists ses_1: this
    // marks the fence entry tombstoned without removing it, modeling the
    // window between a tombstone decision and its own `publish_output`
    // commit that a concurrent detail response could observe. Completeness
    // (`opencode::mapper::map_sweep`'s `complete = sessions.len() < limit`,
    // T09) is proven here by returning strictly fewer sessions than the
    // requested page size — an empty list against `limit: 1` — not by any
    // `cursor` value, which the completeness predicate does not consult.
    let sweep_token = runtime.mapper.begin_sweep();
    let tombstoning = runtime.mapper.map_rest_observation(RestObservation::Sweep {
        token: sweep_token,
        sessions: Ok(vec![]),
        messages: HashMap::new(),
        observed_at: Timestamp::now(),
        limit: 1,
        cursor: None,
    });
    assert_eq!(tombstoning.tombstones.len(), 1);

    let detail_refresh = runtime
        .mapper
        .begin_detail_refresh("ses_1")
        .expect("still bound while quarantined");
    let second = info("ses_1", Some("success"), Some(700), 700, 100);
    let re_admission_output = runtime
        .mapper
        .map_rest_observation(RestObservation::Detail {
            native_id: "ses_1".to_string(),
            token: detail_refresh.token,
            info: Ok(second.clone()),
            messages: MessageFetch::NotRequested,
            observed_at: Timestamp::now(),
        });
    assert_eq!(re_admission_output.re_admissions.len(), 1);

    assert!(admit_route(&mut runtime, "ses_1", &second, true));
    let new_key = runtime.mapper.key_for_native("ses_1").expect("re-admitted");
    assert_ne!(old_key, new_key, "re-admission must bind a fresh key");
}

/// A REST-only open observation is not proof that an old incomplete session
/// is executing now. It publishes with source freshness but acquires no
/// synthetic heartbeat lease; otherwise the first heartbeat would resurrect
/// it forever after W correctly hid the cold-start snapshot.
#[tokio::test]
async fn rest_observed_open_turn_does_not_acquire_a_heartbeat_lease() {
    let shared = Shared::new();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();

    let running = info("ses_1", None, None, 1_000, 1_000);
    let observed_at = Timestamp::now();
    {
        let mut runtime = shared.lock();
        assert!(admit_route(&mut runtime, "ses_1", &running, false));
        let token = runtime.mapper.begin_sweep();
        let output = runtime.mapper.map_rest_observation(RestObservation::Sweep {
            token,
            sessions: Ok(vec![running.clone()]),
            messages: HashMap::new(),
            observed_at,
            limit: 500,
            cursor: None,
        });
        assert!(!commit_and_signal(&shared, &mut runtime, &output, &tx));
        let key = runtime.mapper.key_for_native("ses_1").expect("bound route");
        assert!(
            !runtime.registry.heartbeat_eligible(key),
            "OpenNow from REST must not create an event-evidenced lease"
        );
    }
    let first = rx.recv().await.expect("first observation publishes");
    let SessionEvent::Snapshot(snapshot) = first else {
        panic!("expected a heartbeat snapshot");
    };
    assert_eq!(
        snapshot.last_updated,
        Timestamp::from_epoch_millis(running.time.updated)
    );
}
