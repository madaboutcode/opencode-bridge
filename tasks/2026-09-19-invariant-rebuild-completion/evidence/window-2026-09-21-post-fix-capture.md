# Observation window — 2026-09-21, build `fa7aa14` (post-T13d), **permits T14**

**Grants permission** for T14's amended clauses: zero `UNDER-REPORT`, at least some attested
comparisons, no `UNRESOLVED` persisting past T13b's retry cadence. The pre-fix capture on the same
day (`evidence/window-2026-09-21-pre-fix-capture.md`) grants nothing and is superseded here.

## Provenance

- Build: `fa7aa14` — `main` and `feat/invariant-rebuild-completion` identical, T13d gated at
  `dcb8838`; `make install` at 17:23 on a clean tree; the capture runs
  `~/.local/bin/agentgrid` (release) on the default Claude socket path.
- Command: `DASHBOARD_DISABLE_QUOTA=all agentgrid --json > /tmp/ag-window-postfix.ndjson
  2> /tmp/ag-window-postfix.err`, read-only against Ajeesh's own opencode2 server, run by the
  conductor under his standing authorization.
- Raw stderr: `evidence/window-2026-09-21-post-fix-capture.log` (2,312 lines, verbatim; 40 divergence
  summaries, 80 Claude summaries). The JSON stream is archived beside it as
  `evidence/window-2026-09-21-post-fix-capture.ndjson`.

## Opencode divergence checker — every pass

| pass | successful_comparisons (attested) | incomparable (unattested) | superseded | unresolved | under_report | over_report |
|---|---|---|---|---|---|---|
| 1 | 492 | 8 | 0 | 0 | 0 | 0 |
| 2 | 984 | 16 | 0 | 0 | 0 | 0 |
| 3 | 1476 | 24 | 0 | 0 | 0 | 0 |
| 4 | 1968 | 32 | 0 | 0 | 0 | 0 |
| 5 | 2460 | 40 | 0 | 0 | 0 | 0 |
| 6 | 3727 | 63 | 210 | 0 | 0 | 0 |
| 7 | 4219 | 71 | 210 | 0 | 0 | 0 |
| 8 | 4711 | 79 | 210 | 0 | 0 | 0 |
| 40 (last, after ~40 min) | **19088** | **315** | **597** | 0 | 0 | 0 |

Forty passes in total, all of them zero on every blocking class. Per-session lines in the capture:
315 `INCOMPARABLE` and 597 `SUPERSEDED`, and no `UNDER-REPORT`, `OVER-REPORT` or `UNRESOLVED` line at
all.

Zero `UNDER-REPORT` and zero `OVER-REPORT` lines in the whole capture; zero `UNRESOLVED` lines; the
previous eight persistent offenders now appear as `INCOMPARABLE` with unattested bases, and
`unresolved_persisting_ids` is empty in every pass. Coverage is stated as attested vs unattested
(`successful_comparisons` vs `incomparable`), so "zero blockers" is distinguishable from "nothing
attested" — 19,088 attested comparisons at the last pass.

## Claude PID-vs-lease checker — 80 passes, no coverage

Every summary: `PID_DEAD_WHILE_ATTENTION_BEARING=0 RECYCLED_PID_WHILE_ATTENTION_BEARING=0
PID_ALIVE_WHILE_EXPIRED_OR_STALE=0`, with **every cell `count=0`**. No comparable Claude session
existed during the window. This capture therefore does **not** permit T17; that still needs real
Claude Code hook traffic while the checker and the lease are jointly observable (hook delivery
itself was verified healthy end-to-end by a private-socket probe, 2026-09-21).

## Disposition

- Advisor ruled (2026-09-21) that the pre-fix capture could not authorize deletion because one
  binding clause was measured by a semantically stale instrument, and that all clauses must be
  re-derived in one fresh post-fix window. This is that window: the opencode clauses are satisfied
  in a single record on the committed build.
- T14 (delete the sweep and the checker, `contracts/T14-sweep-deletion.md` v2) dispatches on this
  permission; the binding post-deletion rollback trigger (any single session showing Idle or
  vanishing while genuinely running) still governs.
