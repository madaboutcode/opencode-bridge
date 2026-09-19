//! T07 process-level proof (`tasks/2026-09-18-agentgrid-json-state-stream/
//! contracts/T07-shutdown-record-and-sigterm.md`): SIGINT and SIGTERM each
//! produce exactly one `shutdown` record (R11) as the last line on stdout
//! before the real built `agentgrid --json` binary exits 0, and SIGKILL
//! (R12) is exercised without asserting the shutdown record's presence or
//! absence.
//!
//! Same real-binary, real-opencode2-pairing requirement as
//! `json_stream_cli.rs` (R50's "no shortcut") — needs `opencode2 service
//! start` reachable.
//!
//! CONTRACT: json_stream shutdown/signal handling (requirements R11, R12,
//! R13, R45)

#![cfg(unix)]

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// Generous enough for a real opencode2 pairing round trip; bounded so a
/// hung process fails the test instead of the suite.
const FIRST_LINE_TIMEOUT: Duration = Duration::from_secs(15);
const EXIT_TIMEOUT: Duration = Duration::from_secs(10);

struct JsonProcess {
    child: Child,
    lines: mpsc::Receiver<String>,
    stderr: mpsc::Receiver<String>,
}

fn spawn_json_process() -> JsonProcess {
    let mut child = Command::new(env!("CARGO_BIN_EXE_agentgrid"))
        .arg("--json")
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

fn send_signal(pid: u32, sig: &str) {
    let status = Command::new("kill")
        .args(["-s", sig, &pid.to_string()])
        .status()
        .expect("run kill");
    assert!(
        status.success(),
        "kill -s {sig} must succeed against a live pid"
    );
}

/// Drains every remaining stdout line until the reader thread observes EOF
/// (the process closing stdout as it exits), then waits for the process
/// itself to exit and reaps it — bounded so a hang fails the test instead
/// of the suite, and so no child process is ever leaked behind a test.
fn drain_to_exit(mut proc: JsonProcess) -> (Vec<serde_json::Value>, std::process::ExitStatus) {
    let mut values = Vec::new();
    loop {
        match proc.lines.recv_timeout(EXIT_TIMEOUT) {
            Ok(line) => {
                let value: serde_json::Value = serde_json::from_str(line.trim_end())
                    .unwrap_or_else(|e| panic!("line was not valid JSON ({e}): {line:?}"));
                values.push(value);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                panic!("no further stdout activity within {EXIT_TIMEOUT:?} and no EOF observed")
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    let (wait_tx, wait_rx) = mpsc::channel();
    thread::spawn(move || {
        let status = proc.child.wait();
        let _ = wait_tx.send(status);
    });
    let status = wait_rx
        .recv_timeout(EXIT_TIMEOUT)
        .unwrap_or_else(|_| panic!("process did not exit within {EXIT_TIMEOUT:?} of stdout EOF"))
        .expect("wait on child process");
    (values, status)
}

/// R11 shared assertion for both SIGINT and SIGTERM: send `sig` right after
/// the first snapshot line, then read the rest of stdout to EOF. The
/// process must exit 0; the shutdown record must be the only one emitted,
/// must be the last line, must carry the R13 envelope, and `sequence` must
/// be contiguous across every line (settling snapshots included) with no
/// reset and no skip (R45: nothing but the shutdown record follows the
/// signal).
fn assert_signal_produces_shutdown_record_and_exits_zero(sig: &str) {
    let proc = spawn_json_process();
    let pid = proc.child.id();

    let first = recv_line(&proc, FIRST_LINE_TIMEOUT, "first snapshot");
    assert_eq!(first["type"], "snapshot");
    assert_eq!(first["sequence"], 1, "R13: first snapshot is sequence 1");

    send_signal(pid, sig);

    let (rest, status) = drain_to_exit(proc);
    let mut all = vec![first];
    all.extend(rest);

    assert!(
        status.success(),
        "{sig} must exit 0, got {status:?}, full stream: {all:?}"
    );

    let last = all.last().expect("at least the first snapshot line");
    assert_eq!(
        last["type"], "shutdown",
        "the last stdout line after {sig} must be a shutdown record, full stream: {all:?}"
    );
    assert_eq!(last["schema_version"], 1, "R13 envelope: schema_version");
    assert!(
        last["emitted_at"].as_str().is_some_and(|s| !s.is_empty()),
        "R13 envelope: emitted_at present"
    );
    assert!(
        last["agentgrid_version"]
            .as_str()
            .is_some_and(|s| !s.is_empty()),
        "R13 envelope: agentgrid_version present"
    );

    let shutdown_count = all.iter().filter(|v| v["type"] == "shutdown").count();
    assert_eq!(
        shutdown_count, 1,
        "exactly one shutdown record, full stream: {all:?}"
    );

    for (i, value) in all.iter().enumerate() {
        assert_eq!(
            value["sequence"],
            (i as u64) + 1,
            "sequence must be contiguous and monotonic across the whole stream \
             (no reset, no skip), full stream: {all:?}"
        );
    }
}

/// R11: SIGINT produces exactly one shutdown record before exiting 0.
#[test]
fn sigint_produces_exactly_one_shutdown_record_as_the_last_line_and_exits_zero() {
    assert_signal_produces_shutdown_record_and_exits_zero("INT");
}

/// R11: SIGTERM follows the same contract as SIGINT.
#[test]
fn sigterm_produces_exactly_one_shutdown_record_as_the_last_line_and_exits_zero() {
    assert_signal_produces_shutdown_record_and_exits_zero("TERM");
}

/// R12 negative case: SIGKILL bypasses any signal handler entirely, so the
/// process cannot run `emit_shutdown_and_exit` (or any of its own code)
/// before termination. This test deliberately does not read stdout further
/// or assert anything about a shutdown record's presence or absence — only
/// that this abrupt-termination case is exercised and that the process
/// actually terminates (via `wait()`, so nothing is left as a zombie).
#[test]
fn sigkill_terminates_the_process_with_no_shutdown_record_guaranteed_either_way() {
    let proc = spawn_json_process();
    let pid = proc.child.id();

    let first = recv_line(&proc, FIRST_LINE_TIMEOUT, "first snapshot");
    assert_eq!(first["type"], "snapshot");

    send_signal(pid, "KILL");

    let mut child = proc.child;
    let (wait_tx, wait_rx) = mpsc::channel();
    thread::spawn(move || {
        let status = child.wait();
        let _ = wait_tx.send(status);
    });
    let status = wait_rx
        .recv_timeout(EXIT_TIMEOUT)
        .unwrap_or_else(|_| panic!("process did not terminate within {EXIT_TIMEOUT:?} of SIGKILL"))
        .expect("wait on child process");

    assert!(
        !status.success(),
        "a SIGKILLed process must not report a successful exit status, got {status:?}"
    );
}
