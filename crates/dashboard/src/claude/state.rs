//! Pure in-memory Claude session transitions and snapshot construction (see
//! `crates/dashboard/src/claude/DESIGN.md`). Synchronous and free of any
//! socket or channel work on purpose: the adapter loop in [`super::ClaudeAdapter`]
//! owns the async receive/send glue, while this module holds all per-session
//! state the Claude adapter keeps, and turns each validated `hook` envelope
//! into a complete provider-neutral [`SessionSnapshot`] or a `Gone` tombstone.
//!
//! This module maps all fifteen R13 events, per the attention/content table
//! sealed 2026-09-05 and widened in its advisor-reviewed round 2
//! (`tasks/2026-09-05-claude-dashboard-activity-capture.spec-delta.md`;
//! `docs/specs/dashboard/claude.md` R13/R14). Every accepted event produces
//! exactly one complete snapshot for whichever session it targets, or (for
//! `SubagentStop`/`SessionEnd`) one `Gone` tombstone.
//!
//! **`SessionStart` lifecycle.** `ensure_tracked` always runs first, so a
//! newly observed session is admitted with its initial `Idle` attention. For
//! an already-tracked session, `Startup`, `Clear`, an absent source, and any
//! other non-resume source reset attention to `Idle`; `Resume` and `Compact`
//! preserve the existing attention state byte-for-byte.
//!
//! **Subagent modeling.** An event carrying `agent_id` (`ClaudeEvent::
//! agent_id()`) targets a *subagent* session, not the top-level one: it is
//! tracked as its own entry in the same session map, keyed
//! `"{top_session_id}:{agent_id}"`, with `parent_id` set to the top-level
//! session's identity and the same `project_id` (shared from the already-
//! resolved parent when tracked; resolved independently from the event's own
//! `cwd` when the parent has not been seen yet — event ordering is not
//! guaranteed, R17). `SubagentStart` creates it (or updates it, preserving
//! `created_at`, mirroring `SessionStart`'s pattern); a tool/`Stop` event
//! carrying `agent_id` creates the subagent session defensively if
//! `SubagentStart` was never observed for it. `SubagentStop` tombstones it
//! exactly like `SessionEnd` does the top-level session, including for a
//! subagent this state never saw.
//!
//! **Generic exit-path clearing (R14, advisor review round 2).**
//! `PermissionRequest`/`Elicitation` set a tracked session's
//! `pending_tool_use_id` and put it in `NeedsYou { kind: Permission }` /
//! `NeedsYou { kind: Question }` respectively (widened 2026-09-07 from a
//! `question: bool` flag — see `snapshot::NeedsKind`). That
//! pending state clears on **any subsequent accepted event carrying the same
//! `tool_use_id`** — `PermissionDenied`, `ElicitationResult`, `PostToolUse`,
//! or `PostToolUseFailure` all qualify, whichever arrives — never a
//! hardcoded "the next `PreToolUse` clears it" assumption: a tool's own
//! `PreToolUse` for a given `tool_use_id` fires *before* the permission
//! check, never after, so it can never be "the next" event. Clearing sets
//! attention back to `Running` *before* the clearing event's own specific
//! mapping runs, so one event can both clear the pending state and carry its
//! own effect (e.g. a `PreToolUse` that clears a pending permission also
//! updates `current_action`/`recent_actions` in the same step — but only
//! `PreToolUse` touches that pair; `PostToolUse`/`PostToolUseFailure` share
//! the same clearing but never touch `current_action`/`recent_actions`, T02
//! finding 2). The same clear also resets `final_assistant_text` to `None`
//! (T02 finding 4, item 9) — a resolved permission/elicitation's
//! synthesized question text must not survive past the moment its pending
//! state clears, for the same reason `UserPromptSubmit` clears it on a new
//! turn. See `clear_pending_tool_use` below. `PreToolUse` for a tool name in
//! `HUMAN_ANSWER_TOOL_NAMES` (e.g. `AskUserQuestion`) is a third caller that
//! sets `pending_tool_use_id`/`NeedsYou { kind: Question }` this same way,
//! reusing the identical clearing rule.
//!
//! `PermissionRequest`/`Elicitation` carry no `agent_id` field today, so
//! `pending_tool_use_id` is only ever set on the *top-level* tracked
//! session, never a subagent's. But the tool-event handler routes to a
//! *subagent* record whenever the event itself carries `agent_id` — so a
//! subagent's own permission-gated tool call must also clear the top-level
//! record explicitly, or the top-level session gets stuck in `NeedsYou`
//! forever (a real, confirmed bug in an earlier revision). See the
//! tool-event match arm's comment for the fix and its exact assumption; that
//! assumption breaks if a future Claude Code version adds `agent_id` to
//! `PermissionRequest`/`Elicitation`.
//!
//! `PermissionRequest.tool_use_id` is optional (`claude.md` R14): a real
//! captured payload for e.g. `AskUserQuestion` carries none
//! (`tasks/spikes/2026-09-08-question-tool-events.md`). This arm writes
//! whatever the event carries — `Some(id)` or `None` — straight into
//! `pending_tool_use_id`, never inventing a synthesized id. **Known
//! limitation:** when this uncorrelated event follows a *different*,
//! already-correlated pending wait on the same top-level session (e.g. an
//! `AskUserQuestion` `PreToolUse` that has already set `pending_tool_use_id`
//! via `HUMAN_ANSWER_TOOL_NAMES`), this unconditional write clears that
//! correlation to `None` even though the two are unrelated waits. Observed
//! sequences resolve correctly regardless, because every event that
//! transitions attention back to `Running` without going through
//! `clear_pending_tool_use`'s match (`PreToolUse`, `PostToolUse`,
//! `PostToolUseFailure` all call `start_running` unconditionally) still
//! lands on the right end state; the gap is narrower — a *denial* event
//! (`PermissionDenied`, which still requires `tool_use_id` and relies solely
//! on `clear_pending_tool_use`'s match to leave `NeedsYou`) arriving after
//! this overwrite would no longer match and would leave the session stuck
//! showing `NeedsYou`. Not observed in the captured session
//! (`AskUserQuestion` cancellation/failure was not captured); flagged here,
//! not fixed, since fixing it is a state-machine design change beyond this
//! decoder-correction task's scope.
//!
//! **`Notification` attention mapping.** `notification_type` (`Option<
//! String>`) drives attention for the three sub-types Claude documents as
//! attention-worthy (R13, widened 2026-09-07 — see `snapshot::NeedsKind`):
//! `Some("idle_prompt")` maps to `NeedsYou { kind: Nudge, .. }` and also
//! clears `turn_started` to `None`, mirroring `Stop`'s own "turn is over"
//! bookkeeping so a later tool event doesn't resurrect a stale start time.
//! `Some("permission_prompt")` maps to `NeedsYou { kind: Permission, .. }`
//! and `Some("agent_needs_input")` maps to `NeedsYou { kind: Question, .. }`
//! — both leave `turn_started` untouched — unlike `idle_prompt`, the turn
//! may still be running with a subprocess waiting on the user. For
//! `permission_prompt`/`agent_needs_input`, `final_assistant_text` is filled
//! from this event's own `notification_message` **only when it is currently
//! `None`** — `PermissionRequest`'s own unconditionally-written "allow: X"
//! text always wins over this plainer fallback, regardless of which event
//! arrives first (both are confirmed to fire together for a real permission
//! prompt). Any other `notification_type` value (`None`, or a sub-type not
//! in this list) changes nothing but `last_updated`. A `Notification`-driven
//! `NeedsYou` has no dedicated clearing event — it carries no `tool_use_id`
//! to correlate a clear against, unlike `PermissionRequest`/`Elicitation` —
//! so it relies on the next event that unconditionally sets attention (any
//! `UserPromptSubmit` or tool event) or on `Stop`; this is intentional, not
//! a gap to fix here. **Known limitation** (see `DESIGN.md`'s "Assumptions
//! And Fallbacks"): if the only event ever observed for a pending
//! permission prompt is `Notification`, and the user then rejects or aborts
//! it and no further event of any kind arrives for that session, that
//! pending state stays in adapter memory indefinitely — nothing left ever
//! clears it. That persistence is adapter-internal and invisible: it can
//! never keep the session's tile on screen, because screen presence is
//! core-owned and `W`-bounded (`overview.md` R3.4) — a long-quiet session
//! demotes to idle context regardless of what this adapter still holds.
//! Closing the underlying retention is the adapter-side staleness/expiry
//! domain `claude.md` R17 defers, not a bug in this mapping. `wire_title`
//! and `files_touched` have
//! no evidence-backed source field (R14) and stay `None`/empty for every
//! event.
//!
//! **`Stop` attention mapping.** A subagent `Stop` (`agent_id: Some(_)`)
//! sets `Idle`, not `NeedsYou`: a finished subagent does not need anyone —
//! it is superseded by its own `SubagentStop` tombstone shortly after, and
//! until then should read as done, not blocking. The top-level case
//! (`agent_id: None`) sets `NeedsYou { kind: Question, .. }` when
//! `looks_like_question(last_assistant_message)`, else `NeedsYou {
//! kind: Nudge, .. }` — Claude's `Stop` carries only text, the same as
//! OpenCode's own turn-end signal, so the same shared, text-based heuristic
//! (`crate::text::looks_like_question`) applies to both.
//!
//! CONTRACT: ClaudeLifecycleState (`docs/specs/dashboard/claude.md`
//! R13-R14; `crates/dashboard/src/claude/DESIGN.md`)
//!
//! GUARANTEES:
//!   - Every session identity is `HarnessKind("claude")`. Every event that
//!     is not `SubagentStop`/`SessionEnd` emits exactly one complete
//!     snapshot for the session it targets (top-level, or a subagent when
//!     `agent_id` is present); `SubagentStop`/`SessionEnd` each emit exactly
//!     one `Gone` and remove the targeted session — including for a native
//!     id/agent id this state has never seen.
//!   - `created_at` is a tracked session's first accepted event's local
//!     receipt time; later events preserve it. `last_updated` is always the
//!     current event's own local receipt time.
//!   - A tracked session's `pending_tool_use_id` clears on any event whose
//!     own `tool_use_id` matches it, regardless of event kind (R14); the
//!     same match also clears `final_assistant_text` (T02 finding 4).
//!   - `current_action`/`recent_actions` (`snapshot.rs`'s invariants: never
//!     a raw tool name, never duplicated between the two) are updated only
//!     by `PreToolUse`, via `action_line::render_action_line` (T02
//!     finding 2) — `PostToolUse`/`PostToolUseFailure` never touch either.
//!   - Project identity resolves through the shared
//!     [`ProjectIdentityCache`]; an unresolvable cwd degrades to the documented
//!     uncanonicalized identity fallback and processing continues.
//!
//! EXPECTS:
//!   - A validated `hook`-produced envelope (protocol version 1, in receipt
//!     order). The adapter loop guarantees this before calling
//!     [`ClaudeState::process`].
//!
//! FAILURE BEHAVIOR:
//!   - A cwd that cannot be resolved degrades one snapshot to the documented
//!     uncanonicalized project identity (FALLBACK-OK, see
//!     `opencode/reconcile.rs`'s identical call site) and never stops the
//!     adapter or other sessions.
//!
//! DOES NOT:
//!   - Read transcripts, infer unobserved events, log or retain raw wire
//!     values, or implement expiry/removal — final staleness policy is
//!     deferred (see `claude.md` R17).

use std::collections::{HashMap, VecDeque};
use std::path::Path;

use crate::adapter::SessionEvent;
use crate::project_identity::{DirResolver, GitDirResolver, ProjectIdentityCache};
use crate::snapshot::{
    AttentionState, NeedsKind, ProjectId, SessionId, SessionSnapshot, Timestamp,
};
use crate::text::looks_like_question;

use super::action_line;
use super::hook::{ClaudeEvent, ClaudeIpcEnvelope, SessionStartSource};
use super::KIND;

/// Bound on the recent-actions ring (`claude.md` R14; mirrors the pattern in
/// `opencode/session_state.rs`'s `RECENT_ACTIONS_CAP`). Holds rendered
/// action lines (`action_line::render_action_line`), the same as
/// OpenCode's own ring — not bare tool names (T02, finding 2).
const RECENT_ACTIONS_CAP: usize = 5;

/// Claude Code tools that hand the whole turn to a human directly and
/// cannot finish without a human answer. The captured `AskUserQuestion` flow
/// also emits a no-ID `PermissionRequest` and generic notification; its
/// `PreToolUse`/`PostToolUse` pair remains the exact ID-correlated lifecycle.
/// `AskUserQuestion` is the only instance
/// known as of 2026-09-07 — this list reflects what this project has
/// directly observed or reasoned through, not an audit of Claude Code's
/// full tool set; a future tool found to have the same shape belongs
/// here, not a new `PreToolUse` match arm.
const HUMAN_ANSWER_TOOL_NAMES: &[&str] = &["AskUserQuestion"];

/// What the adapter remembers about one live Claude session — top-level or
/// subagent alike. Enough to rebuild a complete [`SessionSnapshot`] on every
/// event without re-deriving anything from a prior wire value this module
/// does not retain.
struct ClaudeTrackedSession {
    project_id: ProjectId,
    created_at: Timestamp,
    /// The current turn's start basis, reused by tool events when present.
    turn_started: Option<Timestamp>,
    /// The latest needs-you transition and its `NeedsKind`. Attention is
    /// projected from this fact and `turn_started` at snapshot receipt time.
    turn_ended: Option<(Timestamp, NeedsKind)>,
    /// Receipt of the current Idle projection, retained across no-op and
    /// preserved-projection paths.
    idle_since: Option<Timestamp>,
    current_action: Option<String>,
    recent_actions: VecDeque<String>,
    last_user_prompt: Option<String>,
    final_assistant_text: Option<String>,
    /// `None` for a top-level session; `Some(parent)` for a subagent.
    parent_id: Option<SessionId>,
    /// The `tool_use_id` of an outstanding `PermissionRequest`/`Elicitation`
    /// this session is waiting on, if any. Cleared by
    /// [`clear_pending_tool_use`] the moment any event carrying the same
    /// `tool_use_id` arrives (`claude.md` R14's generic exit-path rule).
    pending_tool_use_id: Option<String>,
}

/// The adapter's in-memory Claude session state. Generic over
/// [`DirResolver`] so unit tests stay fixture-only and never spawn `git`;
/// production uses the default [`GitDirResolver`].
pub(crate) struct ClaudeState<R: DirResolver = GitDirResolver> {
    sessions: HashMap<SessionId, ClaudeTrackedSession>,
    project_cache: ProjectIdentityCache<R>,
}

impl<R: DirResolver> ClaudeState<R> {
    pub(crate) fn new(resolver: R) -> Self {
        Self {
            sessions: HashMap::new(),
            project_cache: ProjectIdentityCache::new(resolver),
        }
    }

    /// Processes one validated `hook`-produced envelope in receipt order and
    /// returns the provider-neutral events it produces.
    pub(crate) fn process(&mut self, envelope: &ClaudeIpcEnvelope) -> Vec<SessionEvent> {
        let receipt =
            Timestamp::from_epoch_millis(envelope.record.received_at.epoch_millis() as i64);
        let cwd = envelope.record.cwd.as_str();
        let top_id = SessionId::new(KIND, envelope.record.session_id.clone());

        match &envelope.record.event {
            ClaudeEvent::SessionStart { source, .. } => {
                let was_tracked = self.sessions.contains_key(&top_id);
                self.ensure_tracked(&top_id, cwd, receipt, None);
                let tracked = self.sessions.get_mut(&top_id).expect("just ensured");
                if !was_tracked
                    || !matches!(
                        source,
                        Some(SessionStartSource::Resume | SessionStartSource::Compact)
                    )
                {
                    tracked.turn_started = None;
                    tracked.turn_ended = None;
                    tracked.idle_since = Some(receipt);
                    tracked.pending_tool_use_id = None;
                }
                snapshot_event(&top_id, tracked, receipt)
            }
            ClaudeEvent::UserPromptSubmit { prompt } => {
                self.ensure_tracked(&top_id, cwd, receipt, None);
                let tracked = self.sessions.get_mut(&top_id).expect("just ensured");
                tracked.turn_started = Some(receipt);
                tracked.turn_ended = None;
                tracked.idle_since = None;
                tracked.pending_tool_use_id = None;
                tracked.last_user_prompt = Some(prompt.clone());
                // A new turn's stale "previous answer" (finding 4, item 6)
                // must not persist into whatever NeedsYou state this new
                // turn eventually reaches.
                tracked.final_assistant_text = None;
                snapshot_event(&top_id, tracked, receipt)
            }
            // Split from PostToolUse/PostToolUseFailure below (finding 2,
            // item 4): only PreToolUse updates current_action/recent_actions
            // — PostToolUse/PostToolUseFailure share everything else
            // (routing, the generic exit-path clear, forcing attention back
            // to Running) but must not touch either field.
            ClaudeEvent::PreToolUse {
                tool_name,
                tool_use_id,
                tool_input,
                agent_id,
                ..
            } => {
                let target = target_of(&top_id, agent_id.as_deref());
                let parent = parent_of(&top_id, agent_id.as_deref());
                self.ensure_tracked(&target, cwd, receipt, parent);

                // BUG FIX: PermissionRequest/Elicitation carry no agent_id
                // field (see the comment on those arms below), so
                // pending_tool_use_id can only ever be set on the TOP-LEVEL
                // tracked session, never on a subagent's. When this tool
                // event itself carries agent_id, `target` is a *subagent*
                // record, distinct from `top_id` — clearing only there would
                // never match a pending flag that lives on `top_id`, and a
                // subagent's permission-gated tool call would leave the
                // top-level session stuck in NeedsYou forever. Clear the
                // top-level record too whenever it differs from `target`.
                //
                // IMPORTANT: this is only correct because
                // PermissionRequest/Elicitation have no agent_id field
                // *today* — a fact about Claude Code's hook schema, not
                // something the type system enforces. If a future Claude
                // Code version adds agent_id to either event, this fix needs
                // revisiting: pending_tool_use_id could then land on a
                // subagent record instead, and clearing would need to target
                // whichever record it actually landed on, not unconditionally
                // top_id.
                if target != top_id {
                    if let Some(top_tracked) = self.sessions.get_mut(&top_id) {
                        clear_pending_tool_use(top_tracked, &envelope.record.event, receipt);
                    }
                }

                let tracked = self.sessions.get_mut(&target).expect("just ensured");
                clear_pending_tool_use(tracked, &envelope.record.event, receipt);
                if HUMAN_ANSWER_TOOL_NAMES.contains(&tool_name.as_str()) {
                    // Mirrors the PermissionRequest/Elicitation pattern: this tool_use_id
                    // becomes the pending marker, and the existing generic exit path
                    // (clear_pending_tool_use, called just above) clears it the moment
                    // any event carrying the same tool_use_id arrives — ordinarily this
                    // tool's own PostToolUse once the human answers. No new clearing
                    // logic needed. Unlike PermissionRequest/Elicitation, PreToolUse
                    // already carries agent_id and is already routed to the correct
                    // top-level-or-subagent `target` above, so there is no equivalent of
                    // their "subagent event, top-level-only pending field" workaround to
                    // repeat here.
                    tracked.pending_tool_use_id = Some(tool_use_id.clone());
                    tracked.turn_ended = Some((receipt, NeedsKind::Question));
                    tracked.idle_since = None;
                    // Don't let a stale answered permission/question's leftover text
                    // resurface next to this new badge (same discipline as
                    // clear_pending_tool_use's own final_assistant_text clearing).
                    tracked.final_assistant_text = None;
                } else {
                    start_running(tracked, receipt);
                }
                // Only PreToolUse advances the ring/current-action pair, and
                // only with the *previous* call's rendered line, never the
                // bare tool name (finding 2, item 4): pushing the value this
                // call is about to replace, not the value it is setting,
                // is what keeps recent_actions from ever containing the
                // current current_action (snapshot.rs's own invariant).
                let line = action_line::render_action_line(tool_name, tool_input);
                if let Some(previous) = tracked.current_action.take() {
                    push_recent_action(&mut tracked.recent_actions, previous);
                }
                tracked.current_action = Some(line);
                snapshot_event(&target, tracked, receipt)
            }
            ClaudeEvent::PostToolUse { agent_id, .. }
            | ClaudeEvent::PostToolUseFailure { agent_id, .. } => {
                let target = target_of(&top_id, agent_id.as_deref());
                let parent = parent_of(&top_id, agent_id.as_deref());
                self.ensure_tracked(&target, cwd, receipt, parent);

                // Same top-level-pending-clear fix as PreToolUse above — see
                // its comment for the full rationale.
                if target != top_id {
                    if let Some(top_tracked) = self.sessions.get_mut(&top_id) {
                        clear_pending_tool_use(top_tracked, &envelope.record.event, receipt);
                    }
                }

                let tracked = self.sessions.get_mut(&target).expect("just ensured");
                clear_pending_tool_use(tracked, &envelope.record.event, receipt);
                start_running(tracked, receipt);
                // Deliberately does not touch current_action/recent_actions
                // (finding 2, item 4) — PreToolUse alone owns that pair.
                snapshot_event(&target, tracked, receipt)
            }
            // NOTE: PermissionRequest/Elicitation have no agent_id field
            // today, so they always ensure/mutate top_id (never a subagent
            // target) and pending_tool_use_id is only ever set here, on the
            // top-level record. The tool-event arm above has a targeted
            // fix that depends on this being true — see its comment. If
            // agent_id is ever added to this event, that fix (and this one)
            // need revisiting together.
            ClaudeEvent::PermissionRequest {
                tool_name,
                tool_use_id,
                tool_input,
                ..
            } => {
                self.ensure_tracked(&top_id, cwd, receipt, None);
                let tracked = self.sessions.get_mut(&top_id).expect("just ensured");
                clear_pending_tool_use(tracked, &envelope.record.event, receipt);
                // tool_use_id is optional (`claude.md` R14): a real
                // PermissionRequest for e.g. AskUserQuestion carries none
                // (`tasks/spikes/2026-09-08-question-tool-events.md`). No
                // synthesized id — an absent id is stored as None, same as
                // the event itself carries.
                tracked.pending_tool_use_id = tool_use_id.clone();
                tracked.turn_ended = Some((receipt, NeedsKind::Permission));
                tracked.idle_since = None;
                // Finding 4, item 7: the Permission tile shows what is
                // being asked for, reusing finding 2's own object
                // extraction. Unconditional write — this is the most
                // detailed available text and must always win, even if a
                // Notification{permission_prompt} for the same prompt
                // already set (or later sets) final_assistant_text from its
                // own, less detailed notification_message (see the
                // Notification arm's directionality comment below).
                tracked.final_assistant_text =
                    Some(action_line::render_permission_text(tool_name, tool_input));
                snapshot_event(&top_id, tracked, receipt)
            }
            ClaudeEvent::PermissionDenied { .. } => {
                // Beyond the generic exit-path clear (module doc comment),
                // clear_pending_tool_use itself now also clears
                // final_assistant_text on a matching tool_use_id (finding 4,
                // item 9) — see its own doc comment for why.
                self.ensure_tracked(&top_id, cwd, receipt, None);
                let tracked = self.sessions.get_mut(&top_id).expect("just ensured");
                clear_pending_tool_use(tracked, &envelope.record.event, receipt);
                snapshot_event(&top_id, tracked, receipt)
            }
            // NOTE: same as PermissionRequest above — Elicitation has no
            // agent_id field today, so pending_tool_use_id only ever lands
            // on the top-level record. See the tool-event arm's comment.
            ClaudeEvent::Elicitation {
                tool_use_id,
                elicitation_request,
                ..
            } => {
                self.ensure_tracked(&top_id, cwd, receipt, None);
                let tracked = self.sessions.get_mut(&top_id).expect("just ensured");
                clear_pending_tool_use(tracked, &envelope.record.event, receipt);
                tracked.pending_tool_use_id = Some(tool_use_id.clone());
                tracked.turn_ended = Some((receipt, NeedsKind::Question));
                tracked.idle_since = None;
                // Finding 4, item 8: already natural-language request text,
                // no extraction needed.
                tracked.final_assistant_text = Some(elicitation_request.clone());
                snapshot_event(&top_id, tracked, receipt)
            }
            ClaudeEvent::ElicitationResult { .. } => {
                // Mirrors PermissionDenied: only the generic exit-path clear
                // applies (which also clears final_assistant_text on a
                // match — see clear_pending_tool_use's doc comment).
                self.ensure_tracked(&top_id, cwd, receipt, None);
                let tracked = self.sessions.get_mut(&top_id).expect("just ensured");
                clear_pending_tool_use(tracked, &envelope.record.event, receipt);
                snapshot_event(&top_id, tracked, receipt)
            }
            ClaudeEvent::Notification {
                notification_type,
                notification_message,
                ..
            } => {
                // See the module doc comment's "Notification attention
                // mapping" for the full rationale, incl. why idle_prompt
                // alone clears turn_started.
                self.ensure_tracked(&top_id, cwd, receipt, None);
                let tracked = self.sessions.get_mut(&top_id).expect("just ensured");
                match notification_type.as_deref() {
                    Some("idle_prompt") => {
                        tracked.turn_started = None;
                        tracked.turn_ended = Some((receipt, NeedsKind::Nudge));
                        tracked.idle_since = None;
                    }
                    Some("permission_prompt") => {
                        tracked.turn_ended = Some((receipt, NeedsKind::Permission));
                        tracked.idle_since = None;
                        // Directionality rule: PermissionRequest's own
                        // "allow: X" text (set unconditionally, see that
                        // arm) always wins over this event's plainer
                        // notification_message, regardless of which event
                        // arrives first — so this only fills the text when
                        // nothing is set yet. Without this, a
                        // Notification-only permission prompt (no
                        // PermissionRequest observed) would otherwise show
                        // a blank tile body.
                        if tracked.final_assistant_text.is_none() {
                            tracked.final_assistant_text = Some(notification_message.clone());
                        }
                    }
                    Some("agent_needs_input") => {
                        tracked.turn_ended = Some((receipt, NeedsKind::Question));
                        tracked.idle_since = None;
                        // Same directionality rule as permission_prompt
                        // above, though agent_needs_input has no
                        // PermissionRequest counterpart to defer to today.
                        if tracked.final_assistant_text.is_none() {
                            tracked.final_assistant_text = Some(notification_message.clone());
                        }
                    }
                    _ => {
                        // Any other value (None, or an unrecognized
                        // sub-type): only last_updated (via `receipt`
                        // below) advances.
                    }
                }
                snapshot_event(&top_id, tracked, receipt)
            }
            ClaudeEvent::Stop {
                last_assistant_message,
                agent_id,
                ..
            } => {
                let target = target_of(&top_id, agent_id.as_deref());
                let parent = parent_of(&top_id, agent_id.as_deref());
                self.ensure_tracked(&target, cwd, receipt, parent);
                let tracked = self.sessions.get_mut(&target).expect("just ensured");
                // See the module doc comment's "Stop attention mapping": a
                // subagent Stop settles to Idle (superseded by its own
                // SubagentStop shortly after), only the top-level case gets
                // the question-glyph heuristic.
                tracked.turn_ended = agent_id.is_none().then(|| {
                    let kind = if looks_like_question(last_assistant_message) {
                        NeedsKind::Question
                    } else {
                        NeedsKind::Nudge
                    };
                    (receipt, kind)
                });
                tracked.final_assistant_text = Some(last_assistant_message.clone());
                tracked.turn_started = None;
                tracked.idle_since = if agent_id.is_some() {
                    Some(receipt)
                } else {
                    None
                };
                snapshot_event(&target, tracked, receipt)
            }
            ClaudeEvent::StopFailure { .. } => {
                self.ensure_tracked(&top_id, cwd, receipt, None);
                let tracked = self.sessions.get_mut(&top_id).expect("just ensured");
                tracked.turn_ended = Some((receipt, NeedsKind::Nudge));
                tracked.idle_since = None;
                snapshot_event(&top_id, tracked, receipt)
            }
            ClaudeEvent::SubagentStart {
                agent_id,
                agent_prompt,
                ..
            } => {
                let target = target_of(&top_id, Some(agent_id.as_str()));
                self.ensure_tracked(&target, cwd, receipt, Some(top_id.clone()));
                let tracked = self.sessions.get_mut(&target).expect("just ensured");
                tracked.turn_started = Some(receipt);
                tracked.turn_ended = None;
                tracked.idle_since = None;
                tracked.pending_tool_use_id = None;
                tracked.last_user_prompt = Some(agent_prompt.clone());
                snapshot_event(&target, tracked, receipt)
            }
            ClaudeEvent::SubagentStop { agent_id, .. } => {
                let target = target_of(&top_id, Some(agent_id.as_str()));
                self.sessions.remove(&target);
                vec![SessionEvent::Gone(target)]
            }
            ClaudeEvent::SessionEnd { .. } => {
                self.sessions.remove(&top_id);
                vec![SessionEvent::Gone(top_id)]
            }
        }
    }

    /// Creates the tracked session at `session_id` if absent — preserving
    /// `created_at` when it is already tracked (`SessionStart`'s pattern,
    /// reused for every event that can be a session's first observation,
    /// including a subagent tool event that arrives before `SubagentStart`).
    /// A subagent's project identity is shared from its parent when the
    /// parent is already tracked; otherwise it is resolved independently
    /// from `cwd`, since event ordering is not guaranteed (R17).
    fn ensure_tracked(
        &mut self,
        session_id: &SessionId,
        cwd: &str,
        receipt: Timestamp,
        parent_id: Option<SessionId>,
    ) {
        if self.sessions.contains_key(session_id) {
            return;
        }
        let project_id = match parent_id
            .as_ref()
            .and_then(|parent| self.sessions.get(parent))
        {
            Some(parent_tracked) => parent_tracked.project_id.clone(),
            None => resolve_project_id(&mut self.project_cache, session_id, cwd),
        };
        self.sessions.insert(
            session_id.clone(),
            ClaudeTrackedSession {
                project_id,
                created_at: receipt,
                turn_started: None,
                turn_ended: None,
                idle_since: Some(receipt),
                current_action: None,
                recent_actions: VecDeque::new(),
                last_user_prompt: None,
                final_assistant_text: None,
                parent_id,
                pending_tool_use_id: None,
            },
        );
    }
}

/// R14's generic exit-path rule: if `event` carries a `tool_use_id`
/// (`ClaudeEvent::tool_use_id`) that matches `tracked`'s outstanding
/// `pending_tool_use_id`, the pending state and needs-you fact clear and the
/// turn becomes Running — *before* `event`'s own specific mapping runs, so the same
/// event can also carry its own effect (e.g. `PostToolUse` also sets
/// `current_action`). Never assumes which specific event kind clears a given
/// pending state: a mismatched or absent `tool_use_id` is a no-op here.
///
/// **Also clears `final_assistant_text` on the same match** (finding 4, item
/// 9, `tasks/2026-09-05-claude-dashboard-fable-fixes/contracts/
/// T02-tile-content-correctness.md`): `PermissionRequest`/`Elicitation` set
/// `final_assistant_text` to a synthesized "allow: X" / request string
/// (items 7-8) so the Question tile shows what's being asked for. Once this
/// function's match fires — whichever event caused it, `PermissionDenied`,
/// `ElicitationResult`, `PostToolUse`, or `PostToolUseFailure` — that text
/// describes a question that has already been answered, and attention has
/// already moved back to `Running` (whose own tile block list never shows
/// `final_assistant_text`, so the stale text is briefly invisible). Left
/// alone, it would survive in tracked state and resurface if this session
/// later reaches an `Idle`/`NeedsYou(plain)` tile with no intervening
/// `Stop`/`UserPromptSubmit` to overwrite it — the same class of bug item 6
/// fixes for `UserPromptSubmit`, just reachable from every event kind this
/// generic rule already covers, not only the two `PermissionDenied`/
/// `ElicitationResult` arms that (before this fix) were the only ones
/// thought to need it. Clearing only on an actual match — never
/// unconditionally in a calling arm — is deliberate: a mismatched
/// `tool_use_id` means an unrelated event arrived while a different
/// permission is still genuinely pending, and that pending question's text
/// must not be wiped by it (see `mismatched_tool_use_id_does_not_clear_the_
/// pending_permission` in this module's tests).
fn clear_pending_tool_use(
    tracked: &mut ClaudeTrackedSession,
    event: &ClaudeEvent,
    receipt: Timestamp,
) {
    if let Some(tool_use_id) = event.tool_use_id() {
        if tracked.pending_tool_use_id.as_deref() == Some(tool_use_id) {
            tracked.pending_tool_use_id = None;
            start_running(tracked, receipt);
            tracked.final_assistant_text = None;
        }
    }
}

/// Establishes a Running transition without replacing an existing turn basis.
fn start_running(tracked: &mut ClaudeTrackedSession, receipt: Timestamp) {
    if tracked.turn_started.is_none() {
        tracked.turn_started = Some(receipt);
    }
    tracked.turn_ended = None;
    tracked.idle_since = None;
}

/// The subagent-or-top-level session id a tool/`Stop` event targets
/// (`claude.md` R14: presence of `agent_id` routes to the subagent).
fn target_of(top_id: &SessionId, agent_id: Option<&str>) -> SessionId {
    match agent_id {
        Some(id) => SessionId::new(KIND, format!("{}:{}", top_id.native_id, id)),
        None => top_id.clone(),
    }
}

/// The `parent_id` a tool/`Stop` event's targeted session should carry:
/// `Some(top)` when it targets a subagent, `None` for the top-level session
/// itself.
fn parent_of(top_id: &SessionId, agent_id: Option<&str>) -> Option<SessionId> {
    agent_id.map(|_| top_id.clone())
}

/// Pushes `action` onto the bounded recent-actions ring, dropping the oldest
/// entry once at capacity (mirrors `opencode/session_state.rs`'s pattern).
fn push_recent_action(ring: &mut VecDeque<String>, action: String) {
    if ring.len() == RECENT_ACTIONS_CAP {
        ring.pop_front();
    }
    ring.push_back(action);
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
            // degraded path (`opencode/reconcile.rs::resolve_project_id`) and
            // the design's Failure Domains. Canonicalization requires the
            // directory to exist and resolves via `git`; either can fail for a
            // session whose directory vanished or is momentarily unreadable.
            // Crashing the whole adapter — and every other tracked session with
            // it — over one session's bad cwd would violate the release bar's
            // "other sessions must render correctly" concern far worse than
            // showing this one session under a degraded, uncanonicalized
            // project identity until its directory is healthy again.
            ProjectId::from_uncanonicalized(Path::new(cwd))
        }
    }
}

/// Builds the complete provider-neutral snapshot event for one tracked
/// session. `wire_title` and `files_touched` have no evidence-backed source
/// field (`claude.md` R14) and stay `None`/empty.
fn snapshot_event(
    session_id: &SessionId,
    tracked: &ClaudeTrackedSession,
    last_updated: Timestamp,
) -> Vec<SessionEvent> {
    let snapshot = SessionSnapshot {
        session_id: session_id.clone(),
        project_id: tracked.project_id.clone(),
        parent_id: tracked.parent_id.clone(),
        attention: project_attention(tracked, last_updated),
        current_action: tracked.current_action.clone(),
        wire_title: None,
        final_assistant_text: tracked.final_assistant_text.clone(),
        last_user_prompt: tracked.last_user_prompt.clone(),
        files_touched: Vec::new(),
        recent_actions: tracked.recent_actions.iter().cloned().collect(),
        created_at: tracked.created_at,
        last_updated,
    };
    vec![SessionEvent::Snapshot(Box::new(snapshot))]
}

fn project_attention(tracked: &ClaudeTrackedSession, receipt: Timestamp) -> AttentionState {
    if let Some((turn_ended, kind)) = tracked.turn_ended {
        AttentionState::NeedsYou { kind, turn_ended }
    } else if let Some(turn_started) = tracked.turn_started {
        AttentionState::Running { turn_started }
    } else {
        AttentionState::Idle {
            last_update: tracked.idle_since.unwrap_or(receipt),
        }
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
