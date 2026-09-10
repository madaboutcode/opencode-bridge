# Implementation Plan: Quota Pace Marker

## Purpose

Add a visible even-pace reference to the existing one-line quota bar. The
current filled portion continues to represent actual usage; a `◆` marker shows
where usage would be if it were progressing linearly toward 100% at reset.
This gives the dashboard a trend signal without adding rows or replacing the
existing quota/countdown layout.

## File Tree

```text
crates/dashboard/src/mosaic/
  quota_band.rs        # pace marker rendering and bar composition
  quota_band_tests.rs  # marker position, omission, and width tests
```

## Data Models

No new data model. Use the existing `QuotaWindow` values:

- `used_percent: f32` — actual usage, still rendered as the filled bar.
- `resets_at: Option<DateTime<Utc>>` — window end.
- `period_seconds: u64` — window duration.

The pace fraction is the existing `elapsed_fraction(resets_at, period_seconds,
now_ms)` result, clamped to `0.0..=1.0`.

## Orchestration

`window_spans(...)` continues to own the selected window's complete display:

1. Derive the actual fill count from `used_percent`.
2. Derive the pace marker position from `elapsed_fraction` when the window is
   available and has a usable reset/duration.
3. Compose the same fixed-width 13-cell bar, replacing the cell at the pace
   position with `◆`.
4. Style the marker as a neutral reference glyph; actual usage keeps its
   existing pace-aware color.
5. Omit the marker when no pace can be computed, when the row has no data, or
   when the bar is unavailable/quota-over.

The composed bar must remain exactly `BAR_CELLS` cells wide so all existing
   column/countdown alignment remains unchanged.

## Boundaries

### IN SCOPE

- Add the `◆` pace marker to the selected quota bar.
- Keep current actual-usage fill, colors, countdown, width degradation, and
  window toggle behavior.
- Add unit tests for marker placement and omission conditions.

### OUT OF SCOPE

- No second pace row.
- No historical snapshot storage or slope calculation.
- No change to provider polling or quota data models.
- No change to provider labels, window selection, or countdown wording.

### MUST NOT CHANGE

- The 13-cell bar width and fixed account-column geometry.
- Existing quota-over cross behavior.
- Existing no-data/stale rendering semantics.
- Existing `fill_color` thresholds and pace-aware warning behavior.

### MUST FOLLOW

- Use plain single-cell Unicode compatible with the current renderer; `◆` is
  the selected pace glyph.
- Keep helpers pure and unit-testable.
- Use the existing `elapsed_fraction` calculation rather than duplicating the
  window arithmetic.
- Preserve the repository's Rust formatting and test conventions.

## Pre-Decisions

### Marker versus second line

- **Options:** add a second pace line; replace the bar with marker-only ruler;
  overlay a pace marker on the existing bar.
- **Choice:** overlay the marker.
- **Rationale:** the user rejected the two-line representation and asked for
  the pace signal on the current line. This keeps the change compact and
  reversible while retaining the existing actual-usage signal.

### Marker when pace is unavailable

- **Options:** place `◆` at zero; omit it; show a placeholder.
- **Choice:** omit it.
- **Rationale:** a zero-position glyph would falsely imply a known pace. The
  current renderer already treats missing reset/duration as “pace unknown.”

### Marker styling

- **Options:** use warning color; use actual fill color; use neutral primary
  text color.
- **Choice:** neutral primary text color.
- **Rationale:** the marker identifies the reference position, not an alert.
  Existing actual-fill coloring continues to communicate over-pace urgency.

## Testing Strategy

- **FEATURE TEST:** construct a window with a known 50% elapsed fraction and
  assert the composed bar is 13 cells wide and contains exactly one `◆` at the
  expected pace cell. This fails if the new marker path is removed.
- Test start/end pace positions map to the first/last bar cell.
- Test missing reset or zero duration omits the marker and preserves the old
  fill/empty bar text.
- Test no-data, unavailable/quota-over, and stale paths do not add a marker.
- Run the dashboard crate test suite and workspace formatting check.

## Verification Checkpoints

| After step | Verify by | Failure action |
|---|---|---|
| Marker helper added | Targeted quota-band tests compile and pass | Fix helper contract before wiring it into the renderer |
| Renderer wired | Feature test sees one correctly positioned `◆` | Inspect cell composition and preserve fixed width |
| Full change complete | `cargo test -p dashboard` and `cargo fmt --check` | Fix regressions before commit |

## Migration / Rollback

No data migration. Rollback is a single code revert: removing the marker
composition restores the existing bar behavior; all input fields remain
backward-compatible.

## Acceptance Criteria

- [ ] A known-pacing quota window shows exactly one `◆` at its even-pace cell.
- [ ] The bar remains exactly 13 cells wide.
- [ ] Actual fill and existing colors remain unchanged except where the marker
      occupies one visual cell.
- [ ] Unknown pace, stale/no-data, and quota-over states do not show `◆`.
- [ ] Existing dashboard quota-band tests pass.
- [ ] New feature verification tests pass.
- [ ] The change is committed only on the isolated `quota-pace-marker` branch.

## Task Breakdown

### Task 1: Add marker composition and focused tests

- **What:** Add pure pace-marker composition to the existing quota bar and test
  known, unknown, and suppressed states.
- **Files:** `crates/dashboard/src/mosaic/quota_band.rs`,
  `crates/dashboard/src/mosaic/quota_band_tests.rs`
- **Depends on:** none
- **Agent:** you
- **Verify:** targeted quota-band tests, then `cargo test -p dashboard`

### Task 2: Format and inspect the isolated diff

- **What:** Run formatting and review the final diff for scope/width
  regressions.
- **Files:** same two files
- **Depends on:** Task 1
- **Agent:** you
- **Verify:** `cargo fmt --check`, `git diff --check`, and branch status
