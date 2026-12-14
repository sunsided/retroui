//! The rules: birds fly over the moor, and the player has some time and a gun with a few shells.

use retroui_app::{Pos2, Random, pos2};

use crate::{bird::Pose, scene::Scene};

/// Width of the part of the moor that the player sees, in pixels.
pub const WIDTH: u16 = 576;
/// Its height.
pub const HEIGHT: u16 = 360;
/// How far the player can look to the right.
const SCROLL: u16 = 640;
/// How fast the view moves, in pixels per second.
const SCROLL_SPEED: f32 = 420.0;
/// How many shells the gun holds.
pub const SHELLS: usize = 8;
/// How many steps there are in a second.
pub const RATE: u16 = 60;
/// How long a game is, in seconds.
pub const SECONDS: u16 = 90;
/// How many birds there are at most.
const BIRDS: usize = 11;
/// One in so many steps brings a new bird, as long as there is room.
const RARITY: usize = 30;
/// How fast a bird that was hit falls faster, in pixels per second squared.
const GRAVITY: f32 = 420.0;
/// How many seconds the points of a hit are shown.
const NOTE: f32 = 0.9;

/// How far away something is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Depth {
    /// Small birds in front of the hills.
    Far,
    /// Birds above the meadow.
    Middle,
    /// Large birds close by.
    Near,
}

impl Depth {
    /// All of them, beginning far away.
    pub const ALL: [Self; 3] = [Self::Far, Self::Middle, Self::Near];

    /// The place in [`Depth::ALL`].
    pub const fn index(self) -> usize {
        match self {
            Self::Far => 0,
            Self::Middle => 1,
            Self::Near => 2,
        }
    }

    /// How far it moves when the view moves by a pixel.
    pub const fn speed(self) -> f32 {
        match self {
            Self::Far => 0.4,
            Self::Middle => 0.7,
            Self::Near => 1.0,
        }
    }

    /// How wide the moor is there.
    pub const fn width(self) -> u16 {
        WIDTH
            + match self {
                Self::Far => SCROLL / 10 * 4,
                Self::Middle => SCROLL / 10 * 7,
                Self::Near => SCROLL,
            }
    }

    /// Width and height of the image of a bird.
    pub const fn size(self) -> u16 {
        match self {
            Self::Far => 26,
            Self::Middle => 42,
            Self::Near => 66,
        }
    }

    /// What a bird is worth.
    pub const fn points(self) -> u32 {
        match self {
            Self::Far => 25,
            Self::Middle => 10,
            Self::Near => 5,
        }
    }
}

/// A bird. Places are those of its layer, so they do not depend on the view.
pub struct Bird {
    /// How far away it is.
    pub depth: Depth,
    /// Its centre.
    pub place: Pos2,
    /// How fast it flies to the right, in pixels per second.
    speed: f32,
    /// The height around which it flies.
    level: f32,
    /// For how many seconds it exists.
    age: f32,
    /// How fast it falls, if it was hit.
    fall: Option<f32>,
}

impl Bird {
    /// Whether it flies to the left.
    pub fn is_to_left(&self) -> bool {
        self.speed < 0.0
    }

    /// What it looks like now.
    pub fn pose(&self) -> Pose {
        let beat = (self.age * 2.6).fract();

        match (self.fall, beat) {
            (Some(_), _) => Pose::Hit,
            (_, ..0.25) => Pose::Up,
            (_, 0.5..0.75) => Pose::Down,
            _ => Pose::Level,
        }
    }

    /// Lets it fly or fall for a moment.
    fn advance(&mut self, time: f32) {
        self.age += time;
        self.place.x += self.speed * time;

        if let Some(fall) = &mut self.fall {
            *fall += GRAVITY * time;
            self.place.y += *fall * time;
        } else {
            self.place.y = self.level + 11.0 * (self.age * 1.7).sin();
        }
    }

    /// Whether it has left the moor.
    fn is_gone(&self) -> bool {
        let half = f32::from(self.depth.size()) / 2.0;
        let is_outside = if self.is_to_left() {
            self.place.x < -half
        } else {
            self.place.x > f32::from(self.depth.width()) + half
        };

        is_outside || self.place.y > f32::from(HEIGHT) + half
    }

    /// Whether a point of its layer belongs to it, or almost.
    fn contains(&self, point: Pos2) -> bool {
        let size = f32::from(self.depth.size());
        let way = (point - self.place) / size;
        let (across, down) = (way.x / 0.46, way.y / 0.36);

        across * across + down * down <= 1.0
    }
}

/// The points of a hit, where they were made.
pub struct Note {
    /// How many.
    pub points: u32,
    /// How far away the bird was.
    pub depth: Depth,
    /// Where it was in its layer.
    pub place: Pos2,
    /// How many seconds it is still shown.
    left: f32,
}

/// What a shot did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shot {
    /// There was no shell.
    Empty,
    /// It hit nothing.
    Missed,
    /// It hit a bird.
    Hit,
}

/// A game.
pub struct World {
    /// All birds.
    pub birds: Vec<Bird>,
    /// The points that are shown.
    pub notes: Vec<Note>,
    /// How far the player looks to the right.
    pub scroll: f32,
    /// How many shells are in the gun.
    pub shells: usize,
    /// The points so far.
    pub score: u32,
    /// How many steps are left.
    left: u16,
    /// Makes the birds.
    random: Random,
}

impl World {
    /// A game with some birds, seen from the middle.
    pub fn new(random: Random) -> Self {
        let mut world = Self {
            birds: Vec::new(),
            notes: Vec::new(),
            scroll: f32::from(SCROLL) / 2.0,
            shells: SHELLS,
            score: 0,
            left: SECONDS * RATE,
            random,
        };
        while world.birds.len() < BIRDS / 2 {
            world.add_bird();
            let last = world.birds.len() - 1;
            let width = world.birds[last].depth.width();
            world.birds[last].place.x = world.between(0, width);
        }

        world
    }

    /// A random whole number from `from` up to `to`.
    fn between(&mut self, from: u16, to: u16) -> f32 {
        let part = self.random.below(usize::from(to - from) + 1);

        f32::from(from) + f32::from(u16::try_from(part).unwrap_or(0))
    }

    /// Lets a bird begin at one end of the moor.
    fn add_bird(&mut self) {
        let depth = Depth::ALL[self.random.below(3)];
        let half = f32::from(depth.size()) / 2.0;
        let (slowest, lowest) = match depth {
            Depth::Far => (45, 195),
            Depth::Middle => (70, 225),
            Depth::Near => (105, 250),
        };
        let speed = self.between(slowest, slowest * 2);
        let is_to_left = self.random.below(2) == 0;
        let level = self.between(50, lowest);
        let age = self.between(0, 100) / 10.0;

        self.birds.push(Bird {
            depth,
            place: if is_to_left {
                pos2(f32::from(depth.width()) + half, level)
            } else {
                pos2(-half, level)
            },
            speed: if is_to_left { -speed } else { speed },
            level,
            age,
            fall: None,
        });
    }

    /// How many seconds are left. The last one counts until it has passed.
    pub const fn seconds_left(&self) -> u16 {
        self.left.div_ceil(RATE)
    }

    /// Whether the time is up.
    pub const fn is_over(&self) -> bool {
        self.left == 0
    }

    /// Lets the birds fly for one step. The time of the player only passes if `counts` is true.
    /// Returns whether it has run out just now.
    pub fn step(&mut self, counts: bool) -> bool {
        let time = 1.0 / f32::from(RATE);
        for bird in &mut self.birds {
            bird.advance(time);
        }
        self.birds.retain(|bird| !bird.is_gone());
        for note in &mut self.notes {
            note.left -= time;
            note.place.y -= 30.0 * time;
        }
        self.notes.retain(|note| note.left > 0.0);

        if self.birds.len() < BIRDS && self.random.below(RARITY) == 0 {
            self.add_bird();
        }

        let was_over = self.is_over();
        if counts {
            self.left = self.left.saturating_sub(1);
        }

        self.is_over() && !was_over
    }

    /// Moves the view for one step: to the right for 1, and to the left for -1.
    pub fn look(&mut self, direction: f32) {
        let way = direction * SCROLL_SPEED / f32::from(RATE);

        self.scroll = (self.scroll + way).clamp(0.0, SCROLL.into());
    }

    /// Where a place of a layer is in the field.
    pub fn seen(&self, depth: Depth, place: Pos2) -> Pos2 {
        pos2(place.x - self.scroll * depth.speed(), place.y)
    }

    /// Shoots at a point of the field. The closest bird there is hit, unless something hides it.
    pub fn shoot(&mut self, point: Pos2, scene: &Scene) -> Shot {
        if self.shells == 0 {
            return Shot::Empty;
        }
        self.shells -= 1;

        for depth in Depth::ALL.into_iter().rev() {
            if scene.hides(depth, point, self.scroll) {
                continue;
            }
            let place = pos2(point.x + self.scroll * depth.speed(), point.y);
            let mut birds = self.birds.iter_mut();
            let Some(bird) = birds
                .find(|bird| bird.depth == depth && bird.fall.is_none() && bird.contains(place))
            else {
                continue;
            };

            bird.fall = Some(-60.0);
            bird.speed *= 0.4;
            self.score += depth.points();
            self.notes.push(Note {
                points: depth.points(),
                depth,
                place: bird.place,
                left: NOTE,
            });
            return Shot::Hit;
        }

        Shot::Missed
    }

    /// Fills the gun. Returns whether there was room.
    pub fn reload(&mut self) -> bool {
        let had_room = self.shells < SHELLS;
        self.shells = SHELLS;

        had_room
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game whose only bird is at this point of the field.
    fn world(depth: Depth, point: Pos2) -> World {
        let mut world = World::new(Random::new(1));
        world.birds.truncate(1);
        let x = point.x + world.scroll * depth.speed();
        world.birds[0] = Bird {
            depth,
            place: pos2(x, point.y),
            speed: 50.0,
            level: point.y,
            age: 0.0,
            fall: None,
        };

        world
    }

    /// Birds far away are worth more, and each one only once.
    #[test]
    fn hits() {
        let scene = Scene::new();
        let point = pos2(300.0, 60.0);
        for (depth, points) in Depth::ALL.into_iter().zip([25, 10, 5]) {
            let mut world = world(depth, point);
            assert_eq!(world.shoot(pos2(100.0, 60.0), &scene), Shot::Missed);
            assert_eq!(world.shoot(point, &scene), Shot::Hit, "{depth:?}");
            assert_eq!(world.shoot(point, &scene), Shot::Missed);
            assert_eq!((world.score, world.shells), (points, SHELLS - 3));
            assert_eq!((world.birds[0].pose(), world.notes.len()), (Pose::Hit, 1));

            // It falls until it is gone.
            for _ in 0..3 * RATE {
                world.step(false);
            }
            assert!(world.birds.iter().all(|bird| bird.fall.is_none()));
            assert!(world.notes.is_empty());
        }
    }

    /// What stands in front of a bird protects it, but not those that are closer.
    #[test]
    fn scenery_hides_birds() {
        let scene = Scene::new();
        // The bank at the bottom hides everything behind it.
        let point = pos2(300.0, 355.0);
        for (depth, shot) in Depth::ALL
            .into_iter()
            .zip([Shot::Missed, Shot::Missed, Shot::Hit])
        {
            assert_eq!(world(depth, point).shoot(point, &scene), shot, "{depth:?}");
        }
    }

    /// Without shells nothing happens, until the gun is filled again.
    #[test]
    fn shells() {
        let scene = Scene::new();
        let point = pos2(300.0, 60.0);
        let mut world = world(Depth::Near, point);
        assert!(!world.reload());
        for _ in 0..SHELLS {
            assert_eq!(world.shoot(pos2(10.0, 10.0), &scene), Shot::Missed);
        }
        assert_eq!(world.shoot(point, &scene), Shot::Empty);
        assert_eq!(world.score, 0);
        assert!(world.reload());
        assert_eq!(world.shoot(point, &scene), Shot::Hit);
    }

    /// The game ends once, birds keep coming, and the view stays inside of the moor.
    #[test]
    fn a_whole_game() {
        let mut world = World::new(Random::new(1));
        for _ in 0..RATE {
            assert!(!world.step(false));
        }
        assert_eq!(world.seconds_left(), SECONDS);

        for step in 1..=SECONDS * RATE {
            assert_eq!(world.step(true), step == SECONDS * RATE);
            assert!((1..=BIRDS).contains(&world.birds.len()));
        }
        assert!(world.is_over() && !world.step(true));

        for (direction, end) in [(1.0, f32::from(SCROLL)), (-1.0, 0.0)] {
            for _ in 0..3 * RATE {
                world.look(direction);
            }
            assert!((world.scroll - end).abs() < 0.01);
        }
    }
}
