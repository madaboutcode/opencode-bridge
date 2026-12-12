# ADR-0014: Scope-out — order of parallel sends from one model turn (S4.7.2)

Status: accepted
Date: 2026-10-08

## Context
A model issuing parallel tool calls to one recipient has no defined order to preserve. Sequential sends keep order at one inbox (S4.7.1).

## Decision
Not handled. No order promise; results say nothing about order.

## Options considered
Serialize per sender-recipient pair: needs per-pair state in the sender. Do nothing is the decision.

## Consequences
Re-entry condition: Observed misbehavior caused by reordered parallel sends.
