//! Runs an [`Application`] that is part of retroui as a [`Program`].

use eframe::egui;
use retroui_app::{
    Application, Closing, Effect, Image, Layout, Message, Peer, Reply, System, Ui, abi::Start,
    dialogs::FileDialog,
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

impl<A: Application + ?Sized> Hosted<A> {
    /// Lets the application do something without drawing, and passes on what it wants.
    fn run<R>(&mut self, shell: &mut Shell, call: impl FnOnce(&mut A, &mut System) -> R) -> R {
        self.host.services = shell.services.clone();
        let mut system = System::new(&mut self.host);
        let result = call(&mut self.application, &mut system);
        deliver(system.finish(), shell);

        result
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
            Effect::Post { to, topic, data } => shell.post(None, &to, topic, data),
            Effect::Reply(reply) => shell.reply(reply),
            Effect::Resize(client) => shell.send(Command::Resize(shell.window, client)),
            Effect::Minimize => shell.send(Command::Minimize(shell.window)),
            Effect::Close => shell.send(Command::Dismiss(shell.window)),
            // Only modules have workers.
            Effect::Kill(_) => {}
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

    fn service(&self) -> Option<String> {
        self.application.service()
    }

    fn ui(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        self.host.services = shell.services.clone();
        let frame = self.host.begin(ui, shell.active, self.layout().border);
        let mut ui = Ui::new(&mut self.host, frame);
        self.application.ui(&mut ui);
        let effects = ui.into_system().finish();

        self.host.end();
        deliver(effects, shell);
    }

    fn on_message(&mut self, message: Message, shell: &mut Shell) {
        self.run(shell, |application, system| {
            application.on_message(message, system);
        });
    }

    fn on_disconnect(&mut self, peer: Peer, shell: &mut Shell) {
        self.run(shell, |application, system| {
            application.on_disconnect(peer, system);
        });
    }

    fn on_reply(&mut self, reply: Reply, shell: &mut Shell) {
        self.run(shell, |application, system| {
            application.on_reply(reply, system);
        });
    }

    fn on_close(&mut self, shell: &mut Shell) -> Closing {
        self.run(shell, A::on_close)
    }
}
