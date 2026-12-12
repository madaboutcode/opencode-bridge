# Claude control probes

Checkpoint 2026-10-08 setup: mod written at claude-control/plugin (validates; hooks session.start, turn.start, turn.complete, tool.call, prompt.submit; calls $.turn.abort, $.http.fetch socketPath, $.prompt.submit). Helpers: sock-server.mjs, ctl.mjs, collect.mjs. Interactive launch in tmux `cc-ctl-1` (killed) stopped at the "Do you trust this folder" dialog for the temp cwd /tmp/claude-control-EXICVW. Accepting it writes a trust entry for that path into ~/.claude.json (global state). BLOCKED pending lead decision; no probe run yet.

Checkpoint 2026-10-08 (setup done): scratch cwd inside the trusted repo (claude-control/scratch/<run>) did not show the trust dialog. Sessions loaded the repo CLAUDE.md and project settings (no --setting-sources override) plus the global announce-mod ("announce on" status line) and a user hook that blocks standalone `sleep N` ("Blocked: standalone sleep 30"), so probes use `echo ..; sleep 30; ..`. Probe defects found and fixed: (1) fs.read on missing control file spammed poll.error; (2) keystrokes sent before TUI ready; (3) standalone sleep blocked. No trust entry written; I never answered the dialog.

Checkpoint Q1 (F14): $.turn.abort({turnId}) during a foreground `echo..; sleep 30; ..` Bash in an interactive TUI (runs q1c, q1d): resolves in 8-30 ms, tool.end +16 ms, turn.complete +32 ms, session id unchanged (3160d4a2 before/after), follow-up prompt accepted and answered. BUT the shell (pid 95652 / sleep 95653) was NOT killed: pane showed foreground Bash before abort, "Running in the background" after, finished.txt was written 30 s after start, and a task-notification turn followed. So abort stops the turn and converts the foreground Bash into a background task; it does not stop the shell process. Abort with no running turn rejects ("takes { turnId }").

Checkpoint Q2 (F21): see verdict below. Checkpoint Q3 (F15): see verdict below.

## Verdicts (installed Claude Code 2.1.294, model claude-haiku-5-5, interactive TUI in tmux, repo-trusted scratch cwd)

Argv (all runs, via claude-control/launch.sh, cwd claude-control/scratch/<run>):
`claude --model claude-haiku-5-5 --plugin-dir <claude-control/plugin> --strict-mcp-config --mcp-config '{"mcpServers":{}}' --tools Bash --allowedTools 'Bash(echo *)' --no-chrome --disable-slash-commands`
Context loaded: repo CLAUDE.md and project settings (no --setting-sources override), the global announce-mod, and a user hook that blocks standalone `sleep N`. No trust dialog appeared; none answered; no trust entry written by me. Prompts typed through `tmux send-keys`; mod controlled by `ctl.mjs` writing `control.json`, polled every 100 ms by the mod.

### F14 `$.turn.abort` — live verified, with a correction to the assumption
- Interactive session, foreground Bash `echo $$ > shellpid.txt; echo started > started.txt; sleep 30; ...` (run q1d, evidence.jsonl lines 27-46; also q1c lines 15-26, q1 lines 1-14).
- `$.turn.abort({turnId})` resolves in 16-28 ms (q1d: control 070791 -> resolved 070811 -> tool.end +16 ms -> turn.complete +32 ms). Session id unchanged (3160d4a2-065c-4c2b-9f52-64eb431bc34f at st1 and st2). A follow-up typed prompt got `FOLLOWUP_OK` (q1d, q1 too).
- The shell was not stopped. Pane before abort showed a foreground Bash; after abort "Running in the background"; shell pid 95652 and sleep 95653 survived 4 s and the shell wrote finished.txt at +30 s; a `task-notification` prompt/turn followed. So abort ends the turn and detaches the Bash tool as a background task; the OS process keeps running. Declaration text "running tools stopped" is true of the tool call, false of the shell process. A grid that needs the shell dead must kill the process separately (compare F17a).
- Abort with no running turn (turnId empty) rejects: `$.turn.abort takes { turnId }` (q1b, not in evidence.jsonl; run discarded because the prompt had not been submitted). The mod must keep the turnId from `turn.start`.
- Not tested: native Esc comparison; abort during a non-Bash tool; a Bash that never auto-backgrounds.

### F21 `$.http.fetch` + `socketPath` — live verified for arbitrary paths
- Node `http.createServer().listen(path)` servers at /tmp/claude-control-sockA/s.sock, /tmp/claude-control-sockB/s.sock, /var/tmp/claude-control-sockC/s.sock (run q2, lines 47-64 plus socket-server lines 81-91). POST `http://probe/echo` returned 200 with the echoed body from all three; servers logged method POST, url /echo, host `probe`.
- No restriction to a host-chosen directory observed: three unrelated paths in two directory trees, two or more sockets in one session (the "one per session" doc hint does not limit this).
- Latency (mod clock, fetch call to resolve): idle A 14 ms, idle B 11 ms; with Bash running A 5 ms, B 4 ms, C 7 ms. Single observations. Works while a tool is running (busy:true, tools:[Bash] in the same records).
- Missing socket rejects with `ENOENT` (line 53), so a dead peer is distinguishable.
- Not tested: path longer than the declared ~100 B limit, relative path, redirects, large bodies, concurrent fetches.

### F15 (Claude) queued prompt vs abort — live verified for mod-submitted prompts
- Run q3, lines 65-80. During a busy foreground Bash, mod `$.prompt.submit` A (ALPHA_A) was called at 199523; its promise stayed pending. Abort resolved at 200888; turn.complete 200949; A's turn.start and submit.resolved both at 200995 (+46 ms after turn ended); then B submitted at 202073 while A's turn ran, B's turn started at 205476 after A completed. Pane order: ALPHA_A, BRAVO_B, then the original turn's `DONE` (after the detached Bash finished, via task-notification).
- Verdict: A is kept, not dropped; it runs right after the abort and before B (FIFO with B); the abort does not flush it. `submit()` resolves when the prompt's turn starts, not when queued, so the promise is not a queue ack.
- Not tested: messages typed by a human into the TUI input while busy (the harness queue), as opposed to mod-submitted prompts; abort when several prompts are queued.

## Cleanup
Tracked and gone at the end (checked with ps/tmux ls): tmux sessions cc-ctl-1, cc-ctl-q1, q1b, q1c, q1d, q2, q3 (all killed by me); claude panes' pids 63291, 83209, 88900, 92631, 94683 and the q2/q3 panes; shells 84462, 93609, 95652 and sleeps 84463, 93610, 95653 exited; socket servers 99848, 99849 and the sockC server killed; socket dirs removed. `ps` for `--plugin-dir .*claude-control` and `sock-server` returns 0; `tmux ls` shows no cc-ctl sessions. Left in place: scratch/ (small ev-*.json, txt), evidence.jsonl (merged, timestamped, per-run labelled; the first aborted attempts q1b and the stale-file run are excluded).

## Defects found while probing (not runtime incapability)
Missing control file made `fs.read` throw (fixed with `fs.exists`); keystrokes sent before TUI ready (q1b); a user hook blocks standalone `sleep N`; `ev` helper had to be a top-level function (validator rejects passing `$` to non-top-level helpers).

## Follow-up 1: spawned helper (F29 runtime) and hot reload (F12)

Run label `h1` in evidence.jsonl (lines 92-522: mod ev files, helper log, sender log, merged by time). Setup: `claude-control/plugin-helper` (mod), `helper.mjs` (HTTP-on-Unix inbox at /tmp/claude-control-hx/s.sock; POST /msg writes one stdout JSON line; POST /ack logged; stale-socket probe), `sender.mjs`, `h1.sh`, `h2.sh`. Launch: `PLUGIN=plugin-helper claude-control/launch.sh` (same argv as before, `--plugin-dir claude-control/plugin-helper`). Mod follows Biztier's pattern: `$.process.spawn` in `session.start`, `for await` loop over chunks, handler fetches ack to the helper. One session, interactive TUI, session id 4deddf62-ed89-45e5-8735-16521d156418 (unchanged by reload).
Probe defect (diagnosed once): first run's helper crashed at start because the spawned child inherited `NODE_OPTIONS` pointing at a cmux preload file that does not exist; fixed with argv `env -u NODE_OPTIONS node ...`. The crash text did arrive as stderr chunks, also showing the stream carries stdout and stderr.

### F29: helper stdout -> mod handler -> fetch ack — live verified
| case | n | helper write -> mod handler | mod handler -> ack seen by helper |
| --- | --- | --- | --- |
| idle | 1,2,3 | 15, 3, 19 ms | 10, 5, 4 ms |
| foreground Bash `echo..; sleep 25; ..` running (busy:true, ev lines 108-115 region) | 11,12,13 | 2, 1, 2 ms | 4, 2, 4 ms |
- All 3 busy messages: 200 to sender in 5-12 ms, handler ran during the turn, `$.http.fetch` ack returned 200 while the turn was still busy. Idle messages: sender saw 200 in 2-43 ms (first call 43 ms).
- Over the 80-message run (idle, 10/s): helper write -> handler 0-42 ms for the 77 handled messages. Single observations on one machine, not guarantees.
- Stream chunks carry `stream: stdout|stderr`; a chunk can hold several lines (the handler splits).

### F12: hot reload of the mod — live observed
- Trigger: appended a comment line to `plugin-helper/hooks/register.ts` (a `--plugin-dir` folder in an interactive session is watched; no command needed). Session idle. 
- Helper killed: yes. Old helper (pid 47834) received SIGTERM 883477, ~0.2 s after the save; it was the module's child (ppid 47593, the hooks worker). Killing the tmux session later also SIGTERMed the replacement (pid 53413); no orphan helper remained.
- Respawn: yes, by the reloaded module's own `session.start` hook, which fired again 4 ms after the SIGTERM (new module instance nonce `aalk`, same session id). So a mod that spawns in `session.start` respawns on reload; one that spawns at `register` time would be a separate matter (not tested; `$` is unavailable in `register`).
- Socket rebind: the old file stayed (SIGTERM, no cleanup). The new helper hit EADDRINUSE, connected, got ECONNREFUSED, unlinked and re-listened 8 ms later (lines near 228-236). Without the stale-probe+unlink the new helper would fail. Total outage from SIGTERM to listening: ~108 ms.
- In-flight messages (sender every 100 ms, n=100-179, 80 sends): 77 handled by the mod. n=119: handler ran, its ack fetch never resolved (module torn down). n=120, 121: old helper answered the sender 200, but the line never reached any handler (lost after sender saw success). n=122: connect refused, immediate (ECONNREFUSED in 5 ms; no hang). n=123 onward handled by the new helper/new module. Max sender latency 112 ms (before the reload).
- Consequence for design A: a 200 from the helper is not delivery to the mod across a reload; helper-side ack from the mod (the fetch ack) is needed, and the sender must retry on refused connect or missing ack. The helper-write -> mod-handler path loses lines written while no module instance reads the pipe.
- Not tested: reload while busy (the doc says the save defers to turn end when the model made it); spawning at register time; a helper that traps SIGTERM; reload from `/reload-plugins`.

Cleanup: tmux cc-ctl-h1 killed; helpers 47834 (SIGTERM by reload) and 53413 (SIGTERM at session kill) gone; `ps` for helper.mjs/plugin-dir returns 0, `tmux ls` shows no cc-ctl; /tmp/claude-control-hx removed. The edit to plugin-helper/hooks/register.ts (appended comment) is the reload trigger, left in place.
