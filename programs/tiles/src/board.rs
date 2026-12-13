//! The rules.

use retroui_app::Random;

/// How many different numbers there are, from 0 on.
pub const NUMBERS: usize = 10;

/// A square with a number at each edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    /// The number at the upper edge.
    pub top: u8,
    /// The number at the right edge.
    pub right: u8,
    /// The number at the lower edge.
    pub bottom: u8,
    /// The number at the left edge.
    pub left: u8,
}

/// Somewhere a tile can lie. Both parts have the same size, and their cells count row by row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// A cell of the board, where touching edges have to match.
    Board(usize),
    /// A cell of the tray, where they do not.
    Tray(usize),
}

/// The tiles of a game.
#[derive(Clone, Debug)]
pub struct Puzzle {
    /// Number of cells in a row, and of rows.
    size: usize,
    /// The cells of the board.
    board: Vec<Option<Tile>>,
    /// The cells of the tray.
    tray: Vec<Option<Tile>>,
}

impl Puzzle {
    /// A game with all tiles in the tray. There is always a solution, because the tiles are cut from
    /// a full board.
    pub fn new(size: usize, random: &mut Random) -> Self {
        let mut tiles = cut(size, random);
        random.shuffle(&mut tiles);

        Self {
            size,
            board: vec![None; size * size],
            tray: tiles.into_iter().map(Some).collect(),
        }
    }

    /// Number of cells in a row, and of rows.
    pub const fn size(&self) -> usize {
        self.size
    }

    /// All places on the board and in the tray.
    pub fn places(&self) -> impl Iterator<Item = Place> + use<> {
        let cells = self.size * self.size;

        (0..cells)
            .map(Place::Board)
            .chain((0..cells).map(Place::Tray))
    }

    /// The tile at a place.
    pub fn tile(&self, place: Place) -> Option<Tile> {
        match place {
            Place::Board(cell) => self.board[cell],
            Place::Tray(cell) => self.tray[cell],
        }
    }

    /// Moves a tile to an empty place. Returns whether the rules allow it, otherwise nothing changes.
    pub fn play(&mut self, from: Place, to: Place) -> bool {
        // A tile must not be in the way of itself.
        let Some(tile) = self.cell(from).take() else {
            return false;
        };
        let is_allowed = self.tile(to).is_none() && self.fits(tile, to);
        *self.cell(if is_allowed { to } else { from }) = Some(tile);

        is_allowed
    }

    /// Whether the board is full. As only matching tiles get there, this is a solution.
    pub fn is_solved(&self) -> bool {
        self.board.iter().all(Option::is_some)
    }

    /// The cell at a place.
    fn cell(&mut self, place: Place) -> &mut Option<Tile> {
        match place {
            Place::Board(cell) => &mut self.board[cell],
            Place::Tray(cell) => &mut self.tray[cell],
        }
    }

    /// Whether a tile matches everything around a place.
    fn fits(&self, tile: Tile, place: Place) -> bool {
        let Place::Board(cell) = place else {
            return true;
        };
        let (column, row) = (cell % self.size, cell / self.size);
        let matches = |is_inside: bool,
                       offset: fn(usize, usize) -> usize,
                       is_equal: &dyn Fn(Tile) -> bool| {
            !is_inside || self.board[offset(cell, self.size)].is_none_or(is_equal)
        };

        matches(row > 0, |cell, size| cell - size, &|above| {
            above.bottom == tile.top
        }) && matches(row + 1 < self.size, |cell, size| cell + size, &|below| {
            below.top == tile.bottom
        }) && matches(column > 0, |cell, _| cell - 1, &|before| {
            before.right == tile.left
        }) && matches(column + 1 < self.size, |cell, _| cell + 1, &|after| {
            after.left == tile.right
        })
    }
}

/// The tiles of a full board with random numbers, row by row.
fn cut(size: usize, random: &mut Random) -> Vec<Tile> {
    let mut number = || u8::try_from(random.below(NUMBERS)).unwrap_or(0);
    let mut tiles: Vec<Tile> = Vec::with_capacity(size * size);

    for cell in 0..size * size {
        let above = cell.checked_sub(size).map(|above| tiles[above].bottom);
        let before = (cell % size > 0).then(|| tiles[cell - 1].right);

        tiles.push(Tile {
            top: above.unwrap_or_else(&mut number),
            right: number(),
            bottom: number(),
            left: before.unwrap_or_else(&mut number),
        });
    }

    tiles
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tile with the same number everywhere.
    const fn plain(number: u8) -> Tile {
        Tile {
            top: number,
            right: number,
            bottom: number,
            left: number,
        }
    }

    /// A game with these tiles in the tray.
    fn puzzle(size: usize, tiles: &[Tile]) -> Puzzle {
        Puzzle {
            size,
            board: vec![None; size * size],
            tray: tiles.iter().copied().map(Some).collect(),
        }
    }

    /// The tiles fill the board in the order in which they were cut, for all sizes.
    #[test]
    fn there_is_a_solution() {
        for size in 2..=5 {
            for seed in 0..20 {
                let tiles = cut(size, &mut Random::new(seed));
                let mut puzzle = puzzle(size, &tiles);

                for cell in 0..size * size {
                    assert!(!puzzle.is_solved());
                    assert!(puzzle.play(Place::Tray(cell), Place::Board(cell)));
                }
                assert!(puzzle.is_solved());
            }
        }
    }

    /// Every edge counts, but only towards neighbours and not around the edge of the board.
    #[test]
    fn edges_have_to_match() {
        let mut puzzle = puzzle(3, &[plain(1), plain(2), plain(1)]);
        assert!(puzzle.play(Place::Tray(0), Place::Board(4)));

        for cell in [1, 3, 5, 7] {
            assert!(!puzzle.play(Place::Tray(1), Place::Board(cell)));
            assert!(puzzle.play(Place::Tray(2), Place::Board(cell)));
            assert!(puzzle.play(Place::Board(cell), Place::Tray(2)));
        }
        assert_eq!(puzzle.tile(Place::Tray(1)), Some(plain(2)));

        assert!(puzzle.play(Place::Tray(2), Place::Board(5)));
        assert!(puzzle.play(Place::Tray(1), Place::Board(6)));
    }

    /// Taken places refuse tiles, and a tile does not block its own way.
    #[test]
    fn places_hold_one_tile() {
        let mut puzzle = puzzle(2, &[plain(1), plain(1), plain(2), plain(1)]);
        assert!(puzzle.play(Place::Tray(2), Place::Board(0)));
        assert!(puzzle.play(Place::Board(0), Place::Board(1)));
        assert!(!puzzle.play(Place::Tray(0), Place::Board(1)));
        assert!(!puzzle.play(Place::Tray(0), Place::Tray(1)));
        assert!(!puzzle.play(Place::Tray(2), Place::Board(0)), "empty");
        assert_eq!(puzzle.tile(Place::Board(1)), Some(plain(2)));
    }

    /// Any full board wins, not only the one the tiles were cut from.
    #[test]
    fn other_solutions_count() {
        let mut puzzle = puzzle(2, &[plain(3); 4]);
        for (from, to) in [(0, 3), (1, 2), (2, 1), (3, 0)] {
            assert!(puzzle.play(Place::Tray(from), Place::Board(to)));
        }

        assert!(puzzle.is_solved());
    }
}
