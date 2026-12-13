//! The rules.

use std::collections::VecDeque;

use retroui_app::Random;

/// Number of cells in a row, and of rows.
pub const SIZE: usize = 21;
/// How many cats the mouse can survive.
const LIVES: u8 = 3;
/// The largest number of cats at once.
const MAX_CATS: usize = 8;
/// Rows and columns between the edge and the blocks at first, with the border.
const RING: usize = 4;
/// Cats appear at least this many steps away from the mouse.
const DISTANCE: usize = 6;
/// The directions of cats as differences between the numbers of cells. The mouse only knows the
/// first four.
const STEPS: [isize; 8] = {
    let row = SIZE.cast_signed();
    [-row, -1, 1, row, -row - 1, -row + 1, row - 1, row + 1]
};

/// What is in a cell, besides animals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// Nothing.
    Free,
    /// The fixed edge of the field, all around it.
    Border,
    /// Something the mouse can push.
    Block,
    /// What has become of a cat.
    Cheese,
}

/// The ways of the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// To the row above.
    Up,
    /// To the column before.
    Left,
    /// To the next column.
    Right,
    /// To the row below.
    Down,
}

/// Something that ends the usual course of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// All cats were trapped, and the next level has begun.
    NextLevel,
    /// A cat has caught the mouse, which appears somewhere else.
    Caught,
    /// The same for the last time.
    Over,
}

/// The field with everything in it. Cells are counted row by row. The border keeps everyone inside, so
/// that all neighbours of other cells exist.
pub struct World {
    /// The contents of all cells.
    pub cells: Vec<Cell>,
    /// Where the mouse is.
    pub mouse: usize,
    /// Where the cats are.
    pub cats: Vec<usize>,
    /// How many lives are left. The game is over without any.
    pub lives: u8,
    /// The level, from 1 on.
    pub level: usize,
    /// How much cheese the mouse has eaten.
    pub eaten: usize,
    /// Places the animals.
    random: Random,
}

impl World {
    /// The first level: the mouse sits in the middle of the blocks, with a cat around them.
    pub fn new(random: Random) -> Self {
        let cell = |index: usize| {
            let (column, row) = (index % SIZE, index / SIZE);
            let edge = column.min(row).min(SIZE - 1 - column).min(SIZE - 1 - row);
            match edge {
                0 => Cell::Border,
                1..RING => Cell::Free,
                _ => Cell::Block,
            }
        };
        let mouse = SIZE * SIZE / 2;

        let mut world = Self {
            cells: (0..SIZE * SIZE).map(cell).collect(),
            mouse,
            cats: Vec::new(),
            lives: LIVES,
            level: 1,
            eaten: 0,
            random,
        };
        world.cells[mouse] = Cell::Free;
        world.add_cats();

        world
    }

    /// Whether the mouse has no lives left.
    pub const fn is_over(&self) -> bool {
        self.lives == 0
    }

    /// Whether a cat has nowhere to go.
    pub fn is_trapped(&self, cat: usize) -> bool {
        self.ways(cat).next().is_none()
    }

    /// Moves the mouse if it can. It pushes all blocks in front of it, and eats cheese.
    pub fn step_mouse(&mut self, direction: Direction) -> Option<Notice> {
        let step = STEPS[direction as usize];
        let next = self.mouse.wrapping_add_signed(step);
        if self.is_over() || self.cats.contains(&next) || !self.push(next, step) {
            return None;
        }

        if self.cells[next] == Cell::Cheese {
            self.eaten += 1;
        }
        self.cells[next] = Cell::Free;
        self.mouse = next;

        self.check_cats()
    }

    /// Moves all cats by one step: towards the mouse if there is a way, otherwise anywhere.
    pub fn step_cats(&mut self) -> Option<Notice> {
        if self.is_over() {
            return None;
        }
        let distances = self.distances();

        for index in 0..self.cats.len() {
            let Some(next) = self.choose(self.cats[index], &distances) else {
                continue;
            };
            self.cats[index] = next;
            self.cells[next] = Cell::Free;

            if next == self.mouse {
                return Some(self.catch());
            }
        }

        self.check_cats()
    }

    /// Makes room in a cell by moving the blocks there and behind it. Returns whether that works, or
    /// nothing is in the way.
    fn push(&mut self, cell: usize, step: isize) -> bool {
        let mut end = cell;
        while self.cells[end] == Cell::Block {
            end = end.wrapping_add_signed(step);
        }

        let has_room = self.cells[end] != Cell::Border && !self.cats.contains(&end);
        if has_room && end != cell {
            self.cells[end] = Cell::Block;
            self.cells[cell] = Cell::Free;
        }

        has_room
    }

    /// The cells a cat can step on.
    fn ways(&self, cat: usize) -> impl Iterator<Item = usize> {
        neighbours(cat).filter(|cell| self.is_open(*cell) && !self.cats.contains(cell))
    }

    /// Whether no block or border is in a cell.
    fn is_open(&self, cell: usize) -> bool {
        matches!(self.cells[cell], Cell::Free | Cell::Cheese)
    }

    /// The number of steps from each cell to the mouse, if there is a way. Cats do not count as
    /// obstacles, because they move.
    fn distances(&self) -> Vec<Option<usize>> {
        let mut distances = vec![None; self.cells.len()];
        distances[self.mouse] = Some(0);
        let mut queue = VecDeque::from([(self.mouse, 0)]);

        while let Some((cell, distance)) = queue.pop_front() {
            for next in neighbours(cell) {
                if self.is_open(next) && distances[next].is_none() {
                    distances[next] = Some(distance + 1);
                    queue.push_back((next, distance + 1));
                }
            }
        }

        distances
    }

    /// The next cell of a cat. `None` if it stays, because it is trapped or others are in the way.
    fn choose(&mut self, cat: usize, distances: &[Option<usize>]) -> Option<usize> {
        let ways: Vec<_> = self.ways(cat).collect();
        if ways.is_empty() {
            return None;
        }

        if distances[cat].is_none() {
            return Some(ways[self.random.below(ways.len())]);
        }

        ways.into_iter()
            .min_by_key(|way| distances[*way])
            .filter(|way| distances[*way] <= distances[cat])
    }

    /// Takes a life. The mouse appears as far from all cats as possible.
    fn catch(&mut self) -> Notice {
        self.lives -= 1;
        if self.is_over() {
            return Notice::Over;
        }

        let farthest = self
            .free_cells()
            .into_iter()
            .max_by_key(|cell| self.cats.iter().map(|cat| distance(*cat, *cell)).min());
        self.mouse = farthest.unwrap_or(self.mouse);

        Notice::Caught
    }

    /// Turns the cats into cheese and starts the next level once all are trapped.
    fn check_cats(&mut self) -> Option<Notice> {
        if !self.cats.iter().all(|cat| self.is_trapped(*cat)) {
            return None;
        }

        for cat in std::mem::take(&mut self.cats) {
            self.cells[cat] = Cell::Cheese;
        }
        self.level += 1;
        self.add_cats();

        Some(Notice::NextLevel)
    }

    /// Adds the cats of a level, with some distance to the mouse if there is enough room.
    fn add_cats(&mut self) {
        let mut cells = self.free_cells();
        // The order stays random among those that are equally good.
        cells.sort_by_key(|cell| distance(*cell, self.mouse) < DISTANCE || self.is_trapped(*cell));
        cells.truncate(self.level.min(MAX_CATS));

        self.cats = cells;
    }

    /// All cells with nothing in them, in random order.
    fn free_cells(&mut self) -> Vec<usize> {
        let is_free = |cell: &usize| {
            self.cells[*cell] == Cell::Free && *cell != self.mouse && !self.cats.contains(cell)
        };
        let mut cells: Vec<_> = (0..self.cells.len()).filter(is_free).collect();
        self.random.shuffle(&mut cells);

        cells
    }
}

/// The eight cells around one that is not part of the border.
fn neighbours(cell: usize) -> impl Iterator<Item = usize> {
    STEPS
        .into_iter()
        .map(move |step| cell.wrapping_add_signed(step))
}

/// The number of steps between two cells if nothing is in the way.
fn distance(a: usize, b: usize) -> usize {
    let columns = (a % SIZE).abs_diff(b % SIZE);
    let rows = (a / SIZE).abs_diff(b / SIZE);

    columns.max(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cell in a column and row.
    const fn at(column: usize, row: usize) -> usize {
        row * SIZE + column
    }

    /// A field with nothing but these animals and blocks.
    fn world(mouse: usize, cats: &[usize], blocks: &[usize]) -> World {
        let mut world = World::new(Random::new(1));
        for cell in &mut world.cells {
            if *cell == Cell::Block {
                *cell = Cell::Free;
            }
        }
        for block in blocks {
            world.cells[*block] = Cell::Block;
        }
        world.mouse = mouse;
        world.cats = cats.into();

        world
    }

    /// The mouse pushes any number of blocks, until a border or a cat stops them.
    #[test]
    fn blocks_are_pushed() {
        let mut world = world(at(1, 5), &[at(6, 5)], &[at(2, 5), at(3, 5)]);
        world.cells[at(4, 5)] = Cell::Cheese;

        world.step_mouse(Direction::Right);
        assert_eq!(world.mouse, at(2, 5));
        assert_eq!(world.cells[at(2, 5)], Cell::Free);
        assert_eq!(world.cells[at(4, 5)], Cell::Block);
        world.step_mouse(Direction::Right);
        assert_eq!(world.mouse, at(3, 5));
        world.step_mouse(Direction::Right);
        assert_eq!(world.mouse, at(3, 5), "the cat is in the way");

        world.cells[at(3, 4)] = Cell::Block;
        for _ in 0..10 {
            world.step_mouse(Direction::Up);
        }
        assert_eq!(world.mouse, at(3, 2));
        assert_eq!(world.cells[at(3, 1)], Cell::Block);
        assert_eq!(world.cells[at(3, 0)], Cell::Border);
    }

    /// A cat walks around blocks on the shortest way, and catches the mouse until its last life.
    #[test]
    fn cats_catch_the_mouse() {
        let wall: Vec<_> = (1..=10).map(|row| at(5, row)).collect();
        let mut world = world(at(4, 10), &[at(6, 10)], &wall);

        assert_eq!(world.step_cats(), None);
        assert_eq!(world.cats, [at(5, 11)]);
        assert_eq!(world.step_cats(), Some(Notice::Caught));
        assert_eq!(world.cats, [at(4, 10)]);
        assert!(distance(world.mouse, world.cats[0]) > DISTANCE);

        let mut notices = (0..200).filter_map(|_| world.step_cats());
        assert_eq!(notices.next(), Some(Notice::Caught));
        assert_eq!(notices.next(), Some(Notice::Over));
        assert_eq!(notices.next(), None);
        assert!(world.is_over());
        assert_eq!(world.step_mouse(Direction::Up), None);
    }

    /// Only when all cats are trapped, they become cheese, and more of them appear.
    #[test]
    fn trapped_cats_become_cheese() {
        // Two corners, closed up to one block that is still missing.
        let blocks = [
            at(2, 1),
            at(2, 2),
            at(1, 3),
            at(18, 1),
            at(18, 2),
            at(19, 2),
        ];
        let mut world = world(at(1, 4), &[at(1, 1), at(19, 1)], &blocks);
        assert!(world.is_trapped(at(19, 1)));
        assert!(!world.is_trapped(at(1, 1)));

        assert_eq!(world.step_mouse(Direction::Up), Some(Notice::NextLevel));
        assert_eq!(world.cells[at(1, 1)], Cell::Cheese);
        assert_eq!(world.cells[at(19, 1)], Cell::Cheese);
        assert_eq!((world.level, world.cats.len()), (2, 2));
        assert!(
            world
                .cats
                .iter()
                .all(|cat| distance(*cat, world.mouse) >= DISTANCE)
        );

        world.cells[at(2, 3)] = Cell::Cheese;
        world.step_mouse(Direction::Right);
        assert_eq!(world.eaten, 1);
        assert_eq!(world.cells[at(2, 3)], Cell::Free);
    }

    /// Cats without a way to the mouse keep moving and never leave the field.
    #[test]
    fn cats_stay_in_the_field() {
        let mut world = World::new(Random::new(3));
        world.level = MAX_CATS + 5;
        world.add_cats();
        assert_eq!(world.cats.len(), MAX_CATS);
        let before = world.cats.clone();

        for _ in 0..500 {
            assert_eq!(world.step_cats(), None);
            assert!(world.cats.iter().all(|cat| world.is_open(*cat)));
        }
        assert_ne!(world.cats, before);
    }
}
