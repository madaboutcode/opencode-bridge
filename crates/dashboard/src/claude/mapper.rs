//! Claude ingress mapping into the shared session-state vocabulary.
//!
//! This is the Claude-specific boundary described by
//! `tasks/2026-09-08-session-state-machine.design.md` §7.1 and §8.1. It owns
//! the facts that must not leak into `session_state`: native Claude identity,
//! `agent_id` routing, bounded JSON rendering, special-tool classification,
//! and the private `prompt_id`/tool binding used for no-ID attention signals.
//! Widened 2026-09-16 (`tasks/2026-09-16-session-metadata/design.md` P2) to
//! also own transcript file reading: opening a `transcript_path` the hook
//! boundary carried, tailing it (`claude::transcript_tail`), decoding its
//! lines (`claude::transcript_decode`), and folding/rolling up the result
//! (`claude::transcript_state`) into a title/model/usage companion event —
//! private wiring exactly like this module's own bounded-JSON action
//! rendering, never a concept `session_state` or anything outside `claude`
//! sees.
//!
//! CONTRACT: ClaudeIngressMapper (design §8.1; T05 contract version 4)
//!
//! GUARANTEES:
//!   - `map_envelope` maps at most one provider-neutral `CanonicalEvent` for
//!     each corrected, bounded Claude envelope; unsupported notification
//!     subtypes map none. `map_and_publish` (the runtime's sole entry point)
//!     additionally emits up to two more `SessionMetadataUpdated` companions
//!     from the session's own transcript file(s) once that primary event is
//!     confirmed applied — one for the envelope's own target, and, when it
//!     targets a subagent, one more for that subagent's parent's usage
//!     rollup (`tasks/2026-09-16-session-metadata/design.md` P2, rule 5;
//!     `refresh_transcripts`/`emit_metadata`). Every companion carries
//!     `EventCause::ExternalObservation`, never `ExternalEvent` — the shared
//!     reducer (sealed, `session_state::machine`) is what this depends on to
//!     keep an unchanged re-observation from renewing a session's liveness
//!     lease (design rule 2); this module only has to tag the cause
//!     correctly and fold usage idempotently (see `transcript_state.rs`).
//!     Those companions also carry **no activity evidence at all**
//!     (`source_updated_at: None`): a transcript file's re-read receipt is
//!     transport timing, not proof the session did anything, so it can
//!     neither advance active-window freshness nor be presented as the
//!     session's activity time. The metadata facts themselves are still
//!     delivered — the reducer writes title/model/usage regardless.
//!   - `transcript_path` is opened only on `SessionStart`/`SubagentStart`
//!     (the only two events it ever crosses on, `claude.md` R14) and only to
//!     learn title/model/token-count facts — never message text, tool
//!     input, or tool output (`claude::transcript_decode`'s own CONTRACT).
//!     A subagent's own transcript/sidecar paths are derived from its
//!     parent's crossed path, never delivered directly (design's "Verified
//!     facts").
//!   - Binds native top-level/child routes only to caller-supplied, already
//!     admitted opaque keys; it never allocates registry machines while
//!     interpreting an envelope.
//!   - Rejects active-key aliases and permanently retires a key after a
//!     successfully published Gone; a fresh route must use a fresh key.
//!   - Creates a native tool binding only after `SessionRegistry::apply`
//!     accepts and retains the corresponding `ToolStarted`, including a start
//!     whose human wait is refused with `OverlappingHumanWait`; genuinely
//!     rejected starts receive no binding. Terminal and session removal remove
//!     bindings before they can be used for later correlation.
//!   - Correlates a no-ID permission by unique `(prompt_id, tool_name)` and a
//!     notification by unique `prompt_id`; zero or multiple candidates remain
//!     uncorrelated and use the top-level fallback.
//!   - Treats an explicit `tool_use_id` as authoritative: a failed exact
//!     lookup remains uncorrelated and never falls back through `prompt_id`.
//!   - Keeps `prompt_id`, native names, and parsed JSON private to this module.
//!     Canonical events contain only bounded rendered text and provider-neutral
//!     IDs/facts.
//!
//! EXPECTS:
//!   - The envelope has passed the versioned hook/wire decoder and arrives in
//!     the adapter's delivery order.
//!   - The runtime applies mapped events through `map_and_publish`; private
//!     binding lifecycle follows that handoff's successful typed receipt, and
//!     the handoff itself materializes identified `SessionEvent` values.
//!
//! FAILURE BEHAVIOR:
//!   - An unbound or stale native route returns a typed mapping error and emits
//!     no canonical event. Registry admission is caller-owned.
//!   - A sink failure leaves semantic state applied but keeps publication
//!     bookkeeping and identity cleanup uncommitted; retrying the same event
//!     does not apply it again.
//!   - Missing or ambiguous correlation stays uncorrelated; no latest-tool or
//!     order-based fallback is attempted. Invalid/truncated bounded JSON uses
//!     the existing generic action/permission renderer fallback.
//!   - A transcript or sidecar file that cannot currently be read (not yet
//!     created — a real race, since `SubagentStart`'s hook can fire before
//!     Claude creates the child's transcript file — transiently
//!     unavailable, or malformed) leaves that fact `Keep` for this refresh;
//!     it is never a reason to drop the envelope's own primary event or stop
//!     the adapter task (`claude::transcript_state`'s own FAILURE BEHAVIOR).
//!
//! DOES NOT:
//!   - Retain raw hook JSON, expose Claude fields to shared state, publish
//!     snapshots directly, or alter the legacy `claude::state` reducer.
//!   - Read anything out of a transcript beyond title, model, and token
//!     counts (`claude::transcript_decode`'s own boundary) — message text,
//!     tool input, and tool output are never read from a transcript line,
//!     matching the same discipline this module already applies to bounded
//!     hook fields.
//!   - Re-read a transcript, or emit its companion event, on
//!     `SubagentStop`/`SessionEnd` — design rule 4: a subagent's metadata is
//!     established at/after `SubagentStart` and never re-derived at stop,
//!     the exact failure this design exists to fix (a model fact landing on
//!     an already-tombstoned child).
//!
//! KNOWN LIMITATIONS:
//!   - Claude parallel delivery ordering (concurrent hook connections,
//!     `claude/listener.rs`'s `MAX_CONCURRENT_CONNECTIONS`, have no preserved
//!     firing order) is defended at the shared-core boundary, not here
//!     (Invariant 2, T05, `tasks/2026-09-19-invariant-rebuild-completion/
//!     contracts/T05-monotonic-epoch.md`): `ClaudeTargetRouter` stamps an
//!     adapter-local `turn_epoch` on every canonical event via `canonical()`,
//!     incremented only when the mapped event is `TurnStarted`; never a
//!     wire-derived value (Claude's hook fields carry none).
//!     `session_state::machine` rejects an event whose `turn_epoch` is older
//!     than the session's currently-recorded one instead of applying it.
//!     Question-tool failure/cancellation and resolution of an unprovable
//!     permission remain deferred by the delivery profile.
//!   - Retired keys are retained for the life of the process to prevent
//!     stale-reference aliasing; reclamation occurs only on process restart.
//!   - Once a session has any transcript involvement, every subsequent
//!     routed event for it re-emits its metadata companion, whether or not
//!     the transcript actually changed — a republish, gated only by
//!     `ClaudeTranscriptState::is_tracked` to spare a session with no
//!     transcript at all, not by a per-refresh "did anything change" check
//!     of this module's own. Mirrors `opencode::mapper`'s own
//!     `metadata_kind` precedent; the shared reducer's own equality check is
//!     what keeps this from renewing an unchanged session's liveness lease
//!     (design rule 2), not this module.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::Value;

use crate::adapter::SessionEvent;
use crate::adapter_identity::{materialize_publication, IdentityError, SessionIdentity};
use crate::session_state::events::{
    AttentionDetail, CanonicalEvent, CanonicalEventKind, Descriptor, EventCause, ObservedField,
    SessionKey, ToolBehavior, ToolId, ToolOutcome, TurnOutcome,
};
#[cfg(test)]
use crate::session_state::machine::Transition;
#[cfg(test)]
use crate::session_state::publication::tool_started_receipt;
use crate::session_state::publication::{
    ApplyReceipt, PublicationOutput, PublicationShell, PublicationSink, SinkClosed,
};
use crate::session_state::registry::{AdmissionError, SessionRegistry};
use crate::snapshot::{NeedsKind, ProjectId, SessionId, Timestamp};
use crate::text::looks_like_question;

use super::action_line;
use super::hook::{ClaudeEvent, ClaudeIpcEnvelope};
use super::transcript_state::ClaudeTranscriptState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MapperError {
    Admission(AdmissionError),
    UnboundRoute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HandoffError {
    Mapping(MapperError),
    Identity(IdentityError),
    Sink(SinkClosed),
}

impl From<AdmissionError> for MapperError {
    fn from(error: AdmissionError) -> Self {
        Self::Admission(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct NativeTarget {
    session_id: String,
    agent_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct NativeTool {
    session_id: String,
    tool_use_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenToolBinding {
    native: NativeTool,
    target: SessionKey,
    tool_id: ToolId,
    prompt_id: Option<String>,
    tool_name: String,
}

/// Private Claude native-identity and prompt/tool correlation state.
#[derive(Debug, Default)]
pub(crate) struct ClaudeTargetRouter {
    routes: HashMap<NativeTarget, SessionKey>,
    identities: HashMap<SessionKey, SessionIdentity>,
    retired_keys: HashSet<SessionKey>,
    bindings: HashMap<NativeTool, OpenToolBinding>,
    pending_starts: HashMap<(SessionKey, ToolId), OpenToolBinding>,
    pending_terminals: HashMap<(SessionKey, ToolId), NativeTool>,
    /// Invariant 2 (T05): each admitted session's adapter-local turn
    /// counter, stamped onto every `CanonicalEvent` this router maps for it
    /// before it reaches shared core. Absent means 0 (no turn started yet) —
    /// mirrors every other per-session map here in never needing an
    /// explicit zero-entry at admission.
    turn_epochs: HashMap<SessionKey, u64>,
}

impl ClaudeTargetRouter {
    fn target(
        &mut self,
        session_id: &str,
        agent_id: Option<&str>,
        registry: &mut SessionRegistry,
        _created_at: Timestamp,
    ) -> Result<SessionKey, MapperError> {
        let native = NativeTarget {
            session_id: session_id.to_owned(),
            agent_id: agent_id.map(str::to_owned),
        };
        let key = self
            .routes
            .get(&native)
            .copied()
            .ok_or(MapperError::UnboundRoute)?;
        if !registry.contains(key) {
            self.routes.remove(&native);
            self.identities.remove(&key);
            self.retired_keys.insert(key);
            return Err(MapperError::UnboundRoute);
        }
        Ok(key)
    }

    fn bind(&mut self, native: NativeTarget, key: SessionKey) -> bool {
        if self.retired_keys.contains(&key)
            || self.routes.contains_key(&native)
            || self.routes.values().any(|bound| *bound == key)
        {
            return false;
        }
        self.routes.insert(native, key);
        true
    }

    fn bind_identity(&mut self, key: SessionKey, identity: SessionIdentity) -> bool {
        if self.retired_keys.contains(&key) || !self.routes.values().any(|bound| *bound == key) {
            return false;
        }
        self.identities.insert(key, identity);
        true
    }

    fn key_for_native(&self, session_id: &str, agent_id: Option<&str>) -> Option<SessionKey> {
        self.routes
            .get(&NativeTarget {
                session_id: session_id.to_owned(),
                agent_id: agent_id.map(str::to_owned),
            })
            .copied()
    }

    fn identity_for_key(&self, key: SessionKey) -> Option<&SessionIdentity> {
        self.identities.get(&key)
    }

    fn binding_for_tool(
        &mut self,
        session_id: &str,
        tool_use_id: &str,
        registry: &SessionRegistry,
    ) -> Option<OpenToolBinding> {
        let native = NativeTool {
            session_id: session_id.to_owned(),
            tool_use_id: tool_use_id.to_owned(),
        };
        let binding = self.bindings.get(&native).cloned();
        if let Some(binding) = &binding {
            if registry.contains(binding.target) {
                return Some(binding.clone());
            }
            self.bindings.remove(&native);
        }
        None
    }

    fn unique_prompt_binding(
        &mut self,
        session_id: &str,
        prompt_id: Option<&str>,
        tool_name: Option<&str>,
        registry: &SessionRegistry,
    ) -> Option<OpenToolBinding> {
        self.prune_stale(registry);
        let prompt_id = prompt_id?;
        let candidates: Vec<OpenToolBinding> = self
            .bindings
            .values()
            .filter(|binding| {
                binding.native.session_id == session_id
                    && binding.prompt_id.as_deref() == Some(prompt_id)
                    && tool_name.map_or(true, |name| binding.tool_name == name)
            })
            .cloned()
            .collect();
        match candidates.as_slice() {
            [candidate] => Some(candidate.clone()),
            _ => None,
        }
    }

    fn prepare_start(&mut self, binding: OpenToolBinding) {
        self.pending_starts
            .insert((binding.target, binding.tool_id.clone()), binding);
    }

    fn prepare_terminal(&mut self, target: SessionKey, tool_id: ToolId, native: NativeTool) {
        self.pending_terminals.insert((target, tool_id), native);
    }

    fn commit(&mut self, event: &CanonicalEvent, receipt: &ApplyReceipt) {
        let transition = &receipt.transition;
        match &event.kind {
            CanonicalEventKind::ToolStarted { id, .. } => {
                // T03 retains a new tool when semantic state changes, even if
                // its second human wait is refused with OverlappingHumanWait.
                // An identical duplicate is retained with no diagnostic;
                // conflicting and capacity-rejected starts are neither.
                if receipt
                    .tool_started
                    .as_ref()
                    .is_some_and(|proof| proof.target == event.target && proof.id == *id)
                {
                    if let Some(binding) = self.pending_starts.remove(&(event.target, id.clone())) {
                        self.bindings.insert(binding.native.clone(), binding);
                    }
                } else {
                    self.pending_starts.remove(&(event.target, id.clone()));
                }
            }
            CanonicalEventKind::ToolFinished { id, .. } => {
                if let Some(native) = self.pending_terminals.remove(&(event.target, id.clone())) {
                    self.bindings.remove(&native);
                }
            }
            CanonicalEventKind::SessionEnded => {
                if matches!(
                    transition.publication,
                    crate::session_state::Publication::Gone
                ) {
                    self.remove_session(event.target);
                }
            }
            _ => {}
        }
    }

    fn discard_pending(&mut self, event: &CanonicalEvent) {
        if let CanonicalEventKind::ToolStarted { id, .. } = &event.kind {
            self.pending_starts.remove(&(event.target, id.clone()));
        }
        if let CanonicalEventKind::ToolFinished { id, .. } = &event.kind {
            self.pending_terminals.remove(&(event.target, id.clone()));
        }
    }

    fn remove_session(&mut self, target: SessionKey) {
        self.retired_keys.insert(target);
        self.routes.retain(|_, key| *key != target);
        self.identities.remove(&target);
        self.bindings.retain(|_, binding| binding.target != target);
        self.pending_starts.retain(|(key, _), _| *key != target);
        self.pending_terminals.retain(|(key, _), _| *key != target);
        self.turn_epochs.remove(&target);
    }

    fn prune_stale(&mut self, registry: &SessionRegistry) {
        let stale: Vec<SessionKey> = self
            .routes
            .values()
            .copied()
            .filter(|key| !registry.contains(*key))
            .collect();
        self.retired_keys.extend(stale);
        self.routes.retain(|_, key| registry.contains(*key));
        self.identities.retain(|key, _| registry.contains(*key));
        self.bindings
            .retain(|_, binding| registry.contains(binding.target));
        self.pending_starts
            .retain(|(key, _), _| registry.contains(*key));
        self.pending_terminals
            .retain(|(key, _), _| registry.contains(*key));
        self.turn_epochs.retain(|key, _| registry.contains(*key));
    }

    /// Invariant 2 (T05): `target`'s current adapter-local turn epoch (0 if
    /// no turn has started it yet). Read-only — every non-`TurnStarted`
    /// canonical event stamps this value without advancing it.
    fn current_turn_epoch(&self, target: SessionKey) -> u64 {
        self.turn_epochs.get(&target).copied().unwrap_or(0)
    }

    /// Invariant 2 (T05): advances `target`'s turn epoch and returns the new
    /// value. Called only when this router is about to map a
    /// `CanonicalEventKind::TurnStarted` for `target` — the sole event kind
    /// that opens a new turn.
    fn advance_turn_epoch(&mut self, target: SessionKey) -> u64 {
        let next = self.current_turn_epoch(target) + 1;
        self.turn_epochs.insert(target, next);
        next
    }
}

/// Claude's standalone ingress mapper. It maps envelopes against routes bound
/// by the caller and owns only Claude-native correlation state.
#[derive(Debug, Default)]
pub(crate) struct ClaudeIngressMapper {
    router: ClaudeTargetRouter,
    /// Transcript-derived title/model/usage state (`tasks/2026-09-16-
    /// session-metadata/design.md` P2). Populated and read only from
    /// `map_and_publish`'s `refresh_transcripts` step, below — `map_envelope`
    /// itself stays a pure hook-event-to-canonical-event mapping with no file
    /// I/O, matching every other test entry point in this module.
    transcripts: ClaudeTranscriptState,
}

impl ClaudeIngressMapper {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Binds a native Claude route to a caller-allocated key. The mapper never
    /// allocates or admits a registry machine while interpreting an envelope.
    pub(crate) fn bind_session(
        &mut self,
        session_id: impl Into<String>,
        agent_id: Option<String>,
        key: SessionKey,
    ) -> bool {
        self.router.bind(
            NativeTarget {
                session_id: session_id.into(),
                agent_id,
            },
            key,
        )
    }

    /// Adds the core identity resolved by the adapter-owned project resolver.
    /// Identity is kept in both directions: route → key and key → identity.
    pub(crate) fn bind_identity(
        &mut self,
        key: SessionKey,
        session_id: SessionId,
        parent_id: Option<SessionId>,
        project_id: ProjectId,
    ) -> bool {
        self.router.bind_identity(
            key,
            SessionIdentity {
                session_id,
                parent_id,
                project_id,
            },
        )
    }

    pub(crate) fn key_for_native(
        &self,
        session_id: &str,
        agent_id: Option<&str>,
    ) -> Option<SessionKey> {
        self.router.key_for_native(session_id, agent_id)
    }

    pub(crate) fn identity_for_key(&self, key: SessionKey) -> Option<&SessionIdentity> {
        self.router.identity_for_key(key)
    }

    /// Returns every currently bound native route and its opaque key. This is
    /// a read-only seam for Claude's process-identity checker; it does not
    /// expose or mutate shared state.
    pub(crate) fn tracked_routes(&self) -> Vec<(String, Option<String>, SessionKey)> {
        self.router
            .routes
            .iter()
            .map(|(native, key)| (native.session_id.clone(), native.agent_id.clone(), *key))
            .collect()
    }

    /// Maps one corrected envelope to zero or one canonical event. Route
    /// admission happened through [`Self::bind_session`]; a tool binding is
    /// deliberately only staged until [`Self::map_and_publish`] returns its
    /// successful receipt.
    pub(crate) fn map_envelope(
        &mut self,
        registry: &mut SessionRegistry,
        envelope: &ClaudeIpcEnvelope,
    ) -> Result<Option<CanonicalEvent>, MapperError> {
        self.router.prune_stale(registry);
        let observed_at = Timestamp::from_epoch_millis(envelope.record.received_at.0 as i64);
        let session_id = envelope.record.session_id.as_str();
        let event = envelope.record.event.clone();

        let mapped = match event {
            ClaudeEvent::SessionStart { .. } => {
                let target = self
                    .router
                    .target(session_id, None, registry, observed_at)?;
                Some(canonical(
                    target,
                    observed_at,
                    self.router.current_turn_epoch(target),
                    CanonicalEventKind::SessionStarted {
                        descriptor: Descriptor::default(),
                    },
                ))
            }
            ClaudeEvent::UserPromptSubmit { .. } => {
                let target = self
                    .router
                    .target(session_id, None, registry, observed_at)?;
                Some(canonical(
                    target,
                    observed_at,
                    self.router.advance_turn_epoch(target),
                    CanonicalEventKind::TurnStarted,
                ))
            }
            ClaudeEvent::PreToolUse {
                tool_name,
                tool_use_id,
                tool_input,
                prompt_id,
                agent_id,
                ..
            } => {
                let target =
                    self.router
                        .target(session_id, agent_id.as_deref(), registry, observed_at)?;
                let tool_id = ToolId::new(tool_use_id.clone());
                self.router.prepare_start(OpenToolBinding {
                    native: NativeTool {
                        session_id: session_id.to_owned(),
                        tool_use_id,
                    },
                    target,
                    tool_id: tool_id.clone(),
                    prompt_id,
                    tool_name: tool_name.clone(),
                });
                let behavior = if tool_name == "AskUserQuestion" {
                    ToolBehavior::RequiresHumanInput(NeedsKind::Question)
                } else {
                    ToolBehavior::Ordinary
                };
                Some(canonical(
                    target,
                    observed_at,
                    self.router.current_turn_epoch(target),
                    CanonicalEventKind::ToolStarted {
                        id: tool_id,
                        behavior,
                        action: Some(action_line::render_action_line(&tool_name, &tool_input)),
                        file: file_fact(&tool_name, &tool_input),
                    },
                ))
            }
            ClaudeEvent::PostToolUse {
                tool_name: _,
                tool_use_id,
                agent_id,
                ..
            }
            | ClaudeEvent::PostToolUseFailure {
                tool_name: _,
                tool_use_id,
                agent_id,
                ..
            } => {
                let binding = if agent_id.is_none() {
                    self.router
                        .binding_for_tool(session_id, &tool_use_id, registry)
                } else {
                    None
                };
                let target = match agent_id.as_deref() {
                    Some(agent_id) => {
                        self.router
                            .target(session_id, Some(agent_id), registry, observed_at)?
                    }
                    None => match binding {
                        Some(binding) => binding.target,
                        None => self
                            .router
                            .target(session_id, None, registry, observed_at)?,
                    },
                };
                self.router.prepare_terminal(
                    target,
                    ToolId::new(tool_use_id.clone()),
                    NativeTool {
                        session_id: session_id.to_owned(),
                        tool_use_id: tool_use_id.clone(),
                    },
                );
                let outcome = if matches!(&envelope.record.event, ClaudeEvent::PostToolUse { .. }) {
                    ToolOutcome::Succeeded
                } else {
                    ToolOutcome::Failed
                };
                Some(canonical(
                    target,
                    observed_at,
                    self.router.current_turn_epoch(target),
                    CanonicalEventKind::ToolFinished {
                        id: ToolId::new(tool_use_id),
                        outcome,
                    },
                ))
            }
            ClaudeEvent::PermissionRequest {
                tool_name,
                tool_use_id,
                tool_input,
                prompt_id,
            } => {
                let binding = match tool_use_id.as_deref() {
                    Some(tool_use_id) => {
                        self.router
                            .binding_for_tool(session_id, tool_use_id, registry)
                    }
                    None => self.router.unique_prompt_binding(
                        session_id,
                        prompt_id.as_deref(),
                        Some(&tool_name),
                        registry,
                    ),
                };
                let target = match &binding {
                    Some(binding) => binding.target,
                    None => self
                        .router
                        .target(session_id, None, registry, observed_at)?,
                };
                Some(canonical(
                    target,
                    observed_at,
                    self.router.current_turn_epoch(target),
                    CanonicalEventKind::HumanAttentionRequested {
                        kind: NeedsKind::Permission,
                        related_tool: binding.map(|binding| binding.tool_id),
                        text: Some(action_line::render_permission_text(&tool_name, &tool_input)),
                        detail: AttentionDetail::Primary,
                    },
                ))
            }
            ClaudeEvent::PermissionDenied { tool_use_id, .. } => {
                let binding = self
                    .router
                    .binding_for_tool(session_id, &tool_use_id, registry);
                let target = match binding {
                    Some(binding) => binding.target,
                    None => self
                        .router
                        .target(session_id, None, registry, observed_at)?,
                };
                Some(canonical(
                    target,
                    observed_at,
                    self.router.current_turn_epoch(target),
                    CanonicalEventKind::HumanAttentionResolved {
                        related_tool: ToolId::new(tool_use_id),
                    },
                ))
            }
            ClaudeEvent::Elicitation {
                tool_use_id,
                elicitation_request,
                ..
            } => {
                let binding = self
                    .router
                    .binding_for_tool(session_id, &tool_use_id, registry);
                let target = match &binding {
                    Some(binding) => binding.target,
                    None => self
                        .router
                        .target(session_id, None, registry, observed_at)?,
                };
                Some(canonical(
                    target,
                    observed_at,
                    self.router.current_turn_epoch(target),
                    CanonicalEventKind::HumanAttentionRequested {
                        kind: NeedsKind::Question,
                        related_tool: binding.map(|binding| binding.tool_id),
                        text: Some(elicitation_request),
                        detail: AttentionDetail::Primary,
                    },
                ))
            }
            ClaudeEvent::ElicitationResult { tool_use_id, .. } => {
                let binding = self
                    .router
                    .binding_for_tool(session_id, &tool_use_id, registry);
                let target = match binding {
                    Some(binding) => binding.target,
                    None => self
                        .router
                        .target(session_id, None, registry, observed_at)?,
                };
                Some(canonical(
                    target,
                    observed_at,
                    self.router.current_turn_epoch(target),
                    CanonicalEventKind::HumanAttentionResolved {
                        related_tool: ToolId::new(tool_use_id),
                    },
                ))
            }
            ClaudeEvent::Notification {
                notification_type,
                notification_message,
                prompt_id,
            } => {
                let kind = match notification_type.as_deref() {
                    Some("idle_prompt") => NeedsKind::Nudge,
                    Some("permission_prompt") => NeedsKind::Permission,
                    Some("agent_needs_input") => NeedsKind::Question,
                    _ => return Ok(None),
                };
                let binding = self.router.unique_prompt_binding(
                    session_id,
                    prompt_id.as_deref(),
                    None,
                    registry,
                );
                let target = match &binding {
                    Some(binding) => binding.target,
                    None => self
                        .router
                        .target(session_id, None, registry, observed_at)?,
                };
                Some(canonical(
                    target,
                    observed_at,
                    self.router.current_turn_epoch(target),
                    CanonicalEventKind::HumanAttentionRequested {
                        kind,
                        related_tool: binding.map(|binding| binding.tool_id),
                        text: Some(notification_message),
                        detail: AttentionDetail::Fallback,
                    },
                ))
            }
            ClaudeEvent::Stop {
                last_assistant_message,
                agent_id,
                ..
            } => {
                let target =
                    self.router
                        .target(session_id, agent_id.as_deref(), registry, observed_at)?;
                let attention = if looks_like_question(&last_assistant_message) {
                    NeedsKind::Question
                } else {
                    NeedsKind::Nudge
                };
                Some(canonical(
                    target,
                    observed_at,
                    self.router.current_turn_epoch(target),
                    CanonicalEventKind::TurnEnded {
                        outcome: Some(TurnOutcome::Succeeded),
                        attention: Some(attention),
                        text: Some(last_assistant_message),
                    },
                ))
            }
            ClaudeEvent::StopFailure { .. } => {
                let target = self
                    .router
                    .target(session_id, None, registry, observed_at)?;
                Some(canonical(
                    target,
                    observed_at,
                    self.router.current_turn_epoch(target),
                    CanonicalEventKind::TurnEnded {
                        outcome: Some(TurnOutcome::Failed),
                        attention: Some(NeedsKind::Nudge),
                        text: None,
                    },
                ))
            }
            ClaudeEvent::SubagentStart { agent_id, .. } => {
                let target =
                    self.router
                        .target(session_id, Some(&agent_id), registry, observed_at)?;
                Some(canonical(
                    target,
                    observed_at,
                    self.router.advance_turn_epoch(target),
                    CanonicalEventKind::TurnStarted,
                ))
            }
            ClaudeEvent::SubagentStop { agent_id, .. } => {
                let target =
                    self.router
                        .target(session_id, Some(&agent_id), registry, observed_at)?;
                Some(canonical(
                    target,
                    observed_at,
                    self.router.current_turn_epoch(target),
                    CanonicalEventKind::SessionEnded,
                ))
            }
            ClaudeEvent::SessionEnd { .. } => {
                let target = self
                    .router
                    .target(session_id, None, registry, observed_at)?;
                Some(canonical(
                    target,
                    observed_at,
                    self.router.current_turn_epoch(target),
                    CanonicalEventKind::SessionEnded,
                ))
            }
        };
        Ok(mapped)
    }

    /// Test-only compatibility helper for the pre-T07 standalone mapper
    /// tests. Runtime callers must use `map_and_publish`, whose receipt also
    /// proves publication succeeded.
    #[cfg(test)]
    pub(crate) fn apply_event(
        &mut self,
        registry: &mut SessionRegistry,
        event: CanonicalEvent,
        now: Instant,
    ) -> Option<Transition> {
        let transition = registry.apply(event.clone(), now);
        match &transition {
            Some(transition) => {
                let receipt = ApplyReceipt {
                    tool_started: tool_started_receipt(&event, transition),
                    publication: publication_outcome(transition),
                    transition: transition.clone(),
                };
                self.router.commit(&event, &receipt)
            }
            None => self.router.discard_pending(&event),
        }
        if transition.is_none() {
            self.router.prune_stale(registry);
        }
        transition
    }

    /// Authoritative adapter handoff: the event is dispatched once, its
    /// resulting projection is enqueued once, and private Claude state is
    /// committed only from the typed successful receipt.
    ///
    /// Additionally performs `tasks/2026-09-16-session-metadata/design.md`
    /// P2's transcript step (`refresh_transcripts`, below) once the primary
    /// event is confirmed applied: at most one companion
    /// `SessionMetadataUpdated` for the envelope's own target, plus — when
    /// the envelope targets a subagent — one more for its parent's usage
    /// rollup (design rule 5). Each companion is skipped entirely
    /// (`ClaudeTranscriptState::is_tracked`) for a session this design never
    /// touches at all — a session with a transcript involved always gets
    /// one, whether or not this particular refresh actually changed
    /// anything; the shared reducer's own equality check (not this module)
    /// is what keeps an unchanged one from renewing that session's liveness
    /// lease (design rule 2).
    pub(crate) fn map_and_publish<S, F>(
        &mut self,
        registry: &mut SessionRegistry,
        shell: &mut PublicationShell<S>,
        envelope: &ClaudeIpcEnvelope,
        now: Instant,
        enqueue: &mut F,
    ) -> Result<Option<ApplyReceipt>, HandoffError>
    where
        S: PublicationSink,
        F: FnMut(SessionEvent) -> Result<(), SinkClosed>,
    {
        let Some(event) = self
            .map_envelope(registry, envelope)
            .map_err(HandoffError::Mapping)?
        else {
            return Ok(None);
        };
        let identities = &self.router.identities;
        let mut identified_enqueue = |output: PublicationOutput| -> Result<(), HandoffError> {
            let event =
                materialize_publication(identities, &output).map_err(HandoffError::Identity)?;
            enqueue(event).map_err(HandoffError::Sink)
        };
        match shell.apply_and_publish_with(registry, event.clone(), now, &mut identified_enqueue) {
            Ok(Some(receipt)) => {
                self.router.commit(&event, &receipt);
                self.refresh_transcripts(registry, shell, envelope, event.target, now, enqueue)?;
                Ok(Some(receipt))
            }
            Ok(None) => {
                self.router.discard_pending(&event);
                Ok(None)
            }
            Err(error) => {
                self.router.discard_pending(&event);
                Err(error)
            }
        }
    }

    /// `tasks/2026-09-16-session-metadata/design.md` P2. Registers a new
    /// transcript reader on `SessionStart`/`SubagentStart` (the only two
    /// events a `transcript_path` ever crosses on, `claude.md` R14), then
    /// refreshes and emits `target`'s own current title/model/usage as an
    /// `ExternalObservation` — liveness-neutral by construction (design rule
    /// 2, enforced upstream in `session_state::machine`, not here).
    ///
    /// Skips entirely for `SubagentStop`/`SessionEnd`: `target` is about to
    /// be tombstoned this same cycle, and design rule 4 forbids emitting
    /// subagent metadata at stop (the failure this design exists to fix was
    /// exactly a model fact landing on an already-tombstoned child).
    ///
    /// When the envelope targets a subagent (`ClaudeEvent::agent_id` is
    /// `Some`), also records that child's current usage under its parent and
    /// emits the parent's own updated rollup (design rule 5) — the parent's
    /// *own* events never observe a child's transcript, so without this step
    /// its displayed usage would only catch up whenever the parent itself
    /// next did something, not when its child actually spent the tokens.
    fn refresh_transcripts<S, F>(
        &mut self,
        registry: &mut SessionRegistry,
        shell: &mut PublicationShell<S>,
        envelope: &ClaudeIpcEnvelope,
        target: SessionKey,
        now: Instant,
        enqueue: &mut F,
    ) -> Result<(), HandoffError>
    where
        S: PublicationSink,
        F: FnMut(SessionEvent) -> Result<(), SinkClosed>,
    {
        let session_id = envelope.record.session_id.as_str();
        match &envelope.record.event {
            ClaudeEvent::SessionStart {
                transcript_path: Some(path),
                ..
            } => {
                self.transcripts.register(target, PathBuf::from(path));
            }
            ClaudeEvent::SubagentStart {
                agent_id,
                transcript_path: Some(parent_transcript_path),
                ..
            } => {
                let sidecar_path =
                    derive_child_sidecar_path(parent_transcript_path, session_id, agent_id);
                if let Some(title) = read_sidecar_title(&sidecar_path) {
                    self.transcripts.set_subagent_title(target, title);
                }
                let child_transcript_path =
                    derive_child_transcript_path(parent_transcript_path, session_id, agent_id);
                self.transcripts.register(target, child_transcript_path);
            }
            // Never emit at stop (design rule 4); also the moment to stop
            // tailing a session whose route is gone. `forget_*` on a key
            // with no transcript state is a harmless no-op, so this needs
            // no `Publication::Gone` check the way `router.commit` does —
            // there is nothing here a redundant terminal could corrupt.
            ClaudeEvent::SubagentStop { .. } => {
                self.transcripts.forget_child_reader(target);
                return Ok(());
            }
            ClaudeEvent::SessionEnd { .. } => {
                self.transcripts.forget_session(target);
                return Ok(());
            }
            _ => {}
        }

        let observed_at = Timestamp::from_epoch_millis(envelope.record.received_at.0 as i64);
        self.transcripts.refresh(target);
        if self.transcripts.is_tracked(target) {
            self.emit_metadata(registry, shell, target, observed_at, now, enqueue)?;
        }

        if envelope.record.event.agent_id().is_some() {
            if let Some(parent) = self.router.key_for_native(session_id, None) {
                self.transcripts.note_child_usage(parent, target);
                if self.transcripts.is_tracked(parent) {
                    self.emit_metadata(registry, shell, parent, observed_at, now, enqueue)?;
                }
            }
        }
        Ok(())
    }

    /// Builds and hands off one `SessionMetadataUpdated` for `target` from
    /// its current transcript-derived state, whatever that currently is —
    /// `Keep` on every field when `target` has no reader (or no fact yet),
    /// which the shared reducer already treats as a semantic no-op. Transcript
    /// metadata carries no activity timestamp: a transcript re-read receipt
    /// is transport evidence, not proof that the session was active.
    fn emit_metadata<S, F>(
        &mut self,
        registry: &mut SessionRegistry,
        shell: &mut PublicationShell<S>,
        target: SessionKey,
        observed_at: Timestamp,
        now: Instant,
        enqueue: &mut F,
    ) -> Result<(), HandoffError>
    where
        S: PublicationSink,
        F: FnMut(SessionEvent) -> Result<(), SinkClosed>,
    {
        let kind = CanonicalEventKind::SessionMetadataUpdated {
            source_updated_at: None,
            title: observed_field(self.transcripts.title(target).map(str::to_owned)),
            model: observed_field(self.transcripts.model(target).map(str::to_owned)),
            usage: observed_field(self.transcripts.usage_for(target)),
        };
        let event = CanonicalEvent {
            target,
            observed_at,
            cause: EventCause::ExternalObservation,
            kind,
            turn_epoch: self.router.current_turn_epoch(target),
        };
        let identities = &self.router.identities;
        let mut identified_enqueue = |output: PublicationOutput| -> Result<(), HandoffError> {
            let event =
                materialize_publication(identities, &output).map_err(HandoffError::Identity)?;
            enqueue(event).map_err(HandoffError::Sink)
        };
        match shell.apply_and_publish_with(registry, event.clone(), now, &mut identified_enqueue) {
            Ok(Some(receipt)) => {
                self.router.commit(&event, &receipt);
                Ok(())
            }
            Ok(None) => {
                self.router.discard_pending(&event);
                Ok(())
            }
            Err(error) => {
                self.router.discard_pending(&event);
                Err(error)
            }
        }
    }

    pub(crate) fn heartbeat_tick<S, F>(
        &self,
        registry: &SessionRegistry,
        shell: &mut PublicationShell<S>,
        now: Instant,
        heartbeat_at: Timestamp,
        enqueue: &mut F,
    ) -> Result<Vec<SessionKey>, HandoffError>
    where
        S: PublicationSink,
        F: FnMut(SessionEvent) -> Result<(), SinkClosed>,
    {
        let identities = &self.router.identities;
        let mut identified_enqueue = |output: PublicationOutput| -> Result<(), HandoffError> {
            let event =
                materialize_publication(identities, &output).map_err(HandoffError::Identity)?;
            enqueue(event).map_err(HandoffError::Sink)
        };
        shell.heartbeat_tick_with(registry, now, heartbeat_at, &mut identified_enqueue)
    }

    /// Test-only compatibility helper for the pre-T07 standalone mapper
    /// tests. Runtime callers must use `map_and_publish`.
    #[cfg(test)]
    pub(crate) fn map_and_apply(
        &mut self,
        registry: &mut SessionRegistry,
        envelope: &ClaudeIpcEnvelope,
        now: Instant,
    ) -> Result<Option<Transition>, MapperError> {
        let Some(event) = self.map_envelope(registry, envelope)? else {
            return Ok(None);
        };
        Ok(self.apply_event(registry, event, now))
    }

    #[cfg(test)]
    fn binding_count(&self) -> usize {
        self.router.bindings.len()
    }
}

fn canonical(
    target: SessionKey,
    observed_at: Timestamp,
    turn_epoch: u64,
    kind: CanonicalEventKind,
) -> CanonicalEvent {
    CanonicalEvent {
        target,
        observed_at,
        cause: EventCause::ExternalEvent,
        kind,
        turn_epoch,
    }
}

// Test-only: production dispatch derives `PublicationOutcome` from
// `ApplyReceipt` via `apply_and_publish`; only the pre-T07 `apply_event`
// test helper below still needs to compute it directly.
#[cfg(test)]
fn publication_outcome(transition: &Transition) -> crate::session_state::PublicationOutcome {
    match transition.publication {
        crate::session_state::Publication::Silent => {
            crate::session_state::PublicationOutcome::Silent
        }
        crate::session_state::Publication::Snapshot(_) => {
            crate::session_state::PublicationOutcome::Snapshot
        }
        crate::session_state::Publication::Gone => crate::session_state::PublicationOutcome::Gone,
    }
}

/// Derives a subagent's own transcript path from the *parent's* crossed
/// `transcript_path` — `SubagentStart` never carries the child's own path
/// (design's "Verified facts": confirmed against two concurrently running
/// subagents, bound correctly by content).
fn derive_child_transcript_path(
    parent_transcript_path: &str,
    parent_session_id: &str,
    agent_id: &str,
) -> PathBuf {
    subagents_dir(parent_transcript_path, parent_session_id).join(format!("agent-{agent_id}.jsonl"))
}

/// Sibling of the child's own transcript file (design's "Verified facts":
/// `agent-<agent_id>.meta.json` lives alongside `agent-<agent_id>.jsonl`).
fn derive_child_sidecar_path(
    parent_transcript_path: &str,
    parent_session_id: &str,
    agent_id: &str,
) -> PathBuf {
    subagents_dir(parent_transcript_path, parent_session_id)
        .join(format!("agent-{agent_id}.meta.json"))
}

fn subagents_dir(parent_transcript_path: &str, parent_session_id: &str) -> PathBuf {
    // FALLBACK-OK: `Path::parent()` is `None` only for a path with no
    // directory component (e.g. a bare filename or "/"), which a real
    // Claude transcript path never is — but this is externally supplied
    // hook data, not something this adapter controls (`mod.rs::
    // resolve_project_id`'s own FALLBACK-OK is the same reasoning). A
    // degraded derived path that fails to open (harmlessly, via
    // `TranscriptReader::refresh`'s own I/O-error handling) is preferable to
    // crashing the whole adapter task over one session's oddly-shaped path.
    let parent_dir = Path::new(parent_transcript_path)
        .parent()
        .unwrap_or_else(|| Path::new(""));
    parent_dir.join(parent_session_id).join("subagents")
}

/// Reads a subagent's sidecar metadata once, at `SubagentStart` (design rule
/// 4: title is established at spawn, never re-read at `SubagentStop`).
/// `description` -> `name` -> `agentType` fallback chain (acceptance
/// criterion 2).
fn read_sidecar_title(sidecar_path: &Path) -> Option<String> {
    // FALLBACK-OK: any read or parse failure yields `None`, matching
    // `TranscriptReader::refresh`'s own citation — the sidecar may not exist
    // yet (the same startup race that module tolerates) or may not carry
    // any of the three fields; either way the subagent still gets its
    // existing `agent_type`-sourced wire title from `mod.rs::ensure_route`,
    // just not this richer one.
    let raw = std::fs::read_to_string(sidecar_path).ok()?;
    let value: Value = serde_json::from_str(&raw).ok()?;
    let field = |key: &str| value.get(key).and_then(Value::as_str);
    field("description")
        .or_else(|| field("name"))
        .or_else(|| field("agentType"))
        .map(str::to_owned)
}

fn observed_field<T>(value: Option<T>) -> ObservedField<T> {
    match value {
        Some(value) => ObservedField::Set(value),
        None => ObservedField::Keep,
    }
}

fn file_fact(tool_name: &str, tool_input: &str) -> Option<String> {
    if !matches!(tool_name, "Edit" | "Write") {
        return None;
    }
    // FALLBACK-OK: T05 contract §6 — bounded/truncated tool_input is allowed
    // to be invalid JSON; action/file rendering falls back without retention.
    let value: Value = serde_json::from_str(tool_input).ok()?;
    let path = value.get("file_path")?.as_str()?;
    Some(path.to_owned())
}

#[cfg(test)]
#[path = "mapper_tests.rs"]
mod tests;
