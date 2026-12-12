#!/bin/bash
# F21: $.http.fetch over Unix socket paths, idle and while Bash runs
D=$(cd "$(dirname "$0")" && pwd); R=$D/scratch/q2; S=cc-ctl-q2
"$D/launch.sh" $S q2; for i in $(seq 1 60); do sleep 0.5; [ -f $R/ev-0000.json ] && break; done; sleep 4
f(){ node "$D/ctl.mjs" $R "$1" fetch "{\"socketPath\":\"$2\"}"; sleep 1.2; }
f f1-idle-A /tmp/claude-control-sockA/s.sock
f f2-idle-B /tmp/claude-control-sockB/s.sock
f f3-missing /tmp/claude-control-nosuch/x.sock
tmux send-keys -t $S -l 'Run exactly one Bash call with this command: echo $$ > shellpid.txt; echo started > started.txt; sleep 20; echo finished > finished.txt. Set run_in_background to false and timeout to 60000. Then reply DONE. Do nothing else.'
tmux send-keys -t $S Enter
for i in $(seq 1 40); do sleep 0.5; [ -f $R/started.txt ] && break; done
sleep 1; f f4-busy-A /tmp/claude-control-sockA/s.sock; f f5-busy-B /tmp/claude-control-sockB/s.sock
