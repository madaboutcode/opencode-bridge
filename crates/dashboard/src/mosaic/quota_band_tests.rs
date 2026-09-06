use super::*;

fn provider(
    provider_id: &str,
    provider: &str,
    session_pct: f32,
    weekly_pct: f32,
    refreshed_at_ms: i64,
) -> ProviderQuota {
    ProviderQuota {
        provider_id: provider_id.to_string(),
        provider: provider.to_string(),
        plan: None,
        session: Some(QuotaWindow {
            used_percent: session_pct,
            resets_at_ms: Some(refreshed_at_ms + 3_780_000),
            // No period on this generic fixture helper — none of its
            // callers are testing pace-based color, and a known
            // `elapsed_fraction` would change `fill_color`'s thresholds,
            // which an unrelated assertion here isn't expecting.
            period_seconds: None,
        }),
        weekly: Some(QuotaWindow {
            used_percent: weekly_pct,
            resets_at_ms: Some(refreshed_at_ms + 126_000_000),
            period_seconds: None,
        }),
        refreshed_at_ms,
        label: None,
    }
}

/// Builds a minimal `ProviderQuota` with only its session window set, to a
/// caller-chosen `resets_at_ms` (an absolute timestamp, not an offset —
/// callers pair this with `render_band`'s fixed `now = 0`, so passing the
/// desired diff directly as `resets_at_ms` is equivalent and reads
/// simpler at call sites). Used only by the fixed-column-position test
/// below, where the countdown *text* is the thing under test, not the
/// percentage or the weekly window.
fn provider_with_session_countdown(
    provider_id: &str,
    provider: &str,
    resets_at_ms: i64,
) -> ProviderQuota {
    ProviderQuota {
        provider_id: provider_id.to_string(),
        provider: provider.to_string(),
        plan: None,
        session: Some(QuotaWindow {
            used_percent: 10.0,
            resets_at_ms: Some(resets_at_ms),
            period_seconds: None,
        }),
        weekly: None,
        refreshed_at_ms: 0,
        label: None,
    }
}

/// Like `provider`, but with a `label` set — used by the label-display
/// tests below, which need to distinguish "no label" from "has a label"
/// without dragging every other test's fixtures into the label story.
fn provider_with_label(
    provider_id: &str,
    provider: &str,
    label: &str,
    session_pct: f32,
    weekly_pct: f32,
    refreshed_at_ms: i64,
) -> ProviderQuota {
    ProviderQuota {
        label: Some(label.to_string()),
        ..self::provider(
            provider_id,
            provider,
            session_pct,
            weekly_pct,
            refreshed_at_ms,
        )
    }
}

fn four_providers(now_ms: i64) -> Vec<ProviderQuota> {
    vec![
        provider("claude", "claude", 60.0, 27.0, now_ms),
        provider("codex", "codex", 0.0, 17.0, now_ms),
        provider("opencode", "opencode", 0.0, 100.0, now_ms),
        provider("codex@a53ea916", "codex", 0.0, 58.0, now_ms),
    ]
}

// ---------------------------------------------------------------------
// height
// ---------------------------------------------------------------------

#[test]
fn height_is_zero_for_no_providers() {
    assert_eq!(height(150, &[]), 0);
}

#[test]
fn height_is_two_for_one_provider() {
    let providers = vec![provider("claude", "claude", 60.0, 27.0, 0)];
    assert_eq!(height(150, &providers), 2);
}

#[test]
fn height_is_three_for_four_providers() {
    let providers = four_providers(0);
    assert_eq!(height(150, &providers), 3);
}

#[test]
fn height_is_zero_when_cols_below_thirty() {
    let providers = four_providers(0);
    assert_eq!(height(20, &providers), 0);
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
    // 75% at 80% elapsed: behind the pace line (80 + 15 = 95) — not a
    // problem, still secondary.
    assert_eq!(fill_color(75.0, Some(0.80)), palette::TEXT_SECONDARY);
    // 40% at only 10% elapsed: pace line is 10 + 15 = 25, and 40 clears
    // it — burning noticeably faster than the clock, amber.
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
    // A 10s (10_000ms) period ending at 20_000 — the window runs
    // [10_000, 20_000).
    assert_eq!(elapsed_fraction(Some(20_000), Some(10), 10_000), Some(0.0));
    assert_eq!(elapsed_fraction(Some(20_000), Some(10), 15_000), Some(0.5));
    assert_eq!(elapsed_fraction(Some(20_000), Some(10), 20_000), Some(1.0));
}

#[test]
fn elapsed_fraction_clamps_outside_the_window_instead_of_going_out_of_range() {
    // now before the window started, and after it ended.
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

// ---------------------------------------------------------------------
// window_spans styling
// ---------------------------------------------------------------------

#[test]
fn label_and_countdown_use_text_secondary_when_fresh() {
    let window = QuotaWindow {
        used_percent: 10.0,
        resets_at_ms: Some(3_780_000),
        period_seconds: None,
    };
    let spans = window_spans("5h", Some(&window), 0, true, false);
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
        resets_at_ms: Some(3_780_000),
        period_seconds: None,
    };
    let spans = window_spans("5h", Some(&window), 0, true, true);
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
fn window_bar_never_draws_a_cross_glyph_regardless_of_period_or_reset() {
    // The bar went back to plain ━/─ only — no ╋/┼ pace marker, in any
    // combination of period/reset presence, including the case
    // (`period_seconds` and `resets_at_ms` both set) that used to place
    // one.
    let cases = [
        (Some(3_780_000), None),         // no period_seconds
        (None, Some(18_000)),            // no resets_at_ms
        (Some(3_780_000), Some(18_000)), // both present — used to tick
    ];
    for (resets_at_ms, period_seconds) in cases {
        let window = QuotaWindow {
            used_percent: 50.0,
            resets_at_ms,
            period_seconds,
        };
        let text: String = window_spans("5h", Some(&window), 0, false, false)
            .iter()
            .map(|s| s.content.as_ref().to_string())
            .collect();
        assert!(
            !text.contains('\u{254b}') && !text.contains('\u{253c}'),
            "no cross glyph must ever appear (resets_at_ms={resets_at_ms:?}, period_seconds={period_seconds:?}): {text}"
        );
    }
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
// display_name (first-seen account numbering)
// ---------------------------------------------------------------------

#[test]
fn display_name_numbers_second_account_in_first_seen_order() {
    // No labels on any of these — the pre-existing numbering-only
    // behavior must still hold when a multi-account provider's rows
    // don't carry one.
    let codex_a = provider("codex", "codex", 0.0, 0.0, 0);
    let claude_p = provider("claude", "claude", 0.0, 0.0, 0);
    let codex_b = provider("codex@b", "codex", 0.0, 0.0, 0);
    let codex_c = provider("codex@c", "codex", 0.0, 0.0, 0);
    let mut total_counts = HashMap::new();
    total_counts.insert("codex", 3);
    total_counts.insert("claude", 1);
    let mut seen = HashMap::new();
    assert_eq!(display_name(&codex_a, &total_counts, &mut seen), "codex");
    assert_eq!(display_name(&claude_p, &total_counts, &mut seen), "claude");
    assert_eq!(display_name(&codex_b, &total_counts, &mut seen), "codex 2");
    assert_eq!(display_name(&codex_c, &total_counts, &mut seen), "codex 3");
}

#[test]
fn a_multi_account_providers_first_row_shows_its_label_not_the_provider_name() {
    let codex_a = provider_with_label("codex", "codex", "biztier", 0.0, 0.0, 0);
    let codex_b = provider("codex@b", "codex", 0.0, 0.0, 0);
    let mut total_counts = HashMap::new();
    total_counts.insert("codex", 2);
    let mut seen = HashMap::new();
    // The label replaces "codex" outright — not "codex" with a label
    // appended, and not deferred to the second row the way numbering
    // would defer " 2".
    assert_eq!(display_name(&codex_a, &total_counts, &mut seen), "biztier");
    assert_eq!(display_name(&codex_b, &total_counts, &mut seen), "codex 2");
}

#[test]
fn numbering_stays_stable_regardless_of_which_siblings_have_labels() {
    // Three codex accounts: first and third have labels, the middle one
    // doesn't. The middle one must still read "codex 2" — its own
    // first-seen position — not "codex 1", even though the row that
    // would have been "codex" (the first one) shows a label instead.
    let a = provider_with_label("codex@a", "codex", "biztier", 0.0, 0.0, 0);
    let b = provider("codex@b", "codex", 0.0, 0.0, 0);
    let c = provider_with_label("codex@c", "codex", "smallco", 0.0, 0.0, 0);
    let mut total_counts = HashMap::new();
    total_counts.insert("codex", 3);
    let mut seen = HashMap::new();
    assert_eq!(display_name(&a, &total_counts, &mut seen), "biztier");
    assert_eq!(display_name(&b, &total_counts, &mut seen), "codex 2");
    assert_eq!(display_name(&c, &total_counts, &mut seen), "smallco");
}

#[test]
fn a_single_account_provider_never_shows_a_label() {
    let claude = provider_with_label(
        "claude",
        "claude",
        "claude2@dwemerium.com (Little Luck)",
        0.0,
        0.0,
        0,
    );
    let mut total_counts = HashMap::new();
    total_counts.insert("claude", 1);
    let mut seen = HashMap::new();
    assert_eq!(display_name(&claude, &total_counts, &mut seen), "claude");
}

#[test]
fn a_label_longer_than_name_width_is_truncated_with_an_ellipsis() {
    let long_label = "a".repeat(NAME_WIDTH + 5);
    let codex_a = provider_with_label("codex", "codex", &long_label, 0.0, 0.0, 0);
    let mut total_counts = HashMap::new();
    total_counts.insert("codex", 2);
    let mut seen = HashMap::new();
    let shown = display_name(&codex_a, &total_counts, &mut seen);
    // `NAME_WIDTH - 1`, not `NAME_WIDTH`: the truncated label still has
    // to leave room for the field's own padding to provide a visible gap
    // before the `5h`/`wk` label that follows it — see `NAME_WIDTH`'s own
    // doc comment.
    assert_eq!(shown.chars().count(), NAME_WIDTH - 1);
    assert!(
        shown.ends_with('\u{2026}'),
        "must end in an ellipsis: {shown}"
    );
}

#[test]
fn a_label_exactly_name_width_long_is_still_truncated_to_leave_a_gap() {
    // A label exactly NAME_WIDTH characters — regardless of what
    // NAME_WIDTH happens to be — must still lose a character to `…`:
    // without truncation, the padded field has zero characters of
    // padding left, and the label would run directly into the `5h`
    // label with no space (this rule exists because a real label,
    // "littleluck", once did exactly that at an earlier NAME_WIDTH).
    let exact_label = "b".repeat(NAME_WIDTH);
    let codex_a = provider_with_label("codex", "codex", &exact_label, 0.0, 0.0, 0);
    let mut total_counts = HashMap::new();
    total_counts.insert("codex", 2);
    let mut seen = HashMap::new();
    let shown = display_name(&codex_a, &total_counts, &mut seen);
    assert_eq!(shown.chars().count(), NAME_WIDTH - 1);
    assert!(
        shown.ends_with('\u{2026}'),
        "must end in an ellipsis: {shown}"
    );
}

#[test]
fn littleluck_is_exactly_name_width_minus_one_and_renders_whole() {
    // "littleluck" is the real label that surfaced the gap rule in the
    // first place, at an earlier NAME_WIDTH where it was exactly
    // NAME_WIDTH long and got truncated. NAME_WIDTH was then widened by
    // one more so this exact label fits whole, with one real padding
    // column still guaranteed after it.
    assert_eq!(NAME_WIDTH - 1, "littleluck".chars().count());
    let codex_a = provider_with_label("codex", "codex", "littleluck", 0.0, 0.0, 0);
    let mut total_counts = HashMap::new();
    total_counts.insert("codex", 2);
    let mut seen = HashMap::new();
    let shown = display_name(&codex_a, &total_counts, &mut seen);
    assert_eq!(shown, "littleluck");
}

// ---------------------------------------------------------------------
// is_stale
// ---------------------------------------------------------------------

#[test]
fn stale_after_ten_minutes() {
    assert!(!is_stale(0, 10 * 60_000));
    assert!(is_stale(0, 10 * 60_000 + 1));
}

// ---------------------------------------------------------------------
// Width degradation — render into a TestBackend and inspect the text.
// ---------------------------------------------------------------------

fn render_band(cols: u16, providers: &[ProviderQuota]) -> String {
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    let now = Timestamp::from_epoch_millis(0);
    let h = height(cols, providers).max(1);
    let mut term = Terminal::new(TestBackend::new(cols, h)).expect("test backend");
    term.draw(|f| {
        let area = f.area();
        draw(f, area, providers, now);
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
fn width_150_shows_everything() {
    let providers = four_providers(0);
    let text = render_band(150, &providers);
    assert!(
        text.contains("wk"),
        "wk bar must be present at 150 cols: {text}"
    );
    assert!(
        text.contains("1h03"),
        "countdown must be present at 150 cols: {text}"
    );
    assert!(text.contains("claude"));
    assert!(
        text.contains("codex 2"),
        "second codex account must be numbered: {text}"
    );
}

#[test]
fn width_150_shows_account_labels_instead_of_numbering_when_present() {
    let providers = vec![
        provider("claude", "claude", 60.0, 27.0, 0),
        provider_with_label("codex", "codex", "biztier", 0.0, 17.0, 0),
        provider_with_label("codex@a53ea916", "codex", "smallco", 0.0, 58.0, 0),
    ];
    let text = render_band(150, &providers);
    assert!(
        text.contains("biztier"),
        "first labelled account must show its label: {text}"
    );
    assert!(
        text.contains("smallco"),
        "second labelled account must show its label: {text}"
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
fn width_150_shows_littleluck_whole_with_a_visible_gap_before_the_bar() {
    // "littleluck" is exactly NAME_WIDTH - 1 long, so it renders whole —
    // no ellipsis — with one real padding column before the `5h` label
    // that follows it. NAME_WIDTH was widened specifically so this label
    // fits without truncation; a shorter gutter (3 spaces, not 4) paid
    // for the extra width without changing the row's total column count.
    let providers = vec![
        provider("claude", "claude", 60.0, 27.0, 0),
        provider_with_label("codex", "codex", "biztier", 0.0, 17.0, 0),
        provider_with_label("codex@a53ea916", "codex", "littleluck", 0.0, 58.0, 0),
    ];
    let text = render_band(150, &providers);
    assert!(
        text.contains("littleluck 5h"),
        "the label must render whole, with a visible gap before the 5h label: {text}"
    );
    assert!(
        !text.contains('\u{2026}'),
        "a label that fits shouldn't be truncated: {text}"
    );
}

#[test]
fn width_150_still_starts_the_wk_bar_at_the_same_offset_on_every_row() {
    // Re-verifies the fixed-column-position invariant after the
    // gutter/NAME_WIDTH rebalance: every row's `wk` label (and therefore
    // its whole `wk` bar) must start at the same x regardless of what's
    // in the name field to its left — a short plain name on one row, a
    // label on another.
    let providers = vec![
        provider("claude", "claude", 60.0, 27.0, 0),
        provider_with_label("codex", "codex", "biztier", 0.0, 17.0, 0),
        provider("opencode", "opencode", 0.0, 100.0, 0),
        provider_with_label("codex@a53ea916", "codex", "littleluck", 0.0, 58.0, 0),
    ];
    let text = render_band(150, &providers);
    let lines: Vec<&str> = text.split('\n').collect();
    let row0 = lines[1];
    let row1 = lines[2];
    let wk_offset = |row: &str| -> usize {
        let chars: Vec<char> = row.chars().collect();
        chars
            .windows(2)
            .position(|w| w == ['w', 'k'])
            .expect("row has a wk label")
    };
    assert_eq!(
        wk_offset(row0),
        wk_offset(row1),
        "the wk label must start at the same offset on every row:\nrow0: {row0}\nrow1: {row1}"
    );
}

#[test]
fn width_120_still_shows_wk_bar_but_drops_countdown() {
    // column width = 120 / 2 = 60: >= WEEKLY_MIN_COL (52), < COUNTDOWN_MIN_COL (66).
    let providers = four_providers(0);
    let text = render_band(120, &providers);
    assert!(
        text.contains("wk"),
        "wk bar must still be present at 120 cols: {text}"
    );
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
fn width_100_drops_the_weekly_bar_entirely() {
    // column width = 100 / 2 = 50: < WEEKLY_MIN_COL (52).
    let providers = four_providers(0);
    let text = render_band(100, &providers);
    assert!(
        !text.contains("wk"),
        "wk bar must be dropped at 100 cols: {text}"
    );
    assert!(
        text.contains("5h"),
        "the 5h bar must still be present at 100 cols: {text}"
    );
}

#[test]
fn second_column_starts_at_a_fixed_x_regardless_of_first_columns_countdown_length() {
    // Row 0's left provider counts down in 37m (3 characters); row 1's
    // counts down in 1d11h (5 characters). If the second column's start
    // position were derived from the first column's own content length
    // (the bug this test guards against) rather than from a fixed
    // `rect.width`-based split, the codex glyph in row 1 would land two
    // columns to the right of where it lands in row 0.
    let providers = vec![
        provider_with_session_countdown("claude", "claude", 37 * 60_000),
        provider_with_session_countdown("codex", "codex", 5 * 3_600_000),
        provider_with_session_countdown("opencode", "opencode", 126_000_000),
        provider_with_session_countdown("codex@x", "codex", 5 * 3_600_000),
    ];
    let text = render_band(150, &providers);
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
    // column width = 56 / 2 = 28: < HIDE_MIN_COL (30) — height() itself
    // reports 0, so there's no rect worth drawing into; assert that
    // directly rather than rendering into a zero-height backend.
    let providers = four_providers(0);
    assert_eq!(height(56, &providers), 0);
}
