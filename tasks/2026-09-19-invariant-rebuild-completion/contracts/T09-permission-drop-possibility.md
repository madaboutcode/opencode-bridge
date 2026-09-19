# T09 — Can a permission event be lost on a healthy SSE connection?

**Contract version** — 1

**Context** — goal: determine whether the failure scenario T07 named
(opencode drops a `permission.asked`/`permission.replied` SSE frame while
the connection stays fully healthy — no disconnect, no reconnect) is
actually possible, or whether SSE's TCP-backed in-order delivery guarantee
combined with how opencode2 emits these events means it cannot happen —
the same shape of question that closed Milestone 3 (subsumed by an
existing guarantee vs. a genuine independent gap) · who uses it: decides
whether Milestone 4a needs its own mechanism for permission-event loss, or
whether that concern is already unreachable · scale: one factual/design
question · criticality: reversible investigation, no code changes. This
may come back inconclusive from available material — say so plainly
rather than guessing a yes/no the evidence doesn't support.

**Delivery profile** — `tasks/2026-09-19-invariant-rebuild-completion/delivery-profile.md`
version 1 · task override: none.

**Boundaries** — owns: read whatever documentation exists on opencode2's
SSE delivery semantics — check `SPEC.md` at the repo root, anything in
`docs/internal/` (e.g. `opencode-wire-behavior-2026-08-27.md`), and
anything in `crates/opencode-client/`'s doc comments about SSE reliability
or dropped-frame behavior. Read the two design documents T07 identified as
the actual source of the permission lane's no-sequence-number design —
`tasks/2026-09-10-turn-boundary-fence-race-implementation.plan.md` §6/§7
and `tasks/2026-09-09-opencode-permission-detection.design.md` §7 — for
whether the original designers already considered and answered whether
these events can be dropped server-side (as opposed to just choosing not
to add sequence numbers for other reasons). No opencode2 server source is
available in this repository (checked) — if the question can't be
resolved from documentation, state that directly and name what would
resolve it (e.g., a live test forcing high SSE backpressure or load to see
if opencode2 sheds ephemeral events under stress, or a question for
opencode2's own maintainers/docs outside this repo). must not touch: no
code edits.

**Conventions** — read-only task; cite exact file:line/section for every
claim.

**Skills to read and apply** — none (pure investigation).

**Acceptance — done when** — `evidence/T09-permission-drop-possibility.md`
states, with citations, one of: (a) permission events are
transport/server-guaranteed to never be dropped on a healthy connection —
citing what guarantees this; (b) they can genuinely be dropped — citing
the mechanism (e.g., opencode2 explicitly documents these as best-effort,
or applies backpressure shedding to ephemeral events); or (c) the
available material in this repository is inconclusive — naming exactly
what evidence would resolve it and why it isn't available here.

**Gate** — artifact-read (bare)

**Dependencies** — none.
