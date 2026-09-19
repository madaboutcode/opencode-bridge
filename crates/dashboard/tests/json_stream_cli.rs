//! T02 process-level proof (`tasks/2026-09-18-agentgrid-json-state-stream/
//! contracts/T02-json-cli-wiring-and-first-snapshot.md`): spawns the real
//! built `agentgrid` binary — never screen-scrapes a PTY, follows the
//! `claude_runtime.rs` pattern of driving the built binary as a subprocess
//! and reading its real stdout/exit status.
//!
//! `--json` requires a real opencode2 pairing (`main.rs`'s exact TUI-path
//! setup, R50's "no shortcut") — this test needs `opencode2 service start`
//! reachable the same way running `agentgrid` interactively would, and has
//! no mock/failure-injection point yet (delivery-profile.md v1.1's M3
//! "Known Gap", not this task's to resolve).
//!
//! CONTRACT: json_stream CLI (requirements R2-R4, R7, R13, R45, R50)

#![cfg(unix)]

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// Generous enough for a real opencode2 pairing round trip; bounded so a
/// hung process fails the test instead of the suite.
const FIRST_LINE_TIMEOUT: Duration = Duration::from_secs(15);
const EXIT_TIMEOUT: Duration = Duration::from_secs(10);

#[test]
fn json_flag_emits_one_snapshot_line_and_exits_zero_on_sigint() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_agentgrid"))
        .arg("--json")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn agentgrid --json");
    let pid = child.id();

    // Drain stderr on its own thread so the child never blocks on a full
    // pipe while this test is only reading stdout; sent over a channel
    // (rather than joining a handle) so it's readable from both the
    // timeout-panic path and the ordinary assertion path below.
    let mut stderr = child.stderr.take().expect("stderr piped");
    let (stderr_tx, stderr_rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = String::new();
        let _ = stderr.read_to_string(&mut buf);
        let _ = stderr_tx.send(buf);
    });

    let stdout = child.stdout.take().expect("stdout piped");
    let (line_tx, line_rx) = mpsc::channel();
    thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        let _ = reader.read_line(&mut line);
        let _ = line_tx.send(line);
    });

    let line = line_rx
        .recv_timeout(FIRST_LINE_TIMEOUT)
        .unwrap_or_else(|_| {
            let _ = child.kill();
            let _ = child.wait();
            let stderr_out = stderr_rx
                .recv_timeout(Duration::from_secs(2))
                .unwrap_or_default();
            panic!(
                "agentgrid --json produced no stdout line within {FIRST_LINE_TIMEOUT:?} — \
             requires a real opencode2 pairing (`opencode2 service start`); \
             see this test's module doc comment. stderr was: {stderr_out:?}"
            );
        });
    assert!(!line.is_empty(), "expected a non-empty first stdout line");
    assert_eq!(
        line.matches('\n').count(),
        1,
        "expected exactly one newline-terminated line, got: {line:?}"
    );

    let value: serde_json::Value =
        serde_json::from_str(line.trim_end()).expect("first stdout line must be valid JSON");
    assert_eq!(value["schema_version"], 2, "R13 envelope: schema_version");
    assert_eq!(value["type"], "snapshot", "R13 envelope: type");
    assert_eq!(value["sequence"], 1, "R13 envelope: sequence");
    assert!(
        value["emitted_at"].as_str().is_some_and(|s| !s.is_empty()),
        "R13 envelope: emitted_at present, got {:?}",
        value["emitted_at"]
    );
    assert!(
        value["agentgrid_version"]
            .as_str()
            .is_some_and(|s| !s.is_empty()),
        "R13 envelope: agentgrid_version present, got {:?}",
        value["agentgrid_version"]
    );
    assert!(value["inventory"].is_object(), "top-level `inventory` key");
    assert!(value["layout"].is_object(), "top-level `layout` key");
    assert!(value["health"].is_object(), "top-level `health` key");

    // Send SIGINT the same way an interactive Ctrl-C would arrive — `kill`
    // rather than a new signal-sending dependency (`decisions.md`'s "lean
    // deps" convention; this workspace has no `libc`/`nix` dependency to
    // reuse for it).
    let status = Command::new("kill")
        .args(["-s", "INT", &pid.to_string()])
        .status()
        .expect("run kill -s INT");
    assert!(
        status.success(),
        "kill -s INT must succeed against a live pid"
    );

    let (wait_tx, wait_rx) = mpsc::channel();
    thread::spawn(move || {
        let status = child.wait();
        let _ = wait_tx.send(status);
    });
    let exit_status = wait_rx
        .recv_timeout(EXIT_TIMEOUT)
        .unwrap_or_else(|_| {
            panic!("agentgrid --json did not exit within {EXIT_TIMEOUT:?} of SIGINT")
        })
        .expect("wait on child process");

    assert!(
        exit_status.success(),
        "SIGINT must exit 0, got {exit_status:?}; stderr: {}",
        stderr_rx
            .recv_timeout(Duration::from_secs(2))
            .unwrap_or_default()
    );
}

/// R50 negative case: without `--json`, the binary takes the TUI path and
/// must never write the JSON envelope to stdout. Not a TUI interaction
/// test (no tty is attached here, so raw-mode entry itself may fail — that
/// is an acceptable outcome, exercised as a byproduct rather than
/// asserted directly); this only proves the flag-less path never emits
/// this crate's JSON envelope marker.
#[test]
fn without_json_flag_never_emits_the_json_envelope_on_stdout() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_agentgrid"))
        // The TUI path (no `--json`) reaches `quota::spawn_native_poller`,
        // whose `ClaudeProvider` blocks on a macOS Keychain access prompt
        // with no tty to answer it on. This test only cares about the
        // stdout envelope, not quota, so skip every native provider.
        .env("DASHBOARD_DISABLE_QUOTA", "all")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn agentgrid (no flags)");

    let mut stdout = child.stdout.take().expect("stdout piped");
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });

    // No natural termination signal to wait on here (no `q`/Esc keypress
    // to send without a real tty) — give it a bounded window to either
    // fail fast (no tty available for raw mode, the sandboxed norm) or
    // start drawing, then force it down either way.
    thread::sleep(Duration::from_millis(500));
    let _ = child.kill();
    let _ = child.wait();

    let buf = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("stdout reader thread must finish after the process is killed");
    let text = String::from_utf8_lossy(&buf);
    assert!(
        !text.contains("\"schema_version\""),
        "the TUI path (no --json) must never emit this crate's JSON envelope, got: {text}"
    );
}
