//! Draws the marble as a beach ball that turns while it rolls.
//!
//! Each pixel of the disc is a point on a sphere. The point is turned back by the angle of the
//! ball, and its angle around the axis of the ball gives the section of the ball and so its colour.
//! Light from the top left makes the colour lighter or darker, with a pattern of two colours.

use std::f32::consts::TAU;

use retroui_app::{Pixels, TRANSPARENT};

/// Width and height of the images, in pixels.
pub const SIZE: u16 = 72;
/// Number of images for one full turn.
pub const FRAMES: u8 = 48;

/// The order in which the pixels of a square of 4 by 4 change from the dark to the light colour.
const PATTERN: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
/// The sections around the axis, each as a dark and a light colour of the palette.
const SECTIONS: [(u8, u8); 6] = [(1, 9), (7, 15), (4, 12), (3, 11), (7, 15), (2, 10)];
/// The caps at both ends of the axis.
const CAP: (u8, u8) = (7, 15);
/// The part of the axis direction at which the caps begin.
const CAP_START: f32 = 0.88;
/// The angle between the axis and the horizontal, in radians. It shows more of the ball.
const TILT: f32 = 0.45;
/// The direction to the light: left, up and towards the eye. Its length is 1.
const LIGHT: [f32; 3] = [-0.49, -0.59, 0.64];

/// The image of the ball, turned by `frame` out of [`FRAMES`] parts of a full turn.
pub fn draw(frame: u8) -> Pixels {
    let angle = f32::from(frame) / f32::from(FRAMES) * TAU;
    let radius = f32::from(SIZE) / 2.0;
    let mut indices = Vec::with_capacity(usize::from(SIZE) * usize::from(SIZE));
    for y in 0..SIZE {
        for x in 0..SIZE {
            let right = (f32::from(x) + 0.5 - radius) / radius;
            let down = (f32::from(y) + 0.5 - radius) / radius;
            indices.push(pixel(x, y, [right, down], angle));
        }
    }

    Pixels {
        width: SIZE.into(),
        indices,
    }
}

/// The colour of a pixel at a place on the disc, from -1 to 1 in both directions.
fn pixel(x: u16, y: u16, [right, down]: [f32; 2], angle: f32) -> u8 {
    let rest = 1.0 - right * right - down * down;
    if rest < 0.0 {
        return TRANSPARENT;
    }

    let normal = [right, down, rest.sqrt()];
    let (dark, light) = surface(normal, angle);
    let lit: f32 = normal.iter().zip(LIGHT).map(|(a, b)| a * b).sum();
    let brightness = (0.35 + 0.85 * lit.max(0.0)).min(1.0);
    if lit > 0.96 {
        return 15;
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the brightness is from 0 to 1, so the count is from 0 to 16"
    )]
    let count = (brightness * 16.0).round() as u8;
    let order = PATTERN[usize::from(y % 4)][usize::from(x % 4)];

    if order < count { light } else { dark }
}

/// The dark and the light colour of the ball where its surface faces `normal`.
fn surface(normal: [f32; 3], angle: f32) -> (u8, u8) {
    let [x, y, z] = normal;
    let (sine, cosine) = TILT.sin_cos();
    let along = x * cosine + y * sine;
    let across = y * cosine - x * sine;
    if along.abs() > CAP_START {
        return CAP;
    }

    // The ball turns around its axis. The side that faces the eye moves up as the ball rolls away.
    let around = z.atan2(across) - angle;
    let section = (around.rem_euclid(TAU) / TAU * 6.0).floor();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the section is from 0 to 6, and 6 wraps to 0 below"
    )]
    let index = section as usize % SECTIONS.len();

    SECTIONS[index]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every image is square, has a transparent corner and colours in the middle.
    #[test]
    fn every_frame_is_a_ball() {
        for frame in 0..FRAMES {
            let pixels = draw(frame);
            let middle = usize::from(SIZE / 2) * usize::from(SIZE + 1);

            assert_eq!(pixels.indices.len(), usize::from(SIZE) * usize::from(SIZE));
            assert_eq!(pixels.indices[0], TRANSPARENT);
            assert_ne!(pixels.indices[middle], TRANSPARENT);
        }
    }

    /// The ball looks different after part of a turn, so the eye sees it turn.
    #[test]
    fn the_ball_turns() {
        assert_ne!(draw(0), draw(FRAMES / 12));
    }
}
