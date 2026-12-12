# ADR-0011: Herdr agent_status is shown beside the integration's observation, never merged into it

Status: accepted
Date: 2026-10-08

## Context
Herdr reports idle/working/blocked/done (F39, assumed); OMP pane support is unknown (F41). The integration's observation is harness-reported fact. Herdr `blocked` may cover permission prompts the integration cannot see (F31).

## Decision
The integration observation is authoritative for activity. Herdr status is a second, labeled source for pane and process facts; conflicts are shown, never resolved into an invented state.

## Options considered
- Merge into one state: invents states (R16, R17). Herdr only: misses user-opened sessions.

## Consequences
Status carries two sources; consumers must not read Herdr `done` as session gone.
