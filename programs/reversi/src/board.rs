//! The rules, and a computer player.

use retroui_app::Random;

/// Number of cells.
pub const CELLS: usize = 64;
/// The cells at the left edge.
const LEFT: u64 = 0x0101_0101_0101_0101;
/// The cells at the right edge.
const RIGHT: u64 = LEFT << 7;
/// The four corners, which can never be turned over.
const CORNERS: u64 = 0x8100_0000_0000_0081;
/// The cells next to the corners, which tend to give them away.
const TRAPS: u64 = 0x42C3_0000_0000_C342;
/// The directions as steps to the side and down.
const DIRECTIONS: [(i8, i8); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];
/// More than any position is worth.
const INFINITY: i32 = 1_000_000;

/// The discs, one bit per cell and row by row, as seen by the player whose turn it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Board {
    /// Discs of the player to move.
    pub own: u64,
    /// Discs of the opponent.
    pub other: u64,
}

/// Moves all discs one cell in a direction. Those at the edge fall off.
const fn step(discs: u64, (x, y): (i8, i8)) -> u64 {
    let discs = match x {
        -1 => (discs & !LEFT) >> 1,
        1 => (discs & !RIGHT) << 1,
        _ => discs,
    };

    match y {
        -1 => discs >> 8,
        1 => discs << 8,
        _ => discs,
    }
}

/// The cells whose bits are set.
pub fn cells(bits: u64) -> impl Iterator<Item = usize> {
    (0..CELLS).filter(move |cell| bits >> cell & 1 == 1)
}

/// The number of set bits.
pub fn count(bits: u64) -> i32 {
    bits.count_ones().cast_signed()
}

impl Board {
    /// The beginning of a game.
    pub const START: Self = Self {
        own: 1 << 28 | 1 << 35,
        other: 1 << 27 | 1 << 36,
    };

    /// The same position with the other player to move.
    pub const fn pass(self) -> Self {
        Self {
            own: self.other,
            other: self.own,
        }
    }

    /// The cells on which the player may put a disc.
    pub fn moves(self) -> u64 {
        let empty = !(self.own | self.other);

        DIRECTIONS.into_iter().fold(0, |moves, direction| {
            let mut line = step(self.own, direction) & self.other;
            for _ in 0..5 {
                line |= step(line, direction) & self.other;
            }

            moves | step(line, direction) & empty
        })
    }

    /// The discs that a disc on `cell` would turn over.
    fn turned(self, cell: usize) -> u64 {
        DIRECTIONS.into_iter().fold(0, |turned, direction| {
            let mut line = 0;
            let mut next = step(1 << cell, direction);

            while next & self.other != 0 {
                line |= next;
                next = step(next, direction);
            }

            if next & self.own == 0 {
                turned
            } else {
                turned | line
            }
        })
    }

    /// Puts a disc on a cell. Afterwards it is the turn of the opponent. Returns `None` if that is
    /// against the rules.
    pub fn play(self, cell: usize) -> Option<Self> {
        if self.moves() >> cell & 1 == 0 {
            return None;
        }

        let turned = self.turned(cell);

        Some(Self {
            own: self.other & !turned,
            other: self.own | turned | 1 << cell,
        })
    }

    /// Whether nobody can move any more.
    pub fn is_over(self) -> bool {
        self.moves() == 0 && self.pass().moves() == 0
    }

    /// How good the position looks for the player to move. Corners and many possible moves count
    /// more than discs, which change sides all the time.
    fn estimate(self) -> i32 {
        let weigh = |own: u64, other: u64, mask: u64| count(own & mask) - count(other & mask);
        let mobility = count(self.moves()) - count(self.pass().moves());

        40 * weigh(self.own, self.other, CORNERS) - 8 * weigh(self.own, self.other, TRAPS)
            + 4 * mobility
    }

    /// What the position is worth after `depth` more moves, if both play as well as they can.
    /// Everything outside of `low` to `high` does not matter.
    fn search(self, depth: u8, mut low: i32, high: i32) -> i32 {
        let moves = self.moves();

        if moves == 0 {
            if self.pass().moves() == 0 {
                return 1000 * (count(self.own) - count(self.other));
            }

            return -self.pass().search(depth, -high, -low);
        }

        if depth == 0 {
            return self.estimate();
        }

        for next in cells(moves).filter_map(|cell| self.play(cell)) {
            low = low.max(-next.search(depth - 1, -high, -low));

            if low >= high {
                break;
            }
        }

        low
    }

    /// The best move when looking `depth` moves ahead. `random` decides between equal ones.
    pub fn best(self, depth: u8, random: &mut Random) -> Option<usize> {
        let mut moves: Vec<_> = cells(self.moves()).collect();
        random.shuffle(&mut moves);

        let mut best = None;
        let mut low = -INFINITY;
        for cell in moves {
            let value = -self.play(cell)?.search(depth - 1, -INFINITY, -low);

            if value > low {
                low = value;
                best = Some(cell);
            }
        }

        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The number of different games after `depth` moves.
    fn games(board: Board, depth: u8) -> usize {
        if depth == 0 {
            return 1;
        }

        let moves = board.moves();
        if moves == 0 {
            return if board.is_over() {
                1
            } else {
                games(board.pass(), depth - 1)
            };
        }

        cells(moves)
            .filter_map(|cell| board.play(cell))
            .map(|next| games(next, depth - 1))
            .sum()
    }

    /// These numbers are known from others who have implemented the same rules.
    #[test]
    fn known_numbers_of_games() {
        let counted: Vec<_> = (1..=7).map(|depth| games(Board::START, depth)).collect();

        assert_eq!(counted, [4, 12, 56, 244, 1396, 8200, 55092]);
    }

    /// Who looks further ahead wins against a beginner, and all games come to an end.
    #[test]
    fn skill_matters() {
        let mut random = Random::new(7);
        let mut wins = 0;

        for game in 0..10 {
            let mut board = Board::START;
            let mut is_master = game % 2 == 0;

            while !board.is_over() {
                let depth = if is_master { 4 } else { 1 };
                board = match board.best(depth, &mut random) {
                    Some(cell) => board.play(cell).expect("the move is allowed"),
                    None => board.pass(),
                };
                is_master = !is_master;
            }

            let ahead = count(board.own) > count(board.other);
            wins += usize::from(ahead == is_master);
        }

        assert!(wins >= 8, "{wins}");
    }

    /// A free corner is taken.
    #[test]
    fn corners_are_taken() {
        let board = Board {
            own: 1 << 2 | 1 << 35,
            other: 1 << 1 | 1 << 27,
        };

        assert_eq!(board.best(2, &mut Random::new(1)), Some(0));
        assert_eq!(board.play(5), None);
    }
}
