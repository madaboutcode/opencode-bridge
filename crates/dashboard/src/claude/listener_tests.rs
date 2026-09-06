use super::*;

/// `classify_frame` decides purely from `newline_at` vs `len`; the
/// buffer contents are irrelevant to the category, only the length and
/// newline position matter.
fn classify(len: usize, newline_at: Option<usize>) -> FrameRead {
    let mut buf = [0u8; MAX_ENVELOPE_BYTES + 1];
    if let Some(i) = newline_at {
        if i < len {
            buf[i] = b'\n';
        }
    }
    classify_frame(&buf[..len], newline_at)
}

#[test]
fn a_single_frame_exactly_fills_the_buffer_is_accepted() {
    // One line whose newline is the final byte and the buffer is exactly
    // full: a complete single frame with no room for more (EOF follows).
    let len = MAX_ENVELOPE_BYTES;
    assert!(matches!(classify(len, Some(len - 1)), FrameRead::Frame(_)));
}

#[test]
fn an_exact_boundary_frame_followed_by_more_bytes_is_multiple() {
    // The first frame fills the envelope bound exactly (newline last) —
    // the case a reader that stops at the bound would accept — and one
    // more byte (a second frame) follows: the connection carried two
    // frames and must be dropped whole.
    assert!(matches!(
        classify(MAX_ENVELOPE_BYTES + 1, Some(MAX_ENVELOPE_BYTES - 1)),
        FrameRead::Multiple
    ));
    // A first newline landing on the extra byte itself makes the first
    // frame MAX_ENVELOPE_BYTES + 1 bytes long: oversized, never a frame.
    assert!(matches!(
        classify(MAX_ENVELOPE_BYTES + 1, Some(MAX_ENVELOPE_BYTES)),
        FrameRead::Oversized
    ));
    // No newline anywhere in the bound plus classification byte:
    // oversized.
    assert!(matches!(
        classify(MAX_ENVELOPE_BYTES + 1, None),
        FrameRead::Oversized
    ));
}

#[test]
fn empty_eof_unterminated_oversized_and_multiple_are_distinguished() {
    assert!(matches!(classify(0, None), FrameRead::Empty));
    assert!(matches!(classify(3, None), FrameRead::Unterminated));
    assert!(matches!(
        classify(MAX_ENVELOPE_BYTES, None),
        FrameRead::Oversized
    ));
    assert!(matches!(classify(5, Some(3)), FrameRead::Multiple));
    assert!(matches!(classify(3, Some(2)), FrameRead::Frame(_)));
}
