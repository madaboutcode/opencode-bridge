#!/bin/bash
# F29: helper stdout -> mod handler -> fetch ack, idle and during foreground Bash
D=$(cd "$(dirname "$0")" && pwd); R=$D/scratch/h1; S=cc-ctl-h1; SOCK=/tmp/claude-control-hx/s.sock
mkdir -p /tmp/claude-control-hx; rm -f $SOCK
PLUGIN=plugin-helper "$D/launch.sh" $S h1; for i in $(seq 1 60); do sleep 0.5; grep -q listening $R/helper-log.jsonl 2>/dev/null && break; done; sleep 3
echo "helper pid: $(head -1 $R/helper-log.jsonl)"
node "$D/sender.mjs" $SOCK $R/sender-log.jsonl 1 3 700; sleep 1
tmux send-keys -t $S -l 'Run exactly one Bash call with this command: echo $$ > shellpid.txt; echo started > started.txt; sleep 25; echo finished > finished.txt. Set run_in_background to false and timeout to 60000. Then reply DONE. Do nothing else.'
tmux send-keys -t $S Enter
for i in $(seq 1 40); do sleep 0.5; [ -f $R/started.txt ] && break; done
sleep 1.5
node "$D/sender.mjs" $SOCK $R/sender-log.jsonl 11 3 1500
