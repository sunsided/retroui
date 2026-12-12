//! Finds text in a text.

use std::ops::Range;

/// Finds the first match of `needle` at or after the character `start`.
///
/// All positions count characters, not bytes, like the cursor of a text field.
pub fn find(text: &str, needle: &str, start: usize, match_case: bool) -> Option<Range<usize>> {
    let needle: Vec<_> = needle.chars().collect();
    let text: Vec<_> = text.chars().collect();
    let equal =
        |a: &char, b: &char| a == b || (!match_case && a.to_lowercase().eq(b.to_lowercase()));

    if needle.is_empty() {
        return None;
    }

    text.get(start..)?
        .windows(needle.len())
        .position(|window| window.iter().zip(&needle).all(|(a, b)| equal(a, b)))
        .map(|offset| start + offset..start + offset + needle.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Positions are characters, also behind letters of several bytes.
    #[test]
    fn finds_matches_behind_the_start() {
        let text = "Äpfel und äpfel";

        assert_eq!(find(text, "äpfel", 0, false), Some(0..5));
        assert_eq!(find(text, "äpfel", 1, false), Some(10..15));
        assert_eq!(find(text, "äpfel", 0, true), Some(10..15));
        assert_eq!(find(text, "äpfel", 11, false), None);
        assert_eq!(find(text, "", 0, false), None);
        assert_eq!(find(text, "x", 99, false), None);
    }
}
