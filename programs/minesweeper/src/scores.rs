//! The best times, kept in the file `winmine.ini`.

use std::fmt::Write as _;

use retroui_app::System;

use super::field::Level;

/// Name of the file.
const FILE: &str = "winmine.ini";
/// The longest time that is displayed and the one to beat at first.
pub const MAX_SECONDS: u16 = 999;

/// The best time of a level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Score {
    /// How long it took.
    pub seconds: u16,
    /// Who it was.
    pub name: String,
}

/// The best times in the order of [`Level::ALL`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scores([Score; 3]);

impl Default for Scores {
    fn default() -> Self {
        Self([(); 3].map(|()| Score {
            seconds: MAX_SECONDS,
            name: "Anonymous".into(),
        }))
    }
}

impl Scores {
    /// Reads the file.
    ///
    /// # Errors
    /// Describes the problem if there is a file that cannot be read.
    pub fn load(system: &mut System) -> Result<Self, String> {
        Ok(Self::decode(&system.read_file(FILE)?.unwrap_or_default()))
    }

    /// Writes the file.
    ///
    /// # Errors
    /// Describes the problem if that fails.
    pub fn save(&self, system: &mut System) -> Result<(), String> {
        system.write_file(FILE, &self.encode())
    }

    /// The best time of a level.
    pub const fn best(&self, level: Level) -> &Score {
        &self.0[level as usize]
    }

    /// Replaces the best time of a level.
    pub fn set(&mut self, level: Level, score: Score) {
        self.0[level as usize] = score;
    }

    /// One line per level: the name of the level, the seconds and the player.
    fn encode(&self) -> String {
        Level::ALL
            .into_iter()
            .fold(String::new(), |mut text, level| {
                let Score { seconds, name } = self.best(level);
                let _ = writeln!(text, "{}={seconds} {name}", level.name());
                text
            })
    }

    /// Reads the lines of [`Scores::encode`]. Unknown lines are skipped.
    fn decode(text: &str) -> Self {
        let mut scores = Self::default();

        for level in Level::ALL {
            let score = text.lines().find_map(|line| {
                let value = line.strip_prefix(level.name())?.strip_prefix('=')?;
                let (seconds, name) = value.split_once(' ')?;

                Some(Score {
                    seconds: seconds.parse().ok()?,
                    name: name.into(),
                })
            });

            if let Some(score) = score {
                scores.set(level, score);
            }
        }

        scores
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Scores survive the file, and damaged lines only lose themselves.
    #[test]
    fn file_round_trip() {
        let mut scores = Scores::default();
        let score = Score {
            seconds: 12,
            name: "Ada = Lovelace".into(),
        };
        scores.set(Level::Expert, score.clone());

        assert_eq!(Scores::decode(&scores.encode()), scores);

        let damaged = Scores::decode("Beginner=fast me\nExpert=12 Ada = Lovelace");
        assert_eq!(damaged.best(Level::Expert), &score);
        assert_eq!(damaged.best(Level::Beginner).seconds, MAX_SECONDS);
    }
}
