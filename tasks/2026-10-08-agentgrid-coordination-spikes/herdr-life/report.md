# Herdr pane lifetime probe (F40)

Isolation: separate named session. `herdr --session agentgrid-probe server` started its own daemon (socket under ~/.config/herdr/sessions/agentgrid-probe/). Ajeesh's default session was never addressed. Probe ids: workspace w1, tab w1:t1, panes w1:p1 (root), w1:p2 (test). All in the probe session. Stopped at the end with `herdr session stop agentgrid-probe`.

## Q1: pane process outlives creator: YES
/tmp/launcher2.sh ran `herdr pane split w1:p1 --direction right --cwd /tmp --env PROBE=1 --no-focus`, then `herdr pane run w1:p2 'sleep 120'`, then exited (launcher pid 40117, `kill -0` -> no such process). Afterwards `ps`: `40326 ppid 40119 pgid 40326 sleep 120`; `pane process-info --pane w1:p2` listed foreground sleep 120 pid 40326, shell_pid 40119 (-zsh, ppid 38636 = herdr server). The pane's shell is a child of the Herdr server, not of the launcher.

Note: `pane process-info` takes `--pane ID`, not a positional id.

## Q3: send-keys ctrl+c reaches foreground process: YES
`herdr pane send-keys w1:p2 ctrl+c`: sleep 40326 gone within 2 s, `^C` echoed in pane. Side effect: input queued by `pane run` while a foreground command ran was discarded by zsh on ^C (pane run does not queue reliably behind a running foreground command).

## Q2: pane close kills processes: YES
Before: shell 40119; `41709 ppid 1 pgid 41708 sleep 121` (backgrounded grandchild, reparented to launchd, own process group); `41766 ppid 40119 sleep 120` (foreground child).
Command: `herdr pane close w1:p2`.
After (2 s): none of 40119, 41709, 41766 present in `ps`. The reparented background grandchild in a different process group was also killed. `tab close` not tested separately.

## Cleanup
`herdr session stop agentgrid-probe`; `session list` shows default running and agentgrid-probe running:false (dir remains on disk, ~/.config/herdr/sessions/agentgrid-probe). No pane or tab of the default session was touched.
