//! The core-facing session model — `docs/specs/dashboard/client.md` R1.4-R1.6.
//!
//! Everything in this file is harness-agnostic: no opencode wire type, no
//! `serde_json::Value`, no raw tool name ever appears here (T09 contract,
//! acceptance criterion 1). An adapter's job is to translate whatever its
//! harness says into these types before anything downstream ever sees it.

use std::path::{Path, PathBuf};

use serde::Serialize;

/// Milliseconds since the Unix epoch. This is the timestamp representation
/// the whole snapshot model uses — it happens to match opencode's own wire
/// timestamps (`SessionTime.created`/`updated`, epoch-ms) so the opencode
/// adapter doesn't do pointless conversions, but the type itself carries no
/// opencode dependency: it's just an integer with a clock attached.
///
/// Render code (T11) is expected to turn this into an elapsed-time string
/// (`"9m"`, `"45s"`) at redraw time, every ~250ms per `client.md` R1.4's
/// design note — which is exactly why this is a timestamp and not a
/// pre-rendered string: a baked "Nm ago" string goes stale between
/// snapshots, a timestamp never does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct Timestamp(pub i64);

impl Timestamp {
    pub fn from_epoch_millis(millis: i64) -> Self {
        Timestamp(millis)
    }

    pub fn now() -> Self {
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock is before the Unix epoch")
            .as_millis() as i64;
        Timestamp(millis)
    }

    pub fn epoch_millis(self) -> i64 {
        self.0
    }
}

/// Tags which harness a session came from. A plain string newtype rather
/// than an enum — the core boundary (`client.md` R1.3) is built so a second
/// harness can register itself without the core's own types changing; an
/// enum listing harness kinds would defeat that. `R1.8`'s harness-tag slot
/// reads this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct HarnessKind(pub &'static str);

/// Session identity is the full `(harness kind, harness-native session id)`
/// tuple (`client.md` R1.5) — not the raw id alone, so two harnesses that
/// both happen to hand out small sequential ids (or the literal same string)
/// never collide.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct SessionId {
    pub harness: HarnessKind,
    pub native_id: String,
}

impl SessionId {
    pub fn new(harness: HarnessKind, native_id: impl Into<String>) -> Self {
        Self {
            harness,
            native_id: native_id.into(),
        }
    }
}

/// Project identity is the canonical git-repository toplevel path of a
/// session's working directory, or the canonicalized working directory
/// itself when there's no repo (`client.md` R1.6, ported from the T01
/// spike — see `project_identity.rs`). Never an adapter-specific
/// placeholder.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct ProjectId(PathBuf);

impl ProjectId {
    /// Wraps an already-canonicalized path. Kept private-ish (only
    /// `project_identity.rs`'s resolver and, for the documented degraded
    /// path, this crate's opencode adapter construct one) so nothing
    /// downstream can manufacture a `ProjectId` from an un-canonicalized
    /// string and quietly violate R1.6's identity guarantee.
    pub(crate) fn from_canonical(path: PathBuf) -> Self {
        ProjectId(path)
    }

    /// Degraded-path constructor: wraps a directory path as-is, without
    /// canonicalizing or resolving it against git. Used only when
    /// resolution itself failed (e.g. the directory no longer exists) —
    /// see the `FALLBACK-OK` comment at its one call site in
    /// `opencode/reconcile.rs`. A project box keyed by this identity may
    /// not compare equal to one keyed by the canonical form of the same
    /// physical location; that's the accepted cost of not crashing the
    /// whole adapter over one session's bad directory.
    pub(crate) fn from_uncanonicalized(path: &Path) -> Self {
        ProjectId(path.to_path_buf())
    }

    pub fn as_path(&self) -> &Path {
        &self.0
    }
}

/// The attention model (`visuals.md` R6.7), with each substantive state
/// carrying the timestamp basis its own elapsed-time display needs — turn-start
/// for running, turn-end for needs-you, last-update for idle. An unavailable
/// current-turn observation is carried separately by [`ObservationStatus`] so
/// the retained substantive state/details remain available without being
/// presented as current truth.
///
/// Storing the timestamp (not a rendered "Nm ago" string) is what lets a
/// redraw compute fresh elapsed time every frame without the adapter re-emitting
/// anything.
/// **The liveness invariant (T19,
/// `tasks/2026-09-19-invariant-rebuild-completion/contracts/
/// T19-opencode-heartbeat-removal.md`):** every attention state that can be
/// age-demoted while masking an open turn retains the adapter-asserted
/// liveness basis, so presentation precedence can never erase it. `Running`
/// and `NeedsYou` are exactly that set — `NeedsYou` masks an open, still
/// current turn whenever a human wait outranks it on the badge — and both
/// therefore carry a [`LivenessBasis`]. `Idle` is a demotion result, and the
/// render-time-only `Stale` already carries the basis it was demoted from,
/// so neither closes the invariant.
///
/// That [`LivenessBasis`] (T01c,
/// `tasks/2026-09-10-liveness-lease/contracts/T01c-attention-honesty.md`) is
/// opaque evidence that `shell::reclassify`'s render-time pass consults,
/// through [`LivenessBasis::category`] alone, to demote an expired badge — to
/// `Stale` when the lease expired with no honest close evidence, to `Idle`
/// when it did (see [`Category`]'s own doc comment; superseding the original
/// Stale-renders-as-Idle decision — Stale is now a distinct, visible display
/// state, not folded into `Idle`) — and to leave a badge alone while its
/// basis still categorizes it live. T19 v3 adds the second question that
/// pass has to ask: *how* the open turn is attested
/// ([`OpenAuthority`]), because an event-attested turn is a standing claim
/// the adapter's own liveness judgment bounds, while a turn only ever observed
/// open is current only as long as its own evidence is. `turn_started` stays
/// the display-elapsed-time basis, unchanged in meaning; `liveness` is never
/// read directly outside `LivenessBasis`'s own methods (plus that one
/// authority question) — see that type's doc comment for why its fields are
/// private.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum AttentionState {
    Running {
        turn_started: Timestamp,
        liveness: LivenessBasis,
        /// `false` when `turn_started` is opencode's `FirstObservedOpen`
        /// basis — the moment this session was first REST-observed already
        /// running, not the turn's real start (`client.md` R4's last
        /// scenario: "the running elapsed basis is the first accepted
        /// observation time and is not described as the actual turn
        /// start"). `true` for a real `TurnStarted`/`EventStarted` basis.
        /// Render layers must not display an elapsed duration computed from
        /// `turn_started` when this is `false` — the number would be a
        /// lower bound presented as a fact, which is the defect this field
        /// exists to prevent.
        turn_start_is_exact: bool,
    },
    /// A `Running` badge whose lease expired with no honest close evidence
    /// (`Category::Stale`) — distinct from `Idle`, which means the session
    /// genuinely closed out. Only ever produced by `shell::reclassify`'s
    /// render-time demotion, never published directly by an adapter/machine
    /// (mirrors how `Idle`'s own render-time demotion works). `turn_started`
    /// keeps the same meaning as `Running`'s own field — the display-
    /// elapsed-time basis — so a demoted tile's "how long ago" reading
    /// doesn't jump. `turn_start_is_exact` carries the same meaning as
    /// `Running`'s own field too, forwarded unchanged by the demotion.
    Stale {
        turn_started: Timestamp,
        liveness: LivenessBasis,
        turn_start_is_exact: bool,
    },
    /// A human wait outranks the turn on the badge (`machine.attention()`'s
    /// precedence chain). `liveness` is that same turn's basis, carried
    /// verbatim so the wait cannot erase it: a wait on an open turn/tool
    /// keeps a basis that still categorizes `Running`, and a wait that is
    /// merely a closed turn's terminal verdict carries a basis with nothing
    /// open. Both producers are in
    /// `session_state::machine::SessionState::attention`; it is never
    /// constructed without one.
    NeedsYou {
        kind: NeedsKind,
        turn_ended: Timestamp,
        liveness: LivenessBasis,
    },
    Idle {
        last_update: Timestamp,
    },
}
/// Whether the adapter established the session's current turn state.
///
/// `Unavailable` is a per-session observation marker, not a replacement for
/// the last substantive attention state. It keeps the prior details available
/// while every display boundary renders the uncertainty explicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ObservationStatus {
    Current,
    Unavailable,
}

impl AttentionState {
    /// Fixture/test convenience: a `Running` value whose liveness basis is
    /// trivially fresh (turn open, `last_activity_at == turn_started`, no
    /// open tool, not idle-via-event) — for callers that need a valid
    /// `Running` value without exercising the liveness judgment itself
    /// (naming/render/dismissal fixtures and tests, e.g.
    /// `mosaic::fixtures`). A `Running` value that must reflect real session
    /// state always comes from `session_state::machine`'s own `attention()`,
    /// never this.
    pub(crate) fn running_at(turn_started: Timestamp) -> Self {
        AttentionState::Running {
            turn_started,
            liveness: LivenessBasis::new(
                true,
                turn_started,
                None,
                false,
                None,
                Some(OpenAuthority::EventAttested),
            ),
            turn_start_is_exact: true,
        }
    }

    /// Fixture/test convenience for the `FirstObservedOpen` case: a
    /// `Running` value whose `turn_started` is a lower bound, not a real
    /// turn start — for tests exercising the display-withholding behavior.
    /// Its authority is [`OpenAuthority::Observed`], because that is what the
    /// case *is*: a source reading, not an event.
    #[cfg(test)]
    pub(crate) fn running_first_observed_at(turn_started: Timestamp) -> Self {
        AttentionState::Running {
            turn_started,
            liveness: LivenessBasis::new(
                true,
                turn_started,
                None,
                false,
                None,
                Some(OpenAuthority::Observed),
            ),
            turn_start_is_exact: false,
        }
    }

    /// Fixture/test convenience mirroring [`Self::running_at`]: a `NeedsYou`
    /// whose basis is the *closed-verdict* shape — nothing open, honest close
    /// evidence — so [`LivenessBasis::category`] never reads `Running` for it
    /// and `W` demotes it exactly as it always has. That is the shape
    /// `session_state::machine`'s second `NeedsYou` producer builds. A
    /// `NeedsYou` that masks a live open turn must come from that machine's
    /// own `attention()`, never from here: constructing one by hand would be
    /// exactly the discarded-basis defect the variant's own doc forbids.
    pub(crate) fn needs_you_at(kind: NeedsKind, turn_ended: Timestamp) -> Self {
        AttentionState::NeedsYou {
            kind,
            turn_ended,
            liveness: LivenessBasis::new(false, turn_ended, None, true, None, None),
        }
    }
}

/// Mirrors the Claude spike's `Category`
/// (`spikes/spike_claude_invariants.py:49-54`). Never published on
/// [`SessionSnapshot`] (delivery-profile v3's release bar: "no expiry path
/// can publish `Idle`..." — the bar governs published state, this is a
/// render-time/machine-internal value only). This is what
/// [`LivenessBasis::category`] returns — the one shared liveness judgment
/// `session_state::machine::SessionState::category`/`attention` and
/// `shell::reclassify`'s `MAX_LIFETIME`-driven demotion all decide through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Category {
    Unknown,
    Running,
    Stale,
    Idle,
}

/// Opaque liveness evidence carried on [`AttentionState::Running`], decided
/// only through [`LivenessBasis::category`] — the one function implementing
/// the [`crate::session_state::machine::MAX_LIFETIME_MILLIS`] comparison.
/// Fields are private to this module (`snapshot.rs`): no other module (in
/// particular `shell::reclassify`, which only ever passes this value
/// straight back into `category`) can read `turn_open`/`last_activity_at`/
/// `freshest_open_tool_started_at`/`idle_via_event` directly and reimplement
/// the comparison a second time — see `tasks/2026-09-10-liveness-lease/
/// contracts/T01c-attention-honesty.md`'s Design section: "a second
/// implementation of the liveness judgment is a correctness finding, not
/// style." **What this does not mechanically guarantee**: [`LivenessBasis::
/// new`] is `pub(crate)`, not restricted to `session_state::machine` —
/// `snapshot` and `session_state` are sibling modules under the crate root,
/// so no visibility form (`pub(in path)` requires the restricting path to be
/// an ancestor of the defining module) can express "only `session_state::
/// machine` may construct one" here. Any crate-internal caller can
/// technically call `new` with fabricated inputs and get a real judgment
/// back from `category` — the enforced invariant is narrower and still the
/// one that matters: nobody can *read* a basis's raw inputs and hand-roll
/// the `MAX_LIFETIME_MILLIS` comparison themselves. In practice every real
/// construction site is `session_state::machine::SessionState::
/// liveness_basis`; `AttentionState::running_at` (below) is the one other,
/// deliberately-fixture-only caller.
/// Field order/shape deliberately keeps this small (still 32 bytes — three
/// `bool`s, the niche-optimized `Option<OpenAuthority>` byte, plus two
/// `Timestamp`s and one `i64`, measured) rather than the more
/// obvious `Option<Timestamp>` for "is a tool open" or `Option<i64>` for the
/// lease bound — both cost a full extra 8-byte word here (`Timestamp` wraps
/// `i64`, and `i64` itself, have no niche for an `Option` discriminant to
/// reuse), and `AttentionState::Running`/`AttentionState::Stale` embed this
/// type by value (kept `Copy`, not boxed, since `AttentionState` is copied
/// pervasively throughout the crate) — its size feeds directly into
/// `SessionProjection`, `Publication`, and `session_state::publication`'s
/// `PublicationOutput` (the last of those outside this task's owns list),
/// and `clippy::large_enum_variant` (`-D warnings`) enforces that budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct LivenessBasis {
    turn_open: bool,
    tool_open: bool,
    idle_via_event: bool,
    last_activity_at: Timestamp,
    /// Meaningful only when `tool_open` — the freshest open tool's own
    /// `started_at`. Never read when `tool_open` is `false`.
    freshest_open_tool_started_at: Timestamp,
    /// Per-session lease bound, carried from `session_state::machine::
    /// SessionState::max_lifetime_millis` at the moment this basis was
    /// captured (never re-read from a global constant — this is what makes
    /// the per-session timeout, not just the value below, actually
    /// per-session). [`UNTIMED`] stands in for `None` — a real lease bound
    /// is always a small positive millisecond count, so it's a safe,
    /// unambiguous sentinel — rather than `Option<i64>`, to keep this
    /// struct's size within [`Self`]'s own documented budget. `None` means
    /// the transport is trusted and the lease never expires on time alone:
    /// `category` then reads `Running` for as long as
    /// `turn_open || tool_open` stays true.
    max_lifetime_millis_or_untimed: i64,
    /// T19 v3 (`T19-opencode-heartbeat-removal.md` Rule 2): how the open turn
    /// this basis vouches for is attested, or `None` when nothing is open.
    /// Carried here so the *classifier* can tell a standing, event-attested
    /// assertion from a point-in-time source reading — the reading is not a
    /// claim that work continues, so it expires with its own evidence even
    /// where the transport is trusted. Never read directly outside
    /// [`Self::open_authority`].
    open_authority: Option<OpenAuthority>,
}

/// T19 v3 (Rule 2): the provenance of an open-turn assertion — what kind of
/// evidence says the turn is current, harness-neutrally.
///
/// The two variants are the two ways this product learns a turn is open, and
/// they warrant different bounds. An adapter whose channel reports every
/// completion can be trusted to say when work stopped (a lost completion shows
/// up as a disconnect, and the authoritative resync re-derives state), so its
/// events are a standing assertion bounded by that adapter's own liveness
/// judgment — a trusted transport until a terminal arrives, a lease-bound
/// adapter until its lease expires. A point-in-time source reading attests
/// only what was true when it was taken, so it stays current exactly as long
/// as its own evidence does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum OpenAuthority {
    /// A real harness event opened or advanced the turn.
    EventAttested,
    /// A source reading (a REST observation) reported the turn open, and no
    /// event has attested the work since.
    Observed,
}

/// [`LivenessBasis::max_lifetime_millis_or_untimed`]'s "no timeout" sentinel.
const UNTIMED: i64 = i64::MIN;

impl LivenessBasis {
    pub(crate) fn new(
        turn_open: bool,
        last_activity_at: Timestamp,
        freshest_open_tool_started_at: Option<Timestamp>,
        idle_via_event: bool,
        max_lifetime_millis: Option<i64>,
        open_authority: Option<OpenAuthority>,
    ) -> Self {
        Self {
            turn_open,
            tool_open: freshest_open_tool_started_at.is_some(),
            idle_via_event,
            last_activity_at,
            freshest_open_tool_started_at: freshest_open_tool_started_at
                .unwrap_or(last_activity_at),
            max_lifetime_millis_or_untimed: max_lifetime_millis.unwrap_or(UNTIMED),
            open_authority,
        }
    }

    /// T19 v3 (Rule 2): how the open turn is attested, or `None` when this
    /// basis vouches for nothing open. The one fact the `W` classifier needs
    /// beyond [`Self::category`] — an observation-only assertion is current
    /// only while its own evidence is, whereas an event-attested one is
    /// bounded by the adapter's liveness judgment alone (`category`).
    pub(crate) fn open_authority(&self) -> Option<OpenAuthority> {
        self.open_authority
    }

    /// The one liveness judgment (mirrors the Claude spike's `category(now)`,
    /// `spike_claude_invariants.py:109-120`): blocking (turn or tool still
    /// within this basis's own `max_lifetime_millis` of its own activity
    /// basis, or `max_lifetime_millis: None` — a trusted transport that never
    /// expires on time alone) beats everything else and reads `Running`;
    /// past that, an honest event-evidenced idle transition reads `Idle`;
    /// residue that was never event-evidenced idle reads `Stale`; nothing
    /// legitimately ever opened reads `Unknown`.
    pub(crate) fn category(&self, now: Timestamp) -> Category {
        let (blocking_turn, blocking_tool) = if self.max_lifetime_millis_or_untimed == UNTIMED {
            (self.turn_open, self.tool_open)
        } else {
            let max = self.max_lifetime_millis_or_untimed;
            (
                self.turn_open && now.epoch_millis() - self.last_activity_at.epoch_millis() <= max,
                self.tool_open
                    && now.epoch_millis() - self.freshest_open_tool_started_at.epoch_millis()
                        <= max,
            )
        };
        if blocking_turn || blocking_tool {
            return Category::Running;
        }
        if self.idle_via_event {
            return Category::Idle;
        }
        if self.turn_open || self.tool_open {
            return Category::Stale;
        }
        Category::Unknown
    }
}

/// Token usage totals for one session (`tasks/2026-09-16-session-metadata/
/// design.md`). Harness-neutral counts, already folded/typed by the adapter
/// that observed them (Claude: per-`message.id` fold over its transcript;
/// opencode: `SessionInfo.tokens`, typed instead of left as `Value`) — this
/// type carries no notion of how it was computed. Display-only: no cost/
/// dollar figure is derived from these counts (out of scope, design.md
/// "Out of scope").
///
/// `reasoning_tokens` was not in the design's original four-field shape
/// (modeled on Anthropic's `Message.usage`, which has no such bucket —
/// Claude counts extended-thinking tokens inside `output_tokens`). Added
/// after live-verifying opencode2's real `/api/session` response, which
/// reports `tokens.reasoning` as a distinct count alongside `input`/
/// `output`/`cache.{read,write}` — sometimes larger than input+output
/// combined for a reasoning-heavy model. Omitting it would silently
/// undercount total usage for exactly the harness this field exists to
/// serve honestly; `0` (via `Default`) is correct for a source (Claude)
/// that has no such fact.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_creation_tokens: u64,
    pub reasoning_tokens: u64,
}

/// `NeedsYou`'s sub-state (widened from a `question: bool` flag): a plain
/// nudge, an open question, or a permission prompt. Produced by both
/// adapters: Claude's `claude/mapper.rs` (`PermissionRequest`/
/// `Notification { notification_type: "permission_prompt" }`) and
/// opencode's `opencode/mapper.rs` (`permission.asked`/`permission.replied`,
/// via `PermissionLane`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum NeedsKind {
    Nudge,
    Question,
    Permission,
}

/// One session's complete current state, as handed across the
/// `HarnessAdapter` boundary (`client.md` R1.4). Adapters push whole-state
/// upserts of this type — never a partial/incremental update — so the core
/// never has to fold adapter-side state into something it tracks itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionSnapshot {
    pub session_id: SessionId,
    pub project_id: ProjectId,
    /// Set when this session is a subagent delegation — points at the
    /// parent session's identity (`layout.md` R5.6). `None` for an
    /// ordinary top-level session.
    pub parent_id: Option<SessionId>,
    /// The current-turn observation status. `Unavailable` means the adapter
    /// could not establish whether the session is open or closed; consumers
    /// must not interpret the retained `attention` value as current truth.
    pub observation: ObservationStatus,
    pub attention: AttentionState,
    /// Already-rendered current-action text (`client.md` R6.5), e.g.
    /// `"editing: foo.rs"` — never a raw tool name or argument object.
    /// `None` until the session's first tool call.
    pub current_action: Option<String>,
    /// The harness's own session title/description, verbatim.
    pub wire_title: Option<String>,
    /// The model currently (or most recently) running this session
    /// (`tasks/2026-09-16-session-metadata/design.md`). `None` until the
    /// harness has reported one.
    pub model: Option<String>,
    /// Token usage totals (`tasks/2026-09-16-session-metadata/design.md`).
    /// For a Claude session with subagents, this is the session's own fold
    /// plus its children's last-known totals, retained past each child's
    /// tombstone (design rule 5) — a live child's own tile still shows only
    /// its own usage. `None` until the harness has reported any.
    pub usage: Option<Usage>,
    /// The most recent completed turn's final assistant text — feeds the
    /// question/needs-you elastic blocks (`layout.md` R5.3). `None` if no
    /// turn has completed yet, or the adapter hasn't fetched it (see
    /// `opencode/reconcile.rs`'s "only fetched for non-running sessions"
    /// note).
    pub final_assistant_text: Option<String>,
    /// The most recent user prompt's text, rendered as `you: <text>`
    /// content (`layout.md` R5.3's needs-you/question blocks reference
    /// this verbatim, without the `you: ` prefix — that prefix is a render
    /// concern).
    pub last_user_prompt: Option<String>,
    /// Files touched during the session's current turn. Reset when a new
    /// turn starts.
    pub files_touched: Vec<String>,
    /// Bounded ring of past action lines, oldest first, never including the
    /// current value of `current_action` (`layout.md` R5.3's "extended"
    /// running block, priority 7).
    pub recent_actions: Vec<String>,
    /// When the session itself was created — T10's claim-order resolution
    /// reads this (`visuals.md` R6.8, "claim order is pinned").
    pub created_at: Timestamp,
    /// The latest timestamp that is allowed to keep this session inside the
    /// active window: source-authoritative activity for a state observation,
    /// receipt time for a real event, or firing time for an event-evidenced
    /// synthetic heartbeat. This is deliberately different from both generic
    /// enqueue time and the per-state display basis inside `attention`.
    pub last_updated: Timestamp,
}
