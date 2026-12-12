//! The programs that come with the system.

mod calculator;
mod clock;
mod message_box;
mod program_manager;
mod task_list;

use crate::{icons::Icon, program::Program};

pub use calculator::Calculator;
pub use clock::Clock;
pub use message_box::MessageBox;
pub use program_manager::ProgramManager;
pub use task_list::TaskList;

/// A program as it appears in a program group.
pub struct Entry {
    /// Label below the icon.
    pub name: &'static str,
    /// The icon.
    pub icon: Icon,
    /// Starts a new instance.
    pub start: fn() -> Box<dyn Program>,
}

/// The contents of the group "Accessories".
pub const ACCESSORIES: &[Entry] = &[
    Entry {
        name: "Calculator",
        icon: Icon::Calculator,
        start: || Box::new(Calculator::default()),
    },
    Entry {
        name: "Clock",
        icon: Icon::Clock,
        start: || Box::new(Clock::default()),
    },
];
