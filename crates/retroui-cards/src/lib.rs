//! Playing cards: what they are, how they look, and how they jump off the table after a victory.
#![forbid(unsafe_code)]

mod cascade;
mod picture;

pub use cascade::Cascade;
pub use picture::{SIZE, paint};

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

impl Card {
    /// Whether this card can lie on `below` in a column that goes down in alternating colours.
    #[must_use]
    pub const fn follows(self, below: Self) -> bool {
        self.suit.is_red() != below.suit.is_red() && self.rank + 1 == below.rank
    }
}
