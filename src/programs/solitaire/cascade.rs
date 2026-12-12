//! The reward for winning: all cards jump off the table and leave trails.

use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, Vec2, pos2, vec2};

use super::{
    cards,
    game::{Card, Suit},
};
use crate::random::Random;

/// Steps of the animation per second.
const RATE: f64 = 60.0;
/// Downwards acceleration in pixels per step and step.
const GRAVITY: f32 = 0.5;
/// How much of its speed a card keeps when it hits the ground.
const BOUNCE: f32 = -0.8;

/// A card in the air.
struct Flight {
    /// The card.
    card: Card,
    /// Its top left corner, relative to the table.
    position: Pos2,
    /// Its movement per step.
    velocity: Vec2,
}

/// The running animation.
pub struct Cascade {
    /// The cards that still lie on the foundations. The last one jumps next.
    waiting: Vec<(Card, Pos2)>,
    /// The card in the air.
    flight: Option<Flight>,
    /// Everywhere a card has been, in order.
    trail: Vec<(Card, Pos2)>,
    /// When the next step is due, in seconds.
    next_step: f64,
    /// Decides where the cards jump.
    random: Random,
}

impl Cascade {
    /// Starts with complete foundations, given by suit and place, at the time `now`.
    pub fn new(foundations: [(Suit, Pos2); 4], now: f64) -> Self {
        // The kings lie on top and jump first.
        let waiting = (1..=13)
            .flat_map(|rank| foundations.map(|(suit, place)| (Card { rank, suit }, place)))
            .collect();

        Self {
            waiting,
            flight: None,
            trail: Vec::new(),
            next_step: now,
            random: Random::from_clock(),
        }
    }

    /// Catches up with the time `now` on a table of the given size. Returns whether cards are
    /// left.
    pub fn advance(&mut self, now: f64, table: Vec2) -> bool {
        // After a pause, for example in a hidden browser tab, go on where it stopped.
        self.next_step = self.next_step.max(now - 0.1);

        while self.next_step <= now {
            self.next_step += 1.0 / RATE;

            if !self.step(table) {
                return false;
            }
        }

        true
    }

    /// Moves the flying card by one step, or launches the next one.
    fn step(&mut self, table: Vec2) -> bool {
        let Some(flight) = &mut self.flight else {
            let Some((card, position)) = self.waiting.pop() else {
                return false;
            };
            self.flight = Some(Flight {
                card,
                position,
                velocity: launch(&mut self.random),
            });
            return true;
        };

        self.trail.push((flight.card, flight.position.round()));
        flight.position += flight.velocity;
        flight.velocity.y += GRAVITY;

        let ground = table.y - cards::SIZE.y;
        if flight.position.y > ground {
            flight.position.y = ground;
            flight.velocity.y *= BOUNCE;
        }

        if flight.position.x < -cards::SIZE.x || flight.position.x > table.x {
            self.flight = None;
        }

        true
    }

    /// Draws the waiting cards and the trails on a table whose corner is at `origin`.
    pub fn paint(&self, painter: &Painter, origin: Pos2) {
        // Only the top card of each foundation is visible.
        let tops = &self.waiting[self.waiting.len().saturating_sub(4)..];
        let all = tops.iter().chain(&self.trail);
        let mut mesh = Mesh::default();
        let mut last = None;

        for (card, position) in all {
            if last != Some(*card) {
                painter.add(std::mem::take(&mut mesh));
                mesh.texture_id = cards::texture(painter.ctx(), Some(*card)).id();
                last = Some(*card);
            }

            mesh.add_rect_with_uv(
                Rect::from_min_size(origin + position.to_vec2(), cards::SIZE),
                Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        painter.add(mesh);
    }
}

/// A random jump to the left or right, fast enough to leave the table.
fn launch(random: &mut Random) -> Vec2 {
    let mut pick = |range: u16| f32::from(u16::try_from(random.below(range.into())).unwrap_or(0));
    let speed = 2.0 + pick(50) / 10.0;
    let direction = if pick(3) < 1.0 { 1.0 } else { -1.0 };

    vec2(speed * direction, -pick(60) / 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All cards leave even a wide table, one after the other.
    #[test]
    fn cascade_ends() {
        let places = Suit::ALL.map(|suit| (suit, pos2(300.0, 10.0)));
        let mut cascade = Cascade::new(places, 0.0);
        let mut steps = 0;

        while cascade.step(vec2(1200.0, 600.0)) {
            steps += 1;
            assert!(steps < 52 * 700, "a card never leaves");
        }

        assert_eq!(cascade.waiting.len(), 0);
        let ground = 600.0 - cards::SIZE.y;
        assert!(cascade.trail.iter().all(|(_, place)| place.y <= ground));
    }
}
