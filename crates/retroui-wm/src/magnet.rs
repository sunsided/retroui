//! Pulls the edges of a dragged window to the edges of the area and of other windows.

use emath::{Rect, Vec2};

use crate::Edge;

/// Moves a dragged window to the nearest edges within `reach`.
pub fn pull_window(rect: Rect, others: &[Rect], area: Vec2, reach: f32) -> Rect {
    let offset = |axis: usize| {
        let targets = targets(rect, others, area, axis, reach);
        let starts = targets.starts.iter().map(|to| to - rect.min[axis]);
        let ends = targets.ends.iter().map(|to| to - rect.max[axis]);

        nearest(starts.chain(ends), reach)
    };

    rect.translate(Vec2::new(offset(0), offset(1)))
}

/// Moves only the dragged `edge` of a window to the nearest one within `reach`, unless that makes
/// the window smaller than `min`.
pub fn pull_edge(
    rect: Rect,
    edge: Edge,
    others: &[Rect],
    area: Vec2,
    min: Vec2,
    reach: f32,
) -> Rect {
    let mut pulled = rect;

    for (axis, side) in [edge.0, edge.1].into_iter().enumerate() {
        let targets = targets(rect, others, area, axis, reach);

        if side < 0 {
            let offsets = targets.starts.iter().map(|to| to - rect.min[axis]);
            pulled.min[axis] += nearest(offsets, reach);
        } else if side > 0 {
            let offsets = targets.ends.iter().map(|to| to - rect.max[axis]);
            pulled.max[axis] += nearest(offsets, reach);
        }

        if pulled.size()[axis] < min[axis] {
            pulled.min[axis] = rect.min[axis];
            pulled.max[axis] = rect.max[axis];
        }
    }

    pulled
}

/// Coordinates that attract a window along one axis.
struct Targets {
    /// For its left or top edge.
    starts: Vec<f32>,
    /// For its right or bottom edge.
    ends: Vec<f32>,
}

/// Finds everything that attracts `rect` along an axis: the edges of the area, the facing edges
/// of windows beside it, and the same edges of windows that it continues on the other axis.
fn targets(rect: Rect, others: &[Rect], area: Vec2, axis: usize, reach: f32) -> Targets {
    let across = 1 - axis;
    let mut targets = Targets {
        starts: vec![0.0],
        ends: vec![area[axis]],
    };

    for other in others {
        let is_beside =
            rect.min[across] < other.max[across] && other.min[across] < rect.max[across];
        let continues = (rect.min[across] - other.max[across]).abs() <= reach
            || (other.min[across] - rect.max[across]).abs() <= reach;

        if is_beside {
            targets.starts.push(other.max[axis]);
            targets.ends.push(other.min[axis]);
        }

        if continues {
            targets.starts.push(other.min[axis]);
            targets.ends.push(other.max[axis]);
        }
    }

    targets
}

/// The smallest offset that is not longer than `reach`, or zero.
fn nearest(offsets: impl Iterator<Item = f32>, reach: f32) -> f32 {
    offsets
        .filter(|offset| offset.abs() <= reach)
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))
        .unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use emath::{pos2, vec2};

    use super::*;

    /// The area of the tests.
    const AREA: Vec2 = vec2(800.0, 600.0);
    /// A window that attracts others.
    const OTHER: Rect = Rect::from_min_max(pos2(100.0, 100.0), pos2(300.0, 300.0));

    /// Moves a window of 200x200 to `x`, `y` and returns where it ends up.
    fn pull(x: f32, y: f32) -> (f32, f32) {
        let rect = Rect::from_min_size(pos2(x, y), vec2(200.0, 200.0));
        let pulled = pull_window(rect, &[OTHER], AREA, 8.0);
        assert_eq!(pulled.size(), rect.size());

        (pulled.left(), pulled.top())
    }

    /// Only near edges attract, and only where the windows would really touch.
    #[test]
    fn windows_are_pulled() {
        assert_eq!(pull(5.0, 395.0), (0.0, 400.0), "corner of the area");
        assert_eq!(pull(307.0, 150.0), (300.0, 150.0), "beside");
        assert_eq!(pull(293.0, 150.0), (300.0, 150.0), "beside, overlapping");
        assert_eq!(pull(309.0, 150.0), (309.0, 150.0), "too far");
        assert_eq!(pull(306.0, 95.0), (300.0, 100.0), "beside and in line");
        assert_eq!(pull(307.0, 350.0), (307.0, 350.0), "below and beside");
        assert_eq!(pull(104.0, 150.0), (104.0, 150.0), "on top");
    }

    /// Resizing pulls the dragged edge only, and never below the smallest size.
    #[test]
    fn edges_are_pulled() {
        let rect = Rect::from_min_max(pos2(305.0, 150.0), pos2(500.0, 250.0));
        let min = vec2(50.0, 50.0);

        let pulled = pull_edge(rect, (-1, 0), &[OTHER], AREA, min, 8.0);
        assert_eq!(pulled, rect.with_min_x(300.0));
        assert_eq!(pull_edge(rect, (1, 0), &[OTHER], AREA, min, 8.0), rect);

        let small = Rect::from_min_max(pos2(295.0, 150.0), pos2(345.0, 250.0));
        assert_eq!(pull_edge(small, (-1, 0), &[OTHER], AREA, min, 8.0), small);
    }
}
