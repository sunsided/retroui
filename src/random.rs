//! Random numbers for games. Not suitable for anything that must not be guessed.

use jiff::Timestamp;

/// A generator of the `SplitMix64` family.
#[derive(Clone, Debug)]
pub struct Random(u64);

impl Random {
    /// A generator that always yields the same sequence for the same `seed`.
    pub const fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// A generator that starts differently every time.
    pub fn from_clock() -> Self {
        // The lowest bits change fastest; the sign and the seconds do not matter.
        Self::new(Timestamp::now().as_microsecond().unsigned_abs())
    }

    /// The next 64 random bits.
    const fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut bits = self.0;
        bits = (bits ^ (bits >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        bits = (bits ^ (bits >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);

        bits ^ (bits >> 31)
    }

    /// A number from 0 up to, but not including, `end`.
    ///
    /// # Panics
    /// If `end` is zero.
    pub fn below(&mut self, end: usize) -> usize {
        let end = u64::try_from(end).expect("usize has at most 64 bits");

        usize::try_from(self.next() % end).expect("the result is smaller than a usize")
    }

    /// Brings `items` into a random order.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for index in (1..items.len()).rev() {
            items.swap(index, self.below(index + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shuffling keeps all items, and depends on nothing but the seed.
    #[test]
    fn shuffle_permutes() {
        let shuffled = |seed| {
            let mut items: Vec<_> = (0..52).collect();
            Random::new(seed).shuffle(&mut items);
            items
        };

        assert_eq!(shuffled(1), shuffled(1));
        assert_ne!(shuffled(1), shuffled(2));

        let mut sorted = shuffled(1);
        sorted.sort_unstable();
        assert_eq!(sorted, (0..52).collect::<Vec<_>>());
    }
}
