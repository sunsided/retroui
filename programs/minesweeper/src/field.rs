//! The rules of Minesweeper.

use retroui_app::Random;

/// Size of the field and number of mines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// 8×8 with 10 mines.
    Beginner,
    /// 16×16 with 40 mines.
    Intermediate,
    /// 30×16 with 99 mines.
    Expert,
}

impl Level {
    /// All levels from easy to hard.
    pub const ALL: [Self; 3] = [Self::Beginner, Self::Intermediate, Self::Expert];

    /// Columns, rows and mines.
    #[must_use]
    pub const fn size(self) -> (usize, usize, usize) {
        match self {
            Self::Beginner => (8, 8, 10),
            Self::Intermediate => (16, 16, 40),
            Self::Expert => (30, 16, 99),
        }
    }

    /// Name for menus and messages.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Beginner => "Beginner",
            Self::Intermediate => "Intermediate",
            Self::Expert => "Expert",
        }
    }
}

/// What the player sees of a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cover {
    /// Unknown.
    #[default]
    Closed,
    /// Marked as a mine, and protected from being opened.
    Flag,
    /// Marked as undecided.
    Question,
    /// Opened.
    Open,
}

/// One cell of the field.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cell {
    /// Whether there is a mine.
    pub mine: bool,
    /// What the player sees.
    pub cover: Cover,
    /// Number of mines around, valid once the mines are laid.
    pub around: u8,
}

/// How the game stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Nothing was opened yet, and no mines are laid.
    Ready,
    /// The clock is running.
    Playing,
    /// Everything but the mines is open.
    Won,
    /// The mine in this cell went off.
    Lost(usize),
}

/// The field with all cells, row by row.
#[derive(Clone, Debug)]
pub struct Field {
    /// Number of columns.
    pub columns: usize,
    /// Number of rows.
    pub rows: usize,
    /// Number of mines.
    mines: usize,
    /// The cells, row by row.
    pub cells: Vec<Cell>,
    /// How the game stands.
    pub status: Status,
}

impl Field {
    /// A closed field.
    #[must_use]
    pub fn new(level: Level) -> Self {
        let (columns, rows, mines) = level.size();

        Self {
            columns,
            rows,
            mines,
            cells: vec![Cell::default(); columns * rows],
            status: Status::Ready,
        }
    }

    /// Whether cells can still be opened and marked.
    #[must_use]
    pub const fn is_running(&self) -> bool {
        matches!(self.status, Status::Ready | Status::Playing)
    }

    /// Mines without a flag. Negative if there are too many flags.
    #[must_use]
    pub fn mines_left(&self) -> i32 {
        let flags = self.cells.iter().filter(|c| c.cover == Cover::Flag).count();
        let count = |number: usize| i32::try_from(number).unwrap_or(i32::MAX);

        count(self.mines) - count(flags)
    }

    /// The cells next to `index`, also diagonally.
    fn neighbours(&self, index: usize) -> impl Iterator<Item = usize> + use<> {
        let (columns, rows) = (self.columns, self.rows);
        let (column, row) = (index % columns, index / columns);
        let near = |center: usize, count: usize| center.saturating_sub(1)..(center + 2).min(count);

        near(row, rows)
            .flat_map(move |row| near(column, columns).map(move |column| row * columns + column))
            .filter(move |neighbour| *neighbour != index)
    }

    /// Lays the mines anywhere but at `first`, so that the first click is always safe.
    fn lay_mines(&mut self, first: usize, random: &mut Random) {
        let mut free: Vec<_> = (0..self.cells.len()).filter(|i| *i != first).collect();
        random.shuffle(&mut free);

        for index in free.into_iter().take(self.mines) {
            self.cells[index].mine = true;

            for neighbour in self.neighbours(index) {
                self.cells[neighbour].around += 1;
            }
        }
    }

    /// Opens a closed cell. On an open number with enough flags around, opens the rest around.
    pub fn open(&mut self, index: usize, random: &mut Random) {
        if !self.is_running() {
            return;
        }

        match self.cells[index].cover {
            Cover::Flag => return,
            Cover::Open => {
                self.open_around(index);
            }
            Cover::Closed | Cover::Question => {
                if self.status == Status::Ready {
                    self.lay_mines(index, random);
                    self.status = Status::Playing;
                }

                self.uncover(index);
            }
        }

        let hidden = |cell: &Cell| !cell.mine && cell.cover != Cover::Open;
        if self.status == Status::Playing && !self.cells.iter().any(hidden) {
            self.win();
        }
    }

    /// Opens all unmarked neighbours if the number of flags around matches.
    fn open_around(&mut self, index: usize) {
        let flags = self
            .neighbours(index)
            .filter(|neighbour| self.cells[*neighbour].cover == Cover::Flag)
            .count();

        if flags != usize::from(self.cells[index].around) {
            return;
        }

        for neighbour in self.neighbours(index) {
            if matches!(self.cells[neighbour].cover, Cover::Closed | Cover::Question) {
                self.uncover(neighbour);
            }
        }
    }

    /// Opens a cell, and everything around it as long as there are no mines near.
    fn uncover(&mut self, index: usize) {
        if self.cells[index].mine {
            if self.status == Status::Playing {
                self.status = Status::Lost(index);
            }
            return;
        }

        let mut waiting = vec![index];
        while let Some(index) = waiting.pop() {
            if !matches!(self.cells[index].cover, Cover::Closed | Cover::Question) {
                continue;
            }

            self.cells[index].cover = Cover::Open;

            if self.cells[index].around == 0 {
                waiting.extend(self.neighbours(index));
            }
        }
    }

    /// Ends the game and flags the remaining mines.
    fn win(&mut self) {
        self.status = Status::Won;

        for cell in self.cells.iter_mut().filter(|cell| cell.mine) {
            cell.cover = Cover::Flag;
        }
    }

    /// Cycles the mark of a closed cell: flag, question mark if `questions`, none.
    pub fn mark(&mut self, index: usize, questions: bool) {
        if !self.is_running() {
            return;
        }

        let cover = &mut self.cells[index].cover;
        *cover = match cover {
            Cover::Closed => Cover::Flag,
            Cover::Flag if questions => Cover::Question,
            Cover::Flag | Cover::Question => Cover::Closed,
            Cover::Open => Cover::Open,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A running 4×3 field with mines at the given cells.
    fn field(mines: &[usize]) -> Field {
        let mut field = Field {
            columns: 4,
            rows: 3,
            mines: mines.len(),
            cells: vec![Cell::default(); 12],
            status: Status::Playing,
        };

        for mine in mines {
            field.cells[*mine].mine = true;
            for neighbour in field.neighbours(*mine) {
                field.cells[neighbour].around += 1;
            }
        }

        field
    }

    /// Opens a cell of a field whose mines are laid already.
    fn open(field: &mut Field, index: usize) {
        field.open(index, &mut Random::new(0));
    }

    /// The first click never hits, and all mines are laid.
    #[test]
    fn first_click_is_safe() {
        for seed in 0..200 {
            let mut field = Field::new(Level::Beginner);
            field.open(9, &mut Random::new(seed));

            assert!(!matches!(field.status, Status::Lost(_)));
            assert_eq!(field.cells.iter().filter(|cell| cell.mine).count(), 10);
        }
    }

    /// An empty cell opens its surroundings up to the numbers. Flags stay closed.
    #[test]
    fn empty_cells_open_their_surroundings() {
        // M 1 0 0
        // 1 1 0 0
        // 0 0 0 F
        let mut field = field(&[0]);
        field.mark(11, true);
        open(&mut field, 3);

        assert_eq!(field.cells[0].cover, Cover::Closed);
        assert_eq!(field.cells[1].cover, Cover::Open);
        assert_eq!(field.cells[8].cover, Cover::Open);
        assert_eq!(field.cells[11].cover, Cover::Flag);
        assert_eq!(field.status, Status::Playing);

        field.mark(11, false);
        open(&mut field, 11);
        assert_eq!(field.status, Status::Won);
        assert_eq!(field.mines_left(), 0);
    }

    /// A number opens its surroundings only if the flags match, and a wrong flag is fatal.
    #[test]
    fn numbers_open_their_surroundings() {
        let mut field = field(&[0]);
        open(&mut field, 5);
        open(&mut field, 5);
        assert_eq!(field.cells[1].cover, Cover::Closed, "there is no flag yet");

        let mut wrong = field.clone();
        wrong.mark(1, false);
        open(&mut wrong, 5);
        assert_eq!(wrong.status, Status::Lost(0));

        field.mark(0, false);
        open(&mut field, 5);
        assert_eq!(field.status, Status::Won);
    }

    /// A flag on a safe cell holds up the win, until it is turned into a question mark and the
    /// cell is opened.
    #[test]
    fn wrong_flags_hold_up_the_win() {
        let mut field = field(&[0]);
        field.mark(0, true);
        field.mark(11, true);
        open(&mut field, 3);
        open(&mut field, 11);
        assert_eq!(field.mines_left(), -1);
        assert_eq!(field.status, Status::Playing, "the flag protects the cell");

        field.mark(11, true);
        open(&mut field, 11);
        assert_eq!(field.status, Status::Won);
    }

    /// Marks cycle, flags protect, and nothing happens after the end.
    #[test]
    fn marks() {
        let mut field = field(&[0]);
        field.mark(0, true);
        open(&mut field, 0);
        assert_eq!(field.status, Status::Playing);

        field.mark(0, true);
        assert_eq!(field.cells[0].cover, Cover::Question);
        field.mark(0, true);
        assert_eq!(field.cells[0].cover, Cover::Closed);

        open(&mut field, 0);
        assert_eq!(field.status, Status::Lost(0));
        open(&mut field, 3);
        assert_eq!(field.cells[3].cover, Cover::Closed);
    }
}
