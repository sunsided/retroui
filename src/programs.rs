//! The programs that come with the system.

mod calculator;
mod clock;
mod document;
mod file_dialog;
mod message_box;
mod minesweeper;
mod notepad;
mod paintbrush;
mod program_manager;
mod prompt;
mod solitaire;
mod task_list;

use crate::{icons::Icon, program::Program};

pub use calculator::Calculator;
pub use clock::Clock;
pub use file_dialog::FileDialog;
pub use message_box::MessageBox;
pub use minesweeper::Minesweeper;
pub use notepad::Notepad;
pub use paintbrush::Paintbrush;
pub use program_manager::ProgramManager;
pub use prompt::Prompt;
pub use solitaire::Solitaire;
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
        name: "Notepad",
        icon: Icon::Notepad,
        start: || Box::new(Notepad::default()),
    },
    Entry {
        name: "Paintbrush",
        icon: Icon::Paintbrush,
        start: || Box::new(Paintbrush::default()),
    },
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

/// The contents of the group "Games".
pub const GAMES: &[Entry] = &[
    Entry {
        name: "Minesweeper",
        icon: Icon::Minesweeper,
        start: || Box::new(Minesweeper::default()),
    },
    Entry {
        name: "Solitaire",
        icon: Icon::Solitaire,
        start: || Box::new(Solitaire::default()),
    },
];
