//! Owns stdout for `agentgrid --json` (R2/R45): the only writer to stdout
//! anywhere in this crate — every other output path (adapters, `main.rs`
//! error reporting) writes to stderr, so nothing else can interleave with
//! this module's own line. [`run`] is the M2 event loop (T05,
//! `tasks/2026-09-18-agentgrid-json-state-stream/contracts/
//! T05-emission-loop-wiring.md`): wake on T04's [`change_detect::
//! WAKE_INTERVAL`] cadence, drain whatever `SessionEvent`s arrived since the
//! last wake into a fresh comparable core (T03), ask T04's [`change_detect::
//! should_emit`] whether it differs from the last emitted one, and emit
//! only on "yes" — one drain-batch producing exactly one recomputed state,
//! so several changes arriving in the same wake coalesce into a single
//! emitted line for free (R38). T06 (`tasks/2026-09-18-agentgrid-json-
//! state-stream/contracts/T06-failure-injection-and-error-records.md`) adds
//! this module's one runtime-failure detection: the adapter event channel
//! (`rx`) disconnecting — every sender dropped, meaning no adapter can ever
//! report another event again — is this task's chosen "unrecoverable
//! runtime failure" (R9). A harness source merely degrading (SSE
//! reconnecting or unavailable) is not this: it stays a `HealthDto` facet of
//! the next snapshot record (R10), never an `error` record — `run`'s new
//! disconnect check has no data dependency on health state at all, so no
//! degradation can ever reach it. T07 (`tasks/2026-09-
//! 18-agentgrid-json-state-stream/contracts/T07-shutdown-record-and-
//! sigterm.md`) adds SIGTERM alongside the existing SIGINT handling and a
//! `shutdown` record (R11), written and flushed before either signal's
//! `Ok(())` return — the same escalation-fixed pinned-future pattern
//! (`decisions.md`'s 2026-09-19 escalation-T05 entry) applied to a second
//! signal, never a differently-shaped one. R12 (SIGKILL) has no branch here
//! by construction — a killed process never runs this code — only a
//! documented test.
//!
//! CONTRACT: json_stream::sink (requirements R2-R4, R7, R9, R11, R13,
//! R32-R39, R45, R49)
//!
//! GUARANTEES:
//!   - [`run`] emits the first snapshot unconditionally (R32 —
//!     `should_emit` with no previous core always answers "yes"), then
//!     loops: every [`change_detect::WAKE_INTERVAL`] (or sooner, never
//!     later), it drains the channel, rebuilds the comparable core, and —
//!     only when [`change_detect::should_emit`] answers "yes" — writes a
//!     new line with `sequence` incremented by exactly one. `sequence`
//!     starts at 1 and is monotonically increasing; a "no" touches neither
//!     `sequence` nor stdout.
//!   - [`run`] never compares cores itself (R33/R38): every emit-or-not
//!     decision is [`change_detect::should_emit`]'s alone.
//!   - Nothing but the emitted JSON lines ever reaches stdout (R2, R45);
//!     every diagnostic this module could emit goes to stderr, never
//!     stdout. Each line is flushed immediately after the write (R4).
//!   - [`run`] returns `Ok(())` on SIGINT or SIGTERM — `main.rs`'s
//!     existing `Ok(()) => ExitCode::SUCCESS` handling (unchanged from the
//!     TUI path) turns that into exit code 0. Before returning, it writes
//!     and flushes exactly one `shutdown` record (R11 envelope, R13
//!     shape), with `sequence` continuing from wherever the loop's own
//!     counter was — the shutdown record is the only content written
//!     after the signal (R45).
//!   - R9: once `rx` is observed disconnected (real, or forced by the
//!     `DASHBOARD_JSON_INJECT_FAILURE=channel-closed` test-only override —
//!     see [`inject_channel_closed_failure`]), `run` writes exactly one
//!     `error` record (R13 envelope + a diagnostic message), flushes it,
//!     and returns `Err(..)` — `main.rs`'s existing `Err(e) => { eprintln!
//!     (..); ExitCode::FAILURE }` handling (unchanged) turns that into a
//!     nonzero exit. This check runs after the ordinary emit-or-not
//!     decision above, so it never skips or replaces a legitimate snapshot
//!     emission on the same turn.
//!
//! EXPECTS:
//!   - Callers pass the same `rx`/`health_rx` `main.rs` already wires for
//!     the TUI path, already past opencode2 pairing and adapter startup —
//!     this function performs no discovery or pairing of its own (R50's
//!     "no shortcut, no separate discovery mechanism").

use std::io::{self, Write};
use std::time::Instant;

use tokio::sync::mpsc::UnboundedReceiver;

use crate::adapter::SessionEvent;
use crate::health::{HealthReceiver, HealthSnapshot};
use crate::shell::live::LiveState;
use crate::shell::window::{Window, WindowState};
use crate::snapshot::Timestamp;

use super::change_detect;
use super::comparable::{self, SnapshotCore};
use super::dto::{self, ErrorRecord, ShutdownRecord, SnapshotRecord};

/// M2's json_stream entry point. `agentgrid_version` is `main.rs`'s own
/// `env!("CARGO_PKG_VERSION")` (R13). Window defaults to [`WindowState`]'s
/// own default (15 minutes) — M2 carries no `--window` flag.
pub async fn run(
    mut rx: UnboundedReceiver<SessionEvent>,
    health_rx: HealthReceiver,
    agentgrid_version: &str,
) -> io::Result<()> {
    let mut live = LiveState::new();
    let window = WindowState::new().as_window();

    let stdout = io::stdout();
    let mut handle = stdout.lock();

    let mut sequence: u64 = 0;
    let mut previous: Option<SnapshotCore> = None;

    // Held across every iteration (never reconstructed) so a SIGINT that
    // arrives while `build_turn` is running, or during any iteration whose
    // `select!` picks the sleep arm, is never missed. A prior version called
    // `tokio::signal::ctrl_c()` fresh inside `select!` each iteration; the
    // losing arm's future is dropped when `select!` returns, so a signal
    // landing in the gap between that drop and the next iteration's fresh
    // registration could be lost — reproduced as a real, indefinite hang
    // (escalation-T05.md, ~20% of runs of the idle-case process-level test).
    // Pinning once and selecting on `&mut sigint` polls the same underlying
    // registration for the whole process lifetime; `select!` only ever drops
    // the borrow, never the future it borrows from.
    let mut sigint = std::pin::pin!(tokio::signal::ctrl_c());

    // T07: SIGTERM follows the identical shape. `signal(SignalKind::
    // terminate())` registers the handler exactly once, here, before the
    // loop; the one `recv()` future it produces is pinned once and selected
    // on `&mut sigterm` below — never reconstructed per iteration, same as
    // `sigint` above and for the same reason (the escalation-T05 fix this
    // task must not regress). Like `ctrl_c()`, this future only ever needs
    // to resolve once: the loop returns as soon as either signal arrives.
    let mut sigterm_signal =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let mut sigterm = std::pin::pin!(sigterm_signal.recv());

    loop {
        let (core, record) = build_turn(
            &mut live,
            &mut rx,
            &health_rx,
            window,
            previous.as_ref(),
            sequence + 1,
            agentgrid_version,
        );

        if let Some(record) = record {
            sequence += 1;
            write_line(&mut handle, &record)?;
            previous = Some(core);
        }

        // R9: the adapter event channel disconnecting (every sender
        // dropped) is this task's chosen unrecoverable runtime failure —
        // no adapter can ever report another event, so continuing the wake
        // loop would spin forever with no observable error (R49's
        // observability contract otherwise unmet). Checked after the
        // ordinary emit decision above so a legitimate final snapshot is
        // never dropped in favor of the error record on the same turn.
        if channel_should_be_treated_as_disconnected(&mut rx) {
            sequence += 1;
            let error = dto::build_error(
                sequence,
                agentgrid_version,
                "agent event channel disconnected: no harness adapter can report further events"
                    .to_string(),
                Timestamp::now(),
            );
            write_error_line(&mut handle, &error)?;
            return Err(io::Error::other(
                "json_stream: adapter event channel disconnected",
            ));
        }

        tokio::select! {
            _ = &mut sigint => return emit_shutdown_and_exit(&mut handle, &mut sequence, agentgrid_version),
            _ = &mut sigterm => return emit_shutdown_and_exit(&mut handle, &mut sequence, agentgrid_version),
            _ = tokio::time::sleep(change_detect::WAKE_INTERVAL) => {}
        }
    }
}

/// R11: writes and flushes exactly one `shutdown` record before `run`
/// returns `Ok(())` on either signal — `sequence` is the same counter
/// `run`'s ordinary emit path advances, incremented by one here so it
/// continues from wherever the loop left it (no reset, no skip). Shared by
/// both the SIGINT and SIGTERM `select!` arms so the two signals can never
/// diverge in shape.
fn emit_shutdown_and_exit<W: Write>(
    writer: &mut W,
    sequence: &mut u64,
    agentgrid_version: &str,
) -> io::Result<()> {
    *sequence += 1;
    let record = dto::build_shutdown(*sequence, agentgrid_version, Timestamp::now());
    match write_shutdown_line(writer, &record) {
        Ok(()) => Ok(()),
        // FALLBACK-OK: a reader that has already stopped reading stdout
        // (closed its end of the pipe) is not a shutdown-handling failure —
        // R11's contract is "SIGINT/SIGTERM exits 0", not "guarantees
        // delivery to a reader that already hung up". Any other write
        // failure still propagates as a real error.
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(e) => Err(e),
    }
}

/// One turn of the event loop (R38 — one drain-batch is one recomputed
/// state): drains whatever `SessionEvent`s have arrived on `rx` since the
/// last turn into `live`, builds this turn's comparable core (T03), and —
/// only when [`change_detect::should_emit`] says the core differs from
/// `previous` — builds the full wire record at `candidate_sequence`.
/// Returns the freshly built core unconditionally (the caller's next
/// `previous`) and the record only on an emit decision; this function
/// performs no I/O and owns no `sequence` state of its own (the caller
/// does, per `change_detect`'s own `EXPECTS`).
fn build_turn(
    live: &mut LiveState,
    rx: &mut UnboundedReceiver<SessionEvent>,
    health_rx: &HealthReceiver,
    window: Window,
    previous: Option<&SnapshotCore>,
    candidate_sequence: u64,
    agentgrid_version: &str,
) -> (SnapshotCore, Option<SnapshotRecord>) {
    live.apply_events(drain(rx));

    let now = Timestamp::now();
    let raw_health = *health_rx.borrow();
    let health = HealthSnapshot::derive(&raw_health, Instant::now());
    let sessions = live.snapshots();
    let naming = live.naming();

    let core = comparable::build_snapshot_core(
        sessions.clone(),
        naming,
        window,
        &health,
        now,
        agentgrid_version,
    );

    let record = if change_detect::should_emit(previous, &core) {
        Some(dto::build_snapshot(
            sessions,
            naming,
            window,
            &health,
            now,
            candidate_sequence,
            agentgrid_version,
        ))
    } else {
        None
    };

    (core, record)
}

/// Serializes `record` as one JSON line, terminated by `\n` and flushed —
/// generic over `Write` so the "exactly one flushed line" discipline is
/// unit-testable against an in-memory buffer without a real stdout handle.
fn write_line<W: Write>(writer: &mut W, record: &SnapshotRecord) -> io::Result<()> {
    serde_json::to_writer(&mut *writer, record).map_err(io::Error::other)?;
    writer.write_all(b"\n")?;
    writer.flush()
}

/// Same discipline as [`write_line`] (one flushed, newline-terminated JSON
/// line), for `error` records (R8/R9). A separate function rather than a
/// generic `write_line<T: Serialize>` so [`write_line`]'s existing R32-R39
/// emission code is never touched by this task (T06's Boundaries).
fn write_error_line<W: Write>(writer: &mut W, record: &ErrorRecord) -> io::Result<()> {
    serde_json::to_writer(&mut *writer, record).map_err(io::Error::other)?;
    writer.write_all(b"\n")?;
    writer.flush()
}

/// Same discipline as [`write_line`]/[`write_error_line`] (one flushed,
/// newline-terminated JSON line), for `shutdown` records (R11).
fn write_shutdown_line<W: Write>(writer: &mut W, record: &ShutdownRecord) -> io::Result<()> {
    serde_json::to_writer(&mut *writer, record).map_err(io::Error::other)?;
    writer.write_all(b"\n")?;
    writer.flush()
}

/// R9's real production condition: `rx` has no sender left, so no adapter
/// can ever push another event. Calling `try_recv` again right after
/// [`build_turn`]'s own `drain` (which already looped to `Empty`/
/// `Disconnected`) is safe and cheap — `rx` is single-consumer and nothing
/// else reads from it between the two calls, so the same `Disconnected`
/// state (if any) is still there to observe; this never touches `drain`
/// or `build_turn` itself.
///
/// OR'd with [`inject_channel_closed_failure`]'s test-only override, so a
/// process-level test can exercise this exact branch deterministically
/// without needing a real adapter task to die first.
fn channel_should_be_treated_as_disconnected(rx: &mut UnboundedReceiver<SessionEvent>) -> bool {
    matches!(
        rx.try_recv(),
        Err(tokio::sync::mpsc::error::TryRecvError::Disconnected)
    ) || inject_channel_closed_failure()
}

/// `DASHBOARD_JSON_INJECT_FAILURE=channel-closed` — T06's failure-injection
/// mechanism (delivery-profile.md v1.1 M3's flagged known gap: no mock/
/// injectable failure point existed before this task). Forces `run`'s R9
/// unrecoverable-runtime-failure branch to fire on the next turn without
/// requiring a real harness-adapter task to panic/exit first. Narrow and
/// production-inert: unset (the default for every real invocation), this
/// function always returns `false` and changes nothing. See
/// `crates/dashboard/CLAUDE.md` for the one-line doc entry (same style as
/// `DASHBOARD_DISABLE_QUOTA`, `crates/dashboard/src/quota/mod.rs`).
fn inject_channel_closed_failure() -> bool {
    is_channel_closed_injection(
        std::env::var("DASHBOARD_JSON_INJECT_FAILURE")
            .ok()
            .as_deref(),
    )
}

/// Pure predicate split out from [`inject_channel_closed_failure`] so tests
/// exercise it directly instead of mutating the process-global
/// `DASHBOARD_JSON_INJECT_FAILURE` env var — same rationale as `quota::
/// parse_disabled`: `cargo test`'s default parallelism makes set/remove-var
/// races a genuine, intermittent failure, not a hypothetical one.
fn is_channel_closed_injection(value: Option<&str>) -> bool {
    value == Some("channel-closed")
}

/// Non-blocking drain of whatever `SessionEvent`s have already arrived on
/// `rx`. Mirrors `shell::app`'s own private `drain` helper — that one
/// isn't reusable from here (private fn in a `must not touch` module), and
/// the loop itself carries no classification/layout judgment for R41 to
/// apply to.
fn drain(rx: &mut UnboundedReceiver<SessionEvent>) -> Vec<SessionEvent> {
    let mut events = Vec::new();
    while let Ok(event) = rx.try_recv() {
        events.push(event);
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::health_channel;
    use crate::snapshot::{
        AttentionState, HarnessKind, ObservationStatus, ProjectId, SessionId, SessionSnapshot,
    };
    use std::path::PathBuf;

    const OPENCODE: HarnessKind = HarnessKind("opencode");

    fn fixture_snapshot(id: &str) -> SessionSnapshot {
        SessionSnapshot {
            session_id: SessionId::new(OPENCODE, id),
            project_id: ProjectId::from_canonical(PathBuf::from("/tmp/proj")),
            observation: ObservationStatus::Current,
            parent_id: None,
            attention: AttentionState::running_at(Timestamp::from_epoch_millis(900_000)),
            current_action: None,
            wire_title: None,
            model: None,
            usage: None,
            final_assistant_text: None,
            last_user_prompt: None,
            files_touched: vec![],
            recent_actions: vec![],
            created_at: Timestamp::from_epoch_millis(800_000),
            last_updated: Timestamp::from_epoch_millis(900_000),
        }
    }

    fn window() -> Window {
        WindowState::new().as_window()
    }

    /// Proves the drain -> `LiveState` -> `build_snapshot` plumbing this
    /// module owns actually runs, and that the first turn (no previous
    /// core) always emits (R32).
    #[test]
    fn first_turn_reflects_events_already_on_the_channel_and_always_emits() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        tx.send(SessionEvent::Snapshot(Box::new(fixture_snapshot("a"))))
            .unwrap();
        tx.send(SessionEvent::Snapshot(Box::new(fixture_snapshot("b"))))
            .unwrap();
        let (_opencode_reporter, _claude_reporter, _omp_reporter, health_rx) = health_channel();
        let mut live = LiveState::new();

        let (_core, record) = build_turn(
            &mut live,
            &mut rx,
            &health_rx,
            window(),
            None,
            1,
            "0.1.0-test",
        );

        let record = record.expect("no previous core must always emit");
        assert_eq!(record.schema_version, 3);
        assert_eq!(record.record_type, "snapshot");
        assert_eq!(record.sequence, 1);
        assert_eq!(record.agentgrid_version, "0.1.0-test");
        assert_eq!(record.inventory.sessions.len(), 2);
    }

    /// R7: zero events on the channel is a valid, complete result — not a
    /// panic or an empty-vs-error distinction this function has to make.
    #[test]
    fn first_turn_with_no_events_is_a_valid_empty_snapshot() {
        let (_tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
        let (_opencode_reporter, _claude_reporter, _omp_reporter, health_rx) = health_channel();
        let mut live = LiveState::new();

        let (_core, record) = build_turn(
            &mut live,
            &mut rx,
            &health_rx,
            window(),
            None,
            1,
            "0.1.0-test",
        );

        let record = record.expect("no previous core must always emit");
        assert!(record.inventory.sessions.is_empty());
        assert!(record.layout.projects.is_empty());
    }

    /// The M2 wiring itself: a second turn with nothing new on the channel
    /// and no state change must not emit, and must not disturb the
    /// caller's `sequence` — the loop's own contract with `change_detect`,
    /// distinct from `change_detect`'s own unit tests of `should_emit` in
    /// isolation.
    #[test]
    fn second_turn_with_unchanged_state_does_not_emit() {
        let (_tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
        let (_opencode_reporter, _claude_reporter, _omp_reporter, health_rx) = health_channel();
        let mut live = LiveState::new();

        let (first_core, first_record) = build_turn(
            &mut live,
            &mut rx,
            &health_rx,
            window(),
            None,
            1,
            "0.1.0-test",
        );
        assert!(first_record.is_some());

        let (second_core, second_record) = build_turn(
            &mut live,
            &mut rx,
            &health_rx,
            window(),
            Some(&first_core),
            2,
            "0.1.0-test",
        );
        assert!(
            second_record.is_none(),
            "an unchanged turn must not emit a second line"
        );
        assert_eq!(second_core, first_core);
    }

    /// A real event arriving between turns changes inventory membership —
    /// R33/R38 exercised through the sink's own wiring: the second turn
    /// must emit, with `sequence` advanced by exactly one.
    #[test]
    fn second_turn_emits_when_a_new_event_changes_state() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let (_opencode_reporter, _claude_reporter, _omp_reporter, health_rx) = health_channel();
        let mut live = LiveState::new();

        let (first_core, first_record) = build_turn(
            &mut live,
            &mut rx,
            &health_rx,
            window(),
            None,
            1,
            "0.1.0-test",
        );
        let first_record = first_record.unwrap();
        assert!(first_record.inventory.sessions.is_empty());

        tx.send(SessionEvent::Snapshot(Box::new(fixture_snapshot("new"))))
            .unwrap();

        let (second_core, second_record) = build_turn(
            &mut live,
            &mut rx,
            &health_rx,
            window(),
            Some(&first_core),
            2,
            "0.1.0-test",
        );
        let second_record =
            second_record.expect("a new session entering inventory must trigger emission");
        assert_eq!(second_record.sequence, 2);
        assert_eq!(second_record.inventory.sessions.len(), 1);
        assert_ne!(second_core, first_core);
    }

    /// R2/R45/R4: exactly one flushed, newline-terminated JSON line — the
    /// discipline `write_line` owns, proven against a buffer deleting the
    /// trailing `write_all(b"\n")` or double-writing would fail.
    #[test]
    fn write_line_emits_exactly_one_flushed_json_line() {
        let (_opencode_reporter, _claude_reporter, _omp_reporter, health_rx) = health_channel();
        let (_tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
        let mut live = LiveState::new();
        let (_core, record) = build_turn(
            &mut live,
            &mut rx,
            &health_rx,
            window(),
            None,
            1,
            "0.1.0-test",
        );
        let record = record.unwrap();

        let mut buf = Vec::new();
        write_line(&mut buf, &record).expect("write to an in-memory buffer never fails");

        let text = String::from_utf8(buf).expect("output is valid UTF-8");
        assert_eq!(text.matches('\n').count(), 1, "exactly one line");
        assert!(text.ends_with('\n'), "newline-terminated");
        let value: serde_json::Value =
            serde_json::from_str(text.trim_end()).expect("the line is valid JSON");
        assert_eq!(value["schema_version"], 3);
        assert_eq!(value["type"], "snapshot");
    }

    /// R9: a real disconnect (every sender dropped) must be observable
    /// after `drain`'s own loop already ran to completion — proves the
    /// two-call sequence (`drain`'s internal `try_recv` loop, then this
    /// module's own follow-up `try_recv`) still sees `Disconnected`,
    /// without `drain`/`build_turn` needing to report it themselves.
    #[test]
    fn channel_disconnect_is_observed_after_drain_already_ran() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
        drop(tx);

        let drained = drain(&mut rx);
        assert!(drained.is_empty());
        assert!(channel_should_be_treated_as_disconnected(&mut rx));
    }

    /// An open, merely-empty channel must never be mistaken for a
    /// disconnected one (R9 must not fire on ordinary idle turns).
    #[test]
    fn open_empty_channel_is_not_treated_as_disconnected() {
        let (_tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
        assert!(!channel_should_be_treated_as_disconnected(&mut rx));
    }

    /// The injection predicate only ever recognizes its one documented
    /// value; unset/unrecognized values must never change behavior
    /// (T06's "production-inert when unset" requirement).
    #[test]
    fn injection_predicate_recognizes_only_its_documented_value() {
        assert!(is_channel_closed_injection(Some("channel-closed")));
        assert!(!is_channel_closed_injection(None));
        assert!(!is_channel_closed_injection(Some("")));
        assert!(!is_channel_closed_injection(Some("anything-else")));
    }

    /// R8/R9/R49: same one-flushed-line discipline as `write_line`, for
    /// `error` records.
    #[test]
    fn write_error_line_emits_exactly_one_flushed_json_line() {
        let record = dto::build_error(
            2,
            "0.1.0-test",
            "adapter channel disconnected".to_string(),
            Timestamp::from_epoch_millis(1_000_000),
        );

        let mut buf = Vec::new();
        write_error_line(&mut buf, &record).expect("write to an in-memory buffer never fails");

        let text = String::from_utf8(buf).expect("output is valid UTF-8");
        assert_eq!(text.matches('\n').count(), 1, "exactly one line");
        assert!(text.ends_with('\n'), "newline-terminated");
        let value: serde_json::Value =
            serde_json::from_str(text.trim_end()).expect("the line is valid JSON");
        assert_eq!(value["schema_version"], 3);
        assert_eq!(value["type"], "error");
        assert_eq!(value["sequence"], 2);
    }

    /// R11/R45/R49: same one-flushed-line discipline as `write_line`/
    /// `write_error_line`, for `shutdown` records.
    #[test]
    fn write_shutdown_line_emits_exactly_one_flushed_json_line() {
        let record = dto::build_shutdown(5, "0.1.0-test", Timestamp::from_epoch_millis(1_000_000));

        let mut buf = Vec::new();
        write_shutdown_line(&mut buf, &record).expect("write to an in-memory buffer never fails");

        let text = String::from_utf8(buf).expect("output is valid UTF-8");
        assert_eq!(text.matches('\n').count(), 1, "exactly one line");
        assert!(text.ends_with('\n'), "newline-terminated");
        let value: serde_json::Value =
            serde_json::from_str(text.trim_end()).expect("the line is valid JSON");
        assert_eq!(value["schema_version"], 3);
        assert_eq!(value["type"], "shutdown");
        assert_eq!(value["sequence"], 5);
    }

    /// R11: `emit_shutdown_and_exit` advances the caller's own `sequence`
    /// counter by exactly one, continuing from wherever it was — not
    /// resetting and not skipping — the same discipline `run`'s ordinary
    /// emit path applies.
    #[test]
    fn emit_shutdown_and_exit_advances_sequence_by_exactly_one() {
        let mut sequence: u64 = 3;
        let mut buf = Vec::new();

        emit_shutdown_and_exit(&mut buf, &mut sequence, "0.1.0-test")
            .expect("write to an in-memory buffer never fails");

        assert_eq!(sequence, 4, "sequence continues from where it was, +1");
        let text = String::from_utf8(buf).unwrap();
        let value: serde_json::Value = serde_json::from_str(text.trim_end()).unwrap();
        assert_eq!(value["sequence"], 4);
        assert_eq!(value["type"], "shutdown");
    }

    /// R10: a degraded harness source (opencode `Unavailable` — the same
    /// state `health::derive_opencode` starts every process in, per
    /// `health.rs`'s own `startup_is_unavailable` test) must flow into the
    /// snapshot's `HealthDto` facet, never anywhere near the R9 error path
    /// above — `channel_should_be_treated_as_disconnected` takes no health
    /// input at all, so this is a structural guarantee; this test proves
    /// the health side of that boundary still produces a well-formed
    /// `snapshot` record rather than asserting a negative about code it
    /// cannot call.
    #[test]
    fn degraded_health_state_reaches_the_snapshot_never_an_error_record() {
        let (_tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
        let (_opencode_reporter, _claude_reporter, _omp_reporter, health_rx) = health_channel();
        let mut live = LiveState::new();

        // No `note_frame` call: `derive_opencode`'s default `RawObs` yields
        // `OpencodeState::Unavailable`, a degraded harness source from the
        // first turn on.
        let (_core, record) = build_turn(
            &mut live,
            &mut rx,
            &health_rx,
            window(),
            None,
            1,
            "0.1.0-test",
        );

        let record = record.expect("no previous core must always emit");
        assert_eq!(record.record_type, "snapshot");
        assert_eq!(
            record.health.opencode.state,
            dto::OpencodeStateDto::Unavailable
        );
    }
}
