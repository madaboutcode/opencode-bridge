# ADR-0005: The Claude mod spawns a helper that holds the inbox; messages go down its stdout and acks come back by fetch

Status: accepted
Date: 2026-10-08

## Context
The Claude mod API cannot listen on a socket (F20). A mod-spawned child's stdout reaches the mod in 1–19 ms, also while busy; `$.http.fetch` over a Unix socket works while busy (F21, F29, verified). A reload SIGTERMs the child, re-runs `session.start` and leaves the socket file (F12, F30). Spawned children inherit `NODE_OPTIONS` (F44).

## Decision
In `session.start` the mod spawns one helper with a controlled environment. The helper serves the inbox and writes the registry entry; it streams each accepted message to the mod as one stdout line; the mod hands it to `$.prompt.submit` and acks by `$.http.fetch` to the helper with the observation. A starting helper connect-probes an existing socket file and unlinks it only on ECONNREFUSED; a live one means another instance holds the inbox, and the new one stands down (S2.5).

## Options considered
- Mod polls a file spool (B's receive): verified (F1) but polling latency and non-atomic writes (F42). Kept as fallback only.
- Claude native peer messaging (C): unpublished protocol (F38).
- Do nothing: Claude sessions cannot receive.

## Consequences
Easier: Claude gets the same inbox semantics as OMP. Harder: one extra process per Claude session; ~108 ms reload outage during which sends fail or end `unconfirmed`; the helper cannot use `getppid()` for the harness pid (F43). Reload while busy is untested.
