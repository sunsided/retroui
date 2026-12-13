//! Runner: lets the desktop start other programs.
//!
//! An example for [`System::call`] and [`Application::on_response`]. Build it
//! with `task module:build` and drop `runner.wasm` on the desktop.

use retroui_app::{
    Application, Border, CallId, Image, Key, Layout, Modifiers, Peer, Picked, Response, System, Ui,
    elements::{button, column, label, list_box, row, space},
    shell::{self, Program},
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
    /// All programs of the desktop.
    programs: Vec<Program>,
    /// The call that returns more of them.
    listing: Option<CallId>,
    /// The call that has started a program, with its name.
    starting: Option<(CallId, String)>,
    /// Index of the highlighted program.
    selected: usize,
    /// What happened last.
    status: String,
}

impl Runner {
    /// Asks for the programs that are still missing.
    fn ask_programs(&mut self, system: &mut System) {
        let first = self.programs.last().map_or(0, |last| last.id + 1);

        self.listing = system.call(&Peer::DESKTOP, shell::PROGRAMS, &first).ok();
    }

    /// Asks the desktop to start the highlighted program.
    fn run(&mut self, system: &mut System) {
        let Some(program) = self.programs.get(self.selected) else {
            return;
        };

        match system.call(&Peer::DESKTOP, shell::RUN, &program.id) {
            Ok(id) => {
                self.starting = Some((id, program.name.clone()));
                self.status = "Waiting...".into();
            }
            Err(problem) => self.status = problem.to_string(),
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
        self.ask_programs(system);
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
        if Some(response.id) == self.listing {
            let programs = response.result(shell::PROGRAMS).unwrap_or_default();

            if !programs.is_empty() {
                self.programs.extend(programs);
                self.ask_programs(system);
            }
        } else if let Some((_, name)) = self.starting.take_if(|(id, _)| *id == response.id) {
            self.status = match response.result(shell::RUN) {
                Ok(_) => format!("{name} was started."),
                Err(problem) => problem.to_string(),
            };
        }
    }
}

#[cfg(target_arch = "wasm32")]
retroui_app::export!(|_system| Box::new(Runner::default()));
