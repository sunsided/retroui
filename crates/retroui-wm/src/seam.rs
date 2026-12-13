//! Borders that attached windows share.
//!
//! When the user drags such a border, the windows on both sides of it are resized.

use emath::{Rangef, Rect, Vec2};

use crate::layout::{Item, SAME};

/// The windows whose edges move when the user drags an edge of one of them.
pub struct Seam {
    /// 0 for a vertical border that moves along x, 1 for a horizontal one.
    axis: usize,
    /// Indices of the windows, and whether the seam is at their right or bottom side. Starts with
    /// the window the user grabbed, and is empty if this axis is not dragged.
    members: Vec<(usize, bool)>,
}

impl Seam {
    /// Finds the windows along the border of `start` at the given `side`: -1 for the left or top
    /// one, 1 for the right or bottom one, 0 for none.
    ///
    /// Members face each other across the border, directly or in a chain. A border that merely
    /// continues in the same line does not belong to it, and fixed sizes are left alone.
    pub fn new(items: &[Item], start: usize, axis: usize, side: i8) -> Self {
        let mut members = Vec::new();

        if side != 0 {
            members.push((start, side > 0));
        }

        let mut next = 0;
        while let Some((current, is_end)) = members.get(next).copied() {
            next += 1;

            for (index, item) in items.iter().enumerate() {
                let is_new = !members.iter().any(|(member, _)| *member == index);

                if is_new && faces(&items[current], is_end, item, axis) {
                    members.push((index, !is_end));
                }
            }
        }

        Self { axis, members }
    }

    /// Whether a window moves with the seam.
    pub fn contains(&self, index: usize) -> bool {
        self.members.iter().any(|(member, _)| *member == index)
    }

    /// Moves the seam to where the grabbed window has its edge in `target`, as far as the
    /// smallest sizes of all members permit. `rects` has the places of all windows.
    pub fn apply(&self, items: &[Item], target: Rect, rects: &mut [Rect]) {
        let axis = self.axis;
        let Some((_, is_end)) = self.members.first() else {
            return;
        };
        let wanted = if *is_end {
            target.max[axis]
        } else {
            target.min[axis]
        };

        let limits = self.limits(items);
        let line = wanted.round().max(limits.min).min(limits.max);

        for (index, is_end) in &self.members {
            let rect = &mut rects[*index];

            if *is_end {
                rect.max[axis] = line;
            } else {
                rect.min[axis] = line;
            }
        }
    }

    /// How far the seam can move in both directions.
    fn limits(&self, items: &[Item]) -> Rangef {
        let mut limits = Rangef::EVERYTHING;

        for (index, is_end) in &self.members {
            let item = &items[*index];
            // On a small area a window may be smaller than its smallest size already.
            let size = item.rect.size();
            let min = item.min.unwrap_or(Vec2::INFINITY).min(size)[self.axis];

            if *is_end {
                limits.min = limits.min.max(item.rect.min[self.axis] + min);
            } else {
                limits.max = limits.max.min(item.rect.max[self.axis] - min);
            }
        }

        limits
    }
}

/// Whether `other` touches the right or bottom side of `item`, or the opposite one if not
/// `is_end`, and can be resized there.
fn faces(item: &Item, is_end: bool, other: &Item, axis: usize) -> bool {
    let across = 1 - axis;
    let (a, b) = (item.rect, other.rect);
    let distance = if is_end {
        a.max[axis] - b.min[axis]
    } else {
        a.min[axis] - b.max[axis]
    };

    other.magnetic
        && other.min.is_some()
        && distance.abs() < SAME
        && a.min[across] + SAME < b.max[across]
        && b.min[across] + SAME < a.max[across]
}
