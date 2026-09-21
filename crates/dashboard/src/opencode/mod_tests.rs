//! Shared-machine runtime coverage (T08). These tests drive the real
//! runtime helpers (`admit_route`, `commit_and_signal`, the resync path,
//! the divergence checker and the permission backstop) against the sealed
//! T06 `OpenCodeIngressMapper` and shared `session_state`
//! registry/publication seam. The detail-refresh regression below also
//! drives `handle_sse_frame_inner` through a controlled local HTTP fixture,
//! so the real Client and REST ordering are covered without an external
//! OpenCode service.

use super::*;
use crate::health::{derive_opencode, health_channel, OpencodeState};
use crate::project_identity::{DirResolver, GitDirResolver};
use crate::session_state::events::{
    AttentionDetail, CanonicalEvent, CanonicalEventKind, EventCause, ToolBehavior, ToolId,
};
use crate::shell::{reclassify::reclassify, window::Window};
use crate::snapshot::{AttentionState, NeedsKind, ObservationStatus, SessionId};
use opencode_client::opencode::Tokens;
use opencode_client::{Message, MessagePart, MessageTime, SessionLocation, SessionTime};
use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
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

/// A finished turn's message pair, mirroring `mapper_tests.rs`'s identical
/// fixture: T10 reads `finish` on the newest (assistant) message to decide a
/// turn is done, so this must carry it for a resync fixture to read back as
/// closed rather than still running.
fn finished_messages(text: &str) -> Vec<Message> {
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

/// A single still-streaming assistant message (no `finish`, no `error`): the
/// one wire reading `latest_turn_evidence` attests as an open turn (T19 v3
/// Rule 1).
fn unfinished_messages() -> Vec<Message> {
    vec![Message {
        kind: "assistant".to_string(),
        time: MessageTime { created: 2 },
        content: vec![MessagePart {
            kind: "text".to_string(),
            text: Some("working".to_string()),
        }],
        error: None,
        finish: None,
    }]
}

/// A lone newest `user` message: the wire says nothing about whether a turn is
/// running for an outstanding request, so `latest_turn_evidence` reads it as
/// `NonAssistantMessage` and it attests nothing.
fn user_only_messages() -> Vec<Message> {
    vec![Message {
        kind: "user".to_string(),
        time: MessageTime { created: 2 },
        content: vec![MessagePart {
            kind: "text".to_string(),
            text: Some("choose".to_string()),
        }],
        error: None,
        finish: None,
    }]
}

fn wire_messages(messages: &[Message]) -> serde_json::Value {
    serde_json::json!(messages
        .iter()
        .map(|m| serde_json::json!({
            "type": m.kind,
            "time": {"created": m.time.created},
            "content": m.content.iter().map(|p| serde_json::json!({
                "type": p.kind,
                "text": p.text,
            })).collect::<Vec<_>>(),
            "finish": m.finish,
        }))
        .collect::<Vec<_>>())
}

/// Serves a fixed JSON body for each exact request path — for
/// `run_reconnect_resync` tests, where no blocking/racing behavior is
/// needed (contrast `controlled_detail_server` and
/// `reconnect_ordering_fixture` below, which both need one).
async fn static_json_server(
    routes: HashMap<String, serde_json::Value>,
) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind fixture");
    let address = listener.local_addr().expect("fixture address");
    let routes = Arc::new(routes);
    let task = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let routes = Arc::clone(&routes);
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
                let body = routes
                    .get(&path)
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!({"data": []}));
                let body = body.to_string();
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(), body
                );
                let _ = stream.write_all(response.as_bytes()).await;
            });
        }
    });
    (format!("http://{address}/api"), task)
}

/// T19: like `static_json_server`, but counts requests to one exact path and
/// serves an empty `data` list for every other path. Lets a test assert that
/// a timer-driven lane really ran (so its silence proves something) without
/// conflating the requests of the other lanes sharing the same client.
async fn counting_json_server(
    routes: HashMap<String, serde_json::Value>,
    counted_path: &str,
) -> (String, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind fixture");
    let address = listener.local_addr().expect("fixture address");
    let routes = Arc::new(routes);
    let counted_path = counted_path.to_string();
    let calls = Arc::new(AtomicUsize::new(0));
    let task_calls = Arc::clone(&calls);
    let task = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let routes = Arc::clone(&routes);
            let counted_path = counted_path.clone();
            let task_calls = Arc::clone(&task_calls);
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
                if path == counted_path {
                    task_calls.fetch_add(1, Ordering::SeqCst);
                }
                let body = routes
                    .get(&path)
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!({"data": []}));
                let body = body.to_string();
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(), body
                );
                let _ = stream.write_all(response.as_bytes()).await;
            });
        }
    });
    (format!("http://{address}/api"), calls, task)
}

async fn blocked_checker_fixture(
    session: SessionInfo,
    messages: Vec<Message>,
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
    let reached_tx = Arc::new(std::sync::Mutex::new(Some(reached_tx)));
    let release_rx = Arc::new(std::sync::Mutex::new(Some(release_rx)));
    let body = Arc::new(wire_messages(&messages));
    let task = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let session = session.clone();
            let reached_tx = Arc::clone(&reached_tx);
            let release_rx = Arc::clone(&release_rx);
            let body = Arc::clone(&body);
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
                if path == format!("/api/session/{}/message?limit=1", session.id) {
                    reached_tx
                        .lock()
                        .unwrap()
                        .take()
                        .expect("single blocked checker probe")
                        .send(())
                        .expect("test still waiting for checker probe");
                    let receiver = release_rx
                        .lock()
                        .unwrap()
                        .take()
                        .expect("single checker release");
                    receiver.await.expect("release checker probe");
                }
                let response_body = if path == "/api/session?limit=500" {
                    serde_json::json!({"data": [wire_info(&session)]})
                } else if path == format!("/api/session/{}/message?limit=1", session.id) {
                    serde_json::json!({"data": (*body).clone()})
                } else {
                    serde_json::json!({"data": []})
                };
                let response_body = response_body.to_string();
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    response_body.len(),
                    response_body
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

async fn failed_list_fixture() -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind fixture");
    let address = listener.local_addr().expect("fixture address");
    let task = tokio::spawn(async move {
        let Ok((mut stream, _)) = listener.accept().await else {
            return;
        };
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
        let response =
            "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        let _ = stream.write_all(response.as_bytes()).await;
    });
    (format!("http://{address}/api"), task)
}

async fn checker_gate_fixture() -> (String, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind fixture");
    let address = listener.local_addr().expect("fixture address");
    let calls = Arc::new(AtomicUsize::new(0));
    let task_calls = Arc::clone(&calls);
    let task = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let task_calls = Arc::clone(&task_calls);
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
                task_calls.fetch_add(1, Ordering::SeqCst);
                let body = r#"{"data":[]}"#;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes()).await;
            });
        }
    });
    (format!("http://{address}/api"), calls, task)
}
fn checker_client(base_url: &str) -> Arc<Client> {
    Arc::new(Client::new(
        "opencode2".to_string(),
        opencode_client::Creds {
            base_url: base_url.to_string(),
            username: "u".to_string(),
            password: "p".to_string(),
        },
    ))
}

fn seed_checker_route(
    shared: &Shared,
    native_id: &str,
    session: &SessionInfo,
    messages: MessageFetch,
    sink: &UnboundedSender<SessionEvent>,
) {
    let mut runtime = shared.lock();
    assert!(admit_route(&mut runtime, native_id, session, false));
    let output = runtime
        .mapper
        .resync_session(native_id, session, &messages, Timestamp::now());
    assert!(!commit_and_signal(shared, &mut runtime, &output, sink));
}

fn mark_checker_unknown(shared: &Shared, native_id: &str, sink: &UnboundedSender<SessionEvent>) {
    let mut runtime = shared.lock();
    let refresh = runtime
        .mapper
        .begin_detail_refresh(native_id)
        .expect("known route detail refresh");
    let output = runtime
        .mapper
        .map_rest_observation(RestObservation::Detail {
            native_id: native_id.to_string(),
            token: refresh.token,
            info: Err(RestFailure::Transport),
            messages: MessageFetch::NotRequested,
            observed_at: Timestamp::now(),
        });
    assert!(!commit_and_signal(shared, &mut runtime, &output, sink));
}

/// Serves `/api/session?limit=500` (the reconnect enumeration call), blocks
/// its first successful response on a gate, and counts every `/api/event`
/// request. With `fail_first_list`, one failed list attempt precedes the
/// blocked successful retry. The SSE endpoint closes immediately so the real
/// loop reaches reconnect without a synthetic control path.
async fn reconnect_ordering_fixture(
    sessions_body: serde_json::Value,
    fail_first_list: bool,
) -> (
    String,
    oneshot::Receiver<()>,
    oneshot::Sender<()>,
    Arc<AtomicUsize>,
    tokio::task::JoinHandle<()>,
) {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind fixture");
    let address = listener.local_addr().expect("fixture address");
    let (reached_tx, reached_rx) = oneshot::channel();
    let reached_tx = Arc::new(std::sync::Mutex::new(Some(reached_tx)));
    let (release_tx, release_rx) = oneshot::channel();
    let release_rx = Arc::new(std::sync::Mutex::new(Some(release_rx)));
    let session_calls = Arc::new(AtomicUsize::new(0));
    let sse_hits = Arc::new(AtomicUsize::new(0));
    let task = {
        let sse_hits = Arc::clone(&sse_hits);
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let reached_tx = Arc::clone(&reached_tx);
                let release_rx = Arc::clone(&release_rx);
                let session_calls = Arc::clone(&session_calls);
                let sse_hits = Arc::clone(&sse_hits);
                let sessions_body = sessions_body.clone();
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
                    if path == "/api/event" {
                        sse_hits.fetch_add(1, Ordering::SeqCst);
                        let response = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
                        let _ = stream.write_all(response.as_bytes()).await;
                        return;
                    }
                    if path == "/api/session?limit=500" {
                        let call = session_calls.fetch_add(1, Ordering::SeqCst);
                        if fail_first_list && call == 0 {
                            let response = "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                            let _ = stream.write_all(response.as_bytes()).await;
                            return;
                        }
                        let blocking_call = usize::from(fail_first_list);
                        if call == blocking_call {
                            reached_tx
                                .lock()
                                .unwrap()
                                .take()
                                .expect("single blocked resync")
                                .send(())
                                .expect("test still waiting for the resync handshake");
                            let receiver =
                                release_rx.lock().unwrap().take().expect("single release");
                            receiver.await.expect("release the blocked resync");
                        }
                        let body = sessions_body.to_string();
                        let response = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(), body
                        );
                        let _ = stream.write_all(response.as_bytes()).await;
                        return;
                    }
                    let body = serde_json::json!({"data": []}).to_string();
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(), body
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                });
            }
        })
    };
    (
        format!("http://{address}/api"),
        reached_rx,
        release_tx,
        sse_hits,
        task,
    )
}

/// Serves a reconnect list with one healthy and one selectively failing
/// message endpoint. `bad_mode`: 0 returns persistent 500s, 1 blocks the
/// first failing probe until `release_bad`, and 2 returns the supplied
/// successful message body.
async fn selective_resync_fixture(
    sessions_body: serde_json::Value,
    healthy_messages: serde_json::Value,
    failed_messages: serde_json::Value,
) -> (
    String,
    Arc<AtomicUsize>,
    Arc<AtomicUsize>,
    oneshot::Receiver<()>,
    oneshot::Sender<()>,
    Arc<AtomicUsize>,
    tokio::task::JoinHandle<()>,
) {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind fixture");
    let address = listener.local_addr().expect("fixture address");
    let (reached_tx, reached_rx) = oneshot::channel();
    let reached_tx = Arc::new(std::sync::Mutex::new(Some(reached_tx)));
    let (release_tx, release_rx) = oneshot::channel();
    let release_rx = Arc::new(std::sync::Mutex::new(Some(release_rx)));
    let sse_hits = Arc::new(AtomicUsize::new(0));
    let bad_calls = Arc::new(AtomicUsize::new(0));
    let bad_mode = Arc::new(AtomicUsize::new(0));
    let task = {
        let sse_hits = Arc::clone(&sse_hits);
        let bad_calls = Arc::clone(&bad_calls);
        let bad_mode = Arc::clone(&bad_mode);
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let sessions_body = sessions_body.clone();
                let healthy_messages = healthy_messages.clone();
                let failed_messages = failed_messages.clone();
                let reached_tx = Arc::clone(&reached_tx);
                let release_rx = Arc::clone(&release_rx);
                let sse_hits = Arc::clone(&sse_hits);
                let bad_calls = Arc::clone(&bad_calls);
                let bad_mode = Arc::clone(&bad_mode);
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
                    if path == "/api/event" {
                        sse_hits.fetch_add(1, Ordering::SeqCst);
                        let response = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
                        let _ = stream.write_all(response.as_bytes()).await;
                        return;
                    }
                    let (status, body) = if path == "/api/session?limit=500" {
                        ("200 OK", sessions_body)
                    } else if path.starts_with("/api/session/good/message") {
                        ("200 OK", healthy_messages)
                    } else if path.contains("bad/message") {
                        let call = bad_calls.fetch_add(1, Ordering::SeqCst);
                        if call == 0 && bad_mode.load(Ordering::SeqCst) == 1 {
                            reached_tx
                                .lock()
                                .unwrap()
                                .take()
                                .expect("single blocked failing probe")
                                .send(())
                                .expect("race test still waiting for failing probe");
                            let receiver =
                                release_rx.lock().unwrap().take().expect("single release");
                            receiver.await.expect("release failing probe");
                        }
                        if bad_mode.load(Ordering::SeqCst) == 2 {
                            ("200 OK", failed_messages)
                        } else {
                            ("500 Internal Server Error", serde_json::json!({"data": []}))
                        }
                    } else {
                        ("200 OK", serde_json::json!({"data": []}))
                    };
                    let body = body.to_string();
                    let response = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(), body
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                });
            }
        })
    };
    (
        format!("http://{address}/api"),
        sse_hits,
        bad_calls,
        reached_rx,
        release_tx,
        bad_mode,
        task,
    )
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
fn reconnecting_transport_flag_derives_reconnecting() {
    let (opencode, _, receiver) = health_channel();
    let now = Instant::now();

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
        // T19 v3 Rule 1: the sweep must carry the probe's own reading; an
        // omitted message response is no longer read as "probably open".
        let mut messages = HashMap::new();
        messages.insert(
            "ses_1".to_string(),
            MessageFetch::Probed(LatestTurnEvidence::UnfinishedAssistant),
        );
        let output = runtime.mapper.map_rest_observation(RestObservation::Sweep {
            token,
            sessions: Ok(vec![running.clone()]),
            messages,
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
    assert!(matches!(snapshot.attention, AttentionState::Running { .. }));

    // T19 v3 Rule 2: this open turn came from a point-in-time source reading
    // and no event has attested the work, so it is current only while its own
    // evidence is. Past `W` it must become the *visible* unknown state — not
    // hidden as `Idle`, and not still claimed as current.
    let classified = reclassify(
        vec![(*snapshot).clone()],
        Timestamp::from_epoch_millis(running.time.updated + 16 * 60_000),
        Window::Minutes(15),
    );
    assert_eq!(
        classified[0].observation,
        ObservationStatus::Unavailable,
        "an observation-only open past `W` must not still be asserted as current"
    );
    assert!(
        matches!(classified[0].attention, AttentionState::Running { .. }),
        "and it must not be rewritten into a hidden `Idle`"
    );
    assert_eq!(
        classified[0].last_updated,
        Timestamp::from_epoch_millis(running.time.updated),
        "and nothing refreshed its recorded activity time"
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

/// T19 acceptance 1 / required behavior 1 — no OpenCode synthetic publication.
///
/// The deleted 30-second lane was this adapter's only clock-driven publisher.
/// The lanes left here are the divergence checker and the permission reconcile
/// backstop (the SSE and retry lanes are transport- and input-driven). This
/// drives both across **two full former heartbeat intervals** — the span in
/// which the deleted lane fired twice — with two eligible sessions: a
/// badge-`Running` open turn, and the `NeedsYou` badge that masks an open tool
/// (the population v1's rule lost). It asserts the sink stays silent, both
/// badges and their carried liveness survive untouched, and `activity_revision`
/// does not move.
///
/// Deterministic by construction: the clock is tokio's virtual clock
/// (`start_paused` plus `time::advance`), never a wall-clock wait. The fixture
/// counts the permission lane's REST passes, so the silence asserted below
/// cannot pass vacuously by that lane never waking.
#[tokio::test(start_paused = true)]
async fn opencode_publishes_nothing_on_the_clock_across_two_heartbeat_intervals() {
    let running = info("ses_1", None, None, 1_000, 1_000);
    let waiting = info("ses_2", None, None, 1_000, 1_000);
    let mut routes = HashMap::new();
    routes.insert(
        "/api/session?limit=500".to_string(),
        serde_json::json!({"data": []}),
    );
    for id in ["ses_1", "ses_2"] {
        routes.insert(
            format!("/api/session/{id}/permission"),
            serde_json::json!({"data": []}),
        );
    }
    let (base_url, permission_passes, server) =
        counting_json_server(routes, "/api/session/ses_2/permission").await;
    let client = checker_client(&base_url);

    let shared = Arc::new(Shared::new());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    let (running_key, waiting_key, revisions_before) = {
        let mut runtime = shared.lock();
        assert!(admit_route(&mut runtime, "ses_1", &running, false));
        assert!(admit_route(&mut runtime, "ses_2", &waiting, false));
        let running_key = runtime.mapper.key_for_native("ses_1").expect("bound route");
        let waiting_key = runtime.mapper.key_for_native("ses_2").expect("bound route");

        // A real start event: an event-evidenced open turn, badge `Running`.
        let started = MapperOutput {
            events: vec![CanonicalEvent {
                target: running_key,
                observed_at: Timestamp::from_epoch_millis(1_000),
                cause: EventCause::ExternalEvent,
                kind: CanonicalEventKind::TurnStarted,
                turn_epoch: 0,
            }],
            ..MapperOutput::default()
        };
        assert!(!commit_and_signal(&shared, &mut runtime, &started, &tx));

        // An open tool plus the matching permission wait: the same kind of open
        // turn, but the badge is `NeedsYou` — the population the v1 rule lost,
        // whose liveness the deleted lane kept fresh by republishing it.
        let waited = MapperOutput {
            events: vec![
                CanonicalEvent {
                    target: waiting_key,
                    observed_at: Timestamp::from_epoch_millis(1_000),
                    cause: EventCause::ExternalEvent,
                    kind: CanonicalEventKind::ToolStarted {
                        id: ToolId::new("call_1"),
                        behavior: ToolBehavior::Ordinary,
                        action: None,
                        file: None,
                    },
                    turn_epoch: 0,
                },
                CanonicalEvent {
                    target: waiting_key,
                    observed_at: Timestamp::from_epoch_millis(1_001),
                    cause: EventCause::ExternalEvent,
                    kind: CanonicalEventKind::HumanAttentionRequested {
                        kind: NeedsKind::Permission,
                        related_tool: Some(ToolId::new("call_1")),
                        text: None,
                        detail: AttentionDetail::Primary,
                    },
                    turn_epoch: 0,
                },
            ],
            ..MapperOutput::default()
        };
        assert!(!commit_and_signal(&shared, &mut runtime, &waited, &tx));

        for key in [running_key, waiting_key] {
            assert!(
                runtime.registry.heartbeat_eligible(key),
                "both sessions must be ones the deleted lane would have republished"
            );
        }
        assert!(matches!(
            runtime
                .registry
                .cached_projection(running_key)
                .expect("running projection")
                .attention,
            AttentionState::Running { .. }
        ));
        assert!(matches!(
            runtime
                .registry
                .cached_projection(waiting_key)
                .expect("waiting projection")
                .attention,
            AttentionState::NeedsYou { .. }
        ));
        let revisions = [
            runtime
                .registry
                .cached_projection(running_key)
                .expect("running projection")
                .activity_revision,
            runtime
                .registry
                .cached_projection(waiting_key)
                .expect("waiting projection")
                .activity_revision,
        ];
        (running_key, waiting_key, revisions)
    };
    let mut published = 0usize;
    while rx.try_recv().is_ok() {
        published += 1;
    }
    assert!(
        published >= 2,
        "the seeded input events publish — the assertion below is about what \
         happens after them, with no further input"
    );

    let checker = tokio::spawn(run_divergence_checker(
        Arc::clone(&client),
        Arc::clone(&shared),
    ));
    let permission = tokio::spawn(run_permission_reconcile_loop(
        Arc::clone(&client),
        Arc::clone(&shared),
        tx.clone(),
    ));
    shared.initial_resync_done.send_replace(true);

    // Two former heartbeat intervals on the virtual clock. The permission
    // lane's first pass runs at spawn, and its 60-second sleep is only armed
    // once that pass's request has completed — so advance a full interval at a
    // time and stop as soon as the lane has demonstrably woken twice.
    let mut rounds = 0;
    while permission_passes.load(Ordering::SeqCst) < 2 && rounds < 8 {
        tokio::time::advance(crate::session_state::HEARTBEAT_INTERVAL).await;
        for _ in 0..16 {
            tokio::task::yield_now().await;
        }
        rounds += 1;
    }

    assert!(
        permission_passes.load(Ordering::SeqCst) >= 2,
        "the permission lane must have woken at least twice for the silence \
         below to mean anything"
    );
    assert!(
        rx.try_recv().is_err(),
        "an eligible open turn — badge `Running` or masked by a live wait — \
         must produce no publication from the clock alone"
    );

    let runtime = shared.lock();
    let running_projection = runtime
        .registry
        .cached_projection(running_key)
        .expect("running projection");
    let waiting_projection = runtime
        .registry
        .cached_projection(waiting_key)
        .expect("waiting projection");
    assert!(matches!(
        running_projection.attention,
        AttentionState::Running { .. }
    ));
    assert!(matches!(
        waiting_projection.attention,
        AttentionState::NeedsYou { .. }
    ));
    assert_eq!(
        [
            running_projection.activity_revision,
            waiting_projection.activity_revision,
        ],
        revisions_before,
        "a clock-driven publication would have been the only thing that could \
         advance activity revision here, and none happened"
    );
    drop(runtime);

    shared.stop.send_replace(true);
    checker.abort();
    permission.abort();
    server.abort();
}

/// T19 acceptance 6, outcome "resync says open ⇒ remains visible", under v3's
/// Rule 2.
///
/// The facts it rests on: the reconnect resync's cheap probe reads the newest
/// message, and only unfinished assistant work attests an open turn
/// (`mapper::observation_kind`, Rule 1); the machine reduces that to
/// `AttentionState::Running` on the untimed basis this adapter admits with
/// (`admit_route` passes `None`). Its authority is `Observed` — a source
/// reading, not an event — so it is current while its own evidence is inside
/// `W` (Rule 2): inside the window the snapshot is untouched; past it the same
/// assertion becomes the *visible* unknown state, never a silent claim of
/// currentness and never a hidden `Idle`.
#[tokio::test]
async fn resync_says_open_stays_visible_and_expires_into_unknown() {
    let session = info("ses_1", None, None, 1_000, 1_000);
    let shared = Shared::new();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    // T19 v3 Rule 1: "open" now means the probe read unfinished assistant
    // work — the only reading that attests it.
    seed_checker_route(
        &shared,
        "ses_1",
        &session,
        MessageFetch::Probed(LatestTurnEvidence::UnfinishedAssistant),
        &tx,
    );

    let SessionEvent::Snapshot(snapshot) = rx.recv().await.expect("the resync publishes") else {
        panic!("expected a snapshot");
    };
    assert!(matches!(snapshot.attention, AttentionState::Running { .. }));
    assert_eq!(
        snapshot.last_updated,
        Timestamp::from_epoch_millis(session.time.updated),
        "an observation's freshness is the source's own activity time"
    );

    // Inside `W` with no input since the resync: the assertion is still
    // current, so `W` leaves the snapshot completely alone.
    let inside = reclassify(
        vec![(*snapshot).clone()],
        Timestamp::from_epoch_millis(session.time.updated + 60_000),
        Window::Minutes(15),
    );
    assert_eq!(
        inside[0], *snapshot,
        "a current observation-only open must survive `W` untouched"
    );
    assert_eq!(
        crate::json_stream::dto::from_observation(inside[0].observation, &inside[0].attention).0,
        crate::json_stream::dto::SessionState::Running
    );

    // Sixteen minutes of silence past a 15-minute window: the reading has
    // outlived its own evidence, so it is no longer asserted — but it is
    // still shown, as the established per-session unknown.
    let past = reclassify(
        vec![(*snapshot).clone()],
        Timestamp::from_epoch_millis(session.time.updated + 16 * 60_000),
        Window::Minutes(15),
    );
    assert_eq!(past[0].observation, ObservationStatus::Unavailable);
    assert!(
        matches!(past[0].attention, AttentionState::Running { .. }),
        "the retained details are not rewritten into a hidden `Idle`"
    );
    assert_eq!(
        crate::json_stream::dto::from_observation(past[0].observation, &past[0].attention).0,
        crate::json_stream::dto::SessionState::Unknown,
        "and the projections render it as the visible unknown state"
    );
}

/// T19 acceptance 4, outcome "resync says closed ⇒ close/demote".
///
/// The fact it rests on: a `Succeeded` message observation whose newest
/// message is finished makes `mapper::is_running` false, so the resync maps
/// `ObservedTurn::ClosedNow` and the published snapshot is not `Running`; the
/// ordinary `W` age demotion then applies exactly as it did before T19.
#[tokio::test]
async fn resync_says_closed_demotes_and_is_not_visible() {
    let session = info("ses_1", Some("success"), Some(900), 1_000, 1_000);
    let shared = Shared::new();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    seed_checker_route(
        &shared,
        "ses_1",
        &session,
        MessageFetch::Succeeded(finished_messages("done")),
        &tx,
    );

    let SessionEvent::Snapshot(snapshot) = rx.recv().await.expect("the resync publishes") else {
        panic!("expected a snapshot");
    };
    assert!(
        !matches!(snapshot.attention, AttentionState::Running { .. }),
        "a turn that finished during the disconnect must not resync as running"
    );

    let now = Timestamp::from_epoch_millis(session.time.updated + 16 * 60_000);
    let out = reclassify(vec![(*snapshot).clone()], now, Window::Minutes(15));
    assert!(matches!(out[0].attention, AttentionState::Idle { .. }));
    assert_eq!(
        crate::json_stream::dto::from_observation(out[0].observation, &out[0].attention).0,
        crate::json_stream::dto::SessionState::Idle,
        "and the `--json` projection classifies it `idle`, i.e. not visible"
    );
}

/// T19 acceptance 4, outcome "resync cannot observe ⇒ the established
/// per-session `Unknown`/unavailable outcome, never `Gone`".
///
/// The fact it rests on: a failed message fetch for an already-tracked route
/// maps `MessageFetch::Failed` to `SessionObservationUnavailable`
/// (`mapper::observation_kind`), which the machine publishes as
/// `ObservationStatus::Unavailable` — T13c's marker. `shell::reclassify`
/// leaves such a snapshot untouched, and the `--json` projection reports
/// `unknown`; nothing on this path fabricates a close or a `Gone`.
#[tokio::test]
async fn resync_unobservable_turn_is_unknown_and_never_gone() {
    let session = info("ses_1", None, None, 1_000, 1_000);
    let shared = Shared::new();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    seed_checker_route(
        &shared,
        "ses_1",
        &session,
        MessageFetch::Failed(RestFailure::Transport),
        &tx,
    );

    let mut published = None;
    while let Ok(event) = rx.try_recv() {
        match event {
            SessionEvent::Gone(id) => panic!(
                "an unobservable observation must never publish a fabricated \
                 close, got Gone({id:?})"
            ),
            SessionEvent::Snapshot(snapshot) => published = Some(snapshot),
        }
    }
    let snapshot = published.expect("the unobservable observation still publishes its state");
    assert_eq!(snapshot.observation, ObservationStatus::Unavailable);

    let now = Timestamp::from_epoch_millis(session.time.updated + 16 * 60_000);
    let out = reclassify(vec![(*snapshot).clone()], now, Window::Minutes(15));
    assert_eq!(
        crate::json_stream::dto::from_observation(out[0].observation, &out[0].attention).0,
        crate::json_stream::dto::SessionState::Unknown,
        "an unobservable session reads `unknown`, not `idle` and not gone"
    );
}

/// The retained permission backstop must operate from the already-tracked
/// route set and publish a gate that the stream never reported. The fixture
/// exposes only the per-session permission endpoint: no session enumeration is
/// needed for this pass.
#[tokio::test]
async fn permission_reconcile_loop_discovers_gate_for_tracked_session() {
    let mut routes = HashMap::new();
    routes.insert(
        "/api/session/ses_1/permission".to_string(),
        serde_json::json!({"data": [{"id": "per_1"}]}),
    );
    let (base_url, server) = static_json_server(routes).await;
    let client = Arc::new(Client::new(
        "opencode2".to_string(),
        opencode_client::Creds {
            base_url,
            username: "u".to_string(),
            password: "p".to_string(),
        },
    ));
    let shared = Arc::new(Shared::new());
    {
        let mut runtime = shared.lock();
        assert!(admit_route(
            &mut runtime,
            "ses_1",
            &info("ses_1", None, None, 1, 1),
            false
        ));
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    let loop_handle = tokio::spawn(run_permission_reconcile_loop(
        client,
        Arc::clone(&shared),
        tx,
    ));

    let event = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .expect("timed out waiting for permission reconciliation")
        .expect("permission loop stopped before publishing");
    let SessionEvent::Snapshot(snapshot) = event else {
        panic!("expected a permission snapshot");
    };
    assert!(
        matches!(
            snapshot.attention,
            AttentionState::NeedsYou {
                kind: NeedsKind::Permission,
                ..
            }
        ),
        "a REST-only permission gate must become visible"
    );

    shared
        .stop
        .send(true)
        .expect("permission loop holds a stop receiver");
    tokio::time::timeout(std::time::Duration::from_secs(2), loop_handle)
        .await
        .expect("permission loop did not stop")
        .expect("permission loop panicked");
    server.abort();
}

/// T11 acceptance #3 (T06's falsification case), end to end through
/// `run_reconnect_resync`: a session this runtime has never seen, whose
/// entire turn started *and* finished during the disconnect window, is
/// discovered via `list_sessions()` — the same unfiltered, full-history
/// call cold start uses (not `/api/session/active`'s active-only view,
/// which would never have listed it) — admitted, and published as closed,
/// not left stuck running.
#[tokio::test]
async fn run_reconnect_resync_admits_and_closes_a_session_that_finished_during_the_disconnect() {
    let finished = info("ses_new", Some("success"), Some(10), 10, 1);
    let wire_msgs = wire_messages(&finished_messages("done"));
    let mut routes = HashMap::new();
    routes.insert(
        "/api/session?limit=500".to_string(),
        serde_json::json!({"data": [wire_info(&finished)]}),
    );
    routes.insert(
        "/api/session/ses_new/message?limit=1".to_string(),
        serde_json::json!({"data": wire_msgs}),
    );
    routes.insert(
        "/api/session/ses_new/message".to_string(),
        serde_json::json!({"data": wire_msgs}),
    );
    let (base_url, server) = static_json_server(routes).await;
    let client = Client::new(
        "opencode2".to_string(),
        opencode_client::Creds {
            base_url,
            username: "u".to_string(),
            password: "p".to_string(),
        },
    );
    let shared = Shared::new();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();

    let outcome = run_reconnect_resync(&client, &shared, &tx).await;

    assert_eq!(outcome, ReconnectResync::Complete);

    let mut latest_snapshot = None;
    while let Ok(event) = rx.try_recv() {
        if let SessionEvent::Snapshot(snapshot) = event {
            latest_snapshot = Some(snapshot);
        }
    }
    let snapshot =
        latest_snapshot.expect("a never-seen, already-finished session must still publish");
    assert_eq!(snapshot.session_id, SessionId::new(KIND, "ses_new"));
    assert!(
        !matches!(snapshot.attention, AttentionState::Running { .. }),
        "a session whose turn finished entirely during the disconnect window \
         must not resync as running: {:?}",
        snapshot.attention
    );

    let runtime = shared.lock();
    assert!(
        runtime.mapper.key_for_native("ses_new").is_some(),
        "resync must admit a native id it has never tracked before"
    );
    server.abort();
}
/// T13 v2: the initial serialized resync preserves cold-start admission. The
/// fixture's SSE endpoint emits no post-start event, so the first snapshot must
/// come from REST before the first subscription is attempted.
#[tokio::test]
async fn initial_resync_admits_preexisting_session_before_sse() {
    let session = info("cold", None, None, 10, 1);
    let (base_url, reached, release, sse_hits, server) =
        reconnect_ordering_fixture(serde_json::json!({"data": [wire_info(&session)]}), false).await;
    let client = Arc::new(Client::new(
        "opencode2".to_string(),
        opencode_client::Creds {
            base_url,
            username: "u".to_string(),
            password: "p".to_string(),
        },
    ));
    let (health, _, _receiver) = health_channel();
    let shared = Arc::new(Shared::new());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    let loop_handle = tokio::spawn(run_sse_loop(
        Arc::clone(&client),
        Arc::clone(&shared),
        tx,
        health,
    ));

    tokio::time::timeout(std::time::Duration::from_secs(2), reached)
        .await
        .expect("initial resync did not start")
        .expect("fixture dropped initial resync");
    assert_eq!(sse_hits.load(Ordering::SeqCst), 0);
    release.send(()).expect("release initial resync");

    let first = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .expect("initial REST snapshot did not arrive")
        .expect("adapter closed before initial snapshot");
    let SessionEvent::Snapshot(snapshot) = first else {
        panic!("initial resync must publish a snapshot");
    };
    assert_eq!(snapshot.session_id, SessionId::new(KIND, "cold"));
    // T18: the cold-start resync is the reported defect's own path. Every
    // event it emits derives from the one REST response, so **every** snapshot
    // it publishes — not merely the first — must report the server's own
    // `time.updated`. Pre-fix the metadata companion fell back to its receipt
    // instant, so the sibling snapshot that follows this one carried the
    // fabricated "active now" value that made historical sessions render.
    let source_time = Timestamp::from_epoch_millis(10);
    let mut published = vec![snapshot];
    while let Ok(event) = rx.try_recv() {
        if let SessionEvent::Snapshot(snapshot) = event {
            published.push(snapshot);
        }
    }
    assert!(
        published.len() >= 2,
        "the resync's metadata companion must publish too, or this test would \
         not cover the timestamp it used to falsify"
    );
    for snapshot in &published {
        assert_eq!(
            snapshot.last_updated, source_time,
            "every cold-start snapshot must report the server's own activity time, \
             never the observation's receipt instant"
        );
    }
    assert!(shared.lock().mapper.key_for_native("cold").is_some());
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while sse_hits.load(Ordering::SeqCst) < 1 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("first SSE subscription did not follow initial resync");

    loop_handle.abort();
    server.abort();
}

/// T11 acceptance #1: the serialization invariant. Proven against the real
/// `run_sse_loop`, not a reimplementation of its control flow: while the
/// reconnect resync's `/api/session?limit=500` request is deliberately held
/// open, the new SSE subscription (`/api/event`) must not have been
/// attempted a second time — only after the resync response is released
/// does the loop resubscribe.
#[tokio::test]
async fn reconnect_resync_fully_completes_before_the_new_sse_subscription_begins() {
    let (base_url, reached, release, sse_hits, server) =
        reconnect_ordering_fixture(serde_json::json!({"data": []}), false).await;
    let client = Arc::new(Client::new(
        "opencode2".to_string(),
        opencode_client::Creds {
            base_url,
            username: "u".to_string(),
            password: "p".to_string(),
        },
    ));
    let (health, _, _receiver) = health_channel();
    let shared = Arc::new(Shared::new());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();

    let loop_handle = tokio::spawn(run_sse_loop(
        Arc::clone(&client),
        Arc::clone(&shared),
        tx,
        health,
    ));

    // The initial resync runs before the first `/api/event` subscription and
    // blocks here.
    tokio::time::timeout(std::time::Duration::from_secs(2), reached)
        .await
        .expect("timed out waiting for the initial resync")
        .expect("fixture dropped the resync handshake");

    assert_eq!(
        sse_hits.load(Ordering::SeqCst),
        0,
        "the first SSE subscription must wait for the initial resync"
    );

    release.send(()).expect("release the blocked resync");

    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while sse_hits.load(Ordering::SeqCst) < 2 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("timed out waiting for the resubscription that follows resync completion");

    loop_handle.abort();
    server.abort();
}

/// A global list failure is not a completed resync. The loop must retry REST
/// while remaining disconnected rather than opening SSE with partial state.
#[tokio::test]
async fn reconnect_resync_global_list_failure_is_retried_before_sse_resubscription() {
    let (base_url, reached_retry, release_retry, sse_hits, server) =
        reconnect_ordering_fixture(serde_json::json!({"data": []}), true).await;
    let client = Arc::new(Client::new(
        "opencode2".to_string(),
        opencode_client::Creds {
            base_url,
            username: "u".to_string(),
            password: "p".to_string(),
        },
    ));
    let (health, _, _receiver) = health_channel();
    let shared = Arc::new(Shared::new());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    let loop_handle = tokio::spawn(run_sse_loop(client, shared, tx, health));

    tokio::time::timeout(std::time::Duration::from_secs(3), reached_retry)
        .await
        .expect("timed out waiting for REST retry")
        .expect("fixture dropped the retry handshake");
    assert_eq!(
        sse_hits.load(Ordering::SeqCst),
        0,
        "failed initial resync must not open an SSE subscription"
    );
    release_retry.send(()).expect("release successful retry");
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while sse_hits.load(Ordering::SeqCst) < 2 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("timed out waiting for SSE after successful resync retry");

    loop_handle.abort();
    server.abort();
}
/// A selective message failure must not discard healthy reconnect observations
/// or withhold the replacement global SSE subscription. Both routes are
/// already tracked so the failing route's last publication can be observed
/// staying unchanged.
#[tokio::test]
async fn selective_reconnect_failure_commits_healthy_and_reopens_sse() {
    let healthy = info("good", Some("success"), Some(10), 10, 1);
    let failed = info("bad", Some("success"), Some(10), 10, 1);
    let new_failed = info("newbad", Some("success"), Some(10), 10, 1);
    let messages = wire_messages(&finished_messages("current"));
    let (base_url, sse_hits, bad_calls, _reached, _release, _bad_mode, server) =
        selective_resync_fixture(
            serde_json::json!({
                "data": [wire_info(&healthy), wire_info(&failed), wire_info(&new_failed)]
            }),
            serde_json::json!({"data": messages.clone()}),
            serde_json::json!({"data": messages}),
        )
        .await;
    let client = Arc::new(Client::new(
        "opencode2".to_string(),
        opencode_client::Creds {
            base_url,
            username: "u".to_string(),
            password: "p".to_string(),
        },
    ));
    let (health, _, _receiver) = health_channel();
    let shared = Arc::new(Shared::new());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    {
        let mut runtime = shared.lock();
        assert!(admit_route(&mut runtime, "good", &healthy, false));
        assert!(admit_route(&mut runtime, "bad", &failed, false));
        for (native_id, session) in [("good", &healthy), ("bad", &failed)] {
            let output = runtime.mapper.resync_session(
                native_id,
                session,
                &MessageFetch::Succeeded(finished_messages("prior")),
                Timestamp::now(),
            );
            assert!(!commit_and_signal(&shared, &mut runtime, &output, &tx));
        }
    }
    while rx.try_recv().is_ok() {}

    let loop_handle = tokio::spawn(run_sse_loop(
        Arc::clone(&client),
        Arc::clone(&shared),
        tx,
        health,
    ));
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        while sse_hits.load(Ordering::SeqCst) < 2 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("selective failure withheld the replacement SSE subscription");
    assert!(
        bad_calls.load(Ordering::SeqCst) > 0,
        "the failing session's message endpoint was not observed"
    );
    assert!(
        shared.lock().mapper.key_for_native("newbad").is_none(),
        "a newly listed session with an unavailable message observation was admitted"
    );

    let mut healthy_publications = 0;
    let mut failed_publications = 0;
    let mut failed_unknown = false;
    while let Ok(event) = rx.try_recv() {
        let SessionEvent::Snapshot(snapshot) = event else {
            continue;
        };
        if snapshot.session_id == SessionId::new(KIND, "good") {
            healthy_publications += 1;
        } else if snapshot.session_id == SessionId::new(KIND, "bad") {
            failed_publications += 1;
            failed_unknown = snapshot.observation == ObservationStatus::Unavailable;
        }
    }
    assert!(
        healthy_publications > 0,
        "healthy reconnect observation was not published"
    );
    assert!(
        failed_publications >= 1,
        "failed tracked session's unknown marker was not published"
    );
    assert!(
        failed_unknown,
        "failed tracked session was not marked unknown"
    );
    loop_handle.abort();
    server.abort();
}

/// A tracked selective failure retries after SSE is ready and converges after
/// endpoint recovery without another disconnect.
#[tokio::test]
async fn selective_reconnect_failure_retries_after_recovery() {
    let failed = info("bad", Some("success"), Some(10), 10, 1);
    let messages = wire_messages(&finished_messages("recovered"));
    let (base_url, _sse_hits, bad_calls, _reached, _release, bad_mode, server) =
        selective_resync_fixture(
            serde_json::json!({"data": [wire_info(&failed)]}),
            serde_json::json!({"data": messages.clone()}),
            serde_json::json!({"data": messages}),
        )
        .await;
    let client = Arc::new(Client::new(
        "opencode2".to_string(),
        opencode_client::Creds {
            base_url,
            username: "u".to_string(),
            password: "p".to_string(),
        },
    ));
    let shared = Arc::new(Shared::new());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    {
        let mut runtime = shared.lock();
        assert!(admit_route(&mut runtime, "bad", &failed, false));
        let output = runtime.mapper.resync_session(
            "bad",
            &failed,
            &MessageFetch::Succeeded(finished_messages("prior")),
            Timestamp::now(),
        );
        assert!(!commit_and_signal(&shared, &mut runtime, &output, &tx));
        runtime
            .failed_resyncs
            .insert("bad".to_string(), FailedResync::new(failed.clone()));
    }
    while rx.try_recv().is_ok() {}
    let retry_handle = tokio::spawn(run_failed_resync_retry_loop(
        Arc::clone(&client),
        Arc::clone(&shared),
        tx,
    ));
    shared.sse_ready.send_replace(true);
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    assert!(
        bad_calls.load(Ordering::SeqCst) <= 2,
        "persistent failure exceeded the bounded retry cadence"
    );
    bad_mode.store(2, Ordering::SeqCst);
    let recovered = tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            if let Ok(SessionEvent::Snapshot(snapshot)) = rx.try_recv() {
                if snapshot.session_id == SessionId::new(KIND, "bad") {
                    break true;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("retry lane did not converge after endpoint recovery");
    assert!(recovered);
    assert!(bad_calls.load(Ordering::SeqCst) >= 2);
    shared.stop.send_replace(true);
    retry_handle.abort();
    server.abort();
}

/// A delayed retry response is rejected by the existing response watermark
/// after a newer resync write for the same route.
#[tokio::test]
async fn delayed_selective_retry_cannot_overwrite_newer_resync() {
    let failed = info("bad", Some("success"), Some(10), 10, 1);
    let messages = wire_messages(&finished_messages("retry"));
    let (base_url, _sse_hits, _bad_calls, reached, release, bad_mode, server) =
        selective_resync_fixture(
            serde_json::json!({"data": [wire_info(&failed)]}),
            serde_json::json!({"data": messages.clone()}),
            serde_json::json!({"data": messages.clone()}),
        )
        .await;
    let client = Arc::new(Client::new(
        "opencode2".to_string(),
        opencode_client::Creds {
            base_url,
            username: "u".to_string(),
            password: "p".to_string(),
        },
    ));
    let shared = Arc::new(Shared::new());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    {
        let mut runtime = shared.lock();
        assert!(admit_route(&mut runtime, "bad", &failed, false));
        let output = runtime.mapper.resync_session(
            "bad",
            &failed,
            &MessageFetch::Succeeded(finished_messages("prior")),
            Timestamp::now(),
        );
        assert!(!commit_and_signal(&shared, &mut runtime, &output, &tx));
        runtime
            .failed_resyncs
            .insert("bad".to_string(), FailedResync::new(failed.clone()));
    }
    while rx.try_recv().is_ok() {}
    let retry_sink = tx.clone();
    let retry_handle = tokio::spawn(run_failed_resync_retry_loop(
        Arc::clone(&client),
        Arc::clone(&shared),
        retry_sink,
    ));
    bad_mode.store(1, Ordering::SeqCst);
    shared.sse_ready.send_replace(true);
    tokio::time::timeout(std::time::Duration::from_secs(2), reached)
        .await
        .expect("retry did not start its blocked message probe")
        .expect("retry fixture dropped before blocking");

    {
        let mut runtime = shared.lock();
        let output = runtime.mapper.resync_session(
            "bad",
            &failed,
            &MessageFetch::Succeeded(finished_messages("newer")),
            Timestamp::now(),
        );
        assert!(!commit_and_signal(&shared, &mut runtime, &output, &tx));
    }
    while rx.try_recv().is_ok() {}
    bad_mode.store(2, Ordering::SeqCst);
    release.send(()).expect("release delayed retry response");
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(
        rx.try_recv().is_err(),
        "stale retry response overwrote newer resync truth"
    );
    shared.stop.send_replace(true);
    retry_handle.abort();
    server.abort();
}

#[test]
fn divergence_classification_keeps_all_five_classes_distinct() {
    assert_eq!(
        classify_divergence(
            MaintainedTurn::Finished,
            CheckerRestObservation::Running,
            false,
        ),
        DivergenceClass::UnderReport
    );
    assert_eq!(
        classify_divergence(
            MaintainedTurn::Running,
            CheckerRestObservation::Finished,
            false,
        ),
        DivergenceClass::OverReport
    );
    assert_eq!(
        classify_divergence(
            MaintainedTurn::Finished,
            CheckerRestObservation::Unavailable("transport"),
            false,
        ),
        DivergenceClass::Incomparable
    );
    assert_eq!(
        classify_divergence(
            MaintainedTurn::Unknown,
            CheckerRestObservation::Running,
            false,
        ),
        DivergenceClass::Unresolved
    );
    assert_eq!(
        classify_divergence(
            MaintainedTurn::Unknown,
            CheckerRestObservation::Finished,
            true,
        ),
        DivergenceClass::Superseded
    );
    // T13d acceptance 3: the directional classes stay reachable only from
    // attested REST evidence — an attested-open reading blocks deletion for
    // both Absent and Finished maintained turns, and agrees with Running;
    // attested-finished agrees with Absent/Finished and flags Running.
    assert_eq!(
        classify_divergence(
            MaintainedTurn::Absent,
            CheckerRestObservation::Running,
            false,
        ),
        DivergenceClass::UnderReport
    );
    assert_eq!(
        classify_divergence(
            MaintainedTurn::Running,
            CheckerRestObservation::Running,
            false,
        ),
        DivergenceClass::Agree
    );
    assert_eq!(
        classify_divergence(
            MaintainedTurn::Absent,
            CheckerRestObservation::Finished,
            false,
        ),
        DivergenceClass::Agree
    );
    assert_eq!(
        classify_divergence(
            MaintainedTurn::Finished,
            CheckerRestObservation::Finished,
            false,
        ),
        DivergenceClass::Agree
    );
}

/// T13d acceptance 2: unattested REST evidence yields `INCOMPARABLE` (or
/// `SUPERSEDED` when raced) for every maintained turn, and no path from it to
/// `UNDER-REPORT`, `OVER-REPORT`, `AGREE` or `UNRESOLVED`.
#[test]
fn divergence_classification_unattested_evidence_never_attests() {
    for maintained in [
        MaintainedTurn::Absent,
        MaintainedTurn::Finished,
        MaintainedTurn::Running,
        MaintainedTurn::Unknown,
    ] {
        for superseded in [false, true] {
            let class = classify_divergence(
                maintained,
                CheckerRestObservation::Unavailable("probe unattested"),
                superseded,
            );
            let expected = if superseded {
                DivergenceClass::Superseded
            } else {
                DivergenceClass::Incomparable
            };
            assert_eq!(
                class, expected,
                "maintained={maintained:?} superseded={superseded}"
            );
        }
    }
}

#[test]
fn divergence_coverage_tracks_persistent_unknown_samples() {
    let mut coverage = CheckerCoverage::default();
    coverage.begin_pass();
    coverage.record(
        "unknown",
        DivergenceClass::Unresolved,
        Instant::now() - FAILED_RESYNC_RETRY_MAX_BACKOFF - Duration::from_secs(1),
    );
    coverage.finish_pass();
    assert_eq!(coverage.unresolved, 1);
    assert_eq!(coverage.unresolved_since.len(), 1);
    assert!(coverage
        .unresolved_since
        .values()
        .any(|since| Instant::now().saturating_duration_since(*since)
            > FAILED_RESYNC_RETRY_MAX_BACKOFF));
}

#[tokio::test]
async fn divergence_checker_is_read_only_and_counts_both_directions() {
    let idle = info("idle", Some("success"), Some(1), 3, 1);
    let running = info("running", None, None, 4, 2);
    let mut routes = HashMap::new();
    routes.insert(
        "/api/session?limit=500".to_string(),
        serde_json::json!({"data": [wire_info(&idle), wire_info(&running)]}),
    );
    routes.insert(
        "/api/session/idle/message?limit=1".to_string(),
        // T13d: only an attested-open REST reading blocks deletion, so the
        // maintained-finished route must be compared against the wire's own
        // open-turn reading (an unattested probe would be INCOMPARABLE).
        serde_json::json!({"data": wire_messages(&unfinished_messages())}),
    );
    routes.insert(
        "/api/session/running/message?limit=1".to_string(),
        serde_json::json!({"data": wire_messages(&finished_messages("done"))}),
    );
    let (base_url, server) = static_json_server(routes).await;
    let client = checker_client(&base_url);
    let shared = Arc::new(Shared::new());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    seed_checker_route(
        &shared,
        "idle",
        &idle,
        MessageFetch::Succeeded(finished_messages("idle")),
        &tx,
    );
    seed_checker_route(
        &shared,
        "running",
        &running,
        // T19 v3 Rule 1: the maintained running turn must rest on the one
        // reading that attests it, or the route would seed as unknown and the
        // comparison would be UNRESOLVED rather than OVER-REPORT.
        MessageFetch::Probed(LatestTurnEvidence::UnfinishedAssistant),
        &tx,
    );
    while rx.try_recv().is_ok() {}

    let (health, _claude, health_rx) = health_channel();
    let before_health = *health_rx.borrow();
    let before_stop = *shared.stop.subscribe().borrow();
    let before_sse_ready = *shared.sse_ready.subscribe().borrow();
    let before_retry_wake = *shared.retry_wake.subscribe().borrow();
    let before_initial_resync_done = *shared.initial_resync_done.subscribe().borrow();
    let (
        idle_key,
        running_key,
        before_samples,
        before_idle_projection,
        before_running_projection,
        before_failed,
        before_len,
    ) = {
        let runtime = shared.lock();
        let idle_key = runtime.mapper.key_for_native("idle").expect("idle route");
        let running_key = runtime
            .mapper
            .key_for_native("running")
            .expect("running route");
        (
            idle_key,
            running_key,
            maintained_samples(&runtime),
            runtime.registry.cached_projection(idle_key).cloned(),
            runtime.registry.cached_projection(running_key).cloned(),
            runtime.failed_resyncs.len(),
            runtime.registry.len(),
        )
    };
    let mut coverage = CheckerCoverage::default();
    let mut log = Vec::new();
    assert!(!run_divergence_check_once_to(&client, &shared, &mut coverage, &mut log).await);
    let log = String::from_utf8(log).expect("checker log is UTF-8");
    assert!(log.contains("class=UNDER-REPORT"), "log: {log}");
    assert!(log.contains("class=OVER-REPORT"), "log: {log}");
    assert!(
        log.contains("opencode divergence summary: successful_comparisons=2"),
        "log: {log}"
    );
    assert_eq!(coverage.successful_comparisons, 2);
    assert_eq!(coverage.under_report, 1);
    assert_eq!(coverage.over_report, 1);
    assert_eq!(coverage.incomparable, 0);
    assert_eq!(coverage.superseded, 0);
    assert_eq!(coverage.unresolved, 0);
    assert_eq!(health_rx.borrow().clone(), before_health);
    assert_eq!(*shared.stop.subscribe().borrow(), before_stop);
    assert_eq!(*shared.retry_wake.subscribe().borrow(), before_retry_wake);
    assert_eq!(*shared.sse_ready.subscribe().borrow(), before_sse_ready);
    assert_eq!(
        *shared.initial_resync_done.subscribe().borrow(),
        before_initial_resync_done
    );
    assert!(
        rx.try_recv().is_err(),
        "checker must write no stdout/display-channel events"
    );

    let runtime = shared.lock();
    assert_eq!(maintained_samples(&runtime), before_samples);
    assert_eq!(
        runtime.mapper.detail_snapshot("idle"),
        before_samples["idle"].generation
    );
    assert_eq!(
        runtime.mapper.detail_snapshot("running"),
        before_samples["running"].generation
    );
    assert_eq!(
        runtime.registry.cached_projection(idle_key),
        before_idle_projection.as_ref()
    );
    assert_eq!(
        runtime.registry.cached_projection(running_key),
        before_running_projection.as_ref()
    );
    assert_eq!(runtime.failed_resyncs.len(), before_failed);
    assert_eq!(runtime.registry.len(), before_len);
    drop(runtime);
    drop(health);
    server.abort();
}

#[tokio::test]
async fn divergence_checker_supersedes_a_raced_sse_turn_boundary() {
    let session = info("race", Some("success"), Some(1), 3, 1);
    let (base_url, reached, release, server) =
        blocked_checker_fixture(session.clone(), finished_messages("before")).await;
    let client = checker_client(&base_url);
    let shared = Arc::new(Shared::new());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    seed_checker_route(
        &shared,
        "race",
        &session,
        MessageFetch::Succeeded(finished_messages("before")),
        &tx,
    );
    while rx.try_recv().is_ok() {}

    let checker_shared = Arc::clone(&shared);
    let checker_client = Arc::clone(&client);
    let checker = tokio::spawn(async move {
        let mut coverage = CheckerCoverage::default();
        let stopped =
            run_divergence_check_once(&checker_client, &checker_shared, &mut coverage).await;
        (stopped, coverage)
    });
    tokio::time::timeout(Duration::from_secs(2), reached)
        .await
        .expect("checker did not reach blocked REST probe")
        .expect("checker fixture dropped");

    {
        let mut runtime = shared.lock();
        let output = runtime.mapper.map_sse_fragment(
            &event("race", 1, "session.execution.started"),
            Timestamp::now(),
        );
        assert!(!commit_and_signal(&shared, &mut runtime, &output, &tx));
    }
    release.send(()).expect("release checker REST probe");
    let (stopped, coverage) = checker.await.expect("checker task panicked");
    assert!(!stopped);
    assert_eq!(coverage.superseded, 1);
    assert_eq!(coverage.under_report, 0);
    assert_eq!(coverage.over_report, 0);
    assert_eq!(coverage.successful_comparisons, 0);
    server.abort();
}

#[tokio::test]
async fn divergence_checker_logs_unknown_for_running_and_finished_rest() {
    let unknown_running = info("unknown-running", Some("success"), Some(1), 3, 1);
    let unknown_finished = info("unknown-finished", Some("success"), Some(1), 4, 2);
    let mut routes = HashMap::new();
    routes.insert(
        "/api/session?limit=500".to_string(),
        serde_json::json!({
            "data": [wire_info(&unknown_running), wire_info(&unknown_finished)]
        }),
    );
    routes.insert(
        "/api/session/unknown-running/message?limit=1".to_string(),
        // T13d: an attested-open reading is required for this sample to reach
        // UNRESOLVED; an empty history now yields INCOMPARABLE instead.
        serde_json::json!({"data": wire_messages(&unfinished_messages())}),
    );
    routes.insert(
        "/api/session/unknown-finished/message?limit=1".to_string(),
        serde_json::json!({"data": wire_messages(&finished_messages("done"))}),
    );
    let (base_url, server) = static_json_server(routes).await;
    let client = checker_client(&base_url);
    let shared = Arc::new(Shared::new());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    for (native_id, session) in [
        ("unknown-running", &unknown_running),
        ("unknown-finished", &unknown_finished),
    ] {
        seed_checker_route(
            &shared,
            native_id,
            session,
            MessageFetch::Succeeded(finished_messages("prior")),
            &tx,
        );
        mark_checker_unknown(&shared, native_id, &tx);
    }
    while rx.try_recv().is_ok() {}

    let mut coverage = CheckerCoverage::default();
    assert!(!run_divergence_check_once(&client, &shared, &mut coverage).await);
    assert_eq!(coverage.unresolved, 2);
    assert_eq!(coverage.successful_comparisons, 0);
    assert_eq!(coverage.under_report, 0);
    assert_eq!(coverage.over_report, 0);
    server.abort();
}

/// T13d acceptance 1 and 4: each of the four typed readings is proven through
/// the classification the checker actually logs, and coverage distinguishes
/// attested from unattested samples with each `basis` naming its provenance.
#[tokio::test]
async fn divergence_checker_probes_each_typed_reading_through_the_log() {
    let finished = info("finished", Some("success"), Some(1), 3, 1);
    let open = info("open", Some("success"), Some(1), 4, 2);
    let non_assistant = info("non-assistant", Some("success"), Some(1), 5, 3);
    let absent = info("absent", Some("success"), Some(1), 6, 4);
    let mut routes = HashMap::new();
    routes.insert(
        "/api/session?limit=500".to_string(),
        serde_json::json!({
            "data": [
                wire_info(&finished),
                wire_info(&open),
                wire_info(&non_assistant),
                wire_info(&absent),
            ]
        }),
    );
    routes.insert(
        "/api/session/finished/message?limit=1".to_string(),
        serde_json::json!({"data": wire_messages(&finished_messages("done"))}),
    );
    routes.insert(
        "/api/session/open/message?limit=1".to_string(),
        serde_json::json!({"data": wire_messages(&unfinished_messages())}),
    );
    routes.insert(
        "/api/session/non-assistant/message?limit=1".to_string(),
        serde_json::json!({"data": wire_messages(&user_only_messages())}),
    );
    routes.insert(
        "/api/session/absent/message?limit=1".to_string(),
        serde_json::json!({"data": []}),
    );
    let (base_url, server) = static_json_server(routes).await;
    let client = checker_client(&base_url);
    let shared = Arc::new(Shared::new());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    for (native_id, session) in [
        ("finished", &finished),
        ("open", &open),
        ("non-assistant", &non_assistant),
        ("absent", &absent),
    ] {
        seed_checker_route(
            &shared,
            native_id,
            session,
            MessageFetch::Succeeded(finished_messages("prior")),
            &tx,
        );
        mark_checker_unknown(&shared, native_id, &tx);
    }
    while rx.try_recv().is_ok() {}

    let mut coverage = CheckerCoverage::default();
    let mut log = Vec::new();
    assert!(!run_divergence_check_once_to(&client, &shared, &mut coverage, &mut log).await);
    let log = String::from_utf8(log).expect("checker log is UTF-8");
    // FinishedAssistant -> Finished and UnfinishedAssistant -> Running: both
    // attested, both compared as UNRESOLVED against the unknown maintained side.
    assert!(
        log.contains(
            "native_session_id=finished class=UNRESOLVED maintained=unknown \
             rest=finished basis=latest-message probe succeeded"
        ),
        "log: {log}"
    );
    assert!(
        log.contains(
            "native_session_id=open class=UNRESOLVED maintained=unknown \
             rest=running basis=latest-message probe succeeded"
        ),
        "log: {log}"
    );
    // NonAssistantMessage and Absent -> unattested Unavailable, never Running.
    assert!(
        log.contains(
            "native_session_id=non-assistant class=INCOMPARABLE maintained=unknown \
             rest=unavailable basis=latest-message probe: newest message is not an assistant message"
        ),
        "log: {log}"
    );
    assert!(
        log.contains(
            "native_session_id=absent class=INCOMPARABLE maintained=unknown \
             rest=unavailable basis=latest-message probe: empty history"
        ),
        "log: {log}"
    );
    assert_eq!(coverage.unresolved, 2);
    assert_eq!(coverage.incomparable, 2);
    assert_eq!(coverage.successful_comparisons, 0);
    assert_eq!(coverage.under_report, 0);
    assert_eq!(coverage.over_report, 0);
    server.abort();
}

#[tokio::test]
async fn divergence_checker_waits_for_initial_resync_baseline() {
    let (base_url, calls, server) = checker_gate_fixture().await;
    let client = checker_client(&base_url);
    let shared = Arc::new(Shared::new());
    let checker = tokio::spawn(run_divergence_checker(
        Arc::clone(&client),
        Arc::clone(&shared),
    ));

    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "checker issued REST before the initial baseline was established"
    );
    shared.initial_resync_done.send_replace(true);
    tokio::time::timeout(Duration::from_secs(2), async {
        while calls.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("checker did not start after the initial baseline gate");
    shared.stop.send_replace(true);
    checker.abort();
    server.abort();
}
#[tokio::test]
async fn checker_first_pass_after_baseline_has_no_phantom_under_report() {
    let session = info("baseline", None, None, 3, 1);
    let mut routes = HashMap::new();
    routes.insert(
        "/api/session?limit=500".to_string(),
        serde_json::json!({"data": [wire_info(&session)]}),
    );
    routes.insert(
        "/api/session/baseline/message?limit=1".to_string(),
        // T13d: an attested-open probe is what a first pass compares against a
        // maintained open turn; an empty history is unattested (INCOMPARABLE),
        // not a phantom agreement.
        serde_json::json!({"data": wire_messages(&unfinished_messages())}),
    );
    let (base_url, server) = static_json_server(routes).await;
    let client = checker_client(&base_url);
    let shared = Arc::new(Shared::new());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    seed_checker_route(
        &shared,
        "baseline",
        &session,
        // T19 v3 Rule 1: seed the one reading that attests a maintained open
        // turn, so the first pass compares agree-vs-running as the test's
        // claim requires (an unattested seed would compare as UNRESOLVED).
        MessageFetch::Probed(LatestTurnEvidence::UnfinishedAssistant),
        &tx,
    );
    while rx.try_recv().is_ok() {}
    shared.initial_resync_done.send_replace(true);

    let mut coverage = CheckerCoverage::default();
    assert!(!run_divergence_check_once(&client, &shared, &mut coverage).await);
    assert_eq!(coverage.successful_comparisons, 1);
    assert_eq!(coverage.under_report, 0);
    assert_eq!(coverage.over_report, 0);
    server.abort();
}

#[tokio::test]
async fn divergence_checker_counts_unavailable_list_as_incomparable() {
    let session = info("unavailable", Some("success"), Some(1), 3, 1);
    let (base_url, server) = failed_list_fixture().await;
    let client = checker_client(&base_url);
    let shared = Arc::new(Shared::new());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
    seed_checker_route(
        &shared,
        "unavailable",
        &session,
        MessageFetch::Succeeded(finished_messages("prior")),
        &tx,
    );
    while rx.try_recv().is_ok() {}

    let mut coverage = CheckerCoverage::default();
    assert!(!run_divergence_check_once(&client, &shared, &mut coverage).await);
    assert_eq!(coverage.incomparable, 1);
    assert_eq!(coverage.successful_comparisons, 0);
    assert_eq!(coverage.under_report, 0);
    assert_eq!(coverage.over_report, 0);
    server.abort();
}
