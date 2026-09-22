# T10 — Live real-TUI/socket scenarios

**Contract version** — 2

**Context** — goal: exercise the integrated checkpoint-plus-raw system through the actual `agentgrid` TUI and Unix socket · who uses it: G7/conductor · scale: bounded local scenarios with one/two relay sessions and width changes · criticality: end-to-end release evidence; no shipping artifact

**Source authority** — corrected `PLAN.md` §§1–3, 9–11 T10, 12 G3A/G7, 14; accepted T00 QA plan; `docs/specs/dashboard/omp.md` R18–R24.1; delivery profile v1.

**Production reference** — integrated T1–T9 plus T4A tree; actual `agentgrid` binary/socket/TUI. Source inspection is not a substitute for the smoke.

**Delivery profile** — run `delivery-profile.md` version 1

**Boundaries** — may create local throwaway socket-writer/capture scripts only; **must remove every throwaway before completion**. Final owned file tree is empty. Must not edit production, tests, specs, contracts, or run docs.

**Conventions** — use actual TUI surface, not a test-file proxy; writer emits no periodic snapshots and respects four-class/native-name contract; report only what was observed. Capture no provider/tool bodies or secrets.

**Skills to read and apply** — `code-quality`, `agent-browser-testing` does not apply to this terminal UI

**Gate** — artifact-read (bare live evidence)

**Dependencies** — integrated T01–T09 including stable T04A, one branch at a time

## File tree

```text
# final tree: no files
# temporary during execution only: untracked local writer/capture artifacts outside committed paths; all removed
```

## Ordered procedure

1. Launch the real built `agentgrid` in a disposable user-scoped socket environment and capture terminal state safely.
2. Baseline extension absent/off: verify no omp tiles, `omp-off`, other harness path continues, no omp config mutation.
3. Drive one owner: hello → neutral checkpoint with open turn/tool, usage/prompt/text/actions → raw turn/tool/message/turn-end → owner bye; observe one atomic checkpoint tile update, receipt freshness even when repeated unchanged, subsequent whole-tile changes, and exactly one removal.
4. Drive reconnect takeover: old owner valid state, new connection hello+fresh checkpoint, late old-owner raw, then new-owner raw; verify fold restore and fencing/no duplicate.
5. Abruptly close without bye and wait through existing core classification: no Gone/completion; retained tile ages by core rules.
6. Late attach: first received state is current checkpoint; verify no pre-checkpoint event history appears.
7. Restart agentgrid while extension invocation remains live; reconnect hello+checkpoint restores fold; an invocation that does not reconnect does not appear.
8. Demonstrate current-turn file loss limit versus restored folded usage/prompt/text/actions/tools; demonstrate no replay/backfill.
9. Demonstrate retained tombstone block and eviction/restart fresh-session limitation without asserting continuity.
10. Drive two independent streams representing parent/task child: two tiles, no parent field/correlation/aggregation; origin shows generic task call/action/close only.
11. Render omp on/off at wide and threshold widths; verify atomic omission and unchanged existing health pairs.
12. Remove writers, sockets/captures containing payloads, and all other throwaways; confirm no repository file change.

## Behavioral contract

Observed results must satisfy the exact R18–R24.1 outcomes above. Each checkpoint is one atomic T4A/core update whose receipt advances freshness; checkpoint restores folded current state but never historical event sequence. Silent loss never invents closure. Current owner alone can terminally remove. Source timestamps do not reorder. No Permission/Question/subagent badge, parent linkage, body leakage, periodic checkpoint, heartbeat, or progress stream appears.

## Expected failures

Bind failure is omp-off while process/other harnesses continue. Malformed/old-owner/tombstoned inputs alter no tile. Any crash, cross-session leak, fabricated state, unsafe endpoint effect, replay, or throwaway residue is a G7 failure, not an accepted limitation.

## Must not

- Do not edit or commit any file, including test/smoke scripts.
- Do not claim build/test/clippy/fmt or final toolchain green; T11 prose remains pending and T12 owns G8.
- Do not replace actual TUI observation with unit tests, JSON-only output, or source inspection.

## Acceptance evidence

Gate evidence records command/environment, scenario inputs by safe category, terminal observations/screenshots or textual terminal captures, and pass/fail per step without sensitive content. Final repository inspection shows all throwaways removed and zero owned files.

## One-task commit instruction

Because this verification task intentionally leaves no files, create only the run's single gated **empty** T10 commit after G7 passes (if conductor policy requires a per-task commit); never commit a throwaway or gate report on the worker branch.

## Review Frame

**As of:** contract version 2

**Context:** End-to-end proof through the actual TUI and Unix socket.

**Expectations:** Observe atomic recovery, unchanged-checkpoint freshness, fencing, silent aging, exact loss limits, tombstones, independent child streams, no fabrication/leakage, and header widths; remove every throwaway and capture.

**Depth:** Deep live review because this is the only gate exercising integrated user-visible behavior rather than component proxies.

## Implementation gate criteria

- Actual TUI/socket evidence for every ordered scenario.
- Exact recovery/loss/no-fabrication distinctions.
- All throwaways removed; no shipping edits.
