//! Breakpoints and single steps.

use std::collections::BTreeSet;

/// A line of the source text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// Index of the unit.
    pub unit: u32,
    /// Number of the line, starting with 1.
    pub line: u32,
}

/// How far a program runs before it pauses again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// To the next statement.
    Into,
    /// The same, but not into procedures that the current statement calls.
    Over,
    /// To the next statement of the caller.
    Out,
}

/// What the debugger wants.
#[derive(Default)]
pub struct Trace {
    /// Where to pause.
    breakpoints: BTreeSet<Place>,
    /// Pause at the next statement with at most this many running procedures.
    depth: Option<usize>,
}

impl Trace {
    /// Sets the places where to pause.
    pub fn set_breakpoints(&mut self, places: BTreeSet<Place>) {
        self.breakpoints = places;
    }

    /// Wants a pause after a part of the program. `depth` is the number of running procedures.
    pub const fn pause_after(&mut self, step: Step, depth: usize) {
        self.depth = Some(match step {
            Step::Into => usize::MAX,
            Step::Over => depth,
            Step::Out => depth.saturating_sub(1),
        });
    }

    /// Whether there can be a pause at all.
    pub fn is_active(&self) -> bool {
        self.depth.is_some() || !self.breakpoints.is_empty()
    }

    /// Whether to pause in front of a statement. That ends a single step.
    pub fn stops_at(&mut self, place: Place, depth: usize) -> bool {
        let is_reached = self.depth.is_some_and(|limit| depth <= limit);
        let stops = is_reached || self.breakpoints.contains(&place);
        if stops {
            self.depth = None;
        }

        stops
    }
}
