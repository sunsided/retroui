//! Pictures in the 16 VGA colours and the shapes that are drawn on them.

use std::ops::Range;

use retroui_app::{Pixels, Random};

/// Index into [`PALETTE`](retroui_app::Color::PALETTE).
pub type Color = u8;

/// White, the colour of an empty picture.
pub const WHITE: Color = 15;
/// Black, the colour to draw with at first.
pub const BLACK: Color = 0;

/// Longest side of a picture in a file. Graphics cards cannot show much larger ones.
const MAX_SIDE: usize = 2048;

/// A position in pixels. May be outside of the picture.
pub type Point = (i32, i32);

/// A grid of pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// Number of pixels in a row.
    pub width: i32,
    /// Number of rows.
    pub height: i32,
    /// One colour per pixel, row by row.
    pub pixels: Vec<Color>,
}

impl Picture {
    /// A white picture.
    #[must_use]
    pub fn new(width: i32, height: i32) -> Self {
        let count = usize::try_from(width * height).unwrap_or(0);

        Self {
            width,
            height,
            pixels: vec![WHITE; count],
        }
    }

    /// Position of a pixel in the list, or `None` outside of the picture.
    fn index(&self, (x, y): Point) -> Option<usize> {
        let inside = (0..self.width).contains(&x) && (0..self.height).contains(&y);

        inside
            .then(|| usize::try_from(y * self.width + x).ok())
            .flatten()
    }

    /// The colour of a pixel, or `None` outside of the picture.
    #[must_use]
    pub fn get(&self, point: Point) -> Option<Color> {
        self.index(point).map(|index| self.pixels[index])
    }

    /// Colours a pixel. Ignored outside of the picture.
    pub fn set(&mut self, point: Point, color: Color) {
        if let Some(index) = self.index(point) {
            self.pixels[index] = color;
        }
    }

    /// Calls `visit` for every pixel of a square brush that is moved along a line.
    pub fn stroke(
        &mut self,
        from: Point,
        to: Point,
        size: i32,
        mut visit: impl FnMut(&mut Self, Point),
    ) {
        for (x, y) in line(from, to) {
            for dy in 0..size {
                for dx in 0..size {
                    visit(self, (x + dx - size / 2, y + dy - size / 2));
                }
            }
        }
    }

    /// Draws a line.
    pub fn line(&mut self, from: Point, to: Point, size: i32, color: Color) {
        self.stroke(from, to, size, |picture, point| picture.set(point, color));
    }

    /// Where a part of a row is in the list, including both ends. Empty outside of the picture.
    fn range(&self, y: i32, from: i32, to: i32) -> Range<usize> {
        let (from, to) = (from.max(0), to.min(self.width - 1));

        match (self.index((from, y)), self.index((to, y))) {
            (Some(first), Some(last)) if first <= last => first..last + 1,
            _ => 0..0,
        }
    }

    /// The colours of a part of a row.
    fn span(&self, y: i32, from: i32, to: i32) -> &[Color] {
        &self.pixels[self.range(y, from, to)]
    }

    /// Colours a part of a row.
    fn row(&mut self, y: i32, from: i32, to: i32, color: Color) {
        let range = self.range(y, from, to);
        self.pixels[range].fill(color);
    }

    /// Draws a box between two opposite corners, filled if there is a colour for that.
    pub fn rectangle(
        &mut self,
        a: Point,
        b: Point,
        size: i32,
        color: Color,
        filling: Option<Color>,
    ) {
        let (left, right) = (a.0.min(b.0), a.0.max(b.0));
        let (top, bottom) = (a.1.min(b.1), a.1.max(b.1));

        if let Some(filling) = filling {
            for y in top..=bottom {
                self.row(y, left, right, filling);
            }
        }

        for (from, to) in [
            ((left, top), (right, top)),
            ((right, top), (right, bottom)),
            ((right, bottom), (left, bottom)),
            ((left, bottom), (left, top)),
        ] {
            self.line(from, to, size, color);
        }
    }

    /// Draws an ellipse that touches the box between two opposite corners.
    pub fn ellipse(&mut self, a: Point, b: Point, size: i32, color: Color, filling: Option<Color>) {
        let (left, right) = (a.0.min(b.0), a.0.max(b.0));
        let (top, bottom) = (a.1.min(b.1), a.1.max(b.1));
        let spans: Vec<_> = (top..=bottom)
            .map(|y| (y, ellipse_span((left, top), (right, bottom), y)))
            .collect();

        if let Some(filling) = filling {
            for (y, (from, to)) in &spans {
                self.row(*y, *from, *to, filling);
            }
        }

        // Connecting the ends of neighbouring rows leaves no gaps where the arc is flat.
        for pair in spans.windows(2) {
            let [(y0, (left0, right0)), (y1, (left1, right1))] = [pair[0], pair[1]];
            self.line((left0, y0), (left1, y1), size, color);
            self.line((right0, y0), (right1, y1), size, color);
        }

        for (y, (from, to)) in [spans.first(), spans.last()].into_iter().flatten() {
            self.line((*from, *y), (*to, *y), size, color);
        }
    }

    /// Fills the area of one colour around a point, row by row.
    pub fn fill(&mut self, start: Point, color: Color) {
        let Some(old) = self.get(start).filter(|old| *old != color) else {
            return;
        };

        let mut waiting = vec![start];
        while let Some((x, y)) = waiting.pop() {
            if self.get((x, y)) != Some(old) {
                continue;
            }

            let before = self.span(y, 0, x - 1);
            let behind = self.span(y, x, self.width - 1);
            let left = x - length(before.iter().rev().take_while(|c| **c == old));
            let right = x - 1 + length(behind.iter().take_while(|c| **c == old));
            self.row(y, left, right, color);

            for y in [y - 1, y + 1] {
                self.find_runs((left, right), y, old, &mut waiting);
            }
        }
    }

    /// Adds the first pixel of every run of `color` in a part of a row to `found`.
    fn find_runs(&self, (left, right): (i32, i32), y: i32, color: Color, found: &mut Vec<Point>) {
        let mut was_inside = false;

        for (x, pixel) in (left..).zip(self.span(y, left, right)) {
            let is_inside = *pixel == color;
            if is_inside && !was_inside {
                found.push((x, y));
            }
            was_inside = is_inside;
        }
    }

    /// Sprays a few random pixels within `radius` of a point.
    pub fn spray(&mut self, center: Point, radius: i32, color: Color, random: &mut Random) {
        let side = usize::try_from(2 * radius + 1).unwrap_or(1);
        let mut offset = || i32::try_from(random.below(side)).unwrap_or(0) - radius;

        for _ in 0..3 * radius {
            let (dx, dy) = (offset(), offset());
            if dx * dx + dy * dy <= radius * radius {
                self.set((center.0 + dx, center.1 + dy), color);
            }
        }
    }

    /// The picture as an image to draw.
    #[must_use]
    pub fn to_pixels(&self) -> Pixels {
        Pixels {
            width: usize::try_from(self.width).unwrap_or(0),
            indices: self.pixels.clone(),
        }
    }

    /// The picture as text: one line per row, one hexadecimal digit per pixel.
    #[must_use]
    pub fn encode(&self) -> String {
        let width = usize::try_from(self.width).unwrap_or(1).max(1);
        let mut text = String::with_capacity(self.pixels.len() + self.pixels.len() / width);

        for row in self.pixels.chunks(width) {
            text.extend(
                row.iter()
                    .filter_map(|c| char::from_digit(u32::from(*c), 16)),
            );
            text.push('\n');
        }

        text
    }

    /// Reads the text of [`Picture::encode`].
    ///
    /// # Errors
    /// If the rows have different lengths, or contain anything but hexadecimal digits.
    pub fn decode(text: &str) -> Result<Self, String> {
        let damaged = || "This is not a picture.".to_owned();
        let width = text.lines().next().map_or(0, str::len);
        let mut pixels = Vec::with_capacity(text.len());

        if width > MAX_SIDE || text.lines().count() > MAX_SIDE {
            return Err("The picture is too large.".into());
        }

        for row in text.lines() {
            if row.len() != width || width == 0 {
                return Err(damaged());
            }

            for digit in row.chars() {
                let color = digit.to_digit(16).ok_or_else(damaged)?;
                pixels.push(u8::try_from(color).map_err(|_| damaged())?);
            }
        }

        if pixels.is_empty() {
            return Err(damaged());
        }

        Ok(Self {
            width: i32::try_from(width).map_err(|_| damaged())?,
            height: i32::try_from(pixels.len() / width).map_err(|_| damaged())?,
            pixels,
        })
    }
}

/// The number of pixels in a part of a row.
fn length<'a>(pixels: impl Iterator<Item = &'a Color>) -> i32 {
    i32::try_from(pixels.count()).unwrap_or(0)
}

/// The pixels of a line by Bresenham's algorithm, including both ends.
fn line(from: Point, to: Point) -> impl Iterator<Item = Point> {
    let (dx, dy) = ((to.0 - from.0).abs(), -(to.1 - from.1).abs());
    let (sx, sy) = ((to.0 - from.0).signum(), (to.1 - from.1).signum());
    let mut error = dx + dy;
    let mut next = Some(from);

    std::iter::from_fn(move || {
        let point = next?;
        let twice = 2 * error;
        let mut following = point;

        if twice >= dy {
            error += dy;
            following.0 += sx;
        }

        if twice <= dx {
            error += dx;
            following.1 += sy;
        }

        next = (point != to).then_some(following);

        Some(point)
    })
}

/// First and last pixel of row `y` of the ellipse inside of the given box.
fn ellipse_span((left, top): Point, (right, bottom): Point, y: i32) -> (i32, i32) {
    let half = |from: i32, to: i32| f64::from(to - from) / 2.0;
    let (rx, ry) = (half(left, right), half(top, bottom));
    let dy = if ry > 0.0 {
        (f64::from(y - top) - ry) / (ry + 0.5)
    } else {
        0.0
    };
    let reach = rx * (1.0 - dy * dy).max(0.0).sqrt();

    #[expect(
        clippy::cast_possible_truncation,
        reason = "the result lies between left and right"
    )]
    let inset = (rx - reach).round() as i32;

    (left + inset, right - inset)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture from digits, where rows are separated by spaces.
    fn picture(rows: &str) -> Picture {
        Picture::decode(&rows.replace(' ', "\n")).unwrap()
    }

    /// Files survive, and damaged ones are refused.
    #[test]
    fn file_round_trip() {
        let mut original = Picture::new(7, 3);
        original.line((0, 0), (6, 2), 1, 9);

        assert_eq!(Picture::decode(&original.encode()), Ok(original));
        for damaged in ["", "\n", "ff\nf", "fg\nff", "f€\nff"] {
            assert!(Picture::decode(damaged).is_err(), "{damaged:?}");
        }
    }

    /// Lines reach both ends, also outside of the picture.
    #[test]
    fn lines() {
        let mut picture = Picture::new(4, 3);
        picture.line((3, 2), (0, 0), 1, 0);
        assert_eq!(picture.get((0, 0)), Some(0));
        assert_eq!(picture.get((3, 2)), Some(0));

        picture.line((-5, 1), (50, 1), 3, 4);
        assert!(picture.pixels.iter().all(|color| *color == 4));
    }

    /// Filling stops at other colours and does not leak through diagonals.
    #[test]
    fn filling() {
        let mut filled = picture("ff0f f0ff 0fff");
        filled.fill((0, 0), 9);
        assert_eq!(filled, picture("990f 90ff 0fff"));

        // Around corners, in all directions.
        let mut spiral = picture("fffff 0000f fff0f f000f fffff");
        spiral.fill((2, 2), 9);
        assert_eq!(spiral, picture("99999 00009 99909 90009 99999"));

        let before = filled.clone();
        filled.fill((0, 0), 9);
        filled.fill((-1, 0), 3);
        assert_eq!(filled, before);
    }

    /// Boxes and ellipses touch all sides of their box, whatever corner is first.
    #[test]
    fn shapes() {
        let mut shape = Picture::new(5, 4);
        shape.rectangle((4, 3), (0, 1), 1, 0, Some(9));
        assert_eq!(shape, picture("fffff 00000 09990 00000"));

        for (w, h) in [(9, 9), (20, 6), (3, 30), (1, 1), (8, 1)] {
            let mut shape = Picture::new(w, h);
            shape.ellipse((w - 1, h - 1), (0, 0), 1, 0, None);
            let column = |x| (0..h).any(|y| shape.get((x, y)) == Some(0));
            let row = |y| (0..w).any(|x| shape.get((x, y)) == Some(0));
            assert!(
                column(0) && column(w - 1) && row(0) && row(h - 1),
                "{w}x{h}"
            );
        }
    }

    /// Filling the inside of an ellipse does not leak out of it.
    #[test]
    fn ellipses_are_closed() {
        for (w, h) in [(40, 12), (12, 40), (25, 25)] {
            let mut shape = Picture::new(w, h);
            shape.ellipse((1, 1), (w - 2, h - 2), 1, 0, None);
            shape.fill((w / 2, h / 2), 9);
            assert_eq!(shape.get((0, 0)), Some(WHITE), "{w}x{h}");
        }
    }
}
