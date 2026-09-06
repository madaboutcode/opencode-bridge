use super::*;
use crate::snapshot::HarnessKind;

const KIND: HarnessKind = HarnessKind("test");

fn id(native: &str) -> SessionId {
    SessionId::new(KIND, native)
}

fn ms(millis: i64) -> Timestamp {
    Timestamp::from_epoch_millis(millis)
}

#[test]
fn record_twice_in_one_bucket_leaves_newest_cell_at_two_rest_zero() {
    let mut log = ActivityLog::new();
    let s = id("s1");
    log.record(&s, ms(0));
    log.record(&s, ms(1_000));

    let counts = log.counts(&s, ms(1_000));
    assert_eq!(counts[BUCKETS - 1], 2);
    assert_eq!(&counts[..BUCKETS - 1], &[0; BUCKETS - 1]);
}

#[test]
fn record_then_counts_after_one_bucket_moves_value_left_newest_is_zero() {
    let mut log = ActivityLog::new();
    let s = id("s1");
    log.record(&s, ms(0));

    let counts = log.counts(&s, ms(BUCKET_MS));
    assert_eq!(counts[BUCKETS - 2], 1);
    assert_eq!(counts[BUCKETS - 1], 0);
}

#[test]
fn record_then_counts_after_full_window_is_all_zero_but_just_before_holds_oldest() {
    let mut log = ActivityLog::new();
    let s = id("s1");
    log.record(&s, ms(0));

    let full_window_ms = BUCKETS as i64 * BUCKET_MS;
    let all_zero = log.counts(&s, ms(full_window_ms));
    assert_eq!(all_zero, [0; BUCKETS]);

    let just_before = log.counts(&s, ms(full_window_ms - 1));
    assert_eq!(just_before[0], 1);
    assert_eq!(&just_before[1..], &[0; BUCKETS - 1]);
}

#[test]
fn unknown_id_is_all_zero_and_forget_clears_history() {
    let mut log = ActivityLog::new();
    let s = id("s1");

    assert_eq!(log.counts(&s, ms(0)), [0; BUCKETS]);

    log.record(&s, ms(0));
    assert_ne!(log.counts(&s, ms(0)), [0; BUCKETS]);

    log.forget(&s);
    assert_eq!(log.counts(&s, ms(0)), [0; BUCKETS]);
}

#[test]
fn three_hundred_records_in_one_bucket_saturate_without_panic() {
    let mut log = ActivityLog::new();
    let s = id("s1");
    for _ in 0..300 {
        log.record(&s, ms(0));
    }

    let counts = log.counts(&s, ms(0));
    assert_eq!(counts[BUCKETS - 1], u8::MAX);
}

#[test]
fn record_at_t_and_t_plus_19999ms_share_the_same_bucket() {
    let mut log = ActivityLog::new();
    let s = id("s1");
    log.record(&s, ms(1_000));
    log.record(&s, ms(1_000 + 19_999));

    let counts = log.counts(&s, ms(1_000 + 19_999));
    assert_eq!(counts[BUCKETS - 1], 2);
    assert_eq!(&counts[..BUCKETS - 1], &[0; BUCKETS - 1]);
}

#[test]
fn record_at_t_and_t_plus_20000ms_lands_in_a_new_bucket() {
    let mut log = ActivityLog::new();
    let s = id("s1");
    log.record(&s, ms(1_000));
    log.record(&s, ms(1_000 + BUCKET_MS));

    let counts = log.counts(&s, ms(1_000 + BUCKET_MS));
    assert_eq!(
        counts[BUCKETS - 1],
        1,
        "second record starts a fresh newest bucket"
    );
    assert_eq!(
        counts[BUCKETS - 2],
        1,
        "first record's bucket shifted left, untouched"
    );
    assert_eq!(&counts[..BUCKETS - 2], &[0; BUCKETS - 2]);
}
