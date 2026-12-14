//! The random numbers of Visual Basic.

use crate::value::Value;

/// How many different numbers there are.
const RANGE: u32 = 1 << 24;

/// Makes numbers that seem random. Without `Randomize` they are the same in every run, and the same
/// as in Visual Basic.
pub struct Random(u32);

impl Default for Random {
    fn default() -> Self {
        Self(0x0005_0000)
    }
}

impl Random {
    /// Goes on to the next number.
    pub const fn advance(&mut self) {
        let next = self.0.wrapping_mul(0x43FD_43FD).wrapping_add(0x00C3_9EC3);
        self.0 = next % RANGE;
    }

    /// Starts over at a place that depends on `seed`.
    pub const fn reseed(&mut self, seed: f64) {
        let bits = seed.to_bits();
        let [.., high, middle, low, _, _, _, _, _] = (bits ^ (bits >> 24)).to_be_bytes();
        self.0 = u32::from_be_bytes([0, high, middle, low]);
    }

    /// The current number, from 0 up to but not including 1.
    pub fn value(&self) -> Value {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "24 bits fit into the mantissa"
        )]
        let number = (f64::from(self.0) / f64::from(RANGE)) as f32;

        Value::Single(number)
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// From any seed, all numbers are from 0 up to but not including 1.
    #[kani::proof]
    fn numbers_are_below_one() {
        let mut random = Random::default();
        random.reseed(kani::any());
        if kani::any() {
            random.advance();
        }

        assert!(random.0 < RANGE);
        assert!(matches!(random.value(), Value::Single(number) if (0.0..1.0).contains(&number)));
    }
}
