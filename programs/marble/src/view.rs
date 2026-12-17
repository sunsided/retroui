//! Draws the road and the marble in false 3D.
//!
//! Nothing here is real 3D. Each row of tiles is a flat quad. A row further away is smaller, and
//! it is nearer to the horizon. Two sine waves bend the road to the side and lift it up and down.
//! Walls go from the edges of the tiles down to the bottom of the field, so the road looks
//! solid. The marble is a beach ball that turns as it rolls.
//! Everything is drawn from the back to the front.

use retroui_app::{Color, Pos2, Rect, Ui, Vec2, pos2, vec2};

use crate::{
    ball,
    world::{AHEAD, LANES, World, whole},
};

/// Width of the field in pixels.
pub const WIDTH: u16 = 480;
/// Height of the field in pixels.
pub const HEIGHT: u16 = 360;

/// Pixels of one unit at a distance of one unit from the eye.
const FOCAL: f32 = 230.0;
/// Rows of the horizon from the top of the field, in pixels.
const HORIZON: f32 = 150.0;
/// How much the road curls up with the distance, in units for each square unit of distance.
/// The rise on the screen grows with the distance, so far rows climb towards the sky.
const CURL: f32 = 0.0095;
/// Rows between the eye and the marble.
const BEHIND: f32 = 2.6;
/// Height of the eye above the road below the marble.
const EYE: f32 = 1.5;
/// Nearest distance from the eye that is drawn. Nearer points would grow too large.
const NEAR: f32 = 0.4;
/// Radius of the marble, in units. [`ball::SIZE`] is its width in pixels at the distance of the marble.
const RADIUS: f32 = 0.4;
/// How far the beach ball turns for each row, in radians. It is less than a real ball turns, so
/// that the eye can follow it at high speed.
const SPIN: f32 = 1.5;
/// Bands of the sky.
const BANDS: u8 = 24;

/// Colour of the sky at the top.
const SKY_TOP: [u8; 3] = [0x1c, 0x1d, 0x4f];
/// Colour of the sky at the horizon, which is also the colour of the fog.
const SKY_HAZE: [u8; 3] = [0xf3, 0xb6, 0x8a];
/// Colour of the deep below the road.
const DEEP: [u8; 3] = [0x5b, 0x3d, 0x86];
/// The two colours of the tiles.
const TILES: [[u8; 3]; 2] = [[0xf4, 0xe8, 0xcb], [0xe0, 0x93, 0x3e]];
/// Colour of the walls that face the eye.
const FRONT: [u8; 3] = [0x9a, 0x50, 0x22];
/// Colour of the walls at the sides.
const SIDE: [u8; 3] = [0x62, 0x2e, 0x16];

/// The eye of the player, in units of the road.
#[derive(Clone, Copy)]
struct Eye {
    /// Distance along the road.
    z: f32,
    /// Place to the side.
    x: f32,
    /// Height.
    y: f32,
    /// The top left corner of the field on the screen.
    corner: Pos2,
}

impl Eye {
    /// The eye behind and above the marble.
    fn new(world: &World, corner: Pos2) -> Self {
        Self {
            z: world.distance - BEHIND,
            x: bend(world.distance),
            y: hill(world.distance) + EYE,
            corner,
        }
    }

    /// Pixels of one unit at a distance along the road.
    fn scale(self, z: f32) -> f32 {
        FOCAL / (z - self.z).max(NEAR)
    }

    /// Where a point appears on the screen. `x` is the place across the middle of the road.
    fn project(self, x: f32, y: f32, z: f32) -> Pos2 {
        let scale = self.scale(z);
        let middle = f32::from(WIDTH) / 2.0;
        let curl = CURL * (z - self.z).powi(2);

        self.corner
            + vec2(
                middle + (bend(z) + x - self.x) * scale,
                HORIZON + (self.y - y - curl) * scale,
            )
    }

    /// Where a point on the road appears on the screen.
    fn on_road(self, x: f32, z: f32) -> Pos2 {
        self.project(x, hill(z), z)
    }

    /// The part of the fog in front of a distance, from 0 to 1.
    fn fog(self, z: f32) -> f32 {
        let far = f32::from(u8::try_from(AHEAD).unwrap_or(u8::MAX)) - BEHIND;

        ((z - self.z) / far).clamp(0.0, 1.0).powf(1.6)
    }
}

/// How far the road bends to the side at a distance.
fn bend(z: f32) -> f32 {
    2.6 * (z / 23.0).sin() + 1.0 * (z / 8.7).sin()
}

/// How high the road is at a distance.
fn hill(z: f32) -> f32 {
    1.5 * (z / 29.0).sin() + 0.45 * (z / 10.3).sin()
}

/// A colour between two colours. `part` is from 0 for the first to 1 for the second.
fn mix(from: [u8; 3], to: [u8; 3], part: f32) -> Color {
    let channel = |index: usize| {
        let value = f32::from(from[index]) + (f32::from(to[index]) - f32::from(from[index])) * part;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the value is clamped to the range of u8"
        )]
        let value = value.round().clamp(0.0, 255.0) as u8;

        value
    };

    Color::rgb(channel(0), channel(1), channel(2))
}

/// A colour in the fog of a distance.
fn fogged(eye: Eye, z: f32, color: [u8; 3]) -> Color {
    mix(color, SKY_HAZE, eye.fog(z))
}

/// Draws the sky, the road and the marble into the field.
pub fn paint(ui: &mut Ui, field: Rect, world: &World) {
    paint_sky(ui, field);

    let eye = Eye::new(world, field.min);
    let (marble_row, _) = world.below();
    let first = whole(eye.z + NEAR);
    let last = first + i64::try_from(AHEAD).unwrap_or(0);
    for row in (first..=last).rev() {
        paint_row(ui, field, world, eye, row);
        if row == marble_row {
            paint_marble(ui, world, eye);
        }
    }
}

/// Draws the sky from the top to the horizon, and the deep below it.
fn paint_sky(ui: &mut Ui, field: Rect) {
    let haze = HORIZON + 30.0;
    for band in 0..BANDS {
        let part = f32::from(band) / f32::from(BANDS);
        let top = field.top() + haze * part;
        let rect = Rect::from_min_max(pos2(field.left(), top), pos2(field.right(), top + haze));
        ui.fill(rect, mix(SKY_TOP, SKY_HAZE, part));
    }

    for band in 0..BANDS {
        let part = f32::from(band) / f32::from(BANDS);
        let top = field.top() + haze + (field.height() - haze) * part;
        let rect = Rect::from_min_max(pos2(field.left(), top), field.max);
        ui.fill(rect, mix(SKY_HAZE, DEEP, part));
    }
}

/// Draws the tiles of one row with their walls.
fn paint_row(ui: &mut Ui, field: Rect, world: &World, eye: Eye, row: i64) {
    let lanes = 0..i64::from(LANES);
    let tiles: Vec<i64> = lanes.filter(|&lane| world.is_tile(row, lane)).collect();
    let near = real(row).max(eye.z + NEAR);
    let far = real(row) + 1.0;
    if tiles.is_empty() || far <= near {
        return;
    }

    let tile = Tile {
        row,
        near,
        far,
        bottom: field.bottom(),
    };
    for &lane in &tiles {
        tile.paint_sides(ui, world, eye, lane);
    }

    for &lane in &tiles {
        if !world.is_tile(row - 1, lane) {
            tile.paint_front(ui, eye, lane);
        }
    }

    for &lane in &tiles {
        tile.paint_top(ui, eye, lane);
    }
}

/// The part of a row that is drawn.
struct Tile {
    /// Index of the row.
    row: i64,
    /// Distance of the near edge. It is never nearer than [`NEAR`] to the eye.
    near: f32,
    /// Distance of the far edge.
    far: f32,
    /// Bottom of the field on the screen, where the walls end.
    bottom: f32,
}

impl Tile {
    /// Left edge of a lane across the middle of the road, in units.
    fn left(lane: i64) -> f32 {
        real(lane) - f32::from(LANES) / 2.0
    }

    /// A wall from an edge on the road down to the bottom of the field.
    fn wall(&self, ends: [Pos2; 2]) -> [Pos2; 4] {
        let [first, second] = ends;

        [
            first,
            second,
            pos2(second.x, self.bottom.max(second.y)),
            pos2(first.x, self.bottom.max(first.y)),
        ]
    }

    /// Draws the walls at the sides without a tile next to them, which the eye can see.
    fn paint_sides(&self, ui: &mut Ui, world: &World, eye: Eye, lane: i64) {
        let color = fogged(eye, self.near, SIDE);
        let road = bend(self.near) - eye.x;
        let edges = [
            (lane - 1, Self::left(lane)),
            (lane + 1, Self::left(lane) + 1.0),
        ];
        for (next, edge) in edges {
            let faces_eye = (next < lane) == (road + edge > 0.0);
            if faces_eye && !world.is_tile(self.row, next) {
                let ends = [eye.on_road(edge, self.far), eye.on_road(edge, self.near)];
                ui.polygon(&self.wall(ends), color);
            }
        }
    }

    /// Draws the wall below the near edge of a tile.
    fn paint_front(&self, ui: &mut Ui, eye: Eye, lane: i64) {
        let left = Self::left(lane);
        let ends = [
            eye.on_road(left, self.near),
            eye.on_road(left + 1.0, self.near),
        ];
        ui.polygon(&self.wall(ends), fogged(eye, self.near, FRONT));
    }

    /// Draws the top of a tile in the colour of the chequer.
    fn paint_top(&self, ui: &mut Ui, eye: Eye, lane: i64) {
        let left = Self::left(lane);
        let corners = [
            eye.on_road(left, self.far),
            eye.on_road(left + 1.0, self.far),
            eye.on_road(left + 1.0, self.near),
            eye.on_road(left, self.near),
        ];
        let color = TILES[usize::from((self.row + lane).rem_euclid(2) == 1)];
        ui.polygon(&corners, fogged(eye, self.near, color));
    }
}

/// Draws the marble with its shadow on the road below it.
fn paint_marble(ui: &mut Ui, world: &World, eye: Eye) {
    let (row, lane) = world.below();
    let z = world.distance;
    let radius = RADIUS * eye.scale(z);
    if world.height >= 0.0 && world.is_tile(row, lane) {
        let size = radius / (1.0 + world.height);
        paint_shadow(ui, eye.on_road(world.side, z), size);
    }

    let center = eye.project(world.side, hill(z) + world.height + RADIUS, z);
    let corner = (center - Vec2::splat(f32::from(ball::SIZE) / 2.0)).round();
    let frame = spin_frame(z);
    ui.images(("ball", frame), &[corner], || ball::draw(frame));
}

/// The image of the beach ball after it has rolled to a distance.
fn spin_frame(distance: f32) -> u8 {
    let turns = (distance * SPIN / std::f32::consts::TAU).rem_euclid(1.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the part of a turn is from 0 to 1, so the frame is at most FRAMES"
    )]
    let frame = (turns * f32::from(ball::FRAMES)) as u8;

    frame % ball::FRAMES
}

/// Draws a flat ellipse below the marble.
fn paint_shadow(ui: &mut Ui, center: Pos2, size: f32) {
    let corners: Vec<Pos2> = (0..16u8)
        .map(|corner| {
            let angle = f32::from(corner) / 16.0 * std::f32::consts::TAU;
            center + vec2(angle.cos() * size, angle.sin() * size * 0.3)
        })
        .collect();
    ui.polygon(&corners, mix(SIDE, FRONT, 0.4));
}

/// A row or a lane as a distance. Rows and lanes are small, so the result is exact.
fn real(index: i64) -> f32 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "rows and lanes stay far below 2^24, which f32 holds exactly"
    )]
    let real = index as f32;

    real
}
