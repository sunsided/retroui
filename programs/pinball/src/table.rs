//! The shape of the table. All lengths are in pixels, and y goes down.
//!
//! The ball starts at the bottom of the lane on the right, comes in through a gate at the top, and
//! has to stay above the flippers.

use std::f32::consts::PI;

use retroui_app::{Pos2, Rect, Vec2, pos2, vec2};

/// Width and height of the table.
pub const SIZE: Vec2 = vec2(300.0, 440.0);
/// Radius of the ball.
pub const BALL: f32 = 6.0;
/// Half the width of a wall.
pub const WALL: f32 = 2.0;
/// Radius of a bumper.
pub const BUMPER: f32 = 17.0;
/// Radius of the lights in the lanes at the top.
pub const LIGHT: f32 = 6.0;
/// Width and height of a target.
pub const TARGET: Vec2 = vec2(5.0, 18.0);
/// Length of a flipper, from its axis to the centre of its round end.
pub const FLIPPER: f32 = 42.0;
/// Half the width of a flipper.
pub const THICKNESS: f32 = 5.0;

/// The left side of the lane where the ball starts.
pub const LANE: f32 = 274.0;
/// Where the plunger rests in that lane.
pub const PLUNGER: f32 = 412.0;
/// How far the plunger can be pulled.
pub const PULL: f32 = 16.0;

/// The centres of the bumpers.
pub const BUMPERS: [Pos2; 3] = [pos2(100.0, 135.0), pos2(182.0, 135.0), pos2(141.0, 195.0)];
/// The lights in the lanes at the top, which the ball switches.
pub const LIGHTS: [Pos2; 3] = [pos2(111.0, 63.0), pos2(141.0, 63.0), pos2(171.0, 63.0)];
/// The axes of both flippers, the left one first.
pub const AXES: [Pos2; 2] = [pos2(88.0, 396.0), pos2(190.0, 396.0)];
/// The corners of the left slingshot. The last two belong to the side that kicks.
pub const SLINGSHOT: [Pos2; 3] = [pos2(50.0, 350.0), pos2(50.0, 310.0), pos2(82.0, 366.0)];

/// Where the arc at the top has its centre, and its radius.
const ARC: (Pos2, f32) = (pos2(150.0, 150.0), 146.0);
/// How many straight pieces make the arc.
const PIECES: u8 = 32;

/// What a wall does with the ball.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// It stops the ball.
    Plain,
    /// It lets the ball pass to the left only.
    Gate,
    /// It kicks the ball away. This is the slingshot with this index, the left one first.
    Slingshot(usize),
}

/// A straight wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wall {
    /// Both ends.
    pub ends: [Pos2; 2],
    /// What it does.
    pub kind: Kind,
}

/// The same place on the other side, between the left wall and the lane.
pub const fn mirrored(position: Pos2) -> Pos2 {
    pos2(4.0 + LANE - position.x, position.y)
}

/// The corners of a slingshot, in the order of [`SLINGSHOT`].
pub fn slingshot(index: usize) -> [Pos2; 3] {
    if index == 0 {
        SLINGSHOT
    } else {
        SLINGSHOT.map(mirrored)
    }
}

/// The targets: three at the left wall, then three at the right one.
pub fn targets() -> [Rect; 6] {
    [0.0, 1.0, 2.0, 3.0, 4.0, 5.0].map(|index: f32| {
        let is_right = index >= 3.0;
        let left = if is_right { LANE - TARGET.x } else { 4.0 };
        let top = 215.0 + 22.0 * (index % 3.0);

        Rect::from_min_size(pos2(left, top), TARGET)
    })
}

/// All walls.
pub fn walls() -> Vec<Wall> {
    let plain = |from, to| Wall {
        ends: [from, to],
        kind: Kind::Plain,
    };
    let (center, radius) = ARC;
    let on_arc = |piece: u8| {
        let angle = PI * (1.0 + f32::from(piece) / f32::from(PIECES));
        center + Vec2::angled(angle) * radius
    };
    let (left, right, bottom) = (center.x - radius, center.x + radius, SIZE.y);

    let mut walls: Vec<_> = (0..PIECES)
        .map(|piece| plain(on_arc(piece), on_arc(piece + 1)))
        .collect();
    walls.extend([
        plain(pos2(left, center.y), pos2(left, bottom)),
        plain(pos2(right, center.y), pos2(right, bottom)),
        plain(pos2(LANE, 110.0), pos2(LANE, bottom)),
        Wall {
            ends: [pos2(LANE, 73.0), pos2(LANE, 110.0)],
            kind: Kind::Gate,
        },
    ]);
    walls.extend([96.0, 126.0, 156.0, 186.0].map(|x| plain(pos2(x, 52.0), pos2(x, 74.0))));

    for side in 0..2 {
        // The way back to the flipper, and the way out beside of it.
        let rail = [pos2(28.0, 330.0), pos2(28.0, 362.0), pos2(86.0, 392.0)];
        let rail = if side == 0 { rail } else { rail.map(mirrored) };
        let [back, top, tip] = slingshot(side);

        walls.extend([
            plain(rail[0], rail[1]),
            plain(rail[1], rail[2]),
            plain(back, top),
            plain(back, tip),
            Wall {
                ends: [top, tip],
                kind: Kind::Slingshot(side),
            },
        ]);
    }

    walls
}

/// The point of a line that is closest to `position`.
pub fn closest([from, to]: [Pos2; 2], position: Pos2) -> Pos2 {
    let line = to - from;
    let part = (position - from).dot(line) / line.length_sq();

    from + line * part.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ball fits through everywhere, or cannot get in at all.
    #[test]
    fn there_are_no_traps() {
        for (index, light) in LIGHTS.into_iter().enumerate() {
            for wall in walls() {
                let distance = closest(wall.ends, light).distance(light);
                assert!(distance > BALL + WALL, "light {index}");
            }
        }

        for target in targets() {
            // It sticks out less than the ball, which would lie between it and the wall otherwise.
            assert!(target.width() < BALL);
        }
    }
}
