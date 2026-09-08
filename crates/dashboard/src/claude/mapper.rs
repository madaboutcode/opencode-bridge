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
//!   - Admits native top-level/child routes into the supplied registry before
//!     returning a canonical event, and never invents a native or canonical ID.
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
//!   - The caller applies mapped events through `apply_event` (or the atomic
//!     `map_and_apply`) so binding lifecycle follows registry acceptance.
//!
//! FAILURE BEHAVIOR:
//!   - Registry admission exhaustion returns the category-only T04 admission
//!     error and emits no canonical event.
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

use std::collections::HashMap;
use std::time::Instant;

use serde_json::Value;

use crate::session_state::events::{
    AttentionDetail, CanonicalEvent, CanonicalEventKind, Descriptor, EventCause, SessionKey,
    ToolBehavior, ToolId, ToolOutcome, TurnOutcome,
};
use crate::session_state::machine::Transition;
use crate::session_state::registry::{AdmissionError, SessionRegistry};
use crate::snapshot::{NeedsKind, Timestamp};
use crate::text::looks_like_question;

use super::action_line;
use super::hook::{ClaudeEvent, ClaudeIpcEnvelope};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MapperError {
    Admission(AdmissionError),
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
        created_at: Timestamp,
    ) -> Result<SessionKey, MapperError> {
        let native = NativeTarget {
            session_id: session_id.to_owned(),
            agent_id: agent_id.map(str::to_owned),
        };
        if let Some(key) = self.routes.get(&native) {
            return Ok(*key);
        }
        let key = registry.admit(Descriptor::default(), created_at)?;
        self.routes.insert(native, key);
        Ok(key)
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

    fn commit(&mut self, event: &CanonicalEvent, transition: &Transition) {
        match &event.kind {
            CanonicalEventKind::ToolStarted { id, .. } => {
                // T03 retains a new tool when semantic state changes, even if
                // its second human wait is refused with OverlappingHumanWait.
                // An identical duplicate is retained with no diagnostic;
                // conflicting and capacity-rejected starts are neither.
                let retained = transition.semantic_change || transition.diagnostic.is_none();
                if retained {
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
        self.routes.retain(|_, key| *key != target);
        self.bindings.retain(|_, binding| binding.target != target);
        self.pending_starts.retain(|(key, _), _| *key != target);
        self.pending_terminals.retain(|(key, _), _| *key != target);
    }

    fn prune_stale(&mut self, registry: &SessionRegistry) {
        self.routes.retain(|_, key| registry.contains(*key));
        self.bindings
            .retain(|_, binding| registry.contains(binding.target));
        self.pending_starts
            .retain(|(key, _), _| registry.contains(*key));
        self.pending_terminals
            .retain(|(key, _), _| registry.contains(*key));
    }
}

/// Claude's standalone ingress mapper. It maps envelopes and admits their
/// private target routes, while the caller owns the T04 registry's serialized
/// apply lane.
#[derive(Debug, Default)]
pub(crate) struct ClaudeIngressMapper {
    router: ClaudeTargetRouter,
}

impl ClaudeIngressMapper {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Maps one corrected envelope to zero or one canonical event. The route
    /// admission happens here, but a tool binding is deliberately only staged;
    /// [`Self::apply_event`] commits it after the registry accepts the event.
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

    /// Applies a mapped event through T04 and then advances/removes private
    /// bindings according to the registry result.
    pub(crate) fn apply_event(
        &mut self,
        registry: &mut SessionRegistry,
        event: CanonicalEvent,
        now: Instant,
    ) -> Option<Transition> {
        let transition = registry.apply(event.clone(), now);
        match &transition {
            Some(transition) => self.router.commit(&event, transition),
            None => self.router.discard_pending(&event),
        }
        if transition.is_none() {
            self.router.prune_stale(registry);
        }
        transition
    }

    /// Maps and applies one envelope atomically from the mapper caller's
    /// perspective. Binding creation still occurs strictly after registry
    /// acceptance inside [`Self::apply_event`].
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
