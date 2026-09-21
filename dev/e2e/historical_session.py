#!/usr/bin/env python3
"""Run the intentionally-red historical OpenCode session certification gate.

This is a manual release gate, not a reusable OpenCode simulator.  It starts
the checked-in ``agentgrid`` binary in a real, fixed-size tmux PTY and gives it
one literal, isolated HTTP/SSE service through an ``opencode2 pair`` shim.  A
failure of the independent screen oracle is the expected result until the
production freshness fix lands.
"""

from __future__ import annotations

import base64
import dataclasses
import http.server
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import traceback
from typing import Callable
from urllib.parse import urlsplit


ROOT = Path(__file__).resolve().parents[2]
DEFAULT_TIMEOUT = 30.0
PTY_COLUMNS = 120
PTY_ROWS = 30
FRESH_TITLE = "FRESH-DETAIL-TITLE"
HISTORICAL_TITLE = "HISTORICAL-DETAIL-TITLE"
USERNAME = "agentgrid-e2e"
PASSWORD = "isolated-fixture"

# Exit statuses deliberately distinguish an expected semantic red from setup
# and infrastructure failures.  All are nonzero to make the Make target a
# release-blocking gate.
SEMANTIC_FAILURE = 1
SETUP_FAILURE = 2
TIMEOUT_FAILURE = 3
PROCESS_FAILURE = 4
CLEANUP_FAILURE = 5


class GateFailure(Exception):
    """A classified gate failure that should be recorded as evidence."""

    def __init__(self, category: str, message: str, status: int):
        super().__init__(message)
        self.category = category
        self.status = status


class SemanticFailure(GateFailure):
    def __init__(self, message: str):
        super().__init__("semantic assertion", message, SEMANTIC_FAILURE)


class SetupFailure(GateFailure):
    def __init__(self, message: str):
        super().__init__("setup", message, SETUP_FAILURE)


class TimeoutFailure(GateFailure):
    def __init__(self, message: str):
        super().__init__("timeout", message, TIMEOUT_FAILURE)


class ProcessFailure(GateFailure):
    def __init__(self, message: str):
        super().__init__("process", message, PROCESS_FAILURE)


@dataclasses.dataclass(frozen=True)
class FixtureSession:
    native_id: str
    created: int
    updated: int
    list_title: str
    detail_title: str
    directory: str

    def wire(self, detail: bool) -> dict[str, object]:
        # These are literal fixture facts.  In particular, the old session's
        # source timestamps remain old in both list and detail responses; the
        # oracle below never recomputes freshness from them.
        title = self.detail_title if detail else self.list_title
        return {
            "id": self.native_id,
            # An incomplete OpenCode record is the reproduced population: the
            # REST source timestamp can be hours old even though the wire
            # outcome is still open.  The production adapter must not treat a
            # metadata-only detail observation as new activity for it.
            "outcome": None,
            "time": {
                "created": self.created,
                "updated": self.updated,
                "idle": self.updated,
            },
            "cost": 0,
            "tokens": {
                "input": 11 if self.native_id == "ses_fresh" else 7,
                "output": 19 if self.native_id == "ses_fresh" else 13,
                "reasoning": 0,
                "cache": {"read": 0, "write": 0},
            },
            "title": title,
            "model": {
                "id": "fixture-model-fresh"
                if self.native_id == "ses_fresh"
                else "fixture-model-history",
                "providerID": "fixture-provider",
            },
            "location": {"directory": self.directory},
            "projectID": "fixture-project",
            "subpath": "",
        }


class FixtureState:
    """Thread-safe request ledger and response barriers for the fixture."""

    def __init__(self, sessions: list[FixtureSession]):
        self.sessions = {session.native_id: session for session in sessions}
        self.lock = threading.Lock()
        self.ledger: list[dict[str, object]] = []
        self.unexpected: list[str] = []
        self.event_connected = threading.Event()
        self.list_served = threading.Event()
        self.detail_served = {
            session.native_id: threading.Event() for session in sessions
        }
        self.stop_event = threading.Event()

    def record(
        self,
        method: str,
        request_path: str,
        status: int,
        expected: bool,
    ) -> None:
        with self.lock:
            self.ledger.append(
                {
                    "method": method,
                    "path": request_path,
                    "status": status,
                    "expected": expected,
                    "at_monotonic": round(time.monotonic(), 3),
                }
            )
            return

    def fail_unexpected(self, message: str) -> None:
        with self.lock:
            self.unexpected.append(message)
        self.stop_event.set()

    def snapshot(self) -> dict[str, object]:
        with self.lock:
            return {
                "fixture_sessions": [
                    {
                        "id": session.native_id,
                        "created": session.created,
                        "updated": session.updated,
                        "list_title": session.list_title,
                        "detail_title": session.detail_title,
                        "outcome": "open",
                    }
                    for session in self.sessions.values()
                ],
                "ledger": list(self.ledger),
                "unexpected": list(self.unexpected),
                "event_count": sum(
                    1
                    for entry in self.ledger
                    if entry["path"] == "/api/event"
                    and entry["status"] == 200
                ),
                "list_count": sum(
                    1
                    for entry in self.ledger
                    if entry["path"] == "/api/session?limit=500"
                    and entry["status"] == 200
                ),
                "detail_counts": {
                    native_id: sum(
                        1
                        for entry in self.ledger
                        if entry["path"] == f"/api/session/{native_id}"
                        and entry["status"] == 200
                    )
                    for native_id in self.sessions
                },
            }


class FixtureHandler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    @property
    def fixture(self) -> FixtureState:
        return self.server.fixture_state  # type: ignore[attr-defined]

    def log_message(self, fmt: str, *args: object) -> None:
        print(f"fixture: {fmt % args}", file=sys.stderr)

    def _authorized(self) -> bool:
        expected = "Basic " + base64.b64encode(
            f"{USERNAME}:{PASSWORD}".encode("ascii")
        ).decode("ascii")
        return self.headers.get("Authorization") == expected

    def _json(self, status: int, payload: object) -> None:
        body = json.dumps(payload, separators=(",", ":")).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(body)
        self.wfile.flush()

    def _unexpected(self, reason: str) -> None:
        self.fixture.record("GET", self.path, 500, False)
        self.fixture.fail_unexpected(reason)
        self._json(500, {"error": reason})

    def do_GET(self) -> None:  # noqa: N802 - BaseHTTPRequestHandler API
        parsed = urlsplit(self.path)
        path = parsed.path
        request_path = path
        if parsed.query:
            request_path += "?" + parsed.query

        if not self._authorized():
            self.fixture.record("GET", request_path, 401, False)
            self.fixture.fail_unexpected(f"unauthorized request: {request_path}")
            self.send_response(401)
            self.send_header("WWW-Authenticate", 'Basic realm="fixture"')
            self.send_header("Content-Length", "0")
            self.end_headers()
            return

        if path == "/api/health" and not parsed.query:
            self.fixture.record("GET", request_path, 200, True)
            self._json(200, {"data": {"healthy": True}})
            return

        if path == "/api/event" and not parsed.query:
            self.fixture.record("GET", request_path, 200, True)
            self.fixture.event_connected.set()
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Cache-Control", "no-cache")
            self.send_header("Connection", "keep-alive")
            self.end_headers()
            self.wfile.write(b": fixture-startup\n\n")
            self.wfile.flush()
            # The startup stream is deliberately silent.  It proves the real
            # SSE connection exists and carries no semantically meaningful
            # frames.  The runner waits with a bounded deadline for the
            # production adapter's own immediate reconcile/list/detail
            # behavior to serve both detail endpoints; no fixture-sent
            # lifecycle frame may trigger the detail path.
            while not self.fixture.stop_event.wait(1.0):
                try:
                    self.wfile.write(b": fixture-keepalive\n\n")
                    self.wfile.flush()
                except (BrokenPipeError, ConnectionResetError, OSError):
                    return
            return

        if path == "/api/session" and parsed.query == "limit=500":
            self.fixture.record("GET", request_path, 200, True)
            self.fixture.list_served.set()
            sessions = [session.wire(detail=False) for session in self.fixture.sessions.values()]
            self._json(200, {"data": sessions})
            return

        if path.startswith("/api/session/"):
            suffix = path[len("/api/session/") :]
            parts = suffix.split("/")
            if len(parts) == 1 and parts[0] in self.fixture.sessions:
                native_id = parts[0]
                self.fixture.record("GET", request_path, 200, True)
                self.fixture.detail_served[native_id].set()
                self._json(200, {"data": self.fixture.sessions[native_id].wire(detail=True)})
                return
            if len(parts) == 2 and parts[1] == "message" and parts[0] in self.fixture.sessions:
                self.fixture.record("GET", request_path, 200, True)
                self._json(200, {"data": []})
                return
            if len(parts) == 2 and parts[1] == "permission" and parts[0] in self.fixture.sessions:
                self.fixture.record("GET", request_path, 200, True)
                self._json(200, {"data": []})
                return

        self._unexpected(f"unexpected request: GET {request_path}")


class FixtureServer(http.server.ThreadingHTTPServer):
    allow_reuse_address = True
    daemon_threads = True
    block_on_close = False

    def __init__(self, address: tuple[str, int], state: FixtureState):
        super().__init__(address, FixtureHandler)
        self.fixture_state = state


def tmux_has_session(name: str) -> bool:
    return subprocess.run(
        ["tmux", "has-session", "-t", name],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        check=False,
    ).returncode == 0


def tmux_capture(name: str) -> str:
    result = subprocess.run(
        ["tmux", "capture-pane", "-p", "-J", "-S", "-1000", "-t", name],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode != 0:
        return f"[tmux capture failed: {result.stderr.strip()}]"
    return result.stdout


def tmux_pane_status(name: str) -> str:
    result = subprocess.run(
        ["tmux", "list-panes", "-F", "#{pane_dead}:#{pane_dead_status}", "-t", name],
        capture_output=True,
        text=True,
        check=False,
    )
    return result.stdout.strip() if result.returncode == 0 else "missing"


def wait_for(
    state: FixtureState,
    session_name: str,
    predicate: Callable[[str], bool],
    description: str,
    timeout: float = DEFAULT_TIMEOUT,
) -> str:
    deadline = time.monotonic() + timeout
    last_screen = ""
    while time.monotonic() < deadline:
        if state.unexpected:
            raise SetupFailure(state.unexpected[-1])
        if not tmux_has_session(session_name):
            raise ProcessFailure(
                f"agentgrid exited before {description}; pane={tmux_pane_status(session_name)}"
            )
        last_screen = tmux_capture(session_name)
        if predicate(last_screen):
            return last_screen
        pane = tmux_pane_status(session_name)
        if pane.startswith("1:"):
            raise ProcessFailure(
                f"agentgrid pane died before {description}; pane={pane}\n{last_screen}"
            )
        time.sleep(0.1)
    raise TimeoutFailure(f"timed out waiting for {description}\n{last_screen}")


def write_pair_shim(directory: Path, port: int) -> Path:
    shim = directory / "opencode2-shim"
    shim.write_text(
        "#!/bin/sh\n"
        'if [ "$1" != "pair" ]; then\n'
        '  echo "only pair is supported by the isolated fixture" >&2\n'
        "  exit 2\n"
        "fi\n"
        f'printf "URLs http://127.0.0.1:{port}\\nUsername {USERNAME}\\nPassword {PASSWORD}\\n"\n',
        encoding="utf-8",
    )
    shim.chmod(0o700)
    return shim


def launch_tmux(
    name: str,
    binary: Path,
    shim: Path,
    state_directory: Path,
) -> None:
    environment = [
        f"HOME={state_directory / 'home'}",
        f"XDG_CONFIG_HOME={state_directory / 'xdg-config'}",
        f"XDG_DATA_HOME={state_directory / 'xdg-data'}",
        f"XDG_STATE_HOME={state_directory / 'xdg-state'}",
        f"XDG_CACHE_HOME={state_directory / 'xdg-cache'}",
        f"OPENCODE2_BIN={shim}",
        "DASHBOARD_ICONS=plain",
        # The TUI path's native quota poller reads the macOS Keychain for a
        # Claude Code credential; that lookup is scoped to the OS login
        # session, not $HOME, so faking $HOME above does not avoid it. Skip
        # every native quota provider so this e2e run never blocks on an
        # unanswerable Keychain access prompt.
        "DASHBOARD_DISABLE_QUOTA=all",
        "RUST_LOG=off",
    ]
    command = [
        "tmux",
        "new-session",
        "-d",
        "-x",
        str(PTY_COLUMNS),
        "-y",
        str(PTY_ROWS),
        "-s",
        name,
        "env",
        *environment,
        str(binary),
        "--icons=plain",
    ]
    result = subprocess.run(command, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise SetupFailure(f"tmux launch failed: {result.stderr.strip()}")


def stop_tmux(name: str) -> None:
    if not tmux_has_session(name):
        return
    subprocess.run(
        ["tmux", "send-keys", "-t", name, "q"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        check=False,
    )
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline and tmux_has_session(name):
        time.sleep(0.1)
    if tmux_has_session(name):
        subprocess.run(
            ["tmux", "kill-session", "-t", name],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=False,
        )


def assert_screen(screen: str) -> tuple[str, dict[str, bool]]:
    checks = {
        "fresh detail title is visible": FRESH_TITLE in screen,
        "historical detail title is absent": HISTORICAL_TITLE not in screen,
        "default live count is exactly one": "1 live" in screen,
    }
    failed = [name for name, passed in checks.items() if not passed]
    if failed:
        return "semantic assertion failed: " + "; ".join(failed), checks
    # A green result before the production fix is itself a gate failure.  This
    # prevents an accidentally disconnected or weakened test from being
    # accepted merely because the command returned zero.
    return "unexpected green result before the production freshness fix", checks


def markdown_code(value: str) -> str:
    return "```text\n" + value.rstrip() + "\n```"


def write_evidence(
    evidence_path: Path,
    *,
    status: int,
    failure: str,
    category: str,
    started_at: str,
    state_snapshot: dict[str, object],
    screen: str,
    cleanup: dict[str, object],
    trace: str,
) -> None:
    checks = {
        "fresh detail title": FRESH_TITLE in screen,
        "historical detail title absent": HISTORICAL_TITLE not in screen,
        "live count 1": "1 live" in screen,
    }
    lines = [
        "# T01 pre-fix red evidence",
        "",
        "- **Command:** `make e2e-historical`",
        f"- **Started:** `{started_at}`",
        f"- **Exit status:** `{status}`",
        f"- **Failure category:** `{category}`",
        f"- **Result:** `{failure}`",
        "- **Expected current-binary result:** nonzero semantic assertion because historical detail observation makes the old session visible/count as live",
        "- **Production binary:** `target/debug/agentgrid`",
        f"- **PTY:** tmux fixed size `{PTY_COLUMNS}x{PTY_ROWS}`",
        "- **Isolation:** temporary HOME/XDG directories, temporary fixture port, generated pair shim",
        "",
        "## Literal fixture inventory",
        "",
        "The two source timestamps are authored as fixture facts. The oracle does not derive expected visibility from them or from any production helper.",
        "",
        markdown_code(json.dumps(state_snapshot.get("fixture_sessions", []), indent=2, sort_keys=True)),
        "",
        "## Barriers",
        "",
        "- `/api/event` startup stream connected: "
        + str(state_snapshot.get("event_count", 0) >= 1),
        "- exactly one `/api/session?limit=500` response: "
        + str(state_snapshot.get("list_count") == 1),
        "- detail responses: `"
        + json.dumps(state_snapshot.get("detail_counts", {}), sort_keys=True)
        + "`",
        "- fresh detail marker observed in PTY before oracle: " + str(FRESH_TITLE in screen),
        "",
        "## Independent oracle",
        "",
        "The oracle uses only literal expected titles and the rendered `1 live` marker; it does not import or reproduce production freshness, mapping, or reduction logic.",
        "",
        "| Assertion | Observed |",
        "|---|---|",
    ]
    for label, passed in checks.items():
        lines.append(f"| `{label}` | `{passed}` |")
    lines.extend(
        [
            "",
            "## Request ledger",
            "",
            markdown_code(json.dumps(state_snapshot.get("ledger", []), indent=2, sort_keys=True)),
            "",
            "## PTY capture",
            "",
            markdown_code(screen),
            "",
            "## Cleanup",
            "",
            markdown_code(json.dumps(cleanup, indent=2, sort_keys=True)),
        ]
    )
    if trace:
        lines.extend(["", "## Diagnostic trace", "", markdown_code(trace)])
    evidence_path.parent.mkdir(parents=True, exist_ok=True)
    evidence_path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def run_gate() -> int:
    started_at = time.strftime("%Y-%m-%dT%H:%M:%S%z")
    evidence_path = ROOT / "tasks/2026-09-18-agentgrid-e2e-certification/evidence/T01-pre-fix-red.md"
    state_directory = Path(tempfile.mkdtemp(prefix="agentgrid-e2e-historical-"))
    project_directory = state_directory / "project"
    project_directory.mkdir(parents=True)
    for name in ("home", "xdg-config", "xdg-data", "xdg-state", "xdg-cache"):
        (state_directory / name).mkdir()

    now_ms = int(time.time() * 1000)
    historical_ms = now_ms - (2 * 60 * 60 * 1000)
    sessions = [
        FixtureSession(
            "ses_fresh",
            now_ms - 10_000,
            now_ms - 2_000,
            "FRESH-LIST-TITLE",
            FRESH_TITLE,
            str(project_directory),
        ),
        FixtureSession(
            "ses_historical",
            historical_ms - 10_000,
            historical_ms,
            "HISTORICAL-LIST-TITLE",
            HISTORICAL_TITLE,
            str(project_directory),
        ),
    ]
    state = FixtureState(sessions)
    server = FixtureServer(("127.0.0.1", 0), state)
    server_thread = threading.Thread(target=server.serve_forever, name="fixture-http", daemon=True)
    server_thread.start()

    tmux_name = f"agentgrid-e2e-{os.getpid()}-{time.monotonic_ns()}"
    shim = write_pair_shim(state_directory, server.server_address[1])
    binary = ROOT / "target/debug/agentgrid"
    screen = ""
    status = SETUP_FAILURE
    category = "setup"
    failure = "gate did not run"
    diagnostic_trace = ""
    cleanup: dict[str, object] = {}

    try:
        if not binary.is_file() or not os.access(binary, os.X_OK):
            raise SetupFailure(f"production binary is missing or not executable: {binary}")
        launch_tmux(tmux_name, binary, shim, state_directory)
        screen = wait_for(
            state,
            tmux_name,
            lambda current: (
                state.event_connected.is_set()
                and state.list_served.is_set()
                and all(event.is_set() for event in state.detail_served.values())
                and FRESH_TITLE in current
            ),
            "SSE/list/detail barriers and fresh detail PTY marker",
        )

        snapshot = state.snapshot()
        if snapshot["event_count"] != 1:
            raise SetupFailure(f"expected one startup SSE connection, saw {snapshot['event_count']}")
        if snapshot["list_count"] != 1:
            raise SetupFailure(f"expected one session list request, saw {snapshot['list_count']}")
        if any(count < 1 for count in snapshot["detail_counts"].values()):
            raise SetupFailure(f"expected a detail response per session, saw {snapshot['detail_counts']}")

        failure, checks = assert_screen(screen)
        status = SEMANTIC_FAILURE
        category = "semantic assertion"
        # Keep the exact failed check in the evidence, rather than treating a
        # known red result as an orchestration error.
        failure = failure + " (" + ", ".join(name for name, ok in checks.items() if not ok) + ")"
    except GateFailure as exc:
        status = exc.status
        category = exc.category
        failure = str(exc)
        diagnostic_trace = traceback.format_exc()
        if tmux_has_session(tmux_name):
            screen = tmux_capture(tmux_name)
    except Exception as exc:  # setup defects must never masquerade as semantic red
        status = SETUP_FAILURE
        category = "setup"
        failure = f"unexpected runner error: {exc}"
        diagnostic_trace = traceback.format_exc()
        if tmux_has_session(tmux_name):
            screen = tmux_capture(tmux_name)
    finally:
        # Stop the PTY process first, then close the fixture socket.  This
        # ordering makes the request ledger and final screen complete before
        # resources disappear.
        if tmux_has_session(tmux_name):
            screen = tmux_capture(tmux_name)
        try:
            stop_tmux(tmux_name)
        except Exception as exc:  # cleanup is reported below
            cleanup["tmux_stop_error"] = str(exc)
        state.stop_event.set()
        try:
            server.shutdown()
            server.server_close()
            server_thread.join(timeout=5)
        except Exception as exc:
            cleanup["fixture_stop_error"] = str(exc)
        cleanup.update(
            {
                "tmux_session_remaining": tmux_has_session(tmux_name),
                "fixture_thread_alive": server_thread.is_alive(),
                "fixture_port": server.server_address[1],
            }
        )
        try:
            shutil.rmtree(state_directory)
        except Exception as exc:
            cleanup["temporary_state_remove_error"] = str(exc)
        cleanup["temporary_state_remaining"] = state_directory.exists()
        cleanup["passed"] = not any(
            value for key, value in cleanup.items() if key.endswith("remaining") or key.endswith("alive")
        ) and not any(key.endswith("error") for key in cleanup)

    snapshot = state.snapshot()
    if not cleanup.get("passed", False):
        status = CLEANUP_FAILURE
        category = "cleanup"
        failure = "owned resource cleanup failed"

    write_evidence(
        evidence_path,
        status=status,
        failure=failure,
        category=category,
        started_at=started_at,
        state_snapshot=snapshot,
        screen=screen,
        cleanup=cleanup,
        trace=diagnostic_trace,
    )
    print(f"e2e-historical: {category}: {failure} (exit {status})", file=sys.stderr)
    print(f"e2e-historical evidence: {evidence_path}", file=sys.stderr)
    return status


if __name__ == "__main__":
    if "--help" in sys.argv[1:] or "-h" in sys.argv[1:]:
        print("usage: historical_session.py [--help]")
        print("run the intentionally-red production-binary historical-session gate")
        raise SystemExit(0)
    raise SystemExit(run_gate())
