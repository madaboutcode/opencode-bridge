---
# Observation-window sample 1 — 2026-09-21 (~1 min after launch)

**Source:** Ajeesh's own opencode2 server, TUI launched as `agentgrid 2>/tmp/agentgrid-window.log`. Raw stderr captured verbatim at `evidence/window-2026-09-21-sample1.log` (35 lines). Not an authorized window — see provenance caveat.

**Opencode divergence checker (1 pass):** `successful_comparisons=500 incomparable=0 superseded=0 unresolved=0 under_report=0 over_report=0 unresolved_active=0 unresolved_persisting=0 unresolved_persisting_ids=[]`

Against T14's permission condition: zero `UNDER-REPORT` ✓ · `successful_comparisons` above zero ✓ (500) · no `UNRESOLVED` repeating for one session across passes ✓ (0).
**Claude PID-vs-lease checker (2 passes):** both summaries `PID_DEAD_WHILE_ATTENTION_BEARING=0 RECYCLED_PID_WHILE_ATTENTION_BEARING=0 PID_ALIVE_WHILE_EXPIRED_OR_STALE=0`, but **every cell reports `count=0`** — no comparable Claude session existed during the sample.
Against T17's permission condition: zero blocking findings ✓ but **adequate comparable coverage ✗ (zero)** — T17 is not permitted by this sample.

**Provenance caveat (conductor):** the binary that produced this sample was not the committed tip. `~/.local/bin/agentgrid` mtime 12:18 and `target/debug/agentgrid` 12:16, both after T18's resume, and the working tree carries T18's uncommitted work-in-progress. The sample therefore reflects a tree state that includes unlanded T18 changes, so it is **supporting evidence only**, not the authorized window: the window's purpose is to validate the landed replacement before T14 deletes the sweep. The authoritative T14 permission is a window run on the T18 build *after* T18 is gated and committed — T18's live cold-start proof covers a different claim (source-time truthfulness), not the reactive/REST agreement.

**Consequence recorded:** T14's deletion permission is not granted by this sample; it is granted (if at all) by a post-T18 window. T17 additionally needs real Claude Code sessions with agentgrid hooks firing during the window — one was not present.
---
