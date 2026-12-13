//! The rules of Klondike.

use retroui_app::Random;

/// The four suits. Clubs and spades are black.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Suit {
    /// ♣
    Clubs,
    /// ♦
    Diamonds,
    /// ♥
    Hearts,
    /// ♠
    Spades,
}

impl Suit {
    /// All suits.
    pub const ALL: [Self; 4] = [Self::Clubs, Self::Diamonds, Self::Hearts, Self::Spades];

    /// Whether the suit is red.
    #[must_use]
    pub const fn is_red(self) -> bool {
        matches!(self, Self::Diamonds | Self::Hearts)
    }
}

/// A playing card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Card {
    /// From 1 for the ace to 13 for the king.
    pub rank: u8,
    /// The suit.
    pub suit: Suit,
}

/// One of the seven piles in the middle. Cards are listed from bottom to top.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Column {
    /// The cards that are face down, below the others.
    pub hidden: Vec<Card>,
    /// The cards that are face up. Only empty if `hidden` is empty, too.
    pub shown: Vec<Card>,
}

/// Where cards are taken from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The top of the waste.
    Waste,
    /// The top of a foundation.
    Foundation(usize),
    /// The shown cards of a column from this index on.
    Column(usize, usize),
}

/// Where cards are put.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// A pile that is built from ace to king in one suit.
    Foundation(usize),
    /// A column, which is built downwards in alternating colours.
    Column(usize),
}

/// All cards on the table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    /// The face down pile to draw from. The last card is on top.
    pub stock: Vec<Card>,
    /// The drawn cards. The last card is on top.
    pub waste: Vec<Card>,
    /// How many cards at the top of the waste are fanned out, from 0 to 3.
    pub fanned: usize,
    /// The piles to fill.
    pub foundations: [Vec<Card>; 4],
    /// The piles to play on.
    pub columns: [Column; 7],
}

impl Table {
    /// Deals a shuffled deck.
    pub fn deal(random: &mut Random) -> Self {
        let mut stock: Vec<_> = Suit::ALL
            .into_iter()
            .flat_map(|suit| (1..=13).map(move |rank| Card { rank, suit }))
            .collect();
        random.shuffle(&mut stock);

        let mut table = Self::default();
        for (index, column) in table.columns.iter_mut().enumerate() {
            column.hidden = stock.split_off(stock.len() - index);
            column.shown = stock.split_off(stock.len() - 1);
        }
        table.stock = stock;

        table
    }

    /// Turns over up to `count` cards, or the whole waste if the stock is empty.
    ///
    /// Returns whether anything changed.
    pub fn draw(&mut self, count: usize) -> bool {
        if self.stock.is_empty() {
            self.stock = self.waste.drain(..).rev().collect();
            self.fanned = 0;
            return !self.stock.is_empty();
        }

        let drawn = count.min(self.stock.len());
        let cards = self.stock.split_off(self.stock.len() - drawn);
        self.waste.extend(cards.into_iter().rev());
        self.fanned = drawn;

        true
    }

    /// The cards at `source`, from bottom to top. Empty if there are none.
    #[must_use]
    pub fn cards(&self, source: Source) -> &[Card] {
        let top = |pile: &'_ Vec<Card>| pile.len().saturating_sub(1);

        match source {
            Source::Waste => &self.waste[top(&self.waste)..],
            Source::Foundation(index) => {
                let pile = &self.foundations[index];
                &pile[top(pile)..]
            }
            Source::Column(index, from) => self.columns[index].shown.get(from..).unwrap_or(&[]),
        }
    }

    /// Whether the rules allow to put `cards` on `target`.
    fn accepts(&self, target: Target, cards: &[Card]) -> bool {
        let Some(first) = cards.first() else {
            return false;
        };

        match target {
            Target::Foundation(index) => {
                cards.len() == 1
                    && match self.foundations[index].last() {
                        Some(top) => top.suit == first.suit && top.rank + 1 == first.rank,
                        None => first.rank == 1,
                    }
            }
            Target::Column(index) => match self.columns[index].shown.last() {
                Some(top) => top.suit.is_red() != first.suit.is_red() && top.rank == first.rank + 1,
                None => first.rank == 13,
            },
        }
    }

    /// Moves cards and turns over what they leave uncovered. Returns whether the move is legal.
    pub fn play(&mut self, source: Source, target: Target) -> bool {
        let cards = self.cards(source).to_vec();

        if !self.accepts(target, &cards) {
            return false;
        }

        match source {
            Source::Waste => {
                self.waste.pop();
                // Keep showing the top card after the fan is used up.
                let least = usize::from(!self.waste.is_empty());
                self.fanned = self.fanned.saturating_sub(1).max(least);
            }
            Source::Foundation(index) => {
                self.foundations[index].pop();
            }
            Source::Column(index, from) => {
                let column = &mut self.columns[index];
                column.shown.truncate(from);

                if column.shown.is_empty() {
                    column.shown.extend(column.hidden.pop());
                }
            }
        }

        match target {
            Target::Foundation(index) => self.foundations[index].extend(cards),
            Target::Column(index) => self.columns[index].shown.extend(cards),
        }

        true
    }

    /// Moves a single card to the first foundation that takes it.
    pub fn play_home(&mut self, source: Source) -> bool {
        (0..self.foundations.len()).any(|index| self.play(source, Target::Foundation(index)))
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

    /// A card from its rank and suit.
    const fn card(rank: u8, suit: Suit) -> Card {
        Card { rank, suit }
    }

    /// Number of cards on the whole table.
    fn count(table: &Table) -> usize {
        table.stock.len()
            + table.waste.len()
            + table.foundations.iter().map(Vec::len).sum::<usize>()
            + table
                .columns
                .iter()
                .map(|column| column.hidden.len() + column.shown.len())
                .sum::<usize>()
    }

    /// Every column has one card more than the last, with only the top one face up.
    #[test]
    fn deals_all_cards() {
        let table = Table::deal(&mut Random::new(1));

        assert_eq!(count(&table), 52);
        assert_eq!(table.stock.len(), 24);
        for (index, column) in table.columns.iter().enumerate() {
            assert_eq!((column.hidden.len(), column.shown.len()), (index, 1));
        }
    }

    /// Going through the stock once and turning it over brings back the same order.
    #[test]
    fn stock_can_be_turned_over() {
        let mut table = Table::deal(&mut Random::new(1));
        let before = table.stock.clone();

        for _ in 0..8 {
            assert!(table.draw(3));
        }
        assert_eq!((table.stock.len(), table.fanned), (0, 3));

        assert!(table.draw(3));
        assert_eq!(table.stock, before);

        table.stock.clear();
        assert!(!table.draw(3), "nothing is left to turn over");
    }

    /// Columns go down in alternating colours, and empty ones take kings.
    #[test]
    fn column_rules() {
        let mut table = Table::default();
        table.columns[0].hidden = vec![card(2, Suit::Clubs)];
        table.columns[0].shown = vec![card(9, Suit::Hearts), card(8, Suit::Spades)];
        table.columns[1].shown = vec![card(10, Suit::Spades)];
        table.columns[2].shown = vec![card(10, Suit::Diamonds)];

        assert!(
            !table.play(Source::Column(0, 0), Target::Column(2)),
            "colour"
        );
        assert!(!table.play(Source::Column(0, 1), Target::Column(1)), "rank");
        assert!(
            !table.play(Source::Column(0, 0), Target::Column(3)),
            "no king"
        );
        assert!(table.play(Source::Column(0, 0), Target::Column(1)));

        assert_eq!(table.columns[1].shown.len(), 3);
        assert_eq!(
            table.columns[0].shown,
            [card(2, Suit::Clubs)],
            "turned over"
        );
        assert_eq!(table.columns[0].hidden.len(), 0);

        table.waste = vec![card(13, Suit::Clubs)];
        assert!(table.play(Source::Waste, Target::Column(3)));
        assert!(!table.play(Source::Waste, Target::Column(4)), "empty waste");
    }

    /// Foundations go up in one suit, one card at a time.
    #[test]
    fn foundation_rules() {
        let mut table = Table {
            waste: vec![card(2, Suit::Hearts), card(1, Suit::Hearts)],
            ..Table::default()
        };
        table.columns[0].shown = vec![card(2, Suit::Diamonds)];

        assert!(table.play_home(Source::Waste));
        assert!(!table.play_home(Source::Column(0, 0)));
        assert!(table.play_home(Source::Waste));
        assert_eq!(table.foundations[0].len(), 2);
        assert!(!table.is_won());
    }
}
