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
//! CONTRACT: ClaudeAdapter (T03/T08; `docs/specs/dashboard/claude.md` R13-R17;
//! `crates/dashboard/src/claude/DESIGN.md`)
//!
//! GUARANTEES:
//!   - Implements [`HarnessAdapter`] with `HarnessKind("claude")` and exposes
//!     [`ClaudeAdapter::channel`], an unbounded channel on which T04 submits
//!     typed T02 envelopes in receipt order.
//!   - Processes envelopes serially in channel order; a bad decoded record
//!     (a non-version-1 protocol) is a category-only drop that does not stop
//!     the task or emit partial state.
//!   - Every validated envelope's native top-level/child route is admitted and
//!     bound to a fresh, caller-owned [`SessionKey`] before mapping, and is
//!     processed through exactly one [`mapper::ClaudeIngressMapper::map_and_publish`]
//!     call; the shared reducer is the sole semantic owner (design §1). This
//!     adapter never constructs a `SessionSnapshot`/`SessionEvent` directly and
//!     never calls a private per-adapter reducer.
//!   - Runs a 30-second heartbeat lane against the same task-local mapper/
//!     registry/publication state (`session_state::HEARTBEAT_INTERVAL`).
//!   - Stops cleanly when the input channel closes, and stops the whole task
//!     (processing no further input or heartbeat) the moment the sink closes —
//!     a `SinkClosed` handoff error is a typed stop condition, never a
//!     panic and never a reason to fabricate a `Gone`.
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

use std::path::Path;
use std::time::Instant;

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
    deliver, deliver_to, parse_hook_input, serialize_envelope, ClaudeEvent, ClaudeHookRecord,
    ClaudeIpcEnvelope, DeliveryOutcome, DropReason, EnvelopeSerializeError, ParseOutcome,
    ReceivedAt, SessionEndReason, SessionStartSource, ENVELOPE_PROTOCOL_VERSION, MAX_CWD_LEN,
    MAX_ENVELOPE_BYTES, MAX_FIELD_BYTES, MAX_HOOK_INPUT_BYTES, MAX_LABEL_LEN, MAX_SESSION_ID_LEN,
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
                        // (`logging/DESIGN.md`'s Correlation section), so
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
                        if !ensure_route(&mut mapper, &mut registry, &mut project_cache, &envelope) {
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
    envelope: &ClaudeIpcEnvelope,
) -> bool {
    let native_session_id = envelope.record.session_id.as_str();
    let agent_id = envelope.record.event.agent_id();
    if mapper.key_for_native(native_session_id, agent_id).is_some() {
        return true;
    }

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
    mapper.bind_identity(key, session_id, parent_id, project_id)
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
