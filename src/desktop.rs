//! The desktop: the background, the top-level windows and the commands programs send.

use std::{cell::RefCell, rc::Rc};

use eframe::egui::{Key, Modifiers, Sense, Ui};

use retroui_wm::{Window, WindowId};

use crate::{
    frame::{self, Host, Windows},
    loader, menu,
    program::{Border, Command, Program, Reply, Shell, Task},
    programs::{ProgramManager, TaskList},
    theme,
};

/// A running Windows session.
pub struct Desktop {
    /// The top-level windows.
    windows: Windows<dyn Program>,
    /// The window of Program Manager, which is always there.
    program_manager: WindowId,
    /// Set while the session ends and the programs are asked to close one after the other.
    ending: Option<Ending>,
    /// The program that was last ended in the Task List, and may have refused.
    ended: Option<WindowId>,
    /// Files that were dropped and wait to be started.
    inbox: Inbox,
}

/// Progress of ending the session.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Ending {
    /// The last window that was asked to close.
    asked: Option<WindowId>,
}

impl Desktop {
    /// Starts a session with Program Manager.
    pub fn new() -> Self {
        let mut windows: Windows<dyn Program> = frame::windows();
        let program_manager = frame::open(&mut windows, Box::new(ProgramManager::new()), None);

        Self {
            windows,
            program_manager,
            ending: None,
            ended: None,
            inbox: Inbox::default(),
        }
    }

    /// Starts to end the session. Programs with unsaved changes still can prevent it.
    pub fn end(&mut self) {
        self.ending = self.ending.or(Some(Ending { asked: None }));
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

        read_dropped(ui, &self.inbox);
        for (name, bytes) in self.inbox.take() {
            shell.send(loader::launch(&name, bytes));
        }

        self.handle_keys(ui, &mut shell);
        frame::show(&mut self.windows, ui, screen, Host::Desktop, &mut shell);

        if !shell.commands.is_empty() {
            ui.ctx().request_repaint();
        }

        self.execute_all(&mut shell);

        self.continue_ending(&mut shell)
    }

    /// Carries out all commands, including those that programs send in response.
    fn execute_all(&mut self, shell: &mut Shell) {
        while !shell.commands.is_empty() {
            for command in std::mem::take(&mut shell.commands) {
                self.execute(command, shell);
            }
        }
    }

    /// Asks the remaining programs to close. Returns `true` once Program Manager is alone.
    ///
    /// A program that opens a dialog is waited for. If it is still there afterwards, the user
    /// has cancelled, and the session goes on.
    fn continue_ending(&mut self, shell: &mut Shell) -> bool {
        while let Some(ending) = self.ending {
            let windows = self.windows.by_age();
            let next = windows
                .iter()
                .find(|window| window.id() != self.program_manager && window.owner().is_none());

            let Some(id) = next.map(|window| window.id()) else {
                return true;
            };

            if self.windows.dialog_of(id).is_some() {
                return false;
            }

            if ending.asked == Some(id) {
                self.ending = None;
                return false;
            }

            self.ending = Some(Ending { asked: Some(id) });
            shell.send(Command::Close(id));
            self.execute_all(shell);
        }

        false
    }

    /// The open windows without dialogs of other windows, in the order they were opened.
    fn tasks(&self) -> Vec<Task> {
        self.windows
            .by_age()
            .into_iter()
            .filter(|window| window.owner().is_none())
            .map(|window| Task {
                window: window.id(),
                title: window.content.title(),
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
            shell.send(Command::Close(window.id()));
        }

        if pressed(Key::F6) {
            menu::close(ui.ctx());
            self.windows.cycle();
        }
    }

    /// Carries out a command.
    fn execute(&mut self, command: Command, shell: &mut Shell) {
        match command {
            Command::Launch(program) => self.launch(program),
            Command::Ask { owner, dialog } => {
                self.windows.switch_to(owner);
                if self.windows.dialog_of(owner).is_none() {
                    frame::open(&mut self.windows, dialog, Some(owner));
                }
            }
            Command::Reply(dialog, reply) => self.reply(dialog, reply, shell),
            Command::Resize(window, client) => self.windows.resize(window, client),
            Command::SwitchTo(window) => self.windows.switch_to(window),
            Command::Close(window) => {
                shell.window = window;
                frame::close(&mut self.windows, window, shell);
            }
            Command::End(window) => self.end_task(window, shell),
            Command::Dismiss(window) => self.windows.remove(window),
            Command::Minimize(window) => self.windows.minimize(window),
            Command::Cascade => self.windows.cascade(),
            Command::Tile => self.windows.tile(),
            Command::ShowTaskList => self.launch(Box::new(TaskList::default())),
            Command::Exit => self.end(),
        }
    }

    /// Asks a program to close. If it was asked before and cannot be trusted, it has to go.
    fn end_task(&mut self, id: WindowId, shell: &mut Shell) {
        let was_asked = self.ended.replace(id) == Some(id);
        let window = self.windows.get_mut(id);

        if !was_asked || !window.is_some_and(|window| window.content.can_be_forced()) {
            self.execute(Command::Close(id), shell);
            return;
        }

        let mut next = Some(id);
        while let Some(window) = next {
            next = self.windows.dialog_of(window);
            self.windows.remove(window);
        }
    }

    /// Closes a dialog and hands its answer to its owner.
    fn reply(&mut self, dialog: WindowId, reply: Reply, shell: &mut Shell) {
        let owner = self
            .windows
            .get_mut(dialog)
            .and_then(|window| window.owner());
        self.windows.remove(dialog);

        if let Some(owner) = owner
            && let Some(window) = self.windows.get_mut(owner)
        {
            shell.window = owner;
            window.content.on_reply(reply, shell);
        }
    }

    /// Opens a window, or activates the dialog if the same one is open already.
    fn launch(&mut self, program: Box<dyn Program>) {
        let title = program.title();
        let open = self.windows.by_age().into_iter().find(|window| {
            program.layout().border == Border::Dialog && window.content.title() == title
        });

        if let Some(id) = open.map(Window::id) {
            self.windows.switch_to(id);
        } else {
            frame::open(&mut self.windows, program, None);
        }
    }
}

/// Contents of dropped files with their names. Browsers read files in the background.
type Inbox = Rc<RefCell<Vec<(String, Result<Vec<u8>, String>)>>>;

/// Reads the files that were just dropped on the desktop into `inbox`.
fn read_dropped(ui: &Ui, inbox: &Inbox) {
    for file in ui.input(|input| input.raw.dropped_files.clone()) {
        let name = file.path().file_name().unwrap_or_default();
        let name = name.to_string_lossy().into_owned();

        #[cfg(not(target_arch = "wasm32"))]
        inbox.borrow_mut().push((name, file.bytes()));

        #[cfg(target_arch = "wasm32")]
        {
            let (inbox, ctx) = (inbox.clone(), ui.ctx().clone());
            wasm_bindgen_futures::spawn_local(async move {
                let bytes = file.bytes_async().await;
                inbox.borrow_mut().push((name, bytes));
                ctx.request_repaint();
            });
        }
    }
}
