//! Draws pipes, pixel by pixel.

use retroui_app::{Color, Image, Pixels, Pos2, Rect, TRANSPARENT, Ui, Vec2, pos2, vec2};

use crate::board::{Flow, Pipe, Side};

/// Edge length of a cell.
pub const CELL: f32 = 40.0;
/// The same in pixels.
const PIXELS: usize = 40;
/// Half the width of the channel inside of a pipe.
const CHANNEL: f32 = 4.0;
/// The liquid.
const LIQUID: Color = Color::PALETTE[10];
/// The source.
const SOURCE: Image = Image::new(include_str!("../assets/source.txt"));

/// Draws a pipe into a cell.
pub fn paint_pipe(ui: &mut Ui, rect: Rect, pipe: Pipe) {
    ui.images(("pipe", pipe), &[rect.min], || pixels(pipe));
}

/// Draws the source, with its pipe to one side.
pub fn paint_source(ui: &mut Ui, rect: Rect, exit: Side) {
    let key = ("source", Side::ALL.iter().position(|side| *side == exit));
    ui.images(key, &[rect.min], || {
        draw(|x, y| profile(distance(exit, x, y)))
    });
    ui.centered_image(&SOURCE, rect.center());
}

/// Draws the liquid in a cell of which this part is full, from 0 to 1.
pub fn paint_liquid(ui: &mut Ui, rect: Rect, flow: Flow, progress: f32) {
    let edge = |side: Side| rect.center() + direction(side) * (CELL / 2.0);
    let mut stretch = |from, to, part: f32| {
        if part > 0.0 {
            let end = from + (to - from) * part.min(1.0);
            let liquid = Rect::from_two_pos(from, end).expand(CHANNEL);
            ui.fill(liquid.intersect(rect).round(), LIQUID);
        }
    };

    // The source is full from the beginning.
    if let Some(entry) = flow.entry {
        stretch(edge(entry), rect.center(), 2.0 * progress);
        stretch(rect.center(), edge(flow.exit), 2.0 * progress - 1.0);
    } else {
        stretch(rect.center(), edge(flow.exit), progress);
    }
}

/// The way to a side.
const fn direction(side: Side) -> Vec2 {
    match side {
        Side::Up => vec2(0.0, -1.0),
        Side::Right => vec2(1.0, 0.0),
        Side::Down => vec2(0.0, 1.0),
        Side::Left => vec2(-1.0, 0.0),
    }
}

/// The picture of a pipe.
fn pixels(pipe: Pipe) -> Pixels {
    let part = |sides: &[Side], x, y| {
        let open = sides.iter().filter(|side| pipe.exit(**side).is_some());
        let nearest = open.map(|side| distance(*side, x, y)).min();
        nearest.map_or(TRANSPARENT, profile)
    };

    draw(|x, y| {
        if pipe != Pipe::Crossing {
            return part(&Side::ALL, x, y);
        }

        // The level pipe lies above the other one.
        match part(&[Side::Left, Side::Right], x, y) {
            TRANSPARENT => part(&[Side::Up, Side::Down], x, y),
            level => level,
        }
    })
}

/// A picture from the colour of each pixel.
fn draw(color: impl Fn(usize, usize) -> u8) -> Pixels {
    Pixels {
        width: PIXELS,
        indices: (0..PIXELS * PIXELS)
            .map(|index| color(index % PIXELS, index / PIXELS))
            .collect(),
    }
}

/// How far a pixel is from the middle of a pipe between the centre of the cell and a side.
fn distance(side: Side, x: usize, y: usize) -> usize {
    let last = PIXELS - 1;
    let (across, along) = match side {
        Side::Up => (x, last - y),
        Side::Down => (x, y),
        Side::Left => (y, last - x),
        Side::Right => (y, x),
    };
    let half = PIXELS / 2;
    let offset = if across < half {
        half - 1 - across
    } else {
        across - half
    };

    // Before the centre, the pipe ends as broad as it is high.
    offset.max((half - 1).saturating_sub(along))
}

/// The colour of a pipe at some distance from its middle.
const fn profile(distance: usize) -> u8 {
    match distance {
        0..4 | 10 => 0,
        4 | 9 => 8,
        5 | 6 => 15,
        7 | 8 => 7,
        _ => TRANSPARENT,
    }
}

/// Where the cell with these numbers is on a board at `origin`.
pub fn cell_rect(origin: Pos2, column: usize, row: usize) -> Rect {
    let length = |count: usize| f32::from(u16::try_from(count).unwrap_or(u16::MAX)) * CELL;

    Rect::from_min_size(
        pos2(origin.x + length(column), origin.y + length(row)),
        Vec2::splat(CELL),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pipes reach the middle of every side where they are open, and no other.
    #[test]
    fn pictures_show_the_openings() {
        let last = PIXELS - 1;
        let half = PIXELS / 2;

        for pipe in Pipe::ALL {
            let picture = pixels(pipe);
            for (side, (x, y)) in
                Side::ALL
                    .into_iter()
                    .zip([(half, 0), (last, half), (half, last), (0, half)])
            {
                let is_open = picture.indices[y * PIXELS + x] == 0;
                assert_eq!(is_open, pipe.exit(side).is_some(), "{pipe:?} {side:?}");
            }
        }
    }
}
