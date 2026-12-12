# ADR-0018: Both integrations spawn the same Rust inbox process; harness code speaks only the adapter channel

Status: accepted (team-lead, 2026-10-08; open to Ajeesh's override). Supersedes ADR-0006.
Date: 2026-10-08

## Context
With ADR-0006 the inbox rules (outcome mapping, attribution, auth, bounds, stand-down) would exist in Rust for Claude and in TypeScript for OMP. R3 requires identical messaging behavior across harnesses, and the edge cases (S4.5 mid-delivery disconnect, S4.4.1 late ack, S2.5 double load) are timing behavior that shared byte-level vectors cannot check (design-decomposition.md §6). OMP can spawn a child and stream it: stdout → handler 1–4 ms, ack on the child's stdin 0–9 ms, idle and busy (F49, verified). OMP does not kill extension children on `/exit` (F50, verified). Both inbox processes have the harness as parent (F43 corrected, F49).

## Decision
The Claude mod and the OMP extension each spawn `agentgrid grid inbox` with a controlled env in their session-start hook. The inbox mints the identity from its parent pid and that process's OS start time, serves the peer socket, writes the registry entry, and streams deliveries and control requests to the adapter as stdout lines. Adapter replies go back on the child's stdin (OMP) or by `$.http.fetch` to an adapter route on the inbox socket, guarded by a token the inbox prints on its first stdout line (Claude, whose spawn stdin is fixed at start, F20). The inbox exits on stdin EOF or when its parent is gone.

## Options considered
- ADR-0006, OMP listens in process: no extra process, verified, but duplicates every inbox rule in a second language.
- OMP extension proxies to a Rust library through FFI: not available in the OMP runtime without native modules; no gain over a child.
- Do nothing: keep ADR-0006 and rely on vectors (D1).

## Consequences
Easier: one implementation of every wire, auth, registry and outcome rule; a new harness needs only an adapter. Harder: one extra process per OMP session; two up-path transports (stdin, HTTP) for one adapter-channel line format; OMP children are orphaned unless the inbox exits on EOF.
