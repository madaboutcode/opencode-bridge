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
//! admission) dispatches canonical events to machines; `session_state::
//! publication` (T04) is the heartbeat scheduler and publication handoff
//! that turns registry/machine output into complete snapshot or removal
//! advice. Neither is wired into either adapter yet (T05/T06, later tasks).

pub mod events;
pub mod machine;
pub mod publication;
pub mod registry;

pub use events::{
    AttentionDetail, CanonicalEvent, CanonicalEventKind, ContentObservation, Descriptor,
    DescriptorObservation, EventCause, ObservedField, ObservedTurn, SessionKey, ToolBehavior,
    ToolId, ToolOutcome, TurnOutcome,
};
pub(crate) use machine::MAX_LIFETIME_MILLIS;
pub use machine::{
    Diagnostic, Publication, SessionMachine, SessionProjection, Transition, HEARTBEAT_INTERVAL,
    MAX_OPEN_TOOLS_PER_SESSION,
};
pub use publication::{
    ApplyReceipt, PublicationOutcome, PublicationOutput, PublicationShell, PublicationSink,
    SinkClosed, ToolStartedReceipt,
};
pub use registry::{AdmissionError, SessionRegistry, MAX_SESSION_MACHINES};

/// T01b's dismissal-regression test drives `crate::shell::app::App`'s real
/// public API against a corrective heartbeat-expiry publication
/// (`tasks/2026-09-10-liveness-lease/contracts/T01b-heartbeat-liveness-
/// wiring.md`). It lives in its own file, a sibling of `publication_tests.
/// rs`/`registry_tests.rs`, because it needs `shell`/`adapter`/`ratatui`
/// imports those files have no other reason to carry.
#[cfg(test)]
#[path = "dismissal_regression_tests.rs"]
mod dismissal_regression_tests;
