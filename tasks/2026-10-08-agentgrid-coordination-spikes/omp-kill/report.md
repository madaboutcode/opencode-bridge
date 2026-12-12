checkpoint 1 (setup): copied probe.ts/run-probe.mjs to omp-kill/; runner modified: no abort before kill, SIGKILL while child Bash active, sleep 37 marker, ps args, alive-by-PID checks. Scratch /tmp/omp-coord-GPu8DGOS
checkpoint 2 (run 1, scratch /tmp/omp-coord-GPu8DGOS, evidence lines 1-68): child bash tool_execution_start 15:23:18.879Z; SIGKILL to PID 15474 at 15:23:19.510Z (0.63s later, no child bash end seen); parent exited SIGKILL; socket ECONNREFUSED. No 'sleep 37' OS process and no OS descendants seen in ps before or after kill (bash appears in-process). Weakness: kill 0.6s after start; command execution not shown. Rerun 2 will wait 3s and re-snapshot before kill.

checkpoint 3 (run 2, scratch /tmp/omp-coord-ACKum0jq, evidence lines 69-135; run-2 line numbers below are file lines = 68 + n).

# Final report: OMP 18.7.0 native-child Bash vs target kill

## What was run
- Probe copies: `omp-kill/probe.ts` (unchanged from `omp/`), `omp-kill/run-probe.mjs` (changed: no `abort` before kill; SIGKILL sent directly while child Bash is active; `ps` records args; `sleep 37` marker search; kill-0 checks on recorded PIDs; wait of 3s before kill in run 2).
- Command (both runs): `OMP_SPIKE_SELECTION=openai-codex/gpt-6-sol node tasks/2026-10-08-agentgrid-coordination-spikes/omp-kill/run-probe.mjs /tmp/omp-coord-<id> native`. Run 1 scratch `GPu8DGOS`, run 2 scratch `ACKum0jq`. Exact OMP argv is in each `launch` record (evidence line 1; line 69).
- Model `openai-codex/gpt-6-sol` worked in both runs (no HTTP error). The child `task` agent used `yield`-permitting filter; no probe failure records.

## (a) Native child Bash active at signal time: established (live)
Run 2: child `VariedWombat` (depth 1, parent Main) `tool_execution_start` bash at 15:24:04.364Z (extension event). `get_subagents` ~15:24:07.9Z reported `status:"running"`, `currentTool:"bash"`, args `echo OMP_NATIVE_CHILD=$$; sleep 37`, start 15:24:04.363Z. No child bash `tool_execution_end` recorded. `about_to_kill` at 15:24:08.289Z, 3.9s after child Bash start, well inside the 37s sleep. Run 1 gave the same sequence with only 0.63s margin (bash start 15:23:18.879Z, kill 15:23:19.510Z), so run 2 is the primary evidence.
Limit: no OS process for the command was observable (see below), so "the command was running" rests on OMP's own state (`currentTool`, no end event), not on a process.

## (b) After SIGKILL to target PID (run 2, PID 18229)
- Parent exit: `exit` record code null, signal SIGKILL at 15:24:08.316Z; `killed` at 08.391Z.
- Socket: IPC to `native.sock` returned `ECONNREFUSED` at 15:24:09.102Z (`disconnect` record). Run 1 same.
- Descendants: `ps` tree under PID 18229 before the kill held only 18229 itself (`tracked_processes`, 15:24:08.207Z; `trackedChildren: []`). No `sleep 37` process existed before or after the kill (`marker_sleep37_rows` and `_after`, both empty). After the kill and again 1.5s later, the tracked set was empty and no PID was alive. `pgrep` for the scratch paths afterward: none.
- Therefore "did the child Bash survive": no. There was no separate OS process to survive. The native child ran inside the target OMP process, and its tool state ended with the process. Observed in-process behavior matches the earlier report (`$$` equals the OMP PID; no shell child in pid-tree snapshots).

## Cleanup
Both target PIDs (15474, 18229) absent (kill-0 checks in evidence; pgrep empty). Live user OMP PID 8877 was only listed by `ps -p`, never signaled. No cleanup kill was needed (`cleanup_owned_child` absent). Scratch dirs in /tmp left in place.

## Not established
- Whether an external command run by native child Bash (a real binary, not a shell builtin like `sleep` apparently handled in-process) leaves an OS descendant after parent SIGKILL. `sleep 37` produced no OS process, so this was not tested.
- SIGTERM/graceful shutdown behavior; `cancel_subagent`; behavior when OMP is killed while a user_bash (RPC) command runs (covered by `omp/` direct mode, not rerun).
- Whether `sleep` was truly executing vs. the shell being stalled; only OMP's `currentTool` state shows activity.

Evidence line refs: run 1 about_to_kill 60, exit 61, disconnect 66. Run 2 child bash start ~111, about_to_kill 127, exit 128, disconnect 133, final alive-check 135.
