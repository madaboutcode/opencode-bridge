//! T06 process/unit-level proof (`tasks/2026-09-18-agentgrid-json-state-
//! stream/contracts/T06-failure-injection-and-error-records.md`):
//! `agentgrid --json`'s two failure paths (R8 startup/pairing failure, R9
//! unrecoverable runtime failure) and the R10 degradation boundary.
//!
//! R8 spawns the real built binary with `OPENCODE2_BIN` pointed at a path
//! that cannot exist — an env var `opencode_client::resolve_bin` already
//! reads (`crates/opencode-client/src/opencode.rs`, pre-existing, not part
//! of this task's own failure-injection mechanism), giving a deterministic
//! pairing failure with no real opencode2 service needed.
//!
//! R9 spawns the real built binary against a real opencode2 pairing (same
//! requirement as `json_stream_cli.rs`'s existing tests — needs
//! `opencode2 service start` reachable) with this task's own injection
//! mechanism, `DASHBOARD_JSON_INJECT_FAILURE=channel-closed`
//! (`crates/dashboard/src/json_stream/sink.rs`'s
//! `inject_channel_closed_failure`), forcing the R9 branch to fire on the
//! very first turn without needing a real harness-adapter task to die.
//!
//! R10 is exercised in-process against the public API
//! (`dashboard::json_stream::build_snapshot`) rather than as a third
//! subprocess: the chosen R9 failure condition (`rx` disconnect) has no
//! data dependency on harness health at all, so no combination of harness
//! degradation can reach it — a structural guarantee, not a race to
//! reproduce over a real subprocess's stdout. This test proves the health
//! side of that boundary: a degraded harness source still produces a
//! well-formed `snapshot` record, never an `error` record.
//!
//! CONTRACT: json_stream failure paths (requirements R8, R9, R10, R13, R45,
//! R49)

#![cfg(unix)]

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// Generous enough for a spawn failure (R8, no real pairing needed) or a
/// real opencode2 pairing round trip (R9); bounded so a hung process fails
/// the test instead of the suite.
const EXIT_TIMEOUT: Duration = Duration::from_secs(15);

/// R8: a startup/pairing failure under `--json` writes exactly one `error`
/// record to stdout, then exits nonzero. `OPENCODE2_BIN` points at a path
/// guaranteed not to exist, so `opencode_client::pair`'s
/// `tokio::process::Command::new(bin).arg("pair").output()` fails at spawn
/// time — deterministic, no real opencode2 service required.
#[test]
fn json_flag_startup_failure_emits_one_error_record_and_exits_nonzero() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_agentgrid"))
        .arg("--json")
        .env(
            "OPENCODE2_BIN",
            "/definitely/does/not/exist/opencode2-binary-for-t06-r8-test",
        )
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn agentgrid --json with a broken OPENCODE2_BIN");

    let (stdout, exit_status) = read_stdout_to_end_and_wait(&mut child);

    let lines: Vec<&str> = stdout.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(
        lines.len(),
        1,
        "R8: exactly one stdout line expected, got: {stdout:?}"
    );

    let value: serde_json::Value =
        serde_json::from_str(lines[0]).expect("R45: the line must be valid JSON");
    assert_eq!(value["schema_version"], 3, "R13 envelope: schema_version");
    assert_eq!(value["type"], "error", "R8: record type must be error");
    assert_eq!(value["sequence"], 1, "R13 envelope: sequence");
    assert!(
        value["emitted_at"].as_str().is_some_and(|s| !s.is_empty()),
        "R13 envelope: emitted_at present"
    );
    assert!(
        value["agentgrid_version"]
            .as_str()
            .is_some_and(|s| !s.is_empty()),
        "R13 envelope: agentgrid_version present"
    );
    assert!(
        value["message"].as_str().is_some_and(|s| !s.is_empty()),
        "R49: the error record must carry a non-empty diagnostic message"
    );

    assert!(
        !exit_status.success(),
        "R8: a startup/pairing failure must exit nonzero, got {exit_status:?}"
    );
}

/// R9: forces the adapter event channel's disconnect branch
/// (`DASHBOARD_JSON_INJECT_FAILURE=channel-closed`) against a real
/// opencode2 pairing. Requires `opencode2 service start` reachable, same as
/// `json_stream_cli.rs`'s existing process-level tests.
#[test]
fn json_flag_injected_channel_disconnect_emits_an_error_record_and_exits_nonzero() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_agentgrid"))
        .arg("--json")
        .env("DASHBOARD_JSON_INJECT_FAILURE", "channel-closed")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn agentgrid --json with the R9 injection env var set");

    let (stdout, exit_status) = read_stdout_to_end_and_wait(&mut child);

    let lines: Vec<&str> = stdout.lines().filter(|l| !l.is_empty()).collect();
    assert!(
        !lines.is_empty(),
        "expected at least one stdout line (the error record), got none — \
         requires a real opencode2 pairing (`opencode2 service start`); \
         stdout was: {stdout:?}"
    );

    // R45: every line on stdout, including any snapshot(s) emitted before
    // the injected failure fired, must be valid JSON.
    let values: Vec<serde_json::Value> = lines
        .iter()
        .map(|l| serde_json::from_str(l).expect("every stdout line must be valid JSON"))
        .collect();

    let last = values.last().expect("at least one line");
    assert_eq!(
        last["type"], "error",
        "R9: the last record before exit must be the injected failure's error record, \
         full stdout: {stdout:?}"
    );
    assert_eq!(last["schema_version"], 3, "R13 envelope: schema_version");
    assert!(
        last["sequence"].as_u64().is_some(),
        "R13 envelope: sequence"
    );
    assert!(
        last["emitted_at"].as_str().is_some_and(|s| !s.is_empty()),
        "R13 envelope: emitted_at present"
    );
    assert!(
        last["message"].as_str().is_some_and(|s| !s.is_empty()),
        "R49: the error record must carry a non-empty diagnostic message"
    );
    assert_eq!(
        values.iter().filter(|v| v["type"] == "error").count(),
        1,
        "exactly one error record must be emitted, full stdout: {stdout:?}"
    );

    assert!(
        !exit_status.success(),
        "R9: an unrecoverable runtime failure must exit nonzero, got {exit_status:?}"
    );
}

/// R10: a degraded harness source (opencode `Unavailable` — the state
/// `health::derive_opencode` yields before any frame/sweep observation is
/// ever reported) must flow into the snapshot's `HealthDto` facet, never an
/// `error` record. Exercised directly against the public mapping function
/// rather than a subprocess (see this file's module doc comment for why).
#[test]
fn degraded_harness_health_is_a_snapshot_field_never_an_error_record() {
    use dashboard::health::{ClaudeState, HealthSnapshot, OmpState, OpencodeState};
    use dashboard::json_stream::build_snapshot;
    use dashboard::json_stream::dto::OpencodeStateDto;
    use dashboard::shell::window::Window;
    use dashboard::{NamingClaimMap, Timestamp};

    let degraded_health = HealthSnapshot {
        opencode_state: OpencodeState::Unavailable,
        claude_state: ClaudeState::Unavailable,
        omp_state: OmpState::Unavailable,
        frame_age: None,
        claude_envelope_age: None,
    };
    let naming = NamingClaimMap::new();

    let record = build_snapshot(
        Vec::new(),
        &naming,
        Window::Minutes(15),
        &degraded_health,
        Timestamp::now(),
        1,
        "0.1.0-test",
    );

    assert_eq!(
        record.record_type, "snapshot",
        "R10: a degraded harness source must never produce an error record"
    );
    assert_eq!(record.health.opencode.state, OpencodeStateDto::Unavailable);
}

/// Reads `child`'s stdout to EOF on a background thread while waiting (with
/// a bound) for the process to exit on its own — neither R8 nor R9 needs a
/// signal sent to it, unlike `json_stream_cli.rs`'s SIGINT test.
fn read_stdout_to_end_and_wait(
    child: &mut std::process::Child,
) -> (String, std::process::ExitStatus) {
    let mut stderr = child.stderr.take().expect("stderr piped");
    let (stderr_tx, stderr_rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = String::new();
        let _ = stderr.read_to_string(&mut buf);
        let _ = stderr_tx.send(buf);
    });

    let mut stdout = child.stdout.take().expect("stdout piped");
    let (stdout_tx, stdout_rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = String::new();
        let _ = stdout.read_to_string(&mut buf);
        let _ = stdout_tx.send(buf);
    });

    let status = wait_with_timeout(child, EXIT_TIMEOUT).unwrap_or_else(|| {
        let _ = child.kill();
        let _ = child.wait();
        let stderr_out = stderr_rx
            .recv_timeout(Duration::from_secs(2))
            .unwrap_or_default();
        panic!("agentgrid --json did not exit within {EXIT_TIMEOUT:?}; stderr was: {stderr_out:?}")
    });

    let stdout = stdout_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("stdout reader thread must finish after the process exits");

    (stdout, status)
}

/// `Child::wait` has no built-in timeout; poll `try_wait` instead of
/// spawning a second waiter thread racing this one's own `child.kill()`
/// cleanup on the timeout path.
fn wait_with_timeout(
    child: &mut std::process::Child,
    timeout: Duration,
) -> Option<std::process::ExitStatus> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Some(status);
        }
        if std::time::Instant::now() >= deadline {
            return None;
        }
        thread::sleep(Duration::from_millis(20));
    }
}
