#!/bin/bash
# Dumps one hook invocation's raw stdin JSON verbatim to
# $HOOK_CAPTURE_DIR/events/<timestamp>.json.
#
# This script is a single fixed, shared file (checked into the repo) used
# across many different capture runs, so it cannot locate the capture
# directory from its own path (`$0`) -- `run.sh` passes it via the
# HOOK_CAPTURE_DIR env var, which Claude's hook subprocess inherits from
# the `claude` process run.sh execs.
set -euo pipefail
: "${HOOK_CAPTURE_DIR:?HOOK_CAPTURE_DIR must be set (run via run.sh, not directly)}"
mkdir -p "$HOOK_CAPTURE_DIR/events"
STAMP="$(date -u +%Y%m%dT%H%M%S.%NZ)"
cat > "$HOOK_CAPTURE_DIR/events/$STAMP.json"
exit 0
