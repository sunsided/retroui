//! Draws what the player sees.
//!
//! One ray per column tells how far away the next wall is, and so how high it is on the screen. All of
//! this runs in an interpreter, so it counts in whole numbers for each pixel, and has the textures in
//! every brightness at hand.

use retroui_app::{Pixels, TRANSPARENT, Vec2};

use crate::world::{Tile, World, right_of, tile_at};

/// Width of the picture in pixels.
pub const WIDTH: u16 = 320;
/// Height of the picture in pixels.
pub const HEIGHT: u16 = 200;
/// The width as a number of pixels in a list.
const ROW: usize = WIDTH as usize;
/// Pixels above and below the horizon.
const HORIZON: i32 = HEIGHT as i32 / 2;
/// How many pixels of a row share a ray. So do the pixels of the floor, also from top to bottom.
const STEP: usize = 2;
/// Height of a wall in pixels, one tile away. The larger, the narrower is the view.
const FOCAL: f32 = 200.0;
/// How many steps of darkness there are.
const SHADES: usize = 4;
/// How far one can see, in tiles, until it is one step darker.
const LIGHT: f32 = 2.2;
/// Height of the key, in tiles.
const KEY_SIZE: f32 = 0.4;
/// How far the middle of the key is below the eyes, in tiles.
const KEY_DROP: f32 = 0.22;
/// The dark version of each colour.
const DARK: [u8; 17] = [0, 0, 0, 0, 0, 0, 0, 8, 0, 1, 2, 3, 4, 5, 6, 7, TRANSPARENT];

/// A square image in every brightness, column by column.
struct Texture {
    /// Edge length in pixels, a power of two.
    size: usize,
    /// The pixels, for each brightness one after the other.
    shades: [Vec<u8>; SHADES],
}

impl Texture {
    /// Reads an image.
    fn new(source: &str) -> Self {
        let Pixels { width, indices } = Pixels::decode(source);
        let shaded = |shade| {
            let places = (0..width).flat_map(|x| (0..width).map(move |y| (x, y)));
            let pixel = |(x, y)| darken(indices[y * width + x], shade, (x + y) % 2);

            places.map(pixel).collect()
        };

        Self {
            size: width,
            shades: std::array::from_fn(shaded),
        }
    }

    /// The column at `place`, from 0 to 1.
    fn column(&self, place: f32, shade: usize) -> &[u8] {
        let size = self.size;
        let index = whole(place * f32::from(u8::try_from(size).unwrap_or(u8::MAX)));
        let index = usize::try_from(index).unwrap_or(0).min(size - 1);

        &self.shades[shade][index * size..][..size]
    }
}

/// The darker version of a colour. Every other step is a chequered pattern.
fn darken(color: u8, shade: usize, parity: usize) -> u8 {
    let mut color = color;
    for _ in 0..usize::midpoint(shade, parity) {
        color = DARK[usize::from(color)];
    }

    color
}

/// The brightness at a distance in tiles.
fn shade(distance: f32) -> usize {
    usize::try_from(whole(distance / LIGHT)).map_or(0, |shade| shade.min(SHADES - 1))
}

/// Where a ray meets something.
#[derive(Clone, Copy)]
struct Hit {
    /// Distance from the plane of the screen through the eyes, in tiles.
    distance: f32,
    /// What it is.
    tile: Tile,
    /// Which tile it is.
    place: [usize; 2],
    /// Where on the surface, from 0 at the left to 1 at the right.
    across: f32,
    /// Whether the surface faces to the side of the map. Those are darker, so that corners show.
    is_dark: bool,
}

/// Part of a column of the picture.
struct Strip<'a> {
    /// The left pixel.
    x: usize,
    /// The first row, which can be above the picture.
    top: f32,
    /// Height in rows.
    height: f32,
    /// How much of the texture is not shown at its top, from 0 to 1.
    cut: f32,
    /// The pixels from top to bottom.
    texture: &'a [u8],
}

/// The picture, with all the textures.
pub struct View {
    /// The picture.
    pub pixels: Pixels,
    /// Its upper half without anything in front.
    ceiling: Vec<u8>,
    /// The floor.
    floor: Texture,
    /// Walls without anything special.
    walls: [Texture; 3],
    /// The lever before and after it was pulled.
    levers: [Texture; 2],
    /// The gate.
    gate: Texture,
    /// The door.
    door: Texture,
    /// The stairs.
    stairs: Texture,
    /// The key.
    key: Texture,
}

impl View {
    /// Prepares everything.
    pub fn new() -> Self {
        Self {
            pixels: Pixels {
                width: ROW,
                indices: vec![0; ROW * usize::from(HEIGHT)],
            },
            ceiling: ceiling(),
            floor: Texture::new(include_str!("../assets/textures/floor.txt")),
            walls: [
                Texture::new(include_str!("../assets/textures/stone.txt")),
                Texture::new(include_str!("../assets/textures/moss.txt")),
                Texture::new(include_str!("../assets/textures/torch.txt")),
            ],
            levers: [
                Texture::new(include_str!("../assets/textures/lever_up.txt")),
                Texture::new(include_str!("../assets/textures/lever_down.txt")),
            ],
            gate: Texture::new(include_str!("../assets/textures/gate.txt")),
            door: Texture::new(include_str!("../assets/textures/door.txt")),
            stairs: Texture::new(include_str!("../assets/textures/stairs.txt")),
            key: Texture::new(include_str!("../assets/key.txt")),
        }
    }

    /// Draws what the player sees, and remembers the tiles in view.
    pub fn draw(&mut self, world: &mut World) {
        self.pixels.indices[..self.ceiling.len()].copy_from_slice(&self.ceiling);
        self.draw_floor(world);
        world.see(tile_at(world.position));

        let direction = world.direction();
        let key = world
            .key()
            .map(|key| Sprite::new(key - world.position, direction));
        let mut layers = Vec::new();

        for x in (0..ROW).step_by(STEP) {
            let offset = column(x);
            let wall = cast(world, direction + right_of(direction) * offset, &mut layers);
            self.draw_surface(x, &wall);

            // From back to front. At most the key is between two gates.
            let mut key = key.filter(|key| key.depth > 0.1 && key.depth < wall.distance);
            for layer in layers.iter().rev() {
                if let Some(key) = key.take_if(|key| key.depth > layer.distance) {
                    self.draw_key(x, offset, key);
                }
                self.draw_surface(x, layer);
            }
            if let Some(key) = key {
                self.draw_key(x, offset, key);
            }
        }
    }

    /// Draws the lower half without anything in front.
    fn draw_floor(&mut self, world: &World) {
        let direction = world.direction();
        let right = right_of(direction);
        let (rows, _) = self.pixels.indices[self.ceiling.len()..].as_chunks_mut::<{ ROW * STEP }>();

        for (row, pixels) in (0_u8..).zip(rows) {
            let below = f32::from(row) * 2.0 + 1.0;
            let distance = FOCAL / 2.0 / below;
            let start = world.position + (direction + right * column(0)) * distance;
            let step = right * (column(STEP) - column(0)) * distance;

            let texels = &self.floor.shades[shade(distance)];
            let size = self.floor.size;
            let fixed = |place: f32| whole(place * 32.0 * 65536.0).cast_unsigned();
            let (mut x, mut y) = (fixed(start.x), fixed(start.y));
            let (step_x, step_y) = (fixed(step.x), fixed(step.y));

            let (upper, lower) = pixels.split_at_mut(ROW);
            for pair in upper.as_chunks_mut::<STEP>().0 {
                let texel = (x >> 16) as usize % size * size + (y >> 16) as usize % size;
                pair.fill(texels[texel]);
                x = x.wrapping_add(step_x);
                y = y.wrapping_add(step_y);
            }
            lower.copy_from_slice(upper);
        }
    }

    /// Draws a column of a wall, gate or door.
    fn draw_surface(&mut self, x: usize, hit: &Hit) {
        let (texture, open) = match hit.tile {
            Tile::Floor | Tile::Wall => (&self.walls[decoration(hit.place)], 0.0),
            Tile::Lever(pulled) => (&self.levers[usize::from(pulled)], 0.0),
            Tile::Stairs => (&self.stairs, 0.0),
            Tile::Gate(open) => (&self.gate, open),
            Tile::Door(open) => (&self.door, open),
        };
        let shade = (shade(hit.distance) + usize::from(hit.is_dark)).min(SHADES - 1);
        let height = FOCAL / hit.distance.max(0.01);

        let strip = Strip {
            x,
            top: f32::from(HEIGHT) / 2.0 - height / 2.0,
            height,
            cut: open,
            texture: texture.column(hit.across, shade),
        };
        strip.draw(&mut self.pixels.indices);
    }

    /// Draws a column of the key, if it is there.
    fn draw_key(&mut self, x: usize, offset: f32, key: Sprite) {
        let across = (offset - key.offset) * key.depth / KEY_SIZE + 0.5;
        if !(0.0..1.0).contains(&across) {
            return;
        }

        let scale = FOCAL / key.depth;
        let strip = Strip {
            x,
            top: f32::from(HEIGHT) / 2.0 + scale * (KEY_DROP - KEY_SIZE / 2.0),
            height: scale * KEY_SIZE,
            cut: 0.0,
            texture: self.key.column(across, 0),
        };
        strip.draw(&mut self.pixels.indices);
    }
}

impl Strip<'_> {
    /// Draws it into the picture.
    fn draw(&self, picture: &mut [u8]) {
        let size = i32::try_from(self.texture.len()).expect("textures are small");
        let bottom = whole(self.top + self.height * (1.0 - self.cut)).min(2 * HORIZON);
        let top = whole(self.top).max(0);
        let (Ok(first), Ok(end)) = (usize::try_from(top), usize::try_from(bottom)) else {
            return;
        };
        if first >= end {
            return;
        }

        // Places in the texture are in units of 1/65536 pixel.
        let scale = f32::from(u8::try_from(size).unwrap_or(u8::MAX)) * 65536.0;
        let step = whole(scale / self.height);
        let skipped = f32::from(i16::try_from(top).unwrap_or(0)) - self.top;
        let start = whole(scale * (self.cut + skipped.max(0.0) / self.height));
        let (step, mut place) = (step.cast_unsigned(), start.cast_unsigned());

        for row in &mut picture.as_chunks_mut::<ROW>().0[first..end] {
            let color = self.texture[(place >> 16) as usize % self.texture.len()];
            if color != TRANSPARENT {
                row[self.x..][..STEP].fill(color);
            }
            place = place.wrapping_add(step);
        }
    }
}

/// The key as the player sees it.
#[derive(Clone, Copy)]
struct Sprite {
    /// Distance from the plane of the screen through the eyes, in tiles.
    depth: f32,
    /// How far it is to the right of the middle, at a distance of one tile.
    offset: f32,
}

impl Sprite {
    /// Something that is at `position`, as seen from the player.
    fn new(position: Vec2, direction: Vec2) -> Self {
        let depth = position.dot(direction);

        Self {
            depth,
            offset: position.dot(right_of(direction)) / depth,
        }
    }
}

/// How far a column of the picture is to the right of the middle, at a distance of one tile.
fn column(x: usize) -> f32 {
    let x = f32::from(u16::try_from(x).unwrap_or(WIDTH));

    (x + 1.0 - f32::from(WIDTH) / 2.0) / FOCAL
}

/// The upper half of the picture, the darker the closer to the horizon.
fn ceiling() -> Vec<u8> {
    let rows = usize::from(HEIGHT / 2);
    let pixel = |x: usize, y: usize| {
        let is_bright = match y * 4 / rows {
            0 => (x / STEP + y / STEP).is_multiple_of(2),
            1 => (x / STEP).is_multiple_of(2) && (y / STEP).is_multiple_of(2),
            2 => (x / STEP + y / STEP * 2).is_multiple_of(4) && (y / STEP).is_multiple_of(2),
            _ => false,
        };
        if is_bright { 8 } else { 0 }
    };

    (0..rows)
        .flat_map(|y| (0..ROW).map(move |x| pixel(x, y)))
        .collect()
}

/// Which texture a wall has. It is always the same, but looks random.
const fn decoration([x, y]: [usize; 2]) -> usize {
    match (x * 7 + y * 13) % 11 {
        // Torches are between two cells, not on the corners.
        0 | 5 if x % 2 != y % 2 => 2,
        3 | 8 => 1,
        _ => 0,
    }
}

/// Follows a ray to the next wall. Gates and doors on the way go into `layers`, the closest first.
fn cast(world: &mut World, ray: Vec2, layers: &mut Vec<Hit>) -> Hit {
    let position = world.position;
    let start = [position.x, position.y];
    let ray = [ray.x, ray.y];
    let delta = ray.map(|length| 1.0 / length.abs());
    let mut tile = tile_at(position);
    let mut next = [0, 1].map(|axis| {
        let inside = start[axis].fract();
        let way = if ray[axis] < 0.0 {
            inside
        } else {
            1.0 - inside
        };
        // Along the other axis this is infinite, and never zero times that.
        way.max(f32::EPSILON) * delta[axis]
    });
    layers.clear();

    loop {
        let axis = usize::from(next[1] < next[0]);
        let distance = next[axis];
        let from = tile;
        tile[axis] = if ray[axis] < 0.0 {
            tile[axis].wrapping_sub(1)
        } else {
            tile[axis] + 1
        };
        next[axis] += delta[axis];

        let side = world.side(tile, from);
        // The map does not tell what is on the other side of a wall.
        if side == world.tile(tile) {
            world.see(tile);
        }

        let hit = |distance: f32| {
            let across = start[1 - axis] + distance * ray[1 - axis];
            let is_mirrored = (axis == 0) == (ray[axis] < 0.0);
            let fraction = across.fract();

            Hit {
                distance,
                tile: side,
                place: tile,
                across: if is_mirrored {
                    1.0 - fraction
                } else {
                    fraction
                },
                is_dark: axis == 1,
            }
        };

        match side {
            Tile::Floor => {}
            // Nothing shows behind a closed door, not even on the map.
            Tile::Door(open) if open <= 0.0 && distance + delta[axis] / 2.0 < next[1 - axis] => {
                return hit(distance + delta[axis] / 2.0);
            }
            Tile::Gate(open) | Tile::Door(open) => {
                // They are in the middle of their tile, unless the ray meets the wall beside it first.
                let middle = distance + delta[axis] / 2.0;
                if middle < next[1 - axis] && open < 1.0 {
                    layers.push(hit(middle));
                }
            }
            _ => return hit(distance),
        }
    }
}

/// Cuts the fraction off.
#[expect(
    clippy::cast_possible_truncation,
    reason = "everything on the screen is small, and other values saturate"
)]
const fn whole(value: f32) -> i32 {
    value as i32
}

/// The map of everything seen, with `scale` pixels per tile.
pub fn map(world: &World, scale: usize) -> Pixels {
    let tiles = world.level.tiles();
    let player = tile_at(world.position);
    let color = |x: usize, y: usize| {
        let tile = [x, y];
        if !world.seen[y * tiles + x] {
            return 0;
        }

        match world.tile(tile) {
            _ if tile == player => 12,
            _ if world.key().map(tile_at) == Some(tile) => 11,
            Tile::Floor => 15,
            Tile::Wall => 8,
            Tile::Lever(_) => 9,
            Tile::Stairs => 10,
            Tile::Gate(_) => 7,
            Tile::Door(_) => 3,
        }
    };
    let pixel = |y: usize| (0..tiles * scale).map(move |x| color(x / scale, y / scale));

    Pixels {
        width: tiles * scale,
        indices: (0..tiles * scale).flat_map(pixel).collect(),
    }
}

#[cfg(test)]
mod tests {
    use retroui_app::Random;

    use super::*;
    use crate::level::Level;

    /// The picture is drawn from anywhere in any direction. The wall in front of the player covers the
    /// middle, and the key is in sight when nothing is in between.
    #[test]
    fn rays_meet_walls() {
        let mut world = World::new(Level::new(6, &mut Random::new(3)));
        let mut view = View::new();
        let cell = world.level.tile(world.level.key);
        world.position = crate::world::center(cell);
        let mut layers = Vec::new();

        for (ray, [x, y]) in [
            (Vec2::RIGHT, [1, 0]),
            (Vec2::LEFT, [-1, 0]),
            (Vec2::DOWN, [0, 1]),
            (Vec2::UP, [0, -1]),
        ] {
            let mut tile = cell;
            let mut count = -0.5;
            while matches!(
                world.tile(tile),
                Tile::Floor | Tile::Gate(_) | Tile::Door(_)
            ) {
                tile[0] = tile[0].wrapping_add_signed(x);
                tile[1] = tile[1].wrapping_add_signed(y);
                count += 1.0;
            }

            let hit = cast(&mut world, ray, &mut layers);
            assert_eq!(hit.place, tile);
            assert!((hit.distance - count).abs() < 0.01);
            assert!(world.seen[tile[1] * world.level.tiles() + tile[0]]);
        }

        for angle in 0_u8..100 {
            world.angle = f32::from(angle) / 10.0;
            view.draw(&mut world);
            assert_eq!(view.pixels.height(), HEIGHT.into());
        }

        let passage = world.level.end_wall(world.level.key);
        let wall = crate::world::center(passage.expect("there is a wall"));
        let back = (world.position - wall).normalized();
        world.position += back;
        world.angle = (-back).angle();
        let count = |view: &View| {
            let pixels = view.pixels.indices.iter();
            pixels.map(|color| usize::from(*color == 11)).sum::<usize>()
        };
        view.draw(&mut world);
        let before = count(&view);
        world.progress.key = true;
        view.draw(&mut world);
        assert!(before > count(&view) + 100);
    }
}
