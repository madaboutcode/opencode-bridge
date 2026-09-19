# T03 — Live $PPID test

**Result: `$PPID` resolves directly to the Claude Code process itself. There is no shell/tmux/wrapper intermediary.**

## Method

Ran the real Claude Code binary as an actual OS process, with hooks
(`SessionStart`, `UserPromptSubmit`, `PreToolUse`, `Stop`) wired to a script
recording `$$`, `$PPID`, and the full ancestor chain at the moment each hook
fired. Cross-checked against an already-running, unrelated production Claude
Code session on the same host with its own live hooks firing during the test
window. Ran controlled trials force-killing the live Claude process mid-hook
to observe the recorded PID's behavior.

## Result

Confirmed identically across all four hook events, across two independent
test trials, and matched by the pre-existing production session's own hook
process: the hook process's `$PPID` is the Claude Code binary's own PID,
directly — not an intermediary shell, not tmux.

## Kill test

Force-killing the live Claude process (`kill -9`) while a hook was mid-execution:
- The hook process itself was orphaned (reparented to `launchd`), not killed —
  expected default POSIX behavior (no process-group signal propagation).
- Despite that, re-checking the captured `$PPID` via `ps -p "$PPID"`
  immediately reported "NOT RUNNING (dead)". A direct `kill -0` against the
  same PID returned exit 1 (ESRCH), confirmed separately.

## Answer to the acceptance question

`$PPID` is Claude Code's own PID. The "does the intermediary reliably
terminate" question is moot — there is no intermediary. `kill(pid, 0)`
against the PID captured from a hook's `$PPID` is a direct, correct
liveness check on Claude Code itself, under both graceful exit and SIGKILL.

## Caveat (not tested, out of this task's scope)

This holds for hook commands written as a single simple command — true of
every real hook configuration observed (this dashboard's own
`agentgrid claude-hook`, and others). A hook command using a shell pipeline
(`cmd1 | cmd2`) would force a persistent forked shell to remain the parent,
since a pipeline can't be tail-exec'd — not exercised here. Given current
hook definitions in this codebase are all simple commands, this doesn't
block Milestone 5, but isn't a blanket guarantee for arbitrary hook command
syntax if that ever changes.

## Cleanup

Confirmed independently by the conductor: no `.claude/` changes in this
repo, no stray test processes, test's `tmp/` subdirectory removed. No
`crates/` files touched.
