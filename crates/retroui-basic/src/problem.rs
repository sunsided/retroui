//! Errors in the source text.

use std::fmt;

/// A position in the source text of a unit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    /// Line, starting with 1.
    pub line: u32,
    /// Character in the line, starting with 1.
    pub column: u32,
}

/// Why a program cannot be compiled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// Index of the unit.
    pub unit: usize,
    /// Where it is.
    pub position: Position,
    /// A description for the user, without a full stop.
    pub text: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Position { line, column } = self.position;

        write!(formatter, "{line}:{column}: {}", self.text)
    }
}

impl std::error::Error for Problem {}

/// A problem before it is known in which unit it is.
pub type Wrong = (Position, String);

/// Describes a problem at a position.
pub fn wrong<T>(position: Position, text: impl Into<String>) -> Result<T, Wrong> {
    Err((position, text.into()))
}
