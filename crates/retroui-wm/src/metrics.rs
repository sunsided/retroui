//! The sizes of window frames, and what follows from them.

use emath::{Pos2, Rect, Vec2, vec2};

use crate::Border;

/// The sizes of everything around the contents of a window.
#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    /// Height of a title bar.
    pub caption: f32,
    /// Height of the line between title bar and contents.
    pub caption_line: f32,
    /// Thickness of a [`Border::Sizable`].
    pub sizable_border: f32,
    /// Thickness of a [`Border::Fixed`].
    pub fixed_border: f32,
    /// Thickness of a [`Border::Dialog`].
    pub dialog_border: f32,
    /// Size of a minimized window.
    pub icon: Vec2,
    /// Distance at which a dragged edge snaps to other edges. Zero turns that off.
    pub magnet: f32,
}

impl Metrics {
    /// Thickness of a border.
    #[must_use]
    pub const fn border(&self, border: Border) -> f32 {
        match border {
            Border::Sizable => self.sizable_border,
            Border::Fixed => self.fixed_border,
            Border::Dialog => self.dialog_border,
        }
    }

    /// Distance between the corners of cascaded windows, so that each title bar shows.
    pub(crate) const fn cascade_step(&self) -> f32 {
        self.caption + self.sizable_border
    }

    /// Size of a window with the given client area.
    pub(crate) fn outer_size(&self, border: Border, client: Vec2) -> Vec2 {
        let width = 2.0 * self.border(border);

        client + vec2(width, width + self.caption + self.caption_line)
    }

    /// Splits a window without its border, which is `inner`, into title bar and client area.
    pub(crate) fn split(&self, inner: Rect) -> (Rect, Rect) {
        let caption = inner.with_max_y(inner.top() + self.caption);
        let client = inner.with_min_y(caption.bottom() + self.caption_line);

        (caption, client)
    }

    /// Finds the edge or corner of the sizable window `rect` at `position`. Corners reach one
    /// title bar height along the border. Returns `None` inside of the border.
    pub(crate) fn edge_at(&self, rect: Rect, position: Pos2) -> Option<Edge> {
        if rect.shrink(self.sizable_border).contains(position) {
            return None;
        }

        let corner = self.sizable_border + self.caption;
        let side = |value: f32, min: f32, max: f32| {
            if value < min + corner {
                -1
            } else {
                i8::from(value >= max - corner)
            }
        };

        Some((
            side(position.x, rect.left(), rect.right()),
            side(position.y, rect.top(), rect.bottom()),
        ))
    }
}

/// The part of a border that the user grabbed: -1, 0 or 1 for left, none or right, and for top,
/// none or bottom.
pub type Edge = (i8, i8);

/// Where the user holds a window while dragging.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Grip {
    /// The title bar, which moves the window.
    Caption,
    /// The border, which changes the size.
    Border(Edge),
}

/// Moves the grabbed `edge` by `delta`, but keeps the size at `min` or more.
pub fn resize(rect: Rect, edge: Edge, delta: Vec2, min: Vec2) -> Rect {
    let mut resized = rect;

    match edge.0 {
        -1 => resized.min.x = (rect.left() + delta.x).min(rect.right() - min.x),
        1 => resized.max.x = (rect.right() + delta.x).max(rect.left() + min.x),
        _ => {}
    }

    match edge.1 {
        -1 => resized.min.y = (rect.top() + delta.y).min(rect.bottom() - min.y),
        1 => resized.max.y = (rect.bottom() + delta.y).max(rect.top() + min.y),
        _ => {}
    }

    resized
}

#[cfg(test)]
pub mod tests {
    use emath::pos2;

    use super::*;

    /// Metrics for all tests of this crate.
    pub const METRICS: Metrics = Metrics {
        caption: 18.0,
        caption_line: 1.0,
        sizable_border: 4.0,
        fixed_border: 1.0,
        dialog_border: 5.0,
        icon: vec2(76.0, 72.0),
        magnet: 8.0,
    };

    /// The window of the tests.
    const RECT: Rect = Rect::from_min_max(pos2(100.0, 100.0), pos2(300.0, 250.0));

    /// The border resizes, the inside does not.
    #[test]
    fn edges_are_found_by_position() {
        assert_eq!(METRICS.edge_at(RECT, pos2(101.0, 101.0)), Some((-1, -1)));
        assert_eq!(METRICS.edge_at(RECT, pos2(200.0, 101.0)), Some((0, -1)));
        assert_eq!(METRICS.edge_at(RECT, pos2(299.0, 170.0)), Some((1, 0)));
        assert_eq!(METRICS.edge_at(RECT, pos2(200.0, 170.0)), None);
    }

    /// Shrinking stops at the minimum and leaves the opposite edge where it is.
    #[test]
    fn resize_keeps_the_minimum() {
        let min = vec2(80.0, 60.0);
        let resized = resize(RECT, (-1, 1), vec2(500.0, -500.0), min);

        assert_eq!(resized.size(), min);
        assert_eq!(resized.right_top(), RECT.right_top());
    }
}
