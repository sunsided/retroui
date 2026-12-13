//! What a worker gets to do.

use retroui_app::Random;

use crate::{board::Board, search::Search};

/// A position whose best move is wanted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Task {
    /// The discs, as seen by the player to move.
    pub board: Board,
    /// How many moves to look ahead, at least one.
    pub depth: u8,
    /// Decides between equal moves.
    pub seed: u64,
}

impl Task {
    /// The search that does this. Its result is the same wherever it runs.
    pub fn search(&self) -> Search {
        Search::new(self.board, self.depth, &mut Random::new(self.seed))
    }

    /// The task as a message.
    pub fn to_bytes(self) -> Vec<u8> {
        let Board { own, other } = self.board;
        let numbers = [own, other, self.seed].map(u64::to_le_bytes);

        [&[self.depth], numbers.as_flattened()].concat()
    }

    /// Reads a message.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (&depth, numbers) = bytes.split_first()?;
        let (numbers, []) = numbers.as_chunks() else {
            return None;
        };
        let &[own, other, seed] = numbers else {
            return None;
        };
        let [own, other, seed] = [own, other, seed].map(u64::from_le_bytes);

        (depth > 0).then_some(Self {
            board: Board { own, other },
            depth,
            seed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tasks survive the way to the worker, and damaged ones are noticed.
    #[test]
    fn tasks_are_messages() {
        let task = Task {
            board: Board::START,
            depth: 6,
            seed: u64::MAX - 1,
        };
        let bytes = task.to_bytes();

        assert_eq!(Task::from_bytes(&bytes), Some(task));
        assert_eq!(Task::from_bytes(&bytes[1..]), None);
        assert_eq!(Task::from_bytes(&[0; 25]), None);
        assert_eq!(Task::from_bytes(&[]), None);
    }
}
