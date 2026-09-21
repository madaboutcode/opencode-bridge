#!/bin/bash
# Reusable raw-hook-payload capture harness for the real `claude` CLI.
#
# Generates a scratch Claude settings file that points EVERY known hook
# event name at capture-hook.sh, then execs a real `claude` process under
# it. Each hook firing lands as one timestamped raw-JSON file under
# <capture-dir>/events/ — nothing is parsed, filtered, or interpreted, so
# it stays trustworthy evidence for "does this hook exist / what does its
# payload actually contain," independent of whatever this repo's adapter
# currently assumes.
#
# The hook name list below is not from the public docs (which are
# incomplete/stale for several of these — see docs/specs/dashboard/
# claude.md's own R13 exclusion list and this harness's README). It is the
# union of: this project's spec's own enumerated hook names, plus every
# event actually observed firing during live capture runs.
#
# Usage:
#   dev/hook-capture/claude/run.sh <capture-dir> [<claude-args...>]
#
# Examples:
#   # Interactive session (recommended: real permission prompts actually
#   # fire, so PermissionRequest/PermissionDenied are observable):
#   dev/hook-capture/claude/run.sh /tmp/my-capture
#
#   # Headless, single prompt:
#   dev/hook-capture/claude/run.sh /tmp/my-capture -p "hello" --dangerously-skip-permissions
#
# Always run this with cwd set to a THROWAWAY scratch project directory —
# never a real one — since the point is to freely trigger tool calls,
# subagents, permission prompts, etc. This script does not create that
# scratch directory for you; `cd` into one first.
#
# A nested Claude Code environment makes a second interactive CLI
# terminate immediately, so this unsets CLAUDE_CODE_* env vars before
# exec'ing — safe to run from inside an existing Claude Code session.
set -euo pipefail

if [[ $# -lt 1 ]]; then
  echo "usage: $0 <capture-dir> [claude-args...]" >&2
  exit 2
fi

CAPTURE_DIR="$(mkdir -p "$1" && cd "$1" && pwd)"
shift
BASE="$(cd "$(dirname "$0")" && pwd)"
HOOK="$BASE/capture-hook.sh"

HOOK_NAMES=(
  # Confirmed firing in live captures (see README):
  SessionStart SessionEnd UserPromptSubmit InstructionsLoaded MessageDisplay
  PreToolUse PostToolUse PostToolBatch SubagentStart SubagentStop Stop
  PreModelSwitch PostModelSwitch
  # In this project's original 15-event contract, not yet re-confirmed
  # against the current CLI version:
  PostToolUseFailure PermissionRequest PermissionDenied Notification
  StopFailure Elicitation ElicitationResult
  # Named in docs/specs/dashboard/claude.md's own exclusion list (excluded
  # there for semantic/rate reasons, not because they don't exist) — never
  # captured live by this project as of writing:
  CwdChanged FileChanged UserPromptExpansion TaskCreated TaskCompleted
  ConfigChange DirectoryAdded WorktreeCreate WorktreeRemove PreCompact
  PostCompact Setup TeammateIdle
)

SETTINGS="$CAPTURE_DIR/generated-settings.json"
{
  echo '{'
  echo '  "hooks": {'
  for i in "${!HOOK_NAMES[@]}"; do
    name="${HOOK_NAMES[$i]}"
    sep=","
    [[ "$i" -eq $((${#HOOK_NAMES[@]} - 1)) ]] && sep=""
    printf '    "%s": [{"matcher":"*","hooks":[{"type":"command","command":"%s"}]}]%s\n' \
      "$name" "$HOOK" "$sep"
  done
  echo '  }'
  echo '}'
} > "$SETTINGS"

echo "capture-dir=$CAPTURE_DIR" >&2
echo "settings=$SETTINGS" >&2
echo "events will land in $CAPTURE_DIR/events/" >&2

# Remove only Claude's own nesting markers; preserve the rest of the shell
# environment (a nested Claude Code environment makes a second interactive
# CLI terminate otherwise).
CLEAN_ENV=()
while IFS='=' read -r name _; do
  [[ "$name" == CLAUDE_CODE_* ]] && CLEAN_ENV+=("$name")
done < <(env)
for name in "${CLEAN_ENV[@]}"; do
  unset "$name"
done

export HOOK_CAPTURE_DIR="$CAPTURE_DIR"
exec claude --settings "$SETTINGS" "$@"
