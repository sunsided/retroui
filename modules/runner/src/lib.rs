//! Runner: starts other programs by sending messages to the desktop.
//!
//! An example for [`System::find`], [`System::post`] and [`Application::on_message`]. Build it
//! with `task module:build` and drop `runner.wasm` on the desktop.

use retroui_app::{
    Application, Border, Image, Key, Layout, Message, Modifiers, Peer, Picked, SHELL, System,
    Topic, Ui,
    elements::{button, column, label, list_box, row, space},
    vec2,
};

/// What the user does.
#[derive(Clone)]
enum Action {
    /// Click a program.
    Pick(Picked),
    /// Start the highlighted program.
    Run,
    /// Close the window.
    Close,
}

/// The program.
#[derive(Default)]
pub struct Runner {
    /// The desktop, once it was found.
    shell: Option<Peer>,
    /// Names of all programs, as the desktop tells them.
    programs: Vec<String>,
    /// Index of the highlighted program.
    selected: usize,
    /// What happened last.
    status: String,
}

impl Runner {
    /// Finds the desktop and asks for its programs.
    fn connect(&mut self, system: &mut System) {
        if let Some(shell) = system.find(SHELL).into_iter().next() {
            self.send(&shell, Topic::Programs, "", system);
            self.shell = Some(shell);
        }
    }

    /// Sends a message to the desktop.
    fn send(&mut self, shell: &Peer, topic: Topic, text: &str, system: &mut System) {
        if let Err(problem) = system.post(shell, topic, text) {
            self.status = problem;
        }
    }

    /// Asks the desktop to start the highlighted program.
    fn run(&mut self, system: &mut System) {
        if let Some(shell) = self.shell.clone()
            && let Some(program) = self.programs.get(self.selected).cloned()
        {
            self.status = "Waiting...".into();
            self.send(&shell, Topic::Run, &program, system);
        }
    }
}

impl Application for Runner {
    fn title(&self) -> String {
        "Runner".into()
    }

    fn icon(&self) -> Image {
        Image::new(include_str!("icon.txt"))
    }

    fn layout(&self) -> Layout {
        Layout::fixed(Border::Fixed, vec2(280.0, 170.0))
    }

    fn ui(&mut self, ui: &mut Ui) {
        if self.shell.is_none() {
            self.connect(ui);
        }

        if let Some(index) = ui.step_selection(Some(self.selected), self.programs.len()) {
            self.selected = index;
        }

        let key = ui
            .pressed(Modifiers::NONE, Key::Enter)
            .then_some(Action::Run);
        let names = self.programs.iter().map(String::as_str);
        let content = column([
            row([
                list_box("programs", names, Some(self.selected), Action::Pick).grow(),
                column([button("Run", Action::Run), button("Close", Action::Close)]).gap(6.0),
            ])
            .gap(12.0)
            .height(120.0),
            space().height(10.0),
            label(self.status.as_str()),
        ])
        .padding(12.0, 12.0);

        for action in ui.show(ui.client(), content).into_iter().chain(key) {
            match action {
                Action::Pick(picked) => {
                    self.selected = picked.index;
                    if picked.confirmed {
                        self.run(ui);
                    }
                }
                Action::Run => self.run(ui),
                Action::Close => ui.close(),
            }
        }
    }

    fn on_message(&mut self, message: Message, _system: &mut System) {
        // Anyone can send messages, but only the desktop knows its programs.
        if Some(&message.from) != self.shell.as_ref() {
            return;
        }

        let text = message.text().unwrap_or_default();
        match message.topic {
            Topic::Programs => self.programs = text.lines().map(String::from).collect(),
            Topic::Started => self.status = format!("{text} was started."),
            Topic::Refused => self.status = format!("{text} must not be started."),
            _ => {}
        }
    }
}

#[cfg(target_arch = "wasm32")]
retroui_app::export!(|_system| Box::new(Runner::default()));
