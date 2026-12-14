//! Draws the birds.

use retroui_app::Pixels;

use crate::canvas::{Canvas, Shade};

/// The plumage.
const BROWN: Shade = Shade(1, 3, 8);
/// The wings and the tail.
const DARK: Shade = Shade(1, 0, 6);
/// The feathers of the belly.
const PALE: Shade = Shade(3, 7, 9);

/// What a bird looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pose {
    /// With the wings above the body.
    Up,
    /// With the wings at its side.
    Level,
    /// With the wings below the body.
    Down,
    /// Hit, and on its back.
    Hit,
}

/// Draws a bird that flies to the right, or to the left. `size` is the length of the square image.
pub fn draw(size: u16, pose: Pose, to_left: bool) -> Pixels {
    let mut canvas = Canvas::new(size, size);
    let unit = f32::from(size) / 32.0;
    let mut part = |[x, y]: [f32; 2], [width, height]: [f32; 2], angle: f32, shade: Shade| {
        canvas.ellipse(
            [x * unit, y * unit],
            [width * unit, height * unit],
            angle,
            shade,
        );
    };

    part([5.5, 15.5], [5.0, 2.6], 0.5, DARK);
    part([11.0, 24.5], [1.4, 2.6], 0.5, Shade::plain(11));
    part([14.0, 18.5], [8.8, 6.2], -0.15, BROWN);
    part([14.5, 21.0], [6.5, 3.4], -0.15, PALE);
    part([20.0, 15.0], [4.2, 4.6], 0.6, BROWN);
    part([29.0, 13.4], [2.8, 1.6], 0.2, Shade::plain(11));
    part([23.0, 7.6], [3.2, 1.8], 0.2, Shade::plain(9));
    part([23.4, 12.0], [5.0, 4.8], 0.0, BROWN);
    if pose == Pose::Hit {
        part([25.0, 11.4], [2.2, 0.8], 0.7, Shade::plain(0));
        part([25.0, 11.4], [2.2, 0.8], -0.7, Shade::plain(0));
    } else {
        part([24.8, 11.2], [2.3, 2.5], 0.0, Shade::plain(15));
        part([25.6, 11.5], [1.0, 1.3], 0.0, Shade::plain(0));
    }
    let (center, radii, angle) = match pose {
        Pose::Up | Pose::Hit => ([11.0, 9.5], [8.6, 3.7], 1.2),
        Pose::Level => ([11.5, 17.0], [7.5, 3.4], 0.15),
        Pose::Down => ([11.5, 24.0], [7.2, 3.6], -1.1),
    };
    part(center, radii, angle, DARK);

    if size > 28 {
        canvas.outline();
    }
    let mut pixels = canvas.finish();
    if pose == Pose::Hit {
        // Both ways at once would only turn it around.
        pixels.indices.reverse();
    }
    if to_left != (pose == Pose::Hit) {
        for row in pixels.indices.chunks_mut(size.into()) {
            row.reverse();
        }
    }

    pixels
}
