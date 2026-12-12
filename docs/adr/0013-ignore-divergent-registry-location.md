# ADR-0013: Scope-out — a session using a different registry location (S1.5)

Status: accepted
Date: 2026-10-08

## Context
A session started with a different HOME or env override resolves another registry directory and is invisible to the grid. Launch passes the location explicitly to children, so only user-caused env divergence remains.

## Decision
Not handled. The session appears as absent from list; no cross-location discovery.

## Options considered
Scan several locations: adds ambiguity about which grid is meant. Do nothing is the decision.

## Consequences
Re-entry condition: Ajeesh reports a session missing from the grid because of its env.
