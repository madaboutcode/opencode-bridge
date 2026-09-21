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
//!   replaces the turn verdict (`Phase::Idle { verdict }`), including to
//!   `None`.** Each terminal is this turn's complete verdict, not an additive
//!   fact; a `TurnEnded` with no attention (an ordinary successful stop) must
//!   not let a stale `NeedsYou` badge from an earlier turn survive. The
//!   verdict lives inside `Phase::Idle` by construction — same containment
//!   as `open_tools` inside `Phase::Running` — so a new turn can never
//!   inherit the prior turn's verdict: constructing `Phase::Running` cannot
//!   carry one.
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
//! - **`Category` (Unknown/Running/Stale/Idle, now [`crate::snapshot::
//!   Category`]) is never a published field. `AttentionState` carries the
//!   substantive Running/NeedsYou/Idle state; the separate
//!   [`crate::snapshot::ObservationStatus`] marker records an unavailable
//!   current-turn observation without replacing retained details.** T01c
//!   decided its display-side fate: `AttentionState::Running` carries an
//!   opaque [`crate::snapshot::LivenessBasis`] instead, and the honest
//!   Stale/Idle distinction lives only in [`crate::snapshot::LivenessBasis::
//!   category`]'s return value and the tests that exercise it (both here and
//!   in `shell::reclassify`'s render-time demotion) — never a second
//!   `mosaic::State`/published field, per the user's Stale-renders-as-Idle
//!   decision. `category()` (this module, thin delegate to `liveness_basis().
//!   category(now)`) and `attention()` (below) both decide through that one
//!   shared function now — `attention()` no longer has its own separate
//!   "turn or tool structurally open" check. `displayed_last_updated()` is
//!   different: it is a pure, `now`-parameterized query on `SessionState`,
//!   unrelated to `Category`, and T01b (this task's sibling,
//!   scoped in `registry.rs`/`publication.rs`) added
//!   [`SessionMachine::heartbeat_eligible_now`]/[`SessionMachine::
//!   displayed_last_updated`] — thin `pub(crate)` read-only wrappers with no
//!   `AttentionState` involvement — so `registry.rs`/`publication.rs` can
//!   re-derive real elapsed-time eligibility and the rule-5 `last_updated`
//!   fallback for the heartbeat republish path, without widening this
//!   module's write surface or touching `attention()`. Also omits the
//!   spike's `Category::Ended`: a real `SessionMachine` is removed from the
//!   registry entirely on `SessionEnded` (see `DOES NOT`), so there is no
//!   reachable state for a query to observe as "ended" — unlike the Python
//!   spike, which keeps simulating past that point in one long-lived
//!   struct.
//! - **`last_activity_at` is renewed by every `ExternalEvent`, and by an
//!   `ExternalObservation` only when applying it changes semantic state**
//!   (`tasks/2026-09-16-session-metadata/design.md` rule 2, narrowed from
//!   this module's original unconditional-renewal design). An
//!   `ExternalEvent` (every event either harness's hooks/SSE stream ever
//!   emits) still renews on a no-op duplicate exactly as before (CLAUDE-T9)
//!   — the narrowing only ever removes renewal from an `ExternalObservation`
//!   that changed nothing. This exists because `SessionMetadataUpdated`
//!   (opencode's `SessionInfo` re-fetch, Claude's transcript re-read) is an
//!   `ExternalObservation` that can fire on an unchanged re-read of a
//!   session nobody is running anymore; renewing the lease off that would
//!   hand a *dead* session a full `MAX_LIFETIME` extension from stale bytes,
//!   in the exact branch that exists to stop tiles showing `Running` for
//!   hours. An opencode `SessionObserved` that *does* change state is
//!   unaffected — it is still real evidence the pipeline is alive, so it
//!   still renews the turn lease.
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
//!   - Invariant 2 (T05, `tasks/2026-09-19-invariant-rebuild-completion/
//!     contracts/T05-monotonic-epoch.md`): `apply` rejects an incoming event
//!     whose `CanonicalEvent::turn_epoch` is older than this session's
//!     currently-recorded epoch — applying nothing, advancing no marker, and
//!     returning [`Diagnostic::StaleTurnEpoch`] — instead of the unconditional
//!     apply this module used before. A same-epoch event is not rejected (no
//!     false positives); the recorded epoch only ever moves forward, to the
//!     highest `turn_epoch` seen so far.
//!   - `SessionMetadataUpdated` (`tasks/2026-09-16-session-metadata/
//!     design.md` rule 1, "enforce structurally") writes only
//!     `descriptor.wire_title`/`model`/`usage`: its reducer arm
//!     (`apply_session_metadata_update`) is a free function taking `&mut`
//!     only those three fields, never `&mut self` — it has no expression
//!     that could name `Phase`/`active_human_wait`, so it cannot alter
//!     attention or lifecycle even by mistake, not merely refrain from it.
//!     Hooks/SSE remain the sole authority for both.
//!   - `activity_revision`, `last_semantic_change_at`, and publication
//!     freshness stay distinct: every accepted `ExternalEvent` advances
//!     `activity_revision` exactly once even when semantically refused or a
//!     no-op; an `ExternalObservation` advances it only when application
//!     changes state; only a real semantic/lifecycle change updates
//!     `last_semantic_change_at`. A newer authoritative source timestamp can
//!     publish freshness without advancing either marker, while an
//!     observation carrying no source activity evidence leaves freshness
//!     unchanged.
//!   - Liveness lease (`tasks/2026-09-10-liveness-lease-implementation.plan.md`,
//!     narrowed by `tasks/2026-09-16-session-metadata/design.md` rule 2):
//!     `last_activity_at` is renewed by every accepted `ExternalEvent`,
//!     including an idempotent duplicate that returns
//!     `ReduceOutcome::unchanged()` (CLAUDE-T9), and by an
//!     `ExternalObservation` only when applying it changes semantic state —
//!     never by an `ExternalObservation` alone (e.g. a `SessionMetadataUpdated`
//!     re-observation that changes nothing). It has exactly one write site in
//!     the whole codebase for this harness-agnostic core: inside `apply()`,
//!     the same call site `last_semantic_change_at` is conditionally updated.
//!     `heartbeat_tick`-originated calls never reach this site.
//!     [`MAX_LIFETIME_MILLIS`] bounds two independent lease bases: a tool's
//!     own `started_at` (never renewed by anything else, CLAUDE-INV1/T2), and
//!     an open turn's `last_activity_at` (renewed by any accepted event that
//!     advances activity, never a fixed turn-open time — CLAUDE-INV4).
//!     Past the bound, `heartbeat_eligible(now)` and `category(now)` stop
//!     vouching for `Running` without removing or mutating the tracked
//!     `open_tools`/turn entry and without asserting a tool/turn finished
//!     (CLAUDE-INV2, honest-unknown). `displayed_last_updated(now)` falls
//!     back from `last_activity_at` to `last_semantic_change_at` once
//!     nothing blocks, and this can step backward across the expiry
//!     boundary (CLAUDE-T7) — confirmed safe, nothing downstream assumes
//!     `last_updated` is monotonic. `on_turn_started`/`on_turn_ended` may
//!     garbage-collect already-expired `open_tools` entries as hygiene
//!     only — no correctness property depends on this GC ever running
//!     (CLAUDE-SCN1/SCN2: an orphaned entry that never sees another
//!     turn-boundary event still self-corrects via time-based expiry
//!     alone).
//!   - T01c: `attention()` publishes `Running` only when `liveness_basis().
//!     category(now) == Category::Running` — never merely because a turn or
//!     tool is structurally open. At machine time this gate is a consistency
//!     measure, not the expiry protection: `apply()` queries `category` (and
//!     therefore `attention()`) at `event.observed_at` for every event that
//!     renews the lease (rule 2's `activity_advanced`), so `category` always
//!     reads `Running` while `Phase::Running` and the event renews — any
//!     such event, related or not, re-publishes `Running` with a renewed
//!     lease (CLAUDE-T9, by design). An `ExternalObservation` that does
//!     *not* renew the lease (rule 2) is instead queried at the lease's own
//!     last real renewal time (`last_activity_at` itself, gap zero) rather
//!     than the observation's own later `observed_at` — reproducing exactly
//!     what the last real event already judged, never a fresh judgment of
//!     its own. This is what keeps a non-renewing observation from ever
//!     manufacturing a machine-time demotion to the generic `Idle` fallback
//!     off its own lateness — the module's release bar ("no expiry path can
//!     publish `Idle`") would otherwise break the moment rule 2 let an event
//!     reach `attention()` without renewing first. Expiry is detected only
//!     by `shell::reclassify`'s render-time demotion and `publication.rs`'s
//!     heartbeat corrective, both of which re-decide through the identical
//!     `LivenessBasis::category` at a real, later wall-clock `now`, using the
//!     basis this module captured at publish time, and never publish
//!     anything themselves.
//!   - T19 liveness invariant (`tasks/2026-09-19-invariant-rebuild-
//!     completion/contracts/T19-opencode-heartbeat-removal.md`): **both**
//!     `NeedsYou` producers in `attention()` carry the machine's current
//!     `liveness_basis()` verbatim, because `NeedsYou` can mask an open turn
//!     — a human wait outranks it on the badge — and presentation precedence
//!     must not erase adapter-asserted liveness. An active wait therefore
//!     carries a basis that may still categorize `Running` (an open
//!     turn/tool behind the wait); a closed-verdict `NeedsYou` carries the
//!     same basis with nothing open, so it never does. `shell::reclassify`'s
//!     `W` arm consumes that one judgment for both variants; nothing here
//!     decides visibility, and no producer may construct a `NeedsYou` (or a
//!     `Running`) without a basis.
//!   - T19 v3 (Rule 2): that basis also carries the open turn's **authority**
//!     — `EventAttested` for a turn a real harness event opened, `Observed`
//!     for one only ever read open by a source observation. It is derived
//!     from the turn's own basis kind (never from harness identity), and it
//!     is what lets the classifier keep a standing, event-attested claim
//!     while letting an observation-only claim expire with its evidence.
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
//!   - An event whose `turn_epoch` is older than the session's current one is
//!     rejected outright ([`Diagnostic::StaleTurnEpoch`]): no field mutates,
//!     `activity_revision` does not advance, and nothing publishes.
//!
//! DOES NOT:
//!   - Know wire formats, source-specific names, transport/order metadata, or
//!     infer missing terminals, cancellations, answers, or correlations.
//!   - Remove a `SessionMachine` in place on expiry or on `SessionEnded`;
//!     `SessionEnded` returns `ReduceOutcome::gone()` and the caller
//!     (registry) drops the machine entirely — there is no in-place
//!     "ended" state for a lease query to observe.
//!
//! KNOWN LIMITATIONS:
//!   - One active wait only; an open record may remain lease-fresh until
//!     terminal removal.
//!   - The heartbeat *timer loop* (firing on a schedule, sink enqueue,
//!     `MAX_SESSION_MACHINES` admission) is `session_state::registry`/
//!     `publication` territory (T04) — this module only computes and
//!     exposes `next_heartbeat_due` (set when eligibility begins, cancelled
//!     when it ends) via [`SessionMachine::next_heartbeat_due`].
//!   - `category()` is a pure, time-parameterized query, evaluated
//!     synchronously inside `apply()` (via `attention()`, at the triggering
//!     event's own `observed_at`, per CLAUDE-T3's event-time basis), by this
//!     module's own tests directly, and — through the identical
//!     `LivenessBasis::category` function, never a second implementation —
//!     by `shell::reclassify`'s render-time demotion at a later `now` (T01c).
//!     `displayed_last_updated()` no longer carries this limitation: T01b
//!     added [`SessionMachine::displayed_last_updated`]/[`SessionMachine::
//!     heartbeat_eligible_now`] (`pub(crate)`, pure reads, no mutation), so
//!     `registry.rs`/`publication.rs` can re-derive both against a real,
//!     externally supplied wall-clock `now` on every heartbeat tick. A
//!     session that stops receiving events entirely now self-corrects
//!     within one heartbeat interval of crossing [`MAX_LIFETIME_MILLIS`],
//!     not only on its next real event — see `publication.rs`'s
//!     `heartbeat_tick_inner` for where the corrective publication actually
//!     fires.
//!   - `idle_via_event` (the signal `category()` uses to distinguish
//!     honest `Idle` from `Unknown`/`Stale`) is only updated by the four
//!     event kinds with a direct Claude-spike analog (`TurnStarted`,
//!     `ToolStarted`'s genuine-new-open branch, `ToolFinished`,
//!     `TurnEnded`). A REST-observed turn transition
//!     (`apply_observed_turn`'s `ObservedTurn::OpenNow` branch) does not
//!     update it — so a turn already `idle_via_event`-true that a later
//!     observation reopens (`Turn::NoTurn` → `FirstObservedOpen`, without
//!     going through `on_turn_started`'s reset) carries that stale `true`
//!     forward into the freshly published `Running`'s basis. Currently
//!     unreachable in practice: `SessionObserved` is emitted only by the
//!     opencode mapper, whose sessions are admitted with
//!     `max_lifetime_millis: None`, so `LivenessBasis::category` never
//!     reaches the `idle_via_event` branch for them; the Claude mapper
//!     never emits `SessionObserved`, and both of Claude's open paths
//!     reset the flag. It becomes display-reachable only if a timed
//!     session ever receives `ObservedTurn::OpenNow`. Left as-is because
//!     the current behavior is honest (never a false `Running`).

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use crate::snapshot::{
    AttentionState, Category, LivenessBasis, NeedsKind, ObservationStatus, OpenAuthority,
    Timestamp, Usage,
};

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

/// Liveness lease (`tasks/2026-09-10-liveness-lease-implementation.plan.md`
/// "Core rules" #3): bounds both lease bases below, in milliseconds
/// (`Timestamp` is epoch-ms). **A labeled estimate, not derived from
/// telemetry** — see the plan's "Evidence trail" for why real tool/turn
/// durations were not recoverable when this was set. The Claude spike this
/// module's tests port properties from (`spikes/spike_claude_invariants.py`)
/// runs its own trials at `MAX_LIFETIME = 900.0` (15 min, sized for fast
/// Hypothesis trials) — every property below is stated and ported
/// generically in terms of this constant, not the spike's literal seconds,
/// so the properties transfer across constant changes without re-deriving
/// new tests.
///
/// Lowered from 45 to 10 minutes under containment
/// (`tasks/2026-09-14-invariant-rebuild/design.md`): `Phase::Running`'s
/// `open_tools` can no longer outlive a turn (dropped structurally on any
/// Idle transition), so this constant no longer needs to bound how long a
/// single tool call may legitimately run — it only bounds how long this
/// module waits for a missing `TurnEnded`/`ClosedNow` before treating a
/// `Running` session as `Stale`. Ten minutes is ample for that; it is not a
/// claim about how long a tool call may take.
pub(crate) const MAX_LIFETIME_MILLIS: i64 = 10 * 60 * 1000;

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

/// The two phases a session can be in (`tasks/2026-09-14-invariant-rebuild/
/// design.md`, Candidate A: type-enforced containment). `open_tools` exists
/// only inside `Running` — the compiler enforces that tools cannot outlive a
/// turn: any transition to `Idle` drops them by construction, replacing the
/// old design's best-effort `gc_expired_tools` hygiene. `verdict` exists only
/// inside `Idle` — same containment: a prior turn's terminal verdict cannot
/// survive into a new turn because constructing `Running` cannot carry one.
#[derive(Debug)]
enum Phase {
    Idle {
        /// The completed turn's terminal attention verdict, if it ended with
        /// a question/nudge/permission that needs a reply. `None` after an
        /// ordinary successful stop or before any turn has completed.
        verdict: Option<(NeedsKind, Timestamp)>,
    },
    Running {
        turn_basis: TurnBasis,
        open_tools: HashMap<ToolId, OpenTool>,
        /// Renewed while Running by any event that advances activity (rule
        /// 2's `activity_advanced`: every `ExternalEvent`, or an
        /// `ExternalObservation` that changed semantic state) — the lease
        /// basis for `MAX_LIFETIME_MILLIS`. Meaningful only while Running
        /// (an Idle session has no lease to check).
        last_activity_at: Timestamp,
    },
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

/// One session's complete semantic state (design §5.1). `phase` replaces the
/// old flat `turn`/`open_tools` fields (`tasks/2026-09-14-invariant-rebuild/
/// design.md`) — the containment invariant lives in the `Phase` enum itself,
/// not in this struct. The turn's terminal verdict also lives inside `Phase`
/// (`Phase::Idle { verdict }`) — same containment: a prior turn's verdict
/// cannot survive into a new turn because constructing `Phase::Running`
#[derive(Debug)]
struct SessionState {
    descriptor: Descriptor,
    observation: ObservationStatus,
    phase: Phase,
    active_human_wait: Option<HumanWait>,
    current_action: Option<String>,
    recent_actions: VecDeque<String>,
    files_touched: Vec<String>,
    last_user_prompt: Option<String>,
    final_assistant_text: Option<String>,
    /// `SessionMetadataUpdated`'s model/usage facts (`tasks/2026-09-16-
    /// session-metadata/design.md`). Title shares `descriptor.wire_title`
    /// rather than a separate slot — one owner for "this session's title",
    /// mergeable from either `SessionObserved` (opencode's existing path) or
    /// `SessionMetadataUpdated` (both harnesses, going forward).
    model: Option<String>,
    usage: Option<Usage>,
    activity_revision: u64,
    last_semantic_change_at: Timestamp,
    freshness_at: Timestamp,
    #[allow(dead_code)]
    // Bookkept for future diagnostic exposure (design §12, deferred item 4); not read yet.
    last_emitted_update_at: Timestamp,
    next_heartbeat_due: Option<Instant>,
    created_at: Timestamp,
    /// Honest "genuinely closed out" evidence for `category()` — mirrors
    /// the Claude spike's `idle_via_event` (see the module doc's
    /// judgment-call note on `Category`/`idle_via_event`'s limited event
    /// coverage in this task).
    idle_via_event: bool,
    /// Per-session lease bound (`tasks/2026-09-10-liveness-lease/PLAN.md`
    /// follow-up: "OpenCode trusts its SSE stream, Claude does not"). `None`
    /// means the transport itself is trusted to report every completion, so
    /// the turn/tool lease never expires on time alone (OpenCode's SSE
    /// stream); `Some(millis)` is the same `MAX_LIFETIME_MILLIS`-shaped bound
    /// as before, now supplied per session rather than read off a shared
    /// constant (Claude's push-only hooks, where a lost hook is otherwise
    /// unobservable). Set once at construction, never mutated.
    max_lifetime_millis: Option<i64>,
    /// Invariant 2 (T05): the highest [`CanonicalEvent::turn_epoch`] applied
    /// so far. Starts at 0 (no turn has ever started) and only ever moves
    /// forward — `apply` rejects an event whose `turn_epoch` is lower than
    /// this before touching anything else.
    current_turn_epoch: u64,
}

impl SessionState {
    /// A real turn-start event or open tool establishes a synthetic freshness
    /// lease. A REST-only `FirstObservedOpen` turn does not: the observation
    /// proves state at its source timestamp, not continuing execution now.
    /// Past [`MAX_LIFETIME_MILLIS`], the lease stops vouching (rule 4) —
    /// `now` is the caller's own event-time observation (CLAUDE-T3), never
    /// this method's own wall-clock read.
    fn heartbeat_eligible(&self, now: Timestamp) -> bool {
        let event_started_turn_blocks = matches!(
            self.phase,
            Phase::Running {
                turn_basis: TurnBasis::EventStarted(_),
                ..
            }
        ) && self.blocking_turn(now);
        event_started_turn_blocks || self.blocking_tool_exists(now)
    }

    /// The turn lease's basis is `last_activity_at`, renewed by any accepted
    /// event (rule 2) — never a fixed turn-open time (CLAUDE-INV4's
    /// regression guard). Any open turn, regardless of basis, can block;
    /// callers that must additionally exclude a `FirstObservedOpen` basis
    /// (e.g. [`Self::heartbeat_eligible`]) gate on the turn's basis kind
    /// separately. `max_lifetime_millis: None` (a trusted transport) never
    /// expires — an open turn blocks for as long as it stays open.
    fn blocking_turn(&self, now: Timestamp) -> bool {
        match self.phase {
            Phase::Running {
                last_activity_at, ..
            } => match self.max_lifetime_millis {
                Some(max) => now.epoch_millis() - last_activity_at.epoch_millis() <= max,
                None => true,
            },
            Phase::Idle { .. } => false,
        }
    }

    /// The tool lease's basis is each tool's own `started_at`, never renewed
    /// by anything else (CLAUDE-INV1/T2). `max_lifetime_millis: None` never
    /// expires — any open tool blocks for as long as it stays open.
    fn blocking_tool_exists(&self, now: Timestamp) -> bool {
        match &self.phase {
            Phase::Running { open_tools, .. } => match self.max_lifetime_millis {
                Some(max) => open_tools
                    .values()
                    .any(|tool| now.epoch_millis() - tool.started_at.epoch_millis() <= max),
                None => !open_tools.is_empty(),
            },
            Phase::Idle { .. } => false,
        }
    }

    /// Captures this state's current raw liveness inputs into the opaque
    /// carrier `AttentionState::Running` stores (T01c) — the freshest
    /// open-tool `started_at` stands in for "is any tool still blocking"
    /// (whichever tool is freshest determines `blocking_tool_exists` for
    /// any future query time, since older tools can only expire sooner).
    ///
    /// T19 v3 (Rule 2): the carrier also names the open assertion's authority.
    /// The turn's own basis is exactly that provenance — an `EventStarted`
    /// turn was attested by a real harness event, and a `FirstObservedOpen`
    /// one only by a source reading — so the classifier can tell a standing
    /// assertion from one that expires with its evidence. A `Phase::Idle`
    /// basis vouches for nothing open and therefore carries no authority.
    fn liveness_basis(&self) -> LivenessBasis {
        match &self.phase {
            Phase::Running {
                open_tools,
                last_activity_at,
                turn_basis,
                ..
            } => LivenessBasis::new(
                true,
                *last_activity_at,
                open_tools.values().map(|t| t.started_at).max(),
                self.idle_via_event,
                self.max_lifetime_millis,
                Some(match turn_basis {
                    TurnBasis::EventStarted(_) => OpenAuthority::EventAttested,
                    TurnBasis::FirstObservedOpen(_) => OpenAuthority::Observed,
                }),
            ),
            Phase::Idle { .. } => LivenessBasis::new(
                false,
                self.last_semantic_change_at,
                None,
                self.idle_via_event,
                self.max_lifetime_millis,
                None,
            ),
        }
    }

    /// The honest, non-mutating category mirroring the Claude spike's
    /// `category(now)` (`spike_claude_invariants.py:109-120`) — a thin
    /// delegate to [`LivenessBasis::category`] (T01c), the one place this
    /// comparison is implemented. See the module doc's judgment-call note:
    /// omits `Category::Ended` (no reachable real-code equivalent — see
    /// `DOES NOT`).
    fn category(&self, now: Timestamp) -> Category {
        self.liveness_basis().category(now)
    }

    /// Rule 5 / CLAUDE-T7: while either lease blocks, report the normal
    /// heartbeat-driven freshness basis (`last_activity_at`) — unchanged
    /// from what's shown today. Once neither blocks, fall back to
    /// `last_semantic_change_at` (the last REAL change) instead of staying
    /// frozen at whatever the heartbeat last wrote. This can step BACKWARD
    /// relative to the value shown the tick before expiry — confirmed safe
    /// (design plan rule 5): nothing downstream treats a session's
    /// displayed `last_updated` as monotonic.
    fn displayed_last_updated(&self, now: Timestamp) -> Timestamp {
        if self.blocking_turn(now) || self.blocking_tool_exists(now) {
            match self.phase {
                Phase::Running {
                    last_activity_at, ..
                } => last_activity_at,
                Phase::Idle { .. } => self.last_semantic_change_at,
            }
        } else {
            self.last_semantic_change_at
        }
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
    /// An event's `turn_epoch` was older than the session's currently-
    /// recorded epoch; it was rejected before reaching `reduce` at all
    /// (Invariant 2, T05).
    StaleTurnEpoch,
}

/// The complete generic projection a publication shell (T04) later converts
/// into the existing `SessionSnapshot` (design §5.1/§7). Contains every
/// field the core boundary needs except identity (`SessionId`/`parent_id`,
/// owned by the adapter-private publication shell, design §4.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionProjection {
    pub attention: AttentionState,
    pub observation: ObservationStatus,
    pub current_action: Option<String>,
    pub recent_actions: Vec<String>,
    pub files_touched: Vec<String>,
    pub last_user_prompt: Option<String>,
    pub final_assistant_text: Option<String>,
    pub wire_title: Option<String>,
    pub model: Option<String>,
    pub usage: Option<Usage>,
    pub created_at: Timestamp,
    /// Latest source/event evidence allowed to refresh the active window.
    /// A synthetic heartbeat overrides this only on its emitted snapshot.
    pub freshness_at: Timestamp,
    pub activity_revision: u64,
}

/// What `apply` decided to publish (design §6.1).
///
/// `#[allow(clippy::large_enum_variant)]`: `tasks/2026-09-10-liveness-lease/
/// PLAN.md`'s per-session-timeout follow-up widened `snapshot::LivenessBasis`
/// with its own lease-bound field (kept a plain `i64` sentinel, not
/// `Option<i64>`, to minimize the growth — see that struct's own doc
/// comment), which `AttentionState`/`SessionProjection` carry by value, so
/// clippy flags the size gap against `Silent`/`Gone` here too. Not boxed,
/// matching this crate's existing convention for the same lint
/// (`session_state::publication::PublicationOutput`'s own identical allow,
/// `claude/hook.rs`'s `ParseOutcome`, `opencode/mapper.rs`'s
/// `RestObservation`): one `Publication` per `apply()` call, no collection
/// of these and no hot loop, so the allocation clippy is steering toward
/// would cost more than the size gap it avoids.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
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
    /// `max_lifetime_millis` is the per-session lease bound (`None` trusts
    /// the transport and never expires the lease on time alone; `Some`
    /// mirrors the old global [`MAX_LIFETIME_MILLIS`] behavior) — the caller
    /// (registry admission) is expected to pass OpenCode's trusted-SSE
    /// `None` or Claude's `Some(MAX_LIFETIME_MILLIS)` depending on which
    /// harness admitted this session.
    pub fn new(
        key: SessionKey,
        descriptor: Descriptor,
        created_at: Timestamp,
        max_lifetime_millis: Option<i64>,
    ) -> Self {
        Self {
            key,
            state: SessionState {
                descriptor,
                observation: ObservationStatus::Current,
                phase: Phase::Idle { verdict: None },
                active_human_wait: None,
                current_action: None,
                recent_actions: VecDeque::new(),
                files_touched: Vec::new(),
                last_user_prompt: None,
                final_assistant_text: None,
                model: None,
                usage: None,
                activity_revision: 0,
                last_semantic_change_at: created_at,
                freshness_at: created_at,
                last_emitted_update_at: created_at,
                next_heartbeat_due: None,
                created_at,
                idle_via_event: false,
                max_lifetime_millis,
                current_turn_epoch: 0,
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

    /// T01b: re-derives this machine's *real* current heartbeat eligibility
    /// against an externally supplied wall-clock `now`, rather than reading
    /// [`Self::next_heartbeat_due`]'s cached `Some`/`None`-ness — that field
    /// only ever moves on an eligibility *transition* observed inside
    /// [`Self::apply`], at that event's own timestamp (see the module
    /// CONTRACT's liveness-lease paragraph), so it goes stale for a session
    /// that stops receiving events entirely. Pure read: `&self`, no write
    /// site — delegates straight to [`SessionState::heartbeat_eligible`].
    /// Intended caller: `session_state::registry`'s own
    /// `heartbeat_eligible_now`, used by `publication.rs`'s heartbeat
    /// republish-path re-derivation, not this machine's old
    /// transition-cached eligibility bookkeeping.
    pub(crate) fn heartbeat_eligible_now(&self, now: Timestamp) -> bool {
        self.state.heartbeat_eligible(now)
    }

    /// T01b: this machine's rule-5 corrective `last_updated` basis at an
    /// externally supplied wall-clock `now` —
    /// [`SessionState::displayed_last_updated`], reachable from outside this
    /// module for the first time. Pure read: `&self`, no write site.
    /// Intended caller: `session_state::registry`'s own
    /// `displayed_last_updated`, used by `publication.rs`'s heartbeat
    /// corrective-publication branch.
    pub(crate) fn displayed_last_updated(&self, now: Timestamp) -> Timestamp {
        self.state.displayed_last_updated(now)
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

        // Invariant 2 (T05): reject an event from an older turn than the one
        // this session currently records, before anything else observes it —
        // no field mutates, no marker advances, nothing publishes. A
        // same-epoch event is not rejected (no false positives); the
        // recorded epoch only ever moves forward.
        if event.turn_epoch < self.state.current_turn_epoch {
            return Transition {
                target: self.key,
                activity_revision: self.state.activity_revision,
                activity_advanced: false,
                semantic_change: false,
                publication: Publication::Silent,
                diagnostic: Some(Diagnostic::StaleTurnEpoch),
            };
        }
        self.state.current_turn_epoch = self.state.current_turn_epoch.max(event.turn_epoch);

        // The event's own source-activity evidence, if it has any: an
        // observation that established no trustworthy source time (`None`)
        // leaves `freshness_at` exactly where it was. This is the
        // long-standing monotonic rule with the one shape change T18 makes —
        // no harness policy enters here, and `observed_at` still drives
        // every lease/eligibility judgment below.
        let freshness_advanced = match event.freshness_at() {
            Some(incoming_freshness) if incoming_freshness > self.state.freshness_at => {
                self.state.freshness_at = incoming_freshness;
                true
            }
            _ => false,
        };
        let was_eligible = self.state.heartbeat_eligible(event.observed_at);
        let outcome = self.reduce(event.kind, event.observed_at);
        let activity_advanced = match event.cause {
            EventCause::ExternalEvent => true,
            EventCause::ExternalObservation => outcome.semantic_change,
        };
        // Liveness lease (`tasks/2026-09-16-session-metadata/design.md` rule
        // 2): renewed only by an `ExternalEvent`, or an `ExternalObservation`
        // that produced a semantic change -- exactly `activity_advanced`,
        // computed above. Narrower than the lease's original design (every
        // event, including a no-op duplicate, CLAUDE-T9): a
        // `SessionMetadataUpdated` observation re-derived from a transcript
        // re-read after a file rewrite must not hand a *dead* session a full
        // `MAX_LIFETIME` extension off stale bytes. An `ExternalEvent`
        // (every event either harness's hooks/SSE stream ever emits) is
        // unaffected -- `activity_advanced` is unconditionally `true` for
        // it, so CLAUDE-T9's "a duplicate ExternalEvent still renews" holds
        // exactly as before. This is the ONLY write site for this field in
        // the whole codebase for this harness-agnostic core (see the module
        // CONTRACT); heartbeat_tick must never reach this line. Written
        // before `is_eligible` below so a turn/tool this same event just
        // opened is judged against its own fresh basis, not a stale
        // pre-event one. Only meaningful while Running (containment: an
        // Idle session has no lease to renew).
        if activity_advanced {
            if let Phase::Running {
                ref mut last_activity_at,
                ..
            } = self.state.phase
            {
                *last_activity_at = event.observed_at;
            }
        }
        if outcome.semantic_change {
            self.state.last_semantic_change_at = event.observed_at;
        }
        let is_eligible = self.state.heartbeat_eligible(event.observed_at);

        if outcome.gone {
            self.state.next_heartbeat_due = None;
        } else if !was_eligible && is_eligible {
            self.state.next_heartbeat_due = Some(now + HEARTBEAT_INTERVAL);
        } else if was_eligible && !is_eligible {
            self.state.next_heartbeat_due = None;
        }

        if activity_advanced {
            self.state.activity_revision += 1;
        }

        // Rule 2's corollary: when this event did NOT renew the lease
        // (`!activity_advanced` — an `ExternalObservation` that changed
        // nothing, the only way this can happen since `ExternalEvent`
        // always advances), it must not manufacture new staleness in
        // `attention()`'s `Category` check either, or a late-arriving
        // no-op observation on an already-open `Phase::Running` session
        // would let its own (later) `observed_at` read as an elapsed gap
        // against the *unrenewed* `last_activity_at`, publishing the
        // generic `Idle` fallback straight from the machine — a real
        // expiry judgment made at apply() time, which the module CONTRACT
        // forbids ("no expiry path can publish `Idle`"; that is
        // `shell::reclassify`/`publication.rs`'s job alone, both of which
        // decide at a real, later wall-clock `now`, never here). Querying
        // at the lease's own last real renewal time instead (gap zero)
        // reproduces exactly what this same transition would have judged
        // before this narrowing existed. Only `Phase::Running` needs this:
        // `attention()`'s `Phase::Idle` branch never consults `now`.
        let projection_now = if activity_advanced {
            event.observed_at
        } else {
            match self.state.phase {
                Phase::Running {
                    last_activity_at, ..
                } => last_activity_at,
                Phase::Idle { .. } => event.observed_at,
            }
        };

        let publication = if outcome.gone {
            Publication::Gone
        } else {
            match event.cause {
                EventCause::ExternalEvent => Publication::Snapshot(self.project(projection_now)),
                EventCause::ExternalObservation => {
                    if outcome.semantic_change || freshness_advanced {
                        Publication::Snapshot(self.project(projection_now))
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
            CanonicalEventKind::SessionObservationUnavailable {
                source_updated_at: _,
            } => {
                if self.state.observation == ObservationStatus::Unavailable {
                    ReduceOutcome::unchanged()
                } else {
                    self.state.observation = ObservationStatus::Unavailable;
                    ReduceOutcome::changed()
                }
            }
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
            CanonicalEventKind::SessionMetadataUpdated {
                source_updated_at: _,
                title,
                model,
                usage,
            } => apply_session_metadata_update(
                &mut self.state.descriptor,
                &mut self.state.model,
                &mut self.state.usage,
                title,
                model,
                usage,
            ),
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
        let clears_observation = self.state.observation == ObservationStatus::Unavailable
            && matches!(
                turn,
                ObservedTurn::OpenNow { .. } | ObservedTurn::ClosedNow { .. }
            );
        let mut changed = false;
        changed |=
            apply_observed_field(&mut self.state.descriptor.wire_title, descriptor.wire_title);
        changed |= apply_observed_field(&mut self.state.last_user_prompt, content.last_user_prompt);
        changed |= apply_observed_field(
            &mut self.state.final_assistant_text,
            content.final_assistant_text,
        );
        changed |= self.apply_observed_turn(turn);
        if clears_observation {
            self.state.observation = ObservationStatus::Current;
            changed = true;
        }

        if changed {
            ReduceOutcome::changed()
        } else {
            ReduceOutcome::unchanged()
        }
    }

    /// Design §4.1/§5.3: `OpenNow` preserves an existing exact basis (never
    /// restarts it, whichever basis kind it is) or creates a first-observed-
    /// open basis when no turn is open (the prior turn's verdict is dropped
    /// by construction — it lives inside `Phase::Idle`); `ClosedNow` closes
    /// only the turn and
    /// records its terminal attention, replacing any prior terminal verdict
    /// wholesale (see the module doc's judgment-call note on why `None`
    /// replaces, not merely "doesn't set"). Repeating an identical
    /// observation — open-while-already-open, or closed-with-the-same-
    /// attention-while-already-closed and no wait to clear — is a semantic
    /// no-op. Containment (`tasks/2026-09-14-invariant-rebuild/design.md`):
    /// `ClosedNow` on a `Running` phase drops all open tools by
    /// construction, and — same reasoning as `on_turn_ended` — clears
    /// `active_human_wait` unconditionally: a correlated wait pointing at a
    /// tool this just dropped can never be satisfied again, and `attention()`
    /// checks `active_human_wait` before phase, so a survivor would
    /// permanently mask this session behind `NeedsYou`.
    fn apply_observed_turn(&mut self, turn: ObservedTurn) -> bool {
        match turn {
            ObservedTurn::NoTurnFact => false,
            ObservedTurn::OpenNow { observed_open_at } => match self.state.phase {
                Phase::Running { .. } => false,
                Phase::Idle { .. } => {
                    self.state.phase = Phase::Running {
                        turn_basis: TurnBasis::FirstObservedOpen(observed_open_at),
                        open_tools: HashMap::new(),
                        last_activity_at: observed_open_at,
                    };
                    true
                }
            },
            ObservedTurn::ClosedNow {
                status_since,
                outcome: _,
                attention,
            } => {
                let new_verdict = attention.map(|kind| (kind, status_since));
                let wait_cleared = self.state.active_human_wait.take().is_some();
                if matches!(self.state.phase, Phase::Idle { verdict } if verdict == new_verdict)
                    && !wait_cleared
                {
                    false
                } else {
                    self.state.phase = Phase::Idle {
                        verdict: new_verdict,
                    };
                    true
                }
            }
        }
    }

    /// Design §5.3: opens the turn and clears current-turn files. Always a
    /// semantic change — a fresh turn start is real activity even if a turn
    /// happened to already be open. Containment: replaces the entire
    /// `Running` variant when a turn is already open, dropping every tool
    /// the prior turn had open — a new turn means the prior one is done
    /// (`tasks/2026-09-14-invariant-rebuild/design.md` D5). From `Idle`, this
    /// is simply the first transition into `Running`. `active_human_wait` is
    /// cleared unconditionally, not just when uncorrelated — same reasoning
    /// as the Idle-transition fix in `on_turn_ended`/`apply_observed_turn`:
    /// a wait correlated to a tool the replace just dropped can never be
    /// satisfied again, and there is no reason to carry an uncorrelated wait
    /// from the prior turn into a brand new one either.
    fn on_turn_started(&mut self, at: Timestamp) -> ReduceOutcome {
        self.state.phase = Phase::Running {
            turn_basis: TurnBasis::EventStarted(at),
            open_tools: HashMap::new(),
            last_activity_at: at,
        };
        self.state.files_touched.clear();
        self.state.active_human_wait = None;
        // A fresh turn start is never itself an idle claim, even if a
        // prior lifecycle's idle_via_event is still set (mirrors the
        // spike's unconditional reset on UserPromptSubmit).
        self.state.idle_via_event = false;
        self.state.observation = ObservationStatus::Current;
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
    /// Containment (`tasks/2026-09-14-invariant-rebuild/design.md` D4): a
    /// tool starting while `Idle` implicitly opens a `Running` phase — a
    /// prior turn's verdict cannot survive (it lives inside `Phase::Idle`,
    /// dropped by construction), and `active_human_wait` is cleared
    /// unconditionally (same reasoning as `on_turn_started`: any wait from
    /// the prior turn is stale). A tool's arrival is itself evidence of an
    /// in-progress turn, even absent its own `TurnStarted`.
    fn on_tool_started(
        &mut self,
        id: ToolId,
        behavior: ToolBehavior,
        action: Option<String>,
        file: Option<String>,
        at: Timestamp,
    ) -> ReduceOutcome {
        if let Phase::Idle { .. } = self.state.phase {
            self.state.phase = Phase::Running {
                turn_basis: TurnBasis::EventStarted(at),
                open_tools: HashMap::new(),
                last_activity_at: at,
            };
            // Any wait from the prior turn is stale (while Idle there are
            // no tools, so any wait present is necessarily uncorrelated).
            self.state.active_human_wait = None;
        }
        let Phase::Running { open_tools, .. } = &mut self.state.phase else {
            unreachable!("just ensured Phase::Running above");
        };

        if let Some(existing) = open_tools.get(&id) {
            return if existing.behavior == behavior && existing.action == action {
                ReduceOutcome::unchanged()
            } else {
                ReduceOutcome::refused(Diagnostic::ConflictingToolStart)
            };
        }

        if open_tools.len() >= MAX_OPEN_TOOLS_PER_SESSION {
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

        let Phase::Running { open_tools, .. } = &mut self.state.phase else {
            unreachable!("just ensured Phase::Running above");
        };
        open_tools.insert(
            id.clone(),
            OpenTool {
                id: id.clone(),
                behavior,
                started_at: at,
                action,
            },
        );
        // A genuinely new tool start is real blocking evidence, not an
        // idle claim (mirrors the spike's non-tombstone open branch).
        self.state.idle_via_event = false;
        self.state.observation = ObservationStatus::Current;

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
    fn on_tool_progressed(&mut self, id: ToolId) -> ReduceOutcome {
        if matches!(
            &self.state.phase,
            Phase::Running { open_tools, .. } if open_tools.contains_key(&id)
        ) {
            self.state.observation = ObservationStatus::Current;
        }
        ReduceOutcome::unchanged()
    }

    /// Design §5.3: removes only the matching id. A *successful* terminal
    /// also clears the active wait, but only when that wait's
    /// `related_tool` is this same id — never an uncorrelated wait, and
    /// (per the module doc's judgment-call note) never on a failed outcome
    /// either. Never touches `current_action`. A terminal for an id that is
    /// not open (including any id at all while `Idle`) is a semantic no-op.
    /// Containment: removing a tool never itself closes the turn — the turn
    /// stays `Running` (possibly with an empty `open_tools`) until its own
    /// `TurnEnded`/`ClosedNow` arrives. Because the turn is necessarily still
    /// open here (`Phase::Idle` returns early above), there is no
    /// "nothing left blocking" idle transition to evidence — that only
    /// happens in `on_turn_ended`/`apply_observed_turn`, which now clear
    /// `active_human_wait` and set `idle_via_event` directly on their own
    /// transition to `Phase::Idle`.
    fn on_tool_finished(&mut self, id: ToolId, outcome: ToolOutcome) -> ReduceOutcome {
        let removed = match &mut self.state.phase {
            Phase::Running { open_tools, .. } => open_tools.remove(&id).is_some(),
            Phase::Idle { .. } => false,
        };
        if !removed {
            return ReduceOutcome::unchanged();
        }
        self.state.observation = ObservationStatus::Current;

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

    /// Design §5.3: closes the open turn, clears the active wait, and
    /// records the mapper-supplied terminal verdict (`Phase::Idle { verdict }`)
    /// and text — wholesale replacing the prior verdict (see the module doc's
    /// judgment-call note). Never touches
    /// `current_action`. A repeated identical `TurnEnded` (turn already
    /// closed, same attention/text) is a semantic no-op. Containment
    /// (`tasks/2026-09-14-invariant-rebuild/design.md`): transitioning to
    /// `Idle` drops every open tool by construction — nothing can outlive
    /// its turn.
    fn on_turn_ended(
        &mut self,
        _outcome: Option<TurnOutcome>,
        attention: Option<NeedsKind>,
        text: Option<String>,
        at: Timestamp,
    ) -> ReduceOutcome {
        let was_open = matches!(self.state.phase, Phase::Running { .. });
        let new_verdict = attention.map(|kind| (kind, at));
        let verdict_changed = match self.state.phase {
            Phase::Idle { verdict } => verdict != new_verdict,
            Phase::Running { .. } => true,
        };
        self.state.phase = Phase::Idle {
            verdict: new_verdict,
        };
        // Containment: if a tool can't outlive its turn, a wait correlated
        // to that tool can't either -- clear unconditionally, not just an
        // uncorrelated one. Advisor-review finding: a correlated wait left
        // in place here would point at a tool `Phase::Idle` just dropped,
        // and since nothing can ever satisfy that id again, attention()'s
        // wait check would permanently mask this session behind NeedsYou.
        let wait_cleared = self.state.active_human_wait.take().is_some();
        // Nothing can be blocking once Idle (containment dropped every open
        // tool above) -- this is real close evidence for category(), mirrors
        // the spike's Stop handler (turn_open = False; _close_if_nothing_blocks).
        self.state.idle_via_event = true;
        let observation_cleared = self.state.observation == ObservationStatus::Unavailable;
        self.state.observation = ObservationStatus::Current;
        let text_changed = match text {
            Some(text) => {
                let changed = self.state.final_assistant_text.as_deref() != Some(text.as_str());
                self.state.final_assistant_text = Some(text);
                changed
            }
            None => false,
        };

        if was_open || wait_cleared || verdict_changed || text_changed || observation_cleared {
            ReduceOutcome::changed()
        } else {
            ReduceOutcome::unchanged()
        }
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
            // A generic notification (uncorrelated, Fallback) must not
            // downgrade or restart a completed turn's terminal verdict of
            // equal or stronger kind — e.g. an `idle_prompt` Nudge arriving
            // after a turn that ended on a Question must leave the Question
            // badge and its clock unchanged. A detailed, live request
            // (Primary) still replaces any terminal.
            if related_tool.is_none() && detail == AttentionDetail::Fallback {
                if let Phase::Idle {
                    verdict: Some((verdict_kind, _)),
                } = self.state.phase
                {
                    if needs_kind_rank(kind) <= needs_kind_rank(verdict_kind) {
                        return WaitOutcome {
                            changed: false,
                            diagnostic: None,
                        };
                    }
                }
            }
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

    /// Design §5.2's attention precedence, collapsing rules 2-3 into one
    /// branch (see the module doc's judgment-call note). T01c: decides the
    /// `Running` branch through the same [`LivenessBasis::category`]
    /// judgment `category()` uses, rather than the old unconditional
    /// "turn or tool structurally open" check. At machine time
    /// `category(now)` is always `Running` while `Phase::Running`
    /// (`apply()` just renewed `last_activity_at` to this same `now`), so
    /// this branch reduces to "in `Phase::Running`"; the shared judgment is
    /// kept here so machine-time and render-time decide through one
    /// function, not so this call can ever expire a lease. `now` is the
    /// triggering event's own `observed_at` (CLAUDE-T3), passed down from
    /// [`Self::apply`]. Containment
    /// (`tasks/2026-09-14-invariant-rebuild/design.md`): the old "tool open
    /// but no turn open" fallback for `turn_started` is gone — tools only
    /// exist inside `Phase::Running`, which always carries its own
    /// `turn_basis`.
    ///
    /// T19's liveness invariant: **both** `NeedsYou` producers below carry
    /// the machine's current basis verbatim, so a human wait — which
    /// outranks the turn on the badge — can never discard what the adapter
    /// still asserts about that turn. The active-wait branch carries a basis
    /// that may still categorize `Running` (an open turn/tool behind the
    /// wait); the closed-verdict branch carries the same basis, which
    /// reports no open turn and therefore never does.
    fn attention(&self, now: Timestamp) -> AttentionState {
        let liveness = self.state.liveness_basis();
        if let Some(wait) = &self.state.active_human_wait {
            return AttentionState::NeedsYou {
                kind: wait.kind,
                turn_ended: wait.since,
                liveness,
            };
        }
        if let Phase::Running { turn_basis, .. } = &self.state.phase {
            if self.state.category(now) == Category::Running {
                return AttentionState::Running {
                    turn_started: turn_basis.timestamp(),
                    liveness,
                    turn_start_is_exact: matches!(turn_basis, TurnBasis::EventStarted(_)),
                };
            }
        }
        if let Phase::Idle {
            verdict: Some((kind, turn_ended)),
        } = self.state.phase
        {
            return AttentionState::NeedsYou {
                kind,
                turn_ended,
                liveness,
            };
        }
        AttentionState::Idle {
            last_update: self.state.last_semantic_change_at,
        }
    }

    fn project(&self, now: Timestamp) -> SessionProjection {
        SessionProjection {
            attention: self.attention(now),
            observation: self.state.observation,
            current_action: self.state.current_action.clone(),
            recent_actions: self.state.recent_actions.iter().cloned().collect(),
            files_touched: self.state.files_touched.clone(),
            last_user_prompt: self.state.last_user_prompt.clone(),
            final_assistant_text: self.state.final_assistant_text.clone(),
            wire_title: self.state.descriptor.wire_title.clone(),
            model: self.state.model.clone(),
            usage: self.state.usage,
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

/// `tasks/2026-09-16-session-metadata/design.md` rule 1, enforced
/// structurally: a free function, not a `SessionMachine`/`SessionState`
/// method, taking `&mut` only the three fields `SessionMetadataUpdated` may
/// write. It has no `&mut self` and therefore no expression that could name
/// `phase` or `active_human_wait` even by mistake — the compiler rejects any
/// attempt to widen this signature back to `&mut self`-shaped access without
/// changing the call site (`reduce`'s `SessionMetadataUpdated` arm, which
/// borrows `self.state.descriptor`/`.model`/`.usage` as three disjoint
/// fields). This is "unable to write `Phase`/attention", not merely "written
/// to refrain from it" — the weaker guarantee a `#[test]` alone would give.
/// Title merges into the same `descriptor.wire_title` slot `SessionObserved`
/// already merges into (one owner for "this session's title"); model/usage
/// are this event's own fields. A `Keep` on every field is a semantic no-op.
fn apply_session_metadata_update(
    descriptor: &mut Descriptor,
    model: &mut Option<String>,
    usage: &mut Option<Usage>,
    title: ObservedField<String>,
    new_model: ObservedField<String>,
    new_usage: ObservedField<Usage>,
) -> ReduceOutcome {
    let mut changed = false;
    changed |= apply_observed_field(&mut descriptor.wire_title, title);
    changed |= apply_observed_field(model, new_model);
    changed |= apply_observed_field(usage, new_usage);

    if changed {
        ReduceOutcome::changed()
    } else {
        ReduceOutcome::unchanged()
    }
}

/// Display precedence rank for [`NeedsKind`]: a higher value is a stronger
/// signal. Used only by `apply_wait`'s guard to decide whether an uncorrelated
/// Fallback wait should override a terminal verdict.
fn needs_kind_rank(kind: NeedsKind) -> u8 {
    match kind {
        NeedsKind::Nudge => 0,
        NeedsKind::Question => 1,
        NeedsKind::Permission => 2,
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
