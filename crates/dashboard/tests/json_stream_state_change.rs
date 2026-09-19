//! M2 process-level proof for T05 (`tasks/2026-09-18-agentgrid-json-state-
//! stream/contracts/T05-emission-loop-wiring.md`): spawns the real built
//! `agentgrid --json` binary and drives an actual state change from outside
//! the process — not a synthetic fixture — via the same Claude-hook Unix
//! socket path `claude_runtime.rs` already proves end to end
//! (`agentgrid claude-hook` subprocess -> `DASHBOARD_CLAUDE_SOCKET` ->
//! listener -> live `ClaudeAdapter` -> `SessionEvent::Snapshot`). This is
//! the one real external trigger this crate's test infrastructure offers
//! today: there is no controllable fixture session source for the OpenCode
//! side (`delivery-profile.md` v1.1's M3 "Known Gap" — a mock
//! `HarnessAdapter` is explicitly deferred to M3), so the Claude hook path
//! is the only externally-drivable state change available at M2.
//!
//! Like `json_stream_cli.rs`, `--json` still requires a real opencode2
//! pairing (`main.rs`'s exact TUI-path setup, R50's "no shortcut") — this
//! test needs `opencode2 service start` reachable the same way running
//! `agentgrid` interactively would.
//!
//! CONTRACT: json_stream state-change loop (requirements R32-R39, R45)

#![cfg(unix)]

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// Generous enough for a real opencode2 pairing round trip; bounded so a
/// hung process fails the test instead of the suite.
const FIRST_LINE_TIMEOUT: Duration = Duration::from_secs(15);
/// `change_detect::WAKE_INTERVAL` is `pub(crate)` (T04), unreachable from
/// this external test crate — 2 seconds per that module's own doc comment,
/// so a second line after a real change must arrive within a few wake
/// cycles of margin.
const SECOND_LINE_TIMEOUT: Duration = Duration::from_secs(10);
/// For the negative case: longer than one wake cycle, short enough to keep
/// the suite fast.
const IDLE_WINDOW: Duration = Duration::from_secs(5);
const EXIT_TIMEOUT: Duration = Duration::from_secs(10);
/// Longer than one wake cycle: the per-line gap `settle` waits for before
/// concluding no further startup-transient line is coming.
const SETTLE_QUIET: Duration = Duration::from_secs(3);
/// Bounds `settle`'s loop so a pathologically flapping health state fails
/// the test loudly (via a stale sequence-number assertion downstream)
/// instead of hanging the suite.
const MAX_SETTLE_LINES: usize = 5;

/// A unique-per-test socket path, removed on drop — same isolation
/// approach as `claude_runtime.rs`'s own `TempSocket`, kept local to this
/// file since integration test files are separate compilation units and
/// cannot share it. Deliberately under `/tmp` directly rather than
/// `std::env::temp_dir()` (`/var/folders/.../T/` on macOS) with a short
/// prefix: `AF_UNIX`'s `sun_path` is limited to ~104 bytes on macOS, and
/// `std::env::temp_dir()`'s own long base plus a descriptive name already
/// sits within a few bytes of that limit in `claude_runtime.rs` — this
/// file's original, more descriptive prefix silently exceeded it, which
/// made `ClaudeListener::bind()` fail (a caught, logged-and-continue
/// failure in `main.rs`, never a test-visible error) and left every hook
/// trigger below with nowhere to deliver to.
struct TempSocket(PathBuf);

impl TempSocket {
    fn new(name: &str) -> Self {
        let path =
            PathBuf::from("/tmp").join(format!("dst-jsc-{}-{name}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempSocket {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Spawns `agentgrid --json` with `DASHBOARD_CLAUDE_SOCKET` pinned to
/// `socket` (isolating this test's Claude listener from any other
/// `agentgrid` instance on the machine), and returns the child plus
/// channels streaming its stdout lines and its collected stderr.
struct JsonProcess {
    child: std::process::Child,
    lines: mpsc::Receiver<String>,
    stderr: mpsc::Receiver<String>,
}

fn spawn_json_process(socket: &Path) -> JsonProcess {
    let mut child = Command::new(env!("CARGO_BIN_EXE_agentgrid"))
        .arg("--json")
        .env("DASHBOARD_CLAUDE_SOCKET", socket)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn agentgrid --json");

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
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    if line_tx.send(line).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    JsonProcess {
        child,
        lines: line_rx,
        stderr: stderr_rx,
    }
}

fn recv_line(proc: &JsonProcess, timeout: Duration, context: &str) -> serde_json::Value {
    let line = proc.lines.recv_timeout(timeout).unwrap_or_else(|_| {
        let stderr_out = proc
            .stderr
            .recv_timeout(Duration::from_secs(2))
            .unwrap_or_default();
        panic!("{context}: no stdout line within {timeout:?}; stderr was: {stderr_out:?}")
    });
    serde_json::from_str(line.trim_end())
        .unwrap_or_else(|e| panic!("{context}: line was not valid JSON ({e}): {line:?}"))
}

/// Drains any startup health-settling burst: pairing establishing a live
/// OpenCode SSE connection and the Claude listener finishing its bind is
/// itself a real, R33-legitimate state change (`health.opencode.state`/
/// `health.claude.state` moving off `unavailable`), independent of
/// anything a test injects — observed directly against the real built
/// binary: `sequence=1` emits at `unavailable`/`unavailable`, and a
/// `sequence=2` emission follows within one wake cycle once the real
/// connections come up. Waits up to `quiet` after each line for the next
/// one, returning once nothing new arrives within `quiet` (bounded by
/// `MAX_SETTLE_LINES` against a pathologically flapping health state).
/// Returns the last sequence number and snapshot value observed (`(1,
/// Null)` if nothing further ever arrives).
fn settle(proc: &JsonProcess, quiet: Duration) -> (u64, serde_json::Value) {
    let mut last_seq = 1u64;
    let mut last_value = serde_json::Value::Null;
    for _ in 0..MAX_SETTLE_LINES {
        match proc.lines.recv_timeout(quiet) {
            Ok(line) => {
                let value: serde_json::Value = serde_json::from_str(line.trim_end())
                    .unwrap_or_else(|e| panic!("settle: line was not valid JSON ({e}): {line:?}"));
                last_seq = value["sequence"].as_u64().expect("sequence is a u64");
                last_value = value;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                panic!("stdout reader ended unexpectedly while settling")
            }
        }
    }
    (last_seq, last_value)
}

fn sigint_and_wait_exit_zero(mut proc: JsonProcess) {
    let pid = proc.child.id();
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
        let status = proc.child.wait();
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
        "SIGINT must exit 0, got {exit_status:?}"
    );
}

/// Runs the built `agentgrid claude-hook` subprocess with a `SessionStart`
/// payload for `session_id`, targeting the same `socket` the `--json`
/// process is listening on — the real external trigger for a state change
/// (`claude_runtime.rs`'s own `run_hook` pattern).
fn trigger_new_claude_session(socket: &Path, session_id: &str) {
    let payload = serde_json::json!({
        "hook_event_name": "SessionStart",
        "session_id": session_id,
        "cwd": env!("CARGO_MANIFEST_DIR"),
    })
    .to_string();

    let mut child = Command::new(env!("CARGO_BIN_EXE_agentgrid"))
        .arg("claude-hook")
        .env("DASHBOARD_CLAUDE_SOCKET", socket)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn agentgrid claude-hook");
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(payload.as_bytes());
    }
    let output = child
        .wait_with_output()
        .expect("wait for claude-hook process");
    assert!(
        output.status.success(),
        "claude-hook must exit 0, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Positive case (T05 acceptance): a real state change — a new Claude
/// session starting, delivered through the real hook/listener/adapter path
/// — produces a second snapshot line with `sequence=2` and content
/// reflecting the change.
#[test]
fn a_real_claude_session_start_drives_sequence_2_with_the_new_session_visible() {
    let socket = TempSocket::new("state-change");
    let proc = spawn_json_process(socket.path());

    let first = recv_line(&proc, FIRST_LINE_TIMEOUT, "first snapshot");
    assert_eq!(first["sequence"], 1, "R13: first snapshot is sequence 1");

    // Drain the expected startup health-settling burst (see `settle`'s doc
    // comment) before injecting the real change under test, so a
    // legitimate pairing transient is never mistaken for — or masked by —
    // this test's own trigger.
    let (settled_seq, _settled) = settle(&proc, SETTLE_QUIET);

    trigger_new_claude_session(socket.path(), "sess-t05-state-change");

    let second = recv_line(
        &proc,
        SECOND_LINE_TIMEOUT,
        "snapshot after the real state change",
    );
    assert_eq!(
        second["sequence"],
        settled_seq + 1,
        "sequence must advance by exactly one on the real change"
    );
    let sessions = second["inventory"]["sessions"]
        .as_array()
        .expect("inventory.sessions is an array");
    assert!(
        sessions
            .iter()
            .any(|s| s["id"] == "claude:sess-t05-state-change"),
        "the newly started Claude session must be visible in the second snapshot, got: {second}"
    );

    sigint_and_wait_exit_zero(proc);
}

/// Negative case (T05 acceptance): idling through a wake interval with no
/// state change must not produce a second line.
#[test]
fn idling_through_a_wake_interval_with_no_change_emits_no_second_line() {
    let socket = TempSocket::new("idle");
    let proc = spawn_json_process(socket.path());

    let first = recv_line(&proc, FIRST_LINE_TIMEOUT, "first snapshot");
    assert_eq!(first["sequence"], 1);

    // Drain the same expected startup-settling burst as the positive case
    // (see `settle`'s doc comment) before starting the idle-window clock.
    settle(&proc, SETTLE_QUIET);

    match proc.lines.recv_timeout(IDLE_WINDOW) {
        Ok(line) => panic!("expected no second line while idle, got: {line:?}"),
        Err(mpsc::RecvTimeoutError::Timeout) => {}
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            panic!("stdout reader ended unexpectedly while idle")
        }
    }

    sigint_and_wait_exit_zero(proc);
}
