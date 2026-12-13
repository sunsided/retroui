//! The programs that come with the system.

mod calculator;
mod clock;
mod notepad;
mod paintbrush;
mod task_list;

use std::borrow::Cow;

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
pub use task_list::TaskList;

/// How to start a program.
#[derive(Clone)]
pub enum Start {
    /// It is part of retroui.
    BuiltIn(abi::Start),
    /// It is a module inside of retroui, with the name that its file would have.
    Embedded(&'static str, &'static [u8]),
    /// It is in this file in the folder of applications.
    Module(String),
}

impl Start {
    /// The command that starts a new instance.
    pub fn command(&self) -> Command {
        match self {
            Self::BuiltIn(start) => Command::Launch(Box::new(Hosted::start(*start))),
            Self::Embedded(file, bytes) => loader::launch(file, Ok(bytes)),
            Self::Module(file) => {
                let bytes = storage::read_application(file);
                loader::launch(file, bytes.as_deref().map_err(Clone::clone))
            }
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
const ACCESSORIES: &[Entry] = &[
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

/// An entry for a module that `build.rs` puts into retroui. Its icon is the one of the program in
/// `programs/$program`, as only running modules know theirs.
macro_rules! embedded {
    ($name:literal, $program:literal, $file:literal) => {
        Entry {
            name: Cow::Borrowed($name),
            icon: Image::new(include_str!(concat!(
                "../programs/",
                $program,
                "/assets/icon.txt"
            ))),
            start: Start::Embedded(concat!($file, ".wasm"), include_bytes!(env!($file))),
        }
    };
}

/// The contents of the group "Games". All of them are modules.
const GAMES: &[Entry] = &[
    embedded!("Minesweeper", "minesweeper", "winmine"),
    embedded!("Solitaire", "solitaire", "sol"),
    embedded!("Reversi", "reversi", "winrev"),
    embedded!("Mastermind", "mastermind", "winmind"),
];

/// All programs, each with the name of its group.
pub fn all() -> Vec<(&'static str, Entry)> {
    let groups = [
        ("Applications", applications()),
        ("Games", GAMES.into()),
        ("Accessories", ACCESSORIES.into()),
    ];
    let with_name = |(name, entries): (_, Vec<Entry>)| entries.into_iter().map(move |e| (name, e));

    groups.into_iter().flat_map(with_name).collect()
}

/// The contents of the group "Applications": all modules in the folder of applications.
fn applications() -> Vec<Entry> {
    storage::applications()
        .into_iter()
        .map(|file| {
            // Only a running program knows its name and icon.
            let program = storage::read_application(&file)
                .and_then(|bytes| Loaded::start(&file, &bytes))
                .ok();
            let (name, icon) = match program {
                Some(program) => (program.title(), program.icon()),
                None => (file.clone(), program_manager::GROUP),
            };

            Entry {
                name: name.into(),
                icon,
                start: Start::Module(file),
            }
        })
        .collect()
}
