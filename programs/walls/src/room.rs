//! The rules.

use retroui_app::Random;

/// Number of cells in a row, with the border.
pub const COLUMNS: usize = 26;
/// Number of rows, with the border.
pub const ROWS: usize = 18;
/// Edge length of a cell in pixels.
pub const CELL: usize = 16;
/// Diameter of a ball in pixels. It is smaller than a cell, so that balls fit everywhere.
pub const BALL: usize = 12;
/// How much of the room has to be filled, in percent.
pub const GOAL: usize = 75;
/// Walls grow by one cell after this many steps of the balls.
const GROWTH: usize = 8;
/// Number of cells inside of the border.
const INSIDE: usize = (COLUMNS - 2) * (ROWS - 2);

/// A ball. It moves by one pixel to the side and one up or down in every step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ball {
    /// Distance of its left edge from the left edge of the room, in pixels.
    pub x: usize,
    /// Distance of its upper edge from the upper edge of the room, in pixels.
    pub y: usize,
    /// Whether it moves to the right.
    right: bool,
    /// Whether it moves down.
    down: bool,
}

/// One end of a wall while it grows.
#[derive(Clone, Debug)]
struct Half {
    /// The cells it has reached. They are still open for balls.
    cells: Vec<usize>,
    /// The cell it reaches next.
    next: usize,
    /// Difference between the numbers of its cells.
    step: isize,
}

/// Something that ends the usual course of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// Enough of the room was filled, and the next level has begun.
    NextLevel,
    /// A ball has hit a growing wall for the last time.
    Over,
}

/// The room with everything in it. Cells are counted row by row. The border is always filled, so that
/// all neighbours of open cells exist.
pub struct Room {
    /// Which cells are filled.
    filled: Vec<bool>,
    /// The balls.
    balls: Vec<Ball>,
    /// The ends of the wall that still grow.
    halves: Vec<Half>,
    /// Steps until the wall grows again.
    pause: usize,
    /// How many hits are left. The game is over without any.
    lives: usize,
    /// The level, from 1 on.
    level: usize,
    /// Places the balls.
    random: Random,
}

impl Room {
    /// The first level.
    pub fn new(random: Random) -> Self {
        let mut room = Self {
            filled: Vec::new(),
            balls: Vec::new(),
            halves: Vec::new(),
            pause: GROWTH,
            lives: 0,
            level: 0,
            random,
        };
        room.start_level();

        room
    }

    /// The balls.
    pub fn balls(&self) -> &[Ball] {
        &self.balls
    }

    /// How many hits are left.
    pub const fn lives(&self) -> usize {
        self.lives
    }

    /// The level, from 1 on.
    pub const fn level(&self) -> usize {
        self.level
    }

    /// Whether the last life is lost.
    pub const fn is_over(&self) -> bool {
        self.lives == 0
    }

    /// Whether a wall grows at the moment.
    pub const fn is_building(&self) -> bool {
        !self.halves.is_empty()
    }

    /// Whether balls cannot get into a cell.
    pub fn is_filled(&self, cell: usize) -> bool {
        self.filled[cell]
    }

    /// The cells of the growing wall.
    pub fn growing(&self) -> impl Iterator<Item = usize> {
        self.halves.iter().flat_map(|half| &half.cells).copied()
    }

    /// How much of the room is filled, in percent and rounded down.
    pub fn percent(&self) -> usize {
        let open = self.filled.iter().filter(|filled| !**filled).count();

        (INSIDE - open) * 100 / INSIDE
    }

    /// Starts a wall in an open cell, unless there is one that still grows. Returns whether it
    /// does.
    pub fn build(&mut self, cell: usize, vertical: bool) -> bool {
        if self.is_over() || self.is_building() || self.filled[cell] {
            return false;
        }

        let step = if vertical { COLUMNS.cast_signed() } else { 1 };
        let half = |cells: &[usize], step: isize| Half {
            cells: cells.into(),
            next: cell.wrapping_add_signed(step),
            step,
        };
        self.halves = vec![half(&[cell], -step), half(&[], step)];
        self.pause = GROWTH;

        true
    }

    /// Moves the balls by one pixel each, and lets the wall grow from time to time.
    pub fn step(&mut self) -> Option<Notice> {
        if self.is_over() {
            return None;
        }

        for index in 0..self.balls.len() {
            self.balls[index] = self.moved(self.balls[index]);
        }
        // What is left of the wall after this can be filled, because no ball is there.
        self.break_wall();
        if self.is_over() {
            return Some(Notice::Over);
        }

        self.pause -= 1;
        if self.pause == 0 {
            self.pause = GROWTH;
            self.grow();
        }
        if self.percent() < GOAL {
            return None;
        }
        self.start_level();

        Some(Notice::NextLevel)
    }

    /// Empties the room for the next level, which has one more ball.
    fn start_level(&mut self) {
        let is_border = |cell| {
            let (column, row) = (cell % COLUMNS, cell / COLUMNS);
            column == 0 || row == 0 || column == COLUMNS - 1 || row == ROWS - 1
        };

        self.level += 1;
        self.filled = (0..COLUMNS * ROWS).map(is_border).collect();
        self.halves.clear();
        self.balls = (0..=self.level).map(|_| ball(&mut self.random)).collect();
        self.lives = self.balls.len() + 1;
    }

    /// A ball after one step. It turns around where something is in the way.
    fn moved(&self, mut ball: Ball) -> Ball {
        let is_free = |x, y| !covered(x, y).into_iter().any(|cell| self.filled[cell]);

        let x = advance(ball.x, ball.right);
        if is_free(x, ball.y) {
            ball.x = x;
        } else {
            ball.right = !ball.right;
        }

        let y = advance(ball.y, ball.down);
        if is_free(ball.x, y) {
            ball.y = y;
        } else {
            ball.down = !ball.down;
        }

        ball
    }

    /// Takes away each half of the wall that a ball touches, and a life for it.
    fn break_wall(&mut self) {
        let touched: Vec<_> = self
            .balls
            .iter()
            .flat_map(|ball| covered(ball.x, ball.y))
            .collect();
        let before = self.halves.len();

        self.halves
            .retain(|half| !half.cells.iter().any(|cell| touched.contains(cell)));
        self.lives = self.lives.saturating_sub(before - self.halves.len());
    }

    /// Lets both halves of the wall grow by one cell. Those that have arrived become solid.
    fn grow(&mut self) {
        let (arrived, growing): (Vec<_>, Vec<_>) = std::mem::take(&mut self.halves)
            .into_iter()
            .partition(|half| self.filled[half.next]);

        self.halves = growing;
        for half in &mut self.halves {
            half.cells.push(half.next);
            half.next = half.next.wrapping_add_signed(half.step);
        }

        if !arrived.is_empty() {
            for cell in arrived.into_iter().flat_map(|half| half.cells) {
                self.filled[cell] = true;
            }
            self.fill();
        }
    }

    /// Fills everything that no ball can reach.
    fn fill(&mut self) {
        let mut reached = vec![false; self.filled.len()];
        let mut open: Vec<_> = self
            .balls
            .iter()
            .flat_map(|ball| covered(ball.x, ball.y))
            .collect();

        while let Some(cell) = open.pop() {
            if self.filled[cell] || std::mem::replace(&mut reached[cell], true) {
                continue;
            }
            open.extend([cell - 1, cell + 1, cell - COLUMNS, cell + COLUMNS]);
        }

        self.filled = reached.into_iter().map(|reached| !reached).collect();
    }
}

/// A ball somewhere in an empty room.
fn ball(random: &mut Random) -> Ball {
    let mut place = |cells: usize| CELL + random.below((cells - 2) * CELL - BALL + 1);

    Ball {
        x: place(COLUMNS),
        y: place(ROWS),
        right: random.below(2) == 0,
        down: random.below(2) == 0,
    }
}

/// A coordinate after one step. The border keeps it above zero.
const fn advance(coordinate: usize, forward: bool) -> usize {
    if forward {
        coordinate + 1
    } else {
        coordinate - 1
    }
}

/// The cells below the corners of a ball at this place, which are all it touches.
fn covered(x: usize, y: usize) -> [usize; 4] {
    let cell = |x: usize, y: usize| y / CELL * COLUMNS + x / CELL;
    let (right, bottom) = (x + BALL - 1, y + BALL - 1);

    [
        cell(x, y),
        cell(right, y),
        cell(x, bottom),
        cell(right, bottom),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cell in a column and row.
    const fn at(column: usize, row: usize) -> usize {
        row * COLUMNS + column
    }

    /// A ball at the corner of a cell, on its way down to the right.
    const fn ball_at(column: usize, row: usize) -> Ball {
        Ball {
            x: column * CELL,
            y: row * CELL,
            right: true,
            down: true,
        }
    }

    /// The first level with these balls.
    fn room(balls: &[Ball]) -> Room {
        let mut room = Room::new(Random::new(1));
        room.balls = balls.into();

        room
    }

    /// Takes steps until no wall grows any more.
    fn finish(room: &mut Room) {
        while room.is_building() {
            assert_eq!(room.step(), None);
        }
    }

    /// Balls keep moving, and never get into anything solid while walls are built around them.
    #[test]
    fn balls_stay_in_the_room() {
        let mut random = Random::new(5);
        let mut room = Room::new(Random::new(2));

        for _ in 0..50_000 {
            let before = room.balls.clone();
            room.build(random.below(COLUMNS * ROWS), random.below(2) == 0);
            if room.step().is_some() {
                room = Room::new(Random::new(random.bits()));
                continue;
            }

            for (ball, before) in room.balls.iter().zip(before) {
                let cells = covered(ball.x, ball.y);
                assert!(!cells.into_iter().any(|cell| room.filled[cell]));
                assert_ne!(*ball, before);
            }
        }
    }

    /// A wall divides the room. Only the part without a ball is filled.
    #[test]
    fn empty_parts_are_filled() {
        let mut room = room(&[ball_at(20, 8)]);
        assert_eq!(room.percent(), 0);
        assert!(!room.build(at(0, 5), true), "the border");
        assert!(room.build(at(6, 8), true));
        assert!(!room.build(at(10, 8), true), "one at a time");

        finish(&mut room);
        assert!((1..ROWS - 1).all(|row| room.filled[at(6, row)] && room.filled[at(1, row)]));
        assert!(!room.filled[at(7, 8)]);
        assert_eq!(room.percent(), 25);
        assert_eq!(room.lives(), 3);

        // With a ball on each side, only the wall itself counts.
        room.balls.push(ball_at(8, 8));
        assert!(room.build(at(14, 2), true));
        finish(&mut room);
        assert!(room.filled[at(14, 2)]);
        assert!(!room.filled[at(13, 2)] && !room.filled[at(15, 2)]);
    }

    /// A ball breaks only the half of the wall it hits. The game ends with the last life.
    #[test]
    fn hits_cost_a_life() {
        let mut room = room(&[ball_at(3, 6)]);
        // It gets to row 8 in column 5, where the left half is by then.
        assert!(room.build(at(7, 8), false));
        while room.halves.len() == 2 {
            assert_eq!(room.step(), None);
        }
        assert_eq!(room.lives(), 2);
        assert_eq!(room.halves[0].step, 1);

        finish(&mut room);
        assert!(!room.filled[at(7, 8)]);
        assert!(room.filled[at(8, 8)] && room.filled[at(COLUMNS - 2, 8)]);
        assert_eq!(room.lives(), 2);

        room.lives = 1;
        let ball = room.balls[0];
        assert!(room.build(covered(ball.x, ball.y)[0], false));
        assert_eq!(room.step(), Some(Notice::Over));
        assert!(room.is_over());
        assert!(!room.build(at(20, 2), false));
        assert_eq!(room.step(), None);
    }

    /// With enough filled, the next level has one more ball in an empty room.
    #[test]
    fn levels_follow() {
        let mut room = room(&[ball_at(23, 8)]);
        assert!(room.build(at(19, 8), true));
        let notice = (0..1000).find_map(|_| room.step());

        assert_eq!(notice, Some(Notice::NextLevel));
        assert_eq!((room.level(), room.percent()), (2, 0));
        assert_eq!((room.balls().len(), room.lives()), (3, 4));
        assert!(!room.is_building());
    }
}
