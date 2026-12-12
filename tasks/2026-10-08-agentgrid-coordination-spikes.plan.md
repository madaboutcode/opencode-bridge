# Agentgrid coordination — pre-design spike execution plan

## Purpose

Run bounded experiments against the installed Claude Code and OMP runtimes to resolve the technical gaps in `docs/specs/coordination.md`. Produce reproducible evidence and implications for design, not a production bus or speculative product restrictions.

## File tree

```
tasks/2026-10-08-agentgrid-coordination-spikes.plan.md
tasks/2026-10-08-agentgrid-coordination-spikes/
  claude/        probe artifacts, redacted evidence, report.md
  omp/           probe artifacts, redacted evidence, report.md
  launch/        selection probes, redacted evidence, report.md
  summary.md     integrated findings across the four spike questions
```

## Evidence model

Each observation records question, runtime/version, test setup, action, expected distinguishing outcome, actual outcome, evidence path, and status: live verified, source verified, historical evidence, unsupported, or unresolved. Every report distinguishes receipt by an integration from model awareness, and stops short of claiming guarantees a test did not establish. Timestamped activity and acknowledgements are correlated by a test message identity. Capture credentials neither in evidence nor console output.

## Orchestration

1. Create separate per-owner scratch directories and reports; inspect only the minimum existing sources needed to form the test.
2. Reuse existing proofs where directly applicable; run installed-runtime tests for unresolved behavior using bounded prompts and harmless tool calls in temporary directories.
3. Claude and OMP owners investigate receipt, control, and status/identity in independent runtime environments. Launch owner investigates agent/model/account discovery and resolved selection without modifying accounts.
4. Each owner writes evidence and cleans up only explicitly recorded test processes. No shared repository build or production source edits.
5. Lead reviews reports, resolves cross-runtime contradictions, and writes the four-question summary. If a test fails, diagnose the test/feature boundary before labeling the runtime incapable.

## Boundaries

IN SCOPE: four spikes (receipt/status while busy; interrupt/kill including active children; launch selection; status/identity across runtime events), test-only extensions/mods/harnesses, bounded configured-provider calls, source inspection, reproducible redacted evidence.

OUT OF SCOPE: production coordination implementation, full bus design, default-account/worktree policy choices, installing global plugins, provisioning or rotating accounts, network listeners, benchmarks, broad repository refactoring.

MUST NOT CHANGE: user sessions/processes, existing production code, global configuration/authentication, existing dashboard integration, OpenCode bridge, other dirty worktree files. Each worker owns only its assigned spike subdirectory. Temporary workspaces may be retained as evidence; no broad recursive deletion.

MUST FOLLOW: use apply_patch for local artifact edits; short-lived, explicitly identified child processes; finite experiment deadlines; preserve concurrent work; no secret output; no extra agents; separate observed data from assumptions.

## Pre-decisions

- Isolation: use separate temporary working directories and explicitly loaded test integrations, not the user's active sessions. Existing configured credentials may be used by the runtime without printing/reading secret material.
- Agent assignments: named SOL workers are available in this executor; Sonnet/Haiku custom roles are not exposed here. Use explicit SOL workers for the bounded runtime investigations.
- Receipt success: receiving integration acknowledgement plus latest status, not model response. Instrument the extension/mod to expose the milestone and test whether work blocks it.
- Mock policy: simulated-engine tests validate the probe only and are never reported as live busy-runtime evidence.
- Failure: record timeout/refusal and diagnose once; do not launch repeated unbounded model calls or switch accounts automatically. Escalate if account setup or user configuration changes become necessary.
- Controls: interrupt/kill only disposable sessions and child processes created by that test. Record propagation and residual processes; do not imply full descendant cleanup unless observed.

## Testing strategy and checkpoints

Feature evidence is the experiment, not a test-count total. At minimum seek a live receipt/status observation while a harmless synchronous tool is active for each harness, a live interrupted turn followed by correction, and a killed disposable process with checked descendants. Launch selection evidence must record requested versus resolved runtime/agent/model/account; source-only account-selector findings remain source-only if a live selected-account run cannot be made safely.

Checkpoint after setup: versions and explicit isolation paths recorded. After a probe: events tied to the tested session/process, no secrets captured, expected distinction observed or unresolved. After control: test process/child state checked. After report: limitations and unresolved cases called out. After integration: conclusions match evidence and do not make product decisions.

## Migration notes

No production migration or installation. All changes are research artifacts. Test integrations load only into disposable sessions. Cleanup is limited to recorded test resources; existing sessions/configuration remain untouched.

## Acceptance criteria

- All four spike questions have runtime-specific findings and evidence levels.
- At least one real installed-runtime experiment per harness is attempted for an unresolved capability; inability to run is explained without masquerading as a pass.
- Message acknowledgement/status behavior is distinguished from model consumption.
- Active tool/native-subagent/grid-child controls are distinguished; untested cases remain explicit.
- Launch discovery/selection and unresolved account limitations are documented without exposing credentials.
- No production/global configuration or user-session change is made; disposable process cleanup is reported.
- Integrated summary identifies concrete design implications and remaining verification needs.

## Tasks

### Claude runtime probes

Owner: SOL worker, `claude/` only. Inputs: coordination spec, Claude messaging reference, installed mod API declarations, existing Biztier master-control mods. Verify: bounded live/mod probe of external event handling, status, and control; timestamped evidence and report. Independent of other workers; no shared builds.

### OMP runtime probes

Owner: SOL worker, `omp/` only. Inputs: coordination spec, existing OMP relay and installed runtime/help. Verify: bounded live extension/RPC probe of receipt while busy, status, identity, interruption and termination; evidence and report. Independent of Claude.

### Launch selection probes

Owner: SOL worker, `launch/` only. Inputs: coordination spec and installed harness CLI/API surfaces. Verify: requested and resolved agent/model/account choices, discovery and unsupported combinations. Do not expose secrets or change auth/profile configuration. Independent of busy/control probes.

### Integration

Owner: lead, `summary.md`. Depends on the three reports. Verify: each claimed result traceable to evidence, source/live distinction preserved, unresolved questions bounded, no invented restrictions.

### Focused OMP native kill verification

Owner: fresh SOL worker, `omp-kill/` only. Depends on OMP report. The first probe's tool filter blocked native `yield`, and its corrected final kill path was not rerun. Verify one bounded corrected run with native child Bash actually active at target-process termination; record parent/socket/child outcomes and cleanup. This closes a probe failure, not a new product scope. Prior wording suggesting the user requested a halt is inaccurate; the user authorized spikes and did not ask to stop them.
