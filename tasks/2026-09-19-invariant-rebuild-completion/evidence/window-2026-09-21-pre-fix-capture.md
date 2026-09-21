# Observation window — 2026-09-21, build `2652a8e`, before the T13d correction

**Status: supporting evidence only. Grants no permission.** The advisor ruled (2026-09-21) that
this capture cannot authorize T14: one binding permission clause was measured with a semantically
stale instrument (see the artifact finding below), so a fresh post-fix window must re-derive every
binding clause in one record.

## Provenance

- Build: `2652a8e` (branch `feat/invariant-rebuild-completion`, == `main`), installed to
  `~/.local/bin/agentgrid` at 16:10 from `target/release/agentgrid`, built by `make install` on a
  clean tree (no uncommitted source).
- Command: `DASHBOARD_DISABLE_QUOTA=all agentgrid --json > /tmp/ag-window-authorized.ndjson
  2> /tmp/ag-window-authorized.err`, read-only against Ajeesh's own opencode2 server, run by the
  conductor under his standing authorization ("going forward you can run it").
- Duration: ~5 minutes, 5 divergence passes. Raw stderr: `evidence/window-2026-09-21-pre-fix-capture.log`
  (215 lines, verbatim).
- Ajeesh's own TUI on the same build (`/tmp/agentgrid-window.log`, 17:05) reached the same result
  independently: `unresolved=16 unresolved_persisting=8` with the same eight ids.

## Opencode divergence checker (5 passes)

| pass | successful_comparisons | under_report | over_report | unresolved | unresolved_persisting |
|---|---|---|---|---|---|
| 1 | 492 | 0 | 0 | 8 | 0 |
| 5 (last) | 2460 | 0 | 0 | 40 | **8** |

Persisting ids (identical across passes and in Ajeesh's TUI log):
`ses_f45ae0a9fffe6lt64GbF3wkX2I`, `ses_f4c63275dffeclecphBQuQwFgV`,
`ses_f4f7356c1ffecxsXaeX13sdaLd`, `ses_f570a9f9bffecQnzAUyMftiVNU`,
`ses_f5f702259ffeRyO2QxD7IOnVOz`, `ses_f5f7d7d0fffeh6Df5BH1CWLPDL`,
`ses_f5f7d7d10ffeYmMuqISBKilJNn`, `ses_f7e5bcb98ffeKPMQk2E9z8cVU8`.

## Artifact finding — 8 of 8 `UNRESOLVED` are untruthful on the REST side

Read-only diagnosis (agent `unresolved-diagnosis`, 2026-09-21):

- `crates/dashboard/src/opencode/mod.rs:1463-1479` — `checker_probe_turn` maps
  `UnfinishedAssistant | NonAssistantMessage | Absent → CheckerRestObservation::Running`, i.e. the
  pre-T19 boolean collapse, with a doc comment recording that bias as deliberate.
- The ingest path since T19 v4 attests openness only for `LatestTurnEvidence::UnfinishedAssistant`
  and yields unavailable for `NonAssistantMessage`/`Absent`
  (`crates/dashboard/src/opencode/mapper.rs:2203-2273`, `observation_kind`); the shared typed
  reading is `crates/opencode-client/src/opencode.rs:344-356` (`latest_turn_evidence`).
- The server's own store, checked per id: six of the eight have a newest non-assistant message
  (user / compaction), two have empty history; **none** has a wire-identified unfinished assistant
  message. `classify_divergence` (`mod.rs:619-643`) turns `rest=Running + maintained=Unknown` into
  `UNRESOLVED`.

Direction of the bias matters and is why `under_report=0` survives as conservative evidence: the
stale mapping inflates the REST "running" side, which can manufacture `UNRESOLVED` (and more
`UNDER-REPORT`), but cannot conceal an under-report.

## Claude PID-vs-lease checker (10 passes)

Every summary `PID_DEAD_WHILE_ATTENTION_BEARING=0 RECYCLED_PID_WHILE_ATTENTION_BEARING=0
PID_ALIVE_WHILE_EXPIRED_OR_STALE=0`, with **every cell `count=0`** — no comparable Claude session
existed during the capture, and the dashboard's own health reported
`claude: {state: listening, envelope_age_secs: null}` (no hook envelope ever received). Against
T17's permission condition this permits nothing. Resolving it needs real Claude Code hook traffic
during a window (the run's advisor ruled synthetic fixtures are not a substitute); whether hook
delivery itself is healthy is unestablished, because no Claude turn occurred while the dashboard
was running.

## Product measurement from the same capture (context for Ajeesh's report)

`inventory`: 500 sessions — running 0, needs_you 0, idle 484, unknown 16. `layout`: 129 sessions —
120 idle, 9 visible `unknown` tiles (ages 1.7–12.7 days). This is the approved stale-unknown
posture, not a regression; it is the UX question now under investigation (`/api/session/active`
semantics).
