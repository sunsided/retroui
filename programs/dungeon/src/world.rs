//! The player in the dungeon.

use retroui_app::{Pos2, Vec2, pos2, vec2};

use crate::level::{Level, Progress};

/// How far the player can walk per second, in tiles.
const SPEED: f32 = 2.8;
/// How far the player can turn per second, in radians.
const TURN: f32 = 2.6;
/// Distance between the player and walls.
const RADIUS: f32 = 0.25;
/// How close the key has to be to take it.
const REACH: f32 = 0.6;
/// Seconds until a gate or door is open.
const OPENING: f32 = 1.5;
/// How far it has to be open to walk through.
const HEADROOM: f32 = 0.8;
/// The longest time between two frames that counts, so that nobody walks through walls.
const LONGEST: f32 = 0.08;

/// What the player wants to do, each from -1 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    /// Walk forwards, or backwards.
    pub forward: f32,
    /// Walk to the right without turning, or to the left.
    pub side: f32,
    /// Turn to the right, or to the left.
    pub turn: f32,
}

/// What a tile is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tile {
    /// Nothing is in the way.
    Floor,
    /// A wall without anything special.
    Wall,
    /// A wall with a lever, and whether that was pulled.
    Lever(bool),
    /// The wall with the stairs.
    Stairs,
    /// The gate, and how far it is open, from 0 to 1.
    Gate(f32),
    /// The door, and how far it is open.
    Door(f32),
}

/// Something worth telling the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The gate is closed.
    GateClosed,
    /// The lever was pulled.
    LeverPulled,
    /// The key was found.
    KeyFound,
    /// The door is locked.
    DoorLocked,
    /// The door opens.
    DoorOpened,
    /// The player is out.
    Escaped,
}

/// A dungeon with a player in it.
pub struct World {
    /// The dungeon.
    pub level: Level,
    /// What each tile is, row by row.
    tiles: Vec<Tile>,
    /// Which tiles the player has seen, row by row.
    pub seen: Vec<bool>,
    /// Where the player is, in tiles.
    pub position: Pos2,
    /// Where the player looks, in radians from the right to the bottom of the map.
    pub angle: f32,
    /// What was done.
    pub progress: Progress,
    /// Whether the door was unlocked.
    is_unlocked: bool,
    /// Whether the player is out.
    pub has_escaped: bool,
    /// Seconds since the beginning.
    pub time: f32,
}

impl World {
    /// Puts the player at the start, looking into the first passage.
    pub fn new(level: Level) -> Self {
        let mut tiles: Vec<_> = level
            .walls()
            .into_iter()
            .map(|is_wall| if is_wall { Tile::Wall } else { Tile::Floor })
            .collect();
        let width = level.tiles();
        let mut put = |[x, y]: [usize; 2], tile| tiles[y * width + x] = tile;

        put(level.between(level.gate), Tile::Gate(0.0));
        put(level.between(level.door), Tile::Door(0.0));
        if let Some(wall) = level.end_wall(level.lever) {
            put(wall, Tile::Lever(false));
        }
        if let Some(wall) = level.end_wall(level.exit) {
            put(wall, Tile::Stairs);
        }

        let mut world = Self {
            position: center(level.tile(level.start)),
            seen: vec![false; tiles.len()],
            tiles,
            angle: 0.0,
            progress: Progress::default(),
            is_unlocked: false,
            has_escaped: false,
            time: 0.0,
            level,
        };
        let passage = world.level.end_wall(world.level.start);
        if let Some(wall) = passage {
            world.angle = (world.position - center(wall)).angle();
        }

        world
    }

    /// The index of a tile in the lists.
    const fn index(&self, [x, y]: [usize; 2]) -> usize {
        y * self.level.tiles() + x
    }

    /// What a tile is. Outside of the dungeon are only walls.
    pub fn tile(&self, tile: [usize; 2]) -> Tile {
        let is_inside = tile[0] < self.level.tiles();
        let tile = self.tiles.get(self.index(tile)).filter(|_| is_inside);

        tile.copied().unwrap_or(Tile::Wall)
    }

    /// What a tile looks like from its neighbour `from`. Lever and stairs are only on one side.
    pub fn side(&self, tile: [usize; 2], from: [usize; 2]) -> Tile {
        let level = &self.level;

        match self.tile(tile) {
            Tile::Lever(_) if from != level.tile(level.lever) => Tile::Wall,
            Tile::Stairs if from != level.tile(level.exit) => Tile::Wall,
            tile => tile,
        }
    }

    /// Remembers that the player has seen a tile.
    pub fn see(&mut self, tile: [usize; 2]) {
        let index = self.index(tile);
        if let Some(seen) = self.seen.get_mut(index) {
            *seen = true;
        }
    }

    /// Where the key is, until it was found.
    pub fn key(&self) -> Option<Pos2> {
        (!self.progress.key).then(|| center(self.level.tile(self.level.key)))
    }

    /// The direction in which the player looks.
    pub fn direction(&self) -> Vec2 {
        Vec2::angled(self.angle)
    }

    /// Lets some seconds pass. Returns what the player has to know.
    pub fn update(&mut self, motion: Motion, seconds: f32) -> Option<Notice> {
        if self.has_escaped {
            return None;
        }
        let seconds = seconds.clamp(0.0, LONGEST);
        self.time += seconds;

        self.open(seconds);
        self.angle += motion.turn * TURN * seconds;
        let obstacle = self.walk(motion, seconds);
        let touched = obstacle.and_then(|tile| self.touch(tile));

        touched.or_else(|| self.arrive())
    }

    /// Whether something is moving by itself.
    pub fn is_moving(&self) -> bool {
        let is_open = |tile: &Tile| match tile {
            Tile::Gate(open) => *open >= 1.0 || !self.progress.lever,
            Tile::Door(open) => *open >= 1.0 || !self.is_unlocked,
            _ => true,
        };

        !self.tiles.iter().all(is_open)
    }

    /// Moves gate and door upwards.
    fn open(&mut self, seconds: f32) {
        for tile in &mut self.tiles {
            if let Tile::Gate(open) = tile
                && self.progress.lever
            {
                *open = (*open + seconds / OPENING).min(1.0);
            } else if let Tile::Door(open) = tile
                && self.is_unlocked
            {
                *open = (*open + seconds / OPENING).min(1.0);
            }
        }
    }

    /// Walks as far as possible, also along walls. Returns what is in the way.
    fn walk(&mut self, motion: Motion, seconds: f32) -> Option<[usize; 2]> {
        let direction = self.direction();
        let wish = direction * motion.forward + right_of(direction) * motion.side;
        let step = wish / wish.length().max(1.0) * SPEED * seconds;

        let mut obstacle = None;
        for step in [vec2(step.x, 0.0), vec2(0.0, step.y)] {
            match self.obstacle(self.position + step) {
                Some(tile) if step != Vec2::ZERO => obstacle = obstacle.or(Some(tile)),
                _ => self.position += step,
            }
        }

        obstacle
    }

    /// The tile that keeps the player from being somewhere. The one right ahead counts first.
    fn obstacle(&self, position: Pos2) -> Option<[usize; 2]> {
        let offsets = [
            Vec2::ZERO,
            vec2(RADIUS, 0.0),
            vec2(-RADIUS, 0.0),
            vec2(0.0, RADIUS),
            vec2(0.0, -RADIUS),
            vec2(RADIUS, RADIUS),
            vec2(RADIUS, -RADIUS),
            vec2(-RADIUS, RADIUS),
            vec2(-RADIUS, -RADIUS),
        ];
        let tiles = offsets.map(|offset| tile_at(position + offset));

        tiles.into_iter().find(|tile| match self.tile(*tile) {
            Tile::Floor => false,
            Tile::Gate(open) | Tile::Door(open) => open < HEADROOM,
            _ => true,
        })
    }

    /// Walks against something. That is also how levers are pulled and doors are opened.
    fn touch(&mut self, tile: [usize; 2]) -> Option<Notice> {
        let index = self.index(tile);

        match self.side(tile, tile_at(self.position)) {
            Tile::Lever(false) => {
                self.tiles[index] = Tile::Lever(true);
                self.progress.lever = true;
                Some(Notice::LeverPulled)
            }
            Tile::Gate(_) if !self.progress.lever => Some(Notice::GateClosed),
            Tile::Door(_) if !self.progress.key => Some(Notice::DoorLocked),
            Tile::Door(_) if !self.is_unlocked => {
                self.is_unlocked = true;
                Some(Notice::DoorOpened)
            }
            _ => None,
        }
    }

    /// Takes the key or leaves the dungeon if the player is there.
    fn arrive(&mut self) -> Option<Notice> {
        if self
            .key()
            .is_some_and(|key| key.distance(self.position) < REACH)
        {
            self.progress.key = true;
            return Some(Notice::KeyFound);
        }

        if tile_at(self.position) == self.level.tile(self.level.exit) {
            self.has_escaped = true;
            return Some(Notice::Escaped);
        }

        None
    }
}

/// The direction to the right of another one.
pub fn right_of(direction: Vec2) -> Vec2 {
    vec2(-direction.y, direction.x)
}

/// The centre of a tile.
pub fn center(tile: [usize; 2]) -> Pos2 {
    let [x, y] = tile.map(|index| f32::from(u8::try_from(index).unwrap_or(u8::MAX)) + 0.5);

    pos2(x, y)
}

/// The tile at a position.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "positions are inside of the dungeon, and others count as the first tile"
)]
pub const fn tile_at(position: Pos2) -> [usize; 2] {
    [position.x as usize, position.y as usize]
}

#[cfg(test)]
mod tests {
    use retroui_app::Random;

    use super::*;
    use crate::Size;

    /// Walks straight to a position until something happens there, or it is reached.
    fn walk_to(world: &mut World, goal: Pos2) -> Option<Notice> {
        for _ in 0..1000 {
            let way = goal - world.position;
            if way.length() < 0.1 {
                return None;
            }

            world.angle = way.angle();
            let forward = Motion {
                forward: (way.length() * 5.0).min(1.0),
                ..Motion::default()
            };
            if let Some(notice) = world.update(forward, 0.03) {
                return Some(notice);
            }
        }

        panic!("there is something in the way");
    }

    /// Who follows the plan gets out, with everything in the right order.
    #[test]
    fn plans_lead_out() {
        let mut random = Random::new(1);
        let sizes = Size::ALL.into_iter().cycle().take(600);

        for size in sizes {
            let mut world = World::new(Level::new(size.cells(), &mut random));
            let plan = world.level.plan();
            let mut notices = Vec::new();

            for cell in plan.expect("there is a way") {
                let mut goal = center(world.level.tile(cell));
                while let Some(notice) = walk_to(&mut world, goal) {
                    notices.push(notice);
                    if notice == Notice::Escaped {
                        break;
                    }
                }

                if cell == world.level.lever && !world.progress.lever {
                    goal = center(world.level.end_wall(cell).expect("there is a wall"));
                    notices.extend(walk_to(&mut world, goal));
                }
            }

            assert_eq!(
                notices,
                [
                    Notice::LeverPulled,
                    Notice::KeyFound,
                    Notice::DoorOpened,
                    Notice::Escaped
                ]
            );
            assert!(world.time > 5.0);
        }
    }

    /// The lever can only be pulled from its own side, and neither it nor the stairs show on others.
    #[test]
    fn walls_have_two_sides() {
        let mut count = 0;

        for seed in 0..20 {
            let mut world = World::new(Level::new(6, &mut Random::new(seed)));
            let lever = world.level.lever;
            let wall = world.level.end_wall(lever).expect("there is a wall");
            let [x, y] = world.level.tile(lever);
            let behind = [(2 * wall[0]).checked_sub(x), (2 * wall[1]).checked_sub(y)];
            let [Some(x), Some(y)] = behind else {
                continue;
            };
            if world.tile([x, y]) != Tile::Floor {
                continue;
            }

            assert_eq!(world.side(wall, [x, y]), Tile::Wall);
            assert_eq!(
                world.side(wall, world.level.tile(lever)),
                Tile::Lever(false)
            );
            world.position = center([x, y]);
            world.angle = (center(wall) - world.position).angle();
            for _ in 0..100 {
                let forward = Motion {
                    forward: 1.0,
                    ..Motion::default()
                };
                world.update(forward, 0.03);
            }
            assert!(!world.progress.lever);
            count += 1;
        }

        assert!(count > 0, "some levers are between two passages");
    }

    /// Gate and door keep everybody out, and nobody gets into a wall.
    #[test]
    fn obstacles_hold() {
        let mut random = Random::new(5);
        let mut world = World::new(Level::new(5, &mut random));
        world.position = center(world.level.tile(world.level.gate[0]));
        let goal = center(world.level.tile(world.level.gate[1]));
        assert_eq!(walk_to(&mut world, goal), Some(Notice::GateClosed));
        world.position = center(world.level.tile(world.level.door[0]));
        let goal = center(world.level.tile(world.level.door[1]));
        assert_eq!(walk_to(&mut world, goal), Some(Notice::DoorLocked));

        for _ in 0..5000 {
            let [forward, side, turn] = [(); 3].map(|()| {
                let choice = u8::try_from(random.below(3)).expect("it is small");
                f32::from(choice) - 1.0
            });
            let motion = Motion {
                forward,
                side,
                turn,
            };
            world.update(motion, 1.0);
            assert_eq!(world.obstacle(world.position), None);
            assert!(world.progress.key || !world.has_escaped);
        }
    }
}
