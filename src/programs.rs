//! The programs that come with the system.

use std::borrow::Cow;

use retroui_app::Image;

use crate::{
    loader::{Loaded, Origin},
    program::Program as _,
    storage,
};

/// How to start a program.
#[derive(Clone)]
pub enum Start {
    /// It is in this file, which comes with retroui.
    Bundled(&'static str),
    /// It is in this file in the folder of applications.
    Module(String),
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
/// `programs/$program` is a part of retroui, so that the module is not needed until it starts. It is in
/// the file `$icon` if there are several programs in that folder.
macro_rules! bundled {
    ($name:literal, $program:literal, $file:literal) => {
        bundled!($name, $program, $file, "icon")
    };
    ($name:literal, $program:literal, $file:literal, $icon:literal) => {
        Entry {
            name: Cow::Borrowed($name),
            icon: Image::new(include_str!(concat!(
                "../programs/",
                $program,
                "/assets/",
                $icon,
                ".txt"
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
    bundled!("Basic Workshop", "basic", "winbas"),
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
    bundled!("FreeCell", "freecell", "winfree"),
    bundled!("Snake", "snake", "winsnake"),
    bundled!("Snail", "snake", "winsnail", "snail-icon"),
    bundled!("Pipes", "pipes", "winpipe"),
    bundled!("Mahjong", "mahjong", "winmahj"),
    bundled!("Pinball", "pinball", "winball"),
    bundled!("uiiai", "uiiai", "winuiiai"),
    bundled!("Grouse", "grouse", "wingrous"),
    bundled!("Marble", "marble", "winmarb"),
];

/// The modules that nobody can start from a group.
const UNLISTED: [&str; 3] = [RUNTIME, "progman.wasm", "taskman.wasm"];
/// The part that all programs have in common that were made with [`MAKE`].
///
/// [`MAKE`]: retroui_app::shell::MAKE
pub const RUNTIME: &str = "basrun.wasm";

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

/// Whether a module with this file name comes with retroui. Such names are not free, as a module
/// with the same one could use the files of the program.
pub fn is_bundled(file: &str) -> bool {
    let mut programs = GAMES.iter().chain(ACCESSORIES);
    let is_listed = programs.any(
        |program| matches!(program.start, Start::Bundled(name) if name.eq_ignore_ascii_case(file)),
    );

    is_listed || UNLISTED.iter().any(|name| name.eq_ignore_ascii_case(file))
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
