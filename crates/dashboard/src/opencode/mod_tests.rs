//! Shared-machine runtime coverage (T08). These tests drive the real
//! runtime helpers (`admit_route`, `commit_and_signal`, `run_heartbeat_loop`)
//! against the sealed T06 `OpenCodeIngressMapper` and the shared
//! `session_state` registry/publication seam — no network I/O (per the T08
//! plan's testing strategy, real REST/SSE stay outside unit tests; the
//! sweep/SSE loops' own `Client`-driven glue is exercised manually/in the
//! live app, the same way the pre-T08 adapter's `run_reconcile_sweep`/
//! `run_sse_loop` never had direct unit coverage either — only their pure
//! per-event/per-response logic did).

use super::*;
use crate::health::{derive_opencode, health_channel, OpencodeState, SWEEP_FRESH};
use crate::project_identity::{DirResolver, GitDirResolver};
use crate::snapshot::{AttentionState, SessionId};
use opencode_client::{SessionLocation, SessionTime};
use std::path::Path;
use std::time::Duration;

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
        tokens: serde_json::json!({}),
        title: Some("title".to_string()),
        location: Some(SessionLocation { directory: dir() }),
        project_id: None,
        subpath: None,
        parent_id: None,
    }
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
        snapshot.attention,
        AttentionState::Running {
            // A running session with no prior tracked turn basis first
            // observes its turn open at this observation's own timestamp
            // (`session_state::machine.rs`'s `FirstObservedOpen`).
            turn_started: observed_at
        }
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

/// Proves the 30-second heartbeat lane is wired to the same serialized
/// mapper/registry/publication state `run_reconcile_sweep`/`run_sse_loop`
/// share: an open turn is heartbeat-eligible, so once the fixed
/// `HEARTBEAT_INTERVAL` elapses the runtime must publish one synthetic
/// complete snapshot with no further input. This waits slightly over the
/// real, fixed interval — it cannot be sped up without mocking
/// `std::time::Instant`, which the sealed `session_state` module does not
/// support.
#[tokio::test]
async fn open_turn_heartbeats_through_the_runtime() {
    let shared = std::sync::Arc::new(Shared::new());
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
    }
    let _first = rx.recv().await.expect("first observation publishes");

    let heartbeat_handle = tokio::spawn(run_heartbeat_loop(shared.clone(), tx.clone()));

    // A generous margin over the fixed 30s interval: this test shares a CI
    // machine with hundreds of other parallel tests, so wall-clock jitter of
    // a few seconds is expected and must not make this flaky.
    let heartbeat = tokio::time::timeout(Duration::from_secs(55), rx.recv())
        .await
        .expect("a heartbeat snapshot must publish within 55s of an eligible open turn")
        .expect("sink still open");
    let SessionEvent::Snapshot(snapshot) = heartbeat else {
        panic!("expected a heartbeat snapshot");
    };
    assert_eq!(
        snapshot.attention,
        AttentionState::Running {
            turn_started: observed_at
        },
        "a heartbeat republishes the complete current projection, unchanged"
    );

    heartbeat_handle.abort();
}
