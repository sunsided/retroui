//! The desktop: the background, the top-level windows and the commands programs send.

use std::{cell::RefCell, collections::BTreeSet, rc::Rc, time::Duration};

use eframe::egui::{Context, CursorIcon, Key, Modifiers, Sense, Ui};

use program_manager::ProgramManager;
use retroui_app::{CallError, Invocation, Message, Peer, Topic};
use retroui_wm::{Window, WindowId};

use crate::{
    bundle,
    frame::{self, Windows},
    hosted::Hosted,
    loader::{
        self, Loaded, Origin,
        worker::{Fork, MAX_WORKERS, Worker},
    },
    mail::{Letter, Mail},
    menu,
    program::{Border, Command, Program, Reply, Service, Shell, Task},
    programs::{self, Entry, TaskList},
    service::{self, Question, Run},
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
    /// Windows that were just opened, see [`Program::on_start`].
    starting: Vec<WindowId>,
    /// The messages between windows.
    mail: Mail,
    /// All programs, each with the name of its group. Messages refer to them by their index.
    programs: Vec<(&'static str, Entry)>,
    /// Modules that must not ask again whether they may run something.
    refused: BTreeSet<String>,
    /// Modules that wait to be started.
    inbox: Inbox,
    /// Modules that are being downloaded.
    loading: Vec<&'static str>,
    /// Programs that compute in the background.
    pub workers: Vec<Worker>,
    /// Wakes the desktop when a worker is done.
    ctx: Context,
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
        let program_manager = frame::open(&mut windows, shell(), None);
        let mut desktop = Self {
            windows,
            program_manager,
            ending: None,
            ended: None,
            starting: vec![program_manager],
            mail: Mail::default(),
            programs: programs::all(),
            refused: BTreeSet::new(),
            inbox: Inbox::default(),
            loading: Vec::new(),
            workers: Vec::new(),
            ctx: Context::default(),
        };
        desktop.post_programs(program_manager.number());

        desktop
    }

    /// Starts to end the session. Programs with unsaved changes still can prevent it.
    pub fn end(&mut self) {
        self.ending = self.ending.or(Some(Ending { asked: None }));
    }

    /// Draws everything. Returns `true` when the session has ended.
    pub fn show(&mut self, ui: &mut Ui) -> bool {
        self.ctx.clone_from(ui.ctx());
        let screen = ui.max_rect();
        theme::fill(ui.painter(), screen, theme::FACE);

        let mut shell = Shell {
            window: self.program_manager,
            active: true,
            tasks: &[],
            services: self.services(),
            commands: Vec::new(),
        };

        let background = ui.interact(screen, ui.scope_id().with("desktop"), Sense::CLICK);
        if background.double_clicked() {
            shell.send(Command::ShowTaskList);
        }

        read_dropped(ui, &self.inbox);
        self.launch_arrivals(&mut shell);

        self.deliver(&mut shell);
        // Workers may have finished just now, and nothing else leads to another frame.
        let tasks = self.tasks();
        shell.tasks = &tasks;
        self.handle_keys(ui, &mut shell);
        frame::show(&mut self.windows, ui, screen, &mut shell);

        if !shell.commands.is_empty() {
            ui.ctx().request_repaint();
        }

        self.execute_all(&mut shell);
        let has_ended = self.continue_ending(&mut shell);

        if !self.mail.is_empty() {
            ui.ctx().request_repaint();
        }

        if !self.loading.is_empty() {
            ui.ctx().set_cursor_icon(CursorIcon::Wait);
            ui.ctx().request_repaint_after(Duration::from_millis(30));
        }

        has_ended
    }

    /// Loads a module that comes with retroui, unless that is going on already.
    fn load(&mut self, file: &'static str, shell: &mut Shell) {
        if self.loading.contains(&file) {
            return;
        }
        self.loading.push(file);

        let inbox = self.inbox.clone();
        bundle::load(file, move |bytes| {
            inbox.borrow_mut().push(Arrival {
                file: file.into(),
                origin: Origin::Bundle,
                bytes,
            });
        });

        // Natively it is there already.
        self.launch_arrivals(shell);
    }

    /// Starts all modules that have arrived.
    fn launch_arrivals(&mut self, shell: &mut Shell) {
        for Arrival {
            file,
            origin,
            bytes,
        } in self.inbox.take()
        {
            if origin == Origin::Bundle {
                self.loading.retain(|loading| *loading != file);
            }

            shell.send(loader::launch(
                &file,
                origin,
                bytes.as_deref().map_err(Clone::clone),
            ));
        }
    }

    /// The services of the desktop and of all windows.
    fn services(&self) -> Rc<[Service]> {
        let windows = self.windows.by_age().into_iter().filter_map(|window| {
            let name = window.content.service()?;
            let peer = peer(window);

            Some(Service { name, peer })
        });

        std::iter::once(service::service()).chain(windows).collect()
    }

    /// The window with this number.
    fn window(&self, number: u64) -> Option<&Window<Box<dyn Program>>> {
        let windows = self.windows.by_age().into_iter();

        windows.rev().find(|window| window.id().number() == number)
    }

    /// Takes a message for a window if that exists. Programs can make up numbers.
    fn post(&mut self, to: u64, message: Message) {
        if let Some(receiver) = self.reachable(to, message.from.window) {
            self.mail.post(&receiver, message);
        }
    }

    /// Takes a call for a window. If that does not exist, the caller gets to know.
    fn call(&mut self, to: u64, call: Invocation) {
        let receiver = self.reachable(to, call.from.window);

        self.mail.call(receiver.map(|peer| peer.window), call);
    }

    /// The receiver with this number, if it exists and the window `from` can write to it.
    fn reachable(&mut self, to: u64, from: u64) -> Option<Peer> {
        if to == service::DESKTOP {
            Some(service::peer())
        } else if let Some(worker) = self.worker(to) {
            // Workers only work for their own window.
            (worker.owner() == from).then(|| worker.peer().clone())
        } else {
            self.window(to).map(peer)
        }
    }

    /// The worker with this number.
    fn worker(&mut self, number: u64) -> Option<&mut Worker> {
        let mut workers = self.workers.iter_mut();

        workers.find(|worker| worker.peer().window == number)
    }

    /// Starts a worker. If that is not possible, its window gets to know like after a crash.
    fn fork(&mut self, fork: Fork) {
        self.mail.connect(&fork.owner, &fork.peer);
        let owner = fork.owner.window;
        let others = self.workers.iter().filter(|other| other.owner() == owner);

        if others.count() < MAX_WORKERS {
            self.workers.extend(Worker::start(fork, &self.ctx));
        }
    }

    /// Takes what the workers have sent, and ends those that are done or whose window is gone.
    fn collect_work(&mut self) {
        let mut workers = std::mem::take(&mut self.workers);
        workers.retain(|worker| self.window(worker.owner()).is_some());

        workers.retain_mut(|worker| {
            let (owner, number) = (worker.owner(), worker.peer().window);
            worker.receive(|letter| match letter {
                Letter::Message(message) => self.post(owner, message),
                Letter::Response(response) => self.mail.respond(number, response),
                Letter::Call(_) => {}
            })
        });
        self.workers = workers;
    }

    /// Hands out the messages of the last frame, and tells who lost contact.
    fn deliver(&mut self, shell: &mut Shell) {
        self.collect_work();

        for id in std::mem::take(&mut self.starting) {
            if let Some(window) = self.receiver(id.number(), shell) {
                window.content.on_start(shell);
            }
        }

        for (number, letter) in self.mail.take() {
            if number == service::DESKTOP {
                self.serve_letter(letter, shell);
            } else if self.worker(number).is_some() {
                self.hand_to_worker(number, letter);
            } else if let Some(window) = self.receiver(number, shell) {
                match letter {
                    Letter::Message(message) => window.content.on_message(message, shell),
                    Letter::Call(call) => window.content.on_call(call, shell),
                    Letter::Response(response) => window.content.on_response(response, shell),
                }
            }
        }

        let windows = self.windows.by_age();
        let windows = windows.iter().map(|window| window.id().number());
        let workers = self.workers.iter().map(|worker| worker.peer().window);
        let open: BTreeSet<_> = windows.chain(workers).collect();

        for (number, peer) in self.mail.disconnect(|number| open.contains(&number)) {
            if let Some(window) = self.receiver(number, shell) {
                window.content.on_disconnect(peer, shell);
            }
        }

        shell.window = self.program_manager;
    }

    /// Gives a worker something to do.
    fn hand_to_worker(&mut self, number: u64, letter: Letter) {
        let Some(worker) = self.worker(number) else {
            return;
        };

        match letter {
            Letter::Message(message) => worker.send(message),
            Letter::Call(call) => {
                let id = call.id;
                if !worker.invoke(call) {
                    self.mail.fail(id, CallError::Busy);
                }
            }
            // Workers cannot call anyone.
            Letter::Response(_) => {}
        }
    }

    /// Does what a window wants from the desktop itself.
    fn serve_letter(&mut self, letter: Letter, shell: &mut Shell) {
        match letter {
            Letter::Message(message) => self.serve(&message, shell),
            Letter::Call(call) => self.mail.fail(call.id, CallError::Unknown),
            Letter::Response(_) => {}
        }
    }

    /// The window with this number, ready to send commands.
    fn receiver(
        &mut self,
        number: u64,
        shell: &mut Shell,
    ) -> Option<&mut Window<Box<dyn Program>>> {
        let id = self.window(number)?.id();
        shell.window = id;

        self.windows.get_mut(id)
    }

    /// Answers a message to the desktop itself, see [`SHELL`](retroui_app::SHELL).
    fn serve(&mut self, message: &Message, shell: &mut Shell) {
        let text = message.text().unwrap_or_default();

        match message.topic {
            Topic::Programs => {
                let names: Vec<_> = self
                    .programs
                    .iter()
                    .map(|(_, entry)| &*entry.name)
                    .collect();
                shell.send(service::answer(
                    &message.from,
                    Topic::Programs,
                    &names.join("\n"),
                ));
            }
            Topic::Groups => self.post_programs(message.from.window),
            Topic::Run => {
                let from = message.from.clone();

                shell.send(match self.program(text) {
                    Some(entry) => self.run_for(Run { from, entry }),
                    None => service::answer(&from, Topic::Refused, text),
                });
            }
            Topic::Exit if self.is_trusted(&message.from) => shell.send(Command::Exit),
            _ => {}
        }
    }

    /// Sends all programs to a window, one message for each.
    // shortcut: more than 256 programs do not fit into the queue, send them in several frames then
    fn post_programs(&mut self, to: u64) {
        for number in 0..self.programs.len() {
            let (group, entry) = &self.programs[number];
            let icon = String::from(entry.icon.clone());
            let text = format!("{number}\n{group}\n{}\n{icon}", entry.name);

            self.post(to, service::message(Topic::Program, &text));
        }
    }

    /// The program with this number or name.
    fn program(&self, text: &str) -> Option<Entry> {
        let by_number = text
            .parse()
            .ok()
            .and_then(|number: usize| self.programs.get(number));
        let has_name = |(_, entry): &&(_, Entry)| entry.name.eq_ignore_ascii_case(text);
        let program = by_number.or_else(|| self.programs.iter().find(has_name));

        program.map(|(_, entry)| entry.clone())
    }

    /// Whether a window may do everything without asking. The name of a module does not count, as
    /// anyone can call a file like that.
    fn is_trusted(&self, peer: &Peer) -> bool {
        peer.module.is_none() || peer.window == self.program_manager.number()
    }

    /// Runs a program for another one, after asking the user if that is a module.
    fn run_for(&self, run: Run) -> Command {
        let Some(module) = run
            .from
            .module
            .as_ref()
            .filter(|_| !self.is_trusted(&run.from))
        else {
            return Command::Decide(run, true);
        };

        let is_asking = self.windows.by_age().iter().any(|window| {
            window.content.module().is_none() && window.content.title() == service::TITLE
        });

        if is_asking || self.refused.contains(module) {
            return service::answer(&run.from, Topic::Refused, &run.entry.name);
        }

        Command::Launch(Box::new(Question::new(run)))
    }

    /// Runs a program for another one if that is `allowed`, and tells it.
    fn decide(&mut self, Run { from, entry }: Run, allowed: bool, shell: &mut Shell) {
        if allowed {
            shell.send(entry.start.command());
        } else {
            self.refused.extend(from.module.clone());
        }

        let topic = if allowed {
            Topic::Started
        } else {
            Topic::Refused
        };
        shell.send(service::answer(&from, topic, &entry.name));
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

    /// The open windows without dialogs of other windows, in the order they were opened. Each is
    /// followed by its workers.
    fn tasks(&self) -> Vec<Task> {
        let windows = self.windows.by_age().into_iter();

        windows
            .filter(|window| window.owner().is_none())
            .flat_map(|window| {
                let task = Task {
                    window: window.id(),
                    title: window.content.title(),
                    worker: None,
                };

                std::iter::once(task).chain(self.worker_tasks(window.id()))
            })
            .collect()
    }

    /// The workers of a window and its dialogs.
    fn worker_tasks(&self, id: WindowId) -> Vec<Task> {
        let mut tasks = Vec::new();
        let mut next = Some(id);

        while let Some(window) = next {
            let workers = self.workers.iter();
            for worker in workers.filter(|worker| worker.owner() == window.number()) {
                let state = if worker.is_busy() { " (busy)" } else { "" };
                tasks.push(Task {
                    window,
                    title: format!("    Worker {}{state}", tasks.len() + 1),
                    worker: Some(worker.peer().clone()),
                });
            }

            next = self.windows.dialog_of(window);
        }

        tasks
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
                    self.open(dialog, Some(owner));
                }
            }
            Command::Load(file) => self.load(file, shell),
            Command::Post(to, message) => self.post(to, message),
            Command::Call(to, call) => self.call(to, call),
            Command::Respond(from, response) => self.mail.respond(from.number(), response),
            Command::Decide(run, allowed) => self.decide(run, allowed, shell),
            Command::Reply(dialog, reply) => self.reply(dialog, reply, shell),
            Command::Resize(window, client) => self.windows.resize(window, client),
            Command::SwitchTo(window) => self.windows.switch_to(window),
            Command::Close(window) => {
                shell.window = window;
                frame::close(&mut self.windows, window, shell);
            }
            Command::End(window) => self.end_task(window, shell),
            Command::Dismiss(window) => self.dismiss(window),
            Command::Minimize(window) => self.windows.minimize(window),
            Command::Cascade => self.windows.cascade(),
            Command::Tile => self.windows.tile(),
            Command::ShowTaskList => self.launch(Box::new(TaskList::default())),
            Command::Fork(fork) => self.fork(fork),
            Command::Kill(owner, peer) => self.workers.retain(|worker| {
                worker.peer().window != peer.window || worker.owner() != owner.number()
            }),
            Command::Exit => self.end(),
        }
    }

    /// Removes a window. Without a shell the user could not start anything, so the spare one takes
    /// the place of a crashed one.
    fn dismiss(&mut self, id: WindowId) {
        self.windows.remove(id);

        if id == self.program_manager {
            self.program_manager = self.open(spare_shell(), None);
            self.post_programs(self.program_manager.number());
        }
    }

    /// Asks a program to close. If it was asked before and cannot be trusted, it has to go. The
    /// shell only asks whether to end the session, so it can stay.
    fn end_task(&mut self, id: WindowId, shell: &mut Shell) {
        let was_asked = self.ended.replace(id) == Some(id);
        let is_trusted = self
            .windows
            .get(id)
            .is_none_or(|window| self.is_trusted(&peer(window)));

        if !was_asked || is_trusted {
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
            // A module could take the title of a message to keep it away.
            program.layout().border == Border::Dialog
                && window.content.title() == title
                && window.content.module() == program.module()
        });

        if let Some(id) = open.map(Window::id) {
            self.windows.switch_to(id);
        } else {
            self.open(program, None);
        }
    }

    /// Opens a window in any case.
    fn open(&mut self, program: Box<dyn Program>, owner: Option<WindowId>) -> WindowId {
        let id = frame::open(&mut self.windows, program, owner);
        self.starting.push(id);

        id
    }
}

/// Program Manager as a module, which is the shell. It has the limits of any other module, as its
/// spare can take over.
fn shell() -> Box<dyn Program> {
    match Loaded::start("progman.wasm", Origin::User, bundle::PROGRAM_MANAGER) {
        Ok(module) => Box::new(module),
        Err(_) => spare_shell(),
    }
}

/// The same program as a part of retroui, in case that the module crashes.
fn spare_shell() -> Box<dyn Program> {
    Box::new(Hosted::start(|_| Box::new(ProgramManager::default())))
}

/// A window as a sender or receiver of messages.
fn peer(window: &Window<Box<dyn Program>>) -> Peer {
    Peer {
        window: window.id().number(),
        module: window.content.module(),
    }
}

/// A module that was read.
struct Arrival {
    /// Name of the file.
    file: String,
    /// Who has provided it.
    origin: Origin,
    /// The contents, or why there are none.
    bytes: Result<Vec<u8>, String>,
}

/// Where modules arrive. Browsers read files in the background.
type Inbox = Rc<RefCell<Vec<Arrival>>>;

/// Reads the files that were just dropped on the desktop into `inbox`.
fn read_dropped(ui: &Ui, inbox: &Inbox) {
    let arrival = |file, bytes| Arrival {
        file,
        origin: Origin::User,
        bytes,
    };

    for file in ui.input(|input| input.raw.dropped_files.clone()) {
        let name = file.path().file_name().unwrap_or_default();
        let name = name.to_string_lossy().into_owned();

        #[cfg(not(target_arch = "wasm32"))]
        inbox.borrow_mut().push(arrival(name, file.bytes()));

        #[cfg(target_arch = "wasm32")]
        {
            let (inbox, ctx) = (inbox.clone(), ui.ctx().clone());
            wasm_bindgen_futures::spawn_local(async move {
                let bytes = file.bytes_async().await;
                inbox.borrow_mut().push(arrival(name, bytes));
                ctx.request_repaint();
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::vec2;
    use retroui_app::{
        Application, CallId, Handled, Image, Layout, Method, Response, SHELL, System, Ui,
    };

    use super::*;

    /// What a window got, for the test to look at.
    type Log = Rc<RefCell<Vec<String>>>;

    /// Answers with the same text, or never if that is empty.
    const ECHO: Method<String, String> = Method::new("test:echo/echo#echo");

    /// Writes down all messages, and answers each of them with the same topic.
    struct Echo(Log);

    impl Application for Echo {
        fn title(&self) -> String {
            "Echo".into()
        }

        fn icon(&self) -> Image {
            program_manager::GROUP
        }

        fn layout(&self) -> Layout {
            Layout::fixed(Border::Fixed, vec2(50.0, 50.0))
        }

        fn service(&self) -> Option<String> {
            Some("Echo".into())
        }

        fn ui(&mut self, _ui: &mut Ui) {}

        fn on_message(&mut self, message: Message, system: &mut System) {
            let text = message.text().unwrap_or_default();
            let found = system.find("ECHO").len();
            self.0
                .borrow_mut()
                .push(format!("{:?} {text} {found}", message.topic));

            if message.from.window != service::DESKTOP {
                system.post(&message.from, message.topic, text).unwrap();
            }
        }

        fn on_start(&mut self, _system: &mut System) {
            self.0.borrow_mut().push("start".into());
        }

        fn on_call(&mut self, call: Invocation, _system: &mut System) -> Handled {
            match call.arguments(ECHO) {
                Some(text) if text.is_empty() => Handled::Later,
                Some(text) => ECHO.answer(&text),
                None => Handled::Unknown,
            }
        }

        fn on_response(&mut self, response: Response, _system: &mut System) {
            let result = response.result(ECHO);
            self.0.borrow_mut().push(format!("{result:?}"));
        }

        fn on_disconnect(&mut self, peer: Peer, _system: &mut System) {
            self.0.borrow_mut().push(format!("gone {}", peer.window));
        }
    }

    /// A desktop that is only looked at by the test.
    struct Fixture {
        /// The desktop.
        desktop: Desktop,
        /// What the windows got.
        logs: [Log; 2],
        /// The windows.
        windows: [WindowId; 2],
    }

    impl Fixture {
        /// Opens two windows.
        fn new() -> Self {
            let mut desktop = Desktop::new();
            let logs = [Log::default(), Log::default()];
            let windows = logs.clone().map(|log| {
                let program = Hosted::new(Box::new(Echo(log)));
                frame::open(&mut desktop.windows, Box::new(program), None)
            });

            Self {
                desktop,
                logs,
                windows,
            }
        }

        /// Calls a method from the first window.
        fn call<A: serde::Serialize, R>(&mut self, to: u64, method: Method<A, R>, arguments: &A) {
            let call = Invocation {
                from: Peer {
                    window: self.windows[0].number(),
                    module: None,
                },
                id: CallId(WindowId::next().number()),
                method: method.name().into(),
                data: postcard::to_stdvec(arguments).expect("it can be encoded"),
            };

            self.step(vec![Command::Call(to, call)]);
        }

        /// What happens in a frame besides drawing, after the commands.
        fn step(&mut self, commands: Vec<Command>) {
            let mut shell = Shell {
                window: self.desktop.program_manager,
                active: true,
                tasks: &[],
                services: self.desktop.services(),
                commands,
            };
            self.desktop.execute_all(&mut shell);
            self.desktop.deliver(&mut shell);
            self.desktop.execute_all(&mut shell);
        }

        /// Sends a message from the first window, which may pretend to be a module.
        fn post(&mut self, to: u64, topic: Topic, text: &str, module: Option<&str>) {
            let from = Peer {
                window: self.windows[0].number(),
                module: module.map(String::from),
            };
            let message = Message {
                from,
                topic,
                data: text.into(),
            };
            self.step(vec![Command::Post(to, message)]);
        }

        /// How many windows have this title.
        fn count(&self, title: &str) -> usize {
            let windows = self.desktop.windows.by_age();

            windows
                .iter()
                .filter(|w| w.content.title() == title)
                .count()
        }
    }

    /// Two windows that answer each other forever take turns, one message per frame. When one
    /// closes, the other gets to know.
    #[test]
    fn endless_answers() {
        let mut fixture = Fixture::new();
        let [first, second] = fixture.windows;
        fixture.post(second.number(), Topic::Custom(1), "1", None);
        assert_eq!(*fixture.logs[1].borrow(), ["Custom(1) 1 2"]);
        assert!(fixture.logs[0].borrow().is_empty());

        fixture.step(Vec::new());
        fixture.step(Vec::new());
        assert_eq!(fixture.logs[0].borrow().len(), 1);
        assert_eq!(fixture.logs[1].borrow().len(), 2);

        fixture.step(vec![Command::Dismiss(second)]);
        let gone = format!("gone {}", second.number());
        assert_eq!(fixture.logs[0].borrow().last(), Some(&gone));
        fixture.step(vec![Command::Dismiss(first)]);
    }

    /// A window starts once. The first call gets its answer in the next frame, the others fail: one
    /// with a wrong type, one to a window that is not there, and one to a window that closes.
    #[test]
    fn calls_are_answered() {
        let mut fixture = Fixture::new();
        let id = fixture.desktop.open(
            Box::new(Hosted::new(Box::new(Echo(fixture.logs[0].clone())))),
            None,
        );
        fixture.windows[0] = id;
        let second = fixture.windows[1];

        fixture.call(second.number(), ECHO, &"hello".into());
        fixture.call(second.number(), Method::<u8, u8>::new(ECHO.name()), &200);
        fixture.call(1 << 40, ECHO, &"nobody".into());
        fixture.call(second.number(), ECHO, &String::new());
        fixture.step(Vec::new());
        let mut expected = vec!["start", r#"Ok("hello")"#, "Err(Unknown)", "Err(Gone)"];
        assert_eq!(*fixture.logs[0].borrow(), expected);

        fixture.step(vec![Command::Dismiss(second)]);
        fixture.step(Vec::new());
        expected.push("Err(Gone)");
        assert_eq!(*fixture.logs[0].borrow(), expected);
    }

    /// Messages to windows that do not exist leave nothing behind. Otherwise a program could answer
    /// each notice about a closed window with many more of them.
    #[test]
    fn unknown_receivers() {
        let mut fixture = Fixture::new();
        for number in 0..16 {
            fixture.post(1 << 40 | number, Topic::Custom(1), "", None);
        }
        fixture.step(Vec::new());

        assert!(fixture.desktop.mail.is_empty());
        assert!(fixture.logs[0].borrow().is_empty());
    }

    /// Programs of retroui may run others, unknown names are refused.
    #[test]
    fn shell_runs_programs() {
        let mut fixture = Fixture::new();
        let shell = fixture.desktop.services()[0].clone();
        assert_eq!(shell.name, SHELL);

        fixture.post(shell.peer.window, Topic::Programs, "", None);
        fixture.post(shell.peer.window, Topic::Run, "clock", None);
        fixture.post(shell.peer.window, Topic::Run, "cmd", None);
        fixture.step(Vec::new());

        let log = fixture.logs[0].borrow().clone();
        assert!(
            log[0].starts_with("Programs Minesweeper\nSolitaire\n"),
            "{log:?}"
        );
        assert_eq!(log[1..], ["Started Clock 2", "Refused cmd 2"]);
        assert!(fixture.desktop.windows.by_age().len() > 3);
    }

    /// The shell may do everything. A file with the same name may not.
    #[test]
    fn only_the_shell_is_trusted() {
        let mut fixture = Fixture::new();
        fixture.post(service::DESKTOP, Topic::Exit, "", Some("progman"));
        assert!(fixture.desktop.ending.is_none());
        fixture.post(service::DESKTOP, Topic::Run, "Clock", Some("progman"));
        assert_eq!(fixture.count(service::TITLE), 1);

        fixture.windows[0] = fixture.desktop.program_manager;
        fixture.post(service::DESKTOP, Topic::Run, "Calculator", Some("progman"));
        assert_eq!(fixture.count("Calculator"), 1);
        fixture.post(service::DESKTOP, Topic::Exit, "", Some("progman"));
        assert!(fixture.desktop.ending.is_some());
    }

    /// Program Manager is a module. If it goes, its spare takes over and can still run programs.
    #[test]
    fn there_is_always_a_shell() {
        let mut fixture = Fixture::new();
        let module = |fixture: &Fixture| {
            let shell = fixture.desktop.windows.get(fixture.desktop.program_manager);
            shell.expect("there is a shell").content.module()
        };
        assert_eq!(module(&fixture).as_deref(), Some("progman"));

        for _ in 0..2 {
            let shell = fixture.desktop.program_manager;
            fixture.step(vec![Command::Dismiss(shell)]);
            assert_eq!(module(&fixture), None);
            assert_eq!(fixture.count("Program Manager"), 1);
        }

        fixture.windows[0] = fixture.desktop.program_manager;
        fixture.post(service::DESKTOP, Topic::Run, "Calculator", None);
        assert_eq!(fixture.count("Calculator"), 1);
    }

    /// Every program in the groups is there and starts. They count as a part of retroui, so ending
    /// them twice never throws away unsaved work. A missing file leads to a message.
    #[test]
    fn bundled_programs() {
        let mut fixture = Fixture::new();
        let programs = fixture.desktop.programs.clone();

        for (_, entry) in programs {
            let before = fixture.desktop.windows.by_age().len();
            fixture.step(vec![entry.start.command()]);

            let windows = fixture.desktop.windows.by_age();
            assert_eq!(windows.len(), before + 1, "{}", entry.name);
            let window = windows.last().expect("it was opened");
            assert_eq!(window.content.icon(), entry.icon, "{}", entry.name);
            assert_eq!(window.content.module(), None, "{}", entry.name);
        }

        fixture.step(vec![Command::Load("missing.wasm")]);
        assert_eq!(fixture.count("Application Error - MISSING.WASM"), 1);
        assert_eq!(fixture.desktop.loading.len(), 0);
    }

    /// A window can end its workers, but not those of others. They end together with it, and it gets
    /// to know about those that cannot run.
    #[test]
    fn workers_belong_to_windows() {
        let mut fixture = Fixture::new();
        let [first, second] = fixture.windows;
        let fork = |number: u64| {
            let [owner, peer] = [first.number(), number].map(|window| Peer {
                window,
                module: None,
            });
            Command::Fork(Fork {
                owner,
                peer,
                origin: Origin::Bundle,
                code: bundle::PROGRAM_MANAGER.into(),
            })
        };
        let kill = |window| {
            let worker = Peer {
                window: 1 << 40,
                module: None,
            };
            Command::Kill(window, worker)
        };

        let last = u64::try_from(MAX_WORKERS).expect("it is small");
        fixture.step((0..=last).map(|number| fork(1 << 40 | number)).collect());
        assert_eq!(fixture.desktop.workers.len(), MAX_WORKERS);
        let gone = |number: u64| format!("gone {}", 1_u64 << 40 | number);
        assert_eq!(*fixture.logs[0].borrow(), [gone(last)]);

        fixture.step(vec![kill(second)]);
        assert_eq!(fixture.desktop.workers.len(), MAX_WORKERS);
        fixture.step(vec![kill(first)]);
        assert_eq!(fixture.desktop.workers.len(), MAX_WORKERS - 1);
        assert_eq!(*fixture.logs[0].borrow(), [gone(last), gone(0)]);

        fixture.step(vec![Command::Dismiss(second)]);
        assert_eq!(fixture.desktop.workers.len(), MAX_WORKERS - 1);
        fixture.step(vec![Command::Dismiss(first)]);
        assert_eq!(fixture.desktop.workers.len(), 0);
    }

    /// The user decides about modules, and is not asked again after refusing.
    #[test]
    fn shell_asks_about_modules() {
        let mut fixture = Fixture::new();
        fixture.post(service::DESKTOP, Topic::Run, "Calculator", Some("evil"));
        fixture.post(service::DESKTOP, Topic::Run, "Notepad", Some("evil"));
        assert_eq!(fixture.count(service::TITLE), 1);
        assert_eq!(fixture.count("Calculator"), 0);

        let question = fixture
            .desktop
            .windows
            .by_age()
            .last()
            .map(|w| w.id())
            .unwrap();
        fixture.step(vec![Command::Close(question)]);
        assert_eq!(fixture.count(service::TITLE), 0);
        fixture.post(service::DESKTOP, Topic::Run, "Calculator", Some("evil"));
        fixture.step(Vec::new());
        assert_eq!(fixture.count(service::TITLE), 0);
        assert_eq!(fixture.count("Calculator"), 0);

        let log = fixture.logs[0].borrow().clone();
        assert_eq!(
            log,
            [
                "Refused Notepad 2",
                "Refused Calculator 2",
                "Refused Calculator 2"
            ]
        );
    }
}
