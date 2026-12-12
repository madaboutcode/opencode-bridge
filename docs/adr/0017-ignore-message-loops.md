# ADR-0017: Scope-out — message loops between models (S12.4)

Status: accepted
Date: 2026-10-08

## Context
Two models can reply to each other indefinitely. The spec settles no speculative restriction on agents.

## Decision
Not handled. Loops are visible in the dashboard; nothing throttles them beyond per-inbox bounds.

## Options considered
Rate limit per pair: speculative restriction without evidence. Do nothing is the decision.

## Consequences
Re-entry condition: An observed runaway loop costing quota.
