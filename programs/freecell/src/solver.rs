//! Finds out whether a game can be won.
//!
//! The search moves single cards, as larger moves are nothing but many small ones. It knows three
//! tricks to look at fewer positions: cards that nothing needs any more go home at once, as in the
//! game, and neither the order of the free cells nor that of the columns matters.
//!
//! There is no estimate that is good for all games. So there are several searches, which give up
//! early, until one of them has an answer.

use std::array;

use heuristic_search::{
    Heuristic, Limits, Outcome, SearchResult, Successors, Weight, gbfs, heuristic_fn,
    weighted_a_star,
};
use retroui_cards::Card;
use serde::{Deserialize, Serialize};

use crate::game::Table;

/// Length of a [`Position`]: four cells, all cards, and an end for each column.
const LENGTH: usize = 4 + 52 + 8;
/// How many positions the first searches look at.
const FEW: u64 = 20_000;
/// The same for the last one, which needs some 40 MB for them.
const MANY: u64 = 200_000;
/// How much the last searches prefer positions that look good to a short way.
const WEIGHT: Weight = Weight::integer(3);

/// The result of a search.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    /// There is a way to win.
    Winnable,
    /// All ways were tried, and none wins.
    Lost,
    /// The search has given up.
    Unknown,
}

/// Where all cards are, in a form that is the same for tables that only differ in the order of
/// their cells or columns. Cards that are missing are on the foundations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Position([u8; LENGTH]);

impl Position {
    /// The bytes, for a worker.
    #[must_use]
    pub fn to_bytes(self) -> Vec<u8> {
        self.0.into()
    }

    /// The opposite of [`Position::to_bytes`]. Returns `None` if the length is wrong.
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        bytes.try_into().ok().map(Self)
    }

    /// Whether all cards are on the foundations.
    fn is_won(&self) -> bool {
        self.0.iter().all(|code| *code == 0)
    }

    /// Searches for a way to win. That takes up to some seconds, so it is work for a worker.
    #[must_use]
    pub fn solve(self) -> Verdict {
        let few = Limits::expansions(FEW);
        let many = Limits::expansions(MANY);

        self.search(estimate_depth, None, few)
            .or_else(|| self.search(estimate_blocked, None, few))
            .or_else(|| self.search(estimate_depth, Some(WEIGHT), few))
            .or_else(|| self.search(estimate_depth, Some(WEIGHT), many))
            .unwrap_or(Verdict::Unknown)
    }

    /// Searches until the limit, where this returns `None`. Without a weight, the way to a position
    /// does not count.
    fn search(
        self,
        estimate: fn(&Board) -> u32,
        weight: Option<Weight>,
        limits: Limits,
    ) -> Option<Verdict> {
        match self.explore(estimate, weight, limits).outcome {
            Outcome::Found(_) => Some(Verdict::Winnable),
            Outcome::Unsolvable => Some(Verdict::Lost),
            Outcome::LimitReached | Outcome::Cutoff => None,
        }
    }

    /// The search itself.
    fn explore(
        self,
        estimate: fn(&Board) -> u32,
        weight: Option<Weight>,
        limits: Limits,
    ) -> SearchResult<Self, (), u32> {
        let goal = Self::is_won;
        let heuristic = heuristic(estimate);

        match weight {
            Some(weight) => weighted_a_star(&Rules, self, &goal, heuristic, weight, limits),
            None => gbfs(&Rules, self, &goal, heuristic, limits),
        }
    }
}

impl From<&Table> for Position {
    fn from(table: &Table) -> Self {
        let mut board = Board::EMPTY;

        for (cell, card) in board.cells.iter_mut().zip(table.cells) {
            *cell = card.map_or(0, encode);
        }
        for (column, cards) in board.columns.iter_mut().zip(&table.columns) {
            for card in cards {
                column.push(encode(*card));
            }
        }
        for pile in &table.foundations {
            if let Some(top) = pile.last() {
                board.home[suit(encode(*top))] = top.rank;
            }
        }

        board.into_position()
    }
}

/// An estimate as the searches want it. No position is a dead end.
fn heuristic(estimate: fn(&Board) -> u32) -> impl Heuristic<Position, u32> {
    heuristic_fn(move |position: &Position| Some(estimate(&Board::from(position))))
}

/// A card as a number, which is never 0. The order of the suits is that of
/// [`Suit`](retroui_cards::Suit).
const fn encode(card: Card) -> u8 {
    card.rank * 4 + card.suit as u8
}

/// The rank of an encoded card.
const fn rank(code: u8) -> u8 {
    code / 4
}

/// The suit of an encoded card, as an index.
const fn suit(code: u8) -> usize {
    (code % 4) as usize
}

/// Whether an encoded card is red.
const fn is_red(code: u8) -> bool {
    matches!(suit(code), 1 | 2)
}

/// The same as [`Card::follows`].
const fn follows(code: u8, below: u8) -> bool {
    is_red(code) != is_red(below) && rank(code) + 1 == rank(below)
}

/// Encoded cards in a column.
#[derive(Clone, Copy)]
struct Column {
    /// The cards, and zeros after them.
    codes: [u8; 20],
    /// The number of cards. Never more than 19: six that were dealt, and all ranks on them.
    len: usize,
}

impl Column {
    /// The cards.
    fn cards(&self) -> &[u8] {
        &self.codes[..self.len]
    }

    /// Puts a card on top.
    fn push(&mut self, code: u8) {
        self.codes[self.len] = code;
        self.len += 1;
    }

    /// Takes the card on top away.
    fn pop(&mut self) {
        self.len -= 1;
        self.codes[self.len] = 0;
    }
}

/// A [`Position`] that cards can be moved on. A [`Table`] would do as well, but is much slower.
#[derive(Clone, Copy)]
struct Board {
    /// The free cells, 0 if there is no card.
    cells: [u8; 4],
    /// The highest rank on the foundation of each suit.
    home: [u8; 4],
    /// The columns.
    columns: [Column; 8],
}

impl Board {
    /// No cards at all.
    const EMPTY: Self = Self {
        cells: [0; 4],
        home: [0; 4],
        columns: [Column {
            codes: [0; 20],
            len: 0,
        }; 8],
    };

    /// Whether a card can go to its foundation.
    const fn fits_home(&self, code: u8) -> bool {
        code != 0 && self.home[suit(code)] + 1 == rank(code)
    }

    /// Whether a card can go to its foundation and is not needed in a column, with the same rule as
    /// [`Table::play_safe`].
    fn is_safe(&self, code: u8) -> bool {
        let others = if is_red(code) { [0, 3] } else { [1, 2] };
        let is_useless = others.iter().all(|suit| self.home[*suit] + 1 >= rank(code));

        self.fits_home(code) && (rank(code) <= 2 || is_useless)
    }

    /// The cards that can be moved: those in the cells, then the last ones of the columns. 0 if there
    /// is none.
    fn tops(&self) -> [u8; 12] {
        array::from_fn(|place| match place.checked_sub(4) {
            Some(column) => self.columns[column].cards().last().copied().unwrap_or(0),
            None => self.cells[place],
        })
    }

    /// Takes the card from a place of [`Board::tops`].
    fn take(&mut self, place: usize) {
        match place.checked_sub(4) {
            Some(column) => self.columns[column].pop(),
            None => self.cells[place] = 0,
        }
    }

    /// Moves all cards home that nothing needs any more.
    fn play_safe(&mut self) {
        loop {
            let tops = self.tops();
            let Some(place) = tops.iter().position(|code| self.is_safe(*code)) else {
                return;
            };

            self.take(place);
            self.home[suit(tops[place])] += 1;
        }
    }

    /// Calls `emit` with the board after each move.
    fn moves(&self, mut emit: impl FnMut(Self)) {
        let cell = self.cells.iter().position(|code| *code == 0);
        let empty = self.columns.iter().position(|column| column.len == 0);

        let tops = self.tops().into_iter().enumerate();
        for (place, code) in tops.filter(|(_, code)| *code != 0) {
            let mut rest = *self;
            rest.take(place);

            if self.fits_home(code) {
                let mut next = rest;
                next.home[suit(code)] += 1;
                emit(next);
            }
            if let Some(cell) = cell.filter(|_| place >= 4) {
                let mut next = rest;
                next.cells[cell] = code;
                emit(next);
            }

            let fitting = (0..8).filter(|index| {
                let below = self.columns[*index].cards().last();
                below.is_some_and(|below| follows(code, *below))
            });
            // All empty columns are the same.
            for column in fitting.chain(empty) {
                let mut next = rest;
                next.columns[column].push(code);
                emit(next);
            }
        }
    }

    /// Gives up the order of cells and columns, after all safe moves.
    fn into_position(mut self) -> Position {
        self.play_safe();
        self.cells.sort_unstable();
        // Empty columns come last.
        self.columns
            .sort_unstable_by(|a, b| b.cards().cmp(a.cards()));

        let mut codes = [0; LENGTH];
        codes[..4].copy_from_slice(&self.cells);
        let mut start = 4;
        for column in &self.columns {
            codes[start..start + column.len].copy_from_slice(column.cards());
            start += column.len + 1;
        }

        Position(codes)
    }
}

impl From<&Position> for Board {
    fn from(position: &Position) -> Self {
        let mut board = Self::EMPTY;
        let (cells, columns) = position.0.split_at(4);

        board.cells.copy_from_slice(cells);
        for (column, codes) in board
            .columns
            .iter_mut()
            .zip(columns.split(|code| *code == 0))
        {
            for code in codes {
                column.push(*code);
            }
        }

        board.home = [13; 4];
        for code in position.0.into_iter().filter(|code| *code != 0) {
            let home = &mut board.home[suit(code)];
            *home = (*home).min(rank(code) - 1);
        }

        board
    }
}

/// The moves of the game.
struct Rules;

impl Successors for Rules {
    type State = Position;
    type Action = ();
    type Cost = u32;

    fn successors(&self, position: &Position, mut emit: impl FnMut((), Position, u32)) {
        Board::from(position).moves(|next| emit((), next.into_position(), 1));
    }
}

/// The number of cards that are not home.
fn left(board: &Board) -> u32 {
    board.home.iter().map(|rank| u32::from(13 - rank)).sum()
}

/// Guesses how many moves are left: how deep the next cards for the foundations lie, how often the
/// order in the columns is wrong, and how many cells are in use.
fn estimate_depth(board: &Board) -> u32 {
    let columns = board.columns.iter().map(|column| {
        let above = column.cards().iter().rev().enumerate();
        let next = above.filter(|(_, code)| board.fits_home(**code));
        let pairs = column.cards().windows(2);
        let breaks = pairs.filter(|pair| !follows(pair[1], pair[0])).count();

        next.map(|(depth, _)| depth).sum::<usize>() + breaks
    });
    let used = board.cells.iter().filter(|code| **code != 0).count();
    let extra = columns.sum::<usize>() + used;

    2 * left(board) + u32::try_from(extra).unwrap_or(u32::MAX)
}

/// The same with another view: how many cards lie on one that has to go home before them.
fn estimate_blocked(board: &Board) -> u32 {
    let blocked = board.columns.iter().map(|column| {
        let mut lowest = u8::MAX;
        let is_blocking = |code: &&u8| {
            let is_higher = rank(**code) > lowest;
            lowest = lowest.min(rank(**code));
            is_higher
        };

        column.cards().iter().filter(is_blocking).count()
    });

    left(board) + u32::try_from(blocked.sum::<usize>()).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use retroui_app::Random;

    use super::*;
    use crate::game::{Source, Target};

    /// The tables after all moves of a single card.
    fn moves(table: &Table) -> Vec<Table> {
        let tops = table.columns.iter().enumerate();
        let columns = tops.filter_map(|(index, column)| {
            let top = column.len().checked_sub(1)?;
            Some(Source::Column(index, top))
        });
        let sources = (0..4).map(Source::Cell).chain(columns);
        let targets = || {
            let places = (0..4).flat_map(|index| [Target::Cell(index), Target::Foundation(index)]);
            places.chain((0..8).map(Target::Column))
        };

        sources
            .flat_map(|source| targets().map(move |target| (source, target)))
            .filter_map(|(source, target)| {
                let mut next = table.clone();
                next.play(source, target).then_some(next)
            })
            .collect()
    }

    /// The solver has the same moves as the game. Moves that change nothing do not count.
    #[test]
    fn rules_are_the_same() {
        let mut random = Random::new(1);

        for number in 1..=50 {
            let mut table = Table::deal(number);

            for _ in 0..60 {
                let position = Position::from(&table);
                let mut found = HashSet::new();
                Rules.successors(&position, |(), next, _| {
                    found.insert(next);
                });
                found.remove(&position);

                table.play_safe();
                let next = moves(&table);
                let mut expected: HashSet<_> = next.iter().map(Position::from).collect();
                expected.remove(&position);
                assert_eq!(found, expected, "{number}");

                let Some(last) = u64::try_from(next.len()).ok().filter(|count| *count > 0) else {
                    break;
                };
                let index = usize::try_from(random.bits() % last).expect("it is small");
                table = next[index].clone();
            }
        }
    }

    /// Won games are won, also in the middle of them, and these are known to be lost.
    #[test]
    fn games_have_verdicts() {
        assert_eq!(Position::from(&Table::deal(1)).solve(), Verdict::Winnable);
        assert_eq!(Position::from(&Table::default()).0.len(), LENGTH);
        assert!(Board::EMPTY.into_position().is_won());

        for number in [146_692, 781_948] {
            let position = Position::from(&Table::deal(number));
            let sent = Position::from_bytes(&position.to_bytes());
            assert_eq!(sent, Some(position));
            assert_eq!(position.solve(), Verdict::Lost, "{number}");
        }
        assert_eq!(Position::from_bytes(&[0; 3]), None);
    }
}
