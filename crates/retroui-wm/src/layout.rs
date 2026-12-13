//! Where windows go when the area is larger or smaller than it was when they were placed.
//!
//! Windows whose edges touch are attached to each other and form a group. Each axis is laid out
//! on its own, in three steps:
//!
//! ```mermaid
//! flowchart TD
//!     group["bounds of the group"] --> touches{"touches both<br>sides of the area?"}
//!     touches -->|yes| stretch["stretch with the area"]
//!     touches -->|no| follow["keep the size and the<br>share of the free space"]
//!     stretch --> limits["respect smallest and fixed sizes"]
//!     follow --> limits
//! ```

use emath::{Pos2, Rangef, Rect, Vec2, pos2};

/// Part of a title bar that has to stay inside of the area, so that the user can grab it.
pub const REACHABLE: f32 = 60.0;
/// Edges that are closer than this are at the same place.
pub const SAME: f32 = 0.5;

/// What the layout needs to know of a window.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    /// The rectangle that was chosen.
    pub rect: Rect,
    /// Size of the area back then.
    pub chosen_in: Vec2,
    /// Smallest size, or `None` if the size is fixed.
    pub min: Option<Vec2>,
    /// Whether the window attaches to others.
    pub magnetic: bool,
}

/// The places of all items in an area of size `area`.
pub fn layout(items: &[Item], area: Vec2, caption: f32) -> Vec<Rect> {
    let mut rects: Vec<_> = items.iter().map(|item| item.rect).collect();
    let mut done = vec![false; items.len()];

    for index in 0..items.len() {
        if done[index] || items[index].chosen_in == area {
            continue;
        }

        let group = group(items, index);
        let members: Vec<_> = group.iter().map(|member| items[*member]).collect();
        let columns = solve(&spans(&members, 0), members[0].chosen_in.x, area.x);
        let rows = solve(&spans(&members, 1), members[0].chosen_in.y, area.y);

        for ((member, x), y) in group.into_iter().zip(columns).zip(rows) {
            let rect = Rect::from_x_y_ranges(x, y);
            let corner = reachable(rect, area, caption);
            rects[member] = Rect::from_min_size(corner, rect.size());
            done[member] = true;
        }
    }

    rects
}

/// The item `start` and all that are attached to it, directly or by others.
pub fn group(items: &[Item], start: usize) -> Vec<usize> {
    let mut group = vec![start];
    let mut next = 0;

    while let Some(current) = group.get(next).copied() {
        next += 1;

        for other in 0..items.len() {
            if !group.contains(&other) && are_attached(&items[current], &items[other]) {
                group.push(other);
            }
        }
    }

    group
}

/// Whether two windows touch along an edge, and were placed in the same area.
fn are_attached(a: &Item, b: &Item) -> bool {
    let touches = |axis: usize| {
        let same = |a: f32, b: f32| (a - b).abs() < SAME;
        same(a.rect.max[axis], b.rect.min[axis]) || same(b.rect.max[axis], a.rect.min[axis])
    };
    let overlaps = |axis: usize| {
        a.rect.min[axis] + SAME < b.rect.max[axis] && b.rect.min[axis] + SAME < a.rect.max[axis]
    };

    a.magnetic
        && b.magnetic
        && a.chosen_in == b.chosen_in
        && (touches(0) && overlaps(1) || touches(1) && overlaps(0))
}

/// The extent of a window along one axis.
#[derive(Clone, Copy)]
struct Span {
    /// Where it starts.
    start: f32,
    /// Where it ends.
    end: f32,
    /// Smallest length.
    min: f32,
    /// Greatest length.
    max: f32,
}

impl Span {
    /// The same extent with a smallest length that is multiplied by `factor`, unless it is fixed.
    fn relaxed(self, factor: f32) -> Self {
        let is_fixed = self.max <= self.min;

        Self {
            min: if is_fixed {
                self.min
            } else {
                (self.min * factor).floor()
            },
            ..self
        }
    }
}

/// The extents of the windows of a group along an axis: 0 for x, 1 for y.
fn spans(members: &[Item], axis: usize) -> Vec<Span> {
    members
        .iter()
        .map(|item| {
            let length = item.rect.size()[axis];
            let (min, max) = match item.min {
                // On small areas it is more important to see all of a window.
                Some(_) if members.len() == 1 => (0.0, f32::INFINITY),
                // The user may have placed it on an area that had no room for more.
                Some(min) => (min[axis].min(length), f32::INFINITY),
                None => (length, length),
            };

            Span {
                start: item.rect.min[axis],
                end: item.rect.max[axis],
                min,
                max,
            }
        })
        .collect()
}

/// Lays out a group along one axis when the length of the area changes from `before` to `after`.
fn solve(spans: &[Span], before: f32, after: f32) -> Vec<Rangef> {
    let start = spans.iter().map(|span| span.start).fold(f32::MAX, f32::min);
    let end = spans.iter().map(|span| span.end).fold(f32::MIN, f32::max);
    let length = end - start;
    let is_fixed = spans.iter().all(|span| span.max <= span.min);
    let is_stretched = start.abs() < SAME && (end - before).abs() < SAME;

    let new_length = if is_fixed {
        length
    } else if is_stretched {
        after
    } else {
        length.min(after)
    };
    let new_start = if is_stretched {
        0.0
    } else {
        follow(start, before - length, after - new_length)
    };

    let lines = lines(spans);
    let line_at = |position: f32| {
        let found = lines.iter().position(|line| (line - position).abs() < SAME);
        found.unwrap_or(0)
    };
    let spans: Vec<_> = spans
        .iter()
        .map(|span| (line_at(span.start), line_at(span.end), *span))
        .collect();

    let scale = new_length / length.max(1.0);
    let places: Vec<_> = lines
        .iter()
        .map(|line| (new_start + (line - start) * scale).round())
        .collect();
    let (places, spans) = fit(&places, &spans);

    let last = places.len() - 1;
    spans
        .into_iter()
        .map(|(from, to, span)| {
            let length = (places[to] - places[from]).clamp(span.min, span.max);
            // What is left over by a fixed size opens a gap on the inner side.
            if to == last && from != 0 {
                Rangef::new(places[to] - length, places[to])
            } else {
                Rangef::new(places[from], places[from] + length)
            }
        })
        .collect()
}

/// A window between two lines, given by their indices.
type Between = (usize, usize, Span);

/// Applies the limits of all windows to the lines. If there is not enough room for that, the
/// smallest sizes give way evenly: it is more important to see all of the windows.
fn fit(places: &[f32], spans: &[Between]) -> (Vec<f32>, Vec<Between>) {
    let attempt = |factor: f32| {
        let relaxed = |(from, to, span): &Between| (*from, *to, span.relaxed(factor));
        let spans: Vec<_> = spans.iter().map(relaxed).collect();
        let mut limited = places.to_vec();
        apply_limits(&mut limited, &spans);

        (limited, spans)
    };
    let end = places.len() - 1;
    let fits = |factor: f32| attempt(factor).0[end] <= places[end];

    if fits(1.0) {
        return attempt(1.0);
    }

    // Find the greatest factor that fits, by halving the range in which it is.
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..12 {
        let middle = f32::midpoint(low, high);

        if fits(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }

    attempt(low)
}

/// The places where windows start or end, in ascending order. Attached edges share one.
fn lines(spans: &[Span]) -> Vec<f32> {
    let mut lines: Vec<_> = spans
        .iter()
        .flat_map(|span| [span.start, span.end])
        .collect();
    lines.sort_unstable_by(f32::total_cmp);
    lines.dedup_by(|a, b| (*a - *b).abs() < SAME);

    lines
}

/// Moves the inner lines until all windows between them have a permitted length, if possible.
///
/// The spans come with the indices of the lines where they start and end. If there is too little
/// room, the last line gives way.
fn apply_limits(places: &mut [f32], spans: &[Between]) {
    let (first, last) = (places[0], places[places.len() - 1]);

    for line in 1..places.len() {
        for (from, _, span) in spans.iter().filter(|(_, to, _)| *to == line) {
            let start = places[*from];
            places[line] = places[line].clamp(start + span.min, start + span.max);
        }
    }

    let end = places.len() - 1;
    places[end] = last;

    for line in (0..end).rev() {
        for (_, to, span) in spans.iter().filter(|(from, ..)| *from == line) {
            let end = places[*to];
            places[line] = places[line].clamp(end - span.max, end - span.min);
        }
    }

    places[0] = first;

    for line in 1..places.len() {
        for (from, _, span) in spans.iter().filter(|(_, to, _)| *to == line) {
            places[line] = places[line].max(places[*from] + span.min);
        }
    }
}

/// Moves a coordinate when the free space along its axis changes.
///
/// It keeps its share of the free space on both sides, so the closer it is to an edge, the more
/// it follows that edge. What hangs over an edge keeps doing so by the same length.
fn follow(position: f32, free_before: f32, free_after: f32) -> f32 {
    let (before, after) = (free_before.max(0.0), free_after.max(0.0));

    if position <= 0.0 {
        position
    } else if position >= before {
        after + position - before
    } else {
        position / before * after
    }
}

/// The corner of `rect`, moved so that enough of the title bar is inside of the area.
pub fn reachable(rect: Rect, area: Vec2, caption: f32) -> Pos2 {
    let visible = REACHABLE.min(rect.width());

    pos2(
        rect.left()
            .min(area.x - visible)
            .max(visible - rect.width()),
        rect.top().min(area.y - caption).max(0.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lays out windows in a row, given by start, end and whether they are sizable.
    fn row<const N: usize>(windows: [(f32, f32, bool); N], before: f32, after: f32) -> Vec<Rangef> {
        let spans = windows.map(|(start, end, sizable)| Span {
            start,
            end,
            min: if sizable { 50.0 } else { end - start },
            max: if sizable { f32::INFINITY } else { end - start },
        });

        solve(&spans, before, after)
    }

    /// Groups that touch both sides stretch, but fixed and smallest sizes are respected.
    #[test]
    fn stretched_groups() {
        let range = Rangef::new;

        assert_eq!(
            row([(0.0, 100.0, true), (100.0, 400.0, true)], 400.0, 800.0),
            [range(0.0, 200.0), range(200.0, 800.0)]
        );
        assert_eq!(
            row([(0.0, 100.0, false), (100.0, 400.0, true)], 400.0, 800.0),
            [range(0.0, 100.0), range(100.0, 800.0)]
        );
        assert_eq!(
            row([(0.0, 300.0, true), (300.0, 400.0, false)], 400.0, 800.0),
            [range(0.0, 700.0), range(700.0, 800.0)]
        );
        assert_eq!(
            row([(0.0, 100.0, true), (100.0, 400.0, true)], 400.0, 160.0),
            [range(0.0, 50.0), range(50.0, 160.0)]
        );
        assert_eq!(
            row([(0.0, 100.0, true), (100.0, 400.0, true)], 400.0, 60.0),
            [range(0.0, 30.0), range(30.0, 60.0)],
            "there is not enough room for the smallest sizes"
        );
        assert_eq!(
            row([(0.0, 200.0, false), (200.0, 400.0, false)], 400.0, 500.0),
            [range(0.0, 200.0), range(200.0, 400.0)]
        );
    }

    /// Groups that do not touch both sides keep their sizes and move as one.
    #[test]
    fn floating_groups() {
        let range = Rangef::new;

        assert_eq!(
            row([(100.0, 200.0, true), (200.0, 300.0, true)], 400.0, 600.0),
            [range(200.0, 300.0), range(300.0, 400.0)]
        );
        assert_eq!(
            row([(200.0, 300.0, true), (300.0, 400.0, true)], 400.0, 600.0),
            [range(400.0, 500.0), range(500.0, 600.0)]
        );
    }
}
