# docs/specs/CLAUDE.md

Before creating, editing, or extracting any spec under this directory, you
MUST invoke the `writing-specs` skill. It has the full process; this file only
states this project's conventions.

## Format

- **Numbering.** `R1`, `R2`, ... for top-level requirements. `R1.1`, `R1.2`
  for sub-requirements. Numbers are stable identifiers — other specs, QA
  plans, and code comments reference them directly (e.g. "see overview.md
  R3.1"). Never renumber a requirement; if it's superseded, say so in place
  and keep the number.
- **One scenario per requirement, co-located.** Every requirement is followed
  immediately by its own `Given/When/Then` — the primary happy-path example,
  right where the requirement is written, not in a separate QA file.

  ```
  R3 — Active sessions expire after 15 minutes of inactivity.
    Scenario: Given a session with last_activity 16 minutes ago,
    when the expiry check runs, then session status is EXPIRED.
  ```
- **`[REVIEW: ...]` markers for open questions.** If a requirement carries
  forward an unresolved question from the source material, write
  `[REVIEW: <question>]` next to it. Do not silently resolve it by picking an
  answer while writing the spec — that's a design decision, not a transcription
  one.

## Consumer lens

Specs describe what a consumer of the system observes — what they see, send,
or receive — never how the code is structured internally. "The page shows an
error banner" is a spec. "The component calls `fetchSession` in a `useEffect`"
is not. If a sentence names a function, a struct, or a file, it belongs in
the implementation, not here.

## File organization

Seven spec files under `docs/specs/dashboard/`:

| File | Covers |
|---|---|
| `overview.md` | R1, R1.1, R1.2, R1.3 (summary only), R2, R3-R3.4, R5.8, R10 |
| `client.md` | R1.3 (full), R1.4-R1.8, R4, R6.4-R6.6 |
| `layout.md` | R5-R5.11, R9-R9.2 |
| `visuals.md` | R6, R6.1-R6.3, R6.7-R6.10 |
| `interactions.md` | R7-R7.2, R8-R8.2 |
| `claude.md` | R11-R17 (the opt-in Claude-monitoring capability: hook ingress, privacy boundary, local socket) |
| `omp.md` | R18-R24.1 (the opt-in omp-monitoring capability: cooperative push, hello plus one recovery checkpoint per (re)connect then incremental raw events, checkpoint-plus-raw mapping, receipt-ordered lifecycle, bounded ingress, omp health) |

No `docs/specs/glossary.md` and no `docs/specs/interfaces/` — the
`writing-specs` skill treats both as fixed locations, but they exist to serve
the `greybeard`/QA-agent process, which this project isn't using; see
`tasks/2026-09-02-opencode-dashboard/decisions.md`'s "M2 decomposition" entry.
New file reconciliation: the skill pins `docs/specs/interfaces/` for feature-area boundaries, but this project's authoritative convention (this table plus `README.md`'s file map) organizes harness capabilities as dashboard leaf specs — `claude.md` R11-R17 is the precedent. `omp.md` R18-R24.1 therefore follows `dashboard/omp.md`, not `interfaces/`, and the skill's fixed-location rule is explicitly set aside for the same recorded reason as glossary/interfaces.

Read `README.md` in this directory for the spec index.

## Coordination specification

`coordination.md` is a separate product-area spec for local Claude Code/OMP
coordination, not a dashboard leaf. Its R1-R25 identifiers are local to that
file; references must include the filename to avoid ambiguity with dashboard
requirements. It uses the same consumer lens and co-located scenario format.
Explicit review markers distinguish unsettled product choices and technical
verification gaps from agreed requirements. Its source brief is
`../agentgrid-coordination-product-brief.md`.
