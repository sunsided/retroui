//! The rules: liquid flows through pipes, as far as these are connected.

use std::collections::VecDeque;

use retroui_app::Random;

/// Number of cells in a row.
pub const WIDTH: usize = 10;
/// Number of rows.
pub const HEIGHT: usize = 7;
/// How many of the next pipes are visible.
pub const VISIBLE: usize = 5;
/// The points for a pipe that the liquid flows through.
const POINTS: usize = 50;
/// The points for a crossing that it flows through twice, the second time.
const CROSSED: usize = 500;
/// What it costs to replace a pipe.
const REPLACED: usize = 25;

/// A side of a cell, and the way out there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// To the row above.
    Up,
    /// To the next column.
    Right,
    /// To the row below.
    Down,
    /// To the previous column.
    Left,
}

impl Side {
    /// All sides.
    pub const ALL: [Self; 4] = [Self::Up, Self::Right, Self::Down, Self::Left];

    /// The side on the other end.
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Up => Self::Down,
            Self::Right => Self::Left,
            Self::Down => Self::Up,
            Self::Left => Self::Right,
        }
    }

    /// The neighbour on this side of a cell, if it is on the board.
    fn neighbor(self, cell: usize) -> Option<usize> {
        let (column, row) = (cell % WIDTH, cell / WIDTH);

        match self {
            Self::Up => (row > 0).then(|| cell - WIDTH),
            Self::Right => (column + 1 < WIDTH).then_some(cell + 1),
            Self::Down => (row + 1 < HEIGHT).then_some(cell + WIDTH),
            Self::Left => (column > 0).then(|| cell - 1),
        }
    }
}

/// A piece of pipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pipe {
    /// From left to right.
    Horizontal,
    /// From top to bottom.
    Vertical,
    /// Between the top and the right.
    UpRight,
    /// Between the right and the bottom.
    RightDown,
    /// Between the bottom and the left.
    DownLeft,
    /// Between the left and the top.
    LeftUp,
    /// Two straight pipes, one above the other.
    Crossing,
}

impl Pipe {
    /// All kinds.
    pub const ALL: [Self; 7] = [
        Self::Horizontal,
        Self::Vertical,
        Self::UpRight,
        Self::RightDown,
        Self::DownLeft,
        Self::LeftUp,
        Self::Crossing,
    ];

    /// A description for screen readers.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
            Self::UpRight => "up and right",
            Self::RightDown => "right and down",
            Self::DownLeft => "down and left",
            Self::LeftUp => "left and up",
            Self::Crossing => "crossing",
        }
    }

    /// Where liquid comes out that has entered at this side, if the pipe is open there.
    #[must_use]
    pub fn exit(self, entry: Side) -> Option<Side> {
        let ends = match self {
            Self::Horizontal => [Side::Left, Side::Right],
            Self::Vertical => [Side::Up, Side::Down],
            Self::UpRight => [Side::Up, Side::Right],
            Self::RightDown => [Side::Right, Side::Down],
            Self::DownLeft => [Side::Down, Side::Left],
            Self::LeftUp => [Side::Left, Side::Up],
            Self::Crossing => return Some(entry.opposite()),
        };

        match ends {
            [one, other] if one == entry => Some(other),
            [other, one] if one == entry => Some(other),
            _ => None,
        }
    }
}

/// What is in a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// Nothing.
    Empty,
    /// The liquid comes from here, and leaves at this side.
    Source(Side),
    /// A pipe.
    Pipe(Pipe),
}

/// The way of the liquid through a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flow {
    /// The cell.
    pub cell: usize,
    /// Where it comes in. `None` for the source.
    pub entry: Option<Side>,
    /// Where it goes out.
    pub exit: Side,
}

/// The board of one level.
pub struct Board {
    /// The cells, row by row.
    pub cells: Vec<Cell>,
    /// The next pipes. The first one is placed next.
    pub queue: VecDeque<Pipe>,
    /// The way of the liquid so far. The last cell is being filled.
    pub flow: Vec<Flow>,
    /// How much of the last cell is full, from 0 to 1.
    pub progress: f64,
    /// Whether the liquid runs out somewhere.
    pub is_spilled: bool,
    /// Chooses the pipes.
    random: Random,
}

impl Board {
    /// An empty board with a source somewhere.
    pub fn new(mut random: Random) -> Self {
        // Not at the border, so that the liquid can always go on.
        let cell = (1 + random.below(HEIGHT - 2)) * WIDTH + 1 + random.below(WIDTH - 2);
        let exit = Side::ALL[random.below(4)];
        let mut cells = vec![Cell::Empty; WIDTH * HEIGHT];
        cells[cell] = Cell::Source(exit);

        let mut board = Self {
            cells,
            queue: VecDeque::new(),
            flow: vec![Flow {
                cell,
                entry: None,
                exit,
            }],
            progress: 0.0,
            is_spilled: false,
            random,
        };
        for _ in 0..VISIBLE {
            board.draw();
        }

        board
    }

    /// Adds a pipe to the queue.
    fn draw(&mut self) {
        self.queue
            .push_back(Pipe::ALL[self.random.below(Pipe::ALL.len())]);
    }

    /// Whether the liquid has reached a cell.
    pub fn is_wet(&self, cell: usize) -> bool {
        self.flow.iter().any(|flow| flow.cell == cell)
    }

    /// How many pipes the liquid has reached. A crossing can count twice.
    pub fn length(&self) -> usize {
        self.flow.len() - 1
    }

    /// Puts the next pipe into a cell, unless there is liquid. Returns what that costs, or `None` if
    /// it is not possible.
    pub fn place(&mut self, cell: usize) -> Option<usize> {
        if self.is_spilled || self.is_wet(cell) {
            return None;
        }

        let cost = match self.cells[cell] {
            Cell::Empty => 0,
            Cell::Pipe(_) => REPLACED,
            Cell::Source(_) => return None,
        };
        self.cells[cell] = Cell::Pipe(self.queue.pop_front()?);
        self.draw();

        Some(cost)
    }

    /// Lets the liquid flow through this many cells. Returns the points for the pipes it has reached.
    pub fn advance(&mut self, cells: f64) -> usize {
        let mut points = 0;
        self.progress += cells;

        while self.progress >= 1.0 && !self.is_spilled {
            match self.next_flow() {
                Some(next) => {
                    points += if self.is_wet(next.cell) {
                        CROSSED
                    } else {
                        POINTS
                    };
                    self.flow.push(next);
                    self.progress -= 1.0;
                }
                None => self.is_spilled = true,
            }
        }
        self.progress = self.progress.min(1.0);

        points
    }

    /// Where the liquid goes after the last cell. `None` if no pipe is connected there.
    fn next_flow(&self) -> Option<Flow> {
        let last = self.flow.last()?;
        let cell = last.exit.neighbor(last.cell)?;
        let entry = last.exit.opposite();
        let Cell::Pipe(pipe) = self.cells[cell] else {
            return None;
        };

        Some(Flow {
            cell,
            entry: Some(entry),
            exit: pipe.exit(entry)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A board whose source is in the second column of the second row and leads to the right, with
    /// these pipes.
    fn board(pipes: &[(usize, Pipe)]) -> Board {
        let mut board = Board::new(Random::new(1));
        let cell = WIDTH + 1;
        board.cells = vec![Cell::Empty; WIDTH * HEIGHT];
        board.cells[cell] = Cell::Source(Side::Right);
        board.flow = vec![Flow {
            cell,
            entry: None,
            exit: Side::Right,
        }];
        for (cell, pipe) in pipes {
            board.cells[*cell] = Cell::Pipe(*pipe);
        }

        board
    }

    /// Every pipe leads back to where the liquid came from, and has two open sides or four.
    #[test]
    fn pipes_work_both_ways() {
        for pipe in Pipe::ALL {
            let mut open = 0;
            for entry in Side::ALL {
                if let Some(exit) = pipe.exit(entry) {
                    open += 1;
                    assert_eq!(pipe.exit(exit), Some(entry));
                }
            }
            assert_eq!(open, if pipe == Pipe::Crossing { 4 } else { 2 });
        }
    }

    /// The liquid follows a loop through a crossing, and stops at the first gap.
    #[test]
    fn liquid_follows_the_pipes() {
        let start = WIDTH + 2;
        let mut board = board(&[
            (start, Pipe::Crossing),
            (start + 1, Pipe::DownLeft),
            (start + 1 + WIDTH, Pipe::LeftUp),
            (start + WIDTH, Pipe::UpRight),
            (start - WIDTH, Pipe::RightDown),
        ]);

        assert_eq!(board.advance(0.5), 0);
        assert_eq!(board.advance(1.0), POINTS);
        assert!(board.is_wet(start) && !board.is_spilled);
        assert_eq!(board.advance(3.0), 3 * POINTS);
        assert_eq!(board.advance(1.0), CROSSED);
        assert_eq!(board.advance(9.0), POINTS);
        assert!(board.is_spilled);
        assert_eq!(board.length(), 6);
        assert_eq!(board.advance(9.0), 0);
    }

    /// Neither the border nor a closed side lets liquid through.
    #[test]
    fn closed_pipes_stop_it() {
        for pipe in [Pipe::Vertical, Pipe::UpRight] {
            let mut board = board(&[(WIDTH + 2, pipe)]);
            assert_eq!(board.advance(5.0), 0);
            assert!(board.is_spilled);
        }

        let straight: Vec<_> = (WIDTH + 2..2 * WIDTH)
            .map(|cell| (cell, Pipe::Horizontal))
            .collect();
        let mut board = board(&straight);
        board.advance(99.0);
        assert_eq!(board.length(), WIDTH - 2);
    }

    /// Pipes can be replaced until the liquid is there.
    #[test]
    fn pipes_are_placed_in_order() {
        let mut board = board(&[]);
        let queue = board.queue.clone();
        let cell = WIDTH + 2;

        assert_eq!(board.place(WIDTH + 1), None, "the source");
        assert_eq!(board.place(cell), Some(0));
        assert_eq!(board.place(cell), Some(REPLACED));
        assert_eq!(board.cells[cell], Cell::Pipe(queue[1]));
        assert_eq!(board.queue.len(), VISIBLE);
        assert_eq!(board.queue[0], queue[2]);

        board.cells[cell] = Cell::Pipe(Pipe::Horizontal);
        board.advance(1.5);
        assert_eq!(board.place(cell), None, "wet");
    }
}
