# source me: helpers for the e2e driver
E=/Users/ajeesh/projects/madaboutcode/opencode-mcp/tasks/2026-10-08-agentgrid-coordination-spikes/e2e
G=$(cat $E/raw/grid.txt)
CC=$(node $E/send.mjs --grid-dir $G --as x list | node -e 'const d=JSON.parse(require("fs").readFileSync(0));console.log(d.entries.find(e=>e.name=="cc"&&e.live)?.id)')
OMP=$(node $E/send.mjs --grid-dir $G --as x list | node -e 'const d=JSON.parse(require("fs").readFileSync(0));console.log(d.entries.find(e=>e.name=="omp"&&e.live)?.id)')
S() { node $E/send.mjs --grid-dir $G "$@"; }
pane() { tmux capture-pane -p -t "$1" | grep -v '^\s*$' | tail -${2:-25}; }
typeto() { tmux send-keys -t "$1" -l "$2"; sleep 0.3; tmux send-keys -t "$1" Enter; }
note() { node -e 'require("fs").appendFileSync(process.argv[1]+"/evidence.jsonl", JSON.stringify({time:new Date().toISOString(),src:"driver",kind:process.argv[2],...JSON.parse(process.argv[3]||"{}")})+"\n")' $E "$@"; }
