//! Per-session rolling change counts feeding the tile sparkline
//! (`tasks/2026-09-06-dashboard-activity-sparkline.design.md` §1).
//!
//! Each tracked session gets a ring of [`BUCKETS`] fixed-width time buckets
//! ([`BUCKET_MS`] each), newest bucket last. A [`record`](ActivityLog::record)
//! call shifts the ring left by however many whole buckets have elapsed
//! since the last record, dropping buckets that fall off the front, then
//! increments the newest bucket. [`counts`](ActivityLog::counts) applies
//! that same shift read-only against the caller's `now`, so a ring nobody
//! has touched in a while reads as all zeros without needing a tick to
//! mutate it.

use std::collections::HashMap;

use crate::snapshot::{SessionId, Timestamp};

pub const BUCKETS: usize = 12;
pub const BUCKET_MS: i64 = 20_000;

#[derive(Debug, Clone, Copy)]
struct Ring {
    counts: [u8; BUCKETS],
    /// Epoch-ms start of the bucket currently in `counts[BUCKETS - 1]`.
    newest_start_ms: i64,
}

impl Ring {
    fn new(now_ms: i64) -> Self {
        Self {
            counts: [0; BUCKETS],
            newest_start_ms: now_ms,
        }
    }

    /// Shifts left by however many whole buckets have elapsed since
    /// `newest_start_ms`, then advances `newest_start_ms` to match. A
    /// negative `elapsed` (clock moved backwards) is treated as zero.
    fn shift_to(&mut self, now_ms: i64) {
        let elapsed_ms = now_ms - self.newest_start_ms;
        if elapsed_ms <= 0 {
            return;
        }
        let elapsed = (elapsed_ms / BUCKET_MS) as usize;
        if elapsed == 0 {
            return;
        }
        if elapsed >= BUCKETS {
            self.counts = [0; BUCKETS];
        } else {
            self.counts.rotate_left(elapsed);
            for c in &mut self.counts[BUCKETS - elapsed..] {
                *c = 0;
            }
        }
        self.newest_start_ms += (elapsed as i64) * BUCKET_MS;
    }
}

/// Rolling per-session activity, one ring per live session.
#[derive(Debug, Default)]
pub struct ActivityLog {
    rings: HashMap<SessionId, Ring>,
}

impl ActivityLog {
    pub fn new() -> Self {
        Self {
            rings: HashMap::new(),
        }
    }

    /// One change for `id` at `now`. Shifts the ring forward first, then
    /// saturating-increments the newest bucket. Creates the ring if `id`
    /// hasn't been seen before.
    pub fn record(&mut self, id: &SessionId, now: Timestamp) {
        let now_ms = now.epoch_millis();
        let ring = self
            .rings
            .entry(id.clone())
            .or_insert_with(|| Ring::new(now_ms));
        ring.shift_to(now_ms);
        let last = ring.counts.len() - 1;
        ring.counts[last] = ring.counts[last].saturating_add(1);
    }

    /// Drops all history for `id` (session went away).
    pub fn forget(&mut self, id: &SessionId) {
        self.rings.remove(id);
    }

    /// Counts as of `now`, oldest first. Pure: does not mutate the stored
    /// ring, so a ring last touched 4+ minutes ago reads as all zeros
    /// without a `record` call. Unknown id -> all zeros.
    pub fn counts(&self, id: &SessionId, now: Timestamp) -> [u8; BUCKETS] {
        match self.rings.get(id) {
            Some(ring) => {
                let mut copy = *ring;
                copy.shift_to(now.epoch_millis());
                copy.counts
            }
            None => [0; BUCKETS],
        }
    }
}

#[cfg(test)]
#[path = "activity_tests.rs"]
mod tests;
