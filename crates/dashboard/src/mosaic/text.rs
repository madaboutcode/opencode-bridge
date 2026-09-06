//! Tiny text-formatting helpers shared by `block.rs` and `frame.rs`.
//! Split out of the old `ladder.rs` (the v1 tile-content ladder, retired)
//! rather than folded into either drawing module: both need the same
//! truncation rule and neither is a natural owner of the other's copy.

/// Truncates `s` to at most `w` display columns, replacing the last
/// character with `…` when it doesn't fit — never a raw mid-grapheme cut.
pub(crate) fn truncate_ellipsis(s: &str, w: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if w == 0 {
        return String::new();
    }
    if chars.len() <= w {
        return s.to_string();
    }
    if w == 1 {
        return "…".to_string();
    }
    let mut out: String = chars[..w - 1].iter().collect();
    out.push('…');
    out
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
