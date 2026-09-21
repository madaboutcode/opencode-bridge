# /// script
# dependencies = []
# ///
"""Print each captured hook event's name and top-level keys, in firing
order, for quick review of a dev/hook-capture/claude run.

Usage: uv run summarize.py <capture-dir>
"""
import json
import sys
from pathlib import Path


def main() -> None:
    if len(sys.argv) != 2:
        print("usage: summarize.py <capture-dir>", file=sys.stderr)
        raise SystemExit(2)
    events_dir = Path(sys.argv[1]) / "events"
    files = sorted(events_dir.glob("*.json"))
    if not files:
        print(f"no captured events under {events_dir}", file=sys.stderr)
        raise SystemExit(1)
    for f in files:
        try:
            payload = json.loads(f.read_text())
        except json.JSONDecodeError as e:
            print(f"{f.name}: INVALID JSON ({e})")
            continue
        name = payload.get("hook_event_name", "?")
        tool = payload.get("tool_name", "")
        agent = payload.get("agent_id", "")
        keys = sorted(payload.keys())
        label = f"{name}"
        if tool:
            label += f"/{tool}"
        if agent:
            label += f" (agent={agent})"
        print(f"{f.name}  {label}  keys={keys}")


if __name__ == "__main__":
    main()
