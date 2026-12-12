//! The desktop: the background, the top-level windows and the commands programs send.

use eframe::egui::{Key, Modifiers, Sense, Ui};

use crate::{
    menu,
    program::{Border, Command, Program, Shell, Task},
    programs::{ProgramManager, TaskList},
    theme,
    wm::{Host, Manager, WindowId},
};

/// A running Windows session.
pub struct Desktop {
    /// The top-level windows.
    windows: Manager<dyn Program>,
    /// The window of Program Manager, which is always there.
    program_manager: WindowId,
}

impl Desktop {
    /// Starts a session with Program Manager.
    pub fn new() -> Self {
        let mut windows: Manager<dyn Program> = Manager::new();
        let program_manager = windows.open(Box::new(ProgramManager::new()));

        Self {
            windows,
            program_manager,
        }
    }

    /// Draws everything. Returns `true` when the session has ended.
    pub fn show(&mut self, ui: &mut Ui) -> bool {
        let screen = ui.max_rect();
        theme::fill(ui.painter(), screen, theme::FACE);

        let tasks = self.tasks();
        let mut shell = Shell {
            window: self.program_manager,
            active: true,
            tasks: &tasks,
            commands: Vec::new(),
        };

        let background = ui.interact(screen, ui.scope_id().with("desktop"), Sense::CLICK);
        if background.double_clicked() {
            shell.send(Command::ShowTaskList);
        }

        self.handle_keys(ui, &mut shell);
        self.windows.show(ui, screen, Host::Desktop, &mut shell);

        // Closing a window can send more commands, so this is no simple iteration.
        let mut ended = false;
        while !shell.commands.is_empty() {
            ui.ctx().request_repaint();
            for command in std::mem::take(&mut shell.commands) {
                ended |= matches!(command, Command::Exit);
                self.execute(command, &mut shell);
            }
        }

        ended
    }

    /// All open windows in the order they were opened.
    fn tasks(&self) -> Vec<Task> {
        self.windows
            .by_age()
            .into_iter()
            .map(|window| Task {
                window: window.id,
                title: window.program.title(),
            })
            .collect()
    }

    /// Ctrl+F4 closes the active window, Ctrl+F6 activates the next one.
    ///
    /// Their counterparts with Alt belong to the real window manager around us.
    fn handle_keys(&mut self, ui: &Ui, shell: &mut Shell) {
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::CTRL, key));

        if pressed(Key::F4)
            && let Some(window) = self.windows.active()
        {
            menu::close(ui.ctx());
            shell.send(Command::Close(window.id));
        }

        if pressed(Key::F6) {
            menu::close(ui.ctx());
            self.windows.cycle();
        }
    }

    /// Carries out a command. [`Command::Exit`] is up to the caller.
    fn execute(&mut self, command: Command, shell: &mut Shell) {
        match command {
            Command::Launch(program) => self.launch(program),
            Command::SwitchTo(window) => self.windows.switch_to(window),
            Command::Close(window) => self.windows.close(window, shell),
            Command::Dismiss(window) => self.windows.remove(window),
            Command::Minimize(window) => self.windows.minimize(window),
            Command::Cascade => self.windows.cascade(),
            Command::Tile => self.windows.tile(),
            Command::ShowTaskList => self.launch(Box::new(TaskList::default())),
            Command::Exit => {}
        }
    }

    /// Opens a window, or activates the dialog if the same one is open already.
    fn launch(&mut self, program: Box<dyn Program>) {
        let title = program.title();
        let open = self.windows.by_age().into_iter().find(|window| {
            program.layout().border == Border::Dialog && window.program.title() == title
        });

        if let Some(id) = open.map(|window| window.id) {
            self.windows.switch_to(id);
        } else {
            self.windows.open(program);
        }
    }
}
