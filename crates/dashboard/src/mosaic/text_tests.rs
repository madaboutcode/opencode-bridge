use super::*;

#[test]
fn short_strings_pass_through_unchanged() {
    assert_eq!(truncate_ellipsis("hi", 10), "hi");
}

#[test]
fn long_strings_are_cut_with_a_trailing_ellipsis() {
    assert_eq!(truncate_ellipsis("hello world", 6), "hello…");
}

#[test]
fn width_one_is_just_the_ellipsis() {
    assert_eq!(truncate_ellipsis("hello", 1), "…");
}

#[test]
fn width_zero_is_empty() {
    assert_eq!(truncate_ellipsis("hello", 0), "");
}
