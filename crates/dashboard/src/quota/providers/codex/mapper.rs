//! Codex's usage-response -> `QuotaSnapshot` mapping. Ported from
//! `~/ws/OpenQuota/src-tauri/src/providers/codex/mapper.rs`'s
//! `map_classified_windows`/`window_candidate`/`map_classified_window`
//! (lines 115-243), trimmed to what this port's `QuotaSnapshot` has room
//! for: the two `rate_limit.primary_window`/`secondary_window` slots only
//! — no `additional_rate_limits`/"spark" array, no `credits`/
//! `rate_limit_reset_credits` value metrics (`QuotaWindow` has no field
//! for a dollar-valued metric; that's `ValueMetric`, a type this port
//! never introduced — design §6's `CodexProvider` GUARANTEES section lists
//! only the two windows), no `plan_type` label.
//!
//! **The duration-not-slot rule, corrected from the source.** OpenQuota's
//! own `exact_kind` (`mapper.rs:201-207`) only recognizes 18000/604800 and
//! falls through to slot position for *any* other duration, including one
//! that's present but unrecognized — see that file's own
//! `unfamiliar_window_durations_keep_positional_fallbacks` test, which
//! this port deliberately does not carry over because it exercises the
//! exact behavior this task's contract corrects. Slot position is a
//! last resort for a window whose duration field is genuinely absent
//! (T04 contract; design §6's `CodexProvider` GUARANTEES section) — a
//! *present* but unrecognized duration goes to
//! `WindowKind::Other(WindowKey::Duration(seconds))` instead, never to
//! slot position, so a real (if unfamiliar) window is never shown under
//! the wrong kind's label.

use std::collections::HashMap;

use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde_json::{Map, Value};

use crate::quota::model::{QuotaWindow, QuotaWindowStatus, WindowKey, WindowKind};
use crate::quota::provider::{ParseError, QuotaSnapshot, RawResponse};

const SESSION_PERIOD_SECONDS: u64 = 5 * 60 * 60;
const WEEKLY_PERIOD_SECONDS: u64 = 7 * 24 * 60 * 60;

/// Which of the two anonymous slots a window came from — the only thing
/// that decides its `WindowKind` when the duration field is absent.
#[derive(Clone, Copy)]
enum Slot {
    Primary,
    Secondary,
}

impl Slot {
    fn fallback_kind(self) -> WindowKind {
        match self {
            Slot::Primary => WindowKind::Session,
            Slot::Secondary => WindowKind::Weekly,
        }
    }

    fn fallback_period(self) -> u64 {
        match self {
            Slot::Primary => SESSION_PERIOD_SECONDS,
            Slot::Secondary => WEEKLY_PERIOD_SECONDS,
        }
    }
}

/// Parses one Codex usage response into whichever of
/// `rate_limit.primary_window`/`secondary_window` are present.
/// `Provider::parse`'s own contract ("never fails the whole snapshot
/// because one expected window is absent"): a missing `rate_limit`, a
/// missing slot, or a slot with no readable `used_percent` simply yields
/// no entry for that slot, never an `Err`. The only hard failures are the
/// response not being valid JSON, or its root not being a JSON object.
pub(super) fn parse(
    response: &RawResponse,
    now: DateTime<Utc>,
) -> Result<QuotaSnapshot, ParseError> {
    let value: Value = serde_json::from_str(&response.body)?;
    let object = value
        .as_object()
        .ok_or(ParseError::UnexpectedShape("root"))?;

    let rate_limit = object.get("rate_limit").and_then(Value::as_object);
    let mut windows = HashMap::new();

    if let Some((kind, window)) = classify_slot(rate_limit, "primary_window", Slot::Primary, now) {
        windows.insert(kind, window);
    }
    if let Some((kind, window)) =
        classify_slot(rate_limit, "secondary_window", Slot::Secondary, now)
    {
        windows.insert(kind, window);
    }

    Ok(QuotaSnapshot { windows })
}

fn classify_slot(
    rate_limit: Option<&Map<String, Value>>,
    field: &str,
    slot: Slot,
    now: DateTime<Utc>,
) -> Option<(WindowKind, QuotaWindow)> {
    let window = rate_limit?.get(field)?.as_object()?;
    let used_percent = number(window.get("used_percent"))?;

    let (kind, period_seconds) = match duration_seconds(window) {
        Some(SESSION_PERIOD_SECONDS) => (WindowKind::Session, SESSION_PERIOD_SECONDS),
        Some(WEEKLY_PERIOD_SECONDS) => (WindowKind::Weekly, WEEKLY_PERIOD_SECONDS),
        // Present but unrecognized: never slot position (the corrected
        // rule this module's own doc comment states).
        Some(other) => (WindowKind::Other(WindowKey::Duration(other)), other),
        // Genuinely absent: slot position is the last resort.
        None => (slot.fallback_kind(), slot.fallback_period()),
    };

    let resets_at = number(window.get("reset_after_seconds"))
        .map(|seconds| now + ChronoDuration::milliseconds((seconds * 1000.0) as i64));

    Some((
        kind,
        QuotaWindow {
            used_percent: used_percent as f32,
            resets_at,
            period_seconds,
            status: QuotaWindowStatus::Available,
        },
    ))
}

/// `limit_window_seconds`, read as "genuinely absent" only when the key
/// itself is missing or explicitly `null` — matching this module's own
/// "absent means the field isn't there at all" reading of the T04
/// contract. A key that's present but holds something that isn't a
/// readable number (a malformed API response, never observed in practice)
/// is treated the same as absent rather than invented as a fabricated
/// duration — there is no seconds value to key `Other` by in that case,
/// and slot position is the only classification left that doesn't require
/// one. This one sub-case has no fixture in this module's own tests
/// (the real API always sends a number when the field is present at all).
fn duration_seconds(window: &Map<String, Value>) -> Option<u64> {
    match window.get("limit_window_seconds") {
        None | Some(Value::Null) => None,
        Some(value) => number(Some(value)).map(|seconds| seconds.max(0.0) as u64),
    }
}

/// Codex's API sends these as JSON numbers, but tolerates a numeric string
/// too (mirrors the source's own `number` helper, `mapper.rs:351-357`).
fn number(value: Option<&Value>) -> Option<f64> {
    value.and_then(|value| {
        value
            .as_f64()
            .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
            .filter(|number| number.is_finite())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn response(body: &str) -> RawResponse {
        RawResponse {
            status: 200,
            body: body.to_string(),
        }
    }

    fn now() -> DateTime<Utc> {
        Utc.timestamp_opt(1_800_000_000, 0).unwrap()
    }

    /// Required fixture #1 (T04 contract): the normal case — primary
    /// classifies as Session, secondary as Weekly, both by declared
    /// duration, not position.
    #[test]
    fn normal_response_maps_primary_session_secondary_weekly() {
        let body = serde_json::json!({
            "rate_limit": {
                "primary_window": {
                    "used_percent": 10,
                    "limit_window_seconds": SESSION_PERIOD_SECONDS,
                    "reset_after_seconds": 60
                },
                "secondary_window": {
                    "used_percent": 20,
                    "limit_window_seconds": WEEKLY_PERIOD_SECONDS,
                    "reset_after_seconds": 120
                }
            }
        })
        .to_string();

        let snapshot = parse(&response(&body), now()).unwrap();

        assert_eq!(snapshot.windows.len(), 2);
        let session = &snapshot.windows[&WindowKind::Session];
        assert_eq!(session.used_percent, 10.0);
        assert_eq!(session.period_seconds, SESSION_PERIOD_SECONDS);
        assert_eq!(session.resets_at, Some(now() + ChronoDuration::seconds(60)));

        let weekly = &snapshot.windows[&WindowKind::Weekly];
        assert_eq!(weekly.used_percent, 20.0);
        assert_eq!(weekly.period_seconds, WEEKLY_PERIOD_SECONDS);
        assert_eq!(weekly.resets_at, Some(now() + ChronoDuration::seconds(120)));
    }

    /// Required fixture #2: the duration field is genuinely absent from
    /// both slots — slot position is the last resort, so primary still
    /// reads as Session and secondary as Weekly, using each slot's
    /// default period.
    #[test]
    fn absent_duration_field_falls_back_to_slot_position() {
        let body = serde_json::json!({
            "rate_limit": {
                "primary_window": { "used_percent": 11 },
                "secondary_window": { "used_percent": 22 }
            }
        })
        .to_string();

        let snapshot = parse(&response(&body), now()).unwrap();

        assert_eq!(snapshot.windows.len(), 2);
        let session = &snapshot.windows[&WindowKind::Session];
        assert_eq!(session.used_percent, 11.0);
        assert_eq!(session.period_seconds, SESSION_PERIOD_SECONDS);
        let weekly = &snapshot.windows[&WindowKind::Weekly];
        assert_eq!(weekly.used_percent, 22.0);
        assert_eq!(weekly.period_seconds, WEEKLY_PERIOD_SECONDS);
    }

    /// Required fixture #3 (the load-bearing case, per the contract): the
    /// duration field is *present* but matches neither 18000 nor 604800 —
    /// this must NOT fall back to slot position. Proven two ways: the key
    /// isn't `WindowKind::Session`/`Weekly` at all, and the value is
    /// retained (never dropped) under `Other(Duration(seconds))`.
    #[test]
    fn present_but_unrecognized_duration_never_falls_back_to_slot_position() {
        let body = serde_json::json!({
            "rate_limit": {
                "primary_window": {
                    "used_percent": 33,
                    "limit_window_seconds": 86_400
                },
                "secondary_window": {
                    "used_percent": 44,
                    "limit_window_seconds": 2_592_000
                }
            }
        })
        .to_string();

        let snapshot = parse(&response(&body), now()).unwrap();

        assert_eq!(snapshot.windows.len(), 2);
        assert!(!snapshot.windows.contains_key(&WindowKind::Session));
        assert!(!snapshot.windows.contains_key(&WindowKind::Weekly));

        let primary_key = WindowKind::Other(WindowKey::Duration(86_400));
        let primary = &snapshot.windows[&primary_key];
        assert_eq!(primary.used_percent, 33.0);
        assert_eq!(primary.period_seconds, 86_400);

        let secondary_key = WindowKind::Other(WindowKey::Duration(2_592_000));
        let secondary = &snapshot.windows[&secondary_key];
        assert_eq!(secondary.used_percent, 44.0);
        assert_eq!(secondary.period_seconds, 2_592_000);
    }

    /// A slot that's absent entirely (never sent, e.g. a temporarily
    /// solo weekly limit as OpenQuota's own comment describes) drops only
    /// that slot, never the whole snapshot.
    #[test]
    fn a_missing_secondary_slot_drops_only_that_window() {
        let body = serde_json::json!({
            "rate_limit": {
                "primary_window": {
                    "used_percent": 5,
                    "limit_window_seconds": WEEKLY_PERIOD_SECONDS
                },
                "secondary_window": null
            }
        })
        .to_string();

        let snapshot = parse(&response(&body), now()).unwrap();

        assert_eq!(snapshot.windows.len(), 1);
        assert_eq!(snapshot.windows[&WindowKind::Weekly].used_percent, 5.0);
    }

    /// A slot present but with no `used_percent` at all has nothing
    /// meaningful to show — dropped, not a fabricated zero.
    #[test]
    fn a_slot_with_no_used_percent_is_omitted() {
        let body = serde_json::json!({
            "rate_limit": {
                "primary_window": { "limit_window_seconds": SESSION_PERIOD_SECONDS },
                "secondary_window": { "used_percent": 9, "limit_window_seconds": WEEKLY_PERIOD_SECONDS }
            }
        })
        .to_string();

        let snapshot = parse(&response(&body), now()).unwrap();

        assert_eq!(snapshot.windows.len(), 1);
        assert!(snapshot.windows.contains_key(&WindowKind::Weekly));
    }

    /// Missing `rate_limit` entirely yields an empty snapshot, not an
    /// error.
    #[test]
    fn missing_rate_limit_yields_an_empty_snapshot() {
        let snapshot = parse(&response("{}"), now()).unwrap();
        assert!(snapshot.windows.is_empty());
    }

    /// Invalid JSON surfaces as `ParseError::InvalidJson`, never
    /// stringifying the underlying `serde_json::Error` (R7 — see
    /// `provider.rs`'s own `parse_error_does_not_leak_offending_value`
    /// test).
    #[test]
    fn invalid_json_is_a_structural_parse_error() {
        let error = parse(&response("not json"), now()).unwrap_err();
        assert!(matches!(error, ParseError::InvalidJson(_)));
    }

    #[test]
    fn non_object_root_is_an_unexpected_shape_error() {
        let error = parse(&response("[]"), now()).unwrap_err();
        assert!(matches!(error, ParseError::UnexpectedShape("root")));
    }
}
