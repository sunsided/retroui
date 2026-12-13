//! The contract between programs, the window manager and the desktop.

use std::rc::Rc;

use eframe::egui::{Ui, Vec2};
use retroui_app::{CallError, CallId, Invocation, Message, Peer, Response, Topic};

use retroui_wm::WindowId;

use crate::{loader::worker::Fork, service::Run};

pub use retroui_app::{Border, Closing, Image, Layout, Reply};

/// Something that lives in a window.
///
/// This is for parts of the desktop, which need egui or know of other windows. Programs are an
/// [`Application`](retroui_app::Application) and run as [`Hosted`](crate::hosted::Hosted).
pub trait Program {
    /// Text of the title bar and of the minimized icon.
    fn title(&self) -> String;

    /// Icon shown while minimized.
    fn icon(&self) -> Image;

    /// Size and border of the window. Read once, when the window opens.
    fn layout(&self) -> Layout;

    /// Runs once, before anything else happens to the open window.
    fn on_start(&mut self, _shell: &mut Shell) {}

    /// Draws the client area, which is the maximum rectangle of `ui`, and handles input.
    fn ui(&mut self, ui: &mut Ui, shell: &mut Shell);

    /// Receives the answer of a dialog this program opened with [`Shell::ask`].
    fn on_reply(&mut self, _reply: Reply, _shell: &mut Shell) {}

    /// Name of the file without extension, if the program was loaded from one of the user. Nobody
    /// knows what it does then, so it is not trusted.
    fn module(&self) -> Option<String> {
        None
    }

    /// Name under which other programs find this one.
    fn service(&self) -> Option<String> {
        None
    }

    /// Receives a message of another window.
    fn on_message(&mut self, _message: Message, _shell: &mut Shell) {}

    /// Answers a call of another window with [`Shell::respond`], now or later.
    fn on_call(&mut self, call: Invocation, shell: &mut Shell) {
        shell.respond(call.id, Err(CallError::Unknown));
    }

    /// Receives the answer to a call.
    fn on_response(&mut self, _response: Response, _shell: &mut Shell) {}

    /// Learns that a window is gone with which this one has exchanged messages.
    fn on_disconnect(&mut self, _peer: Peer, _shell: &mut Shell) {}

    /// Decides what happens when the user closes the window.
    fn on_close(&mut self, _shell: &mut Shell) -> Closing {
        Closing::Close
    }
}

/// An open window or a worker, as listed by the Task List.
#[derive(Clone, Debug)]
pub struct Task {
    /// Its window. Workers have the one that has made them.
    pub window: WindowId,
    /// The title of the window, or the name of the worker.
    pub title: String,
    /// The worker, if this is one.
    pub worker: Option<Peer>,
}

/// A service that a window offers to others.
#[derive(Clone, Debug)]
pub struct Service {
    /// Its name.
    pub name: String,
    /// The window.
    pub peer: Peer,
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
    /// Load this module, which comes with retroui, and start it.
    Load(&'static str),
    /// Hand a message to the window with this number, in the next frame.
    Post(u64, Message),
    /// Call a method of the window with this number, in the next frame.
    Call(u64, Invocation),
    /// Hand the answer of this window to the one that has called it.
    Respond(WindowId, Response),
    /// Run a program for another one, or not, after the user was asked.
    Decide(Run, bool),
    /// Close the dialog and hand its answer to its owner.
    Reply(WindowId, Reply),
    /// Give a window with a fixed size another size of the client area.
    Resize(WindowId, Vec2),
    /// Restore the window and bring it to the front.
    SwitchTo(WindowId),
    /// Ask the window to close, see [`Program::on_close`].
    Close(WindowId),
    /// The same, but the second time in a row a loaded program cannot refuse any more.
    End(WindowId),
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
    /// Start a worker for a window.
    Fork(Fork),
    /// End a worker of this window.
    Kill(WindowId, Peer),
    /// End the Windows session.
    Exit,
}

/// The view a program has of the desktop while it is drawn.
pub struct Shell<'a> {
    /// The top-level window that is being drawn.
    pub window: WindowId,
    /// Whether that window is the active one and may read the keyboard.
    pub active: bool,
    /// All open top-level windows but dialogs with an owner, in the order they were opened. Each is
    /// followed by its workers.
    pub tasks: &'a [Task],
    /// The services of all windows at the beginning of the frame.
    pub services: Rc<[Service]>,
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

    /// Sends a message from this window to another one. `module` is the name of the module if this
    /// is one.
    pub fn post(&mut self, module: Option<String>, to: &Peer, topic: Topic, data: Vec<u8>) {
        let window = self.window.number();
        let from = Peer { window, module };

        self.send(Command::Post(to.window, Message { from, topic, data }));
    }

    /// Calls a method of another window, which answers at [`Program::on_response`]. `module` is the
    /// name of the module if this is one.
    pub fn call(
        &mut self,
        module: Option<String>,
        to: &Peer,
        id: CallId,
        method: String,
        data: Vec<u8>,
    ) {
        let from = Peer {
            window: self.window.number(),
            module,
        };
        let call = Invocation {
            from,
            id,
            method,
            data,
        };

        self.send(Command::Call(to.window, call));
    }

    /// Answers a call to this window.
    pub fn respond(&mut self, id: CallId, data: Result<Vec<u8>, CallError>) {
        self.send(Command::Respond(self.window, Response { id, data }));
    }

    /// Closes this dialog and answers the window that opened it.
    pub fn reply(&mut self, reply: Reply) {
        self.send(Command::Reply(self.window, reply));
    }
}
