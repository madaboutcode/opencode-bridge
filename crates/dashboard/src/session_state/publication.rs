//! Heartbeat scheduling and the publication handoff — `tasks/2026-09-08-
//! session-state-machine.design.md` §6.2/§8.6.
//!
//! [`PublicationShell`] is the only path from a [`Transition`] to the
//! existing core sink (design §1). It has two entry points: publishing the
//! result of a real canonical event
//! ([`apply_and_publish`](PublicationShell::apply_and_publish))
//! and firing due synthetic heartbeats
//! ([`heartbeat_tick`](PublicationShell::heartbeat_tick)). Both funnel
//! through the same enqueue-then-commit rule (design §6.2): a
//! [`PublicationSink`] is asked to enqueue first, and only a successful
//! enqueue commits this shell's own publication-freshness bookkeeping
//! (`next_due`). A failed enqueue commits nothing and is returned to the
//! caller as [`SinkClosed`] — the future adapter runtime (T05/T06) is
//! expected to stop itself on that error, since an unbounded sink only ever
//! fails when its receiver is gone and nothing published after that point
//! could ever reach core anyway.
//! The `*_with` variants let an adapter mapper materialize an identified event
//! and enqueue it through the same ordering boundary without exposing a
//! generic output to its caller.
//!
//! This module never constructs `adapter.rs::SessionEvent` or
//! `snapshot::SessionSnapshot` — [`PublicationOutput`] is the generic,
//! wire/layout-free shape design §8.6 calls for; converting it into the
//! existing core boundary (resolving `SessionKey` to `SessionId`, stamping
//! `last_updated`, boxing into `SessionEvent`) remains adapter-private and is
//! supplied to the `*_with` variants by the mapper handoff.
//!
//! # Why `next_due` lives here, not in `machine.rs`
//!
//! `SessionMachine::next_heartbeat_due()` only ever moves on an eligibility
//! *transition* (set when eligibility begins, cleared when it ends — see
//! `machine.rs`'s own `KNOWN LIMITATIONS`); it never advances on an ordinary
//! republish while a session stays eligible, and heartbeat firing itself
//! never calls back into `machine.rs` at all (see `registry.rs`'s
//! judgment-call note — a heartbeat reuses the registry's cached
//! projection). So nothing in `machine.rs` re-bases a deadline after every
//! publication the way design §6.2 requires ("a normal complete publication
//! while still eligible likewise re-bases `next_due` from its committed
//! publication time"). This module owns that re-basing itself, in the
//! private `HeartbeatScheduler`, using only `SessionMachine::
//! next_heartbeat_due()`'s `Some`/`None`-ness (via
//! `SessionRegistry::heartbeat_eligible`) as its eligibility signal — never
//! its concrete `Instant` value, and never anything from `machine.rs`'s
//! private `project`/`attention`.
//!
//! CONTRACT: session_state::publication (design §8.6)
//!
//! GUARANTEES:
//!   - An eligibility-triggering event publishes its normal snapshot and
//!     sets `next_due` to the committed publication time plus
//!     `HEARTBEAT_INTERVAL`, only after a successful sink enqueue.
//!   - At each deadline, an eligible session receives at most one synthetic
//!     complete snapshot per [`heartbeat_tick`](PublicationShell::heartbeat_tick)
//!     call, re-based from the actual publication time of that call — never
//!     a catch-up burst for deadlines missed between calls.
//!   - A terminal that removes a session's final eligibility (a normal
//!     publication observing the session no longer eligible) or removes the
//!     session outright (`Gone`) cancels `next_due` only after its sink enqueue
//!     succeeds.
//!   - Returns only a complete [`SessionProjection`] (wrapped in
//!     [`PublicationOutput::Snapshot`]) or removal advice
//!     ([`PublicationOutput::Gone`]) — no layout, dismissal, or wire/display
//!     knowledge.
//!   - A human wait alone never creates heartbeat eligibility (inherited
//!     from `machine.rs`/`registry.rs`); a separate open turn or open tool
//!     on the same session still heartbeats the complete projection,
//!     including that wait.
//!
//! EXPECTS:
//!   - Serial calls (one `publish_event`/`heartbeat_tick` at a time) against
//!     a [`SessionRegistry`] this shell does not itself own admission for;
//!     the caller supplies the fixed `HEARTBEAT_INTERVAL` cadence by calling
//!     `heartbeat_tick` on its own schedule — this module performs no timer
//!     I/O, no `WindowMode` input, and no harness I/O of its own.
//!
//! FAILURE BEHAVIOR:
//!   - A missed deadline invents no wire event and produces no catch-up
//!     burst — the next `heartbeat_tick` call simply re-bases from its own
//!     `now`.
//!   - A failed sink enqueue returns `Err(SinkClosed)` immediately, without
//!     advancing `next_due` or publication freshness for the session that
//!     failed, and without attempting further due sessions in the same
//!     `heartbeat_tick` call. Already-applied semantic state (the
//!     `Transition` a `publish_event` call already committed to the
//!     registry) is never rolled back on that same sink failure. Retrying the
//!     same failed event retries its pending output without applying it again.
//!
//! DOES NOT:
//!   - Know wire data, layout, dismissal, or completion/display semantics.
//!   - Construct `adapter.rs::SessionEvent`, `snapshot::SessionSnapshot`, or
//!     any harness wire type.
//!
//! KNOWN LIMITATIONS:
//!   - An eligible session's lease stays fresh (state-derived, not proof of
//!     continued execution) until a terminal removes eligibility; the
//!     synthetic-publication bound is `<= 2N` per minute for `N` eligible
//!     sessions (`<= 2048` at the configured `MAX_SESSION_MACHINES`).

use std::collections::HashMap;
use std::time::Instant;

use super::events::{CanonicalEvent, SessionKey};
use super::events::{CanonicalEventKind, ToolId};
use super::machine::{Publication, SessionProjection, Transition, HEARTBEAT_INTERVAL};
use super::registry::SessionRegistry;
use crate::snapshot::Timestamp;

/// A bounded, category-only notice that the output sink can no longer
/// accept publications (design §8.6 FAILURE BEHAVIOR) — mirrors
/// `machine::Diagnostic`/`registry::AdmissionError`'s closed-category shape.
/// Carries no dynamic content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SinkClosed;

/// What `PublicationShell` ever hands to a [`PublicationSink`] (design
/// §8.6's "complete generic projection or removal advice"). No `SessionId`,
/// no `last_updated`, no wire/layout field — resolving `target` to core
/// identity and stamping publication freshness at the core boundary is the
/// adapter-private publication shell's job, not this module's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublicationOutput {
    Snapshot {
        target: SessionKey,
        projection: SessionProjection,
        /// The wall-clock moment this shell stamped/committed the
        /// publication (design §6.2's "stamps the projection, and enqueues
        /// it"). A future adapter shell uses this as `last_updated`'s basis.
        published_at: Timestamp,
    },
    Gone {
        target: SessionKey,
    },
}

/// The minimal "enqueue capacity, then commit" abstraction design §6.2
/// requires (`crates/dashboard/src/adapter.rs` is off-limits to this task,
/// so this cannot be the real `UnboundedSender<SessionEvent>` yet). One
/// method is enough: an `UnboundedSender` either accepts a value immediately
/// or has already lost its receiver — there is no separate "reserve
/// capacity" step distinguishable from the send itself, so `enqueue`'s
/// `Ok`/`Err` result already carries the whole enqueue-then-commit decision
/// a caller needs. A future adapter shell (T05/T06) implements this trait
/// once for its own real sink; tests implement it for a mock that can be
/// told to fail on command.
pub trait PublicationSink {
    fn enqueue(&mut self, output: PublicationOutput) -> Result<(), SinkClosed>;
}

/// The publication half of one successfully handed-off canonical event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicationOutcome {
    Silent,
    Snapshot,
    Gone,
}

/// Typed proof that a `ToolStarted` was accepted and retained by the reducer.
/// It is deliberately issued only by the canonical handoff path; adapter
/// callers must not infer acceptance from a diagnostic or a mapped event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolStartedReceipt {
    pub target: SessionKey,
    pub id: ToolId,
}

/// Result returned after one event was applied once and, when applicable,
/// successfully enqueued. A sink failure returns `Err(SinkClosed)` instead of
/// this result, so no adapter can commit a binding from an unsuccessful send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyReceipt {
    pub transition: Transition,
    pub publication: PublicationOutcome,
    pub tool_started: Option<ToolStartedReceipt>,
}

pub(crate) fn tool_started_receipt(
    event: &CanonicalEvent,
    transition: &Transition,
) -> Option<ToolStartedReceipt> {
    match &event.kind {
        CanonicalEventKind::ToolStarted { id, .. }
            if transition.semantic_change || transition.diagnostic.is_none() =>
        {
            Some(ToolStartedReceipt {
                target: transition.target,
                id: id.clone(),
            })
        }
        _ => None,
    }
}

/// Tracks each currently-eligible session's next heartbeat deadline (design
/// §6.2). Pure scheduling bookkeeping — no sink, no registry, no
/// projection/semantic knowledge. Private to this module: `PublicationShell`
/// is the public entry point: see the module doc's "Why `next_due` lives
/// here" note for why this state cannot live in `machine.rs`.
#[derive(Debug, Default)]
struct HeartbeatScheduler {
    next_due: HashMap<SessionKey, Instant>,
}

impl HeartbeatScheduler {
    fn new() -> Self {
        Self::default()
    }

    /// Records that `key` was just published (event- or heartbeat-
    /// triggered) at `now`. Re-bases `next_due` to `now + HEARTBEAT_INTERVAL`
    /// when `eligible`, or cancels it otherwise (design §6.2: "a terminal
    /// that removes the final eligibility cancels `next_due`").
    fn record_publication(&mut self, key: SessionKey, now: Instant, eligible: bool) {
        if eligible {
            self.next_due.insert(key, now + HEARTBEAT_INTERVAL);
        } else {
            self.next_due.remove(&key);
        }
    }

    /// Cancels `next_due` unconditionally (design §6.2: `Gone` cancels it).
    fn forget(&mut self, key: SessionKey) {
        self.next_due.remove(&key);
    }

    /// Sessions whose deadline is at or before `now`, as of this one call.
    /// Calling this once is "one scheduler pass" (design §6.2/§11.2): each
    /// due session appears at most once, regardless of how overdue it is —
    /// there is no catch-up multiplier here.
    fn due_sessions(&self, now: Instant) -> Vec<SessionKey> {
        self.next_due
            .iter()
            .filter(|&(_, &due)| due <= now)
            .map(|(&key, _)| key)
            .collect()
    }
}

/// The heartbeat/publication handoff (design §8.6). See the module doc for
/// the full contract.
#[derive(Debug)]
pub struct PublicationShell<S: PublicationSink> {
    sink: S,
    heartbeats: HeartbeatScheduler,
    pending: Option<PendingPublication>,
}

#[derive(Debug, Clone)]
struct PendingPublication {
    event: CanonicalEvent,
    transition: Transition,
    output: PublicationOutput,
    publication: PublicationOutcome,
}

impl<S: PublicationSink> PublicationShell<S> {
    pub fn new(sink: S) -> Self {
        Self {
            sink,
            heartbeats: HeartbeatScheduler::new(),
            pending: None,
        }
    }

    /// Applies one canonical event through `registry`, then — for a real
    /// `Snapshot`/`Gone` publication only — enqueues it and, on success,
    /// commits this shell's heartbeat bookkeeping (design §6.1/§6.2). A
    /// `Silent` publication (an unchanged `ExternalObservation`) and a
    /// `None` `Transition` (event targeted an unadmitted/removed session)
    /// touch neither the sink nor `next_due`.
    ///
    /// Returns the registry's own `Transition` (`Ok(None)` when the target
    /// had no admitted machine) so a caller can still inspect
    /// `activity_revision`/`semantic_change` even when nothing was
    /// published this call. Returns `Err(SinkClosed)` — with `next_due`
    /// left uncommitted — when the sink can no longer accept output; the
    /// event's semantic effect on `registry` already happened and is not
    /// rolled back (design §8.6 FAILURE BEHAVIOR).
    pub fn apply_and_publish(
        &mut self,
        registry: &mut SessionRegistry,
        event: CanonicalEvent,
        now: Instant,
        published_at: Timestamp,
    ) -> Result<Option<ApplyReceipt>, SinkClosed> {
        let sink = &mut self.sink;
        apply_and_publish_inner(
            &mut self.heartbeats,
            &mut self.pending,
            registry,
            event,
            now,
            published_at,
            &mut |output| sink.enqueue(output),
        )
    }

    /// The identified adapter handoff. The caller supplies the final
    /// materializer/enqueuer, so no generic `PublicationOutput` escapes this
    /// path. The shell still owns canonical application, pending retry state,
    /// heartbeat bookkeeping, and post-enqueue registry finalization.
    pub fn apply_and_publish_with<E, F>(
        &mut self,
        registry: &mut SessionRegistry,
        event: CanonicalEvent,
        now: Instant,
        published_at: Timestamp,
        enqueue: &mut F,
    ) -> Result<Option<ApplyReceipt>, E>
    where
        F: FnMut(PublicationOutput) -> Result<(), E>,
    {
        apply_and_publish_inner(
            &mut self.heartbeats,
            &mut self.pending,
            registry,
            event,
            now,
            published_at,
            enqueue,
        )
    }

    /// Compatibility-shaped view for callers that only need the reducer
    /// transition. New adapter runtimes must use [`Self::apply_and_publish`]
    /// and commit private state from its typed receipt.
    pub fn publish_event(
        &mut self,
        registry: &mut SessionRegistry,
        event: CanonicalEvent,
        now: Instant,
        published_at: Timestamp,
    ) -> Result<Option<Transition>, SinkClosed> {
        Ok(self
            .apply_and_publish(registry, event, now, published_at)?
            .map(|receipt| receipt.transition))
    }

    /// Publishes an adapter-owned absence tombstone after the mapper has
    /// fenced it as current. Registry and adapter route removal happen only
    /// after enqueue succeeds, preserving identity for the failure path.
    pub fn publish_gone(
        &mut self,
        registry: &mut SessionRegistry,
        target: SessionKey,
    ) -> Result<(), SinkClosed> {
        let sink = &mut self.sink;
        publish_gone_inner(&mut self.heartbeats, registry, target, &mut |output| {
            sink.enqueue(output)
        })
    }

    /// Identified adapter variant of [`Self::publish_gone`].
    pub fn publish_gone_with<E, F>(
        &mut self,
        registry: &mut SessionRegistry,
        target: SessionKey,
        enqueue: &mut F,
    ) -> Result<(), E>
    where
        F: FnMut(PublicationOutput) -> Result<(), E>,
    {
        publish_gone_inner(&mut self.heartbeats, registry, target, enqueue)
    }

    /// One scheduler pass (design §6.2): emits at most one synthetic
    /// complete snapshot per currently-due, still-eligible session, reusing
    /// each session's cached projection from `registry` (see `registry.rs`'s
    /// judgment-call note — never re-derived here). Returns the keys that
    /// actually published this pass.
    pub fn heartbeat_tick(
        &mut self,
        registry: &SessionRegistry,
        now: Instant,
        published_at: Timestamp,
    ) -> Result<Vec<SessionKey>, SinkClosed> {
        let sink = &mut self.sink;
        heartbeat_tick_inner(
            &mut self.heartbeats,
            registry,
            now,
            published_at,
            &mut |output| sink.enqueue(output),
        )
    }

    /// Identified adapter variant of [`Self::heartbeat_tick`].
    pub fn heartbeat_tick_with<E, F>(
        &mut self,
        registry: &SessionRegistry,
        now: Instant,
        published_at: Timestamp,
        enqueue: &mut F,
    ) -> Result<Vec<SessionKey>, E>
    where
        F: FnMut(PublicationOutput) -> Result<(), E>,
    {
        heartbeat_tick_inner(&mut self.heartbeats, registry, now, published_at, enqueue)
    }
}

fn apply_and_publish_inner<E, F>(
    heartbeats: &mut HeartbeatScheduler,
    pending_slot: &mut Option<PendingPublication>,
    registry: &mut SessionRegistry,
    event: CanonicalEvent,
    now: Instant,
    published_at: Timestamp,
    enqueue: &mut F,
) -> Result<Option<ApplyReceipt>, E>
where
    F: FnMut(PublicationOutput) -> Result<(), E>,
{
    if let Some(pending) = pending_slot.clone() {
        assert_eq!(
            pending.event, event,
            "a pending publication must be retried with the same canonical event"
        );
        let output = match pending.output {
            PublicationOutput::Snapshot {
                target, projection, ..
            } => PublicationOutput::Snapshot {
                target,
                projection,
                published_at,
            },
            PublicationOutput::Gone { target } => PublicationOutput::Gone { target },
        };
        if let Err(error) = enqueue(output.clone()) {
            *pending_slot = Some(PendingPublication { output, ..pending });
            return Err(error);
        }
        *pending_slot = None;
        commit_publication_inner(
            heartbeats,
            registry,
            pending.transition.target,
            pending.publication,
            now,
        );
        return Ok(Some(ApplyReceipt {
            tool_started: tool_started_receipt(&event, &pending.transition),
            transition: pending.transition,
            publication: pending.publication,
        }));
    }

    let target = event.target;
    let Some(transition) = registry.apply(event.clone(), now) else {
        return Ok(None);
    };

    let (output, publication) = match &transition.publication {
        Publication::Silent => (None, PublicationOutcome::Silent),
        Publication::Snapshot(projection) => {
            let output = PublicationOutput::Snapshot {
                target,
                projection: projection.clone(),
                published_at,
            };
            (Some(output), PublicationOutcome::Snapshot)
        }
        Publication::Gone => (
            Some(PublicationOutput::Gone { target }),
            PublicationOutcome::Gone,
        ),
    };

    if let Some(output) = output {
        if let Err(error) = enqueue(output.clone()) {
            *pending_slot = Some(PendingPublication {
                event,
                transition,
                output,
                publication,
            });
            return Err(error);
        }
        commit_publication_inner(heartbeats, registry, target, publication, now);
    }

    Ok(Some(ApplyReceipt {
        tool_started: tool_started_receipt(&event, &transition),
        transition,
        publication,
    }))
}

fn commit_publication_inner(
    heartbeats: &mut HeartbeatScheduler,
    registry: &mut SessionRegistry,
    target: SessionKey,
    publication: PublicationOutcome,
    now: Instant,
) {
    match publication {
        PublicationOutcome::Silent => {}
        PublicationOutcome::Snapshot => {
            let eligible = registry.heartbeat_eligible(target);
            heartbeats.record_publication(target, now, eligible);
        }
        PublicationOutcome::Gone => {
            heartbeats.forget(target);
            assert!(
                registry.finalize_gone(target),
                "Gone publication must finalize its admitted registry machine"
            );
        }
    }
}

fn publish_gone_inner<E, F>(
    heartbeats: &mut HeartbeatScheduler,
    registry: &mut SessionRegistry,
    target: SessionKey,
    enqueue: &mut F,
) -> Result<(), E>
where
    F: FnMut(PublicationOutput) -> Result<(), E>,
{
    assert!(
        registry.prepare_gone(target),
        "Gone publication must target an admitted registry machine"
    );
    enqueue(PublicationOutput::Gone { target })?;
    heartbeats.forget(target);
    assert!(
        registry.finalize_gone(target),
        "Gone publication must finalize its admitted registry machine"
    );
    Ok(())
}

fn heartbeat_tick_inner<E, F>(
    heartbeats: &mut HeartbeatScheduler,
    registry: &SessionRegistry,
    now: Instant,
    published_at: Timestamp,
    enqueue: &mut F,
) -> Result<Vec<SessionKey>, E>
where
    F: FnMut(PublicationOutput) -> Result<(), E>,
{
    let mut fired = Vec::new();
    for key in heartbeats.due_sessions(now) {
        if !registry.heartbeat_eligible(key) {
            heartbeats.forget(key);
            continue;
        }
        let projection = registry
            .cached_projection(key)
            .expect(
                "a heartbeat-eligible session always has a cached projection \
                 (registry.rs/publication.rs invariant — see registry.rs's \
                 judgment-call note)",
            )
            .clone();
        enqueue(PublicationOutput::Snapshot {
            target: key,
            projection,
            published_at,
        })?;
        heartbeats.record_publication(key, now, true);
        fired.push(key);
    }
    Ok(fired)
}

#[cfg(test)]
#[path = "publication_tests.rs"]
mod tests;
