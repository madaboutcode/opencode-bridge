//! The squarified-treemap algorithm (Bruls et al.), ported from the
//! verified spike
//! (`tmp/20260901-prototype-dashboard-layout/src/squarify.rs`); this file
//! has no domain knowledge at all (no session/project/attention-state
//! concept), so there was nothing to adapt for real data — see that spike
//! file's own tests, reproduced below, for the behavior this port
//! originally matched exactly (T11 contract, acceptance criterion 1).
//!
//! **Superseded 2026-09-06:** the "used unmodified" claim above no longer
//! holds. The original port treated a tile as ideal when its width equals
//! its height in *cells*. But a terminal cell is about twice as tall as it
//! is wide, and tile content is text lines read left to right, so a
//! cell-square tile reads on screen as a tall, narrow column — the wrong
//! shape for text. This file now targets [`TARGET_ASPECT`] (4:1 in cells,
//! about 2:1 on screen) instead of 1:1, in both the orientation choice and
//! the row-building aspect penalty. See `layout.md` R5's dated note for the
//! rationale in the caller's terms.

use ratatui::layout::Rect;

/// Ideal tile width:height in cells. A terminal cell renders about twice as
/// tall as it is wide, so a 4:1 cell aspect reads as roughly 2:1 on
/// screen — wide enough for the tile's text-line content to actually use
/// its width instead of wrapping into a tall column. Used both to decide a
/// rect's strip orientation and to score candidate rows during packing (see
/// `squarify_recurse` below). Superseded 2026-09-06's target for the prior
/// 1:1 ("square in cells") value.
const TARGET_ASPECT: f64 = 4.0;

/// A leaf item for the squarified treemap. `label` is unused by the
/// algorithm itself — kept only so a caller building `TreemapItem`s can
/// carry a human-readable tag through for debugging, same as the spike.
#[derive(Debug, Clone)]
pub struct TreemapItem {
    pub id: String,
    pub weight: f64,
}

/// Compute squarified treemap layout for the given items within `area`.
/// Returns a Vec of (item_index, Rect) pairs.
/// Items with zero or negative weight are ignored.
pub fn squarify(items: &[TreemapItem], area: Rect) -> Vec<(usize, Rect)> {
    if items.is_empty() || area.width == 0 || area.height == 0 {
        return vec![];
    }

    // Filter to only positive weight items, keeping original indices
    let valid_items: Vec<(usize, &TreemapItem)> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| item.weight > 0.0)
        .collect();

    if valid_items.is_empty() {
        return vec![];
    }

    let total_weight: f64 = valid_items.iter().map(|(_, item)| item.weight).sum();
    let total_area = (area.width as f64) * (area.height as f64);
    let mut result = Vec::new();
    squarify_recurse(
        &valid_items,
        0..valid_items.len(),
        area,
        total_area,
        total_weight,
        &mut result,
    );
    result
}

// Index-based loops throughout this function are kept verbatim from the
// verified spike (`tmp/20260901-prototype-dashboard-layout/src/squarify.rs`)
// rather than rewritten to satisfy clippy's iterator-style preference —
// several of these indices (`idx`, `j`) are also used in arithmetic beyond
// plain indexing (`is_last_tile`, `remaining_tiles`), and this is the one
// module the T11 contract asks to be a byte-faithful port with "no
// behavioral change from the spike's verified output shape" (acceptance
// criterion 1); a mechanical rewrite risks exactly the kind of subtle
// off-by-one the port is supposed to avoid.
#[allow(clippy::needless_range_loop)]
fn squarify_recurse(
    items: &[(usize, &TreemapItem)],
    indices: std::ops::Range<usize>,
    rect: Rect,
    _total_area: f64,
    remaining_weight: f64,
    result: &mut Vec<(usize, Rect)>,
) {
    let count = indices.len();
    if count == 0 {
        return;
    }
    if count == 1 {
        let (orig_idx, _) = items[indices.start];
        result.push((orig_idx, rect));
        return;
    }

    // Wide rect → vertical strip on the left (carved from width, spans full height)
    // Tall rect → horizontal strip on top  (carved from height, spans full width)
    // "Wide" means wider than TARGET_ASPECT, not merely wider than tall —
    // a rect has to clear the 4:1 bar before it's worth slicing side by
    // side; short of that, stacking keeps tiles closer to the target shape
    // (2026-09-06, see module doc).
    let is_wide = rect.width as f64 / rect.height as f64 > TARGET_ASPECT;
    // For aspect-ratio computation:
    //   strip_dim  = strip_fraction * (dimension strip is carved from)
    //   tile_long  = (item_weight / row_weight) * (dimension tiles stack along)
    let strip_base = if is_wide { rect.width } else { rect.height } as f64;
    let tile_base = if is_wide { rect.height } else { rect.width } as f64;

    // ── Find the best split point (worst aspect ratio) ──
    let mut worst_ratio = f64::INFINITY;
    let mut split = indices.start + 1;
    let mut row_weight = 0.0f64;

    for i in indices.clone() {
        row_weight += items[i].1.weight;
        let strip_fraction = row_weight / remaining_weight;
        let strip_dim = strip_fraction * strip_base;

        let mut best_worst = f64::NEG_INFINITY;
        for j in indices.start..=i {
            let tile_long = (items[j].1.weight / row_weight) * tile_base;
            // Distance from TARGET_ASPECT, not from 1.0: `r` is the
            // candidate tile's own width:height (in cells), computed from
            // whichever of strip_dim/tile_long plays width vs. height for
            // this orientation — see the doc comment above `is_wide`.
            // Widest at the target scores 1.0 (perfect); further from it
            // either way (too wide or too narrow) scores higher (worse),
            // same shape as the original square-target penalty just
            // re-centered (2026-09-06).
            let r = if is_wide {
                // Vertical strip: strip_dim is the (shared) tile width,
                // tile_long is this tile's own height.
                strip_dim / tile_long
            } else {
                // Horizontal strip: tile_long is this tile's own width,
                // strip_dim is the (shared) tile height.
                tile_long / strip_dim
            };
            let penalty = (r / TARGET_ASPECT).max(TARGET_ASPECT / r);
            best_worst = best_worst.max(penalty);
        }

        if best_worst <= worst_ratio {
            worst_ratio = best_worst;
            split = i + 1;
        } else {
            break;
        }
    }

    // ── Layout the chosen row ──
    let row_weight_sum: f64 = items[indices.start..split]
        .iter()
        .map(|(_, item)| item.weight)
        .sum();
    let row_fraction = row_weight_sum / remaining_weight;
    let is_last_row = split == indices.end;

    if is_wide {
        // ── Vertical strip on the LEFT ──
        let strip_width = if is_last_row {
            rect.width
        } else {
            let exact = row_fraction * (rect.width as f64);
            let sw = exact.round() as u16;
            let max_w = rect.width.saturating_sub(1).max(1);
            sw.min(max_w).max(1)
        };

        let mut laid_y = rect.y;

        for idx in indices.start..split {
            let (orig_idx, item) = items[idx];
            let is_last_tile = idx == split - 1;
            let tile_height = if is_last_tile {
                rect.y + rect.height - laid_y
            } else {
                let exact = (item.weight / row_weight_sum) * (rect.height as f64);
                let h = exact.round() as u16;
                let remaining_tiles = (split - idx - 1) as u16;
                let space_left = rect.y + rect.height - laid_y;
                h.min(space_left.saturating_sub(remaining_tiles).max(1))
                    .max(1)
            };

            result.push((
                orig_idx,
                Rect {
                    x: rect.x,
                    y: laid_y,
                    width: strip_width,
                    height: tile_height,
                },
            ));
            laid_y += tile_height;
        }

        if !is_last_row {
            let remaining_rect = Rect {
                x: rect.x + strip_width,
                y: rect.y,
                width: rect.width - strip_width,
                height: rect.height,
            };
            squarify_recurse(
                items,
                split..indices.end,
                remaining_rect,
                _total_area,
                remaining_weight - row_weight_sum,
                result,
            );
        }
    } else {
        // ── Horizontal strip on TOP ──
        let strip_height = if is_last_row {
            rect.height
        } else {
            let exact = row_fraction * (rect.height as f64);
            let sh = exact.round() as u16;
            let max_h = rect.height.saturating_sub(1).max(1);
            sh.min(max_h).max(1)
        };

        let mut laid_x = rect.x;

        for idx in indices.start..split {
            let (orig_idx, item) = items[idx];
            let is_last_tile = idx == split - 1;
            let tile_width = if is_last_tile {
                rect.x + rect.width - laid_x
            } else {
                let exact = (item.weight / row_weight_sum) * (rect.width as f64);
                let w = exact.round() as u16;
                let remaining_tiles = (split - idx - 1) as u16;
                let space_left = rect.x + rect.width - laid_x;
                w.min(space_left.saturating_sub(remaining_tiles).max(1))
                    .max(1)
            };

            result.push((
                orig_idx,
                Rect {
                    x: laid_x,
                    y: rect.y,
                    width: tile_width,
                    height: strip_height,
                },
            ));
            laid_x += tile_width;
        }

        if !is_last_row {
            let remaining_rect = Rect {
                x: rect.x,
                y: rect.y + strip_height,
                width: rect.width,
                height: rect.height - strip_height,
            };
            squarify_recurse(
                items,
                split..indices.end,
                remaining_rect,
                _total_area,
                remaining_weight - row_weight_sum,
                result,
            );
        }
    }
}

#[cfg(test)]
#[path = "squarify_tests.rs"]
mod tests;
