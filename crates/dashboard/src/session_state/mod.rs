//! The canonical session-state model — `tasks/2026-09-08-session-state-
//! machine.design.md`. A closed, harness-free event union (`events`) plus a
//! single shared per-session reducer (`machine`) that both the Claude and
//! OpenCode adapter runtimes will drive through their own private mappers
//! (T05/T06, later tasks). This module stands alone: it is not wired into
//! either adapter yet, and it knows nothing about `claude::`/`opencode::`,
//! SSE, REST, or hook JSON (project `CLAUDE.md`: "Core never sees raw
//! harness wire format").
//!
//! `session_state::registry` (per-session dispatch, `MAX_SESSION_MACHINES`
//! admission) and `session_state::publication` (the heartbeat scheduler and
//! publication handoff) are a later task's files — this module does not
//! define or wire either.

pub mod events;
pub mod machine;

pub use events::{
    AttentionDetail, CanonicalEvent, CanonicalEventKind, ContentObservation, Descriptor,
    DescriptorObservation, EventCause, ObservedField, ObservedTurn, SessionKey, ToolBehavior,
    ToolId, ToolOutcome, TurnOutcome,
};
pub use machine::{
    Diagnostic, Publication, SessionMachine, SessionProjection, Transition, HEARTBEAT_INTERVAL,
    MAX_OPEN_TOOLS_PER_SESSION,
};
