# docs/specs — index

Functional specs for Agentgrid monitoring and coordination. Read `CLAUDE.md` in this
directory first — it defines the format and the skill gate.

## Spec files

- **`coordination.md`** — the new local Claude Code/OMP coordination capability:
  discovery, launch selection, messaging, status, interrupt, kill, dashboard
  visibility, and basic access protection. R1-R25 are local to this file,
  independent of dashboard numbering. Explicit review points remain.

- **`dashboard/overview.md`** — what the system is, its two-crate scope, the
  harness-agnostic core boundary (summary), the active/idle time window, real
  usage scale, and V1 non-goals. Start here.
- **`dashboard/client.md`** — the `HarnessAdapter` boundary in full, session
  snapshots, session identity, project identity, staleness, multi-harness
  tagging, the opencode adapter's REST/SSE mechanics, and
  tool-call-to-action-line rendering.
- **`dashboard/layout.md`** — the area-proportional "Mosaic" layout:
  project/session weighting, squarify packing, tile content scaling, minimum
  sizes, and degrade/empty/too-small states.
- **`dashboard/visuals.md`** — look and feel: TUI chrome, card content
  lines, the running/needs-you/idle attention model plus the stale and
  unknown uncertainty states, and the session/project naming scheme.
- **`dashboard/interactions.md`** — keyboard navigation, zoom, and the
  active-window controls.
- **`dashboard/claude.md`** — the opt-in Claude-monitoring capability: hook
  ingress, the fifteen-event allowlist, the bounded-content privacy boundary,
  the bounded versioned local socket + envelope, and best-effort degraded
  delivery.
- **`dashboard/omp.md`** — the opt-in omp-monitoring capability: cooperative
  push ingress, hello plus one recovery checkpoint per (re)connect then
  incremental raw events, receipt-ordered hello/single-owner lifecycle,
  bounded process-lifetime tombstones, checkpoint-plus-raw mapping with no
  wait badges in v1, bounded ingress isolation, and its own header health
  pair.

## File map (which R-numbers live where)

| File | Covers |
|---|---|
| `overview.md` | R1, R1.1, R1.2, R1.3 (summary only), R2, R3-R3.4, R5.8, R10 |
| `client.md` | R1.3 (full), R1.4-R1.8, R4, R6.4-R6.6 |
| `layout.md` | R5-R5.11, R9-R9.2 |
| `visuals.md` | R6, R6.1-R6.3, R6.7-R6.10 |
| `interactions.md` | R7-R7.2, R8-R8.2 |
| `claude.md` | R11-R17 (the opt-in Claude-monitoring capability: hook ingress, privacy boundary, local socket) |
| `omp.md` | R18-R24.1 (the opt-in omp-monitoring capability: cooperative push, checkpoint-plus-raw mapping, receipt-ordered lifecycle, bounded ingress, omp health) |

No `glossary.md`, no `interfaces/` — see `CLAUDE.md`'s "File organization"
section for why.
