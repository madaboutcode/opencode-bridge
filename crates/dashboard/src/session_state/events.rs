//! The closed canonical event union — `tasks/2026-09-08-session-state-
//! machine.design.md` §4/§4.1/§8.3.
//!
//! This is the only vocabulary an adapter mapper (Claude's `claude/mapper.rs`
//! and OpenCode's `opencode/mapper.rs`, both future tasks) may hand to the
//! shared reducer in `machine.rs`. It is closed on purpose: adding a
//! harness-specific variant, a raw wire type, or an unbounded string here
//! would leak source-specific knowledge into shared code, which the project
//! constraints forbid ("Core never sees raw harness wire format").
//!
//! Every event carries an opaque [`SessionKey`] rather than the core
//! `SessionId` — this module has no notion of which harness, which native
//! id, or which parent a session has. Allocation and the key-to-identity
//! binding live entirely outside this module (design §4.2); this module only
//! defines the token's shape and the `pub(crate)` constructor a future
//! `session_state::registry` (T04) uses to mint one.
//!
//! CONTRACT: session_state::events (design §8.3)
//!
//! GUARANTEES:
//!   - Contains only provider-neutral IDs, bounded/rendered content, explicit
//!     `NeedsKind`, actual tool IDs, and optional facts.
//!   - Is a closed union (`CanonicalEventKind`) with an evidence entry for
//!     every variant in design §4.3.
//!   - Applies existing field bounds and retains no raw arbitrary JSON —
//!     every field here is already an owned, bounded/rendered value; nothing
//!     in this module parses wire text.
//!   - Missing IDs, terminals, and resolutions remain absent (`Option`, never
//!     a synthesized value).
//!   - Every event that can derive from a state observation carries explicit
//!     source-activity evidence: the source's own activity timestamp, or an
//!     explicit absence of one. `CanonicalEvent::freshness_at()` returns that
//!     evidence and never falls back to the envelope's receipt time
//!     (`observed_at`) for an observation-derived kind — receipt is transport
//!     fact, not harness activity (`overview.md` R3, `client.md` R1.4).
//!   - `CanonicalEvent`'s envelope carries only an opaque `SessionKey` and the
//!     source-neutral `EventCause` (`ExternalEvent`/`ExternalObservation`).
//!   - Carries an adapter-stamped `turn_epoch` (Invariant 2, T05): a
//!     per-session, adapter-local counter incremented only when the adapter
//!     itself produces a `TurnStarted`, never read off the wire. Shared code
//!     (`session_state::machine`) compares it to reject an event from an
//!     older turn than the one currently recorded.
//!   - Represents observations with explicit keep/set/clear field operations
//!     (`ObservedField`) and a closed observed-turn union (`ObservedTurn`);
//!     absent knowledge cannot masquerade as absence — only `Clear` means
//!     "proven absent," `Keep` means "no fact established."
//!
//! EXPECTS:
//!   - A mapper has already interpreted/validated wire data, rendered any
//!     display text, and assigned the correct `SessionKey` before
//!     constructing a value here.
//!
//! FAILURE BEHAVIOR:
//!   - This module performs no validation of its own beyond what the type
//!     system enforces; a mapper that constructs a nonsensical value (e.g. an
//!     empty `ToolId`) is a mapper bug, not something this module rejects.
//!     Canonical validation/dispatch failure is `machine.rs`/T04 registry
//!     territory, not this module's.
//!
//! DOES NOT:
//!   - Parse wire data, inspect source-specific names, own transport/order
//!     state, or publish to core.
//!
//! KNOWN LIMITATIONS:
//!   - Per-tool failure is representable only where an adapter has an exact
//!     supported signal (`ToolOutcome::Failed`); no-ID and otherwise missing
//!     attention-resolution facts remain absent by construction.

use crate::snapshot::{NeedsKind, Timestamp, Usage};

/// An independently allocated opaque routing/equality/hash token for one
/// session (design §4.2). Carries no `Deref` and no `Serialize` on purpose —
/// shared code may hash, compare, and route it, but cannot recover the
/// allocation context (harness, native id, parent) that only the
/// adapter-private publication shell knows. Construction is `pub(crate)`
/// because allocation belongs to `session_state::registry` (T04), not to
/// this module or to callers outside the crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionKey(u64);

impl SessionKey {
    // `session_state::registry` (T04, not yet built) is the intended
    // production caller; this task's own unit tests are the only current
    // caller, hence the lint suppression rather than genuine dead code.
    #[allow(dead_code)]
    pub(crate) fn new(id: u64) -> Self {
        SessionKey(id)
    }
}

/// An opaque tool identifier, scoped to the session that owns it (design
/// §4). Always the harness's own call/tool-use id, rendered and bounded by
/// the mapper before it reaches here — this module never synthesizes one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ToolId(String);

impl ToolId {
    pub fn new(id: impl Into<String>) -> Self {
        ToolId(id.into())
    }
}

/// Whether a `CanonicalEvent` is a validated, committed lifecycle event or a
/// current bounded state observation (design §4). This is what lets the
/// activity/publication markers (§5.4) and the dismissal boundary (§6.3)
/// distinguish "something happened" from "here is what is currently true."
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventCause {
    /// A validated canonical event committed to an already-admitted machine
    /// on its serialized lane. Always counts as real activity, even when
    /// applying it preserves semantic state.
    ExternalEvent,
    /// A current bounded external state observation. Counts as real activity
    /// only when applying it changes semantic or lifecycle state.
    ExternalObservation,
}

/// Provider-neutral facts a session is established with, or fully replaces
/// wholesale (`SessionStarted`) — as opposed to `SessionObserved`'s
/// keep/set/clear merge contract. `wire_title` is the only currently
/// evidenced descriptor fact (design §4.3); a future descriptor fact widens
/// this struct, not the event union.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Descriptor {
    pub wire_title: Option<String>,
}

/// A typed keep/set/clear merge operation for one observed field (design
/// §4.1). `Keep` means the source did not establish a fact (including a
/// failed dependent fetch); `Clear` means a successful current response
/// explicitly established absence; `Set` supplies a bounded value. An
/// adapter must not encode "unknown" as `Clear` — that would claim proven
/// absence for a fact nobody actually observed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObservedField<T> {
    Keep,
    Set(T),
    Clear,
}

/// `SessionObserved`'s descriptor-fact merge operations (design §4.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DescriptorObservation {
    pub wire_title: ObservedField<String>,
}

/// `SessionObserved`'s content-fact merge operations (design §4.1).
/// `files_touched` is deliberately absent here — it is populated only by
/// `ToolStarted`'s own `file` fact and reset only by `TurnStarted`, never by
/// an observation (design §5.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentObservation {
    pub last_user_prompt: ObservedField<String>,
    pub final_assistant_text: ObservedField<String>,
}

/// The closed observed-turn union (design §4.1). `OpenNow` means only "the
/// turn was observed open at this time" — it does not claim to be the actual
/// turn start. `ClosedNow` closes an open turn and records its terminal
/// facts; it never closes a tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObservedTurn {
    /// The source established no turn fact this observation.
    NoTurnFact,
    OpenNow {
        observed_open_at: Timestamp,
    },
    ClosedNow {
        status_since: Timestamp,
        outcome: Option<TurnOutcome>,
        attention: Option<NeedsKind>,
    },
}

/// A turn's terminal outcome (design §4). `Interrupted` is emitted only for
/// an explicit turn-level interruption signal — never inferred.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnOutcome {
    Succeeded,
    Failed,
    Interrupted,
}

/// A tool's terminal outcome (design §4). No generic `Cancelled` or
/// `Unknown` — a mapper emits this only when an exact per-tool source signal
/// supports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolOutcome {
    Succeeded,
    Failed,
}

/// Whether a tool's own behavior blocks the turn on a human answer (design
/// §4). Carries no tool name — the reducer never inspects one (design §5.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolBehavior {
    Ordinary,
    RequiresHumanInput(NeedsKind),
}

/// Source-neutral evidence strength for a `HumanAttentionRequested` fact
/// (design §4): `Primary` is the actual request/tool text, `Fallback` is a
/// generic nudge. Same-ID coalescing (§5.3) uses this to decide which of two
/// signals for the same wait wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttentionDetail {
    Primary,
    Fallback,
}

/// The closed canonical event union (design §4). An adapter emits only the
/// variant for which it has a supported fact — a missing variant is never
/// replaced with a guess (design §4.3's evidence matrix governs additions).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanonicalEventKind {
    SessionStarted {
        descriptor: Descriptor,
    },
    SessionObserved {
        /// The source-authoritative activity time represented by this state
        /// observation. This is distinct from `CanonicalEvent::observed_at`,
        /// which records when the adapter received the response.
        source_updated_at: Timestamp,
        descriptor: DescriptorObservation,
        turn: ObservedTurn,
        content: ContentObservation,
    },
    /// The adapter attempted the required current-turn observation but the
    /// response was unavailable. This is deliberately separate from
    /// `SessionObserved`: it changes only the observation marker and never
    /// invents a turn state. When the session response itself was available,
    /// `source_updated_at` preserves its activity evidence; `None` means no
    /// trustworthy source activity time exists.
    SessionObservationUnavailable {
        source_updated_at: Option<Timestamp>,
    },
    TurnStarted,
    ToolStarted {
        id: ToolId,
        behavior: ToolBehavior,
        action: Option<String>,
        file: Option<String>,
    },
    ToolProgressed {
        id: ToolId,
    },
    ToolFinished {
        id: ToolId,
        outcome: ToolOutcome,
    },
    HumanAttentionRequested {
        kind: NeedsKind,
        related_tool: Option<ToolId>,
        text: Option<String>,
        detail: AttentionDetail,
    },
    HumanAttentionResolved {
        related_tool: ToolId,
    },
    /// A session's title, model, or token usage changed (`tasks/2026-09-16-
    /// session-metadata/design.md`). Harness-neutral on purpose: nothing
    /// outside an adapter knows whether the facts came from a transcript
    /// file, a hook payload, or a REST response. One event carries all
    /// three because a single observation almost always learns several at
    /// once. The reducer arm for this kind writes only these metadata
    /// fields — never `Phase`/attention (design rule 1): hooks/SSE remain
    /// the sole authority for lifecycle and attention.
    SessionMetadataUpdated {
        /// Source-reported activity for the observation that produced these
        /// metadata facts. `None` means the source supplied no activity
        /// evidence; receipt time must not be used as a substitute.
        source_updated_at: Option<Timestamp>,
        title: ObservedField<String>,
        model: ObservedField<String>,
        usage: ObservedField<Usage>,
    },
    TurnEnded {
        outcome: Option<TurnOutcome>,
        attention: Option<NeedsKind>,
        text: Option<String>,
    },
    SessionEnded,
}

/// One canonical event's full envelope (design §4): an opaque routing
/// target, when it was observed, why it counts as activity, and what
/// happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalEvent {
    pub target: SessionKey,
    pub observed_at: Timestamp,
    pub cause: EventCause,
    pub kind: CanonicalEventKind,
    /// Adapter-local turn counter (Invariant 2, T05): the epoch the adapter
    /// considered current when it produced this event, never a wire-carried
    /// value. `session_state::machine` rejects an event whose `turn_epoch` is
    /// older than the session's currently-recorded one.
    pub turn_epoch: u64,
}

impl CanonicalEvent {
    /// The timestamp the dashboard's active window may treat as fresh, or
    /// `None` when this event carries no trustworthy source activity time.
    ///
    /// An observation-derived event preserves the activity time its source
    /// reported — for OpenCode REST that is the session response's own
    /// `SessionInfo.time.updated` (dashboard client R1.4; overview R3) — or
    /// states explicitly that its source evidenced none, in which case
    /// `self.observed_at` (the envelope's receipt instant) must never stand
    /// in for it. Accepted lifecycle events are fresh when the adapter
    /// observed them.
    pub fn freshness_at(&self) -> Option<Timestamp> {
        match &self.kind {
            CanonicalEventKind::SessionObserved {
                source_updated_at, ..
            } => Some(*source_updated_at),
            CanonicalEventKind::SessionObservationUnavailable { source_updated_at } => {
                *source_updated_at
            }
            CanonicalEventKind::SessionMetadataUpdated {
                source_updated_at, ..
            } => *source_updated_at,
            _ => Some(self.observed_at),
        }
    }
}

#[cfg(test)]
#[path = "events_tests.rs"]
mod tests;
