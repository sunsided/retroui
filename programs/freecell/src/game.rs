//! The rules of `FreeCell`.

use retroui_cards::{Card, Suit};

/// The largest number of a game.
pub const GAMES: u32 = 1_000_000;
/// All games that cannot be won, as [`Position::solve`](crate::solver::Position::solve) has proved.
pub const LOST: [u32; 8] = [
    11_982, 146_692, 186_216, 455_889, 495_505, 512_118, 517_776, 781_948,
];

/// Where cards are taken from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A free cell.
    Cell(usize),
    /// The cards of a column from this index on.
    Column(usize, usize),
}

/// Where cards are put.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// A free cell, which has room for one card.
    Cell(usize),
    /// A pile that is built from ace to king in one suit.
    Foundation(usize),
    /// A column, which is built downwards in alternating colours.
    Column(usize),
}

/// All cards on the table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    /// The free cells.
    pub cells: [Option<Card>; 4],
    /// The piles to fill.
    pub foundations: [Vec<Card>; 4],
    /// The piles to play on. The last card is on top.
    pub columns: [Vec<Card>; 8],
}

impl Table {
    /// Deals the game with this number. The cards are the same as in `FreeCell` for Windows, so that
    /// players can talk about a game.
    #[must_use]
    pub fn deal(number: u32) -> Self {
        let mut deck: Vec<_> = (1..=13)
            .flat_map(|rank| Suit::ALL.map(|suit| Card { rank, suit }))
            .collect();
        let mut table = Self::default();
        let mut seed = number;

        for index in 0..deck.len() {
            // The random numbers of the C library of Windows.
            seed = seed.wrapping_mul(214_013).wrapping_add(2_531_011);
            let [_, _, low, high] = seed.to_le_bytes();
            let random = usize::from(u16::from_le_bytes([low, high & 0x7F]));
            let card = deck.swap_remove(random % deck.len());
            table.columns[index % table.columns.len()].push(card);
        }

        table
    }

    /// The cards at `source`, from bottom to top. Empty if they cannot be moved together, because
    /// they are not in order.
    #[must_use]
    pub fn cards(&self, source: Source) -> &[Card] {
        match source {
            Source::Cell(index) => self.cells[index].as_slice(),
            Source::Column(index, from) => {
                let cards = self.columns[index].get(from..).unwrap_or(&[]);
                let is_run = cards.windows(2).all(|pair| pair[1].follows(pair[0]));

                if is_run { cards } else { &[] }
            }
        }
    }

    /// How many cards can be moved to `target` at once. Cards move one by one, and wait in free
    /// cells and empty columns in the meantime.
    fn capacity(&self, target: Target) -> usize {
        let Target::Column(target) = target else {
            return 1;
        };
        let cells = self.cells.iter().filter(|cell| cell.is_none()).count();
        let columns = self.columns.iter().enumerate();
        let empty = columns.filter(|(index, column)| *index != target && column.is_empty());

        (cells + 1) << empty.count()
    }

    /// Whether the rules allow to put `cards` on `target`.
    fn accepts(&self, target: Target, cards: &[Card]) -> bool {
        let Some(first) = cards.first() else {
            return false;
        };

        cards.len() <= self.capacity(target)
            && match target {
                Target::Cell(index) => self.cells[index].is_none(),
                Target::Foundation(index) => match self.foundations[index].last() {
                    Some(top) => top.suit == first.suit && top.rank + 1 == first.rank,
                    None => first.rank == 1,
                },
                Target::Column(index) => match self.columns[index].last() {
                    Some(top) => first.follows(*top),
                    None => true,
                },
            }
    }

    /// Moves cards. Returns whether the move is legal.
    pub fn play(&mut self, source: Source, target: Target) -> bool {
        let cards = self.cards(source).to_vec();

        if !self.accepts(target, &cards) {
            return false;
        }

        match source {
            Source::Cell(index) => self.cells[index] = None,
            Source::Column(index, from) => self.columns[index].truncate(from),
        }

        match target {
            Target::Cell(index) => self.cells[index] = cards.first().copied(),
            Target::Foundation(index) => self.foundations[index].extend(cards),
            Target::Column(index) => self.columns[index].extend(cards),
        }

        true
    }

    /// Moves a single card out of the way: to a foundation, or to a free cell.
    pub fn play_away(&mut self, source: Source) -> bool {
        let is_stored = matches!(source, Source::Cell(_));

        (0..4).any(|index| self.play(source, Target::Foundation(index)))
            || !is_stored && (0..4).any(|index| self.play(source, Target::Cell(index)))
    }

    /// Moves all cards to the foundations that no other card can need any more.
    pub fn play_safe(&mut self) {
        while let Some((source, target)) = self.safe_move() {
            self.play(source, target);
        }
    }

    /// A card that can go to a foundation and is not needed in a column.
    fn safe_move(&self) -> Option<(Source, Target)> {
        let moves = self.sources().flat_map(|source| {
            let targets = (0..4).map(Target::Foundation);
            targets.map(move |target| (source, target))
        });

        moves.into_iter().find(|(source, target)| {
            let cards = self.cards(*source);
            self.accepts(*target, cards) && cards.iter().all(|card| self.is_safe(*card))
        })
    }

    /// Whether all cards that could be put on this one in a column are on the foundations. Aces and
    /// twos are always safe, as aces never need a column.
    fn is_safe(&self, card: Card) -> bool {
        let home = |suit: Suit| {
            let piles = self.foundations.iter();
            let tops = piles.filter_map(|pile| pile.last());
            tops.filter(|top| top.suit == suit)
                .map(|top| top.rank)
                .sum::<u8>()
        };
        let mut others = Suit::ALL
            .into_iter()
            .filter(|suit| suit.is_red() != card.suit.is_red());

        card.rank <= 2 || others.all(|suit| home(suit) + 1 >= card.rank)
    }

    /// The single cards that can be moved, as far as there is a place for them.
    fn sources(&self) -> impl Iterator<Item = Source> {
        let cells = (0..4).map(Source::Cell);
        let columns = self.columns.iter().enumerate();
        let tops = columns.filter_map(|(index, column)| {
            let top = column.len().checked_sub(1)?;
            Some(Source::Column(index, top))
        });

        cells.chain(tops)
    }

    /// Whether the game is lost, as no card can be moved.
    #[must_use]
    pub fn is_stuck(&self) -> bool {
        let targets = || {
            let cells = (0..4).map(Target::Cell);
            let foundations = (0..4).map(Target::Foundation);
            cells.chain(foundations).chain((0..8).map(Target::Column))
        };
        let can_move = |source| targets().any(|target| self.accepts(target, self.cards(source)));

        !self.is_won() && !self.sources().any(can_move)
    }

    /// Whether all cards are on the foundations.
    #[must_use]
    pub fn is_won(&self) -> bool {
        self.foundations.iter().all(|pile| pile.len() == 13)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads cards like `TD 9S`.
    fn cards(text: &str) -> Vec<Card> {
        let card = |name: &str| {
            let (rank, suit) = name.split_at(1);
            let rank = "A23456789TJQK".find(rank).expect("it is a rank") + 1;
            let suit = "CDHS".find(suit).expect("it is a suit");
            Card {
                rank: u8::try_from(rank).expect("it is small"),
                suit: Suit::ALL[suit],
            }
        };

        text.split_whitespace().map(card).collect()
    }

    /// The first game has the same cards as everywhere else.
    #[test]
    fn deals_the_known_games() {
        let table = Table::deal(1);
        let rows = [
            "JD 2D 9H JC 5D 7H 7C 5H",
            "KD KC 9S 5S AD QC KH 3H",
            "2S KS 9D QD JS AS AH 3C",
            "4C 5C TS QH 4H AC 4D 7S",
            "3S TD 4S TH 8H 2C JH 7D",
            "6D 8S 8D QS 6C 3D 8C TC",
            "6S 9C 2H 6H",
        ];

        for (row, text) in rows.into_iter().enumerate() {
            let columns = table.columns.iter();
            let dealt: Vec<_> = columns
                .filter_map(|column| column.get(row).copied())
                .collect();
            assert_eq!(dealt, cards(text));
        }
    }

    /// As many cards move at once as there is room for on the way.
    #[test]
    fn runs_need_room() {
        let mut table = Table {
            cells: [
                cards("KC")[0],
                cards("KD")[0],
                cards("KH")[0],
                cards("KS")[0],
            ]
            .map(Some),
            ..Table::default()
        };
        for column in &mut table.columns {
            *column = cards("2C");
        }
        table.columns[0] = cards("9C 8H 7S 6D 5C");
        table.columns[1] = cards("9S");

        let (run, target) = (Source::Column(0, 1), Target::Column(1));
        assert!(!table.play(run, target), "there is no room at all");
        table.cells[0] = None;
        table.columns[2].clear();
        assert!(!table.clone().play(run, Target::Column(2)), "2 of 4");
        assert!(table.play(run, target), "4 of 4");
        assert_eq!(table.columns[1], cards("9S 8H 7S 6D 5C"));

        assert_eq!(table.cards(Source::Column(1, 0)).len(), 5);
        table.columns[1].push(cards("AS")[0]);
        assert_eq!(table.cards(Source::Column(1, 0)), [], "not in order");
    }

    /// Free cells take one card each, and give it back.
    #[test]
    fn cells_hold_cards() {
        let mut table = Table::default();
        table.columns[0] = cards("3C 2H AD");

        assert!(table.play_away(Source::Column(0, 2)));
        assert_eq!(table.foundations[0], cards("AD"));
        assert!(table.play_away(Source::Column(0, 1)));
        assert_eq!(table.cells[0], Some(cards("2H")[0]));
        assert!(!table.play_away(Source::Cell(0)), "it is stored already");
        assert!(!table.play(Source::Column(0, 0), Target::Cell(0)), "taken");
        assert!(table.play(Source::Cell(0), Target::Column(0)));
        assert_eq!(table.cells[0], None);
    }

    /// Only cards that nothing can be put on any more leave by themselves.
    #[test]
    fn safe_cards_go_home() {
        let mut table = Table::default();
        table.columns[0] = cards("3H 2H AH");
        table.play_safe();
        assert_eq!(table.columns[0], cards("3H"), "a black 2 may need it");

        table.columns[1] = cards("2S AS");
        table.columns[2] = cards("2C AC");
        table.play_safe();
        assert_eq!(table.columns[0], []);
        assert_eq!(table.foundations[0], cards("AH 2H 3H"));
    }

    /// The game is lost without any move, but not after the last one.
    #[test]
    fn notices_the_end() {
        let mut table = Table {
            cells: [
                cards("KC")[0],
                cards("KD")[0],
                cards("KH")[0],
                cards("KS")[0],
            ]
            .map(Some),
            ..Table::default()
        };
        for column in &mut table.columns {
            *column = cards("5S");
        }
        assert!(table.is_stuck());
        table.columns[0] = cards("4H");
        assert!(!table.is_stuck());

        let mut table = Table::default();
        for (pile, suit) in table.foundations.iter_mut().zip(Suit::ALL) {
            pile.extend((1..=13).map(|rank| Card { rank, suit }));
        }
        assert!(table.is_won() && !table.is_stuck());
    }
}
