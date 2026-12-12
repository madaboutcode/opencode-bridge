# ADR-0015: Scope-out — OS descendants of a killed session opened outside Herdr (S8.8, non-Herdr part)

Status: accepted
Date: 2026-10-08

## Context
Herdr pane close removes descendants (F40, ADR-0009). For user-opened sessions outside Herdr there is no reliable descendant tracking (F8); detached Bash after a Claude abort (F14) and backgrounded jobs (F6) may survive.

## Decision
Not handled. Kill reports descendants as unknown and claims no cleanup.

## Options considered
Process-group or tree walk kill: misses reparented daemons, risks killing unrelated processes. Do nothing is the decision.

## Consequences
Re-entry condition: Ajeesh asks for descendant cleanup, or orphaned processes are observed causing harm.
