//! The maze with a lever, a gate, a key and a door.
//!
//! ```mermaid
//! flowchart LR
//!     maze["amaze: a maze with some loops"] --> bridges["amaze: its bridges"]
//!     bridges --> level["a gate on one of them"]
//!     level --> search{"width-search: is there a way out?"}
//!     search -->|no| maze
//!     search -->|yes| play
//! ```
//!
//! Gate and door have to be on a bridge, the only way between two parts of the maze, or there would
//! be a way around them.

use amaze::{
    chokepoints::Chokepoints,
    generators::{MazeGenerator as _, RecursiveBacktracker},
    postprocess::{LoopRule, add_loops},
    topology::{PassageGrid, SquareTopology, Topology as _},
};
use retroui_app::Random;
use width_search::{WidthProblem, hiw};

/// What the player has done so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Progress {
    /// The lever was pulled, so the gate is open.
    pub lever: bool,
    /// The key was found, which opens the door.
    pub key: bool,
}

impl Progress {
    /// Numbers of what was done.
    fn features(self, out: &mut Vec<u32>) {
        out.extend(self.lever.then_some(0));
        out.extend(self.key.then_some(1));
    }
}

/// A dungeon. Cells are numbered row by row. Between and around them are walls, and together they are
/// the tiles that one walks on or sees.
pub struct Level {
    /// The passages between the cells.
    maze: PassageGrid<SquareTopology>,
    /// Number of cells in a row, and of rows.
    size: usize,
    /// Where the player starts.
    pub start: usize,
    /// The cell with the lever on its wall.
    pub lever: usize,
    /// The cell with the key.
    pub key: usize,
    /// The cell with the stairs, behind the door.
    pub exit: usize,
    /// The cells before and behind the gate.
    pub gate: [usize; 2],
    /// The cells before and behind the door.
    pub door: [usize; 2],
}

impl Level {
    /// A dungeon with `size` times `size` cells, at least 5, that has a solution.
    pub fn new(size: usize, random: &mut Random) -> Self {
        loop {
            let level = Self::generate(size, random);
            if let Some(level) = level.filter(|level| level.plan().is_some()) {
                return level;
            }
        }
    }

    /// Makes a maze and looks for places for everything. Not every maze has them.
    fn generate(size: usize, random: &mut Random) -> Option<Self> {
        let topology = SquareTopology::new(size, size);
        let mut maze = RecursiveBacktracker::new(random.bits()).generate(topology);
        let loops = LoopRule::Shortcut { min_detour: size };
        add_loops(&mut maze, size / 2, loops, random.bits());

        // The stairs are at the end of the longest way.
        let (start, exit, _) = maze.diameter(random.below(size * size));
        let neighbour = maze.open_neighbours(exit).next()?;
        if maze.degree(exit) != 1 {
            return None;
        }
        let door = [neighbour, exit];

        let gates: Vec<_> = bridges(&maze)
            .filter_map(|bridge| Gate::new(&maze, bridge, start, door))
            .collect();
        let gate = gates.get(random.below(gates.len().max(1)))?;

        let is_dead_end = |cell: &usize| maze.degree(*cell) == 1 && *cell != start;
        let before = gate.before.iter().copied().filter(is_dead_end);
        // Right before the door there would be nothing to look for.
        let behind = gate.behind.iter().copied().filter(|cell| *cell != door[0]);

        let level = Self {
            lever: farthest(&maze, start, before)?,
            key: farthest(&maze, gate.cells[1], behind)?,
            gate: gate.cells,
            maze,
            size,
            start,
            exit,
            door,
        };

        // Back to back, lever and stairs would need the same wall.
        (level.end_wall(level.lever) != level.end_wall(exit)).then_some(level)
    }

    /// The cells on the way from the start to the stairs, with everything that has to be done. `None`
    /// if there is none.
    pub fn plan(&self) -> Option<Vec<usize>> {
        let quest = Quest { level: self };
        let features = |state: &State, out: &mut Vec<u32>| state.progress.features(out);

        // Nothing is missed: every set of things that were done is new, and in each of them every cell.
        hiw(&quest, features, 2, 2, 1).plan
    }

    /// Number of tiles in a row, and of rows.
    pub const fn tiles(&self) -> usize {
        2 * self.size + 1
    }

    /// Column and row of the tile of a cell.
    pub const fn tile(&self, cell: usize) -> [usize; 2] {
        [2 * (cell % self.size) + 1, 2 * (cell / self.size) + 1]
    }

    /// The tile between two neighbouring cells.
    pub const fn between(&self, [a, b]: [usize; 2]) -> [usize; 2] {
        let ([x, y], [next_x, next_y]) = (self.tile(a), self.tile(b));

        [usize::midpoint(x, next_x), usize::midpoint(y, next_y)]
    }

    /// The wall at the end of a cell with one neighbour, opposite of that.
    pub fn end_wall(&self, cell: usize) -> Option<[usize; 2]> {
        let neighbour = self.maze.open_neighbours(cell).next()?;
        let ([x, y], [from_x, from_y]) = (self.tile(cell), self.between([cell, neighbour]));

        Some([2 * x - from_x, 2 * y - from_y])
    }

    /// Which tiles are walls, row by row.
    pub fn walls(&self) -> Vec<bool> {
        let width = self.tiles();
        let mut walls = vec![true; width * width];
        let cells = self.maze.topology().cells();

        for cell in cells {
            let neighbours = self.maze.open_neighbours(cell);
            let passages = neighbours.map(|next| self.between([cell, next]));

            for [x, y] in passages.chain([self.tile(cell)]) {
                walls[y * width + x] = false;
            }
        }

        walls
    }
}

/// The passages without which the maze falls apart.
fn bridges(maze: &PassageGrid<SquareTopology>) -> impl Iterator<Item = (usize, usize)> {
    let cells = maze.topology().cells();
    let neighbours: Vec<Vec<_>> = cells.map(|c| maze.open_neighbours(c).collect()).collect();

    Chokepoints::of(&neighbours).bridges.into_iter()
}

/// The cell that is the farthest away.
fn farthest(
    maze: &PassageGrid<SquareTopology>,
    from: usize,
    cells: impl Iterator<Item = usize>,
) -> Option<usize> {
    let distances = maze.distances(from);

    cells.max_by_key(|cell| distances[*cell])
}

/// A place for the gate.
struct Gate {
    /// The cells before and behind it.
    cells: [usize; 2],
    /// Everything before it, as seen from the start.
    before: Vec<usize>,
    /// Everything behind it but the stairs.
    behind: Vec<usize>,
}

impl Gate {
    /// Puts the gate on a bridge, unless there is too little before or behind it.
    fn new(
        maze: &PassageGrid<SquareTopology>,
        (a, b): (usize, usize),
        start: usize,
        door: [usize; 2],
    ) -> Option<Self> {
        let mut closed = maze.clone();
        closed.close_passage(a, b);
        let distances = closed.distances(start);
        let is_before = |cell: &usize| distances[*cell].is_some();

        let cells = maze.topology().cells().filter(|cell| *cell != door[1]);
        let (before, behind): (Vec<_>, Vec<_>) = cells.partition(is_before);
        let least = maze.topology().cell_count() / 6;

        (before.len() >= least && behind.len() >= least).then(|| Self {
            cells: if is_before(&a) { [a, b] } else { [b, a] },
            before,
            behind,
        })
    }
}

/// Where the player is and what was done.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct State {
    /// The cell.
    cell: usize,
    /// What was done.
    progress: Progress,
}

/// The search for the stairs.
struct Quest<'a> {
    /// The dungeon.
    level: &'a Level,
}

impl WidthProblem for Quest<'_> {
    type State = State;
    type Action = usize;

    fn initial_state(&self) -> State {
        State {
            cell: self.level.start,
            progress: Progress::default(),
        }
    }

    fn successors(&self, state: &State, out: &mut Vec<(usize, State)>) {
        let State { cell, progress } = *state;
        let level = self.level;

        for next in level.maze.open_neighbours(cell) {
            let leads_through = |[a, b]: [usize; 2]| [[a, b], [b, a]].contains(&[cell, next]);
            let is_blocked = leads_through(level.gate) && !progress.lever
                || leads_through(level.door) && !progress.key;

            if !is_blocked {
                let progress = Progress {
                    lever: progress.lever || next == level.lever,
                    key: progress.key || next == level.key,
                };
                out.push((
                    next,
                    State {
                        cell: next,
                        progress,
                    },
                ));
            }
        }
    }

    fn features(&self, state: &State, out: &mut Vec<u32>) {
        state.progress.features(out);
        out.push(2 + u32::try_from(state.cell).expect("mazes are small"));
    }

    fn num_features(&self) -> usize {
        2 + self.level.maze.topology().cell_count()
    }

    fn is_goal(&self, state: &State) -> bool {
        state.cell == self.level.exit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Size;

    /// No cell has this number.
    const NOWHERE: usize = usize::MAX;

    /// Every dungeon can be solved, but only with lever and key, in this order.
    #[test]
    fn everything_is_needed() {
        let mut random = Random::new(1);

        for size in Size::ALL.map(Size::cells) {
            for _ in 0..50 {
                let mut level = Level::new(size, &mut random);
                let plan = level.plan().expect("there is a way");
                let first = |cell| {
                    let index = plan.iter().position(|step| *step == cell);
                    index.expect("the way leads there")
                };
                assert!(first(level.lever) < first(level.gate[1]));
                assert!(first(level.gate[1]) <= first(level.key));
                assert!(first(level.key) < first(level.exit));
                assert_eq!(plan.last(), Some(&level.exit));

                let place = std::mem::replace(&mut level.lever, NOWHERE);
                assert_eq!(level.plan(), None);
                level.lever = place;
                level.key = NOWHERE;
                assert_eq!(level.plan(), None);
            }
        }
    }
}
