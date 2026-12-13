//! Draws the tiles.

use retroui_app::{Align2, Color, Image, Pixels, Pos2, Rect, TRANSPARENT, Ui, Vec2, vec2};

use crate::{board::Place, tiles::Face};

/// Width of the upper side of a tile in pixels.
const WIDTH: usize = 36;
/// Height of the upper side of a tile in pixels.
const HEIGHT: usize = 46;
/// Height of a tile above the one below, which is also the width of its visible sides.
const DEPTH: usize = 4;
/// Size of the upper side of a tile.
pub const SIZE: Vec2 = vec2(36.0, 46.0);
/// How far a tile is moved up and to the right by the one below.
const LIFT: f32 = 4.0;

/// A circle on a tile.
const DOT: Image = Image::new(include_str!("../assets/dot.txt"));
/// The only circle on a tile.
const LARGE_DOT: Image = Image::new(include_str!("../assets/large_dot.txt"));
/// A stick on a tile.
const STICK: Image = Image::new(include_str!("../assets/stick.txt"));

/// Chinese numbers.
const NUMBERS: [&str; 9] = ["一", "二", "三", "四", "五", "六", "七", "八", "九"];
/// Names of the winds.
const WINDS: [&str; 4] = ["東", "南", "西", "北"];
/// Names of the flowers.
const FLOWERS: [&str; 4] = ["梅", "蘭", "菊", "竹"];
/// Names of the seasons.
const SEASONS: [&str; 4] = ["春", "夏", "秋", "冬"];

/// How a tile stands out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    /// Not at all.
    None,
    /// The player has chosen it.
    Selected,
    /// It is suggested.
    Hint,
}

/// The upper side of a tile on a board at `origin`.
pub fn tile_rect(origin: Pos2, place: Place) -> Rect {
    let [x, y, layer] = [place.x, place.y, place.layer].map(f32::from);
    let corner = vec2(x, y) * SIZE / 2.0 + vec2(layer, -layer) * LIFT;

    Rect::from_min_size(origin + corner, SIZE)
}

/// Draws a tile.
pub fn paint_tile(ui: &mut Ui, rect: Rect, face: Face, mark: Mark) {
    let corner = rect.min - vec2(LIFT, 0.0);
    ui.images(("tile", mark), &[corner], || blank(mark));

    match face {
        Face::Dots(1) => ui.centered_image(&LARGE_DOT, rect.center()),
        Face::Dots(number) => paint_pattern(ui, rect, &DOT, number),
        Face::Bamboo(number) => paint_pattern(ui, rect, &STICK, number),
        Face::Characters(number) => {
            let upper = rect.center() - vec2(0.0, 9.0);
            let lower = rect.center() + vec2(0.0, 10.0);
            paint_text(ui, upper, 1.0, pick(&NUMBERS, number), Color::NAVY);
            paint_text(ui, lower, 1.0, "萬", Color::RED);
        }
        Face::Wind(number) => paint_sign(ui, rect, pick(&WINDS, number), Color::BLACK),
        Face::Dragon(1) => paint_sign(ui, rect, "中", Color::RED),
        Face::Dragon(2) => paint_sign(ui, rect, "發", Color::PALETTE[2]),
        Face::Dragon(_) => {
            for distance in [6.0, 7.0, 10.0] {
                ui.outline(rect.shrink(distance), Color::BLUE);
            }
        }
        Face::Flower(number) => paint_sign(ui, rect, pick(&FLOWERS, number), Color::PALETTE[13]),
        Face::Season(number) => paint_sign(ui, rect, pick(&SEASONS, number), Color::TEAL),
    }
}

/// The text for a number from 1 on.
fn pick(texts: &[&'static str], number: u8) -> &'static str {
    texts[usize::from(number - 1)]
}

/// Writes a large character on a tile.
fn paint_sign(ui: &mut Ui, rect: Rect, text: &str, color: Color) {
    paint_text(ui, rect.center(), 2.0, text, color);
}

/// Writes a text around a point.
fn paint_text(ui: &mut Ui, center: Pos2, scale: f32, text: &str, color: Color) {
    ui.scaled_text(center, Align2::CENTER_CENTER, scale, text, color);
}

/// Draws an image as often as a number says.
fn paint_pattern(ui: &mut Ui, rect: Rect, image: &Image, number: u8) {
    let corners: Vec<_> = pattern(number)
        .iter()
        .map(|(column, row)| {
            let offset = vec2(f32::from(*column) * 11.0, f32::from(*row) * 7.0);
            (rect.center() + offset - image.size() / 2.0).round()
        })
        .collect();

    ui.images(image.key(), &corners, || image.pixels());
}

/// Places on a tile: columns from -1 to 1, and rows from -2 to 2.
const fn pattern(number: u8) -> &'static [(i8, i8)] {
    match number {
        1 => &[(0, 0)],
        2 => &[(0, -1), (0, 1)],
        3 => &[(0, -2), (0, 0), (0, 2)],
        4 => &[(-1, -1), (1, -1), (-1, 1), (1, 1)],
        5 => &[(-1, -2), (1, -2), (0, 0), (-1, 2), (1, 2)],
        6 => &[(-1, -2), (1, -2), (-1, 0), (1, 0), (-1, 2), (1, 2)],
        7 => &[(-1, -2), (1, -2), (-1, 0), (0, 0), (1, 0), (-1, 2), (1, 2)],
        8 => &[
            (-1, -2),
            (0, -2),
            (1, -2),
            (-1, 0),
            (1, 0),
            (-1, 2),
            (0, 2),
            (1, 2),
        ],
        _ => &[
            (-1, -2),
            (0, -2),
            (1, -2),
            (-1, 0),
            (0, 0),
            (1, 0),
            (-1, 2),
            (0, 2),
            (1, 2),
        ],
    }
}

/// A tile without a picture, seen from above and a little from the lower left.
fn blank(mark: Mark) -> Pixels {
    let upper = match mark {
        Mark::None => 15,
        Mark::Selected => 11,
        Mark::Hint => 14,
    };
    let pixel = |index| {
        let (x, y) = (index % (WIDTH + DEPTH), index / (WIDTH + DEPTH));

        if x >= DEPTH && y < HEIGHT {
            let is_edge = x == DEPTH || y == 0 || x == WIDTH + DEPTH - 1 || y == HEIGHT - 1;
            return if is_edge { 0 } else { upper };
        }

        // Both sides are slanted, so that they end in the lower left corner of the tile.
        let is_left = x < DEPTH && y + x >= DEPTH && y < HEIGHT + DEPTH - x;
        let is_lower = y >= HEIGHT && x + y >= HEIGHT + DEPTH - 1 && x + y < HEIGHT + WIDTH + DEPTH;
        match (is_left, is_lower) {
            (true, _) if x == 0 || x + y == DEPTH => 0,
            (true, _) => 7,
            (_, true) if y == HEIGHT + DEPTH - 1 => 0,
            (_, true) => 8,
            _ => TRANSPARENT,
        }
    };

    Pixels {
        width: WIDTH + DEPTH,
        indices: (0..(WIDTH + DEPTH) * (HEIGHT + DEPTH)).map(pixel).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every number has as many symbols, all in different places.
    #[test]
    fn patterns_can_be_counted() {
        for number in 1..=9 {
            let places = pattern(number);
            assert_eq!(places.len(), usize::from(number));
            for (index, place) in places.iter().enumerate() {
                assert!(!places[index + 1..].contains(place));
            }
        }
    }
}
