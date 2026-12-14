//! The rules: a snake eats apples and grows, until it hits something. A snail does not grow.

use std::collections::VecDeque;

use retroui_app::Random;

/// Number of cells in a row.
pub const WIDTH: usize = 30;
/// Number of rows.
pub const HEIGHT: usize = 20;
/// Number of apples in a level.
pub const APPLES: usize = 8;
/// How many lives there are at first.
const LIVES: usize = 3;
/// Where the head starts. All rooms are free to the left and right of it.
const START: usize = 17 * WIDTH + 5;
/// How many turns are remembered until the snake gets there.
const MAX_TURNS: usize = 2;

/// Walls inside of a room: left column, upper row, width and height.
type Walls = &'static [(usize, usize, usize, usize)];
/// The rooms, one per level. After the last one, the first one comes again.
const ROOMS: [Walls; 6] = [
    &[],
    &[(7, 6, 16, 1), (7, 13, 16, 1)],
    &[(9, 4, 1, 11), (20, 4, 1, 11)],
    &[(14, 3, 2, 12), (6, 8, 18, 2)],
    &[
        (6, 1, 1, 12),
        (12, 4, 1, 12),
        (18, 1, 1, 12),
        (24, 4, 1, 12),
    ],
    &[
        (5, 4, 8, 1),
        (17, 4, 8, 1),
        (5, 14, 8, 1),
        (17, 14, 8, 1),
        (5, 5, 1, 4),
        (24, 5, 1, 4),
        (12, 9, 6, 1),
    ],
];

/// A direction in the room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// To the row above.
    Up,
    /// To the next column.
    Right,
    /// To the row below.
    Down,
    /// To the previous column.
    Left,
}

impl Direction {
    /// All directions.
    pub const ALL: [Self; 4] = [Self::Up, Self::Right, Self::Down, Self::Left];

    /// The direction back.
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Up => Self::Down,
            Self::Right => Self::Left,
            Self::Down => Self::Up,
            Self::Left => Self::Right,
        }
    }

    /// The next cell in this direction. The border is never left, as it is solid.
    #[must_use]
    pub const fn step(self, cell: usize) -> usize {
        match self {
            Self::Up => cell - WIDTH,
            Self::Right => cell + 1,
            Self::Down => cell + WIDTH,
            Self::Left => cell - 1,
        }
    }
}

/// Who eats the apples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Animal {
    /// Gets longer with each apple.
    Snake,
    /// Is as long as a cell, whatever it eats.
    Snail,
}

impl Animal {
    /// How long it is at first.
    const fn length(self) -> usize {
        match self {
            Self::Snake => 4,
            Self::Snail => 1,
        }
    }

    /// How much longer an apple makes it.
    const fn growth(self) -> usize {
        match self {
            Self::Snake => 4,
            Self::Snail => 0,
        }
    }
}

/// Something the player has to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The last apple of the level was eaten.
    NextLevel,
    /// The snake has hit something, and starts again.
    Crashed,
    /// The same, but there are no lives left.
    Over,
}

/// A room with a snake.
pub struct World {
    /// Who is in it. Where it says snake, the snail is meant as well.
    pub animal: Animal,
    /// Whether there is a wall, for each cell.
    pub walls: Vec<bool>,
    /// The cells of the snake, beginning with the head.
    pub snake: VecDeque<usize>,
    /// The next apple.
    pub apple: usize,
    /// Number of the level, from 1 on.
    pub level: usize,
    /// How many apples were eaten in this level.
    pub eaten: usize,
    /// How many lives are left.
    pub lives: usize,
    /// The points so far.
    pub score: usize,
    /// Where the snake goes.
    direction: Direction,
    /// The turns it is going to make, one per step.
    turns: VecDeque<Direction>,
    /// How many cells it still has to grow.
    growth: usize,
    /// Places the apples.
    random: Random,
}

impl World {
    /// The first level.
    pub fn new(animal: Animal, random: Random) -> Self {
        let mut world = Self {
            animal,
            walls: Vec::new(),
            snake: VecDeque::new(),
            apple: 0,
            level: 1,
            eaten: 0,
            lives: LIVES,
            score: 0,
            direction: Direction::Right,
            turns: VecDeque::new(),
            growth: 0,
            random,
        };
        world.enter();

        world
    }

    /// Prepares the room of the current level.
    fn enter(&mut self) {
        self.walls = room(ROOMS[(self.level - 1) % ROOMS.len()]);
        self.place_snake();
        self.place_apple();
    }

    /// Puts a short snake at the start.
    fn place_snake(&mut self) {
        self.snake = (0..self.animal.length())
            .map(|index| START - index)
            .collect();
        self.direction = Direction::Right;
        self.turns.clear();
        self.growth = 0;
    }

    /// Puts an apple on a free cell.
    fn place_apple(&mut self) {
        let is_free = |cell: &usize| !self.walls[*cell] && !self.snake.contains(cell);
        let free: Vec<_> = (0..WIDTH * HEIGHT).filter(is_free).collect();

        // The snake never fills a whole room, as levels have few apples.
        self.apple = free[self.random.below(free.len())];
    }

    /// Whether the game has ended.
    pub const fn is_over(&self) -> bool {
        self.lives == 0
    }

    /// Where the snake goes after all turns that the player has asked for.
    pub fn heading(&self) -> Direction {
        self.turns.back().copied().unwrap_or(self.direction)
    }

    /// Where the snake goes in its next step.
    pub fn facing(&self) -> Direction {
        self.turns.front().copied().unwrap_or(self.direction)
    }

    /// Lets the snake turn in one of the next steps. It cannot turn back.
    pub fn turn(&mut self, direction: Direction) {
        let heading = self.heading();

        if direction != heading && direction != heading.opposite() && self.turns.len() < MAX_TURNS {
            self.turns.push_back(direction);
        }
    }

    /// Moves the snake by one cell.
    pub fn step(&mut self) -> Option<Notice> {
        if self.is_over() {
            return None;
        }

        self.direction = self.turns.pop_front().unwrap_or(self.direction);
        let head = self.direction.step(self.snake[0]);
        if self.growth > 0 {
            self.growth -= 1;
        } else {
            // The tail moves away first, so that the head can follow it.
            self.snake.pop_back();
        }

        if self.walls[head] || self.snake.contains(&head) {
            return Some(self.crash());
        }
        self.snake.push_front(head);

        (head == self.apple).then(|| self.eat()).flatten()
    }

    /// Takes a life.
    fn crash(&mut self) -> Notice {
        self.lives -= 1;
        if self.is_over() {
            return Notice::Over;
        }

        self.place_snake();
        // The apple may be where the snake starts.
        self.place_apple();

        Notice::Crashed
    }

    /// Eats the apple.
    fn eat(&mut self) -> Option<Notice> {
        self.score += 10 * self.level;
        self.eaten += 1;
        self.growth += self.animal.growth();

        if self.eaten < APPLES {
            self.place_apple();
            return None;
        }

        self.level += 1;
        self.eaten = 0;
        self.enter();

        Some(Notice::NextLevel)
    }
}

/// The cells of a room with a border.
fn room(inner: Walls) -> Vec<bool> {
    let is_wall = |cell| {
        let (x, y) = (cell % WIDTH, cell / WIDTH);
        let is_border = x == 0 || y == 0 || x == WIDTH - 1 || y == HEIGHT - 1;

        is_border
            || inner.iter().any(|(left, top, width, height)| {
                (*left..left + width).contains(&x) && (*top..top + height).contains(&y)
            })
    };

    (0..WIDTH * HEIGHT).map(is_wall).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A world whose apple is out of the way.
    fn world() -> World {
        with(Animal::Snake)
    }

    /// The same with this animal.
    fn with(animal: Animal) -> World {
        let mut world = World::new(animal, Random::new(1));
        world.apple = WIDTH + 1;

        world
    }

    /// The snake reaches every free cell of every room, and has room at the start.
    #[test]
    fn rooms_are_connected() {
        for inner in ROOMS {
            let walls = room(inner);
            assert!((1..15).all(|x| !walls[17 * WIDTH + x]));

            let mut reached = vec![START];
            let mut next = 0;
            while let Some(cell) = reached.get(next).copied() {
                next += 1;
                for neighbor in Direction::ALL.map(|direction| direction.step(cell)) {
                    if !walls[neighbor] && !reached.contains(&neighbor) {
                        reached.push(neighbor);
                    }
                }
            }
            assert_eq!(reached.len(), walls.iter().filter(|wall| !**wall).count());
        }
    }

    /// Quick turns happen one after the other, and the snake never turns back.
    #[test]
    fn turns_are_remembered() {
        let mut world = world();
        world.turn(Direction::Left);
        world.turn(Direction::Up);
        world.turn(Direction::Down);
        world.turn(Direction::Left);
        world.turn(Direction::Up);

        for _ in 0..3 {
            assert_eq!(world.step(), None);
        }
        assert_eq!(world.snake[0], START - WIDTH - 2);
        assert_eq!(world.snake.len(), Animal::Snake.length());
    }

    /// Apples make the snake longer, and the last one leads to the next room.
    #[test]
    fn apples_are_eaten() {
        let mut world = world();
        world.apple = START + 1;
        assert_eq!(world.step(), None);
        assert_eq!((world.eaten, world.score), (1, 10));
        world.apple = WIDTH + 1;
        for _ in 0..=Animal::Snake.growth() {
            world.step();
        }
        assert_eq!(
            world.snake.len(),
            Animal::Snake.length() + Animal::Snake.growth()
        );

        world.eaten = APPLES - 1;
        world.apple = world.snake[0] + 1;
        assert_eq!(world.step(), Some(Notice::NextLevel));
        assert_eq!((world.level, world.eaten), (2, 0));
        assert_eq!(world.snake.len(), Animal::Snake.length());
    }

    /// The snail eats and crashes like the snake, but always fits into a single cell.
    #[test]
    fn snails_never_grow() {
        let mut world = with(Animal::Snail);
        for cell in START + 1..START + 4 {
            world.apple = cell;
            assert_eq!(world.step(), None);
            assert_eq!(world.snake, [cell]);
        }
        assert_eq!((world.eaten, world.score), (3, 30));

        world.apple = WIDTH + 1;
        world.turn(Direction::Down);
        assert_eq!(world.facing(), Direction::Down);
        assert_eq!(world.step(), None);
        assert_eq!(world.step(), Some(Notice::Crashed));
        assert_eq!((world.snake.len(), world.lives), (1, LIVES - 1));
    }

    /// Walls and the snake itself cost a life, but not the end of the tail, which moves away.
    #[test]
    fn crashes_cost_lives() {
        let mut world = world();
        let circle = [
            Direction::Up,
            Direction::Left,
            Direction::Down,
            Direction::Right,
        ];
        for direction in circle.into_iter().cycle().take(8) {
            world.turn(direction);
            assert_eq!(world.step(), None);
        }

        world.growth = 1;
        world.turn(Direction::Up);
        assert_eq!(world.step(), Some(Notice::Crashed));
        assert_eq!(world.snake[0], START);

        for notice in [Notice::Crashed, Notice::Over] {
            let hit = std::iter::repeat_with(|| world.step())
                .take(WIDTH)
                .flatten()
                .next();
            assert_eq!(hit, Some(notice));
        }
        assert!(world.is_over());
        assert_eq!(world.step(), None);
    }
}
