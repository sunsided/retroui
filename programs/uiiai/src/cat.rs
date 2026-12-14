//! Draws the cat from any side.
//!
//! It consists of ellipsoids. X points to the right side of the cat, Y up and Z to where it looks,
//! with the floor below its centre as origin.

use std::{f32::consts::PI, ops::Range};

use retroui_app::{Pixels, TRANSPARENT};

/// Width and height of the image in pixels.
pub const SIZE: u16 = 160;
/// Where the floor is in the image.
const FLOOR: f32 = 152.0;
/// Size of a pixel in the units of the cat.
const PIXEL: f32 = 0.53;
/// The light comes from the top left of the viewer. X, Y and Z of the direction to it.
const LIGHT: [f32; 3] = [-0.45, 0.7, 0.55];
/// How much further back something has to be for an outline in front of it.
const EDGE: f32 = 7.0;

/// The colours in light and shadow, as indices into the palette.
type Colors = [u8; 2];
/// Most of the fur.
const GRAY: Colors = [7, 8];
/// Chest, belly and paws.
const WHITE: Colors = [15, 7];
/// The stripes.
const DARK: Colors = [8, 0];
/// Nose and ears.
const PINK: Colors = [13, 5];
/// The eyes.
const GREEN: Colors = [10, 2];
/// The pupils.
const BLACK: Colors = [0, 0];

/// Where a part has stripes.
#[derive(Clone, Copy, PartialEq)]
enum Stripes {
    /// Nowhere.
    None,
    /// Across the back.
    Back,
    /// On the forehead.
    Forehead,
}

/// An ellipsoid.
struct Part {
    /// Its centre.
    center: [f32; 3],
    /// Half of its width, height and depth.
    radii: [f32; 3],
    /// Its colours.
    colors: Colors,
    /// Its stripes.
    stripes: Stripes,
}

impl Part {
    /// A part without stripes.
    const fn new(center: [f32; 3], radii: [f32; 3], colors: Colors) -> Self {
        Self {
            center,
            radii,
            colors,
            stripes: Stripes::None,
        }
    }

    /// The same with stripes.
    const fn striped(self, stripes: Stripes) -> Self {
        Self { stripes, ..self }
    }

    /// Whether there is a stripe at this point of the surface.
    fn is_dark(&self, [x, y, z]: [f32; 3]) -> bool {
        match self.stripes {
            Stripes::None => false,
            Stripes::Back => y > 35.0 && (z + 60.0) % 9.0 < 3.0,
            Stripes::Forehead => {
                y > 57.0 && z > 12.0 && x.abs() < 9.0 && (x.abs() + 1.2) % 4.5 < 1.7
            }
        }
    }
}

/// The whole cat.
fn parts() -> Vec<Part> {
    let mut parts = vec![
        // The body, with belly and chest.
        Part::new([0.0, 31.0, -6.0], [13.0, 13.0, 22.0], GRAY).striped(Stripes::Back),
        Part::new([0.0, 27.0, -4.0], [11.0, 11.0, 20.0], WHITE),
        Part::new([0.0, 36.0, 13.0], [10.0, 11.0, 9.0], GRAY),
        Part::new([0.0, 32.0, 15.0], [8.5, 10.0, 8.5], WHITE),
        // The head, with muzzle and nose.
        Part::new([0.0, 52.0, 21.0], [15.5, 13.5, 13.0], GRAY).striped(Stripes::Forehead),
        Part::new([0.0, 47.0, 28.0], [8.0, 6.5, 7.5], WHITE),
        Part::new([0.0, 49.5, 35.3], [1.8, 1.3, 1.2], PINK),
    ];

    for side in [-1.0, 1.0] {
        parts.extend(legs(side));
        parts.extend(eye(side));
        parts.extend(ear(side));
    }
    parts.extend(tail());

    parts
}

/// The legs of one side, which is -1 or 1.
fn legs(side: f32) -> [Part; 5] {
    [
        Part::new([side * 7.0, 12.0, 12.0], [4.0, 13.0, 4.2], WHITE),
        Part::new([side * 7.0, 2.6, 14.0], [4.6, 2.8, 6.0], WHITE),
        Part::new([side * 8.0, 20.0, -17.0], [5.5, 9.0, 8.0], GRAY),
        Part::new([side * 7.5, 12.0, -17.0], [4.2, 13.0, 4.5], WHITE),
        Part::new([side * 7.5, 2.6, -15.0], [4.6, 2.8, 6.0], WHITE),
    ]
}

/// An eye with its pupil.
fn eye(side: f32) -> [Part; 2] {
    [
        Part::new([side * 6.6, 54.5, 31.2], [3.6, 3.9, 3.0], GREEN),
        Part::new([side * 6.6, 54.5, 33.4], [1.5, 3.0, 1.6], BLACK),
    ]
}

/// An ear, which is a stack of parts that get smaller.
fn ear(side: f32) -> impl Iterator<Item = Part> {
    (0_u8..6).flat_map(move |index| {
        let up = f32::from(index) / 5.0;
        let width = 5.8 * (1.0 - up) + 0.9;
        let x = side * (9.5 + 2.0 * up);
        let outer = [width, 3.0, 2.6 * (1.0 - up) + 0.8];
        let inner = [width * 0.55, 2.4, 1.6 * (1.0 - up) + 0.7];
        let inside = Part::new([x, 61.0 + 11.0 * up, 22.0], inner, PINK);

        [
            Some(Part::new([x, 61.0 + 12.0 * up, 20.0], outer, GRAY)),
            (index < 5).then_some(inside),
        ]
        .into_iter()
        .flatten()
    })
}

/// The tail with its rings.
fn tail() -> impl Iterator<Item = Part> {
    (0_u8..14).map(|index| {
        let up = f32::from(index) / 13.0;
        let center = [
            4.0 * (5.0 * up).sin(),
            34.0 + 33.0 * up,
            -27.0 - 9.0 * (2.6 * up).sin(),
        ];
        let colors = if index % 4 < 3 { GRAY } else { DARK };

        Part::new(center, [3.6, 4.0, 3.6], colors)
    })
}

/// The cat after a part of a full turn, from 0 to 1. At first it looks at the viewer.
pub fn view(turn: f32) -> Pixels {
    let mut canvas = Canvas::new(turn);
    for part in parts() {
        canvas.draw(&part);
    }

    canvas.finish()
}

/// The image while it is drawn.
struct Canvas {
    /// Sine and cosine of the angle of the cat.
    turn: (f32, f32),
    /// The colours.
    indices: Vec<u8>,
    /// How close to the viewer each pixel is.
    depths: Vec<f32>,
}

impl Canvas {
    /// An empty one for this part of a full turn.
    fn new(turn: f32) -> Self {
        let count = usize::from(SIZE) * usize::from(SIZE);

        Self {
            turn: (2.0 * PI * turn).sin_cos(),
            indices: vec![TRANSPARENT; count],
            depths: vec![f32::NEG_INFINITY; count],
        }
    }

    /// Draws a part where nothing is in front of it.
    fn draw(&mut self, part: &Part) {
        let (sine, cosine) = self.turn;
        let ([x, y, z], [width, height, depth]) = (part.center, part.radii);
        let middle = cosine * x - sine * z;
        let half = (cosine * width).hypot(sine * depth);
        let columns = pixels(f32::from(SIZE) / 2.0 + middle / PIXEL, half / PIXEL);

        for row in pixels(FLOOR - y / PIXEL, height / PIXEL) {
            for column in columns.clone() {
                let right = (f32::from(column) + 0.5 - f32::from(SIZE) / 2.0) * PIXEL;
                let up = (FLOOR - f32::from(row) - 0.5) * PIXEL;
                let Some((near, point)) = self.hit(part, right, up) else {
                    continue;
                };

                let index = index(column, row);
                if near > self.depths[index] {
                    self.depths[index] = near;
                    let is_odd = (column + row) % 2 == 1;
                    self.indices[index] = self.color(part, point, is_odd);
                }
            }
        }
    }

    /// Where the viewer sees a part at this place: how close that is, and the point of the cat.
    fn hit(&self, part: &Part, right: f32, up: f32) -> Option<(f32, [f32; 3])> {
        let (sine, cosine) = self.turn;
        let ([x, y, z], [width, height, depth]) = (part.center, part.radii);
        // The line of sight, where the part is a ball with a radius of 1.
        let way = [sine / width, cosine / depth];
        let start = [(cosine * right - x) / width, (-sine * right - z) / depth];
        let level = (up - y) / height;

        let square = way[0] * way[0] + way[1] * way[1];
        let half = way[0] * start[0] + way[1] * start[1];
        let rest = start[0] * start[0] + start[1] * start[1] + level * level - 1.0;
        let root = half * half - square * rest;
        if root < 0.0 {
            return None;
        }

        let near = (root.sqrt() - half) / square;
        let point = [
            cosine * right + sine * near,
            up,
            cosine * near - sine * right,
        ];

        Some((near, point))
    }

    /// The colour of a point. Between light and shadow, odd and even pixels differ.
    fn color(&self, part: &Part, point: [f32; 3], is_odd: bool) -> u8 {
        let (sine, cosine) = self.turn;
        let [x, y, z] = [0, 1, 2]
            .map(|axis| (point[axis] - part.center[axis]) / (part.radii[axis] * part.radii[axis]));
        let length = (x * x + y * y + z * z).sqrt();
        let (right, near) = (cosine * x - sine * z, sine * x + cosine * z);
        let light = (LIGHT[0] * right + LIGHT[1] * y + LIGHT[2] * near) / length;

        let limit = if is_odd { 0.28 } else { 0.12 };
        let [bright, dark] = if part.is_dark(point) {
            DARK
        } else {
            part.colors
        };

        if light > limit { bright } else { dark }
    }

    /// Adds the outlines.
    fn finish(self) -> Pixels {
        let is_edge = |column: u16, row: u16| {
            let depth = self.depths[index(column, row)];
            let neighbours = [
                (column.wrapping_sub(1), row),
                (column + 1, row),
                (column, row.wrapping_sub(1)),
                (column, row + 1),
            ];
            // What was not drawn is infinitely far away.
            neighbours.into_iter().any(|(column, row)| {
                column >= SIZE || row >= SIZE || self.depths[index(column, row)] > depth + EDGE || {
                    self.depths[index(column, row)] == f32::NEG_INFINITY
                }
            })
        };

        let places = (0..SIZE).flat_map(|row| (0..SIZE).map(move |column| (column, row)));
        let indices = places.zip(&self.indices).map(|((column, row), color)| {
            if *color != TRANSPARENT && is_edge(column, row) {
                0
            } else {
                *color
            }
        });

        Pixels {
            width: SIZE.into(),
            indices: indices.collect(),
        }
    }
}

/// Where a pixel is in the image.
fn index(column: u16, row: u16) -> usize {
    usize::from(row) * usize::from(SIZE) + usize::from(column)
}

/// All pixels of the image that are at most `radius` away from `middle`.
fn pixels(middle: f32, radius: f32) -> Range<u16> {
    let limit = |value: f32| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the result is between 0 and the size"
        )]
        let pixel = value.clamp(0.0, SIZE.into()) as u16;

        pixel
    };

    limit((middle - radius).floor())..limit((middle + radius).ceil())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cat fits into the image from all sides, and its face is only in front.
    #[test]
    fn views() {
        for turn in [0.0, 0.125, 0.25, 0.5, 0.75] {
            let image = view(turn);
            let size = usize::from(SIZE);
            assert_eq!((image.width, image.height()), (size, size));

            let is_at_border = |place: usize| {
                let (column, row) = (place % size, place / size);
                column == 0 || row == 0 || column == size - 1 || row == size - 1
            };
            let drawn = image.indices.iter().enumerate();
            let mut drawn = drawn.filter(|(_, color)| **color != TRANSPARENT);
            assert!(!drawn.any(|(place, _)| is_at_border(place)), "{turn}");

            let eyes = image.indices.iter().filter(|color| **color == GREEN[0]);
            // One eye can be seen from the side, and none from behind.
            assert_eq!(eyes.count() > 0, (turn - 0.5).abs() > 0.1, "{turn}");
        }
    }
}
