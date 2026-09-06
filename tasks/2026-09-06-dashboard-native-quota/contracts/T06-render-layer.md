# T06 — render layer extension

**Contract version** — 1

**Context** — goal: extend the existing quota band renderer to consume the
new provider-agnostic `Vec<AccountQuota>` shape and the session/weekly toggle
· who uses it: Ajeesh, looking at the dashboard · scale: 5 rows today ·
criticality: medium — R11's existing rendering rules (13-cell bar, pace
colour, stale dimming, degradation ladder) must survive unchanged; this task
extends inputs, not the rendering rules themselves.

**Delivery profile** — `../delivery-profile.md` version 1 · task override: none.

**Boundaries** — owns: `crates/dashboard/src/mosaic/quota_band.rs` (edit
in place). Must not touch: `quota/provider.rs`, `quota/model.rs` (T01,
consume only), any `quota/providers/*`, `quota/scheduler.rs`.

**Conventions** — `cargo check -p dashboard` / `cargo test -p dashboard` must
pass. Read `tasks/2026-09-06-dashboard-quota-band.design.md` first — R11's
rendering rules are kept as-is per this run's own design doc header; do not
redesign them.

**Skills to read and apply** — `code-quality`.

**Acceptance — done when** — consumes `Vec<AccountQuota>` (window lookup via
`windows.get(&WindowKind::Session)` / `Weekly` per current toggle mode, not
two named struct fields); `w` toggles session/weekly for all rows
simultaneously, `wk`/`5h` label swap, weekly-mode gutter-row marker (exact
wording is this task's call per design §9); `Paused`, `CredentialDead`,
`Unusable`, `EntitlementMissing` each render as their own fixed-position
glyph, no text, mutually distinguishable; paused rows keep the countdown
ticking while freezing only the percent; stale dimming applies independently
on top of any of the four non-Active glyphs (not a two-way branch); `NoDataYet` rows (derived from `last_success_at.is_none()` while
`state == Active` — not its own `RowState` enum variant, see T05) show
label + no glyph, empty bar, no countdown, no stale dimming — distinct from
all four failure glyphs and from a dimmed/stale Active row; **the same
`last_success_at.is_none()` suppression applies regardless of `RowState`**
(advisor finding — a `Paused` row whose token expired before any fetch
succeeded, or any `Unusable` row, has `last_success_at == None` for its
whole life; neither may be dimmed as stale nor show a countdown, only its
own state glyph and an empty bar); label
fallback to `account_key` when a non-alone account has no db-sourced label
(same rule T03 implements at the data layer — this task just doesn't break it
by re-deriving label logic). `w`'s old binding ("reset active window to 15m")
moves to `0` in code (the `interactions.md` doc edit itself is out of scope
per PLAN.md — separate `writing-specs` change).

**Gate** — bare (conductor reads the diff + a description of what a manual
toggle/render check showed).

**Dependencies** — T01.
