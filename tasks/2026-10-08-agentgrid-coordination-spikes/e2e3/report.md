# E2E stage 3: OMP correction after interrupt, reload by name with entry kept, SIGKILL of Claude

## Checkpoint 1: build (e2e3/)
Copied the e2e2 stand-ins into e2e3/ (e2e2/ unchanged). Changes:
- omp-ext.ts: followUp+triggerTurn is the only delivery mode (`{deliverAs:'followUp', triggerTurn:true}`); the mode file is no longer read.
- inbox.mjs: SIGTERM now deletes only the socket whose nonce is its own and leaves entry and key (log field `kept_entry:true`). stdin EOF, SIGHUP, SIGINT, ppid change and parent-gone still delete entry, key and socket when the nonce matches. Also changed: stdout write error/EPIPE now goes through the same cleanup (`shutdown`) instead of `die()`, which in e2e2 exited without deleting anything (the task text says EPIPE deletes all three). A `signal` log line records each signal on arrival.
- launchcfg/manual/pane-open: paths and Herdr session renamed e2e2 -> e2e3. ops.mjs unchanged (connect wait 1.5 s while target pid+start alive; `list` hides entries whose pid is dead but does not delete them).
- Poll interval in the stand-in is 500 ms for ppid-change/parent-gone (not 1 s); reported as is.
- unit.mjs: 14 of 15 checks pass; the failing one is "clean exit removes own entry, key, socket" because that test sends SIGTERM, which now keeps entry and key by design.
Grid dir /tmp/e2e3-grid, OMP session dir /tmp/e2e3-omp-sessions.

## Note: failed first launch (stage 3 resume)
The first launch created /tmp/e2e3-grid with `mkdir -p` (mode 755). inbox.mjs requires mode 700 and exited with `grid-dir-unsafe` (raw/inbox.jsonl). The OMP adapter then reported "restart budget exhausted". Fix: `mkdir -m 700`. Orphans (tmux e2e3-cc/e2e3-omp, claude 71958, mcp 72209, omp 72006) were killed via tmux kill-session.

## Checkpoint 2: check 1, OMP correction after interrupt, followUp mode (11:21 IST)
Setup: Claude `cc` (95304, tmux e2e3-cc) and OMP `omp` (95332, tmux e2e3-omp, gpt-6-sol), manual.mjs, grid /tmp/e2e3-grid (mode 700). Sender: `./s.sh cc ...` (send.mjs as cc).
- Control (idle OMP, no interrupt): `ctl01` confirmed 47 ms; model answered `CORR_CTL_SEEN`.
- Run 1: OMP prompted with foreground `sleep 40`. status: main=running, tools=[bash running]. interrupt: verdict `completed`, main=idle, bash `aborted`, 46 ms (raw/send.jsonl). Correction `corr01` sent 2.1 s later: confirmed 29 ms. Adapter log (raw/omp-adapter.jsonl l.12-15): deliver with followUp+triggerTurn at 05:51:10.807 with main_at_deliver=idle, agent_start 7 ms later, agent_end 1.9 s later; model answered `CORR_FU_SEEN`. Not stranded; no human prompt was needed (so the 60 s wait and plain-prompt step did not apply).
- Run 2 (rerun with the correction 150 ms after the interrupt): same result; `corr02` deliver l.19, agent_start +4 ms, answered `CORR_FU2_SEEN`. No resumed sleep in either run.
- Result: PASS. Because OMP interrupt returns only after the turn is idle (verdict `completed`, main=idle), followUp+triggerTurn takes the idle path, so a correction after a completed interrupt starts a turn by itself. The stranded case (message queued behind a turn that never ends) was not reproduced; it would require an interrupt that returns while main is still running.

## Checkpoint 3: check 2, reload by name with entry kept (11:23 IST)
Setup: OMP `omp` (95332) -> Claude `cc` (95304), `--to cc` (a name), 60 ms cadence via flood.mjs, cleanup delay 0, reload forced by appending a comment line to claude-plugin/hooks/register.ts 3 s into the flood (restored from /tmp/e2e3-register.ts.bak afterwards; `diff` clean). Cross-check: `msg=<id>` in the plugin prompt headers of Claude's transcript (raw/cc-transcript-r{1,2}.jsonl; the header drops the `_` of the tag, xcheck.py normalizes). Both runs ended at the first reload; the restore edit caused a second reload after each run.
- Run 1 (raw/flood-r1.jsonl): 114 sends: 112 confirmed, 2 unconfirmed:reset, 0 failed. All 112 confirmed are in the transcript. Of the 2 unconfirmed, n10081 was delivered, n10082 was not. Outage (old inbox SIGTERM -> new listening): 05:52:29.186 -> 05:52:29.380 = 194 ms (raw/inbox.jsonl l.89-92). The inbox log shows `kept_entry:true`, `reused_key:true`.
- Run 2 (raw/flood-r2.jsonl): 99 sends: 98 confirmed, 1 unconfirmed:reset, 0 failed. All 98 confirmed are in the transcript; the unconfirmed one (n20069) was not delivered. Outage 05:53:14.040 -> 05:53:14.111 = 71 ms (l.198-201).
- Compared with stage 2 flow 5 F1 (by name, entry deleted on exit): 9 of 113 `failed:not-found`. Here 0 of 213 failed. The by-name gap is closed by keeping the entry; the entry's `sock` points to the dead socket briefly, and the sender's connect failure was absorbed by the retry/wait (no `failed:unavailable`). No confirmed message was missing from the transcript.
- Result: PASS. `unconfirmed:reset` is still possible (3 of 213), delivered in 1 of 3.

### Normal Claude exit, entry left by the SIGTERM path
- `/exit` typed in the Claude pane (Claude 14622): inbox log shows SIGTERM, then the mod respawned an inbox (new listening 1.08 s later), then a second SIGTERM 0.46 s after that; each ended with `kept_entry:true`. Pid 14622 is gone, no inbox/mcp process remains, the socket is removed, but entries/14622.1791611616.json and keys/14622.1791611616.json REMAIN.
- `list` (ops.mjs `snapshot`) hides the entry because pid+start is dead, but does NOT delete it, so neither the inbox exit paths (SIGTERM is the only signal that arrived) nor the stand-in reader remove it. Entry and key (a secret) leak until someone deletes them.
- By contrast `tmux kill-session` delivered SIGHUP to the inbox: it removed entry, key and socket (`kept_entry:false`).
- Design finding: with "SIGTERM keeps the entry" the reader (or a reaper) must delete entries and keys whose pid+start is dead. Not implemented in the stand-in; recorded as is.
- Observation: on /exit, Claude SIGTERMs the inbox once, the mod's supervisor respawns it (as on reload), and a second SIGTERM follows. A real supervisor should not respawn while the harness is exiting, or the respawned inbox must recognise the exit and stop quickly (here it died in 0.46 s).

## Checkpoint 4: check 3, SIGKILL of Claude with a live inbox (11:25 IST)
Claude started by manual.mjs in tmux, registered; `kill -9 <claude pid>` from a Python driver that polls `ps` for the inbox pid every 10 ms. Times from raw/inbox.jsonl.
- 3a, pty pane (claude 17688 exec'd as the pane process, inbox 17806): kill at 05:54:35.617. First signal: SIGHUP (the pty hung up) at 05:54:35.635 (+18 ms). `shutdown-cleaned` +22 ms with entry_was_mine, key_was_mine, kept_entry:false. Inbox pid gone at +34 ms (driver sample). Entry, key and socket removed; no inbox/mcp/claude process remains; the tmux session ended with the pane.
- 3b, pane kept open (manual-keep.mjs: `/bin/sh -c "<claude>; echo CLAUDE_EXITED; sleep 600"`, so the pty stays after Claude dies; pane shows `CLAUDE_EXITED 137`). No SIGHUP, no EPIPE (the inbox was not writing to stdout at the time). Only the `ppid-changed` poll fired:
  - run 1 (claude 20165, inbox 20299): kill 05:55:04.833; `shutdown-begin ppid-changed` 05:55:05.005 (+172 ms); cleaned +175 ms; gone at +196 ms.
  - run 2 (claude 22264, inbox 22377): kill 05:55:26.598; `ppid-changed` +73 ms; cleaned +77 ms; gone at +100 ms.
  - Entry, key and socket removed in both runs; the `sh` and pane stayed alive (sleep 600), then I killed the tmux session. Poll interval is 500 ms, so the latency is uniform in 0-500 ms; two samples are 73 and 172 ms.
- Result: PASS. A SIGKILLed Claude leaves no inbox, entry, key or socket within 0.5 s in both the pty-hangup and the pty-kept paths. The `parent-gone` poll was not needed (ppid changes to 1 as in claude-tools F51).

## Design findings
1. Keeping the entry across reload closes the by-name gap: 0 failed of 213 by-name sends (stage 2: 9 of 113 not-found). Outage 71-194 ms here. `unconfirmed:reset` stays at 3 of 213, 1 of 3 delivered; the rule "do not resend blindly" still holds.
2. MOST IMPORTANT: "SIGTERM keeps entry and key" has no matching reaper. After a normal Claude `/exit` the entry and the secret key file stay forever. The stand-in `list` only hides entries whose pid+start is dead. The real design needs one owner for deletion of dead-pid entries and keys (reader prune on list/resolve, or a reaper) before this change ships. Entry removal on SIGHUP/ppid-change/EPIPE/stdin-EOF works.
3. On `/exit` (and on tmux kill) Claude's SIGTERM makes the mod's supervisor respawn the inbox (1.08 s later), which then gets a second signal. A supervisor that respawns during harness shutdown writes a fresh entry that is immediately orphaned (the second inbox kept it, per finding 2). The supervisor should not respawn after the harness began exiting, or the respawned inbox must not publish an entry unless the harness is alive.
4. OMP followUp+triggerTurn after interrupt: no stranding because interrupt `completed` implies main=idle; a correction 150 ms later starts a turn at once.
5. Flood headers drop non-alphanumeric characters of msg ids (`n1_0000` shows as `msg=n10000`); cosmetic, but transcript cross-checks must normalize.
6. Stand-in notes: the tmux env's `mkdir -p` created a 755 grid dir; inbox rejects anything but 700 (correct, but a launcher must create it with mode 700).

## Cleanup
Killed with `tmux kill-session`: e2e3-cc (several incarnations) and e2e3-omp; the orphan pids from the failed first launch (71958, 72209, 72006) were gone after kill-session. Removed /tmp/e2e3-grid, /tmp/e2e3-omp-sessions, /tmp/e2e3-register.ts.bak, /tmp/e2e3-touch.txt. `ps | grep e2e3`, `tmux ls | grep e2e3` and `ls /tmp/e2e3-*` show nothing. claude-plugin/hooks/register.ts restored (diff clean). No Herdr session used. Added files: s.sh, xcheck.py, manual-keep.mjs. The user's OMP, other Claude sessions and the default tmux sessions were not touched.
