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
//! emitted line for free (R38). The error/shutdown record lifecycle is a
//! later milestone's job.
//!
//! CONTRACT: json_stream::sink (requirements R2-R4, R7, R13, R32-R39, R45)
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
//!   - [`run`] returns `Ok(())` on SIGINT — `main.rs`'s existing
//!     `Ok(()) => ExitCode::SUCCESS` handling (unchanged from the TUI
//!     path) turns that into exit code 0. No shutdown record is emitted
//!     (a later milestone's job, not an oversight here).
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
use super::dto::{self, SnapshotRecord};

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

        tokio::select! {
            _ = &mut sigint => return Ok(()),
            _ = tokio::time::sleep(change_detect::WAKE_INTERVAL) => {}
        }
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
    use crate::snapshot::{AttentionState, HarnessKind, ProjectId, SessionId, SessionSnapshot};
    use std::path::PathBuf;

    const OPENCODE: HarnessKind = HarnessKind("opencode");

    fn fixture_snapshot(id: &str) -> SessionSnapshot {
        SessionSnapshot {
            session_id: SessionId::new(OPENCODE, id),
            project_id: ProjectId::from_canonical(PathBuf::from("/tmp/proj")),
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
        let (_opencode_reporter, _claude_reporter, health_rx) = health_channel();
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
        assert_eq!(record.schema_version, 1);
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
        let (_opencode_reporter, _claude_reporter, health_rx) = health_channel();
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
        let (_opencode_reporter, _claude_reporter, health_rx) = health_channel();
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
        let (_opencode_reporter, _claude_reporter, health_rx) = health_channel();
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
        let (_opencode_reporter, _claude_reporter, health_rx) = health_channel();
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
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["type"], "snapshot");
    }
}
