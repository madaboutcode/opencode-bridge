//! OpenCode Go's usage-response → `QuotaSnapshot` mapping. Ported from
//! `~/ws/OpenQuota/src-tauri/src/providers/opencode/mapper.rs`
//! (`map_go_usage`/`quota`), with one deliberate divergence from the
//! source: OpenQuota's own `.collect::<Result<Vec<_>, _>>()` fails the
//! *entire* response if even `monthly` (a window this feature doesn't
//! render) is missing. This port treats `rolling`/`weekly`/`monthly` as
//! three independently optional windows instead (T03 contract), matching
//! `Provider::parse`'s own contract: "never fails the whole snapshot
//! because one expected window is absent."

use std::borrow::Cow;
use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::quota::model::{QuotaWindow, QuotaWindowStatus, WindowKey, WindowKind};
use crate::quota::provider::{ParseError, QuotaSnapshot, RawResponse};

const ROLLING_PERIOD_SECONDS: u64 = 5 * 60 * 60;
const WEEKLY_PERIOD_SECONDS: u64 = 7 * 24 * 60 * 60;

/// Parses a successful (2xx) OpenCode Go usage response. Status-code
/// classification (401/403/429) happens in `fetch()`, not here — by the
/// time a `RawResponse` reaches this function, `fetch()` has already
/// treated it as a normal, parseable body (design §6's split: only
/// `fetch()` sees HTTP semantics; `parse()` is a pure function of
/// already-successful bytes).
pub(super) fn parse(response: &RawResponse) -> Result<QuotaSnapshot, ParseError> {
    let value: Value = serde_json::from_str(&response.body)?;
    let usage = value
        .get("usage")
        .and_then(Value::as_object)
        .ok_or(ParseError::MissingField("usage"))?;

    let mut windows = HashMap::new();
    if let Some(window) = extract_window(usage.get("rolling"), ROLLING_PERIOD_SECONDS) {
        windows.insert(WindowKind::Session, window);
    }
    if let Some(window) = extract_window(usage.get("weekly"), WEEKLY_PERIOD_SECONDS) {
        windows.insert(WindowKind::Weekly, window);
    }
    if let Some(window) = extract_window(usage.get("monthly"), 0) {
        windows.insert(
            WindowKind::Other(WindowKey::Named(Cow::Borrowed("monthly"))),
            window,
        );
    }

    Ok(QuotaSnapshot { windows })
}

/// A window key that's absent, not an object, or whose `percent` is
/// missing/non-finite is treated as "this window wasn't reported" — the
/// independently-optional behavior the T03 contract requires — never a
/// hard `Err` for one window's sake.
fn extract_window(value: Option<&Value>, period_seconds: u64) -> Option<QuotaWindow> {
    let object = value?.as_object()?;
    let used_percent = object
        .get("percent")
        .and_then(Value::as_f64)
        .filter(|percent| percent.is_finite())?
        .clamp(0.0, 100.0) as f32;
    let resets_at = object
        .get("resetsAt")
        .and_then(Value::as_str)
        .and_then(|text| DateTime::parse_from_rfc3339(text).ok())
        .map(|dt| dt.with_timezone(&Utc));
    let status = match object.get("status").and_then(Value::as_str) {
        Some("rate-limited") => QuotaWindowStatus::RateLimited,
        _ => QuotaWindowStatus::Available,
    };
    Some(QuotaWindow {
        used_percent,
        resets_at,
        period_seconds,
        status,
    })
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

    #[test]
    fn a_normal_response_yields_all_three_windows() {
        let snapshot = parse(&response(
            r#"{"usage":{
                "rolling":{"percent":42.5,"resetsAt":"2026-09-10T00:00:00Z"},
                "weekly":{"percent":10.0,"resetsAt":"2026-09-13T00:00:00Z"},
                "monthly":{"percent":5.0,"resetsAt":"2026-10-01T00:00:00Z"}
            }}"#,
        ))
        .unwrap();

        assert_eq!(snapshot.windows.len(), 3);
        let session = &snapshot.windows[&WindowKind::Session];
        assert_eq!(session.used_percent, 42.5);
        assert_eq!(session.period_seconds, ROLLING_PERIOD_SECONDS);
        assert!(session.resets_at.is_some());

        let weekly = &snapshot.windows[&WindowKind::Weekly];
        assert_eq!(weekly.used_percent, 10.0);
        assert_eq!(weekly.period_seconds, WEEKLY_PERIOD_SECONDS);

        let monthly_key = WindowKind::Other(WindowKey::Named(Cow::Borrowed("monthly")));
        let monthly = &snapshot.windows[&monthly_key];
        assert_eq!(monthly.used_percent, 5.0);
        assert_eq!(monthly.period_seconds, 0);
    }

    #[test]
    fn a_rate_limited_window_preserves_provider_status() {
        let snapshot = parse(&response(
            r#"{"usage":{"rolling":{"percent":0.0},"weekly":{"status":"rate-limited","percent":100.0,"resetsAt":"2026-09-07T00:00:00Z"}}}"#,
        ))
        .unwrap();

        assert_eq!(
            snapshot.windows[&WindowKind::Weekly].status,
            QuotaWindowStatus::RateLimited
        );
    }

    /// The T03 contract's explicit divergence from OpenQuota's own
    /// all-or-nothing `.collect::<Result<...>>()`: a response missing
    /// `monthly` must still yield `rolling`/`weekly`.
    #[test]
    fn a_response_missing_monthly_still_yields_session_and_weekly() {
        let snapshot = parse(&response(
            r#"{"usage":{
                "rolling":{"percent":1.0},
                "weekly":{"percent":2.0}
            }}"#,
        ))
        .unwrap();

        assert_eq!(snapshot.windows.len(), 2);
        assert!(snapshot.windows.contains_key(&WindowKind::Session));
        assert!(snapshot.windows.contains_key(&WindowKind::Weekly));
    }

    #[test]
    fn a_response_missing_every_window_yields_an_empty_snapshot_not_an_error() {
        let snapshot = parse(&response(r#"{"usage":{}}"#)).unwrap();
        assert!(snapshot.windows.is_empty());
    }

    #[test]
    fn a_window_with_a_non_finite_percent_is_skipped_not_a_hard_error() {
        let snapshot = parse(&response(
            r#"{"usage":{"rolling":{"percent":"not-a-number"},"weekly":{"percent":7.0}}}"#,
        ))
        .unwrap();
        assert!(!snapshot.windows.contains_key(&WindowKind::Session));
        assert!(snapshot.windows.contains_key(&WindowKind::Weekly));
    }

    #[test]
    fn a_missing_usage_object_is_a_hard_parse_error() {
        let error = parse(&response(r#"{"other":true}"#)).unwrap_err();
        assert!(matches!(error, ParseError::MissingField("usage")));
    }

    #[test]
    fn invalid_json_is_a_structural_parse_error() {
        let error = parse(&response("not json")).unwrap_err();
        assert!(matches!(error, ParseError::InvalidJson(_)));
    }

    #[test]
    fn an_unresolvable_resets_at_leaves_the_window_but_drops_the_countdown() {
        let snapshot = parse(&response(
            r#"{"usage":{"rolling":{"percent":1.0,"resetsAt":"not-a-date"}}}"#,
        ))
        .unwrap();
        let session = &snapshot.windows[&WindowKind::Session];
        assert_eq!(session.used_percent, 1.0);
        assert_eq!(session.resets_at, None);
    }
}
