//! What the desktop offers to programs through messages, see [`SHELL`].

use eframe::egui::Ui;
use retroui_app::{Message, Peer, SHELL, dialogs::MessageBox};

use crate::{
    hosted::Hosted,
    program::{Closing, Command, Image, Layout, Program, Reply, Service, Shell},
    programs::Entry,
};

/// The number of the desktop as a receiver. No window ever gets it.
pub const DESKTOP: u64 = u64::MAX;
/// Title of the question, of which there is only one at a time.
pub const TITLE: &str = "Run Program";

/// The desktop as seen by programs.
pub const fn peer() -> Peer {
    Peer {
        window: DESKTOP,
        module: None,
    }
}

/// The service for the list of all.
pub fn service() -> Service {
    Service {
        name: SHELL.into(),
        peer: peer(),
    }
}

/// An answer of the desktop to a program.
pub fn answer(to: &Peer, topic: &str, text: &str) -> Command {
    Command::Post(to.window, message(topic, text))
}

/// A message from the desktop.
pub fn message(topic: &str, text: &str) -> Message {
    Message {
        from: peer(),
        topic: topic.into(),
        data: text.into(),
    }
}

/// The wish of a program to run another one.
#[derive(Clone)]
pub struct Run {
    /// Who wants it.
    pub from: Peer,
    /// What to run.
    pub entry: Entry,
}

/// Asks the user whether a module may run a program.
pub struct Question {
    /// What it is about.
    run: Run,
    /// The window.
    dialog: Hosted<MessageBox>,
}

impl Question {
    /// Asks about `run`.
    pub fn new(run: Run) -> Self {
        let module = run.from.module.as_deref().unwrap_or_default();
        let lines = [
            format!("{} wants to run", module.to_uppercase()),
            format!("{}. Allow it?", run.entry.name),
        ];
        let dialog = Hosted::new(Box::new(MessageBox::confirm(TITLE, &lines)));

        Self { run, dialog }
    }

    /// Takes the answer of the dialog, which would go to its owner otherwise.
    fn take_reply(&self, shell: &mut Shell) {
        for command in &mut shell.commands {
            if let Command::Reply(window, reply) = command
                && *window == shell.window
            {
                *command = Command::Decide(self.run.clone(), *reply == Reply::Yes);
                shell.commands.push(Command::Dismiss(shell.window));
                return;
            }
        }
    }
}

impl Program for Question {
    fn title(&self) -> String {
        self.dialog.title()
    }

    fn icon(&self) -> Image {
        self.dialog.icon()
    }

    fn layout(&self) -> Layout {
        self.dialog.layout()
    }

    fn ui(&mut self, ui: &mut Ui, shell: &mut Shell) {
        self.dialog.ui(ui, shell);
        self.take_reply(shell);
    }

    fn on_close(&mut self, shell: &mut Shell) -> Closing {
        let closing = self.dialog.on_close(shell);
        self.take_reply(shell);

        closing
    }
}
