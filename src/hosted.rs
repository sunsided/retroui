//! Runs an [`Application`] that is part of retroui as a [`Program`].

use eframe::egui;
use retroui_app::{
    Application, Closing, Effect, Image, Layout, Reply, System, Ui, abi::Start, dialogs::FileDialog,
};

use crate::{
    host::EguiHost,
    program::{Command, Program, Shell},
};

/// An application with its connection to the desktop.
pub struct Hosted<A: ?Sized> {
    /// The application.
    pub application: Box<A>,
    /// Carries out its requests.
    host: EguiHost,
}

impl<A: Application + ?Sized> Hosted<A> {
    /// Connects an application to the desktop.
    pub fn new(application: Box<A>) -> Self {
        Self {
            application,
            host: EguiHost::default(),
        }
    }
}

impl<A: Application> Hosted<A> {
    /// Starts an application that asks the desktop for something right away.
    pub fn with(start: impl FnOnce(&mut System) -> A) -> Self {
        let mut host = EguiHost::default();
        let application = Box::new(start(&mut System::new(&mut host)));

        Self { application, host }
    }
}

impl Hosted<dyn Application> {
    /// Starts an application, which may ask the desktop for something right away.
    pub fn start(start: Start) -> Self {
        let mut host = EguiHost::default();
        let application = start(&mut System::new(&mut host));

        Self { application, host }
    }
}

/// Passes on what an application wants to happen to its window.
fn deliver(effects: Vec<Effect>, shell: &mut Shell) {
    for effect in effects {
        match effect {
            Effect::Open(dialog) => shell.ask(Hosted::new(dialog)),
            Effect::AskFile(query) => {
                shell.ask(Hosted::with(|system| FileDialog::new(query, system)));
            }
            Effect::Reply(reply) => shell.reply(reply),
            Effect::Resize(client) => shell.send(Command::Resize(shell.window, client)),
            Effect::Close => shell.send(Command::Dismiss(shell.window)),
        }
    }
}

impl<A: Application + ?Sized> Program for Hosted<A> {
    fn title(&self) -> String {
        self.application.title()
    }

    fn icon(&self) -> Image {
        self.application.icon()
    }

    fn layout(&self) -> Layout {
        self.application.layout()
    }

    fn ui(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let frame = self.host.begin(ui, shell.active);
        let mut ui = Ui::new(&mut self.host, frame);
        self.application.ui(&mut ui);
        let effects = ui.into_system().finish();

        self.host.end();
        deliver(effects, shell);
    }

    fn on_reply(&mut self, reply: Reply, shell: &mut Shell) {
        let mut system = System::new(&mut self.host);
        self.application.on_reply(reply, &mut system);

        deliver(system.finish(), shell);
    }

    fn on_close(&mut self, shell: &mut Shell) -> Closing {
        let mut system = System::new(&mut self.host);
        let closing = self.application.on_close(&mut system);
        deliver(system.finish(), shell);

        closing
    }
}
