//! What the desktop does for programs, see [`shell`].

use eframe::egui::Ui;
use retroui_app::{
    CallId, Invocation, Peer,
    dialogs::MessageBox,
    shell::{self, NewProgram, Task},
};

use crate::{
    hosted::Hosted,
    program::{Closing, Command, Image, Layout, Program, Reply, Shell},
    programs::Entry,
};

/// The number of the desktop as a receiver. No window ever gets it.
pub const DESKTOP: u64 = Peer::DESKTOP.window;
/// Title of the question, of which there is only one at a time.
pub const TITLE: &str = "Run Program";

/// A call to the desktop.
pub enum Wish {
    /// See [`shell::PROGRAMS`].
    Programs(u32),
    /// See [`shell::RUN`].
    Run(u32),
    /// Something that only trusted programs may do.
    Manage(Manage),
}

/// What concerns the windows of other programs, or the session.
pub enum Manage {
    /// See [`shell::WINDOWS`].
    Windows(Vec<Task>),
    /// See [`shell::SWITCH_TO`].
    SwitchTo(Peer),
    /// See [`shell::END`].
    End(Peer),
    /// See [`shell::CASCADE`].
    Cascade,
    /// See [`shell::TILE`].
    Tile,
    /// See [`shell::EXIT`].
    Exit,
    /// See [`shell::MAKE`].
    Make(NewProgram),
}

impl Wish {
    /// What a call is about, if the desktop knows the method.
    pub fn new(call: &Invocation) -> Option<Self> {
        let programs = call.arguments(shell::PROGRAMS).map(Self::Programs);

        programs
            .or_else(|| call.arguments(shell::RUN).map(Self::Run))
            .or_else(|| Manage::new(call).map(Self::Manage))
    }
}

impl Manage {
    /// What a call is about, if it is one of these.
    fn new(call: &Invocation) -> Option<Self> {
        let windows = call.arguments(shell::WINDOWS).map(Self::Windows);

        windows
            .or_else(|| call.arguments(shell::SWITCH_TO).map(Self::SwitchTo))
            .or_else(|| call.arguments(shell::END).map(Self::End))
            .or_else(|| call.arguments(shell::CASCADE).map(|()| Self::Cascade))
            .or_else(|| call.arguments(shell::TILE).map(|()| Self::Tile))
            .or_else(|| call.arguments(shell::EXIT).map(|()| Self::Exit))
            .or_else(|| call.arguments(shell::MAKE).map(Self::Make))
    }
}

/// A window that wants to know when the list of windows changes.
pub struct Watcher {
    /// The window.
    pub window: u64,
    /// Its call of [`shell::WINDOWS`].
    pub id: CallId,
    /// The list it knows.
    pub known: Vec<Task>,
}

/// The wish of a program to run another one.
#[derive(Clone)]
pub struct Run {
    /// Who wants it.
    pub from: Peer,
    /// Its call of [`shell::RUN`].
    pub id: CallId,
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
