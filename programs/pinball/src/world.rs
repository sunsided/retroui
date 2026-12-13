//! The rules: how the ball moves, and what gives points.

use std::f32::consts::PI;

use retroui_app::{Pos2, Random, Vec2, pos2, vec2};

use crate::table::{
    self, AXES, BALL, BUMPER, BUMPERS, FLIPPER, Kind, LANE, LIGHT, LIGHTS, PLUNGER, PULL, SIZE,
    THICKNESS, WALL, Wall, closest,
};

/// Seconds between two steps. The ball moves less than its radius in that time.
pub const STEP: f32 = 1.0 / 300.0;
/// The balls of a game.
pub const BALLS: usize = 3;
/// The largest multiplier.
pub const MAX_MULTIPLIER: usize = 5;

/// How the table pulls the ball down, in pixels per second squared.
const GRAVITY: f32 = 500.0;
/// The fastest ball, in pixels per second.
const MAX_SPEED: f32 = 1000.0;
/// How much of its speed the ball keeps at a wall.
const BOUNCE: f32 = 0.45;
/// Slower balls do not bounce at all, so that they come to rest.
const SOFT: f32 = 40.0;
/// The highest speed after a bumper.
const BUMPER_KICK: f32 = 380.0;
/// The highest speed after a slingshot.
const SLINGSHOT_KICK: f32 = 300.0;
/// How fast flippers turn, in radians per second.
const TURN: f32 = 12.0;
/// The angle of a resting flipper below the horizontal. A raised one is as far above it.
const ANGLE: f32 = 0.5;
/// The speed of a ball after a short and a long pull of the plunger.
const LAUNCH: [f32; 2] = [350.0, 900.0];
/// Seconds until the plunger is pulled completely.
const PULL_TIME: f32 = 1.2;
/// Seconds that something glows after a hit.
const GLOW: f32 = 0.12;
/// Seconds without motion after which the table gives the ball a push.
const PATIENCE: f32 = 3.0;

/// What the player holds down.
#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    /// The flippers, the left one first.
    pub flippers: [bool; 2],
    /// The plunger.
    pub plunger: bool,
}

/// What the player should know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The last ball is gone.
    Over,
}

/// The ball.
#[derive(Clone, Copy, Debug)]
struct Ball {
    /// Its centre.
    position: Pos2,
    /// In pixels per second.
    velocity: Vec2,
}

impl Ball {
    /// A ball above the plunger.
    const START: Self = Self {
        position: pos2(285.0, PLUNGER - BALL),
        velocity: Vec2::ZERO,
    };

    /// Keeps the ball `reach` away from a point of something that moves with `surface`. Returns the
    /// direction away from it and how hard the ball has hit, if it has.
    fn collide(&mut self, point: Pos2, reach: f32, surface: Vec2) -> Option<(Vec2, f32)> {
        let offset = self.position - point;
        let distance = offset.length();
        if distance >= reach || distance <= f32::EPSILON {
            return None;
        }

        let away = offset / distance;
        self.position = point + away * reach;

        let impact = -(self.velocity - surface).dot(away);
        if impact > 0.0 {
            let bounce = if impact < SOFT { 0.0 } else { BOUNCE };
            self.velocity += away * impact * (1.0 + bounce);
        }

        Some((away, impact))
    }

    /// Makes sure that the ball leaves in a direction with about this speed. No two kicks are the
    /// same, or the slingshots could pass the ball to each other forever.
    fn kick(&mut self, away: Vec2, speed: f32, random: &mut Random) {
        let strength = [0.7, 0.8, 0.9, 1.0][random.below(4)];
        let missing = speed * strength - self.velocity.dot(away);

        self.velocity += away * missing.max(0.0);
    }
}

/// The state of a game.
pub struct World {
    /// All walls.
    walls: Vec<Wall>,
    /// The ball.
    ball: Ball,
    /// How far each flipper is raised, from 0 to 1.
    flippers: [f32; 2],
    /// How far the plunger is pulled, from 0 to 1.
    plunger: f32,
    /// The points.
    score: usize,
    /// What all points are multiplied with, until the ball is lost.
    multiplier: usize,
    /// The number of the ball, from 1 on. Larger than [`BALLS`] when the game is over.
    number: usize,
    /// Whether the next ball does not count.
    has_extra: bool,
    /// Which lights at the top are on.
    lights: [bool; 3],
    /// Which targets are down.
    down: [bool; 6],
    /// Seconds for which the bumpers, then the slingshots, still glow.
    glow: [f32; 5],
    /// Seconds since the ball has moved.
    idle: f32,
    /// Varies the kicks.
    random: Random,
}

impl World {
    /// A new game.
    pub fn new(random: Random) -> Self {
        Self {
            walls: table::walls(),
            ball: Ball::START,
            flippers: [0.0; 2],
            plunger: 0.0,
            score: 0,
            multiplier: 1,
            number: 1,
            has_extra: false,
            lights: [false; 3],
            down: [false; 6],
            glow: [0.0; 5],
            idle: 0.0,
            random,
        }
    }

    /// The centre of the ball.
    pub const fn ball(&self) -> Pos2 {
        self.ball.position
    }

    /// How far each flipper is raised, from 0 to 1.
    pub const fn flippers(&self) -> [f32; 2] {
        self.flippers
    }

    /// The height of the plunger.
    pub fn plunger(&self) -> f32 {
        PLUNGER + self.plunger * PULL
    }

    /// The points.
    pub const fn score(&self) -> usize {
        self.score
    }

    /// What all points are multiplied with.
    pub const fn multiplier(&self) -> usize {
        self.multiplier
    }

    /// The number of the ball, from 1 to [`BALLS`].
    pub fn number(&self) -> usize {
        self.number.min(BALLS)
    }

    /// Whether the next ball does not count.
    pub const fn has_extra(&self) -> bool {
        self.has_extra
    }

    /// Which lights at the top are on.
    pub const fn lights(&self) -> [bool; 3] {
        self.lights
    }

    /// Which targets are down.
    pub const fn down(&self) -> [bool; 6] {
        self.down
    }

    /// Which bumpers, then which slingshots, have just hit the ball.
    pub fn glow(&self) -> [bool; 5] {
        self.glow.map(|time| time > 0.0)
    }

    /// Whether all balls are gone.
    pub const fn is_over(&self) -> bool {
        self.number > BALLS
    }

    /// Whether the ball lies on the plunger.
    pub fn is_ready(&self) -> bool {
        let Ball { position, velocity } = self.ball;

        position.x > LANE && position.y > PLUNGER - 2.0 * BALL && velocity.length() < SOFT
    }

    /// Lets one [`STEP`] pass.
    pub fn step(&mut self, controls: Controls) -> Option<Notice> {
        if self.is_over() {
            return None;
        }

        self.glow = self.glow.map(|time| (time - STEP).max(0.0));
        self.move_plunger(controls.plunger);
        self.move_ball();

        self.hit_walls();
        self.hit_bumpers();
        self.hit_targets();
        self.hit_flippers(controls.flippers);
        self.switch_lights();
        self.push_resting_ball(controls.flippers);

        self.drain()
    }

    /// Pulls the plunger, or lets it go.
    fn move_plunger(&mut self, is_pulled: bool) {
        if is_pulled {
            self.plunger = (self.plunger + STEP / PULL_TIME).min(1.0);
            return;
        }

        if self.plunger > 0.0 && self.is_ready() {
            let [short, long] = LAUNCH;
            self.ball.position.y = PLUNGER - BALL;
            self.ball.velocity = vec2(0.0, -short - (long - short) * self.plunger);
        }
        self.plunger = 0.0;
    }

    /// Moves the ball freely, and stops it on the plunger.
    fn move_ball(&mut self) {
        self.ball.velocity.y += GRAVITY * STEP;

        let speed = self.ball.velocity.length();
        if speed > MAX_SPEED {
            self.ball.velocity *= MAX_SPEED / speed;
        }
        self.ball.position += self.ball.velocity * STEP;

        if self.ball.position.x > LANE {
            let floor = pos2(self.ball.position.x, self.plunger());
            // There is nothing below the plunger, however fast the ball comes back.
            self.ball.position.y = self.ball.position.y.min(floor.y - 0.1);
            self.ball.collide(floor, BALL, Vec2::ZERO);
        }
    }

    /// Bounces off the walls.
    fn hit_walls(&mut self) {
        for Wall { ends, kind } in &self.walls {
            let point = closest(*ends, self.ball.position);

            match kind {
                Kind::Plain => {
                    self.ball.collide(point, BALL + WALL, Vec2::ZERO);
                }
                Kind::Gate => {
                    if self.ball.position.x < LANE && self.ball.velocity.x > 0.0 {
                        self.ball.collide(point, BALL + WALL, Vec2::ZERO);
                    }
                }
                Kind::Slingshot(side) => {
                    let hit = self.ball.collide(point, BALL + WALL, Vec2::ZERO);
                    if let Some((away, _)) = hit.filter(|(_, impact)| *impact > SOFT) {
                        self.ball.kick(away, SLINGSHOT_KICK, &mut self.random);
                        self.glow[BUMPERS.len() + side] = GLOW;
                        self.score += 10 * self.multiplier;
                    }
                }
            }
        }
    }

    /// Bounces off the bumpers, which kick.
    fn hit_bumpers(&mut self) {
        for (bumper, glow) in BUMPERS.into_iter().zip(&mut self.glow) {
            if let Some((away, _)) = self.ball.collide(bumper, BALL + BUMPER, Vec2::ZERO) {
                self.ball.kick(away, BUMPER_KICK, &mut self.random);
                *glow = GLOW;
                self.score += 100 * self.multiplier;
            }
        }
    }

    /// Bounces off the targets that stand, which then go down. They come back together.
    fn hit_targets(&mut self) {
        for (target, is_down) in table::targets().into_iter().zip(&mut self.down) {
            let point = target.clamp(self.ball.position);

            if !*is_down && self.ball.collide(point, BALL, Vec2::ZERO).is_some() {
                *is_down = true;
                self.score += 500 * self.multiplier;
            }
        }

        if self.down == [true; 6] {
            self.down = [false; 6];
            self.has_extra = true;
            self.score += 5000 * self.multiplier;
        }
    }

    /// Turns the flippers, which take the ball with them.
    fn hit_flippers(&mut self, are_held: [bool; 2]) {
        for (side, is_held) in are_held.into_iter().enumerate() {
            let before = self.flippers[side];
            let step = TURN * STEP / (2.0 * ANGLE);
            let after = if is_held {
                before + step
            } else {
                before - step
            };
            self.flippers[side] = after.clamp(0.0, 1.0);

            let axis = AXES[side];
            let end = flipper_end(side, self.flippers[side]);
            let point = closest([axis, end], self.ball.position);
            // Where that point was before this step.
            let part = (point - axis).length() / FLIPPER;
            let old = axis + (flipper_end(side, before) - axis) * part;

            self.ball
                .collide(point, BALL + THICKNESS, (point - old) / STEP);
        }
    }

    /// Switches a light on when the ball passes it. All of them raise the multiplier.
    fn switch_lights(&mut self) {
        for (place, is_on) in LIGHTS.into_iter().zip(&mut self.lights) {
            if !*is_on && self.ball.position.distance(place) < LIGHT {
                *is_on = true;
                self.score += 250 * self.multiplier;
            }
        }

        if self.lights == [true; 3] {
            self.lights = [false; 3];
            self.multiplier = (self.multiplier + 1).min(MAX_MULTIPLIER);
        }
    }

    /// Pushes a ball that lies somewhere without the player holding it there.
    fn push_resting_ball(&mut self, flippers: [bool; 2]) {
        let is_resting = self.ball.velocity.length() < SOFT
            && self.ball.position.x < LANE
            && flippers == [false; 2];
        self.idle = if is_resting { self.idle + STEP } else { 0.0 };

        if self.idle > PATIENCE {
            let side = if self.random.below(2) == 0 { -1.0 } else { 1.0 };
            self.ball.velocity = vec2(side * 150.0, -200.0);
        }
    }

    /// Takes the next ball if this one is lost.
    fn drain(&mut self) -> Option<Notice> {
        if self.ball.position.y < SIZE.y + BALL {
            return None;
        }

        self.ball = Ball::START;
        self.multiplier = 1;
        self.lights = [false; 3];
        if self.has_extra {
            self.has_extra = false;
        } else {
            self.number += 1;
        }

        self.is_over().then_some(Notice::Over)
    }

    /// Starts a game whose ball is somewhere else.
    #[cfg(test)]
    fn with_ball(position: Pos2, velocity: Vec2) -> Self {
        let mut world = Self::new(Random::new(1));
        world.ball = Ball { position, velocity };

        world
    }
}

/// Where a flipper ends that is raised by `raised`, from 0 to 1.
pub fn flipper_end(side: usize, raised: f32) -> Pos2 {
    let angle = ANGLE * (1.0 - 2.0 * raised);
    let angle = if side == 0 { angle } else { PI - angle };

    AXES[side] + Vec2::angled(angle) * FLIPPER
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lets some seconds pass with the same controls.
    fn wait(world: &mut World, seconds: f32, controls: Controls) {
        let mut time = 0.0;

        while time < seconds {
            world.step(controls);
            time += STEP;
        }
    }

    /// The ball waits for the player. A long pull brings it to the table, a short one does not.
    #[test]
    fn plunger_launches() {
        let pull = Controls {
            plunger: true,
            ..Controls::default()
        };

        for (seconds, is_enough) in [(0.1, false), (1.5, true)] {
            let mut world = World::new(Random::new(1));
            wait(&mut world, 2.0, Controls::default());
            assert!(world.is_ready());
            wait(&mut world, seconds, pull);
            assert!(world.is_ready());

            let mut is_in = false;
            for _ in 0..300 {
                world.step(Controls::default());
                is_in |= world.ball().x < LANE - BALL;
            }
            assert_eq!(is_in, is_enough);
        }
    }

    /// A raised flipper sends the ball up, a resting one lets it roll out.
    #[test]
    fn flippers_hit() {
        for side in 0..2 {
            let end = flipper_end(side, 0.0);
            let middle = AXES[side] + (end - AXES[side]) * 0.8;
            let above = middle - vec2(0.0, BALL + THICKNESS + 2.0);
            let mut controls = Controls::default();

            let mut world = World::with_ball(above, Vec2::ZERO);
            wait(&mut world, 2.0, controls);
            assert_eq!(world.number, 2);

            controls.flippers[side] = true;
            let mut world = World::with_ball(above, Vec2::ZERO);
            let mut highest = above.y;
            for _ in 0..300 {
                world.step(controls);
                highest = highest.min(world.ball().y);
            }
            assert!(highest < 250.0, "{side}: {highest}");
        }
    }

    /// All targets give an extra ball, and all lights a multiplier, which is lost with the ball.
    #[test]
    fn goals_have_rewards() {
        let mut world = World::new(Random::new(1));
        for target in table::targets() {
            world.ball.position = target.center();
            world.ball.velocity = Vec2::ZERO;
            world.ball.position.x += if target.center().x < 100.0 { 6.0 } else { -6.0 };
            world.hit_targets();
        }
        assert_eq!((world.score, world.down), (8000, [false; 6]));
        assert!(world.has_extra);

        for light in LIGHTS {
            world.ball.position = light;
            world.switch_lights();
        }
        assert_eq!((world.multiplier, world.lights), (2, [false; 3]));

        for number in 1..=BALLS {
            assert_eq!(world.number, number);
            world.ball.position = pos2(140.0, SIZE.y + BALL);
            let notice = world.step(Controls::default());
            assert_eq!(notice, (number == BALLS).then_some(Notice::Over));
            assert_eq!(world.multiplier, 1);
            if number == 1 {
                assert_eq!(world.number, 1, "the extra ball does not count");
                world.ball.position = pos2(140.0, SIZE.y + BALL);
                world.step(Controls::default());
            }
        }
    }

    /// Whatever the player does, the ball stays on the table, and is lost some time.
    #[test]
    fn games_end() {
        for seed in 0..40 {
            let mut random = Random::new(seed);
            let mut world = World::new(Random::new(seed));
            let mut controls = Controls::default();
            let mut steps = 0;

            while !world.is_over() {
                if steps % 30 == 0 {
                    controls = Controls {
                        flippers: [0, 1].map(|_| random.below(3) == 0),
                        plunger: random.below(8) != 0,
                    };
                }
                world.step(controls);
                steps += 1;

                let ball = world.ball();
                assert!(ball.x > 4.0 && ball.x < 296.0 && ball.y > 4.0, "{ball}");
                assert!(steps < 300 * 60 * 20, "{seed}: {ball}");
            }
            assert!(world.score > 0);
        }
    }
}
