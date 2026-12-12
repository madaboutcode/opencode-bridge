#!/bin/bash
# F15: queue A while busy, abort, then submit B
D=$(cd "$(dirname "$0")" && pwd); R=$D/scratch/q3; S=cc-ctl-q3
"$D/launch.sh" $S q3; for i in $(seq 1 60); do sleep 0.5; [ -f $R/ev-0000.json ] && break; done; sleep 4
tmux send-keys -t $S -l 'Run exactly one Bash call with this command: echo $$ > shellpid.txt; echo started > started.txt; sleep 15; echo finished > finished.txt. Set run_in_background to false and timeout to 60000. Then reply DONE. Do nothing else.'
tmux send-keys -t $S Enter
for i in $(seq 1 40); do sleep 0.5; [ -f $R/started.txt ] && break; done
sleep 0.5
node "$D/ctl.mjs" $R subA submit '{"text":"Message A: reply with exactly the word ALPHA_A and nothing else. Do not run tools."}'; sleep 1.2
node "$D/ctl.mjs" $R abort1 abort; sleep 1.2
node "$D/ctl.mjs" $R subB submit '{"text":"Message B: reply with exactly the word BRAVO_B and nothing else. Do not run tools."}'
sleep 25
