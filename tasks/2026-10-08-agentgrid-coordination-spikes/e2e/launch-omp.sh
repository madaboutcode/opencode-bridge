#!/bin/sh
# usage: launch-omp.sh <tmux-session> <scratch-name> <grid-dir>; interactive TUI, isolated session dir, explicit extension
D=$(cd "$(dirname "$0")" && pwd); mkdir -p "$D/scratch/$2" "$D/raw"
NODE=$(command -v node); SD=$(mktemp -d /tmp/e2e-omp-XXXXXX)
tmux new-session -d -s "$1" -x 160 -y 45 -c "$D/scratch/$2" \
  "env E2E_GRID_DIR=$3 E2E_NODE=$NODE E2E_INBOX=$D/inbox.mjs E2E_NAME=omp E2E_EVIDENCE=$D/raw/inbox.jsonl E2E_OMP_LOG=$D/raw/omp-adapter.jsonl E2E_OMP_MODE_FILE=$SD/mode.txt omp --no-extensions --no-skills --no-rules --no-lsp --no-pty --no-title --session-dir $SD/sessions --model openai-codex/gpt-6-sol --smol openai-codex/gpt-6-sol --thinking low --tools bash --auto-approve -e $D/omp-ext.ts"
echo "$SD"
