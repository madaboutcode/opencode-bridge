# T08 — Atomic omp health header pair

**Contract version** — 1

**Context** — goal: render independent `omp`/`omp-off` status in the existing right header without partial narrow-width text · who uses it: TUI users · scale: one span pair per frame · criticality: visible status, low reversibility risk but no regression to existing pairs

**Source authority** — `PLAN.md` §§3, 8–9, 11 T8, 12 G5, 13–14; `docs/specs/dashboard/omp.md` R18, R24; shared `visuals.md` R6 and `layout.md` R5.3.

**Production reference** — `crates/dashboard/src/mosaic/mod.rs:310-399` header composition at revision `00dc226048ca2f072f10b3dcf1fe49edb2fa7aed`.

**Delivery profile** — run `delivery-profile.md` version 1

**Boundaries** — owns only the health-pair construction/width/render hunk in `crates/dashboard/src/mosaic/mod.rs` · must not touch tests (T9), palette, health model, layout/card/footer, or other files

**Conventions** — mosaic stays harness-wire-agnostic and reads only `HealthSnapshot`; use existing palette status colors/gap/BOLD style; no new glyph/color outside palette.

**Skills to read and apply** — `code-quality`

**Gate** — report-only (refine-loop)

**Dependencies** — T06; may run parallel with T07 because files are disjoint

## File tree

```text
crates/dashboard/src/mosaic/mod.rs # draw_header health tuple/width/spans hunk only
```

## Skeleton

```rust
fn draw_header(/* existing signature */) {
  // 1. Build existing count texts unchanged.
  // 2. Map HealthSnapshot into three atomic pairs:
  //    opencode, claude, omp = (`● omp`, running color) or (`○ omp-off`, dim).
  // 3. Compute complete-pair widths including fixed inter-pair gaps.
  // 4. Admit health pairs in existing order only when each complete next pair fits;
  //    omit omp atomically first at narrow widths, never truncate it.
  // 5. Render admitted spans with existing style and leave count alignment rules unchanged.
}
```

## Behavioral contract

- `OmpState::Listening` renders exactly `● omp` using existing running color/bold; `Unavailable` renders exactly `○ omp-off` using dim color/bold convention.
- Omp is independent: changing it cannot alter opencode/Claude label, color, state, or ordering.
- Wide headers show all three health pairs. At narrower widths the complete omp pair plus preceding gap is omitted atomically; no `omp`, `omp-`, glyph-only, or clipped fragment appears. Further narrowing follows existing whole-health/count behavior.
- Width arithmetic uses displayed character count consistently with existing code and preserves the right margin/alignment.
- `health: None` preserves existing no-health output.

## Expected failures

Zero-width returns unchanged. Insufficient width omits optional health rather than overlapping left/count content. Unknown state is impossible via enum and must not gain a fallback label.

## Must not

- Do not alter opencode/Claude mappings, counts, left title, footer, layout, palette, `HealthSnapshot`, tests, or any other file.
- No separate omp-only draw pass or hardcoded new color.

## Acceptance evidence

Throwaway render inspection at a wide width shows on/off variants; boundary widths around exact omp-pair fit show all-or-nothing omission and unchanged earlier pairs. No committed test and no project-wide command.

## One-task commit instruction

After UI-half G5 review passes, commit only the `draw_header` health hunk in one T08 commit.

## Review Frame

**As of:** contract version 1

**Context:** Independent visible omp health pair in the existing header.

**Expectations:** Confirm exact labels/styles, independence from existing pairs, complete-pair width arithmetic, atomic narrow omission, preserved alignment, and unchanged no-health output.

**Depth:** Focused UI review at fit boundaries because partial rendering or pair regression is the credible risk.

## Implementation gate criteria

- Single hunk, existing composition retained.
- Exact labels and atomic width behavior.
- No palette/other-harness changes.
