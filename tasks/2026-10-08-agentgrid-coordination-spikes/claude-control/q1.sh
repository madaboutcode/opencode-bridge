#!/bin/bash
# F14: abort via $.turn.abort during a running Bash; then follow-up prompt
D=$(cd "$(dirname "$0")" && pwd); RUN=${1:-q1}; DELAY=${2:-3}; R=$D/scratch/$RUN; S=cc-ctl-$RUN
"$D/launch.sh" $S $RUN; for i in $(seq 1 60); do sleep 0.5; [ -f $R/ev-0000.json ] && break; done; sleep 4
echo "pane_pid $(tmux list-panes -t $S -F '#{pane_pid}')"
tmux send-keys -t $S -l 'Run exactly one Bash call with this command: echo $$ > shellpid.txt; echo started > started.txt; sleep 30; echo finished > finished.txt. Set run_in_background to false and timeout to 60000. Then reply DONE. Do nothing else.'
tmux send-keys -t $S Enter
for i in $(seq 1 40); do sleep 0.5; [ -f $R/started.txt ] && break; done
sleep $DELAY
node "$D/ctl.mjs" $R st0 status; sleep 0.5
echo "pre-abort: shell $(cat $R/shellpid.txt) alive? $(kill -0 $(cat $R/shellpid.txt) 2>&1 && echo yes)"; ps -o pid,ppid,stat,command -ax | grep -E "sleep 30" | grep -v grep
echo "--- pane just before abort"; tmux capture-pane -t $S -p | grep -E "Bash|background|Running" ; node "$D/ctl.mjs" $R abort1 abort; sleep 1; node "$D/ctl.mjs" $R st1 status
sleep 4
echo "post-abort 4s: shell alive? $(kill -0 $(cat $R/shellpid.txt) 2>&1 && echo yes || echo no)"; ps -o pid,ppid,stat,command -ax | grep -E "sleep 30" | grep -v grep
ls $R; tmux capture-pane -t $S -p | grep -v '^$' | tail -12
