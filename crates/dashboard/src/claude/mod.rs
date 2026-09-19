//! The Claude hook adapter — T03 (see `crates/dashboard/src/claude/DESIGN.md`).
//!
//! This module is the second [`HarnessAdapter`] implementation: it turns T02's
//! typed, versioned `ClaudeIpcEnvelope` records (written to a user-scoped Unix
//! socket by the `hook` helper, decoded from the wire by `wire::decode_envelope`)
//! into whole provider-neutral [`SessionEvent`]s. The layered split is the
//! design's Candidate B:
//!
//! - [`hook`] (T02, consumed unchanged) — parsing and best-effort delivery.
//! - [`wire`] — decoding one bounded newline-delimited envelope, strictly.
//! - [`mapper`] (T05) — the sealed Claude-to-canonical ingress mapper.
//! - [`command`] (T04) — the `agentgrid claude-hook` helper command.
//! - [`listener`] (T04) — the user-scoped Unix listener for startup.
//! - this module (T08) — the `HarnessAdapter` channel loop: owns runtime
//!   admission/identity binding and drives every envelope and heartbeat
//!   through [`mapper::ClaudeIngressMapper::map_and_publish`]/
//!   [`mapper::ClaudeIngressMapper::heartbeat_tick`] onto the shared
//!   `session_state` reducer/registry/publication seam
//!   (`tasks/2026-09-08-session-state-machine.design.md`).
//!
//! T04 provides the listener, process dispatch, and dashboard startup wiring;
//! this module never opens a socket.
//!
//! CONTRACT: ClaudeAdapter (T03/T08/T16; `docs/specs/dashboard/claude.md` R13-R17;
//! `crates/dashboard/src/claude/DESIGN.md`)
//!
//! GUARANTEES:
//!   - Implements [`HarnessAdapter`] with `HarnessKind("claude")` and exposes
//!     [`ClaudeAdapter::channel`], an unbounded channel on which T04 submits
//!     typed T02 envelopes in receipt order.
//!   - Processes envelopes serially in channel order; every native route,
//!     including a child route, binds the exact identity observed by its own
//!     hook. A contradictory tuple is retained as `IDENTITY_CHANGED` and
//!     remains incomparable; it is never silently rebound.
//!   - Runs a read-only PID checker alongside the existing heartbeat. Its only
//!     outcomes are `PID_ALIVE`, `PID_DEAD`, `RECYCLED_PID`, and
//!     `INCOMPARABLE`; raw lease categories are logged separately as a
//!     cross-product. The checker never publishes, removes, admits, finalizes
//!     `Gone`, advances heartbeat scheduling, or mutates health.
//!   - Keeps the Claude lease and synthetic heartbeat authoritative in this
//!     step; no display/publication behavior is changed.
//!   - T17's deletion gate remains responsible for death-versus-late-envelope
//!     ordering and the single terminal publication: a late hook after a death
//!     observation must not resurrect the route, and exactly one terminal
//!     publication is allowed. T17 must cite T15's verified ten-minute lease
//!     (`MAX_LIFETIME_MILLIS`), not the stale design-document figure.

//!
//!   - Every validated envelope's native route is admitted/bound before
//!     exactly one mapper handoff; the shared reducer remains semantic owner.
//!   - Runs the existing 30-second heartbeat lane against the same task-local
//!     mapper/registry/publication state.
//!   - Stops cleanly when input closes, and stops immediately when the sink
//!     closes; it never fabricates a `Gone`.
//!

//! EXPECTS:
//!   - T04 to decode socket lines with [`decode_envelope`] and to own socket
//!     listening, startup order, and process-level command dispatch.
//!
//! FAILURE BEHAVIOR:
//!   - An unknown-protocol envelope is dropped with a category-only log line
//!     (never the envelope's values); the sink is best-effort — a closed
//!     consumer ends sends, not the task.
//!   - A route admitted at [`crate::session_state::MAX_SESSION_MACHINES`]
//!     capacity, or a mapper/identity refusal, is a category-only drop of that
//!     one envelope; other sessions are unaffected.
//!
//! DOES NOT:
//!   - Own the listener, configuration, persistence, session control, or
//!     authenticated completeness claims, and never touches Claude
//!     configuration.
//!   - Open a transcript file itself. `transcript_path` is a field this
//!     module's typed envelope carries like any other (`hook::ClaudeEvent::
//!     SessionStart`/`SubagentStart`, `tasks/2026-09-16-session-metadata/
//!     design.md` P2); opening it and folding its facts into a companion
//!     `SessionMetadataUpdated` event is entirely the sealed
//!     [`mapper::ClaudeIngressMapper`]'s private business (see its own
//!     CONTRACT and `claude::transcript_tail`/`transcript_decode`/
//!     `transcript_state`) — this loop still just routes envelopes through
//!     `map_and_publish`.
//!   - Widen or bypass the sealed T05 mapper/T04 registry/publication APIs —
//!     this module calls only their public handoffs.

mod action_line;
pub mod command;
pub mod hook;
pub mod listener;
mod mapper;
mod transcript_decode;
mod transcript_state;
mod transcript_tail;
pub mod wire;

use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::task::JoinHandle;

use crate::adapter::{HarnessAdapter, SessionEvent};
use crate::project_identity::{DirResolver, GitDirResolver, ProjectIdentityCache};
use crate::session_state::{
    Descriptor, PublicationOutput, PublicationShell, PublicationSink, SessionRegistry, SinkClosed,
    HEARTBEAT_INTERVAL, MAX_LIFETIME_MILLIS,
};
use crate::snapshot::{HarnessKind, ProjectId, SessionId, Timestamp};

use mapper::{ClaudeIngressMapper, HandoffError};

/// This adapter's harness tag (`client.md` R1.5/R1.8) — every Claude
/// `SessionId` this module emits is keyed under it.
pub(crate) const KIND: HarnessKind = HarnessKind("claude");

/// The public hook/envelope APIs the runtime needs, re-exported from the
/// `hook` module (`docs/specs/dashboard/claude.md` R13-R16).
pub use hook::{
    capture_process_identity, deliver, deliver_to, parse_hook_input,
    parse_hook_input_with_identity, serialize_envelope, ClaudeEvent, ClaudeHookRecord,
    ClaudeIpcEnvelope, DeliveryOutcome, DropReason, EnvelopeSerializeError, IdentityUnknownReason,
    ParseOutcome, ProcessIdentity, ReceivedAt, SessionEndReason, SessionStartSource,
    ENVELOPE_PROTOCOL_VERSION, MAX_CWD_LEN, MAX_ENVELOPE_BYTES, MAX_FIELD_BYTES,
    MAX_HOOK_INPUT_BYTES, MAX_LABEL_LEN, MAX_PROCESS_BIRTH_ID_LEN, MAX_SESSION_ID_LEN,
    MAX_TRANSCRIPT_PATH_LEN, TRUNCATION_MARKER,
};

/// The public T03 wire decoder T04 calls after reading one socket line.
pub use wire::{decode_envelope, DecodeError};

/// The T04 helper command (`agentgrid claude-hook`) and the T04 listener.
pub use command::ClaudeHookCommand;
pub use listener::{ClaudeListener, ListenerError};

/// The generic `PublicationShell` sink this adapter never actually drives:
/// every publish this runtime performs goes through
/// [`mapper::ClaudeIngressMapper::map_and_publish`]/`heartbeat_tick`'s
/// identified `enqueue` closure, which writes straight to the real
/// `UnboundedSender<SessionEvent>` — `PublicationShell`'s own `S` sink exists
/// only to satisfy its generic bound and is never called on this path.
#[derive(Debug, Default)]
struct NullSink;

impl PublicationSink for NullSink {
    fn enqueue(&mut self, _output: PublicationOutput) -> Result<(), SinkClosed> {
        Ok(())
    }
}
/// Process identity checks run alongside the existing heartbeat while the
/// ten-minute lease remains authoritative (T16, step one). Thirty seconds
/// matches the retained heartbeat cadence, yielding twenty observations over
/// the verified ten-minute lease window without adding a second faster timer.
/// Each route costs one `kill(pid, 0)` plus one birth-time sample per tick;
/// this is deliberately bounded to the existing heartbeat cadence and is
/// diagnostic only.
const PID_CHECK_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum ProcessProbeClass {
    PidAlive,
    PidDead,
    RecycledPid,
    Incomparable,
}

impl ProcessProbeClass {
    fn label(self) -> &'static str {
        match self {
            Self::PidAlive => "PID_ALIVE",
            Self::PidDead => "PID_DEAD",
            Self::RecycledPid => "RECYCLED_PID",
            Self::Incomparable => "INCOMPARABLE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum RawLeaseCategory {
    AttentionBearing,
    ExpiredOrStale,
    Idle,
    Unknown,
}

impl RawLeaseCategory {
    fn label(self) -> &'static str {
        match self {
            Self::AttentionBearing => "attention_bearing",
            Self::ExpiredOrStale => "expired_or_stale",
            Self::Idle => "idle",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ProbeObservation {
    Exists { birth: String },
    NoProcess,
    PermissionDenied,
    OtherError,
    ExitedBetweenReads,
}

pub(crate) fn classify_process_probe(
    captured: &ProcessIdentity,
    route_identity_changed: bool,
    observation: &ProbeObservation,
) -> ProcessProbeClass {
    if route_identity_changed {
        return ProcessProbeClass::Incomparable;
    }
    let ProcessIdentity::Known {
        birth: captured_birth,
        ..
    } = captured
    else {
        return ProcessProbeClass::Incomparable;
    };
    match observation {
        ProbeObservation::Exists { birth } if birth == captured_birth => {
            ProcessProbeClass::PidAlive
        }
        ProbeObservation::Exists { .. } => ProcessProbeClass::RecycledPid,
        ProbeObservation::NoProcess => ProcessProbeClass::PidDead,
        ProbeObservation::PermissionDenied
        | ProbeObservation::OtherError
        | ProbeObservation::ExitedBetweenReads => ProcessProbeClass::Incomparable,
    }
}

trait ProcessProbe {
    fn probe(&self, identity: &ProcessIdentity) -> ProbeObservation;
}

#[derive(Debug, Default)]
struct DarwinProcessProbe;

impl ProcessProbe for DarwinProcessProbe {
    fn probe(&self, identity: &ProcessIdentity) -> ProbeObservation {
        let ProcessIdentity::Known { pid, .. } = identity else {
            return ProbeObservation::OtherError;
        };
        let kill_result = kill_zero(*pid);
        let birth = match kill_result {
            KillZeroResult::Exists
            | KillZeroResult::Errno(ESRCH)
            | KillZeroResult::Errno(EPERM) => sample_current_birth(*pid),
            KillZeroResult::Errno(_) | KillZeroResult::OtherError => None,
        };
        map_kill_result(kill_result, birth)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum KillZeroResult {
    Exists,
    Errno(i32),
    OtherError,
}
const EPERM: i32 = 1;
const ESRCH: i32 = 3;

fn map_kill_result(result: KillZeroResult, birth: Option<String>) -> ProbeObservation {
    match result {
        KillZeroResult::Exists => birth.map_or(ProbeObservation::ExitedBetweenReads, |birth| {
            ProbeObservation::Exists { birth }
        }),
        KillZeroResult::Errno(ESRCH) => {
            if birth.is_some() {
                ProbeObservation::ExitedBetweenReads
            } else {
                ProbeObservation::NoProcess
            }
        }
        KillZeroResult::Errno(EPERM) => ProbeObservation::PermissionDenied,
        KillZeroResult::Errno(_) | KillZeroResult::OtherError => ProbeObservation::OtherError,
    }
}

fn kill_zero(pid: u32) -> KillZeroResult {
    #[cfg(target_os = "macos")]
    {
        let result = unsafe { kill(pid as i32, 0) };
        if result == 0 {
            return KillZeroResult::Exists;
        }
        let errno = unsafe { *__error() };
        KillZeroResult::Errno(errno)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let output = std::process::Command::new("/bin/kill")
            .args(["-0", &pid.to_string()])
            .output();
        let Ok(output) = output else {
            return KillZeroResult::OtherError;
        };
        if output.status.success() {
            KillZeroResult::Exists
        } else {
            KillZeroResult::OtherError
        }
    }
}

#[cfg(target_os = "macos")]
extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
    fn __error() -> *mut i32;
}

fn sample_current_birth(pid: u32) -> Option<String> {
    let output = std::process::Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "lstart="])
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    let birth = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    (!birth.is_empty() && birth.len() <= MAX_PROCESS_BIRTH_ID_LEN).then_some(birth)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct NativeRoute {
    session_id: String,
    agent_id: Option<String>,
}

impl NativeRoute {
    fn label(&self) -> String {
        match &self.agent_id {
            Some(agent) => format!("{}:{}", self.session_id, agent),
            None => self.session_id.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProbeRoute {
    native: NativeRoute,
    identity: ProcessIdentity,
    identity_changed: bool,
    lease: RawLeaseCategory,
}

#[derive(Debug, Default)]
struct CheckerCoverage {
    cells: BTreeMap<(ProcessProbeClass, RawLeaseCategory), u64>,
    safety_findings: u64,
    recycled_safety_findings: u64,
    alive_expired_or_stale: u64,
}

impl CheckerCoverage {
    fn record(&mut self, class: ProcessProbeClass, lease: RawLeaseCategory) {
        *self.cells.entry((class, lease)).or_default() += 1;
        if lease == RawLeaseCategory::AttentionBearing {
            match class {
                ProcessProbeClass::PidDead => self.safety_findings += 1,
                ProcessProbeClass::RecycledPid => self.recycled_safety_findings += 1,
                _ => {}
            }
        }
        if class == ProcessProbeClass::PidAlive && lease == RawLeaseCategory::ExpiredOrStale {
            self.alive_expired_or_stale += 1;
        }
    }
    fn log_summary_to<W: Write + ?Sized>(&self, sink: &mut W) {
        let classes = [
            ProcessProbeClass::PidAlive,
            ProcessProbeClass::PidDead,
            ProcessProbeClass::RecycledPid,
            ProcessProbeClass::Incomparable,
        ];
        let leases = [
            RawLeaseCategory::AttentionBearing,
            RawLeaseCategory::ExpiredOrStale,
            RawLeaseCategory::Idle,
            RawLeaseCategory::Unknown,
        ];
        let _ = writeln!(
            sink,
            "[dashboard] claude PID-vs-lease summary: \
             PID_DEAD_WHILE_ATTENTION_BEARING={} \
             RECYCLED_PID_WHILE_ATTENTION_BEARING={} \
             PID_ALIVE_WHILE_EXPIRED_OR_STALE={}",
            self.safety_findings, self.recycled_safety_findings, self.alive_expired_or_stale
        );
        for class in classes {
            for lease in leases {
                let count = self.cells.get(&(class, lease)).copied().unwrap_or(0);
                let disposition = if lease == RawLeaseCategory::AttentionBearing
                    && matches!(
                        class,
                        ProcessProbeClass::PidDead | ProcessProbeClass::RecycledPid
                    ) {
                    "BLOCKS_T17"
                } else {
                    "RECORDED_ONLY"
                };
                let _ = writeln!(
                    sink,
                    "[dashboard] claude PID-vs-lease cell probe={} lease={} count={} disposition={disposition}",
                    class.label(),
                    lease.label(),
                    count
                );
            }
        }
    }
}

/// The Claude adapter. Runs one receive loop over its typed envelope channel
/// and pushes whole-session snapshots / tombstones onto the shared sink.
pub struct ClaudeAdapter {
    input: UnboundedReceiver<ClaudeIpcEnvelope>,
}

impl ClaudeAdapter {
    /// Creates the (sender, adapter) pair T04 wires up: the sender is handed
    /// to the listener loop (or any producer of typed T02 envelopes), the
    /// adapter is handed to the core via [`HarnessAdapter::run`].
    pub fn channel() -> (UnboundedSender<ClaudeIpcEnvelope>, ClaudeAdapter) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        (tx, ClaudeAdapter { input: rx })
    }
}

impl HarnessAdapter for ClaudeAdapter {
    fn kind(&self) -> HarnessKind {
        KIND
    }

    /// Starts the Claude adapter task (see the module CONTRACT). Owns one
    /// task-local [`SessionRegistry`], [`ClaudeIngressMapper`],
    /// [`PublicationShell`], and [`ProjectIdentityCache`] for the task's
    /// whole lifetime, admits/binds each envelope's native route before
    /// mapping it, and runs a 30-second heartbeat lane against the same
    /// state.
    fn run(self: Box<Self>, sink: UnboundedSender<SessionEvent>) -> JoinHandle<()> {
        tokio::spawn(async move {
            let mut input = self.input;
            let mut registry = SessionRegistry::new();
            let mut mapper = ClaudeIngressMapper::new();
            let mut project_cache = ProjectIdentityCache::new(GitDirResolver);
            let mut shell = PublicationShell::new(NullSink);
            let mut route_identities: HashMap<NativeRoute, (ProcessIdentity, bool)> =
                HashMap::new();
            let mut checker = tokio::time::interval(PID_CHECK_INTERVAL);
            checker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            checker.tick().await;
            let mut coverage = CheckerCoverage::default();
            let process_probe = DarwinProcessProbe;
            let mut heartbeat = tokio::time::interval(HEARTBEAT_INTERVAL);
            heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            // The first tick fires immediately; nothing is eligible yet, so
            // it's a harmless no-op — skip it anyway for clarity.
            heartbeat.tick().await;

            loop {
                tokio::select! {
                    envelope = input.recv() => {
                        let Some(envelope) = envelope else { break };
                        // Reopens the ingress span on the receive side, from
                        // data already carried in the delivered envelope —
                        // the original `claude-hook` subprocess's span
                        // cannot cross the Unix-socket process boundary
                        // `state_transition` (fired inside `registry.apply`,
                        // reached synchronously below, same task, no
                        // `.await` in this block) and every `log_category`
                        // drop in this arm instead inherit a fresh span
                        // opened here. `event_id` is scoped to this
                        // listener process's own lifetime, not the
                        // originating hook firing's — see the caller's
                        // commit message for why that's an accepted limit.
                        let event_id = crate::logging::next_event_id();
                        let span = tracing::info_span!(
                            "ingress",
                            event_id,
                            source = "claude",
                            session_id = %envelope.record.session_id,
                        );
                        let should_return = span.in_scope(|| {
                        if envelope.protocol_version != ENVELOPE_PROTOCOL_VERSION {
                            log_category("dropped (unknown protocol version)");
                            return false;
                        }
                        if !ensure_route(
                            &mut mapper,
                            &mut registry,
                            &mut project_cache,
                            &mut route_identities,
                            &envelope,
                        ) {
                            log_category("dropped (admission failed)");
                            return false;
                        }
                        let mut enqueue =
                            |event: SessionEvent| sink.send(event).map_err(|_| SinkClosed);
                        match mapper.map_and_publish(
                            &mut registry,
                            &mut shell,
                            &envelope,
                            Instant::now(),
                            &mut enqueue,
                        ) {
                            Ok(_) => {}
                            Err(HandoffError::Sink(SinkClosed)) => {
                                log_category("stopped (sink closed)");
                                return true;
                            }
                            Err(HandoffError::Mapping(_)) => {
                                log_category("dropped (unbound route)");
                            }
                            Err(HandoffError::Identity(_)) => {
                                log_category("dropped (unresolved identity)");
                            }
                        }
                        false
                        });
                        if should_return {
                            return;
                        }
                    }
                    _ = checker.tick() => {
                        let routes = probe_routes(&mapper, &registry, &route_identities);
                        let mut lines = Vec::new();
                        run_checker_pass(&routes, &process_probe, &mut coverage, &mut lines);
                        coverage.log_summary_to(&mut lines);
                        eprint!("{}", String::from_utf8_lossy(&lines));
                    }
                    _ = heartbeat.tick() => {
                        let mut enqueue =
                            |event: SessionEvent| sink.send(event).map_err(|_| SinkClosed);
                        match mapper.heartbeat_tick(
                            &registry,
                            &mut shell,
                            Instant::now(),
                            Timestamp::now(),
                            &mut enqueue,
                        ) {
                            Ok(_) => {}
                            Err(HandoffError::Sink(SinkClosed)) => {
                                log_category("stopped (sink closed)");
                                return;
                            }
                            Err(HandoffError::Identity(_)) => {
                                log_category("dropped (unresolved identity)");
                            }
                            Err(HandoffError::Mapping(_)) => unreachable!(
                                "heartbeat_tick never maps a fresh envelope"
                            ),
                        }
                    }
                }
            }
        })
    }
}

/// Ensures the native route this envelope's event targets — the top-level
/// session, or its explicit child route when [`ClaudeEvent::agent_id`] is
/// `Some` — has an admitted, bound [`crate::session_state::SessionKey`]
/// before mapping. A route already bound (including one this call binds
/// defensively, ahead of `SessionStart`/`SubagentStart`, mirroring the
/// pre-T08 adapter's first-observation admission) is left untouched.
/// Returns `false` only on registry admission failure (at capacity) or a
/// caller-owned binding race that cannot happen in this task's single
/// serialized loop.
fn ensure_route(
    mapper: &mut ClaudeIngressMapper,
    registry: &mut SessionRegistry,
    project_cache: &mut ProjectIdentityCache<GitDirResolver>,
    route_identities: &mut HashMap<NativeRoute, (ProcessIdentity, bool)>,
    envelope: &ClaudeIpcEnvelope,
) -> bool {
    let native_session_id = envelope.record.session_id.as_str();
    let agent_id = envelope.record.event.agent_id();
    let route = NativeRoute {
        session_id: native_session_id.to_owned(),
        agent_id: agent_id.map(str::to_owned),
    };
    if mapper.key_for_native(native_session_id, agent_id).is_some() {
        if let Some((captured, changed)) = route_identities.get_mut(&route) {
            if captured != &envelope.record.process_identity {
                *changed = true;
                log_category("IDENTITY_CHANGED");
            }
        }
        return true;
    }
    route_identities.remove(&route);

    let created_at =
        Timestamp::from_epoch_millis(envelope.record.received_at.epoch_millis() as i64);
    let key = registry.allocate_key();
    // When the first event for a subagent is SubagentStart, carry the
    // harness-provided agent_type as the session's wire_title so the
    // dashboard renders it instead of a generated nickname.
    let descriptor = match &envelope.record.event {
        ClaudeEvent::SubagentStart { agent_type, .. } => Descriptor {
            wire_title: agent_type.clone(),
        },
        _ => Descriptor::default(),
    };
    // Claude's hooks are push-only: a lost hook is otherwise unobservable,
    // so this route keeps the per-session liveness lease that expires an
    // unconfirmed Running badge to Stale (`session_state::registry::
    // SessionRegistry::admit_with_key`'s own doc comment).
    if registry
        .admit_with_key(key, descriptor, created_at, Some(MAX_LIFETIME_MILLIS))
        .is_err()
    {
        return false;
    }
    if !mapper.bind_session(
        native_session_id.to_owned(),
        agent_id.map(str::to_owned),
        key,
    ) {
        return false;
    }

    let session_id = match agent_id {
        Some(agent) => SessionId::new(KIND, format!("{native_session_id}:{agent}")),
        None => SessionId::new(KIND, native_session_id.to_owned()),
    };
    let parent_id = agent_id.map(|_| SessionId::new(KIND, native_session_id.to_owned()));
    let project_id = match agent_id {
        // A subagent shares its parent's already-resolved project identity
        // when the parent's route is already bound; otherwise (event
        // ordering is not guaranteed, R17) it resolves independently from
        // this event's own `cwd` — mirrors the pre-T08 adapter's
        // `ensure_tracked` sharing rule.
        Some(_) => mapper
            .key_for_native(native_session_id, None)
            .and_then(|top_key| mapper.identity_for_key(top_key))
            .map(|identity| identity.project_id.clone())
            .unwrap_or_else(|| {
                resolve_project_id(project_cache, &session_id, envelope.record.cwd.as_str())
            }),
        None => resolve_project_id(project_cache, &session_id, envelope.record.cwd.as_str()),
    };
    let bound = mapper.bind_identity(key, session_id, parent_id, project_id);
    if bound {
        route_identities.insert(route, (envelope.record.process_identity.clone(), false));
    }
    bound
}
/// Build a read-only checker view of every currently bound route.
fn probe_routes(
    mapper: &ClaudeIngressMapper,
    registry: &SessionRegistry,
    route_identities: &HashMap<NativeRoute, (ProcessIdentity, bool)>,
) -> Vec<ProbeRoute> {
    mapper
        .tracked_routes()
        .into_iter()
        .map(|(session_id, agent_id, key)| {
            let native = NativeRoute {
                session_id,
                agent_id,
            };
            let (identity, identity_changed) = route_identities
                .get(&native)
                .cloned()
                .unwrap_or((ProcessIdentity::default(), true));
            let lease =
                registry
                    .cached_projection(key)
                    .map_or(RawLeaseCategory::Unknown, |projection| {
                        match &projection.attention {
                            crate::snapshot::AttentionState::Running { liveness, .. } => {
                                match liveness.category(Timestamp::now()) {
                                    crate::snapshot::Category::Running => {
                                        RawLeaseCategory::AttentionBearing
                                    }
                                    crate::snapshot::Category::Stale => {
                                        RawLeaseCategory::ExpiredOrStale
                                    }
                                    crate::snapshot::Category::Idle => RawLeaseCategory::Idle,
                                    crate::snapshot::Category::Unknown => RawLeaseCategory::Unknown,
                                }
                            }
                            crate::snapshot::AttentionState::NeedsYou { .. } => {
                                RawLeaseCategory::AttentionBearing
                            }
                            crate::snapshot::AttentionState::Stale { .. } => {
                                RawLeaseCategory::ExpiredOrStale
                            }
                            crate::snapshot::AttentionState::Idle { .. } => RawLeaseCategory::Idle,
                        }
                    });
            ProbeRoute {
                native,
                identity,
                identity_changed,
                lease,
            }
        })
        .collect()
}

fn run_checker_pass<P: ProcessProbe, W: Write + ?Sized>(
    routes: &[ProbeRoute],
    probe: &P,
    coverage: &mut CheckerCoverage,
    sink: &mut W,
) {
    for route in routes {
        let observation = probe.probe(&route.identity);
        let class = classify_process_probe(&route.identity, route.identity_changed, &observation);
        coverage.record(class, route.lease);
        let _ = writeln!(
            sink,
            "[dashboard] claude pid-check route={} probe={} lease={}",
            route.native.label(),
            class.label(),
            route.lease.label()
        );
    }
}

/// Resolves an envelope `cwd` to its canonical project identity through the
/// shared per-session cache. On failure, degrades to the documented
/// uncanonicalized identity so one bad directory never stops the adapter.
fn resolve_project_id<R: DirResolver>(
    project_cache: &mut ProjectIdentityCache<R>,
    session_id: &SessionId,
    cwd: &str,
) -> ProjectId {
    match project_cache.resolve(session_id, Path::new(cwd)) {
        Ok(id) => id,
        Err(_e) => {
            // FALLBACK-OK: identical to the opencode adapter's documented
            // degraded path (`opencode/mod.rs::resolve_project_id`) and the
            // design's Failure Domains. Canonicalization requires the
            // directory to exist and resolves via `git`; either can fail for
            // a session whose directory vanished or is momentarily
            // unreadable. Crashing the whole adapter — and every other
            // tracked session with it — over one session's bad cwd would
            // violate the release bar's "other sessions must render
            // correctly" concern far worse than showing this one session
            // under a degraded, uncanonicalized project identity until its
            // directory is healthy again.
            ProjectId::from_uncanonicalized(Path::new(cwd))
        }
    }
}

/// Category-only Tier A drop record (R14: rejected values never appear in
/// logs). Previously a bare `eprintln!` to stderr, invisible in production
/// — moved to the shared receive-path helper (`logging::log_receive_drop`)
/// so this loop's drops join the same trace as every other early-return
/// guard (`logging/DESIGN.md`'s standing rule). Called from inside the
/// per-envelope `ingress` span opened in `run()`, so every record also
/// carries `event_id`/`source`/`session_id` via ambient span context.
fn log_category(message: &str) {
    crate::logging::log_receive_drop(message);
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
