//! The opencode adapter — the one `HarnessAdapter` implementation V1 ships
//! (`docs/specs/dashboard/client.md` R4). Everything under this module is
//! opencode wire knowledge: REST/SSE mechanics, the tool-call correlation
//! map, action-line rendering, the question heuristic. None of it is
//! visible outside this module except through `SessionEvent`/
//! `SessionSnapshot` — the same boundary any other harness's adapter would
//! cross (`adapter.rs`, `snapshot.rs`).
//!
//! Mechanism (R4): `GET /api/session` (paginated — see the "no pagination
//! loop yet" note on [`OpencodeAdapter::run`] below) for the full list,
//! `GET /api/event` SSE for latency, and a fixed 60-second reconcile sweep
//! as one correctness source, run independently of SSE health. The SSE
//! task's own job, beyond passing frames to the mapper, is to notice a
//! state-changing event sooner than the next sweep would (triggering an
//! immediate single-session REST detail refresh) and — T11 — to run a full
//! `list_sessions()` resync of its own on every reconnect
//! ([`run_reconnect_resync`]), replacing the sweep's staleness-correction
//! and new-route-admission roles for that path specifically: reconnect no
//! longer waits up to 60s for the next sweep tick to notice what happened
//! while disconnected. Neither task maintains its own mirror of a
//! session's wire metadata; every canonical observation this adapter maps
//! comes from a fresh `GET /session/{id}` (or a bulk list), never from SSE
//! fields alone.
//!
//! CONTRACT: OpenCode reconnect resync (`client.md` R4)
//!
//! GUARANTEES:
//!   - After an established SSE connection ends, its replacement is not
//!     opened until a complete REST resync has succeeded. The old SSE
//!     stream, reconnect resync, and new SSE stream execute serially in one
//!     task; making any of them concurrent invalidates the unfenced resync
//!     path's correctness argument.
//!   - A reconnect resync determines every listed session's current turn
//!     status before publishing its REST observation. A failed list or
//!     message request leaves state unchanged and is retried before SSE
//!     subscription.
//!   - Existing routes retain their adapter-local turn epoch across resync;
//!     only routes first admitted from the resync begin at epoch zero.
//!
//! EXPECTS:
//!   - `run_reconcile_sweep` remains the sole owner of sweep fencing while
//!     it exists; reconnect resync never allocates or consumes a fence token.
//!
//! T08 wires this runtime onto the sealed T06 [`mapper::OpenCodeIngressMapper`]
//! and the shared `session_state` registry/publication seam
//! (`tasks/2026-09-08-session-state-machine.design.md`): one mutex-serialized
//! [`Runtime`] holds the mapper, the [`crate::session_state::SessionRegistry`],
//! the [`crate::session_state::PublicationShell`], and the project-identity
//! cache; the sweep, SSE, and heartbeat tasks below are the only three
//! callers, and every one of their commits goes through that one mutex so
//! sweep, SSE, detail-refresh, and heartbeat output can never interleave
//! mid-commit (T08 acceptance §2).

mod mapper;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tokio::sync::{mpsc::UnboundedSender, watch};
use tokio::task::JoinHandle;
use tracing::Instrument;

use opencode_client::sse::{Event, EventStream};
use opencode_client::{Client, GetPermissionsError, PermissionRequest, SessionInfo};

use crate::adapter::{HarnessAdapter, SessionEvent};
use crate::health::{health_channel, OpencodeReporter};
use crate::project_identity::{DirResolver, GitDirResolver, ProjectIdentityCache};
use crate::session_state::{
    Descriptor, PublicationOutput, PublicationShell, PublicationSink, SessionRegistry, SinkClosed,
    HEARTBEAT_INTERVAL,
};
use crate::snapshot::{HarnessKind, ProjectId, SessionId, Timestamp};

use mapper::{
    HandoffError, MapperOutput, MessageFetch, OpenCodeIngressMapper, PermissionGate,
    PermissionReconcileFetch, RestFailure, RestObservation,
};

/// This adapter's harness tag (`client.md` R1.5/R1.8).
pub(crate) const KIND: HarnessKind = HarnessKind("opencode");

/// R4's periodic reconcile sweep interval — fixed, independent of SSE
/// connection state (this is the whole point of the sweep: a dropped SSE
/// connection self-heals here regardless of how it dropped).
const RECONCILE_INTERVAL: Duration = Duration::from_secs(60);

/// A half-open TCP connection produces no bytes forever; force a reconnect
/// if nothing (data or keepalive) arrives in this long. Matches
/// `opencode-bridge`'s own `SSE_READ_TIMEOUT` (`crates/opencode-bridge/src/
/// sse.rs`) — same server, same reasoning, independently chosen here since
/// this adapter must not depend on that crate.
const SSE_IDLE_TIMEOUT: Duration = Duration::from_secs(60);

/// The generic `PublicationShell` sink this adapter never actually drives —
/// see `claude/mod.rs`'s identical `NullSink` doc comment. Every publish this
/// runtime performs goes through `OpenCodeIngressMapper::publish_output`'s
/// identified `enqueue` closure, which writes straight to the real
/// `UnboundedSender<SessionEvent>`.
#[derive(Debug, Default)]
struct NullSink;

impl PublicationSink for NullSink {
    fn enqueue(&mut self, _output: PublicationOutput) -> Result<(), SinkClosed> {
        Ok(())
    }
}

/// The one serialized runtime state T08 acceptance §2 requires: one mapper,
/// one registry, one publication shell, one project-identity cache. Every
/// sweep/SSE/detail/heartbeat commit locks this once for its whole
/// map-then-publish step — no `.await` happens while holding the lock, so no
/// two commits ever interleave.
struct Runtime {
    mapper: OpenCodeIngressMapper,
    registry: SessionRegistry,
    shell: PublicationShell<NullSink>,
    project_cache: ProjectIdentityCache<GitDirResolver>,
    /// Set once a sink enqueue fails. A typed stop condition (T08 acceptance
    /// §4): every task checks this before doing further work, so no later
    /// input or concurrent task can overtake the pending output that closed
    /// the sink, and no false `Gone` cleanup is ever attempted afterward.
    stopped: bool,
}

impl Runtime {
    fn new() -> Self {
        Self {
            mapper: OpenCodeIngressMapper::new(),
            registry: SessionRegistry::new(),
            shell: PublicationShell::new(NullSink),
            project_cache: ProjectIdentityCache::new(GitDirResolver),
            stopped: false,
        }
    }
}

/// Shared handle the sweep/SSE/heartbeat tasks all hold. `stop` is a `watch`
/// (not a `Notify`) deliberately: a `watch` value is always observable
/// regardless of timing, so a task that only checks it occasionally (e.g.
/// between SSE frames, or once per sweep) can never miss the transition —
/// unlike `Notify`, whose wakeup is lost if nothing is waiting the instant
/// it fires.
struct Shared {
    runtime: Mutex<Runtime>,
    stop: watch::Sender<bool>,
}

impl Shared {
    fn new() -> Self {
        let (stop, _rx) = watch::channel(false);
        Self {
            runtime: Mutex::new(Runtime::new()),
            stop,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Runtime> {
        self.runtime
            .lock()
            .expect("opencode adapter runtime mutex poisoned")
    }
}

pub struct OpencodeAdapter {
    client: Arc<Client>,
    health: OpencodeReporter,
}

impl OpencodeAdapter {
    pub fn new(client: Client) -> Self {
        let (health, _, _receiver) = health_channel();
        Self::with_health_reporter(client, health)
    }

    /// Creates an adapter using the caller's shared opencode health reporter.
    pub fn with_health_reporter(client: Client, health: OpencodeReporter) -> Self {
        Self {
            client: Arc::new(client),
            health,
        }
    }
}

impl HarnessAdapter for OpencodeAdapter {
    fn kind(&self) -> HarnessKind {
        KIND
    }

    /// Starts the reconcile sweep, the SSE listener, and the heartbeat lane
    /// as three independent tasks sharing one [`Shared`] runtime, and returns
    /// the supervisor's handle. None of the three depends on another's
    /// health for liveness — an SSE disconnect never stops the sweep or the
    /// heartbeat, and vice versa — but all three stop, cooperatively, the
    /// moment any one of them observes the sink close (`Shared::stop`).
    ///
    /// Known scope limit, not required by any T08/T09 acceptance criterion:
    /// `GET /api/session` pagination (R4 says "paginated") isn't looped —
    /// `opencode_client::Client::list_sessions` requests one page at
    /// `limit=500` (the server's silent default of 50 caused a real reported
    /// bug: a project's own sessions falling entirely off the list whenever
    /// 50+ sessions elsewhere were touched more recently — see that method's
    /// doc comment). 500 comfortably covers real observed workspace scale;
    /// true cursor pagination past that is the next step if ever needed.
    fn run(self: Box<Self>, sink: UnboundedSender<SessionEvent>) -> JoinHandle<()> {
        let client = self.client;
        let health = self.health;
        tokio::spawn(async move {
            let shared = Arc::new(Shared::new());

            let sweep_handle = tokio::spawn(run_reconcile_sweep(
                client.clone(),
                shared.clone(),
                sink.clone(),
                health.clone(),
            ));
            let sse_handle =
                tokio::spawn(run_sse_loop(client, shared.clone(), sink.clone(), health));
            let heartbeat_handle = tokio::spawn(run_heartbeat_loop(shared, sink));

            let _ = tokio::join!(sweep_handle, sse_handle, heartbeat_handle);
        })
    }
}

/// One full reconcile sweep (R4): lists every current session, admits/binds
/// any native route this runtime hasn't seen yet, conservatively fences a
/// freshly bound route out of this in-flight sweep, then maps and publishes
/// the sweep's typed observation. Its first observation is deferred until the
/// next sweep when the route was absent from this pass's pre-fetch baseline.
async fn run_reconcile_sweep(
    client: Arc<Client>,
    shared: Arc<Shared>,
    sink: UnboundedSender<SessionEvent>,
    health: OpencodeReporter,
) {
    let mut stop_rx = shared.stop.subscribe();
    loop {
        if *stop_rx.borrow() {
            return;
        }

        let sweep_snapshot = {
            let runtime = shared.lock();
            if runtime.stopped {
                return;
            }
            runtime.mapper.sweep_snapshot()
        };
        match client.list_sessions().await {
            Ok(sessions) => {
                health.note_sweep_ok(Instant::now());
                // T10: `outcome`/`time.idle` never populate on the live
                // server (evidence/T08-list-sessions-completed-shape.md), so
                // "is this session still running" can only be answered from
                // its newest message's `finish`/`error` field — a cheap
                // `?limit=1` probe (`list_latest_message`), never the full
                // history. Only once that probe says the turn is done do we
                // pay for the full `GET /message` this session's card needs
                // for its final assistant text / last user prompt
                // (`layout.md` R5.3's running block never shows either) —
                // preserving the original cost intent this loop was written
                // for, now gated on a signal that actually reflects reality.
                let mut messages = HashMap::new();
                // Permission-list reconciliation (design §7): unconditional,
                // unlike `list_messages` above — a gated session's own
                // `status` field isn't yet confirmed to differ from plain
                // `running` (design §8's tracked assumption), so gating this
                // fetch on `is_running` risks silently never reconciling the
                // one population this feature exists for.
                let mut permissions = HashMap::new();
                for info in &sessions {
                    let probe = match client.list_latest_message(&info.id).await {
                        Ok(msgs) => MessageFetch::Succeeded(msgs),
                        Err(_) => MessageFetch::Failed(RestFailure::Transport),
                    };
                    if !is_running(&probe) {
                        let fetch = match client.list_messages(&info.id).await {
                            Ok(msgs) => MessageFetch::Succeeded(msgs),
                            Err(_) => MessageFetch::Failed(RestFailure::Transport),
                        };
                        messages.insert(info.id.clone(), fetch);
                    }
                    permissions.insert(info.id.clone(), client.get_permissions(&info.id).await);
                }

                let mut runtime = shared.lock();
                if runtime.stopped {
                    return;
                }
                for info in &sessions {
                    if runtime.mapper.key_for_native(&info.id).is_none() {
                        admit_route(&mut runtime, &info.id, info, false);
                    }
                }
                let token = runtime.mapper.begin_sweep_at(sweep_snapshot.clone());
                let observation = RestObservation::Sweep {
                    token,
                    sessions: Ok(sessions.clone()),
                    messages,
                    observed_at: Timestamp::now(),
                    limit: 500,
                    cursor: None,
                };
                let output = runtime.mapper.map_rest_observation(observation);
                if commit_and_signal(&shared, &mut runtime, &output, &sink) {
                    return;
                }
                for re_admission in &output.re_admissions {
                    if let Some(info) = sessions.iter().find(|i| i.id == re_admission.native_id) {
                        admit_route(&mut runtime, &re_admission.native_id, info, true);
                    }
                }

                // Applied after the sweep's own observation/re-admission
                // handling above, so each token reflects this pass's
                // freshest route identity.
                for info in &sessions {
                    let Some(token) = runtime.mapper.begin_permission_reconcile_at(
                        &info.id,
                        sweep_snapshot.permission_snapshot(&info.id),
                    ) else {
                        // FALLBACK-OK: tasks/2026-09-10-turn-boundary-fence-race-implementation.plan.md §6 —
                        // routes without a pre-fetch permission snapshot are dropped this pass.
                        continue;
                    };
                    let Some(result) = permissions.remove(&info.id) else {
                        continue;
                    };
                    let fetch = permission_reconcile_fetch(result, true);
                    let output = runtime.mapper.apply_permission_reconcile(
                        &info.id,
                        token,
                        fetch,
                        Timestamp::now(),
                    );
                    if commit_and_signal(&shared, &mut runtime, &output, &sink) {
                        return;
                    }
                }
            }
            Err(e) => {
                eprintln!("[dashboard] opencode adapter: reconcile sweep failed: {e}");
                let mut runtime = shared.lock();
                if runtime.stopped {
                    return;
                }
                let token = runtime.mapper.begin_sweep_at(sweep_snapshot.clone());
                let observation = RestObservation::Sweep {
                    token,
                    sessions: Err(RestFailure::Transport),
                    messages: HashMap::new(),
                    observed_at: Timestamp::now(),
                    limit: 500,
                    cursor: None,
                };
                let output = runtime.mapper.map_rest_observation(observation);
                if commit_and_signal(&shared, &mut runtime, &output, &sink) {
                    return;
                }

                // Design §7's "global failure counts too": `list_sessions`
                // itself failed, so no per-session permission fetch happens
                // this pass at all — fan one `TransportFailed` out to every
                // currently-tracked session's `PermissionLane` so the
                // sweep-paced failure bound still advances during a total
                // outage instead of never reaching a per-session fetch.
                for native_id in runtime.mapper.tracked_native_ids() {
                    let Some(token) = runtime.mapper.begin_permission_reconcile_at(
                        &native_id,
                        sweep_snapshot.permission_snapshot(&native_id),
                    ) else {
                        // FALLBACK-OK: tasks/2026-09-10-turn-boundary-fence-race-implementation.plan.md §6 —
                        // routes without a pre-fetch permission snapshot are dropped this pass.
                        continue;
                    };
                    let output = runtime.mapper.apply_permission_reconcile(
                        &native_id,
                        token,
                        PermissionReconcileFetch::TransportFailed { sweep_paced: true },
                        Timestamp::now(),
                    );
                    if commit_and_signal(&shared, &mut runtime, &output, &sink) {
                        return;
                    }
                }
            }
        }

        tokio::select! {
            _ = stop_rx.changed() => return,
            _ = tokio::time::sleep(RECONCILE_INTERVAL) => {}
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReconnectResync {
    Complete,
    Retry,
    Stop,
}

async fn run_sse_loop(
    client: Arc<Client>,
    shared: Arc<Shared>,
    sink: UnboundedSender<SessionEvent>,
    health: OpencodeReporter,
) {
    let mut backoff = Duration::from_millis(500);
    let mut stop_rx = shared.stop.subscribe();
    // T11: false only for the very first connection attempt — there is
    // nothing to resync against yet, and cold-start population is
    // `run_reconcile_sweep`'s own immediate first pass, not this loop's
    // job. Every later iteration follows a lost connection, so it is a
    // genuine reconnect and must resync first.
    let mut reconnecting = false;
    loop {
        if *stop_rx.borrow() {
            return;
        }

        if reconnecting {
            // This await is deliberately sequential in the SSE task. The old
            // stream has ended, and `client.events()` below cannot begin
            // until every REST observation has committed. `resync_session`
            // may bypass the sweep-owned fence only while this remains true.
            let outcome = tokio::select! {
                _ = stop_rx.changed() => return,
                outcome = run_reconnect_resync(&client, &shared, &sink) => outcome,
            };
            match outcome {
                ReconnectResync::Complete => {}
                ReconnectResync::Stop => return,
                ReconnectResync::Retry => {
                    tokio::select! {
                        _ = stop_rx.changed() => return,
                        _ = tokio::time::sleep(backoff) => {}
                    }
                    backoff = (backoff * 2).min(Duration::from_secs(30));
                    continue;
                }
            }
        }

        let connected = tokio::select! {
            _ = stop_rx.changed() => return,
            result = client.events() => result,
        };
        match connected {
            Ok(resp) => {
                backoff = Duration::from_millis(500);
                health.set_reconnecting(false);
                reconnecting = true;
                let mut stream = EventStream::new(resp);
                loop {
                    if *stop_rx.borrow() {
                        return;
                    }
                    let frame = tokio::select! {
                        _ = stop_rx.changed() => return,
                        result = stream.next(SSE_IDLE_TIMEOUT) => result,
                    };
                    match frame {
                        Ok(Some(Ok(event))) => {
                            health.note_frame(Instant::now());
                            if handle_sse_frame(&client, &shared, &event, &sink).await {
                                return;
                            }
                        }
                        // A frame that isn't valid JSON, or the idle-read
                        // timeout: log-worthy but not fatal to the loop —
                        // R4's reconcile sweep is the correctness backstop
                        // regardless.
                        Ok(Some(Err(_parse_err))) => continue,
                        Ok(None) | Err(_) => break,
                    }
                }
            }
            Err(e) => {
                eprintln!("[dashboard] opencode adapter: SSE connect failed: {e}");
            }
        }

        health.set_reconnecting(true);
        tokio::select! {
            _ = stop_rx.changed() => return,
            _ = tokio::time::sleep(backoff) => {}
        }
        backoff = (backoff * 2).min(Duration::from_secs(30));
    }
}

/// T11: on SSE reconnect, replaces `run_reconcile_sweep`'s
/// staleness-correction and new-route-admission roles for the reconnect
/// path with one reactive resync — the same enumeration call cold start
/// uses (`client.list_sessions()`, unfiltered by running state, confirmed
/// live to include finished sessions), admitting any not-yet-tracked
/// native id the same way `admit_route` does for cold start and replacing
/// every listed session's REST-derived state directly via
/// `resync_session` (mapper.rs). That path allocates no fence token because
/// the caller awaits it with the old SSE connection torn down and the new
/// one not yet subscribed; it advances only the response generation needed
/// to invalidate an older in-flight periodic sweep. The sweep's own
/// staleness/admission work remains until T13/T14 retire it.
///
/// A failed list or message request leaves existing state untouched and
/// returns `Retry`; the SSE loop backs off and retries the complete resync
/// without opening a new subscription. Proceeding after a partial resync
/// would violate the serialization guarantee and could leave disconnect-
/// window state stale indefinitely once the periodic sweep is retired.
///
/// Returns `Stop` when the sink closed and every task sharing `shared`
/// must stop.
async fn run_reconnect_resync(
    client: &Client,
    shared: &Shared,
    sink: &UnboundedSender<SessionEvent>,
) -> ReconnectResync {
    let sessions = match client.list_sessions().await {
        Ok(sessions) => sessions,
        Err(e) => {
            eprintln!("[dashboard] opencode adapter: reconnect resync failed: {e}");
            return ReconnectResync::Retry;
        }
    };

    let mut messages = HashMap::with_capacity(sessions.len());
    for info in &sessions {
        let fetch = match resync_message_fetch(client, &info.id).await {
            Ok(fetch) => fetch,
            Err(e) => {
                eprintln!(
                    "[dashboard] opencode adapter: reconnect resync message fetch failed for {}: {e}",
                    info.id
                );
                return ReconnectResync::Retry;
            }
        };
        messages.insert(info.id.clone(), fetch);
    }

    let mut runtime = shared.lock();
    if runtime.stopped {
        return ReconnectResync::Stop;
    }
    for info in &sessions {
        if runtime.mapper.key_for_native(&info.id).is_none()
            && !admit_route(&mut runtime, &info.id, info, false)
        {
            // Admission failed (registry at capacity) — nothing to resync
            // for this native id; the same bounded-cost posture every
            // other admission-exhaustion path in this design already
            // accepts (`admit_route`'s own doc comment).
            continue;
        }
        let fetch = messages
            .remove(&info.id)
            .expect("every listed session has a completed message fetch");
        let output = runtime
            .mapper
            .resync_session(&info.id, info, &fetch, Timestamp::now());
        if commit_and_signal(shared, &mut runtime, &output, sink) {
            return ReconnectResync::Stop;
        }
    }
    ReconnectResync::Complete
}

/// T10-corrected probe-then-fetch message shape for one resync-listed
/// session — mirrors `run_reconcile_sweep`'s and `fetch_and_commit_detail`'s
/// identical dance (see either's comment for why): a cheap `?limit=1` probe
/// decides whether the turn is done before paying for the full `GET
/// /message` history a finished session's card needs.
async fn resync_message_fetch(
    client: &Client,
    native_id: &str,
) -> opencode_client::Result<MessageFetch> {
    let probe = MessageFetch::Succeeded(client.list_latest_message(native_id).await?);
    if is_running(&probe) {
        Ok(MessageFetch::NotRequested)
    } else {
        Ok(MessageFetch::Succeeded(
            client.list_messages(native_id).await?,
        ))
    }
}

/// Maps and publishes one decoded SSE frame. The unknown-route pre-decision
/// lives here: SSE carries no project/parent identity contract of its own,
/// so a native session this runtime hasn't bound yet gets a current REST
/// detail fetch — and, from that response, admission — *before* the frame
/// itself is ever handed to the mapper. Returns `true` when the sink closed.
async fn handle_sse_frame(
    client: &Client,
    shared: &Shared,
    event: &Event,
    sink: &UnboundedSender<SessionEvent>,
) -> bool {
    // Tier A/B debug logging (`logging/DESIGN.md`): one `event_id` per raw
    // ingested frame, carried on this span so every nested log call for
    // this frame — the mapper decision, the state-machine transition — is
    // correlated without threading an id parameter through their
    // signatures. `.instrument` (not `.enter()`) because this span must
    // stay live across the `.await` points below, and `Entered` guards are
    // deliberately `!Send`, which `tokio::spawn`'s bound on this future
    // would reject.
    let event_id = crate::logging::next_event_id();
    let span = tracing::info_span!(
        "ingress",
        event_id,
        source = "opencode",
        session_id = event.session_id.as_deref().unwrap_or("unknown"),
    );
    handle_sse_frame_inner(client, shared, event, sink)
        .instrument(span)
        .await
}

async fn handle_sse_frame_inner(
    client: &Client,
    shared: &Shared,
    event: &Event,
    sink: &UnboundedSender<SessionEvent>,
) -> bool {
    // `event.data` is the whole decoded SSE envelope (opencode-client's
    // `sse::Event` doc comment), so its own byte size/keys stand in for the
    // raw frame's — an approximation (re-serialized, not the original wire
    // bytes) accepted for a debug log.
    crate::logging::log_ingress(&event.kind, event.data.to_string().len(), &event.data);
    if crate::logging::raw_capture_enabled() {
        crate::logging::log_raw_payload(&event.kind, &event.data.to_string());
    }

    let Some(native_id) = event.session_id.clone() else {
        return false;
    };

    let known = {
        let runtime = shared.lock();
        if runtime.stopped {
            return true;
        }
        runtime.mapper.key_for_native(&native_id).is_some()
    };
    if !known && fetch_and_commit_detail(client, shared, &native_id, sink, true).await {
        return true;
    }

    let (detail_refreshes, stop) = {
        let mut runtime = shared.lock();
        if runtime.stopped {
            return true;
        }
        let output = runtime.mapper.map_sse_fragment(event, Timestamp::now());
        let stop = commit_and_signal(shared, &mut runtime, &output, sink);
        (output.detail_refreshes, stop)
    };
    if stop {
        return true;
    }

    for refresh in &detail_refreshes {
        if fetch_and_commit_detail(client, shared, &refresh.native_id, sink, false).await {
            return true;
        }
    }
    false
}

/// Performs one fenced detail refresh: fetches current `SessionInfo` (and,
/// for a non-running session, its messages) over REST, then — inside one
/// lock hold — optionally admits a still-unknown route, begins the detail
/// token, maps the response, publishes it, and completes any resulting
/// fresh-key re-admission. `admit_if_unknown` is `true` only for the
/// unknown-SSE-route path above; a gap/quarantine-triggered refresh
/// (`admit_if_unknown: false`) always targets an already-bound route.
/// Returns `true` when the sink closed.
async fn fetch_and_commit_detail(
    client: &Client,
    shared: &Shared,
    native_id: &str,
    sink: &UnboundedSender<SessionEvent>,
    admit_if_unknown: bool,
) -> bool {
    let detail_snapshot = {
        let runtime = shared.lock();
        if runtime.stopped {
            return true;
        }
        runtime.mapper.detail_snapshot(native_id)
    };
    let info: Result<SessionInfo, RestFailure> = client
        .get_session(native_id)
        .await
        .map_err(|_| RestFailure::Transport);
    let messages = match &info {
        Ok(_) => {
            // T10: same cheap-probe-then-full-fetch gating as the sweep
            // loop above — see its comment for why `is_running` now reads a
            // message probe rather than `info`.
            let probe = match client.list_latest_message(native_id).await {
                Ok(msgs) => MessageFetch::Succeeded(msgs),
                Err(_) => MessageFetch::Failed(RestFailure::Transport),
            };
            if !is_running(&probe) {
                match client.list_messages(native_id).await {
                    Ok(msgs) => MessageFetch::Succeeded(msgs),
                    Err(_) => MessageFetch::Failed(RestFailure::Transport),
                }
            } else {
                MessageFetch::NotRequested
            }
        }
        Err(_) => MessageFetch::NotRequested,
    };
    let permissions = client.get_permissions(native_id).await;

    let mut runtime = shared.lock();
    if runtime.stopped {
        return true;
    }

    let mut admitted_here = false;
    if admit_if_unknown {
        match &info {
            Ok(fresh)
                if matches!(detail_snapshot, mapper::DetailSnapshot::Absent)
                    && runtime.mapper.key_for_native(native_id).is_none() =>
            {
                admit_route(&mut runtime, native_id, fresh, false);
                admitted_here = true;
            }
            // A transient failure fetching a never-seen route leaves it
            // unbound; the frame that triggered this fetch is simply
            // dropped — the sweep (or a later SSE frame) self-heals.
            Err(_) => return false,
            // FALLBACK-OK: tasks/2026-09-10-turn-boundary-fence-race-implementation.plan.md §6 —
            // a route admitted while this fetch was in flight belongs to newer
            // state; drop this response without retrying it.
            _ if matches!(detail_snapshot, mapper::DetailSnapshot::Absent) => return false,
            _ => {}
        }
    }

    // This call site is event-driven (can fire many times in a burst under
    // a gap storm), unlike the sweep's naturally rate-limited pass — a
    // `TransportFailed` here never counts toward the failure bound
    // (`permission_reconcile_fetch`'s `sweep_paced: false`).
    if let Some(token) = runtime
        .mapper
        .begin_permission_reconcile_at(native_id, Some(detail_snapshot))
    {
        let fetch = permission_reconcile_fetch(permissions, false);
        let output =
            runtime
                .mapper
                .apply_permission_reconcile(native_id, token, fetch, Timestamp::now());
        if commit_and_signal(shared, &mut runtime, &output, sink) {
            return true;
        }
    }

    let refresh = if admitted_here {
        runtime.mapper.begin_detail_refresh(native_id)
    } else {
        runtime
            .mapper
            .begin_detail_refresh_at(native_id, detail_snapshot)
    };
    let Some(refresh) = refresh else {
        // Still unbound: either the fetch above failed on a route this
        // caller wasn't asked to admit, or admission itself failed
        // (registry at capacity). Nothing further to do.
        return false;
    };
    let observation = RestObservation::Detail {
        native_id: native_id.to_string(),
        token: refresh.token,
        info: info.clone(),
        messages,
        observed_at: Timestamp::now(),
    };
    let output = runtime.mapper.map_rest_observation(observation);
    if commit_and_signal(shared, &mut runtime, &output, sink) {
        return true;
    }
    if let Ok(fresh) = &info {
        for re_admission in &output.re_admissions {
            if re_admission.native_id == native_id {
                admit_route(&mut runtime, native_id, fresh, true);
            }
        }
    }
    false
}

async fn run_heartbeat_loop(shared: Arc<Shared>, sink: UnboundedSender<SessionEvent>) {
    let mut stop_rx = shared.stop.subscribe();
    let mut interval = tokio::time::interval(HEARTBEAT_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // The first tick fires immediately; nothing is eligible yet, so it's a
    // harmless no-op — skip it anyway for clarity.
    interval.tick().await;

    loop {
        tokio::select! {
            _ = stop_rx.changed() => return,
            _ = interval.tick() => {}
        }

        let mut runtime = shared.lock();
        if runtime.stopped {
            return;
        }
        let Runtime {
            mapper,
            registry,
            shell,
            ..
        } = &mut *runtime;
        let mut enqueue = |event: SessionEvent| sink.send(event).map_err(|_| SinkClosed);
        match mapper.heartbeat_tick(
            registry,
            shell,
            Instant::now(),
            Timestamp::now(),
            &mut enqueue,
        ) {
            Ok(_) => {}
            Err(HandoffError::Sink(SinkClosed)) => {
                log_category("stopped (sink closed)");
                runtime.stopped = true;
                shared.stop.send_replace(true);
                return;
            }
            Err(HandoffError::Identity(_)) => {
                log_category("dropped (unresolved identity)");
            }
        }
    }
}

/// Publishes `output`'s canonical events and absence tombstones through the
/// one serialized `publish_output` handoff. Every caller handles
/// `output.detail_refreshes`/`re_admissions` itself, using the `SessionInfo`
/// it already has in scope, immediately after this returns `false`. Returns
/// `true` (and sets `runtime.stopped` plus signals `shared.stop`) when the
/// sink closed — the typed stop condition every task above checks before
/// doing further work.
fn commit_and_signal(
    shared: &Shared,
    runtime: &mut Runtime,
    output: &MapperOutput,
    sink: &UnboundedSender<SessionEvent>,
) -> bool {
    if runtime.stopped {
        return true;
    }
    let normalized = MapperOutput {
        events: output.events.clone(),
        tombstones: output.tombstones.clone(),
        ..MapperOutput::default()
    };
    let Runtime {
        mapper,
        registry,
        shell,
        ..
    } = &mut *runtime;
    let mut enqueue = |event: SessionEvent| sink.send(event).map_err(|_| SinkClosed);
    match mapper.publish_output(registry, shell, normalized, Instant::now(), &mut enqueue) {
        Ok(_) => false,
        Err(HandoffError::Sink(SinkClosed)) => {
            log_category("stopped (sink closed)");
            runtime.stopped = true;
            shared.stop.send_replace(true);
            true
        }
        Err(HandoffError::Identity(_)) => {
            log_category("dropped (unresolved identity)");
            false
        }
    }
}

/// Binds a fresh `SessionKey` for `native_id`, admitting it into the shared
/// registry and either (`re_admit: false`) binding a brand-new fence route or
/// (`re_admit: true`) completing a REST-proven re-admission over an
/// already-quarantined route (T08 acceptance §2's "quarantined routes
/// re-admit only with a fresh key after current proof"). A no-op (registry
/// capacity, or a proof that went stale between this call and the mapper
/// output that requested it — see the module's known-limitation note below)
/// leaves an admitted-but-unbound registry machine in place; §5.5's accepted
/// no-eviction posture means that machine simply sits idle rather than being
/// reclaimed, the same bounded cost every other admission-exhaustion path in
/// this design already accepts.
fn admit_route(runtime: &mut Runtime, native_id: &str, info: &SessionInfo, re_admit: bool) -> bool {
    let created_at = Timestamp::from_epoch_millis(info.time.created);
    let key = runtime.registry.allocate_key();
    let descriptor = Descriptor {
        wire_title: info.title.clone(),
    };
    // OpenCode's persistent SSE stream is trusted to report every tool/turn
    // completion, so this route carries no lease timeout: a healthy stream
    // never leaves a Running badge unconfirmed (`session_state::registry::
    // SessionRegistry::admit_with_key`'s own doc comment).
    if runtime
        .registry
        .admit_with_key(key, descriptor, created_at, None)
        .is_err()
    {
        return false;
    }
    let bound = if re_admit {
        runtime.mapper.complete_re_admission(native_id, key)
    } else {
        runtime.mapper.bind_session(native_id, key)
    };
    if !bound {
        return false;
    }
    let session_id = SessionId::new(KIND, native_id.to_string());
    let parent_id = info
        .parent_id
        .clone()
        .map(|parent| SessionId::new(KIND, parent));
    let project_id = resolve_project_id(&mut runtime.project_cache, &session_id, info);
    runtime
        .mapper
        .bind_identity(key, session_id, parent_id, project_id)
}

/// Resolves a session's project identity through the shared per-session
/// cache. On failure, degrades to the documented uncanonicalized identity so
/// one bad directory never stops the adapter.
fn resolve_project_id<R: DirResolver>(
    project_cache: &mut ProjectIdentityCache<R>,
    session_id: &SessionId,
    info: &SessionInfo,
) -> ProjectId {
    let dir = info
        .location
        .as_ref()
        .map(|l| l.directory.as_str())
        .unwrap_or("");
    match project_cache.resolve(session_id, Path::new(dir)) {
        Ok(id) => id,
        Err(_e) => {
            // FALLBACK-OK: resolution requires the directory to exist
            // (`std::fs::canonicalize` errors otherwise) and spawns `git`,
            // either of which can fail for a session whose directory
            // vanished or is momentarily unreadable. Crashing the whole
            // adapter — and every other tracked session with it — over one
            // session's bad directory would violate the release bar's
            // "other sessions must render correctly" concern far worse than
            // showing this one session under a degraded, uncanonical
            // project identity until its directory (or the resolver) is
            // healthy again.
            ProjectId::from_uncanonicalized(Path::new(dir))
        }
    }
}

/// T10: `SessionInfo::outcome`/`time.idle` never populate on the live server
/// (evidence/T08-list-sessions-completed-shape.md — superseding SPEC.md §5's
/// `outcome`/`time.idle` rule, which this server never satisfies), so
/// "running" is read from the session's newest message instead: not running
/// only once that message is an assistant message carrying `finish` or
/// `error` (`opencode_client::latest_message_finished`). An inconclusive
/// probe (`NotRequested`, `Failed`, or no message yet) defaults to running —
/// the same "unknown means still running" bias the old `unwrap_or(true)`
/// encoded, now applied to a signal that actually reflects server reality.
/// Identical to `mapper::is_running` — both call sites must agree.
fn is_running(messages: &MessageFetch) -> bool {
    match messages {
        MessageFetch::Succeeded(msgs) => !opencode_client::latest_message_finished(msgs),
        MessageFetch::NotRequested | MessageFetch::Failed(_) => true,
    }
}

fn log_category(message: &str) {
    eprintln!("[dashboard] opencode adapter: {message}");
}

/// Translates one `GET /session/{id}/permission` result into the mapper's
/// typed three-way outcome (design §7). `sweep_paced` distinguishes
/// `run_reconcile_sweep`'s naturally rate-limited attempts from
/// `fetch_and_commit_detail`'s event-driven ones — see
/// `PermissionLane::on_reconcile_transport_failed`'s own doc for why that
/// distinction exists.
fn permission_reconcile_fetch(
    result: Result<Vec<PermissionRequest>, GetPermissionsError>,
    sweep_paced: bool,
) -> PermissionReconcileFetch {
    match result {
        Ok(requests) => PermissionReconcileFetch::Current(to_permission_gates(requests)),
        Err(GetPermissionsError::SessionGone) => PermissionReconcileFetch::SessionGone,
        Err(GetPermissionsError::Transport(_)) => {
            PermissionReconcileFetch::TransportFailed { sweep_paced }
        }
    }
}

/// Wire-to-mapper translation for one permission gate. Correlation is
/// always the gate's own `id`, never `source.id` — deviates from the design
/// doc's original "source.id preferred" contract; live-verified necessary
/// (see `mapper.rs::permission_correlation`'s doc for the collision this
/// avoids: a source.id-based correlation can equal a real `ToolId` that
/// `session_state::machine.rs::on_tool_finished` independently auto-clears
/// a wait for, falsely clearing a still-pending sibling gate's badge).
/// Opencode wire knowledge stays in this adapter module, never reaching
/// `mapper_permission.rs`'s pure logic.
fn to_permission_gates(requests: Vec<PermissionRequest>) -> Vec<PermissionGate> {
    requests
        .into_iter()
        .map(|request| PermissionGate {
            correlation: request.id.clone(),
            id: request.id,
        })
        .collect()
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
