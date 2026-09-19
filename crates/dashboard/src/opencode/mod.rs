//! The opencode adapter — the one `HarnessAdapter` implementation V1 ships
//! (`docs/specs/dashboard/client.md` R4). Everything under this module is
//! opencode wire knowledge: REST/SSE mechanics, the tool-call correlation
//! map, action-line rendering, the question heuristic. None of it is
//! visible outside this module except through `SessionEvent`/
//! `SessionSnapshot` — the same boundary any other harness's adapter would
//! cross (`adapter.rs`, `snapshot.rs`).
//!
//! Mechanism (R4): `GET /api/session` (paginated — see the "no pagination
//! loop yet" note on [`OpencodeAdapter::run`] below) for cold-start discovery,
//! `GET /api/event` SSE for latency, and — while T14 has not retired it — a
//! fixed 60-second divergence checker. The checker repeats the session
//! enumeration and newest-message probe without admitting routes, publishing
//! snapshots, or updating health; it compares each REST result with the
//! maintained state and logs coverage to stderr.
//! The SSE task runs a full `list_sessions()` resync on every reconnect
//! ([`run_reconnect_resync`]), replacing the old sweep's staleness and
//! admission roles for reconnects.
//! Permission events carry no sequence number, so one deliberately retained
//! periodic REST dependency remains: [`run_permission_reconcile_loop`] checks
//! the permission lane for the currently tracked session set without doing
//! its own session enumeration (R4; T07/T09 and the bridge precedent recorded
//! in `tasks/2026-09-19-invariant-rebuild-completion/decisions.md`).
//!
//! CONTRACT: OpenCode adapter mutating-writer ordering and divergence checker
//! (`client.md` R4)
//!
//! GUARANTEES:
//!   - Every mapper/registry/publication commit is serialized by [`Shared`]'s
//!     one runtime mutex. Network requests may overlap; the ordering seams
//!     below decide whether their results may commit.
//!   - The temporary divergence checker is read-only by construction: it
//!     reads maintained projections and [`mapper::DetailSnapshot`] fences
//!     before and after each REST observation, and never admits, publishes,
//!     updates health, or advances any generation/fence/watch.
//!   - A checker sample whose existing detail snapshot changes across the
//!     REST observation is `SUPERSEDED` and emits no directional divergence.
//!     The snapshot includes the existing `input_watermark`, which advances
//!     on accepted SSE input, plus the response/detail/sweep fence state.
//!   - Reconnect resync is serialized with the old and new SSE streams inside
//!     `run_sse_loop`. It replaces successfully observed routes and advances
//!     the existing response watermark, invalidating permission and failed-
//!     session retry baselines captured before the resync. It allocates no
//!     competing fence token.
//!   - A per-session message failure leaves a tracked route's last committed
//!     snapshot unchanged, excludes an unobservable new route from admission,
//!     and queues only tracked failures for the single capped retry lane that
//!     runs after the replacement SSE subscription opens.
//!   - Live SSE is durable-sequence ordered. Its permission events additionally
//!     advance `PermissionLane`'s generation, invalidating an older permission
//!     REST response; other SSE mutations and a permission commit are applied
//!     serially to the shared state machine.
//!   - SSE detail refresh owns the detail generation/fence for its
//!     status/metadata response. That response advances the existing response
//!     watermark and invalidates an older permission fetch. Its permission
//!     sub-response and the periodic permission loop order against each other
//!     with `PermissionLane`'s generation; their permission-only writes are
//!     field-disjoint from status/metadata.
//!   - The existing sweep fence remains in the mapper for its independently
//!     owned REST/re-admission proof and detail-supersession invariants; the
//!     checker does not mint or advance it. T14 may remove only checker-local
//!     code, not this independently owned ordering seam.
//!   - The periodic permission loop snapshots only currently tracked native
//!     routes. It never calls `list_sessions()` and cannot admit a route.
//!
//! EXPECTS:
//!   - Removing the temporary checker must preserve the independently owned
//!     SSE detail fence and the response/permission ordering used by the
//!     retained permission loop.
//!   - Checker reads do not resolve project identity, touch failed-resync
//!     retry state, publish through the shell, or send on any runtime watch.
//!
//! T08 wires this runtime onto the sealed T06 [`mapper::OpenCodeIngressMapper`]
//! and the shared `session_state` registry/publication seam
//! (`tasks/2026-09-08-session-state-machine.design.md`): one mutex-serialized
//! [`Runtime`] holds the mapper, the [`crate::session_state::SessionRegistry`],
//! the [`crate::session_state::PublicationShell`], and the project-identity
//! cache.
//!

mod mapper;

use std::collections::HashMap;
use std::io::Write;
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
use crate::snapshot::{
    AttentionState, HarnessKind, ObservationStatus, ProjectId, SessionId, Timestamp,
};

use mapper::{
    HandoffError, MapperOutput, MessageFetch, OpenCodeIngressMapper, PermissionGate,
    PermissionReconcileFetch, RestFailure, RestObservation,
};

/// This adapter's harness tag (`client.md` R1.5/R1.8).
pub(crate) const KIND: HarnessKind = HarnessKind("opencode");

/// R4's temporary divergence-checker interval — fixed and independent of SSE
/// connection state so the live instrument observes both healthy and broken
/// reactive windows.
const DIVERGENCE_CHECK_INTERVAL: Duration = Duration::from_secs(60);
/// The sole periodic REST backstop retained after sweep retirement. Permission
/// events have no sequence number, so a healthy-looking stream cannot reveal a
/// dropped asked/replied frame. Sixty seconds preserves the existing maximum
/// undetected window and request load while decoupling this narrow check from
/// the transitional general sweep (R4; T07/T09).
const PERMISSION_RECONCILE_INTERVAL: Duration = Duration::from_secs(60);
/// Failed reconnect message fetches use one serialized retry lane. The
/// initial attempt is immediate once SSE is back, then failures back off to
/// this cap without creating another reconnect or subscription.
const FAILED_RESYNC_RETRY_INITIAL_BACKOFF: Duration = Duration::from_millis(500);
const FAILED_RESYNC_RETRY_MAX_BACKOFF: Duration = Duration::from_secs(30);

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
    failed_resyncs: HashMap<String, FailedResync>,
    /// Set once a sink enqueue fails. A typed stop condition (T08 acceptance
    /// §4): every task checks this before doing further work, so no later
    /// input or concurrent task can overtake the pending output that closed
    /// the sink, and no false `Gone` cleanup is ever attempted afterward.
    stopped: bool,
}

#[derive(Debug, Clone)]
struct FailedResync {
    info: SessionInfo,
    next_attempt: Instant,
    backoff: Duration,
}

impl FailedResync {
    fn new(info: SessionInfo) -> Self {
        Self {
            info,
            next_attempt: Instant::now(),
            backoff: FAILED_RESYNC_RETRY_INITIAL_BACKOFF,
        }
    }
}

impl Runtime {
    fn new() -> Self {
        Self {
            mapper: OpenCodeIngressMapper::new(),
            registry: SessionRegistry::new(),
            shell: PublicationShell::new(NullSink),
            project_cache: ProjectIdentityCache::new(GitDirResolver),
            failed_resyncs: HashMap::new(),
            stopped: false,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MaintainedTurn {
    Absent,
    Running,
    Finished,
    Unknown,
}

impl MaintainedTurn {
    fn label(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Running => "running",
            Self::Finished => "finished",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MaintainedSample {
    turn: MaintainedTurn,
    generation: mapper::DetailSnapshot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CheckerRestObservation {
    Running,
    Finished,
    Unavailable(&'static str),
}

impl CheckerRestObservation {
    fn label(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Finished => "finished",
            Self::Unavailable(_) => "unavailable",
        }
    }

    fn basis(self) -> &'static str {
        match self {
            Self::Running | Self::Finished => "latest-message probe succeeded",
            Self::Unavailable(basis) => basis,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DivergenceClass {
    Agree,
    UnderReport,
    OverReport,
    Incomparable,
    Superseded,
    Unresolved,
}

impl DivergenceClass {
    fn label(self) -> &'static str {
        match self {
            Self::Agree => "AGREE",
            Self::UnderReport => "UNDER-REPORT",
            Self::OverReport => "OVER-REPORT",
            Self::Incomparable => "INCOMPARABLE",
            Self::Superseded => "SUPERSEDED",
            Self::Unresolved => "UNRESOLVED",
        }
    }
}

#[derive(Debug, Default)]
struct CheckerCoverage {
    successful_comparisons: u64,
    incomparable: u64,
    superseded: u64,
    unresolved: u64,
    under_report: u64,
    over_report: u64,
    unresolved_since: HashMap<String, Instant>,
    unresolved_seen: std::collections::HashSet<String>,
}

impl CheckerCoverage {
    fn begin_pass(&mut self) {
        self.unresolved_seen.clear();
    }

    fn record(&mut self, native_id: &str, class: DivergenceClass, observed_at: Instant) {
        match class {
            DivergenceClass::Agree => {
                self.successful_comparisons += 1;
                self.unresolved_since.remove(native_id);
            }
            DivergenceClass::UnderReport => {
                self.successful_comparisons += 1;
                self.under_report += 1;
                self.unresolved_since.remove(native_id);
            }
            DivergenceClass::OverReport => {
                self.successful_comparisons += 1;
                self.over_report += 1;
                self.unresolved_since.remove(native_id);
            }
            DivergenceClass::Incomparable => {
                self.incomparable += 1;
                self.unresolved_since.remove(native_id);
            }
            DivergenceClass::Superseded => {
                self.superseded += 1;
                self.unresolved_since.remove(native_id);
            }
            DivergenceClass::Unresolved => {
                self.unresolved += 1;
                self.unresolved_seen.insert(native_id.to_string());
                self.unresolved_since
                    .entry(native_id.to_string())
                    .or_insert(observed_at);
            }
        }
    }

    fn finish_pass(&mut self) {
        self.unresolved_since
            .retain(|native_id, _| self.unresolved_seen.contains(native_id));
    }

    fn unresolved_persisting_ids(&self, now: Instant) -> Vec<String> {
        let mut ids = self
            .unresolved_since
            .iter()
            .filter(|(_, since)| {
                now.saturating_duration_since(**since) > FAILED_RESYNC_RETRY_MAX_BACKOFF
            })
            .map(|(native_id, _)| native_id.clone())
            .collect::<Vec<_>>();
        ids.sort();
        ids
    }

    fn log_summary_to<W: Write + ?Sized>(&self, sink: &mut W) {
        let persisting_ids = self.unresolved_persisting_ids(Instant::now());
        let _ = writeln!(
            sink,
            "[dashboard] opencode divergence summary: successful_comparisons={} incomparable={} superseded={} unresolved={} under_report={} over_report={} unresolved_active={} unresolved_persisting={} unresolved_persisting_ids={persisting_ids:?}",
            self.successful_comparisons,
            self.incomparable,
            self.superseded,
            self.unresolved,
            self.under_report,
            self.over_report,
            self.unresolved_since.len(),
            persisting_ids.len(),
        );
    }
}

/// Shared handle the checker/SSE/heartbeat/retry tasks all hold. `stop` is a
/// `watch` (not a `Notify`) deliberately: a watch value is always observable
/// regardless of timing, so a task that only checks it occasionally (e.g.
/// between SSE frames, or once per checker pass) can never miss the transition —
/// unlike `Notify`, whose wakeup is lost if nothing is waiting the instant it
/// fires. The readiness watch prevents failed-session retries from running
/// while the replacement global SSE subscription is absent.
struct Shared {
    runtime: Mutex<Runtime>,
    stop: watch::Sender<bool>,
    sse_ready: watch::Sender<bool>,
    retry_wake: watch::Sender<u64>,
    initial_resync_done: watch::Sender<bool>,
}

impl Shared {
    fn new() -> Self {
        let (stop, _rx) = watch::channel(false);
        let (sse_ready, _rx) = watch::channel(false);
        let (retry_wake, _rx) = watch::channel(0_u64);
        let (initial_resync_done, _rx) = watch::channel(false);
        Self {
            runtime: Mutex::new(Runtime::new()),
            stop,
            sse_ready,
            retry_wake,
            initial_resync_done,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Runtime> {
        self.runtime
            .lock()
            .expect("opencode adapter runtime mutex poisoned")
    }

    fn wake_retries(&self) {
        self.retry_wake.send_modify(|generation| {
            *generation = generation
                .checked_add(1)
                .expect("OpenCode retry wake generation exhausted");
        });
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

    /// Starts the temporary divergence checker, permission backstop, SSE
    /// listener, failed-session retry lane, and heartbeat lane as independent
    /// tasks sharing one [`Shared`] runtime. None depends on another's health
    /// for liveness, but all stop cooperatively the moment any one observes
    /// the sink close (`Shared::stop`).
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

            let checker_handle =
                tokio::spawn(run_divergence_checker(client.clone(), shared.clone()));
            let permission_handle = tokio::spawn(run_permission_reconcile_loop(
                client.clone(),
                shared.clone(),
                sink.clone(),
            ));
            let retry_handle = tokio::spawn(run_failed_resync_retry_loop(
                client.clone(),
                shared.clone(),
                sink.clone(),
            ));
            let sse_handle =
                tokio::spawn(run_sse_loop(client, shared.clone(), sink.clone(), health));
            let heartbeat_handle = tokio::spawn(run_heartbeat_loop(shared, sink));

            let _ = tokio::join!(
                checker_handle,
                permission_handle,
                retry_handle,
                sse_handle,
                heartbeat_handle
            );
        })
    }
}

/// One read-only divergence pass for the temporary R4 instrument. REST drives
/// the sample set: every session returned by enumeration is probed, including
/// routes the reactive path has never admitted. Maintained state and the
/// existing detail snapshot are captured before the list request; the same
/// snapshot is read after each newest-message probe. No mapper, registry,
async fn run_divergence_check_once(
    client: &Client,
    shared: &Shared,
    coverage: &mut CheckerCoverage,
) -> bool {
    // One production log seam: the pass buffers its lines, then binds the
    // complete buffer to stderr here, never stdout. Tests call the `_to` seam
    // with a buffer to pin line/summary content without process fd capture.
    let mut sink = Vec::new();
    let stopped = run_divergence_check_once_to(client, shared, coverage, &mut sink).await;
    eprint!("{}", String::from_utf8_lossy(&sink));
    stopped
}

async fn run_divergence_check_once_to<W: Write + ?Sized>(
    client: &Client,
    shared: &Shared,
    coverage: &mut CheckerCoverage,
    sink: &mut W,
) -> bool {
    let baselines = {
        let runtime = shared.lock();
        if runtime.stopped {
            return true;
        }
        maintained_samples(&runtime)
    };
    coverage.begin_pass();

    match client.list_sessions().await {
        Ok(sessions) => {
            for info in sessions {
                let baseline = baselines
                    .get(&info.id)
                    .copied()
                    .unwrap_or(MaintainedSample {
                        turn: MaintainedTurn::Absent,
                        generation: mapper::DetailSnapshot::Absent,
                    });
                let rest = match client.list_latest_message(&info.id).await {
                    Ok(messages) => {
                        let probe = MessageFetch::Succeeded(messages);
                        if is_running(&probe) {
                            CheckerRestObservation::Running
                        } else {
                            CheckerRestObservation::Finished
                        }
                    }
                    Err(_) => CheckerRestObservation::Unavailable(
                        "latest-message probe transport failure",
                    ),
                };
                let superseded = {
                    let runtime = shared.lock();
                    if runtime.stopped {
                        return true;
                    }
                    runtime.mapper.detail_snapshot(&info.id) != baseline.generation
                };
                let class = classify_divergence(baseline.turn, rest, superseded);
                coverage.record(&info.id, class, Instant::now());
                log_divergence_sample_to(sink, &info.id, class, baseline.turn, rest);
            }
        }
        Err(_) => {
            // The list itself is the fresh REST observation for every route
            // that was maintained before the request. A failed list never
            // becomes agreement; it is an explicit incomparable sample.
            for (native_id, baseline) in baselines {
                let superseded = {
                    let runtime = shared.lock();
                    if runtime.stopped {
                        return true;
                    }
                    runtime.mapper.detail_snapshot(&native_id) != baseline.generation
                };
                let rest =
                    CheckerRestObservation::Unavailable("session enumeration transport failure");
                let class = classify_divergence(baseline.turn, rest, superseded);
                coverage.record(&native_id, class, Instant::now());
                log_divergence_sample_to(sink, &native_id, class, baseline.turn, rest);
            }
        }
    }
    coverage.finish_pass();
    coverage.log_summary_to(sink);
    false
}
async fn run_divergence_checker(client: Arc<Client>, shared: Arc<Shared>) {
    let mut coverage = CheckerCoverage::default();
    let mut stop_rx = shared.stop.subscribe();
    let mut initial_resync_rx = shared.initial_resync_done.subscribe();
    loop {
        if *stop_rx.borrow() {
            return;
        }
        if !*initial_resync_rx.borrow() {
            tokio::select! {
                _ = stop_rx.changed() => return,
                changed = initial_resync_rx.changed() => {
                    if changed.is_err() {
                        return;
                    }
                }
            }
            continue;
        }
        if run_divergence_check_once(&client, &shared, &mut coverage).await {
            return;
        }
        tokio::select! {
            _ = stop_rx.changed() => return,
            _ = tokio::time::sleep(DIVERGENCE_CHECK_INTERVAL) => {}
        }
    }
}

fn maintained_samples(runtime: &Runtime) -> HashMap<String, MaintainedSample> {
    runtime
        .mapper
        .tracked_native_ids()
        .into_iter()
        .map(|native_id| {
            let turn = runtime
                .mapper
                .key_for_native(&native_id)
                .and_then(|key| runtime.registry.cached_projection(key))
                .map_or(MaintainedTurn::Absent, |projection| {
                    if projection.observation == ObservationStatus::Unavailable {
                        MaintainedTurn::Unknown
                    } else if matches!(projection.attention, AttentionState::Running { .. }) {
                        MaintainedTurn::Running
                    } else {
                        MaintainedTurn::Finished
                    }
                });
            (
                native_id.clone(),
                MaintainedSample {
                    turn,
                    generation: runtime.mapper.detail_snapshot(&native_id),
                },
            )
        })
        .collect()
}

fn classify_divergence(
    maintained: MaintainedTurn,
    rest: CheckerRestObservation,
    superseded: bool,
) -> DivergenceClass {
    if superseded {
        // Superseded is deliberately first: a raced unknown sample is not
        // evidence of unresolved persistence, and a raced failed probe is not
        // a stable incomparable observation.
        return DivergenceClass::Superseded;
    }
    match rest {
        CheckerRestObservation::Unavailable(_) => DivergenceClass::Incomparable,
        CheckerRestObservation::Running => match maintained {
            MaintainedTurn::Unknown => DivergenceClass::Unresolved,
            MaintainedTurn::Running => DivergenceClass::Agree,
            MaintainedTurn::Absent | MaintainedTurn::Finished => DivergenceClass::UnderReport,
        },
        CheckerRestObservation::Finished => match maintained {
            MaintainedTurn::Unknown => DivergenceClass::Unresolved,
            MaintainedTurn::Running => DivergenceClass::OverReport,
            MaintainedTurn::Absent | MaintainedTurn::Finished => DivergenceClass::Agree,
        },
    }
}

fn log_divergence_sample_to<W: Write + ?Sized>(
    sink: &mut W,
    native_id: &str,
    class: DivergenceClass,
    maintained: MaintainedTurn,
    rest: CheckerRestObservation,
) {
    if class == DivergenceClass::Agree {
        return;
    }
    let _ = writeln!(
        sink,
        "[dashboard] opencode divergence: native_session_id={} class={} maintained={} rest={} basis={}",
        native_id,
        class.label(),
        maintained.label(),
        rest.label(),
        rest.basis(),
    );
}
/// Reconciles the permission lane independently of the transitional general
/// sweep. Each pass captures the route's existing permission/REST baseline
/// before issuing network requests, so reconnect resync, live permission SSE,
/// detail refresh, or another REST writer can invalidate an in-flight result.
async fn run_permission_reconcile_loop(
    client: Arc<Client>,
    shared: Arc<Shared>,
    sink: UnboundedSender<SessionEvent>,
) {
    let mut stop_rx = shared.stop.subscribe();
    loop {
        if *stop_rx.borrow() {
            return;
        }

        let targets = {
            let runtime = shared.lock();
            if runtime.stopped {
                return;
            }
            runtime
                .mapper
                .tracked_native_ids()
                .into_iter()
                .filter_map(|native_id| {
                    let snapshot = runtime.mapper.detail_snapshot(&native_id);
                    runtime
                        .mapper
                        .begin_permission_reconcile_at(&native_id, Some(snapshot))
                        .map(|token| (native_id, token))
                })
                .collect::<Vec<_>>()
        };

        for (native_id, token) in targets {
            let result = client.get_permissions(&native_id).await;
            let mut runtime = shared.lock();
            if runtime.stopped {
                return;
            }
            let output = runtime.mapper.apply_permission_reconcile(
                &native_id,
                token,
                permission_reconcile_fetch(result, true),
                Timestamp::now(),
            );
            if commit_and_signal(&shared, &mut runtime, &output, &sink) {
                return;
            }
        }

        tokio::select! {
            _ = stop_rx.changed() => return,
            _ = tokio::time::sleep(PERMISSION_RECONCILE_INTERVAL) => {}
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
    // T11/T13: the initial connection and every replacement subscription
    // perform the same serialized resync first. This preserves cold-start
    // enumeration/admission while keeping one reactive mechanism.
    let mut reconnecting = true;
    loop {
        if *stop_rx.borrow() {
            return;
        }

        if reconnecting {
            // The retry lane is only allowed to run while this replacement
            // subscription is live. A reconnect resync therefore starts with
            // readiness withdrawn, even if a prior stream ended unusually.
            shared.sse_ready.send_replace(false);
            // This await is deliberately sequential in the SSE task. The old
            // stream has ended, and `client.events()` below cannot begin
            // until every REST observation has committed. `resync_session`
            // may bypass the sweep-owned fence only while this remains true.
            let initial_resync = !*shared.initial_resync_done.borrow();
            let outcome = tokio::select! {
                _ = stop_rx.changed() => return,
                outcome = run_reconnect_resync(&client, &shared, &sink) => outcome,
            };
            match outcome {
                ReconnectResync::Complete => {
                    if initial_resync {
                        shared.initial_resync_done.send_replace(true);
                    }
                }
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
                shared.sse_ready.send_replace(true);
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
                        // timeout: log-worthy but not fatal to the loop. The
                        // temporary checker is diagnostic only; reconnect
                        // resync remains the reactive correctness path.
                        Ok(Some(Err(_parse_err))) => continue,
                        Ok(None) | Err(_) => break,
                    }
                }
                shared.sse_ready.send_replace(false);
            }
            Err(e) => {
                shared.sse_ready.send_replace(false);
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

/// T11: on SSE reconnect, the reactive resync replaces the old sweep's
/// staleness-correction and new-route-admission roles for the reconnect path —
/// the same enumeration call cold start uses (`client.list_sessions()`),
/// unfiltered by running state, confirmed live to include finished sessions,
/// admitting any not-yet-tracked native id the same way `admit_route` does for
/// cold start and replacing every listed session's REST-derived state directly
/// via `resync_session` (mapper.rs). That path allocates no fence token because
/// the caller awaits it with the old SSE connection torn down and the new one
/// not yet subscribed; it advances the existing response watermark for each
/// successful route, invalidating older permission and retry baselines.
///
/// A global list failure leaves existing state untouched and returns `Retry`;
/// the SSE loop backs off and retries the complete resync without opening a
/// new subscription. A per-session message failure is selective: already
/// tracked routes keep their prior snapshot and enter the isolated retry lane,
/// while an untracked route is not admitted without a current message
/// observation. Healthy listed routes still commit and the SSE subscription
/// reopens immediately.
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
            eprintln!("[dashboard] opencode adapter: reconnect resync list failed: {e}");
            return ReconnectResync::Retry;
        }
    };

    let mut messages = HashMap::with_capacity(sessions.len());
    for info in &sessions {
        match resync_message_fetch(client, &info.id).await {
            Ok(fetch) => {
                messages.insert(info.id.clone(), fetch);
            }
            Err(e) => {
                eprintln!(
                    "[dashboard] opencode adapter: reconnect resync message fetch failed for {}: {e}",
                    info.id
                );
            }
        }
    }

    let mut runtime = shared.lock();
    if runtime.stopped {
        return ReconnectResync::Stop;
    }
    for info in &sessions {
        let Some(fetch) = messages.remove(&info.id) else {
            if runtime.mapper.key_for_native(&info.id).is_some() {
                schedule_failed_resync(&mut runtime, info);
                let output = runtime.mapper.resync_session(
                    &info.id,
                    info,
                    &MessageFetch::Failed(RestFailure::Transport),
                    Timestamp::now(),
                );
                if commit_and_signal(shared, &mut runtime, &output, sink) {
                    return ReconnectResync::Stop;
                }
            } else {
                // A failed observation cannot admit a route whose state is
                // unobservable. Do not leave a stale retry for a route that
                // was never tracked.
                runtime.failed_resyncs.remove(&info.id);
            }
            continue;
        };

        runtime.failed_resyncs.remove(&info.id);
        if runtime.mapper.key_for_native(&info.id).is_none()
            && !admit_route(&mut runtime, &info.id, info, false)
        {
            // Admission failed (registry at capacity) — nothing to resync
            // for this native id; the same bounded-cost posture every other
            // admission-exhaustion path already accepts.
            continue;
        }
        let output = runtime
            .mapper
            .resync_session(&info.id, info, &fetch, Timestamp::now());
        if commit_and_signal(shared, &mut runtime, &output, sink) {
            return ReconnectResync::Stop;
        }
    }
    shared.wake_retries();
    ReconnectResync::Complete
}

fn schedule_failed_resync(runtime: &mut Runtime, info: &SessionInfo) {
    let now = Instant::now();
    if let Some(retry) = runtime.failed_resyncs.get_mut(&info.id) {
        retry.info = info.clone();
        retry.next_attempt = now;
    } else {
        runtime
            .failed_resyncs
            .insert(info.id.clone(), FailedResync::new(info.clone()));
    }
}
#[derive(Debug)]
enum FailedResyncPlan {
    Wait(Duration),
    Attempt {
        native_id: String,
        info: Box<SessionInfo>,
        token: mapper::DetailToken,
    },
}

/// Retries only tracked sessions whose reconnect message observation failed.
/// The lane has one worker, is gated on a live replacement SSE subscription,
/// and reuses the existing detail generation plus response watermark. Its
/// pre-fetch token therefore rejects a response superseded by SSE, another
/// detail response, or a later reconnect resync.
async fn run_failed_resync_retry_loop(
    client: Arc<Client>,
    shared: Arc<Shared>,
    sink: UnboundedSender<SessionEvent>,
) {
    let mut stop_rx = shared.stop.subscribe();
    let mut ready_rx = shared.sse_ready.subscribe();
    let mut wake_rx = shared.retry_wake.subscribe();

    loop {
        if *stop_rx.borrow() {
            return;
        }
        if !*ready_rx.borrow() {
            tokio::select! {
                _ = stop_rx.changed() => return,
                result = ready_rx.changed() => {
                    if result.is_err() {
                        return;
                    }
                }
            }
            continue;
        }

        let plan = {
            let mut runtime = shared.lock();
            if runtime.stopped {
                return;
            }
            let now = Instant::now();
            let candidate = runtime
                .failed_resyncs
                .iter()
                .min_by_key(|(_, retry)| retry.next_attempt)
                .map(|(native_id, retry)| {
                    (native_id.clone(), retry.next_attempt, retry.info.clone())
                });
            match candidate {
                Some((native_id, next_attempt, info)) if next_attempt > now => {
                    Some(FailedResyncPlan::Wait(next_attempt.duration_since(now)))
                }
                Some((native_id, _next_attempt, info)) => {
                    let snapshot = runtime.mapper.detail_snapshot(&native_id);
                    match runtime.mapper.begin_detail_refresh_at(&native_id, snapshot) {
                        Some(refresh) => Some(FailedResyncPlan::Attempt {
                            native_id,
                            info: Box::new(info),
                            token: refresh.token,
                        }),
                        None => {
                            runtime.failed_resyncs.remove(&native_id);
                            None
                        }
                    }
                }
                None => None,
            }
        };

        match plan {
            None => {
                tokio::select! {
                    _ = stop_rx.changed() => return,
                    result = ready_rx.changed() => {
                        if result.is_err() {
                            return;
                        }
                    }
                    result = wake_rx.changed() => {
                        if result.is_err() {
                            return;
                        }
                    }
                }
            }
            Some(FailedResyncPlan::Wait(wait)) => {
                tokio::select! {
                    _ = stop_rx.changed() => return,
                    result = ready_rx.changed() => {
                        if result.is_err() {
                            return;
                        }
                    }
                    result = wake_rx.changed() => {
                        if result.is_err() {
                            return;
                        }
                    }
                    _ = tokio::time::sleep(wait) => {}
                }
            }
            Some(FailedResyncPlan::Attempt {
                native_id,
                info,
                token,
            }) => {
                let result = tokio::select! {
                    _ = stop_rx.changed() => return,
                    result = resync_message_fetch(&client, &native_id) => result,
                };
                let mut runtime = shared.lock();
                if runtime.stopped {
                    return;
                }
                match result {
                    Ok(messages) => {
                        let observation = RestObservation::Detail {
                            native_id: native_id.clone(),
                            token,
                            info: Ok(*info),
                            messages,
                            observed_at: Timestamp::now(),
                        };
                        let output = runtime.mapper.map_rest_observation(observation);
                        let accepted = !output.events.is_empty();
                        if commit_and_signal(&shared, &mut runtime, &output, &sink) {
                            return;
                        }
                        if accepted {
                            runtime.failed_resyncs.remove(&native_id);
                        } else if let Some(retry) = runtime.failed_resyncs.get_mut(&native_id) {
                            retry.next_attempt = Instant::now() + retry.backoff;
                            retry.backoff =
                                (retry.backoff * 2).min(FAILED_RESYNC_RETRY_MAX_BACKOFF);
                        }
                    }
                    Err(e) => {
                        eprintln!(
                            "[dashboard] opencode adapter: failed resync retry failed for {}: {e}",
                            native_id
                        );
                        let observation = RestObservation::Detail {
                            native_id: native_id.clone(),
                            token,
                            info: Ok((*info).clone()),
                            messages: MessageFetch::Failed(RestFailure::Transport),
                            observed_at: Timestamp::now(),
                        };
                        let output = runtime.mapper.map_rest_observation(observation);
                        if commit_and_signal(&shared, &mut runtime, &output, &sink) {
                            return;
                        }
                        if let Some(retry) = runtime.failed_resyncs.get_mut(&native_id) {
                            retry.next_attempt = Instant::now() + retry.backoff;
                            retry.backoff =
                                (retry.backoff * 2).min(FAILED_RESYNC_RETRY_MAX_BACKOFF);
                        }
                    }
                }
            }
        }
    }
}

/// T10-corrected probe-then-fetch message shape for one resync-listed session
/// — mirrors `fetch_and_commit_detail`'s identical dance (see that comment for
/// why): a cheap `?limit=1` probe decides whether the turn is done before
/// paying for the full `GET /message` history a finished session's card needs.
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
            match client.list_latest_message(native_id).await {
                Ok(msgs) => {
                    let probe = MessageFetch::Succeeded(msgs);
                    if !is_running(&probe) {
                        match client.list_messages(native_id).await {
                            Ok(msgs) => MessageFetch::Succeeded(msgs),
                            Err(_) => MessageFetch::Failed(RestFailure::Transport),
                        }
                    } else {
                        MessageFetch::NotRequested
                    }
                }
                Err(_) => MessageFetch::Failed(RestFailure::Transport),
            }
        }
        Err(_) => MessageFetch::Failed(RestFailure::Transport),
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
            // unbound; the frame that triggered this fetch is simply dropped.
            // The reactive reconnect resync or a later SSE frame can retry it.
            Err(_) => return false,
            // FALLBACK-OK: tasks/2026-09-10-turn-boundary-fence-race-implementation.plan.md §6 —
            // a route admitted while this fetch was in flight belongs to newer
            // state; drop this response without retrying it.
            _ if matches!(detail_snapshot, mapper::DetailSnapshot::Absent) => return false,
            _ => {}
        }
    }

    // This call site is event-driven (can fire many times in a burst under
    // a gap storm), unlike the periodic backstop — a `TransportFailed` here
    // never counts toward the failure bound
    // (`permission_reconcile_fetch`'s `periodic_paced: false`).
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
/// typed three-way outcome (design §7). `periodic_paced` distinguishes the
/// naturally rate-limited permission backstop from `fetch_and_commit_detail`'s
/// event-driven attempts — see
/// `PermissionLane::on_reconcile_transport_failed` for why that distinction
/// exists.
fn permission_reconcile_fetch(
    result: Result<Vec<PermissionRequest>, GetPermissionsError>,
    periodic_paced: bool,
) -> PermissionReconcileFetch {
    match result {
        Ok(requests) => PermissionReconcileFetch::Current(to_permission_gates(requests)),
        Err(GetPermissionsError::SessionGone) => PermissionReconcileFetch::SessionGone,
        Err(GetPermissionsError::Transport(_)) => {
            PermissionReconcileFetch::TransportFailed { periodic_paced }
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
