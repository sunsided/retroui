//! The contract between programs, the window manager and the desktop.

use eframe::egui::{Ui, Vec2};

use crate::{icons::Icon, wm::WindowId};

/// Something that lives in a window.
///
/// To add a program, implement this trait and list it in
/// [`ACCESSORIES`](crate::programs::ACCESSORIES).
pub trait Program {
    /// Text of the title bar and of the minimized icon.
    fn title(&self) -> String;

    /// Icon shown while minimized.
    fn icon(&self) -> Icon;

    /// Size and border of the window. Read once, when the window opens.
    fn layout(&self) -> Layout;

    /// Draws the client area, which is the maximum rectangle of `ui`, and handles input.
    fn ui(&mut self, ui: &mut Ui, shell: &mut Shell);

    /// Receives the answer of a dialog this program opened with [`Shell::ask`].
    fn on_reply(&mut self, _reply: Reply, _shell: &mut Shell) {}

    /// Decides what happens when the user closes the window.
    fn on_close(&mut self, _shell: &mut Shell) -> Closing {
        Closing::Close
    }
}

/// Answer of a program to a request to close its window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closing {
    /// Remove the window and drop the program.
    Close,
    /// Shrink to an icon instead, like program groups do.
    Minimize,
    /// Leave the window alone, for example because a dialog asks first.
    Keep,
}

/// The border style of a window, which also decides what the user can do with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Border {
    /// Thick frame: can be resized, minimized and maximized.
    Sizable,
    /// Thin line: has a fixed size and can be minimized.
    Fixed,
    /// Thick coloured line: has a fixed size, opens centred and cannot be minimized. At most one
    /// dialog of the same title is open, unless it belongs to another window.
    Dialog,
}

/// Initial geometry of a window.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// Border style.
    pub border: Border,
    /// Initial size of the client area, in pixels.
    pub client: Vec2,
    /// Smallest client area the user can drag a [`Border::Sizable`] window to.
    pub min_client: Vec2,
}

impl Layout {
    /// A window whose client area always has the size `client`.
    pub const fn fixed(border: Border, client: Vec2) -> Self {
        Self {
            border,
            client,
            min_client: client,
        }
    }
}

/// The answer of a dialog to the program that opened it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// Cancelled, or closed after it only showed something.
    Dismissed,
    /// Yes or OK.
    Yes,
    /// No.
    No,
    /// The name of the chosen file.
    File(String),
    /// What the user typed.
    Text {
        /// The text.
        text: String,
        /// The state of the check box, or `false` if there is none.
        checked: bool,
    },
}

/// An open window as listed by the Task List.
#[derive(Clone, Debug)]
pub struct Task {
    /// Its window.
    pub window: WindowId,
    /// Its title.
    pub title: String,
}

/// What a program can ask of the desktop. Carried out after all windows are drawn.
pub enum Command {
    /// Open a window for the program.
    Launch(Box<dyn Program>),
    /// Open a dialog that blocks its owner until it is answered.
    Ask {
        /// The window that is blocked and gets the answer.
        owner: WindowId,
        /// The dialog.
        dialog: Box<dyn Program>,
    },
    /// Close the dialog and hand its answer to its owner.
    Reply(WindowId, Reply),
    /// Give a window with a fixed size another size of the client area.
    Resize(WindowId, Vec2),
    /// Restore the window and bring it to the front.
    SwitchTo(WindowId),
    /// Ask the window to close, see [`Program::on_close`].
    Close(WindowId),
    /// Remove the window without asking, because its program is done.
    Dismiss(WindowId),
    /// Shrink the window to an icon.
    Minimize(WindowId),
    /// Stack all windows diagonally.
    Cascade,
    /// Lay all windows out side by side.
    Tile,
    /// Open the Task List.
    ShowTaskList,
    /// End the Windows session.
    Exit,
}

/// The view a program has of the desktop while it is drawn.
pub struct Shell<'a> {
    /// The top-level window that is being drawn.
    pub window: WindowId,
    /// Whether that window is the active one and may read the keyboard.
    pub active: bool,
    /// All open top-level windows but dialogs with an owner, in the order they were opened.
    pub tasks: &'a [Task],
    /// Requests to the desktop, in order.
    pub commands: Vec<Command>,
}

impl Shell<'_> {
    /// Asks the desktop to carry out `command` after this frame.
    pub fn send(&mut self, command: Command) {
        self.commands.push(command);
    }

    /// Opens a dialog that blocks this window. [`Program::on_reply`] gets its answer.
    pub fn ask(&mut self, dialog: impl Program + 'static) {
        self.send(Command::Ask {
            owner: self.window,
            dialog: Box::new(dialog),
        });
    }

    /// Closes this dialog and answers the window that opened it.
    pub fn reply(&mut self, reply: Reply) {
        self.send(Command::Reply(self.window, reply));
    }
}
