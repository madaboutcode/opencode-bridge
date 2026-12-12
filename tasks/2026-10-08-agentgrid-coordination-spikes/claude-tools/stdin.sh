#!/bin/bash
# usage: stdin.sh <run> <exit|term>
D=$(cd "$(dirname "$0")" && pwd); R=$D/scratch/$1; S=ct-$1
rm -rf $R; PLUGIN=plugin-stdin "$D/launch.sh" $S $1
for i in $(seq 1 40); do sleep 0.5; grep -q '"stdin.2s"' $R/stdin-log.jsonl 2>/dev/null && break; done; sleep 1
HP=$(head -1 $R/stdin-log.jsonl | python3 -c 'import json,sys;d=json.loads(sys.stdin.read());print(d["pid"],d["ppid"])'); echo "helper/claude: $HP"; set -- $1 $2 $HP
CP=$4; HPID=$3
echo "claude lstart: $(ps -o lstart= -p $CP)"; echo "T0 $(python3 -c 'import time;print(int(time.time()*1000))')"
now() { python3 -c 'import time;print(int(time.time()*1000))'; }
T0=$(now); echo "T0 $T0"
case $2 in
 exit) tmux send-keys -t $S C-d; sleep 0.4; tmux send-keys -t $S C-d ;;
 term) kill -TERM $CP ;;
 kill) kill -KILL $CP ;;
esac
TS=$(now); echo "signal/keys sent at $TS"
for i in $(seq 1 300); do
  ca=$(ps -p $CP -o pid= ); ha=$(ps -p $HPID -o ppid= )
  [ -z "$cl_dead" ] && [ -z "$ca" ] && { cl_dead=$(now); echo "claude gone at $cl_dead"; }
  [ -z "$ha" ] && [ -z "$hd" ] && { hd=$(now); echo "helper gone at $hd"; }
  [ -n "$hd" ] && [ -n "$cl_dead" ] && break
  [ -n "$cl_dead" ] && [ -z "$pp_seen" ] && [ -n "$ha" ] && echo "helper ppid after claude gone: $ha" && pp_seen=1
  sleep 0.05
done
echo "final: claude=[$(ps -p $CP -o pid=)] helper=[$(ps -p $HPID -o pid=,ppid= )]"
