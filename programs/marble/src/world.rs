//! The road in the sky and the marble that rolls along it.
//!
//! The road is a band of [`LANES`] tiles side by side. Each row of tiles is one unit long, and the
//! marble moves along the rows. Where tiles are missing, the marble falls, unless it is in the air.
//! The road is made piece by piece while the marble rolls, so it never ends.

use retroui_app::Random;

/// Number of tiles side by side.
pub const LANES: u8 = 5;
/// Seconds of one step of the game.
pub const STEP: f32 = 1.0 / 60.0;
/// Rows the road always has ahead of the marble.
pub const AHEAD: usize = 64;

/// Rows without holes at the start.
const START: usize = 24;
/// The longest gap over the whole width, in rows. A jump from up to 2 rows before it clears it.
const MAX_GAP: usize = 3;
/// Rows that one jump covers, at every speed.
const JUMP_ROWS: f32 = 5.0;
/// The top of a jump, in units above the road.
const JUMP_HEIGHT: f32 = 1.1;
/// Speed at the start, in rows per second.
const FIRST_SPEED: f32 = 7.0;
/// Increase of the speed, in rows per second for each second.
const SPEEDUP: f32 = 0.12;
/// Highest speed, in rows per second.
const MAX_SPEED: f32 = 18.0;
/// Speed to the side, in lanes for each row. So the marble steers alike at all speeds.
const STEER: f32 = 0.6;
/// Fall of a marble without road below it, in units per second for each second.
const GRAVITY: f32 = 25.0;
/// Depth below the road at which the game ends.
const LOST: f32 = -6.0;

/// The tiles of all lanes from `from` to `to`, both included, as bits.
const fn tiles(from: u8, to: u8) -> u8 {
    (1 << (to + 1)) - (1 << from)
}

/// What the marble does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Motion {
    /// It rolls on the road.
    Rolls,
    /// It is in a jump that started at this distance.
    Jumps(f32),
    /// It falls with this speed downwards, in units per second.
    Falls(f32),
}

/// The road and the marble.
pub struct World {
    /// The tiles of each row, one bit for each lane. Bit 0 is the left lane.
    rows: Vec<u8>,
    /// The first and the last lane of the last piece of the road.
    lanes: (u8, u8),
    /// Makes the road.
    random: Random,
    /// Rows from the start to the middle of the marble.
    pub distance: f32,
    /// Place of the marble across the road, in lanes. 0 is the middle of the road.
    pub side: f32,
    /// Height of the bottom of the marble above the road. Negative while it falls.
    pub height: f32,
    /// What the marble does.
    motion: Motion,
    /// Speed along the road, in rows per second.
    speed: f32,
}

impl World {
    /// A new road with the marble at its start.
    pub fn new(random: Random) -> Self {
        let mut world = Self {
            rows: vec![tiles(0, LANES - 1); START],
            lanes: (0, LANES - 1),
            random,
            distance: 0.5,
            side: 0.0,
            height: 0.0,
            motion: Motion::Rolls,
            speed: FIRST_SPEED,
        };
        world.extend();

        world
    }

    /// Whether a tile is there. Rows before the start and lanes beside the road have none.
    pub fn is_tile(&self, row: i64, lane: i64) -> bool {
        let (Ok(row), Ok(lane)) = (usize::try_from(row), u8::try_from(lane)) else {
            return false;
        };

        lane < LANES
            && self
                .rows
                .get(row)
                .is_some_and(|bits| bits & (1 << lane) != 0)
    }

    /// The row and the lane below the middle of the marble.
    pub fn below(&self) -> (i64, i64) {
        (
            whole(self.distance),
            whole(self.side + f32::from(LANES) / 2.0),
        )
    }

    /// Whether the marble has fallen too deep, so that the game is over.
    pub fn is_over(&self) -> bool {
        self.height < LOST
    }

    /// The whole rows that the marble has rolled.
    pub fn score(&self) -> u32 {
        u32::try_from(whole(self.distance)).unwrap_or(0)
    }

    /// Lets the marble jump if it rolls on the road. Returns whether it jumps.
    pub fn jump(&mut self) -> bool {
        let can_jump = self.motion == Motion::Rolls;
        if can_jump {
            self.motion = Motion::Jumps(self.distance);
        }

        can_jump
    }

    /// Lets one step of time pass. `steer` is -1 for left, 1 for right and 0 for straight on.
    /// Returns whether the game ends with this step.
    pub fn step(&mut self, steer: f32) -> bool {
        if self.is_over() {
            return false;
        }

        if let Motion::Falls(speed) = self.motion {
            self.fall(speed);
        } else {
            self.roll(steer);
            self.land();
        }
        self.extend();

        self.is_over()
    }

    /// Moves the marble along the road and to the side, and lifts it in a jump.
    fn roll(&mut self, steer: f32) {
        self.distance += self.speed * STEP;
        self.side += steer.clamp(-1.0, 1.0) * STEER * self.speed * STEP;
        self.speed = (self.speed + SPEEDUP * STEP).min(MAX_SPEED);

        if let Motion::Jumps(start) = self.motion {
            // The fourth power keeps the marble near the top for long: it hangs in the air.
            let part = 2.0 * (self.distance - start) / JUMP_ROWS - 1.0;
            self.height = JUMP_HEIGHT * (1.0 - part.powi(4));
        }
    }

    /// Ends a jump on the road, and lets the marble fall where no tile is below it.
    fn land(&mut self) {
        if self.height > 0.0 {
            return;
        }

        self.height = 0.0;
        let (row, lane) = self.below();
        self.motion = if self.is_tile(row, lane) {
            Motion::Rolls
        } else {
            Motion::Falls(0.0)
        };
    }

    /// Lets the marble fall straight down.
    fn fall(&mut self, speed: f32) {
        let speed = speed + GRAVITY * STEP;
        self.height -= speed * STEP;
        self.motion = Motion::Falls(speed);
    }

    /// Adds pieces until the road reaches [`AHEAD`] rows past the marble.
    fn extend(&mut self) {
        let needed = usize::try_from(whole(self.distance)).unwrap_or(0) + AHEAD;
        while self.rows.len() < needed {
            self.add_piece();
        }
    }

    /// Adds a piece of the road: maybe a gap, then lanes without holes, maybe with one pit.
    fn add_piece(&mut self) {
        if self.random.below(3) == 0 {
            let gap = 1 + self.random.below(MAX_GAP);
            self.rows.extend(std::iter::repeat_n(0, gap));
        }

        self.lanes = self.next_lanes();
        let (from, to) = self.lanes;
        let length = 6 + self.random.below(10);
        let start = self.rows.len();
        self.rows
            .extend(std::iter::repeat_n(tiles(from, to), length));

        // A pit needs time to see it before, and room to land behind it.
        if length >= 10 && self.random.below(2) == 0 {
            let row = start + 4 + self.random.below(length - 9);
            let lane = from + self.lane_offset(to - from + 1);
            self.rows[row] &= !(1 << lane);
        }
    }

    /// The lanes of the next piece. They share at least one lane with those of the last one.
    fn next_lanes(&mut self) -> (u8, u8) {
        let (last_from, last_to) = self.lanes;
        let width = 2 + self.lane_offset(LANES - 1);
        let lowest = last_from.saturating_sub(width - 1);
        let highest = last_to.min(LANES - width);
        let from = lowest + self.lane_offset(highest - lowest + 1);

        (from, from + width - 1)
    }

    /// A random lane offset below `count`, which is from 1 to [`LANES`].
    fn lane_offset(&mut self, count: u8) -> u8 {
        u8::try_from(self.random.below(count.into())).unwrap_or(0)
    }
}

/// The whole number below a place on the road. Places are small, so the result is exact.
pub fn whole(place: f32) -> i64 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "places on the road are far below the limits of i64"
    )]
    let whole = place.floor() as i64;

    whole
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tiles of a row as bits, or none after the end.
    fn row(world: &World, row: usize) -> u8 {
        world.rows.get(row).copied().unwrap_or(0)
    }

    /// The start has no holes, gaps are short, and two rows with tiles share a lane across gaps.
    #[test]
    fn every_road_can_be_rolled() {
        for seed in 0..50 {
            let mut world = World::new(Random::new(seed));
            while world.rows.len() < 5000 {
                world.add_piece();
            }

            assert!((0..START).all(|index| row(&world, index) == tiles(0, LANES - 1)));
            let mut gap = 0;
            let mut last = tiles(0, LANES - 1);
            for &bits in &world.rows {
                if bits == 0 {
                    gap += 1;
                    assert!(gap <= MAX_GAP, "a gap is too long for seed {seed}");
                    continue;
                }

                assert!(bits & last != 0, "the lanes do not meet for seed {seed}");
                gap = 0;
                last = bits;
            }
        }
    }

    /// Whether a row has any tile.
    fn row_has_tiles(world: &World, row: i64) -> bool {
        (0..i64::from(LANES)).any(|lane| world.is_tile(row, lane))
    }

    /// A player who jumps before each hole and steers to the tiles ahead rolls on for long.
    #[test]
    fn a_careful_player_rolls_on() {
        for seed in 0..20 {
            let mut world = World::new(Random::new(seed));
            while world.score() < 2000 {
                let (row, lane) = world.below();
                let rows: Vec<i64> = (row + 2..row + 8)
                    .filter(|&row| row_has_tiles(&world, row))
                    .collect();
                let target = (0..i64::from(LANES))
                    .filter(|&lane| rows.iter().all(|&row| world.is_tile(row, lane)))
                    .min_by_key(|target| (target - lane).abs());
                let steer = target.map_or(0.0, |target| {
                    let middle = f32::from(u8::try_from(target).unwrap_or(0)) + 0.5;
                    let middle = middle - f32::from(LANES) / 2.0;
                    (middle - world.side).clamp(-1.0, 1.0)
                });
                let ahead = whole(world.distance + 0.6);
                let edges = [-0.45, 0.45].map(|edge| whole(world.side + edge + 2.5));
                if !edges.iter().all(|&lane| world.is_tile(ahead, lane)) {
                    world.jump();
                }

                assert!(!world.step(steer), "seed {seed} lost at {}", world.score());
            }
        }
    }

    /// Without jumps, the first gap or pit ends the game.
    #[test]
    fn a_hole_ends_the_game() {
        let mut world = World::new(Random::new(7));
        let mut steps = 0;
        while !world.step(0.0) {
            steps += 1;
            assert!(steps < 60 * 300, "the marble never fell");
        }

        assert!(world.is_over());
        assert!(!world.jump());
    }
}
