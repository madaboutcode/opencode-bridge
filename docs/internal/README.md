# docs/internal/

Provenance and design notes that are useful for future maintainers but not
appropriate for the public-facing docs.

Contents:

- [claude-messaging-reference.md](claude-messaging-reference.md) — source-based
  reference for the existing Claude inbox callback protocol, mod delivery
  contracts, failure/recovery behavior, and limits relevant to designing the
  separate local Agentgrid bus.

- `handoff-2026-08-26.md` — the build-session handoff that captured the
  initial implementation: API probes, design decisions, live proofs in a
  real MCP client session, deferred followups. Keep this if you need to
  recover the rationale behind a specific SPEC §7/§8 contract.

Nothing in this directory is required to use or contribute to the bridge.
The public docs are [`README.md`](../../README.md), [`SPEC.md`](../../SPEC.md),
and [`CONTRIBUTING.md`](../../CONTRIBUTING.md).
