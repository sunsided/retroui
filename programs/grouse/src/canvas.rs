//! Draws shapes into an image with the 16 colours of the palette.

use std::ops::Range;

use retroui_app::{Pixels, TRANSPARENT};

/// The order in which the pixels of a square of 4 by 4 change from one colour to the other.
const PATTERN: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// Two colours, as indices into the palette, and how many of 16 pixels have the second one.
#[derive(Clone, Copy)]
pub struct Shade(pub u8, pub u8, pub u8);

impl Shade {
    /// A single colour.
    pub const fn plain(color: u8) -> Self {
        Self(color, color, 0)
    }

    /// The colour of a pixel.
    fn at(self, x: u16, y: u16) -> u8 {
        let Self(first, second, count) = self;
        let order = PATTERN[usize::from(y % 4)][usize::from(x % 4)];

        if order < count { second } else { first }
    }
}

/// An image while it is drawn.
pub struct Canvas {
    /// Number of pixels in a row.
    width: u16,
    /// Number of rows.
    height: u16,
    /// The colours.
    indices: Vec<u8>,
}

impl Canvas {
    /// A transparent image.
    pub fn new(width: u16, height: u16) -> Self {
        Self {
            width,
            height,
            indices: vec![TRANSPARENT; usize::from(width) * usize::from(height)],
        }
    }

    /// Where a pixel is.
    fn index(&self, x: u16, y: u16) -> usize {
        usize::from(y) * usize::from(self.width) + usize::from(x)
    }

    /// Fills a part of a column, from the row `top` on.
    pub fn column(&mut self, x: u16, top: f32, bottom: f32, shade: Shade) {
        for y in span(top, bottom, self.height) {
            let index = self.index(x, y);
            self.indices[index] = shade.at(x, y);
        }
    }

    /// Fills a rectangle between two corners.
    pub fn area(&mut self, [left, top]: [f32; 2], [right, bottom]: [f32; 2], shade: Shade) {
        for x in span(left, right, self.width) {
            self.column(x, top, bottom, shade);
        }
    }

    /// Fills an ellipse that is turned clockwise by an angle.
    pub fn ellipse(&mut self, center: [f32; 2], radii: [f32; 2], angle: f32, shade: Shade) {
        let (sine, cosine) = angle.sin_cos();
        let [half, tall] = [
            (radii[0] * cosine).hypot(radii[1] * sine),
            (radii[0] * sine).hypot(radii[1] * cosine),
        ];

        for y in span(center[1] - tall, center[1] + tall, self.height) {
            for x in span(center[0] - half, center[0] + half, self.width) {
                let right = f32::from(x) + 0.5 - center[0];
                let down = f32::from(y) + 0.5 - center[1];
                let along = (right * cosine + down * sine) / radii[0];
                let across = (down * cosine - right * sine) / radii[1];
                if along * along + across * across <= 1.0 {
                    let index = self.index(x, y);
                    self.indices[index] = shade.at(x, y);
                }
            }
        }
    }

    /// Fills a triangle with a vertical axis: its tip, and the middle of its base.
    pub fn spike(&mut self, tip: [f32; 2], bottom: f32, half: f32, shade: Shade) {
        for y in span(tip[1], bottom, self.height) {
            let part = (f32::from(y) + 0.5 - tip[1]) / (bottom - tip[1]);
            for x in span(tip[0] - half * part, tip[0] + half * part, self.width) {
                let index = self.index(x, y);
                self.indices[index] = shade.at(x, y);
            }
        }
    }

    /// Gives everything that was drawn a black outline.
    pub fn outline(&mut self) {
        let (width, height) = (usize::from(self.width), usize::from(self.height));
        let old = self.indices.clone();
        let is_empty =
            |x: usize, y: usize| x >= width || y >= height || old[y * width + x] == TRANSPARENT;

        for (index, color) in self.indices.iter_mut().enumerate() {
            let (x, y) = (index % width, index / width);
            let is_edge = is_empty(x.wrapping_sub(1), y)
                || is_empty(x + 1, y)
                || is_empty(x, y.wrapping_sub(1))
                || is_empty(x, y + 1);
            if *color != TRANSPARENT && is_edge {
                *color = 0;
            }
        }
    }

    /// The finished image.
    pub fn finish(self) -> Pixels {
        Pixels {
            width: self.width.into(),
            indices: self.indices,
        }
    }
}

/// All pixels whose centres are between two places, out of `count` ones.
fn span(from: f32, to: f32, count: u16) -> Range<u16> {
    let limit = |value: f32| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the result is between 0 and the number of pixels"
        )]
        let pixel = value.round().clamp(0.0, count.into()) as u16;

        pixel
    };

    limit(from)..limit(to)
}
