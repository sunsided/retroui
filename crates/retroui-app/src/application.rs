//! The contract between a program and the desktop.

use serde::{Deserialize, Serialize};

use crate::{Handled, Image, Invocation, Layout, Message, Peer, Response, System, Ui};

/// A program in a window, or a dialog.
pub trait Application {
    /// Text of the title bar and of the minimized icon.
    fn title(&self) -> String;

    /// Icon shown while minimized, 32×32 pixels large.
    fn icon(&self) -> Image;

    /// Size and border of the window. Read once, when the window opens.
    fn layout(&self) -> Layout;

    /// Name under which other programs find this one, see [`System::find`]. Read once, when the
    /// window opens.
    fn service(&self) -> Option<String> {
        None
    }

    /// Runs once, as soon as the window is open and before anything else happens to it. From here on
    /// everything in [`System`] works, unlike in the function that creates the program. Workers do
    /// not get this.
    fn on_start(&mut self, _system: &mut System) {}

    /// Draws the window and handles input.
    ///
    /// Called for every frame while the window is visible. Without input there are no frames, so
    /// a program that changes by itself calls [`System::repaint_after`].
    fn ui(&mut self, ui: &mut Ui);

    /// Receives the answer of a dialog that was opened with [`System::open`].
    fn on_reply(&mut self, _reply: Reply, _system: &mut System) {}

    /// Receives a message of another window, also while this one is minimized.
    fn on_message(&mut self, _message: Message, _system: &mut System) {}

    /// Answers a call of another window, see [`System::call`]. This also happens while the window is
    /// minimized.
    ///
    /// Anyone can call, so look at [`Invocation::from`] before doing something that not everyone
    /// may do.
    fn on_call(&mut self, _call: Invocation, _system: &mut System) -> Handled {
        Handled::Unknown
    }

    /// Receives the answer to a call that was made with [`System::call`].
    fn on_response(&mut self, _response: Response, _system: &mut System) {}

    /// Does work in the background, in a copy of this program that was made by [`System::fork`].
    /// The message comes from the window that made it, and answers go there.
    ///
    /// Nobody waits for this method, so it may take as long as it needs. All other methods belong
    /// to the window and have to be quick.
    fn on_work(&mut self, _message: Message, _system: &mut System) {}

    /// Learns that a window is gone to which this one has sent messages, or from which it got
    /// some. There is no notice if it was gone before the first message.
    /// The same goes for a worker, see [`System::fork`], whether it has got a message or not.
    fn on_disconnect(&mut self, _peer: Peer, _system: &mut System) {}

    /// Decides what happens when the user closes the window.
    fn on_close(&mut self, _system: &mut System) -> Closing {
        Closing::Close
    }
}

/// Answer of a program to a request to close its window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Closing {
    /// Remove the window and drop the program.
    Close,
    /// Shrink to an icon instead, like program groups do.
    Minimize,
    /// Leave the window alone, for example because a dialog asks first.
    Keep,
}

/// The answer of a dialog to the program that opened it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
