#!/bin/bash
# Q3: reload while foreground Bash busy. sender every 100ms across reload; mod file touched from outside.
D=$(cd "$(dirname "$0")" && pwd); R=$D/scratch/rl; S=ct-rl; SOCK=/tmp/claude-tools-rl/s.sock
mkdir -p /tmp/claude-tools-rl; rm -f $SOCK; rm -rf $R
PLUGIN=plugin-reload "$D/launch.sh" $S rl; for i in $(seq 1 60); do sleep 0.5; grep -q listening $R/helper-log.jsonl 2>/dev/null && break; done; sleep 3
node "$D/sender.mjs" $SOCK $R/sender-log.jsonl 1 2 500; sleep 1
tmux send-keys -t $S -l 'Run exactly one Bash call with this command: echo $$ > shellpid.txt; echo started > started.txt; sleep 40; echo finished > finished.txt. Set run_in_background to false and timeout to 60000. Then reply DONE. Do nothing else.'
tmux send-keys -t $S Enter
for i in $(seq 1 60); do sleep 0.5; [ -f $R/started.txt ] && break; done; sleep 2
echo "busy pane:"; tmux capture-pane -p -t $S | grep -i "bash\|running" | head -3
node "$D/sender.mjs" $SOCK $R/sender-log.jsonl 11 3 700; sleep 1
node "$D/sender.mjs" $SOCK $R/sender-log.jsonl 100 80 100 &
SP=$!; sleep 1.5
echo "// reload-while-busy touch $(date +%s)" >> "$D/plugin-reload/hooks/register.ts"; echo "touched at $(python3 -c 'import time;print(int(time.time()*1000))')"
wait $SP
echo "post-wait pane:"; tmux capture-pane -p -t $S | tail -15 | cut -c1-100
