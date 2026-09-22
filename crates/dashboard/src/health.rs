//! Process and ingress health contracts shared by producers and the shell.
//!
//! Producers report individual observations through the side-specific
//! reporters below. The shell (or another consumer) owns deriving
//! [`HealthSnapshot`] at redraw/observation time, so wall-clock presentation
//! never leaks into the producer boundary.
//!
//! Freshness expiry is intentionally evaluated during derivation rather than
//! by a health timer. The shell redraw loop redraws at least once every
//! ~250ms, so the displayed state can be at most one redraw period stale after
//! a freshness deadline. No separate health tick is needed.

use std::time::{Duration, Instant};

use tokio::sync::watch;

/// An SSE frame is considered fresh for this long.
pub const FRAME_FRESH: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpencodeState {
    SseLive,
    SseReconnecting,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaudeState {
    Listening,
    Unavailable,
}

/// The omp listener facet (R24: bind success plus accept-loop aliveness).
///
/// Unlike opencode, this is never derived from traffic: the omp endpoint is
/// either bound with a live accept loop, or it is unavailable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OmpState {
    Listening,
    Unavailable,
}

/// Monotonic observations published by ingress/listener producers.
///
/// `None` means that the observation has not happened yet.  In particular,
/// `last_claude_envelope` is telemetry only and must not be used to classify
/// Claude health.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RawObs {
    pub last_frame: Option<Instant>,
    pub reconnecting: bool,
    pub claude_bound: bool,
    pub listener_alive: bool,
    pub last_claude_envelope: Option<Instant>,
    /// The omp endpoint is bound. Never a traffic fact.
    pub omp_bound: bool,
    /// The omp accept loop is alive. Never a traffic fact.
    pub omp_alive: bool,
}

/// Shell-side half of the health channel.
///
/// The sender is intentionally private. [`health_channel`] is the only way
/// to obtain the three producer reporters and this receiver: each producer
/// receives only its side-specific reporter, while the shell receives only
/// this receiver. This prevents either producer from replacing the whole
/// observation and losing the other producers' fields.
pub type HealthReceiver = watch::Receiver<RawObs>;

/// Reports opencode observations without overwriting Claude observations.
#[derive(Clone)]
pub struct OpencodeReporter {
    sender: watch::Sender<RawObs>,
}

impl OpencodeReporter {
    pub fn note_frame(&self, now: Instant) {
        self.sender.send_modify(|raw| raw.last_frame = Some(now));
    }

    pub fn set_reconnecting(&self, reconnecting: bool) {
        self.sender
            .send_modify(|raw| raw.reconnecting = reconnecting);
    }
}

/// Reports Claude binding, listener liveness, and envelope telemetry without
/// overwriting opencode observations. The listener task owns alive transitions:
/// the main task sets `bound` after a successful bind (and never after
/// `BindFailed`). The spawned accept task must install a
/// [`ListenerAliveGuard`] before publishing alive; its drop clears alive on
/// panic, cancellation, abort, or ordinary return.
#[derive(Clone)]
pub struct ClaudeReporter {
    sender: watch::Sender<RawObs>,
}

impl ClaudeReporter {
    pub fn set_bound(&self, bound: bool) {
        self.sender.send_modify(|raw| raw.claude_bound = bound);
    }

    pub fn set_alive(&self, alive: bool) {
        self.sender.send_modify(|raw| raw.listener_alive = alive);
    }

    pub fn note_envelope(&self, now: Instant) {
        self.sender
            .send_modify(|raw| raw.last_claude_envelope = Some(now));
    }
}

/// Reports omp binding and accept-loop liveness without overwriting
/// opencode/Claude observations (R24).
///
/// The listener task owns alive transitions: it sets `bound` only after a
/// successful bind, and clears alive on every exit path. `send_modify`
/// harmlessly does nothing if the channel is already closed, so reporter
/// mutation never panics.
#[derive(Clone)]
pub struct OmpReporter {
    sender: watch::Sender<RawObs>,
}

impl OmpReporter {
    pub fn set_bound(&self, bound: bool) {
        self.sender.send_modify(|raw| raw.omp_bound = bound);
    }

    pub fn set_alive(&self, alive: bool) {
        self.sender.send_modify(|raw| raw.omp_alive = alive);
    }
}

/// Creates the side-specific producer reporters and the shell receiver.
///
/// The raw sender is deliberately not exposed. Each producer should receive
/// only the reporter for its observations, and the shell should receive only
/// the receiver. The returned reporters are in stable order
/// `(opencode, claude, omp, receiver)`, with omp starting unbound and not
/// alive.
pub fn health_channel() -> (OpencodeReporter, ClaudeReporter, OmpReporter, HealthReceiver) {
    let (sender, receiver) = watch::channel(RawObs::default());
    (
        OpencodeReporter {
            sender: sender.clone(),
        },
        ClaudeReporter {
            sender: sender.clone(),
        },
        OmpReporter { sender },
        receiver,
    )
}

/// Keeps the Claude listener's liveness observation true for the lifetime of
/// an accept task.
///
/// The accept task must create this guard before publishing alive. Drop then
/// clears alive for every exit path, including panic, cancellation, abort, and
/// ordinary return. `send_modify` harmlessly does nothing if the channel is
/// already closed.
pub struct ListenerAliveGuard {
    reporter: ClaudeReporter,
}

impl ListenerAliveGuard {
    pub fn new(reporter: ClaudeReporter) -> Self {
        let guard = Self { reporter };
        guard.reporter.set_alive(true);
        guard
    }
}

impl Drop for ListenerAliveGuard {
    fn drop(&mut self) {
        self.reporter.set_alive(false);
    }
}

/// A point-in-time, derived health view. Ages are monotonic elapsed durations
/// and remain optional until their corresponding observation exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HealthSnapshot {
    pub opencode_state: OpencodeState,
    pub claude_state: ClaudeState,
    /// The omp listener facet (R24). Internal health only: it is not part of
    /// the `--json` schema and never changes opencode/Claude state.
    pub omp_state: OmpState,
    pub frame_age: Option<Duration>,
    /// Telemetry only; this field never contributes to `claude_state`.
    pub claude_envelope_age: Option<Duration>,
}

impl HealthSnapshot {
    pub fn derive(raw: &RawObs, now: Instant) -> Self {
        Self {
            opencode_state: derive_opencode(raw, now),
            claude_state: derive_claude(raw.claude_bound, raw.listener_alive),
            omp_state: derive_omp(raw.omp_bound, raw.omp_alive),
            frame_age: age(raw.last_frame, now),
            claude_envelope_age: age(raw.last_claude_envelope, now),
        }
    }
}

fn age(observation: Option<Instant>, now: Instant) -> Option<Duration> {
    observation.map(|at| now.saturating_duration_since(at))
}

pub fn derive_opencode(raw: &RawObs, now: Instant) -> OpencodeState {
    let frame_fresh = age(raw.last_frame, now).is_some_and(|age| age < FRAME_FRESH);

    if frame_fresh {
        OpencodeState::SseLive
    } else if raw.reconnecting {
        OpencodeState::SseReconnecting
    } else {
        OpencodeState::Unavailable
    }
}

pub fn derive_claude(bound: bool, accept_loop_alive: bool) -> ClaudeState {
    if bound && accept_loop_alive {
        ClaudeState::Listening
    } else {
        ClaudeState::Unavailable
    }
}

/// R24: omp is listening only while its endpoint is bound and its accept loop
/// is alive. No traffic freshness, quietness, reconnect status, or session
/// presence contributes.
pub fn derive_omp(bound: bool, accept_loop_alive: bool) -> OmpState {
    if bound && accept_loop_alive {
        OmpState::Listening
    } else {
        OmpState::Unavailable
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(now: Instant, age: Duration) -> Instant {
        now - age
    }

    #[test]
    fn startup_is_unavailable() {
        let now = Instant::now();
        let raw = RawObs::default();
        assert_eq!(derive_opencode(&raw, now), OpencodeState::Unavailable);
        assert_eq!(derive_claude(false, false), ClaudeState::Unavailable);
    }

    #[test]
    fn silent_open_sse_expires_after_frame_threshold() {
        let now = Instant::now();
        let raw = RawObs {
            last_frame: Some(at(now, FRAME_FRESH)),
            ..RawObs::default()
        };
        assert_eq!(derive_opencode(&raw, now), OpencodeState::Unavailable);
    }

    #[test]
    fn frame_expiry_is_derived_at_redraw_time() {
        let now = Instant::now();
        let raw = RawObs {
            last_frame: Some(now),
            ..RawObs::default()
        };
        assert_eq!(derive_opencode(&raw, now), OpencodeState::SseLive);
        assert_ne!(
            derive_opencode(&raw, now + FRAME_FRESH),
            OpencodeState::SseLive
        );
    }

    #[test]
    fn reconnecting_flag_alone_is_reconnecting() {
        let now = Instant::now();
        let raw = RawObs {
            last_frame: Some(at(now, FRAME_FRESH)),
            reconnecting: true,
            ..RawObs::default()
        };
        assert_eq!(derive_opencode(&raw, now), OpencodeState::SseReconnecting);
    }

    #[test]
    fn a_new_frame_restores_live() {
        let now = Instant::now();
        let raw = RawObs {
            last_frame: Some(now),
            reconnecting: true,
            ..RawObs::default()
        };
        assert_eq!(derive_opencode(&raw, now), OpencodeState::SseLive);
    }

    #[test]
    fn claude_requires_binding_and_live_accept_loop() {
        assert_eq!(derive_claude(false, false), ClaudeState::Unavailable);
        assert_eq!(derive_claude(false, true), ClaudeState::Unavailable);
        assert_eq!(derive_claude(true, false), ClaudeState::Unavailable);
        assert_eq!(derive_claude(true, true), ClaudeState::Listening);
    }

    #[test]
    fn claude_listener_startup_sequence_requires_alive_listener() {
        let (_, reporter, _, receiver) = health_channel();

        reporter.set_bound(true);
        assert_eq!(
            derive_claude(
                receiver.borrow().claude_bound,
                receiver.borrow().listener_alive
            ),
            ClaudeState::Unavailable
        );

        reporter.set_alive(true);
        assert_eq!(
            derive_claude(
                receiver.borrow().claude_bound,
                receiver.borrow().listener_alive
            ),
            ClaudeState::Listening
        );

        reporter.set_alive(false);
        assert_eq!(
            derive_claude(
                receiver.borrow().claude_bound,
                receiver.borrow().listener_alive
            ),
            ClaudeState::Unavailable
        );
    }

    #[test]
    fn failed_second_bind_does_not_claim_claude_bound() {
        let (_, reporter, _, receiver) = health_channel();

        // A BindFailed path makes no set_bound call, so the initial false is
        // preserved and Claude remains unavailable.
        assert!(!receiver.borrow().claude_bound);
        assert_eq!(
            derive_claude(
                receiver.borrow().claude_bound,
                receiver.borrow().listener_alive
            ),
            ClaudeState::Unavailable
        );
        drop(reporter);
    }

    #[test]
    fn reporters_update_only_their_side_of_raw_observations() {
        let (opencode, claude, _, receiver) = health_channel();
        let now = Instant::now();

        opencode.note_frame(now);
        claude.set_bound(true);
        assert_eq!(receiver.borrow().last_frame, Some(now));
        assert!(receiver.borrow().claude_bound);
    }

    #[test]
    fn listener_alive_guard_drop_restores_unavailable() {
        let (_, claude, _, receiver) = health_channel();
        claude.set_bound(true);

        let guard = ListenerAliveGuard::new(claude.clone());
        assert_eq!(
            derive_claude(
                receiver.borrow().claude_bound,
                receiver.borrow().listener_alive
            ),
            ClaudeState::Listening
        );

        drop(guard);
        assert_eq!(
            derive_claude(
                receiver.borrow().claude_bound,
                receiver.borrow().listener_alive
            ),
            ClaudeState::Unavailable
        );
    }

    #[test]
    fn claude_envelope_age_is_telemetry_only() {
        let now = Instant::now();
        let raw = RawObs {
            last_claude_envelope: Some(now),
            ..RawObs::default()
        };
        let snapshot = HealthSnapshot::derive(&raw, now);
        assert_eq!(snapshot.claude_state, ClaudeState::Unavailable);
        assert_eq!(snapshot.claude_envelope_age, Some(Duration::ZERO));
    }
}
