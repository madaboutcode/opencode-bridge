# T07 — Does SSE's permission lane subsume REST permission reconciliation?

**Contract version** — 1

**Context** — goal: determine whether SSE's `permission.asked`/
`permission.replied` events already deliver everything the reconcile
sweep's permission-lane reconciliation (`opencode/mod.rs:284-309`,
`begin_permission_reconcile_at`/`apply_permission_reconcile`, design §7)
adds on top, or whether it recovers something structurally unreachable via
SSE alone · who uses it: Milestone 4a's scoping decision, alongside T06 ·
scale: one gating fact · criticality: reversible investigation, no code
changes.

**Delivery profile** — `tasks/2026-09-19-invariant-rebuild-completion/delivery-profile.md`
version 1 · task override: none.

**Boundaries** — owns: read-only investigation of
`crates/dashboard/src/opencode/mapper.rs`'s permission-reconcile code path
and its own doc comments/CONTRACT block explaining why it exists (design
§7 — also read `tasks/2026-09-14-invariant-rebuild/design-candidates.md`'s
"Gap 3" section, already annotated during this run's Reconciliation as
superseded-by-Invariant-4, for the original reasoning); read how
`permission.asked`/`permission.replied` are processed on the SSE lane
(`mapper.rs:1188-1191`, carved out of the `durable.seq` gate per T02).
Determine specifically: does the REST reconcile pass only ever recover a
permission event that was dropped or missed during an SSE gap (a pure
backstop for the same population SSE already carries), or does it surface
permission state SSE structurally cannot deliver at all (independent of
any gap)? If it's purely a gap-backstop: does that mean Milestone 4a's
reconnect handshake needs to independently re-query current permission
state on reconnect, the same way it re-queries session state, to fully
close that gap — or does the handshake's session-state re-query already
imply permission state is safe? must not touch: no code edits.

**Conventions** — read-only task; cite exact file:line for every claim
about what a code path does or doesn't cover.

**Skills to read and apply** — none (pure investigation).

**Acceptance — done when** — `evidence/T07-permission-reconcile-subsumption.md`
states, with citations, a clear verdict: is the sweep's permission-lane
reconciliation fully subsumed by SSE plus Milestone 4a's planned
reconnect handshake (matching the pattern that closed Milestone 3), or
does it have a genuine independent role the handshake as currently
designed does not cover? If independent, name the concrete scenario a
test or a human could observe where SSE-only tracking gets permission
state wrong and REST reconciliation corrects it.

**Gate** — artifact-read (bare)

**Dependencies** — none.
