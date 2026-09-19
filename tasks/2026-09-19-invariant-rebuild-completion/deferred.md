## T03 shell-pipeline $PPID caveat — retest trigger

**Scenario:** T03's live `$PPID` test (evidence/T03-ppid-live-test.md) confirmed `$PPID` in a Claude Code hook payload resolves directly to the Claude process itself when the hook command is a single simple command — true of every hook definition in this codebase today. A hook command written as a shell pipeline was not tested and would force a persistent forked shell as the intermediary.

**Consequence:** If a future hook command is ever written as a shell pipeline, Milestone 4b's `kill(pid, 0)` liveness check would test the wrong process (the forked shell, not Claude) — silently wrong liveness reporting, not a crash.

**Assumption:** No hook command in this codebase is a shell pipeline today (verified as part of T03). Milestone 4b proceeds as designed on this assumption.

**Promotion trigger:** If a Claude hook command is ever written as a shell pipeline, retest `$PPID` resolution before trusting `kill(pid, 0)` against it.
