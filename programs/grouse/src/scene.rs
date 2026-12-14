//! The moor, in layers that move at different speeds.

use retroui_app::{Pixels, Pos2, TRANSPARENT};

use crate::{
    canvas::{Canvas, Shade},
    world::{Depth, HEIGHT, WIDTH},
};

/// The leaves of trees in light and shadow.
const LEAVES: [Shade; 2] = [Shade(2, 10, 4), Shade(2, 0, 6)];
/// Wood.
const WOOD: Shade = Shade(3, 0, 5);

/// Everything behind and between the birds.
pub struct Scene {
    /// The sky, which never moves.
    pub sky: Pixels,
    /// The other layers, in the order of [`Depth::ALL`]. The birds of a depth are in front of its layer.
    layers: [Pixels; 3],
}

impl Scene {
    /// Draws all layers.
    pub fn new() -> Self {
        Self {
            sky: sky(),
            layers: [hills(), meadow(), bank()],
        }
    }

    /// The layer behind the birds of this depth.
    pub const fn layer(&self, depth: Depth) -> &Pixels {
        &self.layers[depth.index()]
    }

    /// Whether something stands in front of the birds of this depth, at this point of the field.
    pub fn hides(&self, depth: Depth, point: Pos2, scroll: f32) -> bool {
        let nearer = Depth::ALL.into_iter().skip(depth.index() + 1);

        nearer.into_iter().any(|depth| {
            let layer = self.layer(depth);
            let (Some(x), Some(y)) = (
                whole(point.x + scroll * depth.speed()),
                whole(point.y).filter(|_| point.y < f32::from(HEIGHT)),
            ) else {
                return false;
            };

            x < layer.width && layer.indices[y * layer.width + x] != TRANSPARENT
        })
    }
}

/// The pixel at a place, unless that is negative.
fn whole(place: f32) -> Option<usize> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "places in the field are small, and checked not to be negative"
    )]
    let pixel = (place >= 0.0).then_some(place as usize);

    pixel
}

/// The sky with a sun and clouds.
fn sky() -> Pixels {
    let mut canvas = Canvas::new(WIDTH, HEIGHT);
    let bands = 17;
    for band in 0..bands {
        let top = f32::from(HEIGHT) * 0.7 / f32::from(bands);
        let shade = Shade(14, 15, band);
        let ends = [f32::from(band) * top, f32::from(band + 1) * top];
        canvas.area([0.0, ends[0]], [WIDTH.into(), ends[1]], shade);
    }
    let end = [f32::from(WIDTH), f32::from(HEIGHT)];
    canvas.area([0.0, end[1] * 0.7], end, Shade::plain(15));

    canvas.ellipse([470.0, 62.0], [27.0, 27.0], 0.0, Shade(11, 15, 5));
    for [x, y, size] in [[90.0, 60.0, 1.0], [300.0, 38.0, 0.7], [420.0, 112.0, 0.8]] {
        for [right, down, width] in [[-28.0, 5.0, 24.0], [0.0, -5.0, 28.0], [30.0, 4.0, 26.0]] {
            let center = [x + right * size, y + down * size];
            canvas.ellipse(
                [center[0], center[1] + 4.0],
                [width * size, 13.0 * size],
                0.0,
                Shade(7, 15, 8),
            );
            canvas.ellipse(center, [width * size, 13.0 * size], 0.0, Shade::plain(15));
        }
    }

    canvas.finish()
}

/// The height of a ridge at a place, which is a sum of waves.
fn ridge(x: u16, base: f32, height: f32, length: f32) -> f32 {
    let place = f32::from(x) / length;

    base - height * ((place).sin() + 0.5 * (2.3 * place + 1.0).sin() + 0.2 * (6.1 * place).sin())
}

/// An empty layer for this depth.
fn layer(depth: Depth) -> Canvas {
    Canvas::new(depth.width(), HEIGHT)
}

/// Hills with heather, far away.
fn hills() -> Pixels {
    let depth = Depth::Far;
    let mut canvas = layer(depth);
    for x in 0..depth.width() {
        let back = ridge(x, 205.0, 22.0, 95.0);
        canvas.column(x, back, HEIGHT.into(), Shade(7, 6, 7));
        let front = ridge(x + 400, 228.0, 13.0, 60.0);
        canvas.column(x, front, front + 8.0, Shade(5, 7, 8));
        canvas.column(x, front + 8.0, HEIGHT.into(), Shade(5, 8, 8));
    }

    // Stones in a circle.
    for index in 0..6_u8 {
        let x = 520.0 + 13.0 * f32::from(index);
        let height = if index % 2 == 0 { 17.0 } else { 13.0 };
        canvas.area([x, 222.0 - height], [x + 6.0, 224.0], Shade(8, 7, 5));
    }

    canvas.finish()
}

/// A meadow with a mill and firs.
fn meadow() -> Pixels {
    let depth = Depth::Middle;
    let mut canvas = layer(depth);
    mill(&mut canvas, [660.0, 246.0]);
    for (x, size) in [
        (60.0, 1.0),
        (95.0, 0.75),
        (330.0, 0.9),
        (365.0, 1.1),
        (402.0, 0.8),
    ] {
        fir(&mut canvas, [x, 262.0], size);
    }
    for (x, size) in [(850.0, 1.1), (888.0, 0.8), (985.0, 1.0)] {
        fir(&mut canvas, [x, 262.0], size);
    }
    for x in 0..depth.width() {
        let top = ridge(x, 258.0, 9.0, 80.0);
        canvas.column(x, top, top + 14.0, Shade(2, 10, 7));
        canvas.column(x, top + 14.0, top + 34.0, Shade(2, 10, 4));
        canvas.column(x, top + 34.0, HEIGHT.into(), Shade(2, 3, 6));
    }

    canvas.finish()
}

/// A fir with its foot at this place.
fn fir(canvas: &mut Canvas, [x, y]: [f32; 2], size: f32) {
    canvas.area([x - 3.0 * size, y - 20.0 * size], [x + 3.0 * size, y], WOOD);
    for level in 0..4_u8 {
        let up = f32::from(level);
        let tip = y - (52.0 + 18.0 * up) * size;
        let (bottom, half) = (tip + 40.0 * size, (24.0 - 4.0 * up) * size);
        canvas.spike([x, tip], bottom, half, LEAVES[1]);
        canvas.spike(
            [x - 2.0 * size, tip],
            bottom - 5.0 * size,
            half * 0.7,
            LEAVES[0],
        );
    }
}

/// A windmill with its foot at this place.
fn mill(canvas: &mut Canvas, [x, y]: [f32; 2]) {
    for row in 0..70_u8 {
        let up = f32::from(row);
        let half = 22.0 - up * 0.14;
        let ends = [[x - half, y - up], [x + half, y - up + 1.0]];
        canvas.area(ends[0], ends[1], Shade(15, 7, 5));
        canvas.area([x + half * 0.4, ends[0][1]], ends[1], Shade(7, 8, 6));
    }
    canvas.spike([x, y - 92.0], y - 69.0, 17.0, Shade(1, 9, 4));
    canvas.area([x - 5.0, y - 18.0], [x + 5.0, y], WOOD);
    canvas.area([x - 4.0, y - 48.0], [x + 4.0, y - 38.0], Shade::plain(8));
    for angle in [0.5_f32, 2.07] {
        canvas.ellipse([x, y - 70.0], [46.0, 4.0], angle, WOOD);
        canvas.ellipse([x, y - 70.0], [43.0, 2.0], angle, Shade(15, 7, 8));
    }
}

/// The bank in front, with a tree and a sign.
fn bank() -> Pixels {
    let depth = Depth::Near;
    let mut canvas = layer(depth);
    tree(&mut canvas, [250.0, 340.0]);
    tree(&mut canvas, [1010.0, 345.0]);

    canvas.area([676.0, 262.0], [683.0, 340.0], WOOD);
    canvas.area([646.0, 258.0], [714.0, 284.0], Shade::plain(0));
    canvas.area([648.0, 260.0], [712.0, 282.0], Shade(3, 7, 5));

    for x in 0..depth.width() {
        let top = ridge(x, 318.0, 7.0, 70.0);
        // Blades of grass.
        let blade = f32::from(x * 7 % 11) * 0.9;
        canvas.column(x, top - blade, HEIGHT.into(), Shade(2, 0, 5));
        canvas.column(x, top + 10.0, HEIGHT.into(), Shade(2, 0, 9));
    }

    canvas.finish()
}

/// A tree with its foot at this place.
fn tree(canvas: &mut Canvas, [x, y]: [f32; 2]) {
    canvas.area([x - 10.0, y - 150.0], [x + 10.0, y], WOOD);
    canvas.area([x - 10.0, y - 150.0], [x - 4.0, y], Shade(3, 7, 3));
    canvas.ellipse([x + 24.0, y - 128.0], [26.0, 5.0], -0.6, WOOD);
    let crown = [
        [-38.0, -165.0],
        [36.0, -160.0],
        [0.0, -190.0],
        [-14.0, -148.0],
        [18.0, -205.0],
    ];
    for (shade, shift) in [(LEAVES[1], 0.0), (LEAVES[0], -7.0)] {
        for [right, up] in crown {
            let center = [x + right + shift, y + up + shift];
            let radii = [36.0 + shift, 27.0 + shift];
            canvas.ellipse(center, radii, 0.0, shade);
        }
    }
}
