//! The ephemeral, id-correlated admission lane for opencode's permission
//! gates (`permission.asked`/`permission.replied`) — one instance per native
//! opencode session, embedded on that session's `SessionFence`.
//!
//! `tasks/2026-09-09-opencode-permission-detection.design.md` §7,
//! "Candidate 2 — two admission lanes, one dispatcher": opencode's wire
//! protocol splits into a durable/sequenced family (ordering matters, dedup
//! is seq-based — `SessionFence`'s existing job) and this ephemeral/
//! id-correlated family (ordering across *different* gates doesn't matter,
//! dedup is domain-id-based, and the two events carry no `durable` envelope
//! at all). This type owns exactly the second family for one session; it
//! never references `SessionFence`'s sequencing fields and `SessionFence`
//! never reaches into this type's internals beyond holding it as a field.
//!
//! CONTRACT: OpenCode PermissionLane (design §7)
//!
//! GUARANTEES:
//!   - Tracks exactly the set of gate ids opened and not yet retired for one
//!     native session.
//!   - Emits `Opened(correlation)` only on the empty->non-empty transition;
//!     `correlation` becomes the episode's asserted correlation and stays
//!     fixed for the whole episode regardless of which individual gate
//!     later closes it. Emits `Retired(correlation)` only on the
//!     non-empty->empty transition, always using the episode's asserted
//!     correlation.
//!   - A second concurrent gate opening or closing while the set stays
//!     non-empty is `Tracked`/no-op-with-state-change — never re-emits
//!     `Opened` and never emits `Retired` early.
//!   - Duplicate `asked` for an already-tracked id, and `replied` for an
//!     untracked or already-retired id, are `NoOp` — never a panic. The
//!     latter is opencode's own documented sibling-gate auto-resolution
//!     shape, confirmed live during the design's investigation.
//!   - A reconcile response is applied only if the caller's captured
//!     generation is still current; otherwise the whole response is
//!     discarded (`Stale`) and `reconcile_wanted` is set. Every accepted
//!     reconcile completion advances that same generation, including a no-op
//!     current response or transport outcome, so overlapping REST permission
//!     writers cannot later apply from the same baseline.
//!   - Cap behavior is drop-new: a newly-observed gate id beyond
//!     [`MAX_PENDING_PERMISSIONS_PER_SESSION`] is not tracked. Evicting an
//!     existing tracked id is never done — that risks a false `Retired`,
//!     the dangerous direction (a session that still has a pending gate
//!     must never look clear).
//!
//! EXPECTS:
//!   - Called only with a gate id/correlation already extracted and
//!     validated by the caller's wire parsing — this type never sees
//!     `serde_json::Value` (design's testability test: pure data in, pure
//!     data out, no HTTP, no tokio, no real clock).
//!   - The caller computes `correlation` once per gate, using the same rule
//!     every time, so the same gate always presents the same correlation
//!     candidate. The rule is **always the gate's own `per_id`, never
//!     `source.id`** — `source.id` (a tool-call id) was tried first but
//!     ruled out live: it collides with `session_state/machine.rs`'s
//!     pre-existing `on_tool_finished` auto-clear (built for Claude's 1:1
//!     tool-to-wait model), which cleared a concurrent permission gate's
//!     badge early while a sibling gate was still genuinely pending. See
//!     `mapper.rs::permission_correlation`'s doc for the full reasoning.
//!
//! FAILURE BEHAVIOR:
//!   - See the reconciliation-outcome methods below for the failure/bound
//!     handling, which is deliberately not folded into the ordinary
//!     asked/replied/turn-ended methods above.
//!
//! DOES NOT:
//!   - Decide tile visuals, persist anything to disk, or know Claude exists.
//!   - Scope turn-error retirement by `messageID` in v1 (design §8 — a
//!     tracked assumption: one active turn per opencode session at a time).
//!   - Perform any logging itself — every accept/drop decision this type
//!     returns is logged by its caller (`mapper.rs`), which already owns
//!     every other drop record in the interpretation path.

use crate::session_state::events::ToolId;
use std::collections::HashSet;

/// Mirrors `mapper.rs`'s `MAX_TOOL_NAME_FRAGMENTS_PER_SESSION` pattern: a
/// per-session bound so an abandoned session that churns through gates
/// without ever resolving them cannot grow this table unboundedly.
pub(crate) const MAX_PENDING_PERMISSIONS_PER_SESSION: usize = 256;

/// Consecutive periodically paced `TransportFailed` reconciliation results before
/// the pending set is cleared defensively (design §7's reconciliation
/// contract: "bounded, not indefinite"). Self-healing — any further live
/// `permission.asked` re-asserts the badge normally.
pub(crate) const PERMISSION_RECONCILE_FAILURE_BOUND: u32 = 3;

/// One gate discovered by a REST reconcile response: its opencode id and its
/// already-computed correlation candidate (same `per_id` rule the SSE path
/// uses — see `mapper.rs::permission_correlation`'s doc).
#[derive(Debug, Clone)]
pub(crate) struct PermissionGate {
    pub(crate) id: String,
    pub(crate) correlation: String,
}

/// The result of one `asked`/`replied`/`turn_ended`/reconcile-apply input.
/// Every variant is a distinct, named decision the caller logs — "every
/// accept/drop decision is logged" (design §7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PermissionDecision {
    /// The episode's empty -> non-empty transition. Carries the episode's
    /// newly asserted correlation.
    Opened(ToolId),
    /// The episode's non-empty -> empty transition. Carries the episode's
    /// (pre-existing) asserted correlation.
    Retired(ToolId),
    /// State changed (a gate was added or removed) but no episode boundary
    /// was crossed — the set was, and remains, non-empty.
    Tracked,
    /// No state change: a duplicate `asked`, a `replied`/turn-ended/
    /// reconcile-failure-bound check against an already-empty set.
    NoOp,
    /// Drop-new: the table was already at
    /// [`MAX_PENDING_PERMISSIONS_PER_SESSION`]; this gate id was not
    /// tracked.
    Capped,
}

/// The outcome of applying a reconcile response against a captured
/// generation (design §7's race-closing contract).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PermissionReconcileOutcome {
    /// A local mutation (asked/replied/turn-error/another reconcile) landed
    /// after this fetch was issued; the response is discarded whole, never
    /// partially merged.
    Stale,
    /// Applied. `capped` is `true` when the discovered gate list exceeded
    /// the per-session bound and the excess was dropped-new.
    Applied {
        decision: PermissionDecision,
        capped: bool,
    },
}

/// One native opencode session's permission-gate tracking. See the module
/// CONTRACT above.
#[derive(Debug, Default, Clone)]
pub(crate) struct PermissionLane {
    pending: HashSet<String>,
    generation: u64,
    asserted_correlation: Option<ToolId>,
    consecutive_failures: u32,
    reconcile_wanted: bool,
}

impl PermissionLane {
    /// The generation a caller must capture at reconcile-fetch-issue time
    /// and pass back to [`Self::apply_reconcile`].
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether a stale-discarded reconcile (or a transport failure) left
    /// this session worth reconciling again at the very next eligible
    /// trigger, rather than waiting out a full periodic interval.
    ///
    /// Not read by any production caller today: both the independent
    /// permission backstop and `fetch_and_commit_detail` fetch the permission
    /// list unconditionally on every invocation (design §6/§8), which fully
    /// subsumes this flag's stated purpose. Kept because `PermissionLane`'s
    /// own contract still specifies it and its state machine is unit-tested
    /// directly; see this crate's `RestFailure::Malformed`/
    /// `MessageFetch::Failed` precedent for "not yet consumed, not
    /// deleted-on-purpose."
    #[allow(dead_code)]
    pub(crate) fn reconcile_wanted(&self) -> bool {
        self.reconcile_wanted
    }

    fn bump_generation(&mut self) {
        self.generation = self
            .generation
            .checked_add(1)
            .expect("OpenCode permission-lane generation exhausted");
    }

    /// `permission.asked`. `correlation` is the caller's already-computed
    /// `per_id` candidate for this gate (see `mapper.rs::permission_correlation`).
    pub(crate) fn on_asked(&mut self, id: &str, correlation: String) -> PermissionDecision {
        if self.pending.contains(id) {
            return PermissionDecision::NoOp;
        }
        if self.pending.len() >= MAX_PENDING_PERMISSIONS_PER_SESSION {
            return PermissionDecision::Capped;
        }
        self.pending.insert(id.to_string());
        self.bump_generation();
        if self.pending.len() == 1 {
            let correlation = ToolId::new(correlation);
            self.asserted_correlation = Some(correlation.clone());
            PermissionDecision::Opened(correlation)
        } else {
            PermissionDecision::Tracked
        }
    }

    /// `permission.replied`. An untracked or already-retired id is opencode's
    /// own documented sibling-gate auto-resolution shape — a no-op, not an
    /// error.
    pub(crate) fn on_replied(&mut self, id: &str) -> PermissionDecision {
        if !self.pending.remove(id) {
            return PermissionDecision::NoOp;
        }
        self.bump_generation();
        if self.pending.is_empty() {
            let correlation = self
                .asserted_correlation
                .take()
                .expect("non-empty->empty transition requires an asserted correlation");
            PermissionDecision::Retired(correlation)
        } else {
            PermissionDecision::Tracked
        }
    }

    /// A sequenced `TurnEnded{outcome: Failed | Interrupted}` retires every
    /// currently pending gate for this session (design §8's tracked
    /// assumption: one active turn per opencode session at a time — v1 does
    /// not scope this by `messageID`).
    pub(crate) fn on_turn_ended(&mut self) -> PermissionDecision {
        if self.pending.is_empty() {
            return PermissionDecision::NoOp;
        }
        self.pending.clear();
        self.bump_generation();
        let correlation = self
            .asserted_correlation
            .take()
            .expect("non-empty pending set requires an asserted correlation");
        PermissionDecision::Retired(correlation)
    }

    /// Applies a `Current` (200, possibly empty) reconcile response captured
    /// at `captured_generation`. Gates beyond the per-session cap are
    /// dropped-new, deterministically, by sorting on id first. The episode's
    /// asserted correlation for a fresh open is the lexicographically
    /// smallest correlation candidate among the (post-cap) discovered gates.
    pub(crate) fn apply_reconcile(
        &mut self,
        captured_generation: u64,
        mut gates: Vec<PermissionGate>,
    ) -> PermissionReconcileOutcome {
        if captured_generation != self.generation {
            self.reconcile_wanted = true;
            return PermissionReconcileOutcome::Stale;
        }
        self.bump_generation();
        self.consecutive_failures = 0;
        self.reconcile_wanted = false;

        gates.sort_by(|a, b| a.id.cmp(&b.id));
        let capped = gates.len() > MAX_PENDING_PERMISSIONS_PER_SESSION;
        gates.truncate(MAX_PENDING_PERMISSIONS_PER_SESSION);

        let new_pending: HashSet<String> = gates.iter().map(|gate| gate.id.clone()).collect();
        if new_pending == self.pending {
            return PermissionReconcileOutcome::Applied {
                decision: PermissionDecision::NoOp,
                capped,
            };
        }

        let was_empty = self.pending.is_empty();
        self.pending = new_pending;
        let now_empty = self.pending.is_empty();

        let decision = if was_empty && !now_empty {
            let correlation = gates
                .iter()
                .map(|gate| gate.correlation.clone())
                .min()
                .expect("non-empty new pending set has at least one discovered gate");
            let correlation = ToolId::new(correlation);
            self.asserted_correlation = Some(correlation.clone());
            PermissionDecision::Opened(correlation)
        } else if !was_empty && now_empty {
            let correlation = self
                .asserted_correlation
                .take()
                .expect("non-empty->empty transition requires an asserted correlation");
            PermissionDecision::Retired(correlation)
        } else {
            PermissionDecision::Tracked
        };
        PermissionReconcileOutcome::Applied { decision, capped }
    }

    /// A `TransportFailed` reconcile outcome. `periodic_paced` distinguishes
    /// the periodic permission loop's naturally rate-limited attempts (which
    /// count toward `bound`) from `fetch_and_commit_detail`'s event-driven
    /// ones (which never do — they have no pacing of their own, and counting
    /// them would let a one-second connectivity blip burn through the bound
    /// and clear a live badge). Always sets `reconcile_wanted`. Past `bound`
    /// consecutive paced failures, the pending set is cleared defensively and
    /// the counter resets — self-healing, since any further live
    /// `permission.asked` re-asserts the badge normally.
    pub(crate) fn on_reconcile_transport_failed(
        &mut self,
        periodic_paced: bool,
        bound: u32,
    ) -> PermissionDecision {
        self.reconcile_wanted = true;
        self.bump_generation();
        if !periodic_paced {
            return PermissionDecision::NoOp;
        }
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        if self.consecutive_failures < bound {
            return PermissionDecision::NoOp;
        }
        self.consecutive_failures = 0;
        if self.pending.is_empty() {
            return PermissionDecision::NoOp;
        }
        self.pending.clear();
        let correlation = self
            .asserted_correlation
            .take()
            .expect("non-empty pending set requires an asserted correlation");
        PermissionDecision::Retired(correlation)
    }
}

#[cfg(test)]
#[path = "mapper_permission_tests.rs"]
mod tests;
