//! The programs that come with the system.

mod calculator;
mod clock;
mod notepad;
mod paintbrush;
mod program_manager;
mod solitaire;
mod task_list;

use std::borrow::Cow;

use minesweeper::{Minesweeper, field::Level};
use retroui_app::{Image, abi};

use crate::{
    hosted::Hosted,
    icons,
    loader::{self, Loaded},
    program::{Command, Program as _},
    storage,
};

pub use calculator::Calculator;
pub use clock::Clock;
pub use notepad::Notepad;
pub use paintbrush::Paintbrush;
pub use program_manager::ProgramManager;
pub use solitaire::Solitaire;
pub use task_list::TaskList;

/// How to start a program.
#[derive(Clone)]
pub enum Start {
    /// It is part of retroui.
    BuiltIn(abi::Start),
    /// It is in this file in the folder of applications.
    Module(String),
}

impl Start {
    /// The command that starts a new instance.
    pub fn command(&self) -> Command {
        match self {
            Self::BuiltIn(start) => Command::Launch(Box::new(Hosted::start(*start))),
            Self::Module(file) => loader::launch(file, storage::read_application(file)),
        }
    }
}

/// A program as it appears in a program group.
#[derive(Clone)]
pub struct Entry {
    /// Label below the icon.
    pub name: Cow<'static, str>,
    /// The icon.
    pub icon: Image,
    /// Starts it.
    pub start: Start,
}

/// The contents of the group "Accessories".
pub const ACCESSORIES: &[Entry] = &[
    Entry {
        name: Cow::Borrowed("Notepad"),
        icon: icons::NOTEPAD,
        start: Start::BuiltIn(|_| Box::new(Notepad::default())),
    },
    Entry {
        name: Cow::Borrowed("Paintbrush"),
        icon: icons::PAINTBRUSH,
        start: Start::BuiltIn(|system| Box::new(Paintbrush::new(system.seed()))),
    },
    Entry {
        name: Cow::Borrowed("Calculator"),
        icon: icons::CALCULATOR,
        start: Start::BuiltIn(|_| Box::new(Calculator::default())),
    },
    Entry {
        name: Cow::Borrowed("Clock"),
        icon: icons::CLOCK,
        start: Start::BuiltIn(|system| Box::new(Clock::new(system))),
    },
];

/// The contents of the group "Games".
pub const GAMES: &[Entry] = &[
    Entry {
        name: Cow::Borrowed("Minesweeper"),
        icon: minesweeper::ICON,
        start: Start::BuiltIn(|system| Box::new(Minesweeper::new(system.seed(), Level::Beginner))),
    },
    Entry {
        name: Cow::Borrowed("Solitaire"),
        icon: icons::SOLITAIRE,
        start: Start::BuiltIn(|system| Box::new(Solitaire::new(system.seed()))),
    },
];

/// The contents of the group "Applications": all modules in the folder of applications.
pub fn applications() -> Vec<Entry> {
    storage::applications()
        .into_iter()
        .map(|file| {
            // Only a running program knows its name and icon.
            let program = storage::read_application(&file)
                .and_then(|bytes| Loaded::start(&file, &bytes))
                .ok();
            let (name, icon) = match program {
                Some(program) => (program.title(), program.icon()),
                None => (file.clone(), icons::GROUP),
            };

            Entry {
                name: name.into(),
                icon,
                start: Start::Module(file),
            }
        })
        .collect()
}
