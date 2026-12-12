# ADR-0002: A registry directory holds one entry per session, written only by that session's integration

Status: accepted
Date: 2026-10-08

## Context
Without a hub (ADR-0001), discovery (R4–R6) and the dashboard (R19) need a shared view. Socket files outlive sessions (F37, verified), and no process exists to clean up after a crash (S2.13). Readers must never see a partial entry (S2.14).

## Decision
A user-private (0700) registry directory with one file per grid identity. Only the session's own integration writes its entry, by write-to-temp then rename. The entry carries identity, harness, native id, cwd, project, name, pid + birth token, inbox address, launch-correlation token, Herdr pane id when known, and the latest activity observation with its time. Liveness is decided from pid + birth token only, never from file or socket presence. Any reader may delete an entry whose process is proven gone; an unparseable entry reads as `unknown`, never gone. The dashboard only reads.

## Options considered
- Registry derived from Herdr and harness registries: misses user-opened sessions outside Herdr (R2).
- Registry served by a process: a hub (P3).
- Entries written by `$.fs.write` from the Claude mod: not atomic, no rename (F42).
- Do nothing: no discovery.

## Consequences
Easier: dashboard join is a directory read; crash cleanup needs no daemon. Harder: the format is read by Rust and written by two integrations, so it needs one definition and conformance vectors (see design-decomposition.md). The Claude entry must be written by the helper, not the mod.
