#!/bin/bash
D=$(cd "$(dirname "$0")" && pwd); R=$D/scratch/h1; SOCK=/tmp/claude-control-hx/s.sock
echo "pre: $(date +%s%3N)"; ls -l $SOCK
node "$D/sender.mjs" $SOCK $R/sender-log.jsonl 100 80 100 &
SP=$!
sleep 1.5
echo "// reload probe touch $(date +%s)" >> "$D/plugin-helper/hooks/register.ts"; echo "touched at $(python3 -c 'import time;print(int(time.time()*1000))')"
wait $SP
