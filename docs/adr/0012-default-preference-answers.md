# ADR-0012: Default answers for open preferences P1, P2, P6, P7, P8, P10, P11, P12

Status: accepted as defaults (recommended in design-candidates.md; Ajeesh has not overridden them; not his explicit choices)
Date: 2026-10-08

## Context
These preferences change handling of single leaves, not the model (../../tasks/2026-10-08-agentgrid-coordination-spikes/design-model.md §7).

## Decision
P1: each worktree is its own project (dashboard git-toplevel identity). P2: omitted account uses the target harness default; result reports resolved account or unknown. P6: harness default permission mode; Ajeesh is present in the pane. P7: ambiguous name fails with candidates. P8: unsupported explicit selection fails, reporting requested and resolved. P10: delivered text carries a visible message id. P11: deliver while a human is active, with an attribution header. P12: launch sets the name; else the harness's own name; else `<harness>@<cwd basename>`. (P5 is ADR-0003.)

## Options considered
Per-preference alternatives are listed in design-model.md §7.

## Consequences
Each default is local to one component; overriding one later changes that component only.
