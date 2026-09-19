//! The per-session dispatcher — `tasks/2026-09-08-session-state-machine.
//! design.md` §5.5/§8.4.
//!
//! [`SessionRegistry`] is the only place a [`CanonicalEvent`] ever reaches a
//! [`SessionMachine`] (design §1's "the only path by which a canonical event
//! reaches a machine"). It owns one machine per admitted [`SessionKey`],
//! routes every incoming event by that opaque key alone, and enforces the
//! fixed [`MAX_SESSION_MACHINES`] admission bound. It knows nothing about
//! wire formats, transport ordering, or which harness a session came from —
//! that interpretation already happened in the mapper that produced the
//! `CanonicalEvent`/requested admission (design §4.2).
//!
//! # A judgment call this implementation makes
//!
//! `SessionMachine::project()`/`attention()` are private (T03, already
//! gated) and this task must not widen `machine.rs`'s public surface without
//! a genuine gap. There is no such gap: `SessionMachine::apply()` already
//! guarantees that every `Publication::Snapshot(projection)` it returns is
//! fresh as of that call, and every `ExternalEvent` always produces one
//! (even on a semantic no-op or refusal) while an `ExternalObservation`
//! produces one when it changes state or advances authoritative source
//! freshness. So this registry caches the
//! most recent `SessionProjection` from each session's last
//! `Publication::Snapshot` alongside that session's machine
//! ([`cached_projection`](SessionRegistry::cached_projection)), and
//! `publication.rs`'s heartbeat path reuses that cache directly instead of
//! asking `machine.rs` for a fresh one. The cache is guaranteed non-stale by
//! the time any session is heartbeat-due because every reducer path that
//! flips `heartbeat_eligible()` from false to true also sets
//! `semantic_change: true` — `on_turn_started` and `on_tool_started`'s
//! successful-insert path are the only places eligibility can begin. A
//! REST-only observed-open turn does not create heartbeat eligibility.
//! And `semantic_change: true` always yields `Publication::Snapshot`
//! regardless of `EventCause`: an `ExternalEvent` snapshots unconditionally,
//! and an `ExternalObservation` snapshots when semantic state or source
//! freshness advances (`machine.rs::apply`). So the same `apply` call that makes a session
//! newly eligible always also refreshes this cache — there is no window
//! where a session is eligible but its cached projection predates that
//! eligibility.
//!
//! # T01b: real-time re-derivation for the republish path
//!
//! [`heartbeat_eligible`](SessionRegistry::heartbeat_eligible) above answers
//! "did this machine's last `apply()` call leave it eligible" — a
//! transition-cached boolean that goes stale for a session that stops
//! receiving events entirely (see `machine.rs`'s `KNOWN LIMITATIONS`).
//! [`heartbeat_eligible_now`](SessionRegistry::heartbeat_eligible_now) and
//! [`displayed_last_updated`](SessionRegistry::displayed_last_updated) are
//! new, separate, pure-read query methods — each takes an externally
//! supplied `now`/`Timestamp` and delegates straight to `SessionMachine`'s
//! own same-named `pub(crate)` wrappers, which delegate to `SessionState`'s
//! already-correct now-aware logic (T01). `publication.rs`'s
//! `heartbeat_tick_inner` is the only caller these exist for: it re-derives
//! real eligibility for every due session instead of trusting the cached
//! boolean, and uses the `last_updated` fallback to construct at most one
//! corrective publication when a lease has genuinely expired. Neither
//! method mutates anything — both take `&self` — and neither changes
//! [`heartbeat_eligible`](SessionRegistry::heartbeat_eligible)'s own
//! behavior or its one remaining caller (`commit_publication_inner`, called
//! immediately after a real `apply()`, where the cached boolean is
//! genuinely fresh).
//!
//! CONTRACT: session_state::registry (design §8.4)
//!
//! GUARANTEES:
//!   - Maintains one [`SessionMachine`] per admitted `SessionKey`, routes
//!     incoming canonical events by opaque key only (`SessionKey`'s
//!     internals are never inspected — it is only ever hashed/compared), and
//!     serializes event application, heartbeat checks, and removal per
//!     session (each is one `&mut self` call against one session's entry;
//!     no session's state is ever touched concurrently by two calls).
//!   - Enforces [`MAX_SESSION_MACHINES`] without evicting an existing
//!     machine.
//!   - A `Publication::Gone` transition remains pending until the publication
//!     sink accepts its tombstone. [`finalize_gone`](SessionRegistry::finalize_gone)
//!     then removes exactly one machine and frees exactly one admission slot.
//!     This ordering lets the adapter retain the identity binding when a sink
//!     fails and stop without fabricating a later identity.
//!   - Forwards only [`Transition`] values already produced by
//!     `SessionMachine::apply` — never fabricates, merges, or partially
//!     applies one; `publication: Silent | Snapshot(complete) | Gone`
//!     reaches the caller unchanged.
//!   - Exposes pure, `now`-parameterized real-time re-derivation
//!     ([`heartbeat_eligible_now`](SessionRegistry::heartbeat_eligible_now),
//!     [`displayed_last_updated`](SessionRegistry::displayed_last_updated),
//!     T01b) alongside the transition-cached
//!     [`heartbeat_eligible`](SessionRegistry::heartbeat_eligible) — neither
//!     new method ever acquires `&mut SessionMachine` access or writes
//!     `last_activity_at`.
//!
//! EXPECTS:
//!   - A mapper has already produced a validated `CanonicalEvent` (or an
//!     admission request) targeting this crate's opaque `SessionKey` space;
//!     this module performs no wire, transport, or staleness filtering of
//!     its own (`machine.rs`'s `EXPECTS` already covers what a canonical
//!     event itself must contain).
//!
//! FAILURE BEHAVIOR:
//!   - A new-session admission at capacity is rejected with
//!     [`AdmissionError::AtCapacity`] — a category-only bounded diagnostic,
//!     matching `machine.rs`'s `Diagnostic` pattern — without evicting any
//!     existing machine and without minting or reserving a `SessionKey`; a
//!     later admission attempt (by the caller, once it observes a slot free
//!     via a `Gone`) can retry and succeed.
//!   - [`apply`](SessionRegistry::apply) against a `SessionKey` this
//!     registry never admitted (or already removed via `Gone`) returns
//!     `None`: no machine is created, touched, or mutated, and no
//!     `activity_revision` advances anywhere. This is the registry's whole
//!     contribution to design §6.1's "adapter-only fragments, stale/replayed
//!     inputs, unsupported wire kinds, and failed admission never reach a
//!     machine" — everything upstream of "does this key have an admitted
//!     machine" is the mapper's responsibility, not this module's.
//!
//! DOES NOT:
//!   - Become a core event bus, inspect wire data, apply transport/
//!     staleness policy, evict machines, or route by any field other than
//!     the opaque key.
//!   - Publish anything — the heartbeat scheduler and sink handoff are
//!     `publication.rs`'s job; this module only exposes what that shell
//!     needs (`cached_projection`, `heartbeat_eligible`,
//!     `heartbeat_eligible_now`, `displayed_last_updated`).
//!
//! KNOWN LIMITATIONS:
//!   - In-memory and replay-less; a process restart clears every machine.
//!   - If `MAX_SESSION_MACHINES` machines are retained because removal
//!     evidence (`SessionEnded`) never arrives for any of them, new sessions
//!     stay unadmitted until a `Gone` frees a slot or the process restarts —
//!     matching design §5.5's accepted no-eviction, no-TTL posture.

use std::collections::HashMap;
use std::time::Instant;

use super::events::{CanonicalEvent, Descriptor, SessionKey};
use super::machine::{Publication, SessionMachine, SessionProjection, Transition};
use crate::snapshot::Timestamp;

/// §5.5: the registry never evicts an existing machine to admit a new one.
pub const MAX_SESSION_MACHINES: usize = 1024;

/// A category-only bounded diagnostic for a rejected admission (design
/// §5.5/§8.4). Carries no dynamic content, mirroring `machine::Diagnostic`'s
/// closed-category shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdmissionError {
    /// `MAX_SESSION_MACHINES` machines are already admitted; no `SessionKey`
    /// was minted or reserved for this attempt.
    AtCapacity,
    /// The caller supplied a key that is already admitted. Callers must
    /// allocate a fresh key for every route generation.
    KeyAlreadyAdmitted,
}

/// One admitted session's machine plus the most recent projection this
/// registry has cached from it (see the module doc's judgment-call note).
/// `projection` starts `None` and is set on this session's first
/// `Publication::Snapshot` — before that, the session cannot yet be
/// heartbeat-eligible (see the module doc), so nothing ever needs it while
/// still `None`.
#[derive(Debug)]
struct MachineEntry {
    machine: SessionMachine,
    projection: Option<SessionProjection>,
    gone_pending: bool,
}

/// The per-session dispatcher (design §8.4). See the module doc for the full
/// contract.
#[derive(Debug, Default)]
pub struct SessionRegistry {
    entries: HashMap<SessionKey, MachineEntry>,
    next_id: u64,
}

impl SessionRegistry {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
            next_id: 0,
        }
    }

    /// The number of currently admitted machines.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Whether `key` currently has an admitted machine.
    pub fn contains(&self, key: SessionKey) -> bool {
        self.entries.contains_key(&key)
    }

    /// Allocates a fresh opaque key without admitting a machine. Allocation is
    /// caller-owned so adapter mappers cannot create inaccessible keys while
    /// interpreting wire data.
    pub fn allocate_key(&mut self) -> SessionKey {
        let key = SessionKey::new(self.next_id);
        self.next_id = self
            .next_id
            .checked_add(1)
            .expect("session key sequence exhausted");
        key
    }

    /// Admits a caller-allocated key. The key is never inspected; it is only
    /// compared and hashed by the registry. `max_lifetime_millis` is the
    /// per-session liveness lease bound (`session_state::machine::
    /// SessionMachine::new`'s own doc comment) — the caller's harness adapter
    /// decides it: `None` for a trusted persistent transport (OpenCode's SSE
    /// stream), `Some(machine::MAX_LIFETIME_MILLIS)` for a push-only one
    /// where a lost event is otherwise unobservable (Claude's hooks).
    pub fn admit_with_key(
        &mut self,
        key: SessionKey,
        descriptor: Descriptor,
        created_at: Timestamp,
        max_lifetime_millis: Option<i64>,
    ) -> Result<(), AdmissionError> {
        if self.entries.len() >= MAX_SESSION_MACHINES {
            return Err(AdmissionError::AtCapacity);
        }
        if self.entries.contains_key(&key) {
            return Err(AdmissionError::KeyAlreadyAdmitted);
        }
        self.entries.insert(
            key,
            MachineEntry {
                machine: SessionMachine::new(key, descriptor, created_at, max_lifetime_millis),
                projection: None,
                gone_pending: false,
            },
        );
        Ok(())
    }

    /// Admits a new machine for a newly discovered session, established with
    /// `descriptor`/`created_at` (design §4.2 step 5). Mints a fresh
    /// `SessionKey` — ids are never reused, even across removal, so a stale
    /// reference to a removed session's key can never alias a later,
    /// unrelated session. Rejected without minting a key when
    /// [`MAX_SESSION_MACHINES`] machines are already admitted (§5.5).
    /// `max_lifetime_millis` — see [`Self::admit_with_key`]'s own doc
    /// comment.
    pub fn admit(
        &mut self,
        descriptor: Descriptor,
        created_at: Timestamp,
        max_lifetime_millis: Option<i64>,
    ) -> Result<SessionKey, AdmissionError> {
        if self.entries.len() >= MAX_SESSION_MACHINES {
            return Err(AdmissionError::AtCapacity);
        }
        let key = self.allocate_key();
        self.admit_with_key(key, descriptor, created_at, max_lifetime_millis)?;
        Ok(key)
    }

    /// Routes one canonical event to the machine admitted under
    /// `event.target`, by opaque key only. Returns `None` — touching no
    /// machine — when `event.target` has no admitted machine (stale,
    /// replayed, or never-admitted). On `Publication::Gone`, leaves removal
    /// pending until [`finalize_gone`](Self::finalize_gone); on
    /// `Publication::Snapshot`, caches the fresh projection for
    /// `publication.rs`'s heartbeat path to reuse.
    pub fn apply(&mut self, event: CanonicalEvent, now: Instant) -> Option<Transition> {
        let key = event.target;
        // Captured before `event` moves into `machine.apply` below — Tier A
        // debug logging (`logging/DESIGN.md`) needs the input kind after
        // the transition is known, so it can log "kind X, transition Y" in
        // one line rather than two.
        let event_kind_for_log = event.kind.clone();
        let transition = {
            let entry = self.entries.get_mut(&key)?;
            if entry.gone_pending {
                return None;
            }
            entry.machine.apply(event, now)
        };
        crate::logging::log_transition(&key, &event_kind_for_log, &transition.publication);

        match &transition.publication {
            Publication::Snapshot(projection) => {
                if let Some(entry) = self.entries.get_mut(&key) {
                    entry.projection = Some(projection.clone());
                }
            }
            Publication::Gone => {
                self.entries
                    .get_mut(&key)
                    .expect("applied machine remains admitted")
                    .gone_pending = true;
            }
            Publication::Silent => {}
        }

        Some(transition)
    }

    /// Marks an adapter-owned absence as pending without advancing semantic
    /// activity. This is used when OpenCode's private tombstone becomes a
    /// core `Gone` output at the publication boundary.
    pub fn prepare_gone(&mut self, key: SessionKey) -> bool {
        let Some(entry) = self.entries.get_mut(&key) else {
            return false;
        };
        entry.gone_pending = true;
        true
    }

    /// Commits removal after the matching `Gone` output was accepted by the
    /// sink. A failed enqueue deliberately leaves the machine and identity
    /// binding admitted so the runtime can stop without a false removal.
    pub fn finalize_gone(&mut self, key: SessionKey) -> bool {
        if !self
            .entries
            .get(&key)
            .is_some_and(|entry| entry.gone_pending)
        {
            return false;
        }
        self.entries.remove(&key).is_some()
    }

    /// The most recently cached projection for `key`, if this session has
    /// ever published a `Snapshot`. `publication.rs`'s heartbeat path is the
    /// intended reader — see the module doc's judgment-call note for why
    /// this is always fresh enough whenever the session is heartbeat-
    /// eligible.
    pub fn cached_projection(&self, key: SessionKey) -> Option<&SessionProjection> {
        self.entries.get(&key).and_then(|e| e.projection.as_ref())
    }

    /// Whether `key`'s machine currently has an open turn or open tool
    /// (design §6.2's heartbeat eligibility). `false` for an unadmitted or
    /// removed key. Only the `Some`/`None`-ness of the machine's own
    /// `next_heartbeat_due` is read here — `publication.rs` owns the actual
    /// schedule (the concrete deadline, its re-basing on every publication),
    /// since the machine's own field only moves on an eligibility
    /// transition, never on an ordinary republish while still eligible (see
    /// `publication.rs`'s module doc).
    pub fn heartbeat_eligible(&self, key: SessionKey) -> bool {
        self.entries
            .get(&key)
            .is_some_and(|e| e.machine.next_heartbeat_due().is_some())
    }

    /// T01b: re-derives `key`'s *real* current heartbeat eligibility against
    /// an externally supplied `now`, delegating to `SessionMachine::
    /// heartbeat_eligible_now` (see the module doc's "real-time
    /// re-derivation" note). `false` for an unadmitted or removed key —
    /// same convention as [`Self::heartbeat_eligible`]. Pure read: `&self`,
    /// never touches [`Self::heartbeat_eligible`]'s cached boolean or its
    /// one remaining caller.
    pub fn heartbeat_eligible_now(&self, key: SessionKey, now: Timestamp) -> bool {
        self.entries
            .get(&key)
            .is_some_and(|e| e.machine.heartbeat_eligible_now(now))
    }

    /// T01b: `key`'s rule-5 corrective `last_updated` basis at an externally
    /// supplied `now`, delegating to `SessionMachine::displayed_last_updated`
    /// (see the module doc's "real-time re-derivation" note). `None` for an
    /// unadmitted or removed key — the sole intended caller
    /// (`publication.rs`'s heartbeat corrective-publication branch) only
    /// ever calls this for a key that was due this pass, which implies an
    /// admitted machine; a `None` there is a caller bug this method does not
    /// silently paper over.
    pub fn displayed_last_updated(&self, key: SessionKey, now: Timestamp) -> Option<Timestamp> {
        self.entries
            .get(&key)
            .map(|e| e.machine.displayed_last_updated(now))
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
