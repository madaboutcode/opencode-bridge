use super::*;

/// Claude's harness glyph is the same plain-Unicode character in both
/// icon modes (`harness_glyph`'s `(_, "claude")` match arm doesn't look at
/// `icon_mode()` at all), so this one assertion already covers Plain
/// mode — there's no separate Plain-mode branch to exercise. Not calling
/// `set_icon_mode` here on purpose: it's a process-wide `OnceLock` that
/// panics on a second call, so flipping it in a unit test would either
/// panic against another test that also flips it, or silently change the
/// default every other icon-mode-dependent test in this binary sees.
#[test]
fn claude_harness_glyph_is_the_plain_unicode_propeller_in_every_icon_mode() {
    assert_eq!(harness_glyph("claude"), Some("\u{274a}"));
}

#[test]
fn opencode_harness_glyph_has_no_plain_unicode_fallback() {
    // Nerd mode is this test binary's default (never overridden — see the
    // module doc comment above): `icon_mode()` returns `Nerd` unless
    // `set_icon_mode` was called, which nothing in this crate's test
    // suite does.
    assert_eq!(harness_glyph("opencode"), Some("\u{e795}"));
}

#[test]
fn unrecognized_harness_has_no_glyph() {
    assert_eq!(harness_glyph("fixture"), None);
}

/// Exercises Plain mode directly through the underlying match
/// (`harness_glyph_for`) rather than `set_icon_mode` — see this file's
/// module doc comment above for why the process-wide `OnceLock` can't be
/// flipped from a unit test.
#[test]
fn claude_glyph_is_the_propeller_and_opencode_has_none_in_plain_mode() {
    assert_eq!(
        harness_glyph_for(IconMode::Plain, "claude"),
        Some("\u{274a}")
    );
    assert_eq!(harness_glyph_for(IconMode::Plain, "opencode"), None);
}

fn cell(own: u8, subs: u8) -> crate::mosaic::ActivityCell {
    crate::mosaic::ActivityCell { own, subs }
}

#[test]
fn spark_glyph_zero_is_the_dim_baseline() {
    assert_eq!(spark_glyph(cell(0, 0)), ("\u{2581}", TEXT_DIM));
}

#[test]
fn spark_glyph_one_own_change_is_the_first_ramp_step_in_secondary_text() {
    assert_eq!(spark_glyph(cell(1, 0)), ("\u{2582}", TEXT_SECONDARY));
}

#[test]
fn spark_glyph_nine_own_changes_cap_at_the_full_block() {
    assert_eq!(spark_glyph(cell(9, 0)), ("\u{2588}", TEXT_SECONDARY));
}

#[test]
fn spark_glyph_subagent_majority_is_purple() {
    assert_eq!(spark_glyph(cell(0, 1)), ("\u{2582}", SPARK_SUBAGENT));
}

#[test]
fn spark_glyph_tie_goes_to_the_main_agent() {
    assert_eq!(spark_glyph(cell(2, 2)), ("\u{2585}", TEXT_SECONDARY));
}

#[test]
fn spark_glyph_height_uses_the_total_of_both_sources() {
    let (glyph, color) = spark_glyph(cell(3, 4));
    assert_eq!(glyph, "\u{2588}", "total of 7 must reach the 7th ramp step");
    assert_eq!(
        color, SPARK_SUBAGENT,
        "subagent changes (4) outnumber own (3), so the cell must be purple"
    );
}

/// The advisor's close-gate constraint on the 2026-09-07 permission visual,
/// enforced rather than just avoided once: `STATUS_PERMISSION` (Ajeesh's
/// pick, Tokyo Night red `#f7768e`) must not equal any of the four
/// project-identity hues (`IDENTITY_HUES` — dashboard/CLAUDE.md's "identity
/// colors must not overlap urgency colors") nor any other status/accent
/// color a tile can show. Lives here rather than in `mosaic`'s test module
/// because `IDENTITY_HUES` is private to this module — an external test
/// could only re-list the hues by hand and silently drift when the palette
/// changes.
#[test]
fn status_permission_equals_no_identity_hue_or_status_accent_color() {
    let permission = STATUS_PERMISSION;
    for hue in IDENTITY_HUES {
        assert_ne!(
            permission, hue,
            "STATUS_PERMISSION must not reuse an identity hue ({hue:?})"
        );
    }
    for color in [STATUS_RUNNING, STATUS_NEEDS_YOU, ACCENT, SPARK_SUBAGENT] {
        assert_ne!(
            permission, color,
            "STATUS_PERMISSION must not collide with a status/accent color ({color:?})"
        );
    }
}

/// Nerd mode is this binary's test default (`icon_mode()`), so the public
/// accessor is the lock without needing `set_icon_mode`.
#[test]
fn permission_glyph_is_the_lock_in_nerd_mode() {
    assert_eq!(permission_glyph(), "\u{f023}");
}

/// The lock is Nerd-Font-only; Plain mode must fall back to the spike's
/// agreed `!`. Exercised through `permission_glyph_for` directly (same
/// `OnceLock` reasoning as `harness_glyph_for`'s own Plain-mode test).
#[test]
fn permission_glyph_falls_back_to_bang_in_plain_mode() {
    assert_eq!(permission_glyph_for(IconMode::Plain), "!");
    assert_eq!(permission_glyph_for(IconMode::Nerd), "\u{f023}");
}

/// The waiting-stripe scan ramp pins its endpoints and clamps out-of-range
/// intensities to them, so the animated stripe stays on the amber hue —
/// cold floor at 0.0, base needs-you amber at the segment boundary, pale
/// hot at 1.0 — and never wraps to an unrelated color.
#[test]
fn waiting_stripe_color_ramps_between_its_endpoints() {
    assert_eq!(waiting_stripe_color(0.0), WAITING_STRIPE_COLD);
    assert_eq!(waiting_stripe_color(0.65), STATUS_NEEDS_YOU);
    assert_eq!(waiting_stripe_color(1.0), WAITING_STRIPE_HOT);
    // Clamped, not wrapped.
    assert_eq!(waiting_stripe_color(-5.0), WAITING_STRIPE_COLD);
    assert_eq!(waiting_stripe_color(5.0), WAITING_STRIPE_HOT);
}
