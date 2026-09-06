# Dashboard activity sparkline — Spec and design

Requirements: `tasks/2026-09-06-dashboard-activity-sparkline.requirements.md` (R1–R13).
Lands on the hybrid session block (`src/mosaic/block.rs`) after the v2 rename.

## Spec (what a reader sees)

Handle row of every top-level session block:

```
 Reviewing dashboard requirement… ⠋ running 3m
├ Velu                               ▂▃▅▇▆▃▁▁▁▁▁▁
```

- 12 cells, right-aligned to the block's inner width, oldest bucket left, newest right.
- Cell glyph: 0 changes → `▁` in TEXT_DIM. n ≥ 1 → `▂▃▄▅▆▇█`[min(n,7)-1] in TEXT_SECONDARY.
- Omitted entirely when `nick.len() + 2 + 12 > inner_width` of the handle row (R11).
- Identical in Nerd and Plain icon modes. Selection does not recolour it.
- Text dumps (`renders/*.txt`) therefore show `▁▁▁▁▁▁▁▁▁▁▁▁` for every fixture session; fixtures carry no history.

**2026-09-06:** height still comes from the total changes in a bucket, but colour now marks who made most of them — `TEXT_SECONDARY` when the session's own changes are the majority, purple (`SPARK_SUBAGENT`) when subagent changes are, and `TEXT_SECONDARY` on a tie. Zero stays `▁` in `TEXT_DIM` as before.

## Design

### 1. `src/shell/activity.rs` — the ring (new, no dependencies on mosaic)

```rust
pub const BUCKETS: usize = 12;
pub const BUCKET_MS: i64 = 20_000;

pub struct ActivityLog { rings: HashMap<SessionId, Ring> }
struct Ring { counts: [u8; BUCKETS], newest_start_ms: i64 }  // start of counts[11]'s bucket

impl ActivityLog {
    pub fn new() -> Self;
    /// One change for `id` at `now`. Shifts the ring forward first.
    pub fn record(&mut self, id: &SessionId, now: Timestamp);
    pub fn forget(&mut self, id: &SessionId);
    /// Counts as of `now`, oldest first. Pure: a ring last touched 4+ minutes
    /// ago reads as all zeros without mutation. Unknown id → all zeros.
    pub fn counts(&self, id: &SessionId, now: Timestamp) -> [u8; BUCKETS];
}
```

Shift rule: `elapsed = (now_ms - newest_start_ms) / BUCKET_MS`; shift left by `elapsed` (≥ BUCKETS → all zero), `newest_start_ms += elapsed * BUCKET_MS`. First `record` for an id sets `newest_start_ms = now_ms`. Counts saturate at `u8::MAX`.

Because `counts` is pure, buckets "advance on the tick" (R6) for free: render reads with the frame's `now`.

### 2. Change detection — `App::apply_events` (`src/shell/app.rs`)

Before `self.live.apply_events(events)`:

```
for ev in &events {
    Snapshot(new) => match self.live.get(&new.session_id) {
        None => activity.record(id, now),
        Some(old) => if differs_ignoring_last_updated(old, new) { activity.record(id, now) }
    }
    Gone(id) => activity.forget(id)
}
```

`differs_ignoring_last_updated`: clone `old`, set its `last_updated = new.last_updated`, compare with `!=` (SessionSnapshot derives PartialEq). Add `LiveState::get(&SessionId) -> Option<&SessionSnapshot>` in `live.rs` if absent. `now` is `Timestamp::now()` at apply time (apply_events has no `now` today; add a parameter, caller in `run` already reads the clock per tick — reuse it).

### 3. Parent fold — `App::render`

After `reclassify`, build `HashMap<SessionId, [u8; 12]>` for every top-level session: own counts plus element-wise saturating sum of every child's counts (children = snapshots whose `parent_id == this id`, regardless of the child's state). Pass as `activity: &HashMap<SessionId, [u8; BUCKETS]>` through `mosaic::draw` → `build_projects` → `session_view`, landing as `SessionView.activity: [u8; 12]` (all zeros when missing). `examples/mosaic_dump.rs` passes an empty map.

**2026-09-06:** the fold keeps the two sources separate instead of summing them into one number. `mosaic::ActivityCell { own: u8, subs: u8 }` (with a saturating `total()`) replaces the bare `u8` cell everywhere in this chain — `fold_activity`'s `HashMap<SessionId, [ActivityCell; BUCKETS]>`, `SessionView.activity`, `session_view`, `build_projects`. `own` is the session's own bucket count; `subs` is the saturating sum of every direct child's count in that bucket. The sparkline's height rule doesn't change — `total()` is what it always summed to — only the colour rule downstream does.

### 4. Render — `src/mosaic/block.rs` handle row

Where the handle row draws `├ <nick>`: if `nick_width + 2 + 12 <= inner_width`, append spans right-aligned: one span per cell, glyph and colour per the spec table above. Put the glyph mapping in `palette.rs` as `pub fn spark_glyph(n: u8) -> (&'static str, Color)` so it is testable alone.

**2026-09-06:** `spark_glyph` takes an `ActivityCell` instead of a bare count. Glyph still comes from `cell.total()` on the same seven-step ramp. Colour is `palette::SPARK_SUBAGENT` (Tokyo Night purple, `Rgb(0xbb, 0x9a, 0xf7)`) when `subs > own`, otherwise `TEXT_SECONDARY` — a tie goes to the main agent. Zero total is still `▁`/`TEXT_DIM` regardless of the split.

### 5. Tests (evidence)

activity_tests.rs:
- record twice in one bucket → newest cell 2, rest 0
- record, then counts at +20s → value moved one cell left, newest 0
- record, then counts at +4min → all zeros; at +3m59s → oldest cell holds it
- unknown id → zeros; forget → zeros
- 300 records in one bucket saturate without panic

app tests (in the existing app tests file):
- same snapshot re-sent with a newer `last_updated` → no record
- snapshot with changed `current_action` → one record
- parent fold: parent 1 change, child 2 changes in the same bucket → parent's newest cell 3

block/palette tests:
- `spark_glyph(0)` is `▁`/TEXT_DIM, `spark_glyph(1)` is `▂`, `spark_glyph(9)` is `█`
- handle row at inner width 40, nick "Velu" → 12 glyphs end at the last inner column
- handle row at inner width 17 → no sparkline, nick unchanged

Golden renders regenerated with the baseline row; diff must show only the handle-row change.

## Ownership split

- `spark-core` (coder): §1 + `LiveState::get` + activity_tests. No mosaic files, no app.rs.
- `spark-render` (coder, after mosaic phase 3 reports): §2–§5 remainder.
