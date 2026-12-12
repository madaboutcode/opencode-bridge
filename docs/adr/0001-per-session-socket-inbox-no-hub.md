# ADR-0001: Each participating session owns a private Unix-socket inbox; there is no hub process

Status: accepted
Date: 2026-10-08

## Context
Sessions must exchange messages with an ack-or-fail outcome and no retention (`coordination.md R12–R14`), locally only (R1), and coordination must not depend on the Agentgrid TUI (P3, answered by Ajeesh). Claude Code's own peer messaging uses the same shape without a hub (F36, verified by inspection). Busy receive works on both harnesses (F1, F2, F29, verified live).

## Decision
Candidate A: every session's integration serves one inbox on a Unix socket in a user-private directory. A message exists only inside the sender's open request to that inbox; nothing is stored, replayed or retried. Per-inbox bounds (message size, requests in flight) are enforced at that inbox (R25). Sessions find each other through the registry directory (ADR-0002).

## Options considered
- B, filesystem mailbox with atomic claim: exact taken/not-taken certainty, but Claude cannot write atomically without a subprocess per write (F42) and polling adds latency. 4 special cases.
- C, ride Claude's native peer messaging: depends on an unpublished protocol (F38) and loses identity across clear (F9). 9 special cases.
- Hub/broker process: ruled out by P3.
- Do nothing: no coordination (spec unmet).

## Consequences
Easier: one owner per inbox, outcome decided on one connection, no split brain. Harder: one extra helper process per Claude session (ADR-0005); every sender resolves addresses from the registry itself; a global launch bound is approximate (no single counter).
