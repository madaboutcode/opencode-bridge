#!/bin/sh
# usage: PLUGIN=plugin-id [STRICT=1] launch.sh <tmux-session> <run-dir>; cwd = scratch/<run> inside the trusted repo
D=$(cd "$(dirname "$0")" && pwd); mkdir -p "$D/scratch/$2"
M=""; [ -n "$STRICT" ] && M="--strict-mcp-config --mcp-config '{\"mcpServers\":{}}'"
tmux new-session -d -s "$1" -x 140 -y 40 -c "$D/scratch/$2" "${CLEANENV}claude --model claude-haiku-5-5 --plugin-dir $D/${PLUGIN} $M --tools Bash --allowedTools 'Bash(echo *)' --no-chrome --disable-slash-commands"
