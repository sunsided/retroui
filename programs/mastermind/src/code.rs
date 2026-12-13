//! Codes and how well they match.

use retroui_app::Random;

/// Number of pegs in a code.
pub const PEGS: usize = 4;
/// Number of colours.
pub const COLORS: usize = 6;

/// The colours of the pegs, as numbers below [`COLORS`].
pub type Code = [usize; PEGS];

/// How well a guess matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Score {
    /// Pegs of the right colour at the right place.
    pub black: usize,
    /// Further pegs of the right colour, but at another place.
    pub white: usize,
}

/// A secret code. Colours can occur several times.
pub fn secret(random: &mut Random) -> Code {
    [(); PEGS].map(|()| random.below(COLORS))
}

/// Compares a guess with the secret code.
#[must_use]
pub fn compare(secret: &Code, guess: &Code) -> Score {
    let pairs = secret.iter().zip(guess);
    let black = pairs.filter(|(secret, guess)| secret == guess).count();

    let count = |code: &Code, color| code.iter().filter(|peg| **peg == color).count();
    let common: usize = (0..COLORS)
        .map(|color| count(secret, color).min(count(guess, color)))
        .sum();

    Score {
        black,
        white: common - black,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every peg counts only once, also if colours are repeated.
    #[test]
    fn scores() {
        for (secret, guess, black, white) in [
            ([0, 1, 2, 3], [0, 1, 2, 3], 4, 0),
            ([0, 1, 2, 3], [3, 2, 1, 0], 0, 4),
            ([0, 1, 2, 3], [4, 5, 4, 5], 0, 0),
            ([0, 0, 1, 1], [0, 0, 0, 1], 3, 0),
            ([0, 0, 1, 1], [1, 2, 0, 0], 0, 3),
            ([0, 1, 1, 2], [1, 1, 3, 3], 1, 1),
        ] {
            let score = Score { black, white };
            assert_eq!(compare(&secret, &guess), score, "{secret:?} {guess:?}");
            assert_eq!(compare(&guess, &secret), score, "{guess:?} {secret:?}");
        }
    }
}
