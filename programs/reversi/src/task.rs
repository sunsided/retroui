//! What a worker gets to do.

use retroui_app::Random;
use serde::{Deserialize, Serialize};

use crate::{board::Board, search::Search};

/// A position whose best move is wanted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
}
