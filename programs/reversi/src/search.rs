//! The computer player, which looks some moves ahead.
//!
//! An interpreter runs the game, and a window must not keep the desktop waiting. So the search can
//! stop after any move and go on in the next frame. What a recursive function would keep in its
//! variables is in a list of [`Node`]s for that.

use retroui_app::Random;

use crate::board::{Board, cells, count};

/// More than any position is worth.
const INFINITY: i32 = 1_000_000;

/// A position whose moves are being tried.
struct Node {
    /// The discs, as seen by the player to move.
    board: Board,
    /// The moves that were not tried yet.
    moves: u64,
    /// How many moves to look ahead from here.
    depth: u8,
    /// What the player can get at least.
    low: i32,
    /// The opponent does not allow more than this, so there is no need to look any further then.
    high: i32,
    /// Whether the same player has moved before, because the other one had to pass.
    after_pass: bool,
}

/// What follows after a move.
enum Next {
    /// The position has this value for the player who has moved.
    Value(i32),
    /// It depends on further moves.
    Open(Node),
}

impl Node {
    /// Tries a move.
    fn follow(&self, cell: usize) -> Next {
        let board = self.board.put(cell);
        let depth = self.depth - 1;
        let moves = board.moves();

        if moves != 0 {
            return if depth == 0 {
                Next::Value(-board.estimate())
            } else {
                Next::Open(Self {
                    board,
                    moves,
                    depth,
                    low: -self.high,
                    high: -self.low,
                    after_pass: false,
                })
            };
        }

        let board = board.pass();
        let moves = board.moves();

        if moves == 0 {
            Next::Value(1000 * (count(board.own) - count(board.other)))
        } else if depth == 0 {
            Next::Value(board.estimate())
        } else {
            Next::Open(Self {
                board,
                moves,
                depth,
                low: self.low,
                high: self.high,
                after_pass: true,
            })
        }
    }
}

/// A search for the best move.
pub struct Search {
    /// The position itself.
    root: Node,
    /// The moves that were not tried yet, in random order to choose between equal ones.
    moves: Vec<usize>,
    /// The move that is being tried.
    current: Option<usize>,
    /// The best move so far.
    best: Option<usize>,
    /// The positions on the way from the root to the one in question.
    nodes: Vec<Node>,
}

impl Search {
    /// Prepares to look `depth` moves ahead, which is at least one. `random` decides between equal
    /// moves.
    pub fn new(board: Board, depth: u8, random: &mut Random) -> Self {
        let mut moves: Vec<_> = cells(board.moves()).collect();
        random.shuffle(&mut moves);

        Self {
            root: Node {
                board,
                moves: 0,
                depth,
                low: -INFINITY,
                high: INFINITY,
                after_pass: false,
            },
            moves,
            current: None,
            best: None,
            nodes: Vec::new(),
        }
    }

    /// The best move that was found. `None` if there is no move at all.
    pub const fn best(&self) -> Option<usize> {
        self.best
    }

    /// Tries up to `count` moves. Returns whether the search is complete.
    pub fn run(&mut self, count: usize) -> bool {
        for _ in 0..count {
            if !self.step() {
                return true;
            }
        }

        false
    }

    /// Tries the next move. Returns `false` if there is none.
    fn step(&mut self) -> bool {
        let next = if let Some(node) = self.nodes.last_mut() {
            let cell = cells(node.moves).next().expect("finished nodes are closed");
            node.moves &= node.moves - 1;
            node.follow(cell)
        } else {
            self.current = self.moves.pop();
            let Some(cell) = self.current else {
                return false;
            };
            self.root.follow(cell)
        };

        match next {
            Next::Open(node) => self.nodes.push(node),
            Next::Value(value) => self.take(value),
        }

        true
    }

    /// Takes the value of a move, and closes all positions that are decided by it.
    fn take(&mut self, mut value: i32) {
        while let Some(node) = self.nodes.last_mut() {
            node.low = node.low.max(value);
            if node.moves != 0 && node.low < node.high {
                return;
            }

            value = if node.after_pass { node.low } else { -node.low };
            self.nodes.pop();
        }

        if value > self.root.low {
            self.root.low = value;
            self.best = self.current;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The best move without any breaks.
    fn best(board: Board, depth: u8, random: &mut Random) -> Option<usize> {
        let mut search = Search::new(board, depth, random);
        while !search.run(100) {}

        search.best()
    }

    /// What the position is worth, by trying everything in the simplest way.
    fn value(board: Board, depth: u8) -> i32 {
        if board.is_over() {
            return 1000 * (count(board.own) - count(board.other));
        }

        let moves = board.moves();
        if moves == 0 {
            return -value(board.pass(), depth);
        }

        if depth == 0 {
            return board.estimate();
        }

        let values = cells(moves).map(|cell| -value(board.put(cell), depth - 1));
        values.max().expect("there are moves")
    }

    /// The search skips a lot, but never misses the best move. Random games lead to all kinds of
    /// positions, also to those where someone has to pass.
    #[test]
    fn finds_the_best_move() {
        let mut random = Random::new(3);

        for _ in 0..6 {
            let mut board = Board::START;

            while !board.is_over() {
                let moves: Vec<_> = cells(board.moves()).collect();
                if moves.is_empty() {
                    board = board.pass();
                    continue;
                }

                let found = best(board, 3, &mut random).expect("there are moves");
                assert_eq!(-value(board.put(found), 2), value(board, 3), "{board:?}");
                board = board.put(moves[random.below(moves.len())]);
            }
        }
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
                board = match best(board, depth, &mut random) {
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

        assert_eq!(best(board, 1, &mut Random::new(1)), Some(0));
    }
}
