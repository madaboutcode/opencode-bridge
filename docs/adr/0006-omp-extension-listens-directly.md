# ADR-0006: The OMP extension serves its inbox directly, in process

Status: superseded by ADR-0018 (was: accepted, Ajeesh, 2026-10-08)
Date: 2026-10-08

## Context
The OMP extension has a full runtime; a socket handler in it acked in 1–5 ms during idle, busy Bash and async native children (F2, verified on OMP 18.7.0).

## Decision
The OMP extension listens on the session's inbox socket itself, writes its own registry entry, and calls `pi.sendMessage` with `steer` while busy and `triggerTurn:true` when idle (F13, F15).

## Options considered
- Spawn the same helper as Claude: one inbox implementation for both harnesses, at the cost of an extra process per OMP session. See design-decomposition.md, where this is re-raised.
- Do nothing: OMP sessions cannot receive.

## Consequences
Easier: no extra process; verified path. Harder: a second implementation of the inbox server, auth check and registry writer, in TypeScript, which must not drift from the Rust one. F2 was observed on 18.7.0 and not re-verified on 18.8.5; extension reload is untested (F12).
