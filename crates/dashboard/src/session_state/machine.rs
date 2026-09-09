//! The per-session reducer — `tasks/2026-09-08-session-state-machine.
//! design.md` §5/§6.1/§8.5.
//!
//! One [`SessionMachine`] owns one session's whole semantic state (turn,
//! ID-keyed open tools, the one active human wait, actions, files, prompts,
//! text, and the activity/publication markers) and reduces one
//! [`CanonicalEvent`](super::events::CanonicalEvent) at a time into a
//! [`Transition`] carrying a complete [`SessionProjection`] or removal
//! advice. This is the single owner of turn/tool lifecycle and attention
//! precedence for both harnesses — the design's whole reason to centralize
//! (design §1): the two adapters share ID lifecycle, action rotation,
//! attention, and timestamp responsibilities even though their wire facts
//! are not interchangeable.
//!
//! This module knows nothing about SSE, REST, hook JSON, tool names, or
//! either harness by name — that is the hard boundary the design commits to
//! (design §1: "shared code knows nothing about SSE, REST, ... OpenCode,
//! Claude, or tool names. This is a contract, not a convention").
//!
//! # A few judgment calls this implementation makes
//!
//! The design document is not a committed Rust API (§4's pseudocode
//! disclaimer) and leaves some concrete shapes for the implementation to
//! settle. This module makes the following calls, each traceable to the
//! design section that motivates it:
//!
//! - **Attention precedence's "open tool" and "open turn" steps (§5.2,
//!   rules 2-3) share one `Running` branch.** Both produce the same
//!   projected state; the displayed basis prefers the open turn's own basis
//!   when a turn is open (a more meaningful "how long has this session been
//!   running" clock), falling back to the earliest open tool's start time
//!   only when a tool is open with no turn open at all.
//! - **`Idle`'s basis is `last_semantic_change_at`.** `snapshot.rs`'s own doc
//!   comment calls this "last-update for idle" — the most recent moment this
//!   session's projection last meaningfully changed is the natural reading.
//! - **`TurnEnded`/`ClosedNow`'s `attention: Option<NeedsKind>` field fully
//!   replaces `terminal_attention`, including to `None`.** Each terminal is
//!   this turn's complete verdict, not an additive fact; a `TurnEnded` with
//!   no attention (an ordinary successful stop) must not let a stale
//!   `NeedsYou` badge from an earlier turn survive.
//! - **`ToolOutcome::Failed` does NOT clear a matching human wait — only
//!   `Succeeded` does**, per §5.3's literal "a successful terminal also
//!   clears the active human wait." This differs from the pre-existing
//!   Claude adapter's generic any-outcome `tool_use_id` clearing
//!   (`claude/state.rs`'s `clear_pending_tool_use`) — a real behavior
//!   change the design's evidence table does not flag, worth the future
//!   Claude mapper task's attention.
//! - **`apply` takes an explicit `now: Instant`** rather than reading
//!   `Instant::now()` internally, mirroring `opencode/session_state.rs`'s
//!   `record_action(..., now: Timestamp)` pattern — so heartbeat-eligibility
//!   tests can assert an exact `next_heartbeat_due` value.
//! - **`Transition` grew a `diagnostic: Option<Diagnostic>` field** beyond
//!   design §6.1's minimal listed shape, because §5.5/§5.3/§8.5 all require
//!   a "bounded diagnostic" to be observably produced (not a panic, not
//!   silently swallowed) for the 65th-tool-start, conflicting-duplicate, and
//!   overlapping-wait cases, and nothing in §6.1 provides another channel
//!   for it.
//!
//! CONTRACT: session_state::machine (design §8.5)
//!
//! GUARANTEES:
//!   - Owns one session's semantic state and returns a typed [`Transition`]
//!     plus a complete [`SessionProjection`] whenever anything is published.
//!   - Supports parallel ordinary ID-keyed tools and ID-specific terminal
//!     closure: a terminal for one id never closes another, and a whole-turn
//!     terminal never closes any open tool.
//!   - Enforces [`MAX_OPEN_TOOLS_PER_SESSION`] by rejecting the newest excess
//!     start without evicting an existing tool.
//!   - Attention precedence (§5.2) never inspects a tool name; `NeedsKind`
//!     always comes from the event.
//!   - `activity_revision`, `last_semantic_change_at`, and publication
//!     freshness stay distinct: every accepted `ExternalEvent` advances
//!     `activity_revision` exactly once even when semantically refused or a
//!     no-op; an `ExternalObservation` advances it only when application
//!     changes state; only a real semantic/lifecycle change updates
//!     `last_semantic_change_at`. A newer authoritative source timestamp can
//!     publish freshness without advancing either marker.
//!
//! EXPECTS:
//!   - Serialized canonical events (one `apply` call per event, in receipt
//!     order) containing mapper-rendered actions, behaviors, IDs, bounded
//!     content, and descriptors. `apply`'s `event.target` must equal this
//!     machine's own key — asserted, since a mismatch means the caller
//!     (T04's registry) routed to the wrong machine, a bug this module
//!     cannot recover from.
//!
//! FAILURE BEHAVIOR:
//!   - Unknown tool ids never close or create an unrelated tool (a terminal
//!     or progress event for an id that was never open, or is no longer
//!     open, is a semantic no-op).
//!   - An excess tool start produces [`Diagnostic::OpenToolLimitExceeded`]
//!     and no partial snapshot; terminals for retained ids still apply.
//!   - A second, unprovable simultaneous wait preserves the first and
//!     returns [`Diagnostic::OverlappingHumanWait`].
//!   - A mismatched `HumanAttentionResolved` id changes no semantic state and
//!     cannot clear or close another tool or wait.
//!   - A duplicate `ToolStarted` for an open id with identical facts is a
//!     semantic no-op; a conflicting duplicate is rejected without mutation
//!     ([`Diagnostic::ConflictingToolStart`]). A repeated terminal for an
//!     already-closed id is a semantic no-op. Each remains one accepted
//!     external event and therefore advances `activity_revision` once.
//!
//! DOES NOT:
//!   - Know wire formats, source-specific names, transport/order metadata, or
//!     infer missing terminals, cancellations, answers, or correlations.
//!
//! KNOWN LIMITATIONS:
//!   - One active wait only; an open record may remain lease-fresh until
//!     terminal removal.
//!   - The heartbeat *timer loop* (firing on a schedule, sink enqueue,
//!     `MAX_SESSION_MACHINES` admission) is `session_state::registry`/
//!     `publication` territory (T04) — this module only computes and
//!     exposes `next_heartbeat_due` (set when eligibility begins, cancelled
//!     when it ends) via [`SessionMachine::next_heartbeat_due`].

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use crate::snapshot::{AttentionState, NeedsKind, Timestamp};

pub use super::events::SessionKey;
use super::events::{
    AttentionDetail, CanonicalEvent, CanonicalEventKind, ContentObservation, Descriptor,
    DescriptorObservation, EventCause, ObservedField, ObservedTurn, ToolBehavior, ToolId,
    ToolOutcome, TurnOutcome,
};

/// §5.5: a start beyond this bound is rejected without evicting an existing
/// open tool.
pub const MAX_OPEN_TOOLS_PER_SESSION: usize = 64;

/// §6.2's fixed best-effort synthetic-snapshot lease interval.
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);

/// Bound on the recent-actions ring. Not a spec'd number — matches the
/// existing per-adapter rings' role (`claude/state.rs`'s 5,
/// `opencode/session_state.rs`'s 20) at a value between the two, since this
/// ring now serves both harnesses through one shared reducer.
const RECENT_ACTIONS_CAP: usize = 16;

/// A turn's display-basis timestamp (design §4.1): either this machine's own
/// event-observed start, or the first time an external observation reported
/// the turn already open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TurnBasis {
    EventStarted(Timestamp),
    FirstObservedOpen(Timestamp),
}

impl TurnBasis {
    fn timestamp(self) -> Timestamp {
        match self {
            TurnBasis::EventStarted(t) | TurnBasis::FirstObservedOpen(t) => t,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Turn {
    NoTurn,
    OpenTurn { basis: TurnBasis },
}

/// One parallel open tool call (design §5.1). `id` duplicates the owning
/// `HashMap<ToolId, OpenTool>`'s own key — kept as a field anyway to mirror
/// the design's literal `OpenTool { id, behavior, started_at, action }`
/// shape, at the cost of one redundant clone per insert.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenTool {
    id: ToolId,
    behavior: ToolBehavior,
    started_at: Timestamp,
    action: Option<String>,
}

/// The one active human wait (design §5.1). `related_tool: None` means an
/// uncorrelated permission/notification wait — it creates no heartbeat
/// eligibility and acquires no synthetic id.
#[derive(Debug, Clone, PartialEq, Eq)]
struct HumanWait {
    kind: NeedsKind,
    related_tool: Option<ToolId>,
    since: Timestamp,
    text: Option<String>,
    detail: AttentionDetail,
}

/// One session's complete semantic state (design §5.1).
#[derive(Debug)]
struct SessionState {
    descriptor: Descriptor,
    turn: Turn,
    open_tools: HashMap<ToolId, OpenTool>,
    active_human_wait: Option<HumanWait>,
    terminal_attention: Option<(NeedsKind, Timestamp)>,
    current_action: Option<String>,
    recent_actions: VecDeque<String>,
    files_touched: Vec<String>,
    last_user_prompt: Option<String>,
    final_assistant_text: Option<String>,
    activity_revision: u64,
    last_semantic_change_at: Timestamp,
    freshness_at: Timestamp,
    #[allow(dead_code)]
    // Bookkept for future diagnostic exposure (design §12, deferred item 4); not read yet.
    last_emitted_update_at: Timestamp,
    next_heartbeat_due: Option<Instant>,
    created_at: Timestamp,
}

impl SessionState {
    /// A real turn-start event or open tool establishes a synthetic freshness
    /// lease. A REST-only `FirstObservedOpen` turn does not: the observation
    /// proves state at its source timestamp, not continuing execution now.
    fn heartbeat_eligible(&self) -> bool {
        matches!(
            self.turn,
            Turn::OpenTurn {
                basis: TurnBasis::EventStarted(_)
            }
        ) || !self.open_tools.is_empty()
    }
}

/// A bounded, non-panicking notice that an accepted event's semantic effect
/// was refused or partially refused by a safety bound or the one-wait
/// invariant (design §5.3/§5.5/§8.5's "bounded diagnostic, not a panic, not
/// a partial snapshot"). Carries only closed categories — no dynamic text —
/// so it stays bounded by construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Diagnostic {
    /// A tool start beyond [`MAX_OPEN_TOOLS_PER_SESSION`] was rejected;
    /// existing open tools were not evicted (§5.5).
    OpenToolLimitExceeded,
    /// A second, non-identical (or unprovable no-id) human-attention request
    /// arrived while a wait was already active; the existing wait was
    /// preserved (§5.3).
    OverlappingHumanWait,
    /// A duplicate `ToolStarted` for an already-open id carried conflicting
    /// facts and was rejected without mutation (§8.5).
    ConflictingToolStart,
}

/// The complete generic projection a publication shell (T04) later converts
/// into the existing `SessionSnapshot` (design §5.1/§7). Contains every
/// field the core boundary needs except identity (`SessionId`/`parent_id`,
/// owned by the adapter-private publication shell, design §4.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionProjection {
    pub attention: AttentionState,
    pub current_action: Option<String>,
    pub recent_actions: Vec<String>,
    pub files_touched: Vec<String>,
    pub last_user_prompt: Option<String>,
    pub final_assistant_text: Option<String>,
    pub wire_title: Option<String>,
    pub created_at: Timestamp,
    /// Latest source/event evidence allowed to refresh the active window.
    /// A synthetic heartbeat overrides this only on its emitted snapshot.
    pub freshness_at: Timestamp,
    pub activity_revision: u64,
}

/// What `apply` decided to publish (design §6.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Publication {
    /// Nothing crossed the boundary — an `ExternalObservation` changed
    /// neither semantic state nor authoritative source freshness.
    Silent,
    Snapshot(SessionProjection),
    /// `SessionEnded`: the adapter publication shell emits
    /// `SessionEvent::Gone` and this machine is removed.
    Gone,
}

/// One `apply` call's result (design §6.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transition {
    pub target: SessionKey,
    pub activity_revision: u64,
    pub activity_advanced: bool,
    pub semantic_change: bool,
    pub publication: Publication,
    pub diagnostic: Option<Diagnostic>,
}

/// The per-kind reduction's raw result, before `apply` folds in the
/// activity/publication bookkeeping that is common to every event kind.
struct ReduceOutcome {
    semantic_change: bool,
    diagnostic: Option<Diagnostic>,
    gone: bool,
}

impl ReduceOutcome {
    fn changed() -> Self {
        Self {
            semantic_change: true,
            diagnostic: None,
            gone: false,
        }
    }

    fn unchanged() -> Self {
        Self {
            semantic_change: false,
            diagnostic: None,
            gone: false,
        }
    }

    fn refused(diagnostic: Diagnostic) -> Self {
        Self {
            semantic_change: false,
            diagnostic: Some(diagnostic),
            gone: false,
        }
    }

    fn gone() -> Self {
        Self {
            semantic_change: true,
            diagnostic: None,
            gone: true,
        }
    }
}

/// The result of applying a `HumanAttentionRequested`-shaped fact against
/// the one active wait slot — shared by `ToolStarted`'s atomic wait creation
/// and the `HumanAttentionRequested` event itself (design §5.3), so the
/// one-wait invariant is enforced identically regardless of which event kind
/// establishes a human-blocking wait.
struct WaitOutcome {
    changed: bool,
    diagnostic: Option<Diagnostic>,
}

/// One session's reducer (design §5). See the module doc for the full
/// contract.
#[derive(Debug)]
pub struct SessionMachine {
    key: SessionKey,
    state: SessionState,
}

impl SessionMachine {
    /// Admits a new machine for `key`, established with its initial
    /// descriptor and creation time (the registry, T04, is expected to call
    /// this once per newly admitted session — see design §4.2 step 5).
    pub fn new(key: SessionKey, descriptor: Descriptor, created_at: Timestamp) -> Self {
        Self {
            key,
            state: SessionState {
                descriptor,
                turn: Turn::NoTurn,
                open_tools: HashMap::new(),
                active_human_wait: None,
                terminal_attention: None,
                current_action: None,
                recent_actions: VecDeque::new(),
                files_touched: Vec::new(),
                last_user_prompt: None,
                final_assistant_text: None,
                activity_revision: 0,
                last_semantic_change_at: created_at,
                freshness_at: created_at,
                last_emitted_update_at: created_at,
                next_heartbeat_due: None,
                created_at,
            },
        }
    }

    pub fn key(&self) -> SessionKey {
        self.key
    }

    /// The current heartbeat-eligibility deadline, if any (design §6.2). Set
    /// when an open turn/tool begins, cancelled when neither remains. `None`
    /// means this machine currently has no heartbeat lease — the caller
    /// (T04's scheduler) must not schedule one.
    pub fn next_heartbeat_due(&self) -> Option<Instant> {
        self.state.next_heartbeat_due
    }

    /// Reduces one canonical event into a [`Transition`] (design §5/§6.1).
    /// `now` is this call's own monotonic observation of wall-clock time,
    /// used only to compute a fresh `next_heartbeat_due` when eligibility
    /// begins — passed in, not read via `Instant::now()`, so callers (and
    /// tests) control it (mirrors `opencode/session_state.rs::record_action`
    /// taking an explicit `Timestamp`).
    ///
    /// # Panics
    ///
    /// Panics if `event.target != self.key()` — the registry (T04) routes
    /// events by key, so a mismatch means shared code was called on the
    /// wrong machine, a caller bug this reducer cannot silently recover
    /// from (code-quality: "assert preconditions, crash on surprise").
    pub fn apply(&mut self, event: CanonicalEvent, now: Instant) -> Transition {
        assert_eq!(
            event.target, self.key,
            "SessionMachine::apply called with an event targeting a different session key"
        );

        let incoming_freshness = event.freshness_at();
        let freshness_advanced = incoming_freshness > self.state.freshness_at;
        if freshness_advanced {
            self.state.freshness_at = incoming_freshness;
        }
        let was_eligible = self.state.heartbeat_eligible();
        let outcome = self.reduce(event.kind, event.observed_at);
        let is_eligible = self.state.heartbeat_eligible();

        if outcome.gone {
            self.state.next_heartbeat_due = None;
        } else if !was_eligible && is_eligible {
            self.state.next_heartbeat_due = Some(now + HEARTBEAT_INTERVAL);
        } else if was_eligible && !is_eligible {
            self.state.next_heartbeat_due = None;
        }

        let activity_advanced = match event.cause {
            EventCause::ExternalEvent => true,
            EventCause::ExternalObservation => outcome.semantic_change,
        };
        if activity_advanced {
            self.state.activity_revision += 1;
        }
        if outcome.semantic_change {
            self.state.last_semantic_change_at = event.observed_at;
        }

        let publication = if outcome.gone {
            Publication::Gone
        } else {
            match event.cause {
                EventCause::ExternalEvent => Publication::Snapshot(self.project()),
                EventCause::ExternalObservation => {
                    if outcome.semantic_change || freshness_advanced {
                        Publication::Snapshot(self.project())
                    } else {
                        Publication::Silent
                    }
                }
            }
        };

        Transition {
            target: self.key,
            activity_revision: self.state.activity_revision,
            activity_advanced,
            semantic_change: outcome.semantic_change,
            publication,
            diagnostic: outcome.diagnostic,
        }
    }

    /// `at` is the triggering event's own `observed_at` (design §4's
    /// envelope) — the timestamp every per-kind handler stamps into state
    /// (turn basis, tool `started_at`, wait `since`, terminal-attention
    /// time), never this call's wall-clock time.
    fn reduce(&mut self, kind: CanonicalEventKind, at: Timestamp) -> ReduceOutcome {
        match kind {
            CanonicalEventKind::SessionStarted { descriptor } => {
                self.on_session_started(descriptor)
            }
            CanonicalEventKind::SessionObserved {
                source_updated_at: _,
                descriptor,
                turn,
                content,
            } => self.on_session_observed(descriptor, turn, content),
            CanonicalEventKind::TurnStarted => self.on_turn_started(at),
            CanonicalEventKind::ToolStarted {
                id,
                behavior,
                action,
                file,
            } => self.on_tool_started(id, behavior, action, file, at),
            CanonicalEventKind::ToolProgressed { id } => self.on_tool_progressed(id),
            CanonicalEventKind::ToolFinished { id, outcome } => self.on_tool_finished(id, outcome),
            CanonicalEventKind::HumanAttentionRequested {
                kind,
                related_tool,
                text,
                detail,
            } => self.on_human_attention_requested(kind, related_tool, text, detail, at),
            CanonicalEventKind::HumanAttentionResolved { related_tool } => {
                self.on_human_attention_resolved(related_tool)
            }
            CanonicalEventKind::TurnEnded {
                outcome,
                attention,
                text,
            } => self.on_turn_ended(outcome, attention, text, at),
            CanonicalEventKind::SessionEnded => ReduceOutcome::gone(),
        }
    }

    fn on_session_started(&mut self, descriptor: Descriptor) -> ReduceOutcome {
        if self.state.descriptor == descriptor {
            return ReduceOutcome::unchanged();
        }
        self.state.descriptor = descriptor;
        ReduceOutcome::changed()
    }

    fn on_session_observed(
        &mut self,
        descriptor: DescriptorObservation,
        turn: ObservedTurn,
        content: ContentObservation,
    ) -> ReduceOutcome {
        let mut changed = false;
        changed |=
            apply_observed_field(&mut self.state.descriptor.wire_title, descriptor.wire_title);
        changed |= apply_observed_field(&mut self.state.last_user_prompt, content.last_user_prompt);
        changed |= apply_observed_field(
            &mut self.state.final_assistant_text,
            content.final_assistant_text,
        );
        changed |= self.apply_observed_turn(turn);

        if changed {
            ReduceOutcome::changed()
        } else {
            ReduceOutcome::unchanged()
        }
    }

    /// Design §4.1/§5.3: `OpenNow` preserves an existing exact basis (never
    /// restarts it, whichever basis kind it is) or creates a first-observed-
    /// open basis when no turn is open; `ClosedNow` closes only the turn and
    /// records its terminal attention, replacing any prior terminal verdict
    /// wholesale (see the module doc's judgment-call note on why `None`
    /// replaces, not merely "doesn't set"). Repeating an identical
    /// observation — open-while-already-open, or closed-with-the-same-
    /// attention-while-already-closed — is a semantic no-op.
    fn apply_observed_turn(&mut self, turn: ObservedTurn) -> bool {
        match turn {
            ObservedTurn::NoTurnFact => false,
            ObservedTurn::OpenNow { observed_open_at } => match self.state.turn {
                Turn::OpenTurn { .. } => false,
                Turn::NoTurn => {
                    self.state.turn = Turn::OpenTurn {
                        basis: TurnBasis::FirstObservedOpen(observed_open_at),
                    };
                    true
                }
            },
            ObservedTurn::ClosedNow {
                status_since,
                outcome: _,
                attention,
            } => {
                let new_terminal = attention.map(|kind| (kind, status_since));
                if matches!(self.state.turn, Turn::NoTurn)
                    && self.state.terminal_attention == new_terminal
                {
                    false
                } else {
                    self.state.turn = Turn::NoTurn;
                    self.state.terminal_attention = new_terminal;
                    true
                }
            }
        }
    }

    /// Design §5.3: opens the turn, clears current-turn files, and retires
    /// an uncorrelated wait from the prior lifecycle. Never touches open
    /// tools or a correlated wait. Always a semantic change — a fresh turn
    /// start is real activity even if a turn happened to already be open.
    fn on_turn_started(&mut self, at: Timestamp) -> ReduceOutcome {
        self.state.turn = Turn::OpenTurn {
            basis: TurnBasis::EventStarted(at),
        };
        self.state.files_touched.clear();
        self.retire_uncorrelated_wait();
        ReduceOutcome::changed()
    }

    /// Design §5.3: inserts the actual id, rotates the prior rendered action
    /// into the ring, records a mapper-provided file fact, and atomically
    /// creates the one active wait when the tool's behavior requires human
    /// input — via the same [`Self::apply_wait`] the `HumanAttentionRequested`
    /// event uses, so the one-wait invariant is enforced uniformly. A
    /// duplicate start for an already-open id is idempotent when its facts
    /// match, rejected when they conflict; an id beyond
    /// [`MAX_OPEN_TOOLS_PER_SESSION`] is rejected without evicting anything.
    fn on_tool_started(
        &mut self,
        id: ToolId,
        behavior: ToolBehavior,
        action: Option<String>,
        file: Option<String>,
        at: Timestamp,
    ) -> ReduceOutcome {
        if let Some(existing) = self.state.open_tools.get(&id) {
            return if existing.behavior == behavior && existing.action == action {
                ReduceOutcome::unchanged()
            } else {
                ReduceOutcome::refused(Diagnostic::ConflictingToolStart)
            };
        }

        if self.state.open_tools.len() >= MAX_OPEN_TOOLS_PER_SESSION {
            return ReduceOutcome::refused(Diagnostic::OpenToolLimitExceeded);
        }

        if let Some(previous) = self.state.current_action.take() {
            push_recent_action(&mut self.state.recent_actions, previous);
        }
        self.state.current_action = action.clone();

        if let Some(path) = &file {
            if !self.state.files_touched.iter().any(|f| f == path) {
                self.state.files_touched.push(path.clone());
            }
        }

        self.state.open_tools.insert(
            id.clone(),
            OpenTool {
                id: id.clone(),
                behavior,
                started_at: at,
                action,
            },
        );

        let diagnostic = if let ToolBehavior::RequiresHumanInput(kind) = behavior {
            self.apply_wait(kind, Some(id), None, AttentionDetail::Primary, at)
                .diagnostic
        } else {
            None
        };

        ReduceOutcome {
            semantic_change: true,
            diagnostic,
            gone: false,
        }
    }

    /// Design §5.3: refreshes real-activity time (via `apply`'s own
    /// `activity_revision` bookkeeping — an accepted `ExternalEvent` always
    /// advances it) but never invents or mutates a missing tool. There is no
    /// per-tool "last progress" field to update (design §5.1's `OpenTool`
    /// shape has none), so a known id also yields no semantic change.
    fn on_tool_progressed(&self, _id: ToolId) -> ReduceOutcome {
        ReduceOutcome::unchanged()
    }

    /// Design §5.3: removes only the matching id. A *successful* terminal
    /// also clears the active wait, but only when that wait's
    /// `related_tool` is this same id — never an uncorrelated wait, and
    /// (per the module doc's judgment-call note) never on a failed outcome
    /// either. Never touches `current_action`. A terminal for an id that is
    /// not open is a semantic no-op.
    fn on_tool_finished(&mut self, id: ToolId, outcome: ToolOutcome) -> ReduceOutcome {
        if self.state.open_tools.remove(&id).is_none() {
            return ReduceOutcome::unchanged();
        }

        if outcome == ToolOutcome::Succeeded
            && matches!(&self.state.active_human_wait, Some(w) if w.related_tool.as_ref() == Some(&id))
        {
            self.state.active_human_wait = None;
        }

        ReduceOutcome::changed()
    }

    fn on_human_attention_requested(
        &mut self,
        kind: NeedsKind,
        related_tool: Option<ToolId>,
        text: Option<String>,
        detail: AttentionDetail,
        at: Timestamp,
    ) -> ReduceOutcome {
        let outcome = self.apply_wait(kind, related_tool, text, detail, at);
        ReduceOutcome {
            semantic_change: outcome.changed,
            diagnostic: outcome.diagnostic,
            gone: false,
        }
    }

    /// Design §5.3: clears the active wait only when it carries the exact
    /// same tool id as this event. Never closes the related tool. No no-ID
    /// form and no ordering-based fallback exist — a mismatched or missing
    /// wait is a semantic no-op.
    fn on_human_attention_resolved(&mut self, related_tool: ToolId) -> ReduceOutcome {
        let matches_active = matches!(
            &self.state.active_human_wait,
            Some(w) if w.related_tool.as_ref() == Some(&related_tool)
        );
        if matches_active {
            self.state.active_human_wait = None;
            ReduceOutcome::changed()
        } else {
            ReduceOutcome::unchanged()
        }
    }

    /// Design §5.3: closes only the open turn, retires an uncorrelated
    /// wait, and records the mapper-supplied terminal attention/text —
    /// wholesale replacing the prior terminal verdict (see the module doc's
    /// judgment-call note). Never closes tools or a correlated wait. Never
    /// touches `current_action`. A repeated identical `TurnEnded` (turn
    /// already closed, same attention/text) is a semantic no-op.
    fn on_turn_ended(
        &mut self,
        _outcome: Option<TurnOutcome>,
        attention: Option<NeedsKind>,
        text: Option<String>,
        at: Timestamp,
    ) -> ReduceOutcome {
        let was_open = matches!(self.state.turn, Turn::OpenTurn { .. });
        self.state.turn = Turn::NoTurn;
        let wait_retired = self.retire_uncorrelated_wait();

        let new_terminal = attention.map(|kind| (kind, at));
        let terminal_changed = self.state.terminal_attention != new_terminal;
        self.state.terminal_attention = new_terminal;

        let text_changed = match text {
            Some(text) => {
                let changed = self.state.final_assistant_text.as_deref() != Some(text.as_str());
                self.state.final_assistant_text = Some(text);
                changed
            }
            None => false,
        };

        if was_open || wait_retired || terminal_changed || text_changed {
            ReduceOutcome::changed()
        } else {
            ReduceOutcome::unchanged()
        }
    }

    /// Clears the active wait if, and only if, it is currently uncorrelated
    /// (`related_tool: None`) — design §5.3's `TurnStarted`/`TurnEnded`
    /// retirement rule. A correlated wait is never touched here.
    fn retire_uncorrelated_wait(&mut self) -> bool {
        let should_retire =
            matches!(&self.state.active_human_wait, Some(w) if w.related_tool.is_none());
        if should_retire {
            self.state.active_human_wait = None;
        }
        should_retire
    }

    /// Applies one `HumanAttentionRequested`-shaped fact against the single
    /// wait slot, enforcing design §5.3's one-wait invariant and its one
    /// exception:
    ///
    /// - No active wait: sets it.
    /// - Same tool id as the active wait: coalesces. The first `Primary`
    ///   kind is authoritative — a later `Fallback` never downgrades it, but
    ///   a later `Primary` upgrades a `Fallback`'s kind. Text follows the
    ///   same directionality: `Fallback` text never replaces `Primary` text,
    ///   every other combination may replace it. Exact duplicate evidence
    ///   changes nothing.
    /// - The active wait is uncorrelated and this request is correlated: the
    ///   new correlated wait supersedes the vague one (the one exception to
    ///   the one-wait invariant).
    /// - Both uncorrelated and every field matches exactly: proven identical,
    ///   a semantic no-op.
    /// - Otherwise (a different id, or an unprovable no-id request against a
    ///   different existing wait): a second simultaneous wait, unsupported
    ///   in v1 — the first wait is preserved and a bounded diagnostic
    ///   returned.
    fn apply_wait(
        &mut self,
        kind: NeedsKind,
        related_tool: Option<ToolId>,
        text: Option<String>,
        detail: AttentionDetail,
        at: Timestamp,
    ) -> WaitOutcome {
        let Some(mut existing) = self.state.active_human_wait.take() else {
            self.state.active_human_wait = Some(HumanWait {
                kind,
                related_tool,
                since: at,
                text,
                detail,
            });
            return WaitOutcome {
                changed: true,
                diagnostic: None,
            };
        };

        if existing.related_tool.is_some() && existing.related_tool == related_tool {
            let before = existing.clone();
            if existing.detail == AttentionDetail::Fallback && detail == AttentionDetail::Primary {
                existing.kind = kind;
                existing.detail = AttentionDetail::Primary;
            }
            let fallback_over_primary =
                before.detail == AttentionDetail::Primary && detail == AttentionDetail::Fallback;
            if !fallback_over_primary {
                if let Some(new_text) = text {
                    existing.text = Some(new_text);
                }
            }
            let changed = existing != before;
            self.state.active_human_wait = Some(existing);
            return WaitOutcome {
                changed,
                diagnostic: None,
            };
        }

        if existing.related_tool.is_none() && related_tool.is_some() {
            self.state.active_human_wait = Some(HumanWait {
                kind,
                related_tool,
                since: at,
                text,
                detail,
            });
            return WaitOutcome {
                changed: true,
                diagnostic: None,
            };
        }

        if existing.related_tool.is_none()
            && related_tool.is_none()
            && existing.kind == kind
            && existing.text == text
            && existing.detail == detail
        {
            self.state.active_human_wait = Some(existing);
            return WaitOutcome {
                changed: false,
                diagnostic: None,
            };
        }

        self.state.active_human_wait = Some(existing);
        WaitOutcome {
            changed: false,
            diagnostic: Some(Diagnostic::OverlappingHumanWait),
        }
    }

    fn earliest_open_tool_start(&self) -> Option<Timestamp> {
        self.state.open_tools.values().map(|t| t.started_at).min()
    }

    /// Design §5.2's attention precedence, collapsing rules 2-3 into one
    /// branch (see the module doc's judgment-call note).
    fn attention(&self) -> AttentionState {
        if let Some(wait) = &self.state.active_human_wait {
            return AttentionState::NeedsYou {
                kind: wait.kind,
                turn_ended: wait.since,
            };
        }
        let turn_open = matches!(self.state.turn, Turn::OpenTurn { .. });
        if turn_open || !self.state.open_tools.is_empty() {
            let basis = match self.state.turn {
                Turn::OpenTurn { basis } => basis.timestamp(),
                Turn::NoTurn => self
                    .earliest_open_tool_start()
                    .expect("open_tools is non-empty on this branch"),
            };
            return AttentionState::Running {
                turn_started: basis,
            };
        }
        if let Some((kind, turn_ended)) = self.state.terminal_attention {
            return AttentionState::NeedsYou { kind, turn_ended };
        }
        AttentionState::Idle {
            last_update: self.state.last_semantic_change_at,
        }
    }

    fn project(&self) -> SessionProjection {
        SessionProjection {
            attention: self.attention(),
            current_action: self.state.current_action.clone(),
            recent_actions: self.state.recent_actions.iter().cloned().collect(),
            files_touched: self.state.files_touched.clone(),
            last_user_prompt: self.state.last_user_prompt.clone(),
            final_assistant_text: self.state.final_assistant_text.clone(),
            wire_title: self.state.descriptor.wire_title.clone(),
            created_at: self.state.created_at,
            freshness_at: self.state.freshness_at,
            activity_revision: self.state.activity_revision,
        }
    }
}

/// Applies one keep/set/clear operation to an optional field, returning
/// whether it actually changed the stored value (design §4.1).
fn apply_observed_field<T: PartialEq>(slot: &mut Option<T>, op: ObservedField<T>) -> bool {
    match op {
        ObservedField::Keep => false,
        ObservedField::Set(value) => {
            if slot.as_ref() == Some(&value) {
                false
            } else {
                *slot = Some(value);
                true
            }
        }
        ObservedField::Clear => {
            if slot.is_none() {
                false
            } else {
                *slot = None;
                true
            }
        }
    }
}

/// Pushes `action` onto the bounded recent-actions ring, dropping the oldest
/// entry once at capacity (mirrors `claude/state.rs`'s
/// `push_recent_action`/`opencode/session_state.rs`'s identical pattern).
fn push_recent_action(ring: &mut VecDeque<String>, action: String) {
    if ring.len() == RECENT_ACTIONS_CAP {
        ring.pop_front();
    }
    ring.push_back(action);
}

#[cfg(test)]
#[path = "machine_tests.rs"]
mod tests;
