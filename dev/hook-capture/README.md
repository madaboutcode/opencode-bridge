# Hook / event capture harness

Reusable, checked-in tooling to capture raw evidence from the two harnesses
this project watches (Claude Code hooks, opencode SSE events), instead of
rebuilding a one-off capture script under `tmp/` (gitignored — gone at the
end of the session) each time a wire-contract question comes up.

Use this whenever a design or bug depends on a claim like "this hook
carries field X" or "this event fires in order Y" — verify it here first.
Several claims already committed in this codebase (`docs/specs/dashboard/
claude.md`, `crates/dashboard/src/claude/hook.rs`) turned out to be stale
against the current Claude Code CLI when checked this way (2026-09-16);
prefer live evidence over an existing comment or spec line when the two
could have drifted.

## Claude Code hooks — `claude/`

```
dev/hook-capture/claude/run.sh <capture-dir> [claude-args...]
```

Generates a scratch Claude settings file registering **every** known hook
event name (see `run.sh`'s own comment for the full list and where each
name came from) against `capture-hook.sh`, then execs a real `claude`
process under it. Every hook firing lands as one raw, untouched JSON file
under `<capture-dir>/events/`.

Run from inside a throwaway scratch project directory — never a real one,
since the whole point is to freely trigger tool calls, subagents,
permission prompts, etc.

```sh
mkdir -p /tmp/my-scratch-project && cd /tmp/my-scratch-project
/path/to/opencode-mcp/dev/hook-capture/claude/run.sh /tmp/my-capture
# ... use the session normally, including things you want to observe ...
# /exit when done
uv run /path/to/opencode-mcp/dev/hook-capture/claude/summarize.py /tmp/my-capture
```

For a scripted, non-interactive single-shot run, pass `-p` and other
`claude` flags through:

```sh
dev/hook-capture/claude/run.sh /tmp/my-capture -p "do the thing" --dangerously-skip-permissions
```

Prefer the interactive form when the thing you're checking depends on a
real permission prompt, a real `/model` switch, or anything else headless
`-p` mode can't trigger (confirmed live: `-p` cannot trigger a genuine
`/model` switch even with `--model` at start or `--resume` — only the
interactive `/model` slash command does, and it opens a confirm dialog
first).

`summarize.py` prints each captured event's name and top-level keys, in
firing order — usually enough to answer "does this fire, and roughly what
does it carry" without opening every file by hand.

## opencode events — `crates/opencode-client/examples/raw_event_tap.rs`

Lives as a Cargo example (not a shell script) so it reuses the real,
tested pairing/SSE code instead of re-deriving port/password discovery ad
hoc. Requires `opencode2 service start` already running.

```sh
cargo run -p opencode-client --example raw_event_tap -- /tmp/my-capture
```

Writes `<capture-dir>/events.jsonl` (one raw SSE envelope per line, fully
untouched — `sse::Event::data` already holds the whole decoded frame, not
a narrowed struct) plus `sessions.txt`/`models.txt`/`agents.txt` snapshots
via the client's typed REST calls, for cross-reference. Ctrl-C to stop.

## What "raw" means here

Both sides write what the harness actually sent, before this project's own
adapters parse or filter anything. That's the point: these tools exist
specifically to check adapter/spec claims against reality, so they must
not go through the code being checked.
