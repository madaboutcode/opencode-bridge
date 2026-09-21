//! OpenCode ingress and reconciliation mapper.
//!
//! This module is the OpenCode-only shell around the shared session-state
//! vocabulary.  It is deliberately not wired into the running adapter yet;
//! T07 owns that migration.  The public-in-the-crate API is nevertheless
//! complete enough for that wiring: the caller binds a native OpenCode
//! session to an already-admitted opaque [`SessionKey`], starts fenced REST
//! operations, and commits the returned [`MapperOutput`] on its serialized
//! adapter lane.
//!
//! CONTRACT: OpenCode ingress/reconciliation mapper (design §7.2/§8.2)
//!
//! GUARANTEES:
//!   - Accepts only caller-supplied opaque keys, keeps native route → key and
//!     key → core identity bindings, and rejects a key already bound to another
//!     active native route.
//!   - Retires keys after successful Gone publication and keeps a failed
//!     publication's output cursor so retry skips every already-accepted event
//!     or tombstone.
//!   - A successful fresh-key re-admission atomically replaces the quarantined
//!     route and retires its previous key; failed alias attempts leave both
//!     route bindings unchanged.
//!   - Requires a session-scoped `durable.seq` before accepting an SSE frame;
//!     missing, duplicate, and decreasing sequences are rejected before any
//!     fragment or canonical mutation. This defends only the SSE lane's own
//!     ordering; the permission and REST/`operation_seq` lanes are un-seq-
//!     gated by design (design §7's ephemeral admission lane; REST has no
//!     wire sequence at all).
//!   - REST turn evidence (T19 v3/v4 Rule 1, `tasks/2026-09-19-invariant-
//!     rebuild-completion/contracts/T19-opencode-heartbeat-removal.md`): the
//!     turn this module reports for a REST observation is an explicit
//!     outcome per case, never a `finished`/`not-finished` boolean and never
//!     a default. A newest **unfinished assistant** message (an assistant
//!     message with neither `finish` nor `error`) is an observation-open
//!     assertion; a newest **user** message is `Unknown` at any age, however
//!     fresh; an **empty** history is `Unknown`; a **failed** dependent
//!     fetch is `Unknown`/unavailable; and a `NotRequested` probe is a
//!     fetch-control outcome carrying **no** liveness claim at all. Only the
//!     unfinished-assistant case opens a turn, and `session_state` bounds
//!     that assertion by `W` (Rule 2) rather than letting it stand forever.
//!   - Invariant 2 (T05, `tasks/2026-09-19-invariant-rebuild-completion/
//!     contracts/T05-monotonic-epoch.md`): every canonical event this module
//!     produces, on all three lanes (SSE, permission, REST), is stamped with
//!     `SessionFence::turn_epoch` — an adapter-local counter advanced only by
//!     the SSE lane's own `session.execution.started` (`TurnStarted`), never
//!     read off the wire. `session_state::machine` rejects an event whose
//!     `turn_epoch` is older than the session's currently-recorded one,
//!     closing the reordering gap the `durable.seq` gate alone leaves open
//!     for the permission and REST lanes. T11's reconnect resync (see below)
//!     reads this counter but never advances or resets it: because that
//!     path only runs with the old SSE connection already torn down and
//!     the new one not yet subscribed (the serialization invariant
//!     `opencode/mod.rs::run_sse_loop` enforces), no stale-epoch event from
//!     the old connection can arrive after a resync — so there is no race
//!     for a reset to defend against, and resetting would instead make
//!     `session_state::machine`'s never-decreasing `current_turn_epoch`
//!     exceed a reset counter's future stamps, silently rejecting every
//!     later event for that session as stale.
//!   - Liveness lease (T01, `tasks/2026-09-10-liveness-lease-implementation.plan.md`):
//!     `accept_sse`'s success path is this session's one write site for
//!     `SessionFence::last_activity_at`, set to the caller's own
//!     receipt-time `now` — a rejected call (stale/duplicate/regressed
//!     sequence, or an unadmitted route) returns before any field mutation
//!     and therefore cannot touch it (OC-P1). Receipt time, not an
//!     event-carried timestamp, is the correct basis here — deliberate, not
//!     a `CLAUDE-T3` deviation, since no per-frame emission timestamp
//!     exists on the opencode SSE wire (`decisions.md` "opencode
//!     receipt-time lease basis").
//!   - Accepts forward sequence gaps without inventing events and returns a
//!     fenced detail-refresh request for the affected session.
//!   - Joins `session.tool.input.started {id,name}` with
//!     `session.tool.called {id,input}` only on the same native session and
//!     emits a rendered, bounded `ToolStarted` only after the join exists.
//!   - Progress and successful terminal signals are emitted only for a tool
//!     ID this mapper has actually started; a successful `question` terminal
//!     therefore closes exactly that canonical tool and its correlated wait.
//!   - Keeps only the name-to-called join direction, with per-session and
//!     global fragment bounds.  Excess newest fragments are dropped without
//!     evicting existing fragments or fabricating a tool.
//!   - Uses a private operation sequence plus per-session detail and sweep
//!     watermarks to reject superseded REST work. The transitional sweep
//!     tokens/snapshots and absence fencing remain retained mapper surface for
//!     T14's one-piece removal; the temporary divergence checker never
//!     constructs or advances them. The SSE lane's
//!     `fetch_and_commit_detail` owns detail tokens and detail-response
//!     supersession. Permission reconciliation captures the route's existing
//!     response watermark, so reconnect resync or a status/metadata REST
//!     response invalidates a permission request begun from older truth.
//!     Permission REST writers order among themselves with `PermissionLane`'s
//!     existing generation. Reconnect resync allocates no fence token: its
//!     caller awaits the whole resync after the old SSE connection ends and
//!     before the new one opens, then advances the response watermark to
//!     invalidate older permission baselines. Removing the checker must not
//!     remove the detail or permission ordering seams while their writers
//!     remain.
//!   - Converts successful REST data to typed keep/set/clear observations and
//!     explicit open/closed turn facts.  REST never emits a per-tool terminal;
//!     dependent message-fetch failure keeps existing text unchanged.
//!   - Emits an absence decision only for the newest, complete, uncapped sweep
//!     with no newer input or REST response.  A late SSE frame after absence
//!     can request reconciliation but cannot re-admit the session directly.
//!   - Every canonical event derived from one REST response reports that
//!     response's own `SessionInfo.time.updated` as its freshness basis — the
//!     `SessionObserved` observation and its `SessionMetadataUpdated`
//!     companion alike (`client.md` R1.4, `overview.md` R3): one observation,
//!     one activity time. The envelope's `observed_at` stays transport
//!     receipt, and a session response that never arrived states that absence
//!     explicitly (`SessionObservationUnavailable` with no source time)
//!     instead of substituting receipt time for activity.
//!
//! EXPECTS:
//!   - The caller has admitted a session in T04 and binds its native ID to the
//!     returned opaque `SessionKey` before canonical events are consumed.
//!   - The runtime supplies the identified enqueue callback to `publish_output`;
//!     callers do not resolve generic outputs separately.
//!   - OpenCode's captured split event shape uses `input.started` for the
//!     tool name and `called`/`progress`/`success` for the actual call ID.
//!   - REST responses have already crossed the client's transport boundary as
//!     typed `SessionInfo`/`Message` values; this module still performs the
//!     source-specific mapping and validates response identity.
//!
//! FAILURE BEHAVIOR:
//!   - Missing/stale SSE sequence, stale REST token, failed response, and
//!     malformed response produce an empty output and do not mutate semantic
//!     mapper state.  A valid SSE envelope may still advance the private
//!     source watermark before its unsupported payload is ignored.
//!   - An unmatched `called`, progress, or success produces no canonical
//!     event.  A conflicting duplicate start does not replace the original
//!     fragment or reopen a completed tool.
//!   - A sweep whose returned count reaches its requested limit
//!     (`sessions.len() >= limit`) upserts listed records but never produces
//!     absence decisions.
//!   - A current successful detail response after a tombstone produces only a
//!     re-admission decision; the caller must bind a fresh key and explicitly
//!     complete re-admission before events can flow again.
//!   - A stale or aliased route key is rejected without mutating the fence.
//!   - Gone identity materialization, sink enqueue, registry finalization, and
//!     route removal occur in one serialized handoff; a failed enqueue retains
//!     both machine and identity for retry.
//!   - A sink failure returns a typed handoff error and retains the first
//!     uncommitted output boundary; the same mapper output must be retried.
//!
//! DOES NOT:
//!   - Publish to the dashboard core, perform network I/O, inspect a
//!     `SessionKey`, or expose SSE/REST/order types to shared session-state
//!     code.
//!   - Infer a missing tool terminal, a question cancellation, or an event
//!     from a REST turn terminal.
//!
//! KNOWN LIMITATIONS:
//!   - A durable-sequence reset for a still-admitted native session is
//!     unsupported; the watermark resets only through explicit removal and
//!     fresh REST-proven re-admission.
//!   - Completed call IDs are retained for the life of an admitted session so
//!     a reconnect replay cannot reopen a completed tool.  Session removal is
//!     the reclamation boundary for that history.
//!   - Retired keys are retained for the life of the process to prevent
//!     stale-reference aliasing; reclamation occurs only on process restart.
//!   - `SessionFence::last_activity_at` is written but not yet read by
//!     anything in this module — the silence-timeout resync trigger that
//!     reads it against a bound is M3/T03's responsibility, not this
//!     task's.

#[path = "mapper_permission.rs"]
mod permission;

use std::collections::{HashMap, HashSet};

use opencode_client::sse::Event;
use opencode_client::{LatestTurnEvidence, Message, SessionInfo};
use serde_json::Value;

use crate::adapter::SessionEvent;
use crate::adapter_identity::{materialize_publication, IdentityError, SessionIdentity};
use crate::session_state::events::{
    AttentionDetail, CanonicalEvent, CanonicalEventKind, ContentObservation, DescriptorObservation,
    EventCause, ObservedField, ObservedTurn, SessionKey, ToolBehavior, ToolId, ToolOutcome,
    TurnOutcome,
};
use crate::session_state::publication::{PublicationOutput, PublicationSink, SinkClosed};
use crate::snapshot::{NeedsKind, ProjectId, SessionId, Timestamp, Usage};
use crate::text::{basename, collapse_newlines as collapse_text};

use permission::PermissionLane;
pub(crate) use permission::{
    PermissionDecision, PermissionGate, PermissionReconcileOutcome,
    PERMISSION_RECONCILE_FAILURE_BOUND,
};

const MAX_ID_BYTES: usize = 512;
const MAX_RENDERED_BYTES: usize = 4096;

/// Maximum number of pending `input.started` name fragments in one session.
pub(crate) const MAX_TOOL_NAME_FRAGMENTS_PER_SESSION: usize = 256;
/// Maximum number of pending name fragments across all OpenCode sessions.
pub(crate) const MAX_TOOL_NAME_FRAGMENTS_GLOBAL: usize = 8192;

/// A bounded category for REST failures.  The mapper does not retain or pass
/// transport error text into canonical state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RestFailure {
    Transport,
    // Not yet constructed — opencode/mod.rs currently collapses every REST
    // failure to Transport; distinguishing a malformed response is
    // unimplemented, not deleted-on-purpose.
    #[allow(dead_code)]
    Malformed,
}

/// Whether the dependent message request was made and what it established.
#[derive(Debug, Clone)]
pub(crate) enum MessageFetch {
    /// No message request was made at all — a sweep omitted this route's
    /// dependent response, or a caller had nothing to ask with. Claims nothing
    /// about the turn (T19 v3 Rule 1: this used to mean "probably open").
    NotRequested,
    /// A cheap newest-message probe was made; this is the wire's own reading
    /// of it, carried through instead of collapsed into a boolean.
    Probed(LatestTurnEvidence),
    /// A successful full message response, including an empty response.
    Succeeded(Vec<Message>),
    /// The session response succeeded, but its dependent message request did
    /// not.  Text fields therefore remain `Keep`.
    // The payload is not yet read anywhere — every match on this variant
    // only checks for the Failed case itself (see RestFailure::Malformed's
    // comment: the Transport/Malformed distinction is unimplemented, not
    // deleted-on-purpose).
    #[allow(dead_code)]
    Failed(RestFailure),
}

/// The token returned when a detail refresh is started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DetailToken {
    operation_seq: u64,
    generation: u64,
    input_watermark: u64,
    sweep_watermark: u64,
    response_watermark: u64,
    admission_generation: u64,
    key: SessionKey,
}

/// The token returned when a full session-list sweep is started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SweepToken {
    operation_seq: u64,
    generation: u64,
    route_operation_watermark: u64,
}

impl SweepToken {
    // Test-only accessor: production code reads the private field directly.
    #[cfg(test)]
    pub(crate) fn operation_seq(self) -> u64 {
        self.operation_seq
    }
}

/// The token returned when a permission-gate reconciliation fetch is
/// started (design §7's reconciliation extension). Distinct from
/// `DetailToken`/`SweepToken`: it uses the existing REST response watermark
/// alongside `PermissionLane`'s own generation and the sequenced fence's route
/// identity. Thus reconnect resync or another accepted REST completion
/// invalidates an older permission result without a competing generation,
/// while a newer permission SSE mutation is rejected by the lane generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PermissionReconcileToken {
    key: SessionKey,
    admission_generation: u64,
    response_watermark: u64,
    permission_generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DetailSnapshot {
    Known {
        key: SessionKey,
        admission_generation: u64,
        input_watermark: u64,
        sweep_watermark: u64,
        response_watermark: u64,
        permission_generation: u64,
    },
    Absent,
}

#[derive(Debug, Clone)]
pub(crate) struct SweepSnapshot {
    baselines: HashMap<String, SweepBaseline>,
    route_operation_watermark: u64,
}

/// The typed outcome of one permission-list REST fetch (design §7's
/// three-way outcome: `Current`/`SessionGone`/`TransportFailed`, never a
/// binary success/failure). `periodic_paced` on `TransportFailed` distinguishes
/// the periodic permission backstop's naturally rate-limited attempts (which
/// count toward the failure bound) from `fetch_and_commit_detail`'s
/// event-driven ones (which never do).
#[derive(Debug, Clone)]
pub(crate) enum PermissionReconcileFetch {
    Current(Vec<PermissionGate>),
    SessionGone,
    TransportFailed { periodic_paced: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReAdmissionEvidence {
    Detail(DetailToken),
    Sweep(SweepToken),
}

/// A fenced detail request to be performed by the adapter runtime.  The
/// mapper schedules the trigger; T07 owns the actual REST call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DetailRefresh {
    pub(crate) native_id: String,
    pub(crate) token: DetailToken,
}

/// The private removal decision.  It becomes `SessionEvent::Gone` only in
/// the adapter publication shell, never in the canonical shared union.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AbsenceTombstone {
    pub(crate) native_id: String,
    pub(crate) key: SessionKey,
}

/// A successful current REST response proving that a previously absent native
/// session exists again.  The caller must allocate/bind a fresh key and then
/// call [`OpenCodeIngressMapper::complete_re_admission`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReAdmission {
    pub(crate) native_id: String,
    pub(crate) old_key: SessionKey,
}

/// A record found by REST for which no adapter route has yet been bound.  T07
/// can admit the session in T04 and bind the returned key before replaying the
/// current observation through its serialized commit path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AdmissionRequired {
    pub(crate) native_id: String,
    pub(crate) created_at: Timestamp,
    pub(crate) wire_title: Option<String>,
}

/// Canonical events and private adapter decisions produced by one accepted
/// ingress/REST operation.  Empty output is the mapper's normal refusal path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MapperOutput {
    pub(crate) events: Vec<CanonicalEvent>,
    pub(crate) detail_refreshes: Vec<DetailRefresh>,
    pub(crate) tombstones: Vec<AbsenceTombstone>,
    pub(crate) re_admissions: Vec<ReAdmission>,
    pub(crate) admissions: Vec<AdmissionRequired>,
}

impl MapperOutput {
    fn event(event: CanonicalEvent) -> Self {
        Self {
            events: vec![event],
            ..Self::default()
        }
    }
}

/// The typed input to [`OpenCodeIngressMapper::map_rest_observation`].
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub(crate) enum RestObservation {
    Detail {
        native_id: String,
        token: DetailToken,
        info: Result<SessionInfo, RestFailure>,
        messages: MessageFetch,
        observed_at: Timestamp,
    },
    /// Transitional sweep input retained for T14's one-piece removal; the
    /// live checker intentionally never constructs a mutating sweep.
    #[allow(dead_code)]
    Sweep {
        token: SweepToken,
        sessions: Result<Vec<SessionInfo>, RestFailure>,
        messages: HashMap<String, MessageFetch>,
        observed_at: Timestamp,
        /// The requested page size.  Completeness is proven only when the
        /// returned `sessions` length is strictly less than this value;
        /// `sessions.len() >= limit` means the page may be capped and no
        /// absence decision can be made from it (design doc line ~807-808).
        limit: usize,
        /// Reserved forward hook for real cursor-based pagination proof; not
        /// read by the completeness predicate today.
        cursor: Option<String>,
    },
}

#[derive(Debug, Clone)]
struct ToolFacts {
    name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ReAdmissionProof {
    key: SessionKey,
    admission_generation: u64,
    evidence: ReAdmissionEvidence,
    accepted_operation: u64,
    tombstone_operation: u64,
    operation_watermark: u64,
    source_seq: Option<i64>,
    input_watermark: u64,
    sweep_watermark: u64,
    detail_request_watermark: u64,
    detail_generation: u64,
    last_detail_commit: u64,
    response_watermark: u64,
    sweep_generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HandoffError {
    Identity(IdentityError),
    Sink(SinkClosed),
}

#[derive(Debug, Clone)]
struct SweepBaseline {
    key: SessionKey,
    admission_generation: u64,
    operation_watermark: u64,
    sweep_operation: u64,
    input_watermark: u64,
    detail_request_watermark: u64,
    response_watermark: u64,
}

#[derive(Debug, Clone)]
struct SessionFence {
    key: SessionKey,
    admission_generation: u64,
    operation_watermark: u64,
    source_seq: Option<i64>,
    input_watermark: u64,
    sweep_watermark: u64,
    detail_request_watermark: u64,
    detail_generation: u64,
    latest_detail: Option<DetailToken>,
    last_detail_commit: u64,
    response_watermark: u64,
    tombstone_operation: Option<u64>,
    re_admission_proof: Option<ReAdmissionProof>,
    /// Liveness lease (T01): opencode's write site for the shared lease
    /// mechanism's turn-activity basis, receipt time (OC-P1 / `decisions.md`
    /// "opencode receipt-time lease basis") — written only by
    /// `accept_sse`'s success path, from the caller's own `observed_at`.
    /// `accept_sse`'s rejection path (`return None`) happens before any
    /// state mutation, so a fence-rejected frame is structurally incapable
    /// of touching this field. Sentinel epoch-0 until the first accepted
    /// SSE frame — reading this against a bound (M3's silence-timeout
    /// trigger) is a later task's responsibility, not this one's.
    #[allow(dead_code)] // written by accept_sse's success path; read side lands in T03/M3.
    last_activity_at: Timestamp,
    fragments: HashMap<String, String>,
    started: HashMap<String, ToolFacts>,
    completed: HashSet<String>,
    /// The ephemeral, id-correlated admission lane for this session's
    /// permission gates (`mapper_permission.rs`) — deliberately untouched by
    /// every sequencing field above it; see that module's CONTRACT.
    permission: PermissionLane,
    /// Invariant 2 (T05): this session's adapter-local turn epoch, stamped
    /// onto every canonical event this mapper produces for it (SSE,
    /// permission, and REST/`operation_seq` lanes alike). Incremented only
    /// when the SSE lane maps `session.execution.started` (`TurnStarted`) —
    /// the durable-sequenced lane is the sole source of truth for when a new
    /// turn opens; the permission and REST lanes only ever read it.
    turn_epoch: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ProofFenceState {
    operation_watermark: u64,
    source_seq: Option<i64>,
    input_watermark: u64,
    sweep_watermark: u64,
    detail_request_watermark: u64,
    detail_generation: u64,
    last_detail_commit: u64,
    response_watermark: u64,
    sweep_generation: u64,
}

impl SessionFence {
    fn new(
        key: SessionKey,
        admission_generation: u64,
        operation_watermark: u64,
        response_watermark: u64,
    ) -> Self {
        Self {
            key,
            admission_generation,
            operation_watermark,
            source_seq: None,
            input_watermark: 0,
            sweep_watermark: 0,
            detail_request_watermark: 0,
            detail_generation: 0,
            latest_detail: None,
            last_detail_commit: 0,
            response_watermark,
            tombstone_operation: None,
            re_admission_proof: None,
            last_activity_at: Timestamp::from_epoch_millis(0),
            fragments: HashMap::new(),
            started: HashMap::new(),
            completed: HashSet::new(),
            permission: PermissionLane::default(),
            turn_epoch: 0,
        }
    }

    fn tombstoned(&self) -> bool {
        self.tombstone_operation.is_some()
    }

    fn proof_state(&self, sweep_generation: u64) -> ProofFenceState {
        ProofFenceState {
            operation_watermark: self.operation_watermark,
            source_seq: self.source_seq,
            input_watermark: self.input_watermark,
            sweep_watermark: self.sweep_watermark,
            detail_request_watermark: self.detail_request_watermark,
            detail_generation: self.detail_generation,
            last_detail_commit: self.last_detail_commit,
            response_watermark: self.response_watermark,
            sweep_generation,
        }
    }

    /// Marks an accepted status/metadata REST response without requiring every
    /// source to allocate from the operation-sequence fence. `operation_seq`
    /// preserves the existing ordering when one exists; the independent
    /// increment ensures an unfenced reconnect resync still invalidates older
    /// sweep and permission baselines.
    fn note_rest_response(&mut self, operation_seq: Option<u64>) {
        let next = self
            .response_watermark
            .checked_add(1)
            .expect("OpenCode response watermark exhausted");
        self.response_watermark = operation_seq.map_or(next, |operation| next.max(operation));
    }
}

impl ReAdmissionProof {
    fn new(
        key: SessionKey,
        admission_generation: u64,
        evidence: ReAdmissionEvidence,
        session: &SessionFence,
        sweep_generation: u64,
    ) -> Self {
        let state = session.proof_state(sweep_generation);
        let accepted_operation = match evidence {
            ReAdmissionEvidence::Detail(token) => token.operation_seq,
            ReAdmissionEvidence::Sweep(token) => token.operation_seq,
        };
        let tombstone_operation = session
            .tombstone_operation
            .expect("re-admission proof requires quarantine");
        Self {
            key,
            admission_generation,
            evidence,
            accepted_operation,
            tombstone_operation,
            operation_watermark: state.operation_watermark,
            source_seq: state.source_seq,
            input_watermark: state.input_watermark,
            sweep_watermark: state.sweep_watermark,
            detail_request_watermark: state.detail_request_watermark,
            detail_generation: state.detail_generation,
            last_detail_commit: state.last_detail_commit,
            response_watermark: state.response_watermark,
            sweep_generation: state.sweep_generation,
        }
    }

    fn refresh_state(&mut self, state: ProofFenceState) {
        self.operation_watermark = state.operation_watermark;
        self.source_seq = state.source_seq;
        self.input_watermark = state.input_watermark;
        self.sweep_watermark = state.sweep_watermark;
        self.detail_request_watermark = state.detail_request_watermark;
        self.detail_generation = state.detail_generation;
        self.last_detail_commit = state.last_detail_commit;
        self.response_watermark = state.response_watermark;
        self.sweep_generation = state.sweep_generation;
    }

    fn is_current(&self, session: &SessionFence, sweep_generation: u64) -> bool {
        self.key == session.key
            && self.admission_generation == session.admission_generation
            && session.tombstone_operation == Some(self.tombstone_operation)
            && self.operation_watermark == session.operation_watermark
            && self.source_seq == session.source_seq
            && self.input_watermark == session.input_watermark
            && self.sweep_watermark == session.sweep_watermark
            && self.detail_request_watermark == session.detail_request_watermark
            && self.detail_generation == session.detail_generation
            && self.last_detail_commit == session.last_detail_commit
            && self.response_watermark == session.response_watermark
            && self.sweep_generation == sweep_generation
            && match self.evidence {
                ReAdmissionEvidence::Detail(token) => {
                    token.key == self.key
                        && token.admission_generation == self.admission_generation
                        && token.operation_seq == self.accepted_operation
                }
                ReAdmissionEvidence::Sweep(token) => token.operation_seq == self.accepted_operation,
            }
    }
}

/// OpenCode's adapter-private dual ordering fence.  It has no shared-state
/// dependency beyond the opaque key and no network responsibility.
#[derive(Debug, Default)]
pub(crate) struct OpenCodeRefreshFence {
    operation_seq: u64,
    sweep_generation: u64,
    latest_sweep: Option<SweepToken>,
    latest_sweep_baselines: HashMap<String, SweepBaseline>,
    pending_sweep: Option<SweepToken>,
    last_sweep_commit: u64,
    sessions: HashMap<String, SessionFence>,
    identities: HashMap<SessionKey, SessionIdentity>,
    retired_keys: HashSet<SessionKey>,
    fragment_count: usize,
}

impl OpenCodeRefreshFence {
    fn next_operation(&mut self) -> u64 {
        self.operation_seq = self
            .operation_seq
            .checked_add(1)
            .expect("OpenCode operation sequence exhausted");
        self.operation_seq
    }

    fn bind(&mut self, native_id: &str, key: SessionKey) -> bool {
        if self.retired_keys.contains(&key)
            || self.sessions.contains_key(native_id)
            || self.sessions.values().any(|session| session.key == key)
        {
            return false;
        }
        let operation_watermark = self.next_operation();
        self.sessions.insert(
            native_id.to_string(),
            SessionFence::new(key, 1, operation_watermark, 0),
        );
        true
    }

    fn re_admit(&mut self, native_id: &str, key: SessionKey) -> bool {
        // Validate the supplied key before reading or mutating the quarantined
        // route. A key owned by another active route must not alias that route
        // if this re-admission is rejected.
        if self.retired_keys.contains(&key)
            || self
                .sessions
                .iter()
                .any(|(route, session)| route != native_id && session.key == key)
        {
            return false;
        }
        let (
            proof,
            next_generation,
            previous_key,
            previous_response_watermark,
            previous_last_detail_commit,
            fragment_len,
        ) = {
            let Some(previous) = self.sessions.get(native_id) else {
                return false;
            };
            let Some(proof) = previous.re_admission_proof else {
                return false;
            };
            if self.pending_sweep.is_some() || !proof.is_current(previous, self.sweep_generation) {
                return false;
            }
            assert!(
                previous.tombstoned(),
                "re-admission proof without quarantine"
            );
            let next_generation = previous
                .admission_generation
                .checked_add(1)
                .expect("OpenCode admission generation exhausted");
            (
                proof,
                next_generation,
                previous.key,
                previous.response_watermark,
                previous.last_detail_commit,
                previous.fragments.len(),
            )
        };
        if key == previous_key {
            return false;
        }
        let operation_watermark = self.next_operation();
        assert!(
            operation_watermark > proof.accepted_operation,
            "route transition must follow its REST proof"
        );
        self.fragment_count -= fragment_len;
        self.retired_keys.insert(previous_key);
        self.identities.remove(&previous_key);
        let mut fresh = SessionFence::new(
            key,
            next_generation,
            operation_watermark,
            previous_response_watermark,
        );
        fresh.last_detail_commit = previous_last_detail_commit;
        self.sessions.insert(native_id.to_string(), fresh);
        true
    }

    fn remove(&mut self, native_id: &str) -> Option<SessionKey> {
        let previous = self.sessions.remove(native_id)?;
        self.fragment_count -= previous.fragments.len();
        self.identities.remove(&previous.key);
        self.retired_keys.insert(previous.key);
        Some(previous.key)
    }

    fn bind_identity(&mut self, key: SessionKey, identity: SessionIdentity) -> bool {
        if self.retired_keys.contains(&key)
            || !self.sessions.values().any(|session| session.key == key)
        {
            return false;
        }
        self.identities.insert(key, identity);
        true
    }

    fn key_for_native(&self, native_id: &str) -> Option<SessionKey> {
        self.sessions.get(native_id).map(|session| session.key)
    }

    // Test-only: unlike Claude (which inherits a subagent's project identity
    // from its parent route), OpenCode has no subagent concept, so
    // production code never needs to resolve identity back from a key.
    #[cfg(test)]
    fn identity_for_key(&self, key: SessionKey) -> Option<&SessionIdentity> {
        self.identities.get(&key)
    }

    fn detail(&mut self, native_id: &str) -> Option<DetailRefresh> {
        if !self.sessions.contains_key(native_id) {
            return None;
        }
        let operation_seq = self.next_operation();
        let session = self.sessions.get_mut(native_id)?;
        session.detail_generation = session
            .detail_generation
            .checked_add(1)
            .expect("OpenCode detail generation exhausted");
        session.operation_watermark = operation_seq;
        session.detail_request_watermark = operation_seq;
        if session.tombstoned() {
            session.re_admission_proof = None;
        }
        let token = DetailToken {
            operation_seq,
            generation: session.detail_generation,
            input_watermark: session.input_watermark,
            sweep_watermark: session.sweep_watermark,
            response_watermark: session.response_watermark,
            admission_generation: session.admission_generation,
            key: session.key,
        };
        session.latest_detail = Some(token);
        Some(DetailRefresh {
            native_id: native_id.to_string(),
            token,
        })
    }

    fn detail_snapshot(&self, native_id: &str) -> DetailSnapshot {
        let Some(session) = self.sessions.get(native_id) else {
            return DetailSnapshot::Absent;
        };
        if session.tombstoned() {
            return DetailSnapshot::Absent;
        }
        DetailSnapshot::Known {
            key: session.key,
            admission_generation: session.admission_generation,
            input_watermark: session.input_watermark,
            sweep_watermark: session.sweep_watermark,
            response_watermark: session.response_watermark,
            permission_generation: session.permission.generation(),
        }
    }

    fn detail_at(&mut self, native_id: &str, snapshot: DetailSnapshot) -> Option<DetailRefresh> {
        let DetailSnapshot::Known {
            key,
            admission_generation,
            input_watermark,
            sweep_watermark,
            response_watermark,
            ..
        } = snapshot
        else {
            // FALLBACK-OK: tasks/2026-09-10-turn-boundary-fence-race-implementation.plan.md §6 —
            // an absent pre-fetch route cannot mint a token; only the explicit
            // unknown-route admission path may establish it.
            return None;
        };
        let operation_seq = self.next_operation();
        let session = self.sessions.get_mut(native_id)?;
        session.detail_generation = session
            .detail_generation
            .checked_add(1)
            .expect("OpenCode detail generation exhausted");
        session.operation_watermark = operation_seq;
        session.detail_request_watermark = operation_seq;
        let token = DetailToken {
            operation_seq,
            generation: session.detail_generation,
            input_watermark,
            sweep_watermark,
            response_watermark,
            admission_generation,
            key,
        };
        session.latest_detail = Some(token);
        Some(DetailRefresh {
            native_id: native_id.to_string(),
            token,
        })
    }

    #[allow(dead_code)]
    fn sweep(&mut self) -> SweepToken {
        self.sweep_at(self.sweep_snapshot())
    }

    fn sweep_snapshot(&self) -> SweepSnapshot {
        SweepSnapshot {
            route_operation_watermark: self.operation_seq,
            baselines: self.baselines(),
        }
    }

    fn sweep_at(&mut self, snapshot: SweepSnapshot) -> SweepToken {
        let mut baselines = snapshot.baselines;
        let operation_seq = self.next_operation();
        for session in self.sessions.values_mut() {
            session.operation_watermark = operation_seq;
            session.sweep_watermark = operation_seq;
        }
        for baseline in baselines.values_mut() {
            baseline.sweep_operation = operation_seq;
        }
        self.sweep_generation = self
            .sweep_generation
            .checked_add(1)
            .expect("OpenCode sweep generation exhausted");
        let token = SweepToken {
            operation_seq,
            generation: self.sweep_generation,
            route_operation_watermark: snapshot.route_operation_watermark,
        };
        self.latest_sweep = Some(token);
        self.pending_sweep = Some(token);
        self.latest_sweep_baselines = baselines;
        token
    }

    fn baselines(&self) -> HashMap<String, SweepBaseline> {
        self.sessions
            .iter()
            .filter(|(_, session)| !session.tombstoned())
            .map(|(native_id, session)| {
                (
                    native_id.clone(),
                    SweepBaseline {
                        key: session.key,
                        admission_generation: session.admission_generation,
                        operation_watermark: session.operation_watermark,
                        sweep_operation: 0,
                        input_watermark: session.input_watermark,
                        detail_request_watermark: session.detail_request_watermark,
                        response_watermark: session.response_watermark,
                    },
                )
            })
            .collect()
    }

    /// Liveness lease (T01): `now` is the caller's own receipt-time
    /// observation (`decisions.md` "opencode receipt-time lease basis" —
    /// there is no per-frame emission timestamp on the opencode SSE wire,
    /// so receipt time is the only honest basis available). Every
    /// rejection above returns `None` before any field, including
    /// `last_activity_at`, is mutated (OC-P1).
    fn accept_sse(
        &mut self,
        native_id: &str,
        seq: i64,
        now: Timestamp,
    ) -> Option<(SessionKey, bool)> {
        let last_seq = self.sessions.get(native_id)?.source_seq;
        if last_seq.is_some_and(|last| seq <= last) {
            return None;
        }
        let gap = last_seq.is_some_and(|last| seq - last > 1);
        let operation_seq = self.next_operation();
        let session = self.sessions.get_mut(native_id)?;
        session.source_seq = Some(seq);
        session.operation_watermark = operation_seq;
        session.input_watermark = operation_seq;
        session.last_activity_at = now;
        if session.tombstoned() {
            session.re_admission_proof = None;
        }
        Some((session.key, gap))
    }

    fn resolve_sweep(&mut self, token: SweepToken) {
        if self.pending_sweep != Some(token) {
            return;
        }
        self.pending_sweep = None;
        for session in self.sessions.values_mut() {
            let state = session.proof_state(self.sweep_generation);
            if let Some(proof) = session.re_admission_proof.as_mut() {
                proof.refresh_state(state);
            }
        }
    }

    fn can_commit_detail(&self, native_id: &str, token: DetailToken) -> bool {
        let Some(session) = self.sessions.get(native_id) else {
            return false;
        };
        session.latest_detail == Some(token)
            && session.detail_generation == token.generation
            && session.input_watermark == token.input_watermark
            && session.sweep_watermark == token.sweep_watermark
            && session.response_watermark == token.response_watermark
            && session.admission_generation == token.admission_generation
            && session.key == token.key
            && token.operation_seq > session.last_detail_commit
            && session
                .tombstone_operation
                .map_or(true, |tombstone| token.operation_seq > tombstone)
    }

    fn can_commit_sweep(&self, token: SweepToken) -> bool {
        if self.latest_sweep != Some(token) {
            return false;
        }
        token.operation_seq > self.last_sweep_commit
    }

    fn can_apply_sweep_route(&self, native_id: &str, baseline: &SweepBaseline) -> bool {
        let Some(session) = self.sessions.get(native_id) else {
            return false;
        };
        session.key == baseline.key
            && session.admission_generation == baseline.admission_generation
            && session.operation_watermark >= baseline.operation_watermark
            && session.operation_watermark <= baseline.sweep_operation
            && session.input_watermark == baseline.input_watermark
            && session.detail_request_watermark == baseline.detail_request_watermark
            && session.response_watermark == baseline.response_watermark
    }
}

/// OpenCode wire-to-canonical mapper and its private reconciliation state.
#[derive(Debug, Default)]
pub(crate) struct OpenCodeIngressMapper {
    fence: OpenCodeRefreshFence,
    pending_output: Option<PendingOutput>,
}

#[derive(Debug, Clone)]
struct PendingOutput {
    output: MapperOutput,
    next_event: usize,
    next_tombstone: usize,
}

impl OpenCodeIngressMapper {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Binds a native session to a T04-admitted key.  Binding is intentionally
    /// separate from `SessionRegistry::admit`: T04 owns capacity and key
    /// allocation, while this module owns native ordering state.
    pub(crate) fn bind_session(&mut self, native_id: impl Into<String>, key: SessionKey) -> bool {
        let native_id = native_id.into();
        if !valid_id(&native_id) {
            return false;
        }
        self.fence.bind(&native_id, key)
    }

    /// Binds core identity after the caller has admitted the supplied key.
    /// Identity is retained in the reverse key → identity direction while the
    /// fence retains native route → key.
    pub(crate) fn bind_identity(
        &mut self,
        key: SessionKey,
        session_id: SessionId,
        parent_id: Option<SessionId>,
        project_id: ProjectId,
    ) -> bool {
        self.fence.bind_identity(
            key,
            SessionIdentity {
                session_id,
                parent_id,
                project_id,
            },
        )
    }

    pub(crate) fn key_for_native(&self, native_id: &str) -> Option<SessionKey> {
        self.fence.key_for_native(native_id)
    }

    /// Every currently bound native route id (tombstoned or not). Used
    /// solely by the global-outage fan-out (design §7: a `list_sessions()`
    /// failure fans one `TransportFailed` out to every currently-tracked
    /// session's `PermissionLane`) — `begin_permission_reconcile` already
    /// skips a tombstoned route, so this need not filter one out itself.
    pub(crate) fn tracked_native_ids(&self) -> Vec<String> {
        self.fence.sessions.keys().cloned().collect()
    }

    #[cfg(test)]
    pub(crate) fn identity_for_key(&self, key: SessionKey) -> Option<&SessionIdentity> {
        self.fence.identity_for_key(key)
    }

    /// Removes an admitted native route after its private tombstone has been
    /// published.  The next bind receives a fresh key and fresh watermark.
    pub(crate) fn remove_session(&mut self, native_id: &str) -> Option<SessionKey> {
        self.fence.remove(native_id)
    }

    /// Completes a REST-proven re-admission with the fresh key obtained from
    /// T04.  Until this method succeeds, late SSE remains quarantined.
    pub(crate) fn complete_re_admission(&mut self, native_id: &str, fresh_key: SessionKey) -> bool {
        self.fence.re_admit(native_id, fresh_key)
    }

    /// Applies each canonical event exactly once through the shared
    /// publication handoff, then publishes fenced absence tombstones before
    /// removing their native route and identity.
    pub(crate) fn publish_output<S, F>(
        &mut self,
        registry: &mut crate::session_state::SessionRegistry,
        shell: &mut crate::session_state::PublicationShell<S>,
        output: MapperOutput,
        now: std::time::Instant,
        enqueue: &mut F,
    ) -> Result<Vec<crate::session_state::ApplyReceipt>, HandoffError>
    where
        S: PublicationSink,
        F: FnMut(SessionEvent) -> Result<(), SinkClosed>,
    {
        let mut pending = self.pending_output.take().unwrap_or(PendingOutput {
            output: output.clone(),
            next_event: 0,
            next_tombstone: 0,
        });
        assert_eq!(
            pending.output, output,
            "a failed OpenCode publication must be retried with the same mapper output"
        );

        let mut receipts = Vec::new();
        while pending.next_event < pending.output.events.len() {
            let event = pending.output.events[pending.next_event].clone();
            let receipt = match self.apply_and_publish(registry, shell, event, now, enqueue) {
                Ok(Some(receipt)) => receipt,
                Ok(None) => {
                    panic!("an emitted OpenCode event targets an admitted route")
                }
                Err(error) => {
                    self.pending_output = Some(pending);
                    return Err(error);
                }
            };
            receipts.push(receipt);
            pending.next_event += 1;
        }

        while pending.next_tombstone < pending.output.tombstones.len() {
            let tombstone = pending.output.tombstones[pending.next_tombstone].clone();
            if let Err(error) = self.publish_gone(registry, shell, tombstone, enqueue) {
                self.pending_output = Some(pending);
                return Err(error);
            }
            pending.next_tombstone += 1;
        }

        Ok(receipts)
    }

    fn apply_and_publish<S, F>(
        &self,
        registry: &mut crate::session_state::SessionRegistry,
        shell: &mut crate::session_state::PublicationShell<S>,
        event: CanonicalEvent,
        now: std::time::Instant,
        enqueue: &mut F,
    ) -> Result<Option<crate::session_state::ApplyReceipt>, HandoffError>
    where
        S: PublicationSink,
        F: FnMut(SessionEvent) -> Result<(), SinkClosed>,
    {
        let identities = &self.fence.identities;
        let mut identified_enqueue = |output: PublicationOutput| -> Result<(), HandoffError> {
            let event =
                materialize_publication(identities, &output).map_err(HandoffError::Identity)?;
            enqueue(event).map_err(HandoffError::Sink)
        };
        shell.apply_and_publish_with(registry, event, now, &mut identified_enqueue)
    }

    /// Materializes and publishes one absence tombstone as a single handoff.
    /// The identity lookup happens before enqueue; the native route and its
    /// identity are removed only after the shell has accepted the Gone output.
    fn publish_gone<S, F>(
        &mut self,
        registry: &mut crate::session_state::SessionRegistry,
        shell: &mut crate::session_state::PublicationShell<S>,
        tombstone: AbsenceTombstone,
        enqueue: &mut F,
    ) -> Result<(), HandoffError>
    where
        S: PublicationSink,
        F: FnMut(SessionEvent) -> Result<(), SinkClosed>,
    {
        let identities = &self.fence.identities;
        let mut identified_enqueue = |output: PublicationOutput| -> Result<(), HandoffError> {
            let event =
                materialize_publication(identities, &output).map_err(HandoffError::Identity)?;
            enqueue(event).map_err(HandoffError::Sink)
        };
        shell.publish_gone_with(registry, tombstone.key, &mut identified_enqueue)?;
        let removed = self.remove_session(&tombstone.native_id);
        assert_eq!(removed, Some(tombstone.key));
        Ok(())
    }

    /// Begins a detail request.  The returned token invalidates every older
    /// detail response for this native session.
    #[allow(dead_code)]
    pub(crate) fn begin_detail_refresh(&mut self, native_id: &str) -> Option<DetailRefresh> {
        self.fence.detail(native_id)
    }

    pub(crate) fn detail_snapshot(&self, native_id: &str) -> DetailSnapshot {
        self.fence.detail_snapshot(native_id)
    }

    pub(crate) fn begin_detail_refresh_at(
        &mut self,
        native_id: &str,
        snapshot: DetailSnapshot,
    ) -> Option<DetailRefresh> {
        self.fence.detail_at(native_id, snapshot)
    }

    /// Begins a full list/sweep request.  A later sweep invalidates this one.
    #[allow(dead_code)]
    pub(crate) fn begin_sweep(&mut self) -> SweepToken {
        self.fence.sweep()
    }

    /// Retained until T14 removes the transitional sweep's mapper surface.
    #[allow(dead_code)]
    pub(crate) fn sweep_snapshot(&self) -> SweepSnapshot {
        self.fence.sweep_snapshot()
    }
    /// Retained until T14 removes the transitional sweep's mapper surface.
    #[allow(dead_code)]
    pub(crate) fn begin_sweep_at(&mut self, snapshot: SweepSnapshot) -> SweepToken {
        self.fence.sweep_at(snapshot)
    }

    /// Maps one decoded SSE envelope.  The `Event` remains entirely inside
    /// this adapter-private module; only the returned canonical event can
    /// reach shared code.
    pub(crate) fn map_sse_fragment(
        &mut self,
        event: &Event,
        observed_at: Timestamp,
    ) -> MapperOutput {
        let kind = event.kind.as_str();
        let Some(native_id) = event.session_id.as_deref() else {
            crate::logging::log_dropped_frame("missing_session_id", kind);
            return MapperOutput::default();
        };
        if !valid_id(native_id) {
            crate::logging::log_dropped_frame("invalid_id", kind);
            return MapperOutput::default();
        }
        if event
            .data
            .pointer("/data/sessionID")
            .and_then(Value::as_str)
            != Some(native_id)
        {
            crate::logging::log_dropped_frame("session_id_mismatch", kind);
            return MapperOutput::default();
        }

        // Ephemeral, id-correlated admission lane (design §7's Candidate 2):
        // a named allowlist of exactly these two kinds, checked here before
        // the durable-sequence gate below — never a blanket "no seq -> try
        // anyway" bypass. Every other kind still requires `durable.seq`.
        if matches!(kind, "permission.asked" | "permission.replied") {
            return self.map_permission_fragment(native_id, event, observed_at);
        }

        let Some(seq) = event.seq else {
            crate::logging::log_dropped_frame("missing_seq", kind);
            return MapperOutput::default();
        };
        if seq < 0 {
            crate::logging::log_dropped_frame("negative_seq", kind);
            return MapperOutput::default();
        }

        let Some((key, gap)) = self.fence.accept_sse(native_id, seq, observed_at) else {
            let guard = if self.fence.sessions.contains_key(native_id) {
                "stale_or_duplicate_seq"
            } else {
                "unknown_route"
            };
            crate::logging::log_dropped_frame(guard, kind);
            return MapperOutput::default();
        };

        let mut output = MapperOutput::default();
        if gap {
            if let Some(refresh) = self.fence.detail(native_id) {
                output.detail_refreshes.push(refresh);
            }
        }

        let quarantined = self
            .fence
            .sessions
            .get(native_id)
            .is_some_and(SessionFence::tombstoned);
        let should_refresh = matches!(
            kind,
            "session.execution.started"
                | "session.execution.succeeded"
                | "session.execution.failed"
                | "session.execution.interrupted"
                | "session.tool.called"
                | "session.tool.progress"
                | "session.tool.success"
        );

        if !quarantined {
            if let Some(canonical) = self.map_sse_kind(key, native_id, event, observed_at) {
                // Design §4's "precise coupling": a sequenced `TurnEnded`
                // that ends in error or interruption is the one named,
                // one-way fan-out edge from the sequenced dispatch into
                // `PermissionLane` — live-verified necessary: interrupting
                // a session with an open gate never emits a matching
                // `permission.replied` at all, so without this edge the
                // gate would stay pending forever.
                let retire_permissions = matches!(
                    canonical.kind,
                    CanonicalEventKind::TurnEnded {
                        outcome: Some(TurnOutcome::Failed) | Some(TurnOutcome::Interrupted),
                        ..
                    }
                );
                output.events.push(canonical);
                if retire_permissions {
                    if let Some(session) = self.fence.sessions.get_mut(native_id) {
                        let decision = session.permission.on_turn_ended();
                        log_permission_decision(&decision, "turn_ended_retire_all");
                        if let Some(event) = permission_event(
                            key,
                            decision,
                            observed_at,
                            EventCause::ExternalEvent,
                            session.turn_epoch,
                        ) {
                            output.events.push(event);
                        }
                    }
                }
            }
        } else {
            crate::logging::log_dropped_frame("quarantined", kind);
        }

        if should_refresh && !quarantined && !gap {
            if let Some(refresh) = self.fence.detail(native_id) {
                output.detail_refreshes.push(refresh);
            }
        }
        if quarantined && output.detail_refreshes.is_empty() {
            // A quarantined native session can never be re-admitted from an
            // SSE frame.  Every accepted late frame only requests proof from
            // a current, fenced detail response.
            if let Some(refresh) = self.fence.detail(native_id) {
                output.detail_refreshes.push(refresh);
            }
        }
        output
    }

    fn map_sse_kind(
        &mut self,
        key: SessionKey,
        native_id: &str,
        event: &Event,
        observed_at: Timestamp,
    ) -> Option<CanonicalEvent> {
        let kind = event.kind.as_str();
        let canonical_kind = match kind {
            "session.execution.started" => CanonicalEventKind::TurnStarted,
            "session.execution.succeeded" => CanonicalEventKind::TurnEnded {
                outcome: Some(TurnOutcome::Succeeded),
                attention: None,
                text: None,
            },
            "session.execution.failed" => CanonicalEventKind::TurnEnded {
                outcome: Some(TurnOutcome::Failed),
                attention: None,
                text: None,
            },
            "session.execution.interrupted" => CanonicalEventKind::TurnEnded {
                outcome: Some(TurnOutcome::Interrupted),
                attention: None,
                text: None,
            },
            "session.tool.input.started" => {
                self.record_input_started(
                    native_id,
                    event.data.pointer("/data/id"),
                    event.data.pointer("/data/name"),
                );
                return None;
            }
            "session.tool.called" => self.map_called(
                native_id,
                event.data.pointer("/data/id"),
                event.data.pointer("/data/input"),
            )?,
            "session.tool.progress" => {
                let id = event.data.pointer("/data/id").and_then(Value::as_str)?;
                let session = self.fence.sessions.get(native_id)?;
                if !session.started.contains_key(id) || session.completed.contains(id) {
                    return None;
                }
                CanonicalEventKind::ToolProgressed {
                    id: ToolId::new(id.to_string()),
                }
            }
            "session.tool.success" => {
                let id = event.data.pointer("/data/id").and_then(Value::as_str)?;
                let session = self.fence.sessions.get_mut(native_id)?;
                if !session.started.contains_key(id) || !session.completed.insert(id.to_string()) {
                    return None;
                }
                CanonicalEventKind::ToolFinished {
                    id: ToolId::new(id.to_string()),
                    outcome: ToolOutcome::Succeeded,
                }
            }
            _ => {
                // The single highest-value line in the whole two-tier debug
                // log (`logging/DESIGN.md`): an opencode event kind with no
                // canonical mapping at all is otherwise silently dropped
                // here with no trace — this is exactly the gap that hid the
                // opencode permission-required prompt from `agentgrid`.
                crate::logging::log_unmapped_kind(kind);
                return None;
            }
        };

        // Invariant 2 (T05): the SSE lane is the sole place a turn epoch
        // advances -- `session.execution.started` is the only wire kind that
        // maps to `TurnStarted`. Every other kind (here and the permission/
        // REST lanes) only ever reads the session's current value.
        let turn_epoch = match self.fence.sessions.get_mut(native_id) {
            Some(session) => {
                if matches!(canonical_kind, CanonicalEventKind::TurnStarted) {
                    session.turn_epoch += 1;
                }
                session.turn_epoch
            }
            None => 0,
        };

        Some(CanonicalEvent {
            target: key,
            observed_at,
            cause: EventCause::ExternalEvent,
            kind: canonical_kind,
            turn_epoch,
        })
    }

    fn record_input_started(&mut self, native_id: &str, id: Option<&Value>, name: Option<&Value>) {
        let Some(id) = id.and_then(Value::as_str) else {
            return;
        };
        let Some(name) = name.and_then(Value::as_str) else {
            return;
        };
        if !valid_id(id) || !valid_id(name) {
            return;
        }
        let Some(session) = self.fence.sessions.get_mut(native_id) else {
            return;
        };
        if session.completed.contains(id) {
            return;
        }
        if let Some(existing) = session.started.get(id) {
            if existing.name == name {
                return;
            }
            // Conflicting duplicate: preserve the accepted original and do
            // not create a second interpretation for one native ID.
            return;
        }
        if let Some(existing) = session.fragments.get(id) {
            if existing == name {
                return;
            }
            return;
        }
        if session.fragments.len() >= MAX_TOOL_NAME_FRAGMENTS_PER_SESSION
            || self.fence.fragment_count >= MAX_TOOL_NAME_FRAGMENTS_GLOBAL
        {
            return;
        }
        session.fragments.insert(id.to_string(), name.to_string());
        self.fence.fragment_count += 1;
    }

    fn map_called(
        &mut self,
        native_id: &str,
        id: Option<&Value>,
        input: Option<&Value>,
    ) -> Option<CanonicalEventKind> {
        let id = id.and_then(Value::as_str)?;
        let input = input?;
        if !valid_id(id) || !input.is_object() {
            return None;
        }
        let session = self.fence.sessions.get_mut(native_id)?;
        let name = session.fragments.remove(id)?;
        self.fence.fragment_count -= 1;
        if session.completed.contains(id) {
            return None;
        }
        if session.started.contains_key(id) {
            return None;
        }

        let (line, file) = render_action_line(&name, input);
        session
            .started
            .insert(id.to_string(), ToolFacts { name: name.clone() });
        let behavior = if name == "question" {
            ToolBehavior::RequiresHumanInput(NeedsKind::Question)
        } else {
            ToolBehavior::Ordinary
        };
        Some(CanonicalEventKind::ToolStarted {
            id: ToolId::new(id.to_string()),
            behavior,
            action: Some(line),
            file,
        })
    }

    /// The ephemeral, id-correlated lane's own dispatch (design §7,
    /// `mapper_permission.rs`'s `PermissionLane`): `permission.asked`/
    /// `permission.replied` never carry `durable.seq`, so they never touch
    /// `accept_sse`'s watermarks — this method is the only place either kind
    /// is interpreted. Wire field names (verified live against a real
    /// opencode2 server, `permission.asked`'s gate id is `/data/id`;
    /// `permission.replied`'s is the differently-named `/data/requestID`):
    /// `permission.asked{id, sessionID, action, resources, save, source:
    /// {type, messageID, id}}`, `permission.replied{sessionID, requestID,
    /// reply}`. `source.id` is present on the wire but deliberately not used
    /// for correlation — see [`permission_correlation`]'s doc for the
    /// live-verified collision that ruled it out.
    fn map_permission_fragment(
        &mut self,
        native_id: &str,
        event: &Event,
        observed_at: Timestamp,
    ) -> MapperOutput {
        let kind = event.kind.as_str();
        let Some(session) = self.fence.sessions.get_mut(native_id) else {
            crate::logging::log_dropped_frame("unknown_route", kind);
            return MapperOutput::default();
        };
        if session.tombstoned() {
            crate::logging::log_dropped_frame("quarantined", kind);
            return MapperOutput::default();
        }
        let key = session.key;

        let decision = match kind {
            "permission.asked" => {
                let Some(id) = event.data.pointer("/data/id").and_then(Value::as_str) else {
                    crate::logging::log_dropped_frame("missing_permission_id", kind);
                    return MapperOutput::default();
                };
                if !valid_id(id) {
                    crate::logging::log_dropped_frame("invalid_permission_id", kind);
                    return MapperOutput::default();
                }
                let correlation = permission_correlation(id);
                session.permission.on_asked(id, correlation)
            }
            "permission.replied" => {
                let Some(id) = event
                    .data
                    .pointer("/data/requestID")
                    .and_then(Value::as_str)
                else {
                    crate::logging::log_dropped_frame("missing_permission_id", kind);
                    return MapperOutput::default();
                };
                if !valid_id(id) {
                    crate::logging::log_dropped_frame("invalid_permission_id", kind);
                    return MapperOutput::default();
                }
                session.permission.on_replied(id)
            }
            other => unreachable!(
                "map_permission_fragment dispatched for a kind outside its own allowlist: {other}"
            ),
        };
        log_permission_decision(&decision, kind);
        match permission_event(
            key,
            decision,
            observed_at,
            EventCause::ExternalEvent,
            session.turn_epoch,
        ) {
            Some(event) => MapperOutput::event(event),
            None => MapperOutput::default(),
        }
    }

    /// Test-only compatibility helper for beginning a permission-gate
    /// reconciliation fetch without an explicit pre-fetch snapshot. Production
    /// callers must use [`Self::begin_permission_reconcile_at`].
    #[cfg(test)]
    pub(crate) fn begin_permission_reconcile(
        &self,
        native_id: &str,
    ) -> Option<PermissionReconcileToken> {
        self.begin_permission_reconcile_at(native_id, Some(self.detail_snapshot(native_id)))
    }

    /// Begins a permission-gate reconciliation fetch for `native_id`: the
    /// token captures this session's identity (`key`/`admission_generation`),
    /// the shared REST response watermark, and `PermissionLane`'s own
    /// generation. [`Self::apply_permission_reconcile`] discards the result if
    /// the route, any accepted REST completion, or the permission lane moved
    /// on. `None` when the route is unknown or quarantined — no reconciliation
    /// for a route this mapper cannot currently trust.
    pub(crate) fn begin_permission_reconcile_at(
        &self,
        _native_id: &str,
        snapshot: Option<DetailSnapshot>,
    ) -> Option<PermissionReconcileToken> {
        let DetailSnapshot::Known {
            key,
            admission_generation,
            response_watermark,
            permission_generation,
            ..
        } = snapshot?
        else {
            // FALLBACK-OK: tasks/2026-09-10-turn-boundary-fence-race-implementation.plan.md §6 —
            // no permission reconcile may be minted without a trusted snapshot.
            return None;
        };
        Some(PermissionReconcileToken {
            key,
            admission_generation,
            response_watermark,
            permission_generation,
        })
    }

    /// Applies a permission-reconcile fetch outcome (design §7's
    /// reconciliation-extension contract). A route that changed identity
    /// (removed, or re-admitted with a fresh key) since `token` was captured
    /// is caught here — a coarser fence than `PermissionLane`'s own
    /// generation, needed because that generation alone resets to zero on
    /// every fresh route and cannot by itself distinguish two different
    /// sessions that happen to occupy the same native id at different times.
    pub(crate) fn apply_permission_reconcile(
        &mut self,
        native_id: &str,
        token: PermissionReconcileToken,
        outcome: PermissionReconcileFetch,
        observed_at: Timestamp,
    ) -> MapperOutput {
        let Some(session) = self.fence.sessions.get_mut(native_id) else {
            crate::logging::log_dropped_frame("unknown_route", "permission.reconcile");
            return MapperOutput::default();
        };
        if session.key != token.key || session.admission_generation != token.admission_generation {
            crate::logging::log_dropped_frame("stale_route", "permission.reconcile");
            return MapperOutput::default();
        }
        if session.response_watermark != token.response_watermark {
            crate::logging::log_dropped_frame("stale_rest_response", "permission.reconcile");
            return MapperOutput::default();
        }
        if session.permission.generation() != token.permission_generation {
            // FALLBACK-OK: tasks/2026-09-10-turn-boundary-fence-race-implementation.plan.md §6 —
            // reject every stale permission outcome, including gone and transport failures.
            crate::logging::log_dropped_frame("stale_permission", "permission.reconcile");
            return MapperOutput::default();
        }
        let key = session.key;

        match outcome {
            // Authoritative, not a failure (design §7): routed through the
            // same tombstone plumbing the sweep's own missing-route
            // detection already uses — `PermissionLane` never sees this at
            // all, since the whole session is being torn down.
            PermissionReconcileFetch::SessionGone => {
                crate::logging::log_permission_decision("reconcile_session_gone", native_id);
                MapperOutput {
                    tombstones: vec![AbsenceTombstone {
                        native_id: native_id.to_string(),
                        key,
                    }],
                    ..MapperOutput::default()
                }
            }
            PermissionReconcileFetch::Current(gates) => {
                match session
                    .permission
                    .apply_reconcile(token.permission_generation, gates)
                {
                    PermissionReconcileOutcome::Stale => {
                        crate::logging::log_permission_decision("reconcile_stale", native_id);
                        MapperOutput::default()
                    }
                    PermissionReconcileOutcome::Applied { decision, capped } => {
                        if capped {
                            crate::logging::log_permission_decision("reconcile_capped", native_id);
                        }
                        log_permission_decision(&decision, "permission.reconcile");
                        match permission_event(
                            key,
                            decision,
                            observed_at,
                            EventCause::ExternalObservation,
                            session.turn_epoch,
                        ) {
                            Some(event) => MapperOutput::event(event),
                            None => MapperOutput::default(),
                        }
                    }
                }
            }
            PermissionReconcileFetch::TransportFailed { periodic_paced } => {
                let decision = session.permission.on_reconcile_transport_failed(
                    periodic_paced,
                    PERMISSION_RECONCILE_FAILURE_BOUND,
                );
                log_permission_decision(&decision, "permission.reconcile_transport_failed");
                match permission_event(
                    key,
                    decision,
                    observed_at,
                    EventCause::ExternalObservation,
                    session.turn_epoch,
                ) {
                    Some(event) => MapperOutput::event(event),
                    None => MapperOutput::default(),
                }
            }
        }
    }

    /// Maps a current detail or list response after its private token passes
    /// the local fence.  Callers must invoke `begin_detail_refresh` or
    /// `begin_sweep` before constructing the response.
    pub(crate) fn map_rest_observation(&mut self, observation: RestObservation) -> MapperOutput {
        match observation {
            RestObservation::Detail {
                native_id,
                token,
                info,
                messages,
                observed_at,
            } => self.map_detail(native_id, token, info, messages, observed_at),
            RestObservation::Sweep {
                token,
                sessions,
                messages,
                observed_at,
                limit,
                cursor,
            } => self.map_sweep(token, sessions, messages, observed_at, limit, cursor),
        }
    }

    fn map_detail(
        &mut self,
        native_id: String,
        token: DetailToken,
        info: Result<SessionInfo, RestFailure>,
        messages: MessageFetch,
        observed_at: Timestamp,
    ) -> MapperOutput {
        if !self.fence.can_commit_detail(&native_id, token) {
            return MapperOutput::default();
        }
        let info = match info {
            Ok(info) => info,
            Err(_) => {
                let Some(session) = self.fence.sessions.get_mut(&native_id) else {
                    return MapperOutput::default();
                };
                if session.tombstoned() {
                    return MapperOutput::default();
                }
                session.last_detail_commit = token.operation_seq;
                session.note_rest_response(Some(token.operation_seq));
                session.latest_detail = None;
                // The session response itself never arrived, so this event
                // has no source activity time to offer: `observed_at` is the
                // receipt of the *failure*, never harness activity
                // (`overview.md` R3). The route stays admitted and visibly
                // unknown (T13c); its freshness simply does not move.
                return MapperOutput::event(CanonicalEvent {
                    target: session.key,
                    observed_at,
                    cause: EventCause::ExternalObservation,
                    kind: CanonicalEventKind::SessionObservationUnavailable {
                        source_updated_at: None,
                    },
                    turn_epoch: session.turn_epoch,
                });
            }
        };
        if info.id != native_id || !valid_id(&info.id) {
            return MapperOutput::default();
        }

        let sweep_generation = self.fence.sweep_generation;
        let Some(session) = self.fence.sessions.get_mut(&native_id) else {
            return MapperOutput::default();
        };
        session.last_detail_commit = token.operation_seq;
        session.note_rest_response(Some(token.operation_seq));
        session.latest_detail = None;
        if session.tombstoned() {
            let proof = ReAdmissionProof::new(
                session.key,
                session.admission_generation,
                ReAdmissionEvidence::Detail(token),
                session,
                sweep_generation,
            );
            session.re_admission_proof = Some(proof);
            return MapperOutput {
                re_admissions: vec![ReAdmission {
                    native_id,
                    old_key: session.key,
                }],
                ..MapperOutput::default()
            };
        }

        let kind = observation_kind(&info, &messages, observed_at);
        let metadata = metadata_kind(&info);
        MapperOutput {
            events: vec![
                CanonicalEvent {
                    target: session.key,
                    observed_at,
                    cause: EventCause::ExternalObservation,
                    kind,
                    turn_epoch: session.turn_epoch,
                },
                CanonicalEvent {
                    target: session.key,
                    observed_at,
                    cause: EventCause::ExternalObservation,
                    kind: metadata,
                    turn_epoch: session.turn_epoch,
                },
            ],
            ..MapperOutput::default()
        }
    }

    fn map_sweep(
        &mut self,
        token: SweepToken,
        sessions: Result<Vec<SessionInfo>, RestFailure>,
        mut messages: HashMap<String, MessageFetch>,
        observed_at: Timestamp,
        limit: usize,
        _cursor: Option<String>,
    ) -> MapperOutput {
        let baselines = self.fence.latest_sweep_baselines.clone();
        if !self.fence.can_commit_sweep(token) {
            return MapperOutput::default();
        }
        let Ok(sessions) = sessions else {
            self.fence.resolve_sweep(token);
            return MapperOutput::default();
        };
        if sessions.iter().any(|info| !valid_id(&info.id)) {
            self.fence.resolve_sweep(token);
            return MapperOutput::default();
        }

        // design doc line ~807-808: completeness is proven by the returned
        // count against the requested page size, not by the requested
        // `limit` value alone.  `sessions.len() < limit` strictly proves the
        // page is not capped; `sessions.len() >= limit` means it may be, so
        // no absence decision can be made from it.
        let complete = sessions.len() < limit;
        let mut output = MapperOutput::default();
        let mut listed = HashSet::with_capacity(sessions.len());
        let sweep_generation = self.fence.sweep_generation;

        for info in sessions {
            listed.insert(info.id.clone());
            let message_fetch = match messages.remove(&info.id) {
                Some(fetch) => fetch,
                None => {
                    // FALLBACK-OK: design §7.2 — a sweep may omit a
                    // dependent message response; omitted knowledge is Keep,
                    // never Clear.
                    MessageFetch::NotRequested
                }
            };
            let newer_route = self.fence.sessions.get(&info.id).is_some_and(|session| {
                !baselines.contains_key(&info.id)
                    && session.operation_watermark > token.route_operation_watermark
            });
            if newer_route {
                // FALLBACK-OK: tasks/2026-09-10-turn-boundary-fence-race-implementation.plan.md §6 —
                // routes admitted or changed during the fetch are deferred to the next sweep.
                continue;
            }
            let baseline_eligible = match baselines.get(&info.id) {
                Some(baseline) => self.fence.can_apply_sweep_route(&info.id, baseline),
                None => true,
            };
            if !baseline_eligible {
                // FALLBACK-OK: tasks/2026-09-10-turn-boundary-fence-race-implementation.plan.md §6 —
                // a baseline changed during the fetch is stale and is dropped without retry.
                continue;
            }
            let Some(session) = self.fence.sessions.get_mut(&info.id) else {
                output.admissions.push(AdmissionRequired {
                    native_id: info.id.clone(),
                    created_at: Timestamp::from_epoch_millis(info.time.created),
                    wire_title: info.title.as_deref().map(bound_text),
                });
                continue;
            };
            // A route that was not active when this sweep began may have been
            // admitted or re-admitted while the response was in flight.  Its
            // record belongs to a newer route generation and this old sweep
            // cannot publish it (nor use it as re-admission proof).
            if session.tombstoned() {
                session.note_rest_response(Some(token.operation_seq));
                let proof = ReAdmissionProof::new(
                    session.key,
                    session.admission_generation,
                    ReAdmissionEvidence::Sweep(token),
                    session,
                    sweep_generation,
                );
                session.re_admission_proof = Some(proof);
                output.re_admissions.push(ReAdmission {
                    native_id: info.id.clone(),
                    old_key: session.key,
                });
                continue;
            }
            session.note_rest_response(Some(token.operation_seq));
            let kind = observation_kind(&info, &message_fetch, observed_at);
            let metadata = metadata_kind(&info);
            output.events.push(CanonicalEvent {
                target: session.key,
                observed_at,
                cause: EventCause::ExternalObservation,
                kind,
                turn_epoch: session.turn_epoch,
            });
            output.events.push(CanonicalEvent {
                target: session.key,
                observed_at,
                cause: EventCause::ExternalObservation,
                kind: metadata,
                turn_epoch: session.turn_epoch,
            });
        }

        if complete {
            let stale_proofs: Vec<String> = self
                .fence
                .sessions
                .iter()
                .filter(|(native_id, session)| {
                    session.tombstoned()
                        && !listed.contains(*native_id)
                        && session
                            .re_admission_proof
                            .is_some_and(|proof| proof.accepted_operation < token.operation_seq)
                })
                .map(|(native_id, _)| native_id.clone())
                .collect();
            for native_id in stale_proofs {
                let Some(session) = self.fence.sessions.get_mut(&native_id) else {
                    continue;
                };
                session.re_admission_proof = None;
            }

            let missing: Vec<(String, SessionKey)> = baselines
                .iter()
                .filter(|(native_id, _)| !listed.contains(*native_id))
                .filter_map(|(native_id, baseline)| {
                    if !self.fence.can_apply_sweep_route(native_id, baseline) {
                        return None;
                    }
                    let session = self.fence.sessions.get(native_id)?;
                    if session.tombstoned() {
                        return None;
                    }
                    Some((native_id.clone(), baseline.key))
                })
                .collect();
            for (native_id, key) in missing {
                let Some(session) = self.fence.sessions.get_mut(&native_id) else {
                    continue;
                };
                session.tombstone_operation = Some(token.operation_seq);
                session.re_admission_proof = None;
                self.fence.fragment_count -= session.fragments.len();
                session.fragments.clear();
                output.tombstones.push(AbsenceTombstone { native_id, key });
            }
        }
        self.fence.resolve_sweep(token);
        self.fence.last_sweep_commit = token.operation_seq;
        output
    }

    /// Maps one already-admitted session's current reconnect REST truth
    /// without allocating an operation-sequence token. The caller awaits the
    /// whole resync after the old SSE stream ends and before the new one opens,
    /// so no SSE frame can race this write. A successful resync still advances
    /// the route's response generation: the independent periodic sweep remains
    /// active until its later retirement, and a response it fetched before
    /// this resync must fail its baseline check rather than overwrite newer
    /// state.
    ///
    /// The route's `turn_epoch` is read, never advanced or reset. Resetting it
    /// would put future adapter stamps below the shared machine's monotonic
    /// `current_turn_epoch`, silently rejecting every later event as stale.
    /// Serialized reconnection already prevents an old-connection event from
    /// arriving after resync, so a reset would buy no ordering safety.
    ///
    /// A new native id must be admitted before this call and therefore starts
    /// at epoch zero. A quarantined route remains owned by the sweep/detail
    /// re-admission flow and produces no reconnect observation.
    pub(crate) fn resync_session(
        &mut self,
        native_id: &str,
        info: &SessionInfo,
        messages: &MessageFetch,
        observed_at: Timestamp,
    ) -> MapperOutput {
        let Some(session) = self.fence.sessions.get_mut(native_id) else {
            return MapperOutput::default();
        };
        if session.tombstoned() {
            return MapperOutput::default();
        }
        session.note_rest_response(None);
        let kind = observation_kind(info, messages, observed_at);
        let metadata = metadata_kind(info);
        MapperOutput {
            events: vec![
                CanonicalEvent {
                    target: session.key,
                    observed_at,
                    cause: EventCause::ExternalObservation,
                    kind,
                    turn_epoch: session.turn_epoch,
                },
                CanonicalEvent {
                    target: session.key,
                    observed_at,
                    cause: EventCause::ExternalObservation,
                    kind: metadata,
                    turn_epoch: session.turn_epoch,
                },
            ],
            ..MapperOutput::default()
        }
    }
}

fn valid_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= MAX_ID_BYTES
}

/// Computes one permission gate's correlation candidate: always the gate's
/// own `per_id`, never `source.id`.
///
/// **Deviates from the design doc's original "source.id preferred, per_id
/// fallback" contract — live-verified necessary, not a stylistic choice.**
/// Using the blocked tool's own call id as the *episode-wide* asserted
/// correlation collides with `session_state::machine.rs::on_tool_finished`'s
/// pre-existing, unrelated correlated-wait auto-clear (built for a 1:1
/// tool-to-wait model, e.g. Claude's `AskUserQuestion`): approving the
/// gate whose tool id happened to be the asserted correlation let that
/// tool's own `session.tool.success` clear the *whole* wait immediately,
/// even with a sibling concurrent gate still genuinely pending — live
/// -reproduced (two concurrent gates, approve the first-opened one, the
/// tile fell back to `Running` while the second gate was still open). A
/// gate's `per_id` (`per_...`) can never collide with a real `ToolId`
/// (`call_...`/harness-specific call ids), so it cannot trigger that
/// auto-clear at all. `source.id` is therefore not read at all any more —
/// this function is now the identity function, kept named and documented
/// (rather than inlined at the call site) so the reasoning above stays
/// attached to the correlation decision, not buried in `map_permission_
/// fragment`'s dispatch.
fn permission_correlation(per_id: &str) -> String {
    per_id.to_string()
}

/// Translates one `PermissionDecision` into the canonical event it emits, if
/// any (design §7: `Opened`/`Retired` are the only decisions that ever
/// produce a canonical event — `Tracked`/`NoOp`/`Capped` are real
/// accept/drop decisions in their own right, logged by the caller, but never
/// reach shared code). `cause` distinguishes an SSE-driven decision
/// (`ExternalEvent`) from a REST-reconcile-driven one (`ExternalObservation`)
/// — the same distinction every other SSE-vs-REST canonical event in this
/// file already makes.
fn permission_event(
    key: SessionKey,
    decision: PermissionDecision,
    observed_at: Timestamp,
    cause: EventCause,
    turn_epoch: u64,
) -> Option<CanonicalEvent> {
    let kind = match decision {
        PermissionDecision::Opened(correlation) => CanonicalEventKind::HumanAttentionRequested {
            kind: NeedsKind::Permission,
            related_tool: Some(correlation),
            text: None,
            detail: AttentionDetail::Primary,
        },
        PermissionDecision::Retired(correlation) => CanonicalEventKind::HumanAttentionResolved {
            related_tool: correlation,
        },
        PermissionDecision::Tracked | PermissionDecision::NoOp | PermissionDecision::Capped => {
            return None
        }
    };
    Some(CanonicalEvent {
        target: key,
        observed_at,
        cause,
        kind,
        turn_epoch,
    })
}

/// Every `PermissionLane` accept/drop decision is logged (design §7's
/// `PermissionLane` contract) — `kind` is the triggering wire event kind or
/// a fixed label for a non-SSE trigger (turn-error retire-all, reconcile).
fn log_permission_decision(decision: &PermissionDecision, kind: &str) {
    let label = match decision {
        PermissionDecision::Opened(_) => "opened",
        PermissionDecision::Retired(_) => "retired",
        PermissionDecision::Tracked => "tracked",
        PermissionDecision::NoOp => "noop",
        PermissionDecision::Capped => "capped",
    };
    crate::logging::log_permission_decision(label, kind);
}

fn bound_text(value: &str) -> String {
    if value.len() <= MAX_RENDERED_BYTES {
        return value.to_string();
    }
    let mut end = MAX_RENDERED_BYTES.saturating_sub("…[truncated]".len());
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…[truncated]", &value[..end])
}

fn collapse_newlines(value: &str) -> String {
    bound_text(&collapse_text(value))
}

fn render_action_line(name: &str, input: &Value) -> (String, Option<String>) {
    match name {
        "shell" => match input.get("command").and_then(Value::as_str) {
            Some(command) => (collapse_newlines(command), None),
            None => {
                // FALLBACK-OK: the captured action renderer retains the
                // shell action with an empty rendered command when the
                // optional command field is absent.
                (String::new(), None)
            }
        },
        "edit" => {
            let file = input.get("path").and_then(Value::as_str).map(bound_text);
            let action = match input.get("path").and_then(Value::as_str) {
                Some(path) => format!("editing: {}", bound_text(basename(path))),
                None => {
                    // FALLBACK-OK: the captured action renderer keeps the
                    // explicit edit verb when its optional path is absent.
                    "editing: ".to_string()
                }
            };
            (action, file)
        }
        "write" => (
            format!("running: {}", bound_text(name)),
            input.get("path").and_then(Value::as_str).map(bound_text),
        ),
        "question" => {
            let question = input
                .pointer("/questions/0/question")
                .and_then(Value::as_str)
                .map(collapse_newlines);
            let line = match question {
                Some(question) => format!("asking: {question}"),
                None => "running: question".to_string(),
            };
            (bound_text(&line), None)
        }
        other => (format!("running: {}", bound_text(other)), None),
    }
}

/// Maps one REST response's current session state. `SessionInfo.time.updated`
/// is the OpenCode source-authoritative activity timestamp (dashboard client
/// R1.4; overview R3); `observed_at` remains the transport receipt time.
///
/// Both this kind and [`metadata_kind`] are derived from the one response the
/// caller fetched, so both report [`source_activity_at`] as their freshness
/// basis — one observation, one activity time (T18 acceptance 1).
///
/// T19 v3 Rule 1 (`T19-opencode-heartbeat-removal.md`): this decision returns
/// an **explicit outcome**, never a default. Only the wire's own
/// [`LatestTurnEvidence::UnfinishedAssistant`] reading attests an open turn.
/// An absent history, a newest user message, a probe that was never made and a
/// failed probe establish nothing and produce the per-session unavailable
/// outcome instead — at any age, including immediately fresh, because age
/// cannot turn an unsupported assertion into evidence. No other field on this
/// server attests openness either: `outcome`/`time.idle` do not populate on
/// the live server (`decisions.md`, 2026-09-19), so `time.idle` stays terminal
/// *status* evidence only.
fn observation_kind(
    info: &SessionInfo,
    messages: &MessageFetch,
    observed_at: Timestamp,
) -> CanonicalEventKind {
    let unavailable = CanonicalEventKind::SessionObservationUnavailable {
        source_updated_at: Some(source_activity_at(info)),
    };
    let evidence = match messages {
        MessageFetch::Probed(evidence) => Some(*evidence),
        MessageFetch::Succeeded(messages) => Some(opencode_client::latest_turn_evidence(messages)),
        // Nothing was established: no probe was made, or the probe failed.
        MessageFetch::NotRequested | MessageFetch::Failed(_) => None,
    };
    let Some(evidence) = evidence else {
        // The session response itself *did* arrive, so its own `time.updated`
        // is real harness activity even though the turn cannot be
        // established: this event carries that time (never the receipt) and
        // changes only the observation marker.
        return unavailable;
    };
    let (last_user_prompt, final_assistant_text) = match messages {
        MessageFetch::Succeeded(messages) => {
            let user = latest_user_text(messages).map(|text| bound_text(&text));
            let assistant =
                opencode_client::latest_assistant_text(messages).map(|text| bound_text(&text));
            (observed_text(user), observed_text(assistant))
        }
        MessageFetch::Probed(_) | MessageFetch::NotRequested | MessageFetch::Failed(_) => {
            (ObservedField::Keep, ObservedField::Keep)
        }
    };
    let verdict = match messages {
        MessageFetch::Succeeded(messages) => {
            opencode_client::latest_assistant_text(messages).map(|text| {
                if crate::text::looks_like_question(&text) {
                    NeedsKind::Question
                } else {
                    NeedsKind::Nudge
                }
            })
        }
        // A probe carries no message text: it can attest that a turn is open,
        // never what it ended with.
        MessageFetch::Probed(_) | MessageFetch::NotRequested | MessageFetch::Failed(_) => None,
    };
    let turn = match evidence {
        LatestTurnEvidence::UnfinishedAssistant => ObservedTurn::OpenNow {
            observed_open_at: observed_at,
        },
        LatestTurnEvidence::FinishedAssistant => ObservedTurn::ClosedNow {
            status_since: Timestamp::from_epoch_millis(match info.time.idle {
                Some(idle) => idle,
                None => {
                    // FALLBACK-OK: existing OpenCode running rule — when
                    // `time.idle` is absent, `time.updated` is the only
                    // available terminal timestamp.
                    info.time.updated
                }
            }),
            outcome: info.outcome.as_deref().and_then(map_turn_outcome),
            attention: verdict,
        },
        // An outstanding user request and an absent history both leave the
        // question open: the wire says nothing about whether a turn is
        // running for them (T19 v3 Rule 1).
        LatestTurnEvidence::NonAssistantMessage | LatestTurnEvidence::Absent => return unavailable,
    };
    CanonicalEventKind::SessionObserved {
        source_updated_at: source_activity_at(info),
        descriptor: DescriptorObservation {
            wire_title: observed_text(info.title.as_deref().map(bound_text)),
        },
        turn,
        content: ContentObservation {
            last_user_prompt,
            final_assistant_text,
        },
    }
}

/// `tasks/2026-09-16-session-metadata/design.md` P3: model/usage, typed from
/// `SessionInfo` fields the adapter already fetches on every REST detail
/// refresh and sweep — no new fetching, no new polling. Title is
/// deliberately `Keep` here — it is already carried by the sibling
/// `SessionObserved` event's `descriptor.wire_title` (`observation_kind`,
/// above) built from the same `info`; asserting it a second time through
/// this event would duplicate, not add, a fact. `usage` is always `Set`:
/// `tokens` is a required, always-present field on every session response
/// (verified live against opencode2 v0.0.0-beta-19234, `GET /api/session`),
/// never something this adapter fails to fetch. `model` is `Keep`, not
/// `Clear`, when absent — an adapter must not encode "unknown" as proven
/// absence (design.md's `ObservedField` contract).
///
/// T18: this event is derived from the *same* REST response as its sibling
/// `SessionObserved`, so it carries the very same source activity time —
/// `SessionInfo.time.updated`, via [`source_activity_at`] — never the
/// envelope's receipt time. The two events must agree, or the metadata
/// companion would silently re-date a historical session to "now" the
/// instant after its truthful sibling dated it correctly.
fn metadata_kind(info: &SessionInfo) -> CanonicalEventKind {
    CanonicalEventKind::SessionMetadataUpdated {
        source_updated_at: Some(source_activity_at(info)),
        title: ObservedField::Keep,
        model: match info.model.as_ref() {
            Some(model) => ObservedField::Set(bound_text(&model.id)),
            None => ObservedField::Keep,
        },
        usage: ObservedField::Set(Usage {
            input_tokens: info.tokens.input,
            output_tokens: info.tokens.output,
            cache_read_tokens: info.tokens.cache.read,
            cache_creation_tokens: info.tokens.cache.write,
            reasoning_tokens: info.tokens.reasoning,
        }),
    }
}

/// The one REST activity fact this adapter accepts for a session response:
/// its own `SessionInfo.time.updated` (`docs/specs/dashboard/client.md` R1.4
/// — "OpenCode REST uses `SessionInfo.time.updated`"; `overview.md` R3 —
/// "source-authoritative activity time for a state observation"). The field
/// is required on every session response, so no fallback exists here, and
/// the envelope's receipt time is never one. `time.idle` stays terminal
/// *status* evidence for `ClosedNow`'s `status_since` (which falls back to
/// `time.updated` only for that purpose — see `observation_kind`).
fn source_activity_at(info: &SessionInfo) -> Timestamp {
    Timestamp::from_epoch_millis(info.time.updated)
}

fn observed_text(value: Option<String>) -> ObservedField<String> {
    match value {
        Some(value) => ObservedField::Set(value),
        None => ObservedField::Clear,
    }
}

fn map_turn_outcome(outcome: &str) -> Option<TurnOutcome> {
    match outcome {
        "success" | "succeeded" => Some(TurnOutcome::Succeeded),
        "failure" | "failed" | "error" => Some(TurnOutcome::Failed),
        "interrupted" => Some(TurnOutcome::Interrupted),
        _ => None,
    }
}

fn latest_user_text(messages: &[Message]) -> Option<String> {
    messages
        .iter()
        .filter(|message| message.kind == "user")
        .max_by_key(|message| message.time.created)
        .map(|message| {
            message
                .content
                .iter()
                .filter(|part| part.kind == "text")
                .filter_map(|part| part.text.as_deref())
                .collect::<Vec<_>>()
                .join("")
        })
}

#[cfg(test)]
#[path = "mapper_tests.rs"]
mod tests;
