//! The control `Label`, which breaks long texts into lines.

use retroui_app::{Align2, Color, Rect, TEXT_HEIGHT, Ui, pos2};
use retroui_basic::object::{Object, Property};

use super::color;

/// Draws a label.
pub fn show(ui: &mut Ui, rect: Rect, object: &Object) {
    ui.fill(rect, color(object, Property::BackColor));
    if object.is(Property::BorderStyle) {
        ui.outline(rect, Color::BLACK);
    }

    let (align, x) = match object.get(Property::Alignment).to_long() {
        Ok(1) => (Align2::RIGHT_TOP, rect.right()),
        Ok(2) => (Align2::CENTER_TOP, rect.center().x),
        _ => (Align2::LEFT_TOP, rect.left()),
    };
    let ink = if object.is(Property::Enabled) {
        color(object, Property::ForeColor)
    } else {
        Color::SHADOW
    };

    ui.clip(Some(rect));
    let caption = object.text(Property::Caption);
    let mut left = Some(&*caption);
    let mut top = rect.top();
    while let Some(text) = left
        && top < rect.bottom()
    {
        let (line, behind) = break_line(text, rect.width(), |part| ui.text_width(part));
        ui.text(pos2(x, top), align, line, ink);
        top += TEXT_HEIGHT;
        left = behind;
    }
    ui.clip(None);
}

/// Takes the first line of a text that is at most `width` wide, if possible up to a space. Returns
/// the rest as well, if there is one. `measure` tells the width of a part.
fn break_line(
    text: &str,
    width: f32,
    mut measure: impl FnMut(&str) -> f32,
) -> (&str, Option<&str>) {
    let (line, behind) = match text.split_once('\n') {
        Some((line, rest)) => (line, Some(rest)),
        None => (text, None),
    };
    // Every character is at least a pixel wide, so most of a long line does not matter.
    let limit = line.char_indices().nth(1 + pixels(width));
    if limit.is_none() && measure(line) <= width {
        return (line, behind);
    }

    let start = &line[..limit.map_or(line.len(), |(end, _)| end)];
    let mut fits = |ends: &[usize]| {
        let count = ends.partition_point(|end| measure(&start[..*end]) <= width);
        count.checked_sub(1).map(|last| ends[last])
    };
    let spaces: Vec<_> = start.match_indices(' ').map(|(place, _)| place).collect();
    if let Some(end) = fits(&spaces).filter(|end| *end > 0) {
        return (&line[..end], Some(&text[end + 1..]));
    }

    // A single word is too long.
    let letters: Vec<_> = start.char_indices().skip(1).map(|(end, _)| end).collect();
    let first = letters.first().copied().unwrap_or(start.len());
    let end = fits(&letters).unwrap_or(first);

    (
        &line[..end],
        Some(&text[end..]).filter(|rest| !rest.is_empty()),
    )
}

/// A width as a whole number.
fn pixels(width: f32) -> usize {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "objects have a small size that is not negative"
    )]
    let pixels = width as usize;

    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All lines of a text if each character is one pixel wide.
    fn lines(text: &str, width: f32) -> Vec<&str> {
        let mut lines = Vec::new();
        let mut rest = Some(text);

        while let Some(text) = rest {
            let measure = |part: &str| part.chars().map(|_| 1.0).sum();
            let (line, behind) = break_line(text, width, measure);
            lines.push(line);
            rest = behind;
        }

        lines
    }

    /// Lines break at spaces, inside of long words, and where the text says so.
    #[test]
    fn texts_are_wrapped() {
        assert_eq!(lines("one two three", 7.0), ["one two", "three"]);
        assert_eq!(lines("one two three", 100.0), ["one two three"]);
        assert_eq!(lines("a\n\nb", 5.0), ["a", "", "b"]);
        assert_eq!(lines("größer", 4.0), ["größ", "er"]);
        assert_eq!(lines("", 4.0), [""]);
        // Even without any room there is an end.
        assert_eq!(lines("ab", 0.0), ["a", "b"]);
        assert_eq!(lines(" ab", 1.0), [" ", "a", "b"]);
    }
}
