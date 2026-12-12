#!/bin/zsh
# usage: s.sh <as> <cmd> [args]  (grid /tmp/e2e3-grid)
cd "$(dirname "$0")"; as=$1; shift
exec env -u NODE_OPTIONS node send.mjs --grid-dir /tmp/e2e3-grid --as "$as" "$@"
