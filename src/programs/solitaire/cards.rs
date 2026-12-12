//! Draws the playing cards, pixel by pixel, from small sprites.

use eframe::egui::{Color32, ColorImage, Context, TextureHandle, Vec2, vec2};

use super::game::{Card, Suit};
use crate::{sprite, theme};

/// Size of a card.
pub const SIZE: Vec2 = vec2(71.0, 96.0);
/// Width of a card in pixels.
const WIDTH: usize = 71;
/// Height of a card in pixels.
const HEIGHT: usize = 96;
/// Width of one rank in the sprite with all of them.
const RANK_WIDTH: usize = 8;

/// The left, middle and right columns of the symbols in the middle of a card.
const LEFT: usize = 16;
/// See [`LEFT`].
const MIDDLE: usize = 30;
/// See [`LEFT`].
const RIGHT: usize = 44;

/// The symbol next to the rank, and the larger one in the middle of the card.
fn suit_sprites(suit: Suit) -> [ColorImage; 2] {
    let sources = match suit {
        Suit::Clubs => [
            include_str!("../../../assets/sprites/clubs.txt"),
            include_str!("../../../assets/sprites/clubs_large.txt"),
        ],
        Suit::Diamonds => [
            include_str!("../../../assets/sprites/diamonds.txt"),
            include_str!("../../../assets/sprites/diamonds_large.txt"),
        ],
        Suit::Hearts => [
            include_str!("../../../assets/sprites/hearts.txt"),
            include_str!("../../../assets/sprites/hearts_large.txt"),
        ],
        Suit::Spades => [
            include_str!("../../../assets/sprites/spades.txt"),
            include_str!("../../../assets/sprites/spades_large.txt"),
        ],
    };

    sources.map(sprite::decode)
}

/// The upper half of a court card, or `None` for the other ranks.
fn court_sprite(rank: u8) -> Option<ColorImage> {
    let source = match rank {
        11 => include_str!("../../../assets/sprites/jack.txt"),
        12 => include_str!("../../../assets/sprites/queen.txt"),
        13 => include_str!("../../../assets/sprites/king.txt"),
        _ => return None,
    };

    Some(sprite::decode(source))
}

/// The rank in the colour of the suit.
fn rank_sprite(card: Card) -> ColorImage {
    let ranks = sprite::decode(include_str!("../../../assets/sprites/ranks.txt"));
    let from = usize::from(card.rank - 1) * RANK_WIDTH;
    let pixels = ranks
        .pixels()
        .chunks(ranks.resolution()[0])
        .flat_map(|row| &row[from..from + RANK_WIDTH])
        .map(|pixel| {
            if *pixel == Color32::BLACK && card.suit.is_red() {
                theme::RED
            } else {
                *pixel
            }
        })
        .collect();

    ColorImage::new([RANK_WIDTH, ranks.resolution()[1]], pixels)
}

/// Columns and heights of the symbols on a card, where heights count from 0 to 12.
fn pips(rank: u8) -> &'static [(usize, usize)] {
    match rank {
        1 => &[(MIDDLE, 6)],
        2 => &[(MIDDLE, 0), (MIDDLE, 12)],
        3 => &[(MIDDLE, 0), (MIDDLE, 6), (MIDDLE, 12)],
        4 => &[(LEFT, 0), (RIGHT, 0), (LEFT, 12), (RIGHT, 12)],
        5 => &[(LEFT, 0), (RIGHT, 0), (MIDDLE, 6), (LEFT, 12), (RIGHT, 12)],
        6 => &[
            (LEFT, 0),
            (RIGHT, 0),
            (LEFT, 6),
            (RIGHT, 6),
            (LEFT, 12),
            (RIGHT, 12),
        ],
        7 => &[
            (LEFT, 0),
            (RIGHT, 0),
            (MIDDLE, 3),
            (LEFT, 6),
            (RIGHT, 6),
            (LEFT, 12),
            (RIGHT, 12),
        ],
        8 => &[
            (LEFT, 0),
            (RIGHT, 0),
            (MIDDLE, 3),
            (LEFT, 6),
            (RIGHT, 6),
            (MIDDLE, 9),
            (LEFT, 12),
            (RIGHT, 12),
        ],
        9 => &[
            (LEFT, 0),
            (RIGHT, 0),
            (LEFT, 4),
            (RIGHT, 4),
            (MIDDLE, 6),
            (LEFT, 8),
            (RIGHT, 8),
            (LEFT, 12),
            (RIGHT, 12),
        ],
        10 => &[
            (LEFT, 0),
            (RIGHT, 0),
            (MIDDLE, 2),
            (LEFT, 4),
            (RIGHT, 4),
            (LEFT, 8),
            (RIGHT, 8),
            (MIDDLE, 10),
            (LEFT, 12),
            (RIGHT, 12),
        ],
        _ => &[],
    }
}

/// A white card with a black outline that leaves out the corners.
fn blank() -> ColorImage {
    let pixels = (0..WIDTH * HEIGHT)
        .map(|index| {
            let (x, y) = (index % WIDTH, index / WIDTH);
            let (dx, dy) = (x.min(WIDTH - 1 - x), y.min(HEIGHT - 1 - y));

            match (dx, dy) {
                (0, 0 | 1) | (1, 0) => Color32::TRANSPARENT,
                (0, _) | (_, 0) | (1, 1) => Color32::BLACK,
                _ => Color32::WHITE,
            }
        })
        .collect();

    ColorImage::new([WIDTH, HEIGHT], pixels)
}

/// Copies a sprite onto a card. `turned` rotates card and sprite by half a turn.
fn stamp(card: &mut ColorImage, sprite: &ColorImage, (left, top): (usize, usize), turned: bool) {
    for (index, pixel) in sprite.pixels().iter().enumerate() {
        if *pixel == Color32::TRANSPARENT {
            continue;
        }

        let (x, y) = (
            left + index % sprite.resolution()[0],
            top + index / sprite.resolution()[0],
        );
        let place = if turned {
            (WIDTH - 1 - x, HEIGHT - 1 - y)
        } else {
            (x, y)
        };
        card[place] = *pixel;
    }
}

/// The front of a card.
fn front(card: Card) -> ColorImage {
    let mut image = blank();
    let [small, large] = suit_sprites(card.suit);
    let rank = rank_sprite(card);

    for turned in [false, true] {
        stamp(&mut image, &rank, (4, 5), turned);
        stamp(&mut image, &small, (4, 16), turned);
    }

    for (left, height) in pips(card.rank) {
        // The lower half is the upper half turned around.
        let turned = *height > 6;
        let height = if turned { 12 - height } else { *height };
        stamp(&mut image, &large, (*left, 12 + 5 * height), turned);
    }

    if let Some(court) = court_sprite(card.rank) {
        let (left, top) = (
            (WIDTH - court.resolution()[0]) / 2,
            HEIGHT / 2 - court.resolution()[1],
        );
        for turned in [false, true] {
            stamp(&mut image, &court, (left, top), turned);
        }
        frame(&mut image, left - 1, top - 1);
    }

    image
}

/// Draws a rectangle with the same distance to opposite edges of the card.
fn frame(card: &mut ColorImage, left: usize, top: usize) {
    for x in left..WIDTH - left {
        card[(x, top)] = theme::BLUE;
        card[(x, HEIGHT - 1 - top)] = theme::BLUE;
    }

    for y in top..HEIGHT - top {
        card[(left, y)] = theme::BLUE;
        card[(WIDTH - 1 - left, y)] = theme::BLUE;
    }
}

/// The back of all cards: a blue lattice.
fn back() -> ColorImage {
    let mut image = blank();

    for y in 4..HEIGHT - 4 {
        for x in 4..WIDTH - 4 {
            let on_line = (x + y).is_multiple_of(6) || (x + 6 * HEIGHT - y).is_multiple_of(6);
            image[(x, y)] = if on_line { theme::FACE } else { theme::NAVY };
        }
    }

    image
}

/// The texture of a card, or of the back of all cards for `None`.
pub fn texture(ctx: &Context, card: Option<Card>) -> TextureHandle {
    match card {
        Some(card) => {
            let name = format!("card-{}-{:?}", card.rank, card.suit);
            sprite::texture(ctx, &name, || front(card))
        }
        None => sprite::texture(ctx, "card-back", back),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every sprite fits on its card, and no rank has a wrong number of symbols.
    #[test]
    fn all_cards_can_be_drawn() {
        for suit in Suit::ALL {
            for rank in 1..=13 {
                let image = front(Card { rank, suit });
                assert_eq!(image.resolution(), [WIDTH, HEIGHT]);

                let symbols = if rank > 10 { 0 } else { usize::from(rank) };
                assert_eq!(pips(rank).len(), symbols);
            }
        }
    }
}
