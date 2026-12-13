//! Runner: lets the desktop start other programs.
//!
//! An example for [`Tasks`], which call the desktop and wait for its answers. Build it
//! with `task module:build` and drop `runner.wasm` on the desktop.

use retroui_app::{
    Application, Border, CallError, Image, Key, Layout, Modifiers, Peer, Picked, Response, System,
    Ui,
    elements::{button, column, label, list_box, row, space},
    shell::{self, Program},
    tasks::{Link, Tasks},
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

/// What a task ends with.
enum Done {
    /// The programs of the desktop.
    Listed(Result<Vec<Program>, CallError>),
    /// Whether the program with this name was started.
    Started(String, Result<Peer, CallError>),
}

/// All programs of the desktop, which lists them in several parts.
async fn list(link: Link) -> Result<Vec<Program>, CallError> {
    let mut programs: Vec<Program> = Vec::new();

    loop {
        let first = programs.last().map_or(0, |last| last.id + 1);
        let page = link.call(&Peer::DESKTOP, shell::PROGRAMS, first).await?;
        if page.is_empty() {
            return Ok(programs);
        }
        programs.extend(page);
    }
}

/// The program.
#[derive(Default)]
pub struct Runner {
    /// All programs of the desktop.
    programs: Vec<Program>,
    /// What the desktop is asked for at the moment.
    tasks: Tasks<Done>,
    /// Index of the highlighted program.
    selected: usize,
    /// What happened last.
    status: String,
}

impl Runner {
    /// Asks the desktop to start the highlighted program.
    fn run(&mut self, system: &mut System) {
        let Some(Program { id, name, .. }) = self.programs.get(self.selected).cloned() else {
            return;
        };
        self.status = "Waiting...".into();

        let done = self.tasks.spawn(system, async move |link| {
            Done::Started(name, link.call(&Peer::DESKTOP, shell::RUN, id).await)
        });
        self.finish(done);
    }

    /// Shows the result of a task, if it is done.
    fn finish(&mut self, done: Option<Done>) {
        match done {
            Some(Done::Listed(Ok(programs))) => self.programs = programs,
            Some(Done::Started(name, Ok(_))) => self.status = format!("{name} was started."),
            Some(Done::Listed(Err(problem)) | Done::Started(_, Err(problem))) => {
                self.status = problem.to_string();
            }
            None => {}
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

    fn on_start(&mut self, system: &mut System) {
        let done = self
            .tasks
            .spawn(system, async |link| Done::Listed(list(link).await));
        self.finish(done);
    }

    fn ui(&mut self, ui: &mut Ui) {
        if let Some(index) = ui.step_selection(Some(self.selected), self.programs.len()) {
            self.selected = index;
        }

        let key = ui
            .pressed(Modifiers::NONE, Key::Enter)
            .then_some(Action::Run);
        let names = self.programs.iter().map(|program| program.name.as_str());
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

    fn on_response(&mut self, response: Response, system: &mut System) {
        let done = self.tasks.on_response(&response, system);
        self.finish(done);
    }
}

#[cfg(target_arch = "wasm32")]
retroui_app::export!(|_system| Box::new(Runner::default()));
