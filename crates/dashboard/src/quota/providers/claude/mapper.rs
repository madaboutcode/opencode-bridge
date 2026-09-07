//! Claude's usage-response → `QuotaSnapshot` mapping. Ported from
//! `~/ws/OpenQuota/src-tauri/src/providers/claude/mapper.rs` (`map_usage`,
//! `append_window`, `append_percent`, `number`, `reset_date`, lines
//! 1-187) — trimmed to the four percent-based windows this port's model
//! has room for (`five_hour`, `seven_day`, `seven_day_sonnet`, the
//! Fable-named `weekly_scoped` entry). OpenQuota's `extra_usage`/
//! `value_metrics` (dollar-valued, not a `QuotaWindow`) has no home in
//! `QuotaSnapshot` — design §6's `ClaudeProvider` GUARANTEES section lists
//! only these four windows — so it's read and discarded, same as any
//! other field this port doesn't map.

use std::borrow::Cow;
use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::quota::model::{QuotaWindow, QuotaWindowStatus, WindowKey, WindowKind};
use crate::quota::provider::{ParseError, QuotaSnapshot, RawResponse};

const FIVE_HOUR_SECONDS: u64 = 5 * 60 * 60;
const SEVEN_DAY_SECONDS: u64 = 7 * 24 * 60 * 60;

/// Parses one Claude usage response into every window it reports. A
/// window that's absent or malformed is simply omitted from the result —
/// `Provider::parse`'s own contract ("never fails the whole snapshot
/// because one expected window is absent") — mirroring
/// `append_window`/`append_percent`'s own behavior in the source: both
/// already treat a missing object or a non-finite percent as "skip this
/// one," not an error. The only hard failures here are the response not
/// being valid JSON at all, or its root not being a JSON object (Claude's
/// API always returns one; this guards that assumption explicitly rather
/// than panicking on `.as_object()` deeper in).
pub(super) fn parse(response: &RawResponse) -> Result<QuotaSnapshot, ParseError> {
    let value: Value = serde_json::from_str(&response.body)?;
    let object = value
        .as_object()
        .ok_or(ParseError::UnexpectedShape("root"))?;

    let mut windows = HashMap::new();

    if let Some(window) = parse_window(object.get("five_hour"), FIVE_HOUR_SECONDS) {
        windows.insert(WindowKind::Session, window);
    }
    if let Some(window) = parse_window(object.get("seven_day"), SEVEN_DAY_SECONDS) {
        windows.insert(WindowKind::Weekly, window);
    }
    if let Some(window) = parse_window(object.get("seven_day_sonnet"), SEVEN_DAY_SECONDS) {
        windows.insert(
            WindowKind::Other(WindowKey::Named(Cow::Borrowed("sonnet"))),
            window,
        );
    }
    if let Some(window) = parse_fable_window(object.get("limits")) {
        windows.insert(
            WindowKind::Other(WindowKey::Named(Cow::Borrowed("fable"))),
            window,
        );
    }

    Ok(QuotaSnapshot { windows })
}

/// `five_hour`/`seven_day`/`seven_day_sonnet` share this shape: an object
/// with a numeric `utilization` and an optional `resets_at`. Mirrors
/// `mapper.rs`'s `append_window`.
fn parse_window(value: Option<&Value>, period_seconds: u64) -> Option<QuotaWindow> {
    let object = value?.as_object()?;
    build_window(
        object.get("utilization"),
        object.get("resets_at"),
        period_seconds,
    )
}

/// The `weekly_scoped` entry in `limits` whose `scope.model.display_name`
/// is `"Fable"` — mirrors `mapper.rs`'s fable-specific block in
/// `map_usage`. Its percent field is named `percent`, not `utilization`,
/// and it has no sibling-object wrapper, hence the separate function
/// rather than reusing `parse_window`.
fn parse_fable_window(limits: Option<&Value>) -> Option<QuotaWindow> {
    let limit = limits?.as_array()?.iter().find(|limit| {
        limit.get("kind").and_then(Value::as_str) == Some("weekly_scoped")
            && limit
                .pointer("/scope/model/display_name")
                .and_then(Value::as_str)
                == Some("Fable")
    })?;
    build_window(
        limit.get("percent"),
        limit.get("resets_at"),
        SEVEN_DAY_SECONDS,
    )
}

/// Mirrors `mapper.rs`'s `append_percent`: a non-finite or absent percent
/// means "no window," not zero.
fn build_window(
    percent: Option<&Value>,
    resets_at: Option<&Value>,
    period_seconds: u64,
) -> Option<QuotaWindow> {
    let percent = number(percent?)?;
    if !percent.is_finite() {
        return None;
    }
    Some(QuotaWindow {
        used_percent: percent as f32,
        resets_at: resets_at.and_then(reset_date),
        period_seconds,
        status: QuotaWindowStatus::Available,
    })
}

/// Mirrors `mapper.rs`'s `number`: Claude's API returns these as JSON
/// numbers, but tolerates a numeric string too.
fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

/// Mirrors `mapper.rs`'s `reset_date`: an RFC3339 string (with or without
/// an explicit offset), or — defensively, though Claude's real API
/// doesn't send this today — a numeric epoch in seconds or milliseconds.
fn reset_date(value: &Value) -> Option<DateTime<Utc>> {
    if let Some(text) = value.as_str() {
        return DateTime::parse_from_rfc3339(text.trim())
            .ok()
            .map(|date| date.to_utc())
            .or_else(|| {
                chrono::NaiveDateTime::parse_from_str(text.trim(), "%Y-%m-%dT%H:%M:%S%.f")
                    .ok()
                    .map(|date| date.and_utc())
            });
    }
    let raw = number(value)?;
    let seconds = if raw.abs() < 10_000_000_000.0 {
        raw
    } else {
        raw / 1000.0
    };
    DateTime::from_timestamp_millis((seconds * 1000.0) as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(body: &str) -> RawResponse {
        RawResponse {
            status: 200,
            body: body.to_string(),
        }
    }

    /// The full port surface in one fixture (ported from OpenQuota's own
    /// `claude/fixtures/usage.json`): all four windows present, plus the
    /// `extra_usage` block this port doesn't map at all — proving its
    /// presence doesn't break anything else.
    #[test]
    fn normal_response_maps_all_four_windows() {
        let snapshot = parse(&response(include_str!("fixtures/usage.json"))).unwrap();

        assert_eq!(snapshot.windows.len(), 4);

        let session = &snapshot.windows[&WindowKind::Session];
        assert_eq!(session.used_percent, 42.5);
        assert_eq!(session.period_seconds, FIVE_HOUR_SECONDS);
        assert_eq!(
            session.resets_at,
            Some(
                DateTime::parse_from_rfc3339("2026-07-12T10:00:00Z")
                    .unwrap()
                    .to_utc()
            )
        );

        let weekly = &snapshot.windows[&WindowKind::Weekly];
        assert_eq!(weekly.used_percent, 10.0);
        assert_eq!(weekly.period_seconds, SEVEN_DAY_SECONDS);
        assert_eq!(weekly.resets_at, None);

        let sonnet_key = WindowKind::Other(WindowKey::Named(Cow::Borrowed("sonnet")));
        assert_eq!(snapshot.windows[&sonnet_key].used_percent, 25.0);
        assert_eq!(
            snapshot.windows[&sonnet_key].period_seconds,
            SEVEN_DAY_SECONDS
        );

        let fable_key = WindowKind::Other(WindowKey::Named(Cow::Borrowed("fable")));
        assert_eq!(snapshot.windows[&fable_key].used_percent, 33.0);
        assert_eq!(
            snapshot.windows[&fable_key].period_seconds,
            SEVEN_DAY_SECONDS
        );
    }

    /// `Provider::parse`'s own contract: an absent window is dropped, never
    /// a whole-snapshot failure.
    #[test]
    fn missing_sonnet_window_drops_only_that_window() {
        let body = serde_json::json!({
            "five_hour": { "utilization": 12.0 },
            "seven_day": { "utilization": 34.0 },
        })
        .to_string();

        let snapshot = parse(&response(&body)).unwrap();

        assert_eq!(snapshot.windows.len(), 2);
        assert!(snapshot.windows.contains_key(&WindowKind::Session));
        assert!(snapshot.windows.contains_key(&WindowKind::Weekly));
        assert!(!snapshot
            .windows
            .contains_key(&WindowKind::Other(WindowKey::Named(Cow::Borrowed(
                "sonnet"
            )))));
    }

    /// Invalid JSON surfaces as `ParseError::InvalidJson`, never
    /// stringifying the underlying `serde_json::Error` (R7 — see
    /// `provider.rs`'s own `parse_error_does_not_leak_offending_value`
    /// test for the empirical proof that conversion is the safe one; this
    /// module never calls `.to_string()`/`Display` on a `serde_json::Error`
    /// itself, only `?` through `ParseError::from`).
    #[test]
    fn invalid_json_is_a_structural_parse_error() {
        let error = parse(&response("not json")).unwrap_err();
        assert!(matches!(error, ParseError::InvalidJson(_)));
    }

    /// Guards the root-is-an-object assumption explicitly.
    #[test]
    fn non_object_root_is_an_unexpected_shape_error() {
        let error = parse(&response("[]")).unwrap_err();
        assert!(matches!(error, ParseError::UnexpectedShape("root")));
    }

    /// Ported from `mapper.rs`'s own
    /// `maps_microsecond_reset_without_a_timezone_as_utc` test.
    #[test]
    fn microsecond_reset_without_a_timezone_is_read_as_utc() {
        let body = serde_json::json!({
            "five_hour": {
                "utilization": 0,
                "resets_at": "2099-06-01T12:00:00.123456"
            }
        })
        .to_string();

        let snapshot = parse(&response(&body)).unwrap();
        let session = &snapshot.windows[&WindowKind::Session];
        assert_eq!(
            session.resets_at.unwrap().to_rfc3339(),
            "2099-06-01T12:00:00.123456+00:00"
        );
    }
}
