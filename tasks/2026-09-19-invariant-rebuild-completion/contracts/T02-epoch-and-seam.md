# T02 — Invariant 2 preconditions: epoch feasibility + falsification seam

**Contract version** — 1

**Context** — goal: confirm the Monotonic Epoch design (adapter-local epoch,
incremented per turn start, stamped onto ingested events at ingress, stale
events discarded) is feasible on Claude's side given its real hook contract,
and name Invariant 2's falsification observable plus a concrete injection
seam per harness · who uses it: gates whether Milestone 2 may enter
Decomposition — the advisor's explicit blocking condition at scoping · scale:
one design decision, both harnesses · criticality: reversible
investigation/design-note, no code changes.

**Delivery profile** — `tasks/2026-09-19-invariant-rebuild-completion/delivery-profile.md`
version 1 · task override: none.

**Boundaries** — owns: read-only inspection of `docs/specs/dashboard/CLAUDE.md`
R14 (hook field table), `crates/dashboard/src/claude/` (hook ingestion path),
`crates/dashboard/src/opencode/mapper.rs` and `crates/opencode-client/src/`
(SSE `durable.seq` / sequence handling, for comparison against Claude's lack
of one); produces `evidence/T02-epoch-and-seam.md`. must not touch: no code
edits.

**Conventions** — read-only task; cite exact file:line for every claim about
what fields exist or don't.

**Skills to read and apply** — none (pure investigation/design-note).

**Acceptance — done when** — `evidence/T02-epoch-and-seam.md` states, with
citations:
1. Whether an adapter-local epoch (never read off the wire — incremented
   locally on each observed turn start, stamped onto the event before it
   reaches shared core) is implementable given Claude's hook field table as
   it actually exists today (name which fields are present/absent).
2. Per harness, the observable phenomenon that would differ if Invariant 2
   were violated (i.e., what a human or test would see if an out-of-order
   event were wrongly applied).
3. A concrete injection seam in each adapter a test could use to feed an
   out-of-order event deliberately — or, if none exists today, the minimal
   seam to add and where.

**Gate** — artifact-read (bare)

**Dependencies** — none.
