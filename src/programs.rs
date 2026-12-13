//! The programs that come with the system.

mod task_list;

use std::borrow::Cow;

use retroui_app::Image;

use crate::{
    loader::{self, Loaded, Origin},
    program::{Command, Program as _},
    storage,
};

pub use task_list::TaskList;

/// How to start a program.
#[derive(Clone)]
pub enum Start {
    /// It is in this file, which comes with retroui.
    Bundled(&'static str),
    /// It is in this file in the folder of applications.
    Module(String),
}

impl Start {
    /// The command that starts a new instance.
    pub fn command(&self) -> Command {
        match self {
            Self::Bundled(file) => Command::Load(file),
            Self::Module(file) => {
                let bytes = storage::read_application(file);
                loader::launch(file, Origin::User, bytes.as_deref().map_err(Clone::clone))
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

/// An entry for the module `$file`, which `build.rs` makes. The icon of the program in
/// `programs/$program` is a part of retroui, so that the module is not needed until it starts.
macro_rules! bundled {
    ($name:literal, $program:literal, $file:literal) => {
        Entry {
            name: Cow::Borrowed($name),
            icon: Image::new(include_str!(concat!(
                "../programs/",
                $program,
                "/assets/icon.txt"
            ))),
            start: Start::Bundled(concat!($file, ".wasm")),
        }
    };
}

/// The contents of the group "Accessories".
const ACCESSORIES: &[Entry] = &[
    bundled!("Notepad", "notepad", "winpad"),
    bundled!("Paintbrush", "paintbrush", "pbrush"),
    bundled!("Calculator", "calculator", "calc"),
    bundled!("Clock", "clock", "winclock"),
];

/// The contents of the group "Games".
const GAMES: &[Entry] = &[
    bundled!("Minesweeper", "minesweeper", "winmine"),
    bundled!("Solitaire", "solitaire", "sol"),
    bundled!("Reversi", "reversi", "winrev"),
    bundled!("Mastermind", "mastermind", "winmind"),
    bundled!("Dungeon", "dungeon", "windung"),
    bundled!("Tiles", "tiles", "wintile"),
    bundled!("Mouse", "mouse", "winmouse"),
    bundled!("Walls", "walls", "winwall"),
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
                .and_then(|bytes| Loaded::start(&file, Origin::User, &bytes))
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
