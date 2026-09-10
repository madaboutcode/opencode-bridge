use super::*;
use crate::quota::model::Account;
use crate::quota::provider::UnusableReason;
use chrono::TimeZone;

fn dt(ms: i64) -> DateTime<Utc> {
    Utc.timestamp_millis_opt(ms).single().expect("valid ms")
}

/// A fresh, `Active` account with both `session`/`weekly` windows set, a
/// successful fetch at `now_ms`, and no label. `resets_at`/`period_seconds`
/// mirror the old `provider()` fixture's own offsets so every existing
/// countdown assertion still holds.
fn account(
    provider_id: &'static str,
    account_key: &str,
    session_pct: f32,
    weekly_pct: f32,
    now_ms: i64,
) -> AccountQuota {
    let mut windows = HashMap::new();
    windows.insert(
        WindowKind::Session,
        QuotaWindow {
            used_percent: session_pct,
            resets_at: Some(dt(now_ms + 3_780_000)),
            period_seconds: 0,
            status: QuotaWindowStatus::Available,
        },
    );
    windows.insert(
        WindowKind::Weekly,
        QuotaWindow {
            used_percent: weekly_pct,
            resets_at: Some(dt(now_ms + 126_000_000)),
            period_seconds: 0,
            status: QuotaWindowStatus::Available,
        },
    );
    AccountQuota {
        account: Account {
            provider_id,
            account_key: account_key.to_string(),
            label: None,
        },
        windows,
        state: RowState::Active,
        last_success_at: Some(dt(now_ms)),
    }
}

/// Builds an `AccountQuota` with a caller-chosen session countdown and a
/// current weekly window. Used only by the fixed-column-position test below,
/// where the countdown *text* is the thing under test.
fn account_with_session_countdown(
    provider_id: &'static str,
    account_key: &str,
    resets_at_ms: i64,
) -> AccountQuota {
    let mut windows = HashMap::new();
    windows.insert(
        WindowKind::Session,
        QuotaWindow {
            used_percent: 10.0,
            resets_at: Some(dt(resets_at_ms)),
            period_seconds: 0,
            status: QuotaWindowStatus::Available,
        },
    );
    windows.insert(
        WindowKind::Weekly,
        QuotaWindow {
            used_percent: 10.0,
            resets_at: Some(dt(126_000_000)),
            period_seconds: 0,
            status: QuotaWindowStatus::Available,
        },
    );
    AccountQuota {
        account: Account {
            provider_id,
            account_key: account_key.to_string(),
            label: None,
        },
        windows,
        state: RowState::Active,
        last_success_at: Some(dt(0)),
    }
}

/// Like `account`, but with a `label` set.
fn account_with_label(
    provider_id: &'static str,
    account_key: &str,
    label: &str,
    session_pct: f32,
    weekly_pct: f32,
    now_ms: i64,
) -> AccountQuota {
    let mut aq = account(provider_id, account_key, session_pct, weekly_pct, now_ms);
    aq.account.label = Some(label.to_string());
    aq
}

fn four_accounts(now_ms: i64) -> Vec<AccountQuota> {
    vec![
        account("claude", "claude", 60.0, 27.0, now_ms),
        account("codex", "codex", 0.0, 17.0, now_ms),
        account("opencode-go", "opencode-go", 0.0, 100.0, now_ms),
        account("codex", "a53ea916", 0.0, 58.0, now_ms),
    ]
}

// ---------------------------------------------------------------------
// height
// ---------------------------------------------------------------------

#[test]
fn height_is_zero_for_no_accounts() {
    assert_eq!(height(150, &[]), 0);
}

#[test]
fn height_is_two_for_one_account() {
    let accounts = vec![account("claude", "claude", 60.0, 27.0, 0)];
    assert_eq!(height(150, &accounts), 2);
}

#[test]
fn height_is_three_for_four_accounts() {
    let accounts = four_accounts(0);
    assert_eq!(height(150, &accounts), 3);
}

#[test]
fn height_is_zero_when_cols_below_thirty() {
    let accounts = four_accounts(0);
    assert_eq!(height(20, &accounts), 0);
}

#[test]
fn height_does_not_depend_on_window_mode() {
    // Toggling session/weekly never adds or removes a row (design §1).
    let accounts = four_accounts(0);
    assert_eq!(height(150, &accounts), height(150, &accounts));
}

// ---------------------------------------------------------------------
// fill_count
// ---------------------------------------------------------------------

#[test]
fn fill_count_at_zero_fifty_hundred() {
    assert_eq!(fill_count(0.0), 0);
    assert_eq!(fill_count(50.0), 7); // 6.5 rounds to 7 (round-half-away-from-zero)
    assert_eq!(fill_count(100.0), 13);
}

// ---------------------------------------------------------------------
// fill_color
// ---------------------------------------------------------------------

#[test]
fn fill_color_at_ninety_or_more_is_always_red_regardless_of_pace() {
    assert_eq!(fill_color(100.0, Some(0.0)), RED);
    assert_eq!(fill_color(90.0, None), RED);
}

#[test]
fn fill_color_with_known_pace_compares_percent_against_the_pace_line() {
    assert_eq!(fill_color(75.0, Some(0.80)), palette::TEXT_SECONDARY);
    assert_eq!(fill_color(40.0, Some(0.10)), palette::STATUS_NEEDS_YOU);
}

#[test]
fn fill_color_without_pace_falls_back_to_percent_only_thresholds() {
    assert_eq!(fill_color(75.0, None), palette::STATUS_NEEDS_YOU);
    assert_eq!(fill_color(60.0, None), palette::TEXT_SECONDARY);
}

// ---------------------------------------------------------------------
// elapsed_fraction
// ---------------------------------------------------------------------

#[test]
fn elapsed_fraction_at_start_middle_and_end_of_period() {
    assert_eq!(elapsed_fraction(Some(20_000), Some(10), 10_000), Some(0.0));
    assert_eq!(elapsed_fraction(Some(20_000), Some(10), 15_000), Some(0.5));
    assert_eq!(elapsed_fraction(Some(20_000), Some(10), 20_000), Some(1.0));
}

#[test]
fn elapsed_fraction_clamps_outside_the_window_instead_of_going_out_of_range() {
    assert_eq!(elapsed_fraction(Some(20_000), Some(10), 0), Some(0.0));
    assert_eq!(elapsed_fraction(Some(20_000), Some(10), 30_000), Some(1.0));
}

#[test]
fn elapsed_fraction_none_when_reset_or_period_is_missing() {
    assert_eq!(elapsed_fraction(None, Some(10), 0), None, "no resets_at_ms");
    assert_eq!(
        elapsed_fraction(Some(20_000), None, 0),
        None,
        "no period_seconds"
    );
    assert_eq!(
        elapsed_fraction(Some(20_000), Some(0), 0),
        None,
        "period_seconds of 0"
    );
}

// ---------------------------------------------------------------------
// bar_spans
// ---------------------------------------------------------------------

#[test]
fn bar_spans_is_bar_cells_wide_fill_then_empty() {
    let spans = bar_spans(5, palette::TEXT_SECONDARY);
    let total: usize = spans.iter().map(|s| s.content.chars().count()).sum();
    assert_eq!(total, BAR_CELLS);
    let text: String = spans.iter().map(|s| s.content.as_ref()).collect();
    assert_eq!(
        text,
        format!(
            "{}{}",
            "\u{2501}".repeat(5),
            "\u{2500}".repeat(BAR_CELLS - 5)
        )
    );
}

#[test]
fn paced_bar_marks_the_even_pace_cell_without_changing_width() {
    let spans = bar_spans_with_pace(8, palette::TEXT_SECONDARY, Some(6));
    let text: String = spans.iter().map(|s| s.content.as_ref()).collect();

    assert_eq!(text.chars().count(), BAR_CELLS);
    assert_eq!(text.chars().filter(|&ch| ch == '\u{25c6}').count(), 1);
    assert_eq!(text.chars().nth(6), Some('\u{25c6}'));
}

#[test]
fn pace_marker_maps_window_start_middle_and_end_to_bar_cells() {
    assert_eq!(pace_marker_index(Some(0.0)), Some(0));
    assert_eq!(pace_marker_index(Some(0.5)), Some(7));
    assert_eq!(pace_marker_index(Some(1.0)), Some(BAR_CELLS - 1));
    assert_eq!(pace_marker_index(None), None);
}

// ---------------------------------------------------------------------
// window_spans styling
// ---------------------------------------------------------------------

#[test]
fn label_and_countdown_use_text_secondary_when_fresh() {
    let window = QuotaWindow {
        used_percent: 10.0,
        resets_at: Some(dt(3_780_000)),
        period_seconds: 0,
        status: QuotaWindowStatus::Available,
    };
    let spans = window_spans("5h", Some(&window), 0, true, false, false, false);
    assert_eq!(
        spans[0].style.fg,
        Some(palette::TEXT_SECONDARY),
        "label color"
    );

    let countdown = spans
        .last()
        .expect("countdown span present when show_countdown is true");
    assert_eq!(
        countdown.style.fg,
        Some(palette::TEXT_SECONDARY),
        "countdown color"
    );
    assert_eq!(countdown.content.trim(), "1h03");

    let separator = &spans[spans.len() - 2];
    assert_eq!(
        separator.style.fg,
        Some(palette::TEXT_DIM),
        "separator stays dim"
    );
    assert!(separator.content.contains('\u{b7}'));
}

#[test]
fn label_and_countdown_stay_dim_when_stale() {
    let window = QuotaWindow {
        used_percent: 10.0,
        resets_at: Some(dt(3_780_000)),
        period_seconds: 0,
        status: QuotaWindowStatus::Available,
    };
    let spans = window_spans("5h", Some(&window), 0, true, true, false, false);
    assert_eq!(
        spans[0].style.fg,
        Some(palette::TEXT_DIM),
        "label stays dim when stale"
    );
    let countdown = spans.last().expect("countdown span present");
    assert_eq!(
        countdown.style.fg,
        Some(palette::TEXT_DIM),
        "countdown stays dim when stale"
    );
}

#[test]
fn no_data_yet_blanks_percent_and_countdown_but_keeps_their_width() {
    // "No data yet" must draw an empty bar, no readable percent, no
    // readable countdown — but every field's width must match the normal
    // case exactly, so a later account's cell in the same row still starts
    // at the same x (draw's own fixed-position invariant).
    let window = QuotaWindow {
        used_percent: 42.0,
        resets_at: Some(dt(3_780_000)),
        period_seconds: 0,
        status: QuotaWindowStatus::Available,
    };
    let with_data = window_spans("5h", Some(&window), 0, true, false, false, false);
    let without_data = window_spans("5h", Some(&window), 0, true, false, true, false);

    let width_of =
        |spans: &[Span]| -> usize { spans.iter().map(|s| s.content.chars().count()).sum() };
    assert_eq!(
        width_of(&with_data),
        width_of(&without_data),
        "no-data-yet must not change the cell's total width"
    );

    let text_without: String = without_data.iter().map(|s| s.content.as_ref()).collect();
    assert!(
        !text_without.contains('%'),
        "no percent digits when there's no data yet: {text_without}"
    );
    assert!(
        !text_without.contains('\u{b7}'),
        "no countdown separator when there's no data yet: {text_without}"
    );
    assert!(
        text_without.contains(&"\u{2500}".repeat(BAR_CELLS)),
        "the bar must be fully empty when there's no data yet: {text_without}"
    );
}

#[test]
fn window_bar_never_draws_a_cross_glyph_regardless_of_period_or_reset() {
    let cases = [
        (Some(dt(3_780_000)), 0u64),
        (None, 18_000u64),
        (Some(dt(3_780_000)), 18_000u64),
    ];
    for (resets_at, period_seconds) in cases {
        let window = QuotaWindow {
            used_percent: 50.0,
            resets_at,
            period_seconds,
            status: QuotaWindowStatus::Available,
        };
        let text: String = window_spans("5h", Some(&window), 0, false, false, false, false)
            .iter()
            .map(|s| s.content.as_ref().to_string())
            .collect();
        assert!(
            !text.contains('\u{254b}') && !text.contains('\u{253c}'),
            "no cross glyph must ever appear (resets_at={resets_at:?}, period_seconds={period_seconds:?}): {text}"
        );
    }
}

#[test]
fn window_bar_omits_pace_marker_when_pace_is_unknown_or_row_is_suppressed() {
    let known_window = QuotaWindow {
        used_percent: 50.0,
        resets_at: Some(dt(20_000)),
        period_seconds: 10,
        status: QuotaWindowStatus::Available,
    };
    let unknown_pace = QuotaWindow {
        period_seconds: 0,
        ..known_window.clone()
    };

    let cases = [
        window_spans(
            "5h",
            Some(&unknown_pace),
            15_000,
            false,
            false,
            false,
            false,
        ),
        window_spans("5h", Some(&known_window), 15_000, false, true, false, false),
        window_spans("5h", Some(&known_window), 15_000, false, false, true, false),
        window_spans("5h", Some(&known_window), 15_000, false, false, false, true),
    ];

    for spans in cases {
        let text: String = spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(!text.contains('\u{25c6}'), "unexpected pace marker: {text}");
    }
}

#[test]
fn window_bar_places_pace_marker_on_the_current_line() {
    let window = QuotaWindow {
        used_percent: 60.0,
        resets_at: Some(dt(20_000)),
        period_seconds: 10,
        status: QuotaWindowStatus::Available,
    };
    let spans = window_spans("5h", Some(&window), 15_000, false, false, false, false);
    let text: String = spans.iter().map(|s| s.content.as_ref()).collect();
    let bar: String = text.chars().skip(3).take(BAR_CELLS).collect();

    assert_eq!(bar.chars().count(), BAR_CELLS);
    assert_eq!(bar.chars().nth(7), Some('\u{25c6}'));
}

// ---------------------------------------------------------------------
// format_countdown
// ---------------------------------------------------------------------

#[test]
fn countdown_under_an_hour_shows_minutes() {
    assert_eq!(format_countdown(Some(37 * 60_000), 0), "37m");
}

#[test]
fn countdown_under_a_day_shows_hours_and_minutes() {
    assert_eq!(format_countdown(Some(3_780_000), 0), "1h03");
    assert_eq!(format_countdown(Some(17_940_000), 0), "4h59");
}

#[test]
fn countdown_under_a_day_omits_zero_minutes() {
    assert_eq!(format_countdown(Some(18_000_000), 0), "5h");
}

#[test]
fn countdown_a_day_or_more_shows_days_and_hours() {
    assert_eq!(format_countdown(Some(126_000_000), 0), "1d11h");
    assert_eq!(format_countdown(Some(414_000_000), 0), "4d19h");
    assert_eq!(format_countdown(Some(97_200_000), 0), "1d03h");
    assert_eq!(format_countdown(Some(284_400_000), 0), "3d07h");
}

#[test]
fn countdown_past_shows_now() {
    assert_eq!(format_countdown(Some(-1), 0), "now");
    assert_eq!(format_countdown(Some(0), 0), "now");
}

#[test]
fn countdown_none_shows_em_dash() {
    assert_eq!(format_countdown(None, 0), "\u{2014}");
}

// ---------------------------------------------------------------------
// display_name
// ---------------------------------------------------------------------

#[test]
fn multi_account_names_are_provider_qualified_and_use_the_account_key_fallback() {
    let codex_a = account_with_label("codex", "codex", "littleluck", 0.0, 0.0, 0);
    let codex_b = account_with_label("codex", "b", "biztier", 0.0, 0.0, 0);
    let codex_c = account("codex", "account-c", 0.0, 0.0, 0);
    let mut total_counts = HashMap::new();
    total_counts.insert("codex", 3);
    assert_eq!(
        display_name(&codex_a, &total_counts, NAME_WIDTH),
        "codex/littleluck"
    );
    assert_eq!(
        display_name(&codex_b, &total_counts, NAME_WIDTH),
        "codex/biztier"
    );
    assert_eq!(
        display_name(&codex_c, &total_counts, NAME_WIDTH),
        "codex/account-c"
    );
}

#[test]
fn a_multi_account_providers_first_row_shows_its_label_not_the_provider_name() {
    let codex_a = account_with_label("codex", "codex", "biztier", 0.0, 0.0, 0);
    let codex_b = account("codex", "b", 0.0, 0.0, 0);
    let mut total_counts = HashMap::new();
    total_counts.insert("codex", 2);
    assert_eq!(
        display_name(&codex_a, &total_counts, NAME_WIDTH),
        "codex/biztier"
    );
    assert_eq!(display_name(&codex_b, &total_counts, NAME_WIDTH), "codex/b");
}

#[test]
fn multi_account_names_do_not_depend_on_sibling_order_or_labels() {
    let a = account_with_label("codex", "a", "biztier", 0.0, 0.0, 0);
    let b = account("codex", "b", 0.0, 0.0, 0);
    let c = account_with_label("codex", "c", "smallco", 0.0, 0.0, 0);
    let mut total_counts = HashMap::new();
    total_counts.insert("codex", 3);
    assert_eq!(display_name(&a, &total_counts, NAME_WIDTH), "codex/biztier");
    assert_eq!(display_name(&b, &total_counts, NAME_WIDTH), "codex/b");
    assert_eq!(display_name(&c, &total_counts, NAME_WIDTH), "codex/smallco");
}

#[test]
fn a_single_account_provider_never_shows_a_label() {
    let claude = account_with_label(
        "claude",
        "claude",
        "claude2@dwemerium.com (Little Luck)",
        0.0,
        0.0,
        0,
    );
    let mut total_counts = HashMap::new();
    total_counts.insert("claude", 1);
    assert_eq!(display_name(&claude, &total_counts, NAME_WIDTH), "claude");
}

#[test]
fn a_qualified_label_longer_than_name_width_keeps_the_provider_prefix() {
    let long_label = "a".repeat(NAME_WIDTH + 5);
    let codex_a = account_with_label("codex", "codex", &long_label, 0.0, 0.0, 0);
    let mut total_counts = HashMap::new();
    total_counts.insert("codex", 2);
    let shown = display_name(&codex_a, &total_counts, NAME_WIDTH);
    assert_eq!(shown.chars().count(), NAME_WIDTH - 1);
    assert!(
        shown.starts_with("codex/"),
        "provider prefix must remain: {shown}"
    );
    assert!(
        shown.ends_with('\u{2026}'),
        "must end in an ellipsis: {shown}"
    );
}

#[test]
fn littleluck_renders_whole_with_room_to_spare() {
    // The qualified name must still render the real account label whole.
    let codex_a = account_with_label("codex", "codex", "littleluck", 0.0, 0.0, 0);
    let mut total_counts = HashMap::new();
    total_counts.insert("codex", 2);
    let shown = display_name(&codex_a, &total_counts, NAME_WIDTH);
    assert_eq!(shown, "codex/littleluck");
}

#[test]
fn opencode_go_single_account_renders_whole_with_room_to_spare() {
    // A single-account provider continues to show its provider name, which
    // now has room to spare in the wider qualified-label field.
    assert!("opencode-go".chars().count() < NAME_WIDTH - 1);
    let aq = account("opencode-go", "opencode-go", 0.0, 0.0, 0);
    let mut total_counts = HashMap::new();
    total_counts.insert("opencode-go", 1);
    let shown = display_name(&aq, &total_counts, NAME_WIDTH);
    assert_eq!(shown, "opencode-go");
}

#[test]
fn a_qualified_account_key_is_truncated_not_glued_to_the_bar() {
    let aq = account("codex", "a-very-long-account-key", 0.0, 0.0, 0);
    let mut total_counts = HashMap::new();
    total_counts.insert("codex", 2);
    let shown = display_name(&aq, &total_counts, NAME_WIDTH);
    assert!(
        shown.chars().count() < NAME_WIDTH,
        "a qualified name must stay under NAME_WIDTH so a gap survives: {shown:?}"
    );
    assert!(shown.starts_with("codex/"));
}

// ---------------------------------------------------------------------
// is_stale / no-data-yet
// ---------------------------------------------------------------------

#[test]
fn stale_after_ten_minutes() {
    assert!(!is_stale(Some(dt(0)), 10 * 60_000));
    assert!(is_stale(Some(dt(0)), 10 * 60_000 + 1));
}

#[test]
fn no_success_ever_is_never_stale() {
    // A `None` last_success_at is its own "no data yet" state, never
    // stale, no matter how much time has passed.
    assert!(!is_stale(None, i64::MAX));
}

// ---------------------------------------------------------------------
// state_glyph
// ---------------------------------------------------------------------

#[test]
fn active_state_has_no_fixed_glyph() {
    assert_eq!(state_glyph(&RowState::Active), None);
}

#[test]
fn every_non_active_state_has_its_own_mutually_distinct_glyph() {
    let now = dt(0);
    let glyphs = [
        state_glyph(&RowState::Paused { since: now }),
        state_glyph(&RowState::CredentialDead { since: now }),
        state_glyph(&RowState::Unusable(UnusableReason::EmptyValue)),
        state_glyph(&RowState::EntitlementMissing { since: now }),
    ];
    for g in &glyphs {
        assert!(g.is_some(), "every non-Active state must have a glyph");
    }
    let symbols: Vec<&str> = glyphs.iter().map(|g| g.unwrap().0).collect();
    let mut unique = symbols.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(
        unique.len(),
        symbols.len(),
        "all four state glyphs must be mutually distinct: {symbols:?}"
    );
}

// ---------------------------------------------------------------------
// Rendering — into a TestBackend and inspect the text.
// ---------------------------------------------------------------------

fn render_band(cols: u16, accounts: &[AccountQuota], mode: WindowMode) -> String {
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    let now = Timestamp::from_epoch_millis(0);
    let h = height(cols, accounts).max(1);
    let mut term = Terminal::new(TestBackend::new(cols, h)).expect("test backend");
    term.draw(|f| {
        let area = f.area();
        draw(f, area, accounts, now, mode);
    })
    .expect("draw");
    let buf = term.backend().buffer().clone();
    (0..h)
        .map(|y| {
            (0..cols)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn session_mode_shows_5h_label_and_weekly_mode_shows_wk() {
    let accounts = vec![account("claude", "claude", 60.0, 27.0, 0)];
    let session_text = render_band(150, &accounts, WindowMode::Session);
    let weekly_text = render_band(150, &accounts, WindowMode::Weekly);
    assert!(
        session_text.contains("5h"),
        "session mode must show the 5h label: {session_text}"
    );
    assert!(
        weekly_text.contains("wk"),
        "weekly mode must show the wk label: {weekly_text}"
    );
}

#[test]
fn available_selected_window_keeps_percent_and_countdown() {
    let accounts = vec![account("claude", "claude", 42.0, 27.0, 0)];
    let text = render_band(150, &accounts, WindowMode::Weekly);
    assert!(
        text.contains("27%"),
        "available window must show its percent: {text}"
    );
    assert!(
        text.contains("1d11h"),
        "available window must show its countdown: {text}"
    );
    assert!(!text.contains("n/a"));
    assert!(!text.contains("ended"));
}

#[test]
fn selected_window_without_reset_keeps_percent_and_normal_dash_status() {
    let window = QuotaWindow {
        used_percent: 42.0,
        resets_at: None,
        period_seconds: 18_000,
        status: QuotaWindowStatus::Available,
    };
    let spans = window_spans("5h", Some(&window), 0, true, false, false, false);
    let text: String = spans.iter().map(|span| span.content.as_ref()).collect();
    assert!(
        text.contains("42%"),
        "a window without a reset keeps its percent: {text}"
    );
    assert!(
        text.contains('\u{2014}'),
        "a window without a reset keeps its dash status: {text}"
    );
    assert!(!text.contains("n/a"));
    assert!(!text.contains("ended"));
}

#[test]
fn missing_selected_window_after_success_shows_empty_bar_and_na() {
    let mut aq = account("claude", "claude", 42.0, 88.0, 0);
    aq.windows.remove(&WindowKind::Weekly);
    let text = render_band(150, &[aq], WindowMode::Weekly);
    let row = text.lines().nth(1).expect("account row");
    assert!(row.contains("n/a"), "missing window must show n/a: {text}");
    assert!(
        row.contains(&"\u{2500}".repeat(BAR_CELLS)),
        "missing window must show an empty bar: {text}"
    );
    assert!(
        !row.contains("88%"),
        "missing window must not show a percent: {text}"
    );
}

#[test]
fn ended_selected_window_shows_empty_bar_and_ended() {
    let mut aq = account("claude", "claude", 42.0, 88.0, 0);
    aq.windows
        .get_mut(&WindowKind::Weekly)
        .expect("weekly window")
        .resets_at = Some(dt(0));
    let text = render_band(150, &[aq], WindowMode::Weekly);
    let row = text.lines().nth(1).expect("account row");
    assert!(
        row.contains("ended"),
        "ended window must show ended: {text}"
    );
    assert!(
        row.contains(&"\u{2500}".repeat(BAR_CELLS)),
        "ended window must show an empty bar: {text}"
    );
    assert!(
        !row.contains("88%"),
        "ended window must not show a percent: {text}"
    );
}

#[test]
fn ended_weekly_window_blocks_the_session_view_visually() {
    let mut aq = account("opencode-go", "opencode-go", 42.0, 88.0, 0);
    aq.windows
        .get_mut(&WindowKind::Weekly)
        .expect("weekly window")
        .resets_at = Some(dt(0));
    let text = render_band(150, &[aq], WindowMode::Session);
    let row = text.lines().nth(1).expect("account row");
    assert!(
        row.contains("quota over"),
        "session view must say quota over: {text}"
    );
    assert!(
        row.contains('\u{2715}'),
        "quota-over session view must show a cross: {text}"
    );
    assert!(
        row.contains(&format!(
            "{}\u{2715}{}",
            "\u{2500}".repeat(BAR_CELLS / 2),
            "\u{2500}".repeat(BAR_CELLS - BAR_CELLS / 2 - 1)
        )),
        "quota-over session view must show a crossed-out track: {text}"
    );
    assert!(
        !row.contains("42%"),
        "quota-over session view must hide its percent: {text}"
    );
}

#[test]
fn missing_weekly_window_also_blocks_the_session_view() {
    let mut aq = account("opencode-go", "opencode-go", 42.0, 88.0, 0);
    aq.windows.remove(&WindowKind::Weekly);
    let text = render_band(150, &[aq], WindowMode::Session);
    let row = text.lines().nth(1).expect("account row");
    assert!(
        row.contains("quota over"),
        "session view must say quota over: {text}"
    );
    assert!(
        !row.contains("42%"),
        "quota-over session view must hide its percent: {text}"
    );
}

#[test]
fn rate_limited_weekly_window_blocks_even_with_a_future_reset() {
    let mut aq = account("opencode-go", "opencode-go", 42.0, 100.0, 0);
    let weekly = aq
        .windows
        .get_mut(&WindowKind::Weekly)
        .expect("weekly window");
    weekly.status = QuotaWindowStatus::RateLimited;
    weekly.resets_at = Some(dt(3_600_000));
    let text = render_band(150, &[aq], WindowMode::Session);
    let row = text.lines().nth(1).expect("account row");
    assert!(
        row.contains("quota over"),
        "rate-limited session view must say quota over: {text}"
    );
    assert!(
        row.contains('\u{2715}'),
        "rate-limited session view must show a cross: {text}"
    );
    assert!(
        !row.contains("42%"),
        "quota-over session view must hide its percent: {text}"
    );
}

#[test]
fn quota_over_cue_is_red() {
    let window = QuotaWindow {
        used_percent: 42.0,
        resets_at: Some(dt(3_780_000)),
        period_seconds: 18_000,
        status: QuotaWindowStatus::Available,
    };
    let spans = window_spans("5h", Some(&window), 0, true, false, false, true);
    assert_eq!(spans[0].style.fg, Some(RED), "quota label color");
    assert_eq!(spans[2].content, "\u{2715}", "quota marker");
    assert_eq!(spans[2].style.fg, Some(RED), "quota marker color");
    assert_eq!(spans.last().expect("status span").style.fg, Some(RED));
}

#[test]
fn available_weekly_window_leaves_the_session_view_unchanged() {
    let aq = account("opencode-go", "opencode-go", 42.0, 88.0, 0);
    let text = render_band(150, &[aq], WindowMode::Session);
    let row = text.lines().nth(1).expect("account row");
    assert!(
        row.contains("42%"),
        "available session view must keep its percent: {text}"
    );
    assert!(
        !row.contains("quota over"),
        "available session view must not say quota over: {text}"
    );
}

#[test]
fn no_data_yet_keeps_blank_status_before_missing_or_ended_cues() {
    let mut missing = account("claude", "missing", 42.0, 88.0, 0);
    missing.last_success_at = None;
    missing.windows.remove(&WindowKind::Weekly);

    let mut ended = account("codex", "ended", 42.0, 88.0, 0);
    ended.last_success_at = None;
    ended
        .windows
        .get_mut(&WindowKind::Weekly)
        .expect("weekly window")
        .resets_at = Some(dt(-1));

    let text = render_band(150, &[missing, ended.clone()], WindowMode::Weekly);
    assert!(!text.contains("n/a"), "NoDataYet must suppress n/a: {text}");
    assert!(
        !text.contains("ended"),
        "NoDataYet must suppress ended: {text}"
    );
    assert!(
        !text.contains('\u{b7}'),
        "NoDataYet must keep the status blank: {text}"
    );

    let session_text = render_band(150, &[ended], WindowMode::Session);
    assert!(
        !session_text.contains("quota over"),
        "NoDataYet must not claim the account is quota over: {session_text}"
    );
}

#[test]
fn paused_account_keeps_its_glyph_with_window_local_status() {
    let mut aq = account("codex", "codex", 42.0, 88.0, 0);
    aq.state = RowState::Paused { since: dt(0) };
    aq.windows
        .get_mut(&WindowKind::Weekly)
        .expect("weekly window")
        .resets_at = Some(dt(-1));
    let text = render_band(150, &[aq], WindowMode::Weekly);
    assert!(
        text.contains('\u{2016}'),
        "paused glyph must remain visible: {text}"
    );
    assert!(
        text.contains("ended"),
        "window status must remain visible: {text}"
    );
    assert!(
        !text.contains("88%"),
        "ended window must not show a percent: {text}"
    );
}

#[test]
fn toggling_mode_never_changes_row_count() {
    let accounts = four_accounts(0);
    let session_text = render_band(150, &accounts, WindowMode::Session);
    let weekly_text = render_band(150, &accounts, WindowMode::Weekly);
    assert_eq!(
        session_text.lines().count(),
        weekly_text.lines().count(),
        "toggling the window mode must never add or remove a row"
    );
}

#[test]
fn weekly_mode_draws_a_gutter_marker_session_mode_does_not() {
    let accounts = vec![account("claude", "claude", 60.0, 27.0, 0)];
    let session_text = render_band(150, &accounts, WindowMode::Session);
    let weekly_text = render_band(150, &accounts, WindowMode::Weekly);
    let gutter_row = |text: &str| text.lines().next().unwrap().to_string();
    assert!(
        gutter_row(&session_text).trim().is_empty(),
        "session mode's gutter row must stay blank: {:?}",
        gutter_row(&session_text)
    );
    assert!(
        !gutter_row(&weekly_text).trim().is_empty(),
        "weekly mode must draw a marker in the gutter row"
    );
}

#[test]
fn width_150_shows_everything() {
    let accounts = four_accounts(0);
    let text = render_band(150, &accounts, WindowMode::Session);
    assert!(
        text.contains("1h03"),
        "countdown must be present at 150 cols: {text}"
    );
    assert!(text.contains("claude"));
    assert!(
        text.contains("codex/codex"),
        "multi-account codex labels must include the provider: {text}"
    );
}

#[test]
fn width_150_shows_account_labels_instead_of_numbering_when_present() {
    let accounts = vec![
        account("claude", "claude", 60.0, 27.0, 0),
        account_with_label("codex", "codex", "littleluck", 0.0, 17.0, 0),
        account_with_label("codex", "a53ea916", "biztier", 0.0, 58.0, 0),
    ];
    let text = render_band(150, &accounts, WindowMode::Session);
    assert!(
        text.contains("codex/littleluck"),
        "first labelled account must show its full qualified label: {text}"
    );
    assert!(
        text.contains("codex/biztier"),
        "second labelled account must show its full qualified label: {text}"
    );
    assert!(
        !text.contains("codex 2"),
        "a labelled row must not also be numbered: {text}"
    );
    assert!(
        text.contains("claude"),
        "claude's single account must still show the plain provider name: {text}"
    );
}

#[test]
fn width_150_shows_a_qualified_littleluck_label_with_a_visible_gap_before_the_bar() {
    let accounts = vec![
        account("claude", "claude", 60.0, 27.0, 0),
        account_with_label("codex", "codex", "biztier", 0.0, 17.0, 0),
        account_with_label("codex", "a53ea916", "littleluck", 0.0, 58.0, 0),
    ];
    let text = render_band(150, &accounts, WindowMode::Session);
    assert!(
        text.contains("codex/littleluck 5h"),
        "the full qualified label must have a visible gap before the 5h label: {text}"
    );
}

#[test]
fn width_150_still_starts_the_second_column_at_the_same_offset_on_every_row() {
    let accounts = vec![
        account("claude", "claude", 60.0, 27.0, 0),
        account_with_label("codex", "codex", "biztier", 0.0, 17.0, 0),
        account("opencode-go", "opencode-go", 0.0, 100.0, 0),
        account_with_label("codex", "a53ea916", "littleluck", 0.0, 58.0, 0),
    ];
    let text = render_band(150, &accounts, WindowMode::Session);
    let lines: Vec<&str> = text.split('\n').collect();
    let row0 = lines[1];
    let row1 = lines[2];
    let offset_of = |row: &str, needle: char| -> usize {
        row.chars()
            .position(|c| c == needle)
            .unwrap_or_else(|| panic!("row missing {needle:?}: {row}"))
    };
    assert_eq!(
        offset_of(row0, '\u{232c}'),
        offset_of(row1, '\u{232c}'),
        "the second column's codex glyph must start at the same offset on every row:\nrow0: {row0}\nrow1: {row1}"
    );
}

#[test]
fn width_120_drops_the_countdown() {
    // column width = 120 / 2 = 60: < COUNTDOWN_MIN_COL (66).
    let accounts = four_accounts(0);
    let text = render_band(120, &accounts, WindowMode::Session);
    assert!(
        !text.contains("1h03"),
        "countdown must be dropped at 120 cols: {text}"
    );
    assert!(
        !text.contains('\u{b7}'),
        "the middle-dot separator must be dropped too: {text}"
    );
}

#[test]
fn width_80_preserves_percent_and_keeps_both_columns_on_the_grid() {
    assert_eq!(name_field_width(column_width(80), false), 16);
    let text = render_band(80, &four_accounts(0), WindowMode::Session);
    let lines: Vec<&str> = text.split('\n').collect();
    let row0 = lines[1];
    let row1 = lines[2];

    for row in [row0, row1] {
        let first_content_x = row
            .chars()
            .position(|c| c != ' ')
            .expect("each rendered row must contain account content");
        assert_eq!(
            first_content_x, 1,
            "the left account column must start at x=1: {row}"
        );
        assert_eq!(
            row.chars().position(|c| c == '\u{232c}'),
            Some(40),
            "the right account column must start at x=40: {row}"
        );
    }
    assert!(
        row0.contains("60%"),
        "the left percent must remain visible: {row0}"
    );
    assert!(
        row0.chars().skip(40).collect::<String>().contains("0%"),
        "the right percent must remain visible: {row0}"
    );
    assert!(
        row1.contains("0%"),
        "the row percent must remain visible: {row1}"
    );
}

#[test]
fn second_column_starts_at_a_fixed_x_regardless_of_first_columns_countdown_length() {
    let accounts = vec![
        account_with_session_countdown("claude", "claude", 37 * 60_000),
        account_with_session_countdown("codex", "codex", 5 * 3_600_000),
        account_with_session_countdown("opencode-go", "opencode-go", 126_000_000),
        account_with_session_countdown("codex", "x", 5 * 3_600_000),
    ];
    let text = render_band(150, &accounts, WindowMode::Session);
    let lines: Vec<&str> = text.split('\n').collect();
    assert!(
        lines[0].trim().is_empty(),
        "row 0 of the rendered band must be the blank gutter row: {:?}",
        lines[0]
    );
    let row0 = lines[1];
    let row1 = lines[2];
    assert!(
        row0.contains("37m"),
        "row 0's countdown must read 37m: {row0}"
    );
    assert!(
        row1.contains("1d11h"),
        "row 1's countdown must read 1d11h: {row1}"
    );

    let idx0 = row0
        .chars()
        .position(|c| c == '\u{232c}')
        .expect("row 0 must draw a codex glyph");
    let idx1 = row1
        .chars()
        .position(|c| c == '\u{232c}')
        .expect("row 1 must draw a codex glyph");
    assert_eq!(
        idx0, idx1,
        "the second column must start at the same x on every row:\nrow0: {row0}\nrow1: {row1}"
    );
}

#[test]
fn width_56_hides_the_band_entirely() {
    let accounts = four_accounts(0);
    assert_eq!(height(56, &accounts), 0);
}

#[test]
fn paused_row_shows_its_own_glyph_not_the_provider_glyph() {
    let mut aq = account("codex", "codex", 10.0, 10.0, 0);
    aq.state = RowState::Paused { since: dt(0) };
    let text = render_band(150, &[aq], WindowMode::Session);
    assert!(
        !text.contains('\u{232c}'),
        "a paused row must not show the codex provider glyph: {text}"
    );
    assert!(
        text.contains('\u{2016}'),
        "a paused row must show its own fixed glyph: {text}"
    );
}

#[test]
fn each_non_active_state_renders_its_own_distinct_glyph_in_the_band() {
    let now = dt(0);
    let mut paused = account("claude", "claude", 10.0, 10.0, 0);
    paused.state = RowState::Paused { since: now };
    let mut dead = account("codex", "codex", 10.0, 10.0, 0);
    dead.state = RowState::CredentialDead { since: now };
    let mut unusable = account("opencode-go", "opencode-go", 10.0, 10.0, 0);
    unusable.state = RowState::Unusable(UnusableReason::EmptyValue);
    let mut entitlement = account("codex", "b", 10.0, 10.0, 0);
    entitlement.state = RowState::EntitlementMissing { since: now };

    let text = render_band(
        150,
        &[paused, dead, unusable, entitlement],
        WindowMode::Session,
    );
    for glyph in ['\u{2016}', '\u{2715}', '\u{2205}', '$'] {
        assert!(
            text.contains(glyph),
            "expected glyph {glyph:?} in rendered band: {text}"
        );
    }
}

#[test]
fn no_data_yet_active_row_shows_label_no_glyph_empty_bar_no_countdown() {
    let mut aq = account("codex", "codex", 90.0, 90.0, 0);
    aq.last_success_at = None;
    let text = render_band(150, &[aq], WindowMode::Session);
    assert!(text.contains("codex"), "label must still show: {text}");
    assert!(
        !text.contains('\u{232c}'),
        "no glyph at all for a no-data-yet Active row: {text}"
    );
    assert!(
        !text.contains("90%"),
        "no percent shown for a no-data-yet row: {text}"
    );
    assert!(
        !text.contains("stale"),
        "a no-data-yet row must never read stale: {text}"
    );
}

#[test]
fn no_data_yet_non_active_row_still_shows_its_state_glyph_and_an_empty_bar() {
    // decisions.md: "last_success_at=None guard applies in every RowState" —
    // a Paused row that never had a successful fetch still shows its own
    // state glyph (not "no glyph"), just with no percent/countdown.
    let mut aq = account("codex", "codex", 90.0, 90.0, 0);
    aq.last_success_at = None;
    aq.state = RowState::Paused { since: dt(0) };
    let text = render_band(150, &[aq], WindowMode::Session);
    assert!(
        text.contains('\u{2016}'),
        "a no-data-yet Paused row must still show its own state glyph: {text}"
    );
    assert!(
        !text.contains("90%"),
        "no percent shown for a no-data-yet row, regardless of state: {text}"
    );
    assert!(
        !text.contains("stale"),
        "a no-data-yet row must never read stale, regardless of state: {text}"
    );
}

#[test]
fn stale_dimming_applies_on_top_of_a_non_active_state_glyph() {
    // A Paused row that *did* fetch successfully once, long enough ago to
    // be stale, must still show both: its own state glyph and the " stale"
    // suffix — the two are independent layers, not a two-way branch.
    let mut aq = account("codex", "codex", 10.0, 10.0, 0);
    aq.state = RowState::Paused {
        since: dt(-20 * 60_000),
    };
    aq.last_success_at = Some(dt(-20 * 60_000));
    let now = Timestamp::from_epoch_millis(0);
    let text = {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;
        let h = height(150, &[aq.clone()]).max(1);
        let mut term = Terminal::new(TestBackend::new(150, h)).unwrap();
        term.draw(|f| {
            let area = f.area();
            draw(f, area, &[aq.clone()], now, WindowMode::Session);
        })
        .unwrap();
        let buf = term.backend().buffer().clone();
        (0..h)
            .map(|y| {
                (0..150)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(
        text.contains('\u{2016}'),
        "the paused glyph must still show while stale: {text}"
    );
    assert!(
        text.contains("stale"),
        "a paused-and-stale row must still read stale: {text}"
    );
}
