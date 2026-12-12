#!/bin/sh
# usage: launch.sh <tmux-session> <run-dir-name>; interactive TUI, cwd = scratch/<run> (inside the trusted repo)
D=$(cd "$(dirname "$0")" && pwd); mkdir -p "$D/scratch/$2"
tmux new-session -d -s "$1" -x 140 -y 40 -c "$D/scratch/$2" "claude --model claude-haiku-5-5 --plugin-dir $D/${PLUGIN:-plugin} --strict-mcp-config --mcp-config '{\"mcpServers\":{}}' --tools Bash --allowedTools 'Bash(echo *)' --no-chrome --disable-slash-commands"
