//! The rules: pairs of free tiles are taken off a pile.

use retroui_app::Random;

use crate::tiles::{Face, pairs};

/// Number of tiles.
pub const TILES: usize = 144;

/// The rows of the lowest layer: first column and number of tiles.
const ROWS: [(i8, i8); 8] = [
    (1, 12),
    (3, 8),
    (2, 10),
    (1, 12),
    (1, 12),
    (2, 10),
    (3, 8),
    (1, 12),
];

/// Where a tile lies. Columns and rows are counted in halves of a tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// Distance from the left.
    pub x: i8,
    /// Distance from the top.
    pub y: i8,
    /// How many tiles are below.
    pub layer: i8,
}

impl Place {
    /// Whether two tiles share a part of these columns or rows.
    const fn overlaps(one: i8, other: i8) -> bool {
        (one - other).abs() < 2
    }

    /// Whether this tile lies on another one, at least in part.
    const fn covers(self, other: Self) -> bool {
        self.layer > other.layer
            && Self::overlaps(self.x, other.x)
            && Self::overlaps(self.y, other.y)
    }

    /// Whether this tile touches the left (-1) or right (1) side of another one.
    const fn touches(self, other: Self, side: i8) -> bool {
        self.layer == other.layer && self.x == other.x + 2 * side && Self::overlaps(self.y, other.y)
    }
}

/// The pile, which looks like a turtle. The tiles are in the order in which they have to be drawn:
/// from bottom to top, and within a layer from right to left, as the left sides are visible.
fn places() -> Vec<Place> {
    let block = |layer, left, top, count: i8| {
        (0..count * count).map(move |index| Place {
            x: 2 * (left + index % count),
            y: 2 * (top + index / count),
            layer,
        })
    };
    let rows = (0..).zip(ROWS).flat_map(|(row, (first, count))| {
        (first..first + count).map(move |column| Place {
            x: 2 * column,
            y: 2 * row,
            layer: 0,
        })
    });
    let single = |x, y, layer| Place { x, y, layer };

    let mut places: Vec<_> = rows
        .chain([single(0, 7, 0), single(26, 7, 0), single(28, 7, 0)])
        .chain(block(1, 4, 1, 6))
        .chain(block(2, 5, 2, 4))
        .chain(block(3, 6, 3, 2))
        .chain([single(13, 7, 4)])
        .collect();
    places.sort_by_key(|place| (place.layer, -place.x, place.y));

    places
}

/// The tiles of a game.
pub struct Board {
    /// Where the tiles lie.
    pub places: Vec<Place>,
    /// The pictures of the tiles, in the same order.
    pub faces: Vec<Face>,
    /// Which tiles are still there, in the same order.
    pub present: Vec<bool>,
    /// The pairs that were taken, the last one at the end.
    taken: Vec<[usize; 2]>,
}

impl Board {
    /// Shuffles the tiles, so that the game can be won.
    pub fn new(random: &mut Random) -> Self {
        loop {
            if let Some(mut board) = Self::deal(random) {
                board.restart();
                return board;
            }
        }
    }

    /// Plays a game backwards: it takes free tiles off an unknown pile, and decides only then what
    /// they are. Returns the empty board, or `None` if that ends too early, as the last tiles lie on
    /// each other.
    fn deal(random: &mut Random) -> Option<Self> {
        let mut pairs = pairs();
        random.shuffle(&mut pairs);
        let mut board = Self {
            places: places(),
            faces: vec![Face::Dots(1); TILES],
            present: vec![true; TILES],
            taken: Vec::new(),
        };

        for pair in pairs {
            let mut free = board.free();
            if free.len() < 2 {
                return None;
            }

            random.shuffle(&mut free);
            let tiles = [free[0], free[1]];
            for (tile, face) in tiles.into_iter().zip(pair) {
                board.faces[tile] = face;
                board.present[tile] = false;
            }
            board.taken.push(tiles);
        }

        Some(board)
    }

    /// Number of tiles that are left.
    pub fn left(&self) -> usize {
        TILES - 2 * self.taken.len()
    }

    /// Whether a tile can be taken: nothing lies on it, and nothing on one of its sides.
    pub fn is_free(&self, tile: usize) -> bool {
        let place = self.places[tile];
        let mut covered = false;
        let mut sides = [false; 2];

        for (other, is_present) in self.places.iter().zip(&self.present) {
            if *is_present {
                covered |= other.covers(place);
                sides[0] |= other.touches(place, -1);
                sides[1] |= other.touches(place, 1);
            }
        }

        self.present[tile] && !covered && sides != [true; 2]
    }

    /// All tiles that can be taken.
    fn free(&self) -> Vec<usize> {
        (0..TILES).filter(|tile| self.is_free(*tile)).collect()
    }

    /// All pairs that can be taken.
    pub fn moves(&self) -> Vec<[usize; 2]> {
        let free = self.free();
        let mut moves = Vec::new();

        for (index, one) in free.iter().enumerate() {
            for other in &free[index + 1..] {
                if self.faces[*one].matches(self.faces[*other]) {
                    moves.push([*one, *other]);
                }
            }
        }

        moves
    }

    /// Takes two tiles. Returns whether that is allowed.
    pub fn take(&mut self, pair: [usize; 2]) -> bool {
        let [one, other] = pair;
        let is_pair = one != other && self.faces[one].matches(self.faces[other]);
        if !is_pair || !self.is_free(one) || !self.is_free(other) {
            return false;
        }

        for tile in pair {
            self.present[tile] = false;
        }
        self.taken.push(pair);

        true
    }

    /// Puts the last pair back. Returns whether there was one.
    pub fn undo(&mut self) -> bool {
        let pair = self.taken.pop();
        for tile in pair.into_iter().flatten() {
            self.present[tile] = true;
        }

        pair.is_some()
    }

    /// Puts all pairs back.
    pub fn restart(&mut self) {
        while self.undo() {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The turtle has a place for every tile, and all of them differ.
    #[test]
    fn all_tiles_have_a_place() {
        let places = places();
        assert_eq!(places.len(), TILES);
        assert_eq!(2 * pairs().len(), TILES);

        for (index, place) in places.iter().enumerate() {
            let collides = |other: &Place| {
                place.layer == other.layer
                    && Place::overlaps(place.x, other.x)
                    && Place::overlaps(place.y, other.y)
            };
            assert!(!places[index + 1..].iter().any(collides), "{place:?}");

            // Nothing floats.
            let has_ground = places.iter().any(|other| place.covers(*other));
            assert!(place.layer == 0 || has_ground);
        }
    }

    /// At first only tiles at the edges are free, like the one on top.
    #[test]
    fn inner_tiles_are_blocked() {
        let board = Board::new(&mut Random::new(1));
        let tile = |x, y, layer| {
            let mut places = board.places.iter();
            let wanted = Place { x, y, layer };
            places
                .position(|place| *place == wanted)
                .expect("it exists")
        };

        assert!(board.is_free(tile(13, 7, 4)));
        assert!(!board.is_free(tile(12, 6, 3)), "below the top");
        assert!(board.is_free(tile(0, 7, 0)));
        assert!(!board.is_free(tile(2, 6, 0)), "next to the left one");
        assert!(board.is_free(tile(2, 0, 0)));
        assert!(!board.is_free(tile(4, 0, 0)), "between two others");
    }

    /// Every game has all tiles and can be won, for example in the order of the deal.
    #[test]
    fn games_can_be_won() {
        let names = |faces: &mut dyn Iterator<Item = &Face>| {
            let mut names: Vec<_> = faces.map(|face| face.name()).collect();
            names.sort();
            names
        };
        let mut random = Random::new(1);

        for mut board in std::iter::repeat_with(|| Board::deal(&mut random))
            .flatten()
            .take(20)
        {
            let solution = board.taken.clone();
            board.restart();
            assert_eq!(board.left(), TILES);
            assert_eq!(
                names(&mut board.faces.iter()),
                names(&mut pairs().iter().flatten())
            );

            assert!(solution.into_iter().all(|pair| board.take(pair)));
            assert_eq!(board.left(), 0);
        }
    }

    /// Only free pairs can be taken, and undoing brings them back.
    #[test]
    fn pairs_are_taken() {
        let mut board = Board::new(&mut Random::new(1));
        let pair = board.moves()[0];
        assert!(!board.take([pair[0]; 2]), "one tile is no pair");
        assert!(board.take(pair));
        assert!(!board.take(pair), "it is gone");
        assert_eq!(board.left(), TILES - 2);

        assert!(board.undo());
        assert!(!board.undo());
        assert_eq!(board.left(), TILES);
        assert!(board.present.iter().all(|present| *present));
    }
}
