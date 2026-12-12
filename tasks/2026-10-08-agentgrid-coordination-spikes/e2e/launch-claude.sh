#!/bin/sh
# usage: launch-claude.sh <tmux-session> <scratch-name> <grid-dir> [cleanup-delay-ms]; interactive TUI, cwd inside the trusted repo
D=$(cd "$(dirname "$0")" && pwd); mkdir -p "$D/scratch/$2" "$D/raw"
NODE=$(command -v node)
tmux new-session -d -s "$1" -x 150 -y 45 -c "$D/scratch/$2" \
  "env E2E_GRID_DIR=$3 E2E_NODE=$NODE E2E_INBOX=$D/inbox.mjs E2E_NAME=cc E2E_CLEANUP_DELAY_MS=${4:-0} E2E_EVIDENCE=$D/raw/inbox.jsonl claude --model claude-haiku-5-5 --plugin-dir $D/claude-plugin --strict-mcp-config --mcp-config '{\"mcpServers\":{}}' --tools Bash --allowedTools 'Bash(echo *)' 'Bash(node *)' --no-chrome"
