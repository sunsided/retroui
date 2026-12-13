//! What the desktop itself can do for programs.
//!
//! These are methods of [`Peer::DESKTOP`], to be called with [`System::call`]:
//!
//! ```
//! use retroui_app::{Peer, System, shell};
//!
//! /// Asks for the first programs. The answer arrives at `on_response`.
//! fn ask(system: &mut System) {
//!     let _ = system.call(&Peer::DESKTOP, shell::PROGRAMS, &0);
//! }
//! ```
//!
//! Everything else that a program can ask of the desktop is a method of [`System`] with an
//! immediate answer. The difference is whom it concerns: calls are for what involves other windows,
//! other programs or the user.
//!
//! Before the desktop runs something for a program that was loaded from a file, it asks the user.
//! Once the user refuses, it does not ask again for that program. The methods about windows and
//! about the session are only for programs that are a part of the desktop. Others are refused.
//!
//! [`System`]: crate::System
//! [`System::call`]: crate::System::call

use serde::{Deserialize, Serialize};

use crate::{Image, Method, Peer};

/// Lists programs, beginning with the one that has this number. Returns at most [`PAGE`] of them, and
/// none if there are no more.
pub const PROGRAMS: Method<u32, Vec<Program>> = Method::new("retroui:desktop/shell#programs");

/// Starts the program with this number. Returns its window as soon as that is open, or is refused
/// if the user does not want that or the program cannot run.
pub const RUN: Method<u32, Peer> = Method::new("retroui:desktop/shell#run");

/// Lists the windows and workers of all programs, but not the window that asks. Takes the list that
/// the caller knows, or an empty one, and only answers once there is another one. So a program that
/// asks again after each answer is always up to date.
pub const WINDOWS: Method<Vec<Task>, Vec<Task>> = Method::new("retroui:desktop/shell#windows");

/// Restores a window and brings it to the front.
pub const SWITCH_TO: Method<Peer, ()> = Method::new("retroui:desktop/shell#switch-to");

/// Asks a window to close. The second time in a row, one of a loaded program cannot refuse any more.
/// Workers end at once.
pub const END: Method<Peer, ()> = Method::new("retroui:desktop/shell#end");

/// Stacks all windows diagonally.
pub const CASCADE: Method<(), ()> = Method::new("retroui:desktop/shell#cascade");

/// Lays all windows out side by side.
pub const TILE: Method<(), ()> = Method::new("retroui:desktop/shell#tile");

/// Ends the session, unless a program with unsaved changes prevents it.
pub const EXIT: Method<(), ()> = Method::new("retroui:desktop/shell#exit");

/// Makes a program file out of the module `basrun.wasm` and starts it. It is kept in the folder of
/// applications, or downloaded if there is none. Returns the window of the new program. Is refused
/// for the name of a program that comes with the desktop, and if there is a file that was not made
/// like this.
pub const MAKE: Method<NewProgram, Peer> = Method::new("retroui:desktop/shell#make");

/// How many programs there are in an answer to [`PROGRAMS`]. They always fit into a message.
pub const PAGE: usize = 32;

/// A program that can be started.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Program {
    /// Its number, for [`RUN`]. They are ascending without gaps.
    pub id: u32,
    /// Name of its group.
    pub group: String,
    /// Its name.
    pub name: String,
    /// Its icon.
    pub icon: Image,
}

/// A program to be made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewProgram {
    /// Its name, which becomes that of the file.
    pub name: String,
    /// What the new module finds with [`System::resource`](crate::System::resource).
    pub resource: Vec<u8>,
}

/// An open window or a worker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    /// The window or the worker.
    pub peer: Peer,
    /// The title of the window, or a description of the worker.
    pub title: String,
    /// The window that has made the worker, if it is one.
    pub owner: Option<Peer>,
}
