//! Claude ingress mapping into the shared session-state vocabulary.
//!
//! This is the Claude-specific boundary described by
//! `tasks/2026-09-08-session-state-machine.design.md` §7.1 and §8.1. It owns
//! the facts that must not leak into `session_state`: native Claude identity,
//! `agent_id` routing, bounded JSON rendering, special-tool classification,
//! and the private `prompt_id`/tool binding used for no-ID attention signals.
//!
//! CONTRACT: ClaudeIngressMapper (design §8.1; T05 contract version 4)
//!
//! GUARANTEES:
//!   - Emits at most one provider-neutral `CanonicalEvent` for each corrected,
//!     bounded Claude envelope; unsupported notification subtypes emit none.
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
//!
//! DOES NOT:
//!   - Parse transcripts, retain raw JSON, expose Claude fields to shared
//!     state, publish snapshots, or alter the legacy `claude::state` reducer.
//!
//! KNOWN LIMITATIONS:
//!   - Claude parallel delivery ordering, question-tool failure/cancellation,
//!     and resolution of an unprovable permission remain deferred by the
//!     delivery profile.

// T07 owns live adapter enrollment; until then this standalone mapper is
// exercised through its module tests rather than called by production wiring.
#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use serde_json::Value;

use crate::adapter::SessionEvent;
use crate::session_state::events::{
    AttentionDetail, CanonicalEvent, CanonicalEventKind, Descriptor, EventCause, SessionKey,
    ToolBehavior, ToolId, ToolOutcome, TurnOutcome,
};
use crate::session_state::machine::Transition;
use crate::session_state::publication::{
    ApplyReceipt, PublicationOutput, PublicationShell, PublicationSink, SinkClosed,
};
use crate::session_state::registry::{AdmissionError, SessionRegistry};
use crate::snapshot::{NeedsKind, ProjectId, SessionId, SessionSnapshot, Timestamp};
use crate::text::looks_like_question;

use super::action_line;
use super::hook::{ClaudeEvent, ClaudeIpcEnvelope};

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SessionIdentity {
    pub(crate) session_id: SessionId,
    pub(crate) parent_id: Option<SessionId>,
    pub(crate) project_id: ProjectId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IdentityError {
    UnknownKey,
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
    }
}

/// Claude's standalone ingress mapper. It maps envelopes against routes bound
/// by the caller and owns only Claude-native correlation state.
#[derive(Debug, Default)]
pub(crate) struct ClaudeIngressMapper {
    router: ClaudeTargetRouter,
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
    pub(crate) fn map_and_publish<S, F>(
        &mut self,
        registry: &mut SessionRegistry,
        shell: &mut PublicationShell<S>,
        envelope: &ClaudeIpcEnvelope,
        now: Instant,
        published_at: Timestamp,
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
        match shell.apply_and_publish_with(
            registry,
            event.clone(),
            now,
            published_at,
            &mut identified_enqueue,
        ) {
            Ok(Some(receipt)) => {
                self.router.commit(&event, &receipt);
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

    /// Materializes and publishes an adapter-owned Gone as one handoff. The
    /// identity lookup occurs before enqueue; route/identity removal follows
    /// only after the sink and registry both commit the tombstone.
    pub(crate) fn publish_gone<S, F>(
        &mut self,
        registry: &mut SessionRegistry,
        shell: &mut PublicationShell<S>,
        target: SessionKey,
        enqueue: &mut F,
    ) -> Result<(), HandoffError>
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
        shell.publish_gone_with(registry, target, &mut identified_enqueue)?;
        self.router.remove_session(target);
        Ok(())
    }

    pub(crate) fn heartbeat_tick<S, F>(
        &self,
        registry: &SessionRegistry,
        shell: &mut PublicationShell<S>,
        now: Instant,
        published_at: Timestamp,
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
        shell.heartbeat_tick_with(registry, now, published_at, &mut identified_enqueue)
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

fn materialize_publication(
    identities: &HashMap<SessionKey, SessionIdentity>,
    output: &PublicationOutput,
) -> Result<SessionEvent, IdentityError> {
    match output {
        PublicationOutput::Snapshot {
            target,
            projection,
            published_at,
        } => {
            let identity = identities.get(target).ok_or(IdentityError::UnknownKey)?;
            Ok(SessionEvent::Snapshot(Box::new(SessionSnapshot {
                session_id: identity.session_id.clone(),
                project_id: identity.project_id.clone(),
                parent_id: identity.parent_id.clone(),
                attention: projection.attention,
                current_action: projection.current_action.clone(),
                wire_title: projection.wire_title.clone(),
                final_assistant_text: projection.final_assistant_text.clone(),
                last_user_prompt: projection.last_user_prompt.clone(),
                files_touched: projection.files_touched.clone(),
                recent_actions: projection.recent_actions.clone(),
                created_at: projection.created_at,
                last_updated: *published_at,
            })))
        }
        PublicationOutput::Gone { target } => {
            let identity = identities.get(target).ok_or(IdentityError::UnknownKey)?;
            Ok(SessionEvent::Gone(identity.session_id.clone()))
        }
    }
}

/// Functional spelling retained for callers that keep the mapper object
/// separate from their adapter loop.
pub(crate) fn map_envelope(
    mapper: &mut ClaudeIngressMapper,
    registry: &mut SessionRegistry,
    envelope: &ClaudeIpcEnvelope,
) -> Result<Option<CanonicalEvent>, MapperError> {
    mapper.map_envelope(registry, envelope)
}

fn canonical(
    target: SessionKey,
    observed_at: Timestamp,
    kind: CanonicalEventKind,
) -> CanonicalEvent {
    CanonicalEvent {
        target,
        observed_at,
        cause: EventCause::ExternalEvent,
        kind,
    }
}

fn tool_started_receipt(
    event: &CanonicalEvent,
    transition: &Transition,
) -> Option<crate::session_state::ToolStartedReceipt> {
    match &event.kind {
        CanonicalEventKind::ToolStarted { id, .. }
            if transition.semantic_change || transition.diagnostic.is_none() =>
        {
            Some(crate::session_state::ToolStartedReceipt {
                target: event.target,
                id: id.clone(),
            })
        }
        _ => None,
    }
}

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
