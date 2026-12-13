//! The desktop: the background, the top-level windows and the commands programs send.

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    time::Duration,
};

use eframe::egui::{Context, CursorIcon, Key, Modifiers, Sense, Ui};

use program_manager::ProgramManager;
use retroui_app::{
    CallError, CallId, Handled, Invocation, Message, Method, Peer, Response,
    abi::attach,
    files::file_name,
    shell::{self, NewProgram, PAGE, Task},
};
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
    program::{Border, Command, Program, Reply, Service, Shell},
    programs::{self, Entry, Start},
    service::{self, Manage, Question, Run, Watcher, Wish},
    storage, theme,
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
    /// All programs, each with the name of its group. Calls refer to them by their index.
    programs: Vec<(&'static str, Entry)>,
    /// Modules that must not ask again whether they may run something.
    refused: BTreeSet<String>,
    /// Modules that wait to be started.
    inbox: Inbox,
    /// Modules that are being downloaded, each with the calls that get its window.
    loading: BTreeMap<&'static str, Vec<CallId>>,
    /// Windows that wait for a change of the list of windows.
    watchers: Vec<Watcher>,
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
        Self {
            windows,
            program_manager,
            ending: None,
            ended: None,
            starting: vec![program_manager],
            mail: Mail::default(),
            programs: programs::all(),
            refused: BTreeSet::new(),
            inbox: Inbox::default(),
            loading: BTreeMap::new(),
            watchers: Vec::new(),
            workers: Vec::new(),
            ctx: Context::default(),
        }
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
            services: self.services(),
            commands: Vec::new(),
        };

        let background = ui.interact(screen, ui.scope_id().with("desktop"), Sense::CLICK);
        if background.double_clicked() {
            shell.send(Command::ShowTaskList);
        }

        read_dropped(ui, &self.inbox);
        self.launch_arrivals();

        self.deliver(&mut shell);
        self.handle_keys(ui, &mut shell);
        frame::show(&mut self.windows, ui, screen, &mut shell);

        if !shell.commands.is_empty() {
            ui.ctx().request_repaint();
        }

        self.execute_all(&mut shell);
        let has_ended = self.continue_ending(&mut shell);
        self.answer_watchers();

        if !self.mail.is_empty() {
            ui.ctx().request_repaint();
        }

        if !self.loading.is_empty() {
            ui.ctx().set_cursor_icon(CursorIcon::Wait);
            ui.ctx().request_repaint_after(Duration::from_millis(30));
        }

        has_ended
    }

    /// Starts a program. A call gets its window as soon as that is open.
    fn start(&mut self, start: &Start, caller: Option<CallId>) {
        match start {
            Start::Bundled(file) => self.load(file, caller),
            Start::Module(file) => {
                let bytes = storage::read_application(file);
                self.launch_module(file, Origin::User, bytes, caller);
            }
        }
    }

    /// Loads a module that comes with retroui and starts it, unless that is going on already.
    fn load(&mut self, file: &'static str, caller: Option<CallId>) {
        if let Some(callers) = self.loading.get_mut(file) {
            callers.extend(caller);
            return;
        }
        self.loading.insert(file, caller.into_iter().collect());

        let inbox = self.inbox.clone();
        bundle::load(file, move |bytes| {
            inbox.borrow_mut().push(Arrival {
                file: file.into(),
                origin: Origin::Bundle,
                bytes,
                made: None,
            });
        });

        // Natively it is there already.
        self.launch_arrivals();
    }

    /// Makes a program, and starts it as soon as its other part was loaded. From then on it is like
    /// any other module that the user has got from somewhere.
    fn make(&mut self, program: NewProgram, caller: CallId) -> Handled {
        let Some(file) = file_name(&program.name, "wasm") else {
            return refuse("This name is not possible.");
        };
        if programs::is_bundled(&file) {
            return refuse("A program of the desktop has this name.");
        }

        let (inbox, ctx) = (self.inbox.clone(), self.ctx.clone());
        bundle::load(programs::RUNTIME, move |bytes| {
            inbox.borrow_mut().push(Arrival {
                file,
                origin: Origin::User,
                bytes,
                made: Some((caller, program.resource)),
            });
            ctx.request_repaint();
        });

        // Natively it is there already.
        self.launch_arrivals();

        Handled::Later
    }

    /// Starts all modules that have arrived.
    fn launch_arrivals(&mut self) {
        for Arrival {
            file,
            origin,
            bytes,
            made,
        } in self.inbox.take()
        {
            let mut callers = match origin {
                Origin::Bundle => self.loading.remove(&*file).unwrap_or_default(),
                Origin::User => Vec::new(),
            };
            let mut bytes = bytes;
            if let Some((caller, resource)) = made {
                bytes = match bytes.and_then(|runtime| keep(&file, &runtime, &resource)) {
                    Err(problem) => {
                        // Whoever wants the program tells the user.
                        self.answer(caller, Handled::Refused(problem));
                        continue;
                    }
                    module => module,
                };
                callers.push(caller);
            }

            self.launch_module(&file, origin, bytes, callers);
        }
    }

    /// Opens the window of a module, or a message why that is not possible. The calls get to know.
    fn launch_module(
        &mut self,
        file: &str,
        origin: Origin,
        bytes: Result<Vec<u8>, String>,
        callers: impl IntoIterator<Item = CallId>,
    ) {
        let started = bytes.and_then(|bytes| Loaded::start(file, origin, &bytes));
        let handled = match started {
            Ok(program) => {
                let id = self.launch(Box::new(program));
                let window = self.windows.get(id);

                window.map_or(Handled::Unknown, |window| shell::RUN.answer(&peer(window)))
            }
            Err(problem) => {
                self.launch(Box::new(loader::refusal(file, problem.clone())));

                Handled::Refused(problem)
            }
        };

        for id in callers {
            self.answer(id, handled.clone());
        }
    }

    /// The services of all windows.
    fn services(&self) -> Rc<[Service]> {
        let service = |window: &Window<Box<dyn Program>>| {
            let name = window.content.service()?;
            let peer = peer(window);

            Some(Service { name, peer })
        };
        let windows = self.windows.by_age().into_iter();

        windows.filter_map(service).collect()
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
            Some(Peer::DESKTOP)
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
                // Nobody has to tell the desktop anything, and it calls nobody.
                if let Letter::Call(call) = letter {
                    self.serve(&call, shell);
                }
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

    /// Answers a call to the desktop, unless it did before.
    fn answer(&mut self, id: CallId, handled: Handled) {
        if let Some(data) = handled.into_result() {
            self.mail.respond(service::DESKTOP, Response { id, data });
        }
    }

    /// Does what a window wants from the desktop itself, see [`retroui_app::shell`].
    fn serve(&mut self, call: &Invocation, shell: &mut Shell) {
        let handled = match Wish::new(call) {
            Some(Wish::Programs(first)) => shell::PROGRAMS.answer(&self.page(first)),
            Some(Wish::Run(number)) => self.run_for(call, number, shell),
            Some(Wish::Manage(wish)) if self.is_trusted(&call.from) => {
                self.manage(wish, call, shell)
            }
            Some(Wish::Manage(_)) => refuse("Only the desktop may do that."),
            None => Handled::Unknown,
        };

        self.answer(call.id, handled);
    }

    /// Some of the programs, beginning with this number.
    fn page(&self, first: u32) -> Vec<shell::Program> {
        let programs = (0..).zip(&self.programs);
        let describe = |(id, (group, entry)): (u32, &(&str, Entry))| shell::Program {
            id,
            group: (*group).into(),
            name: entry.name.to_string(),
            icon: entry.icon.clone(),
        };

        programs
            .skip_while(|(id, _)| *id < first)
            .take(PAGE)
            .map(describe)
            .collect()
    }

    /// Does something with the windows of other programs or the session.
    fn manage(&mut self, wish: Manage, call: &Invocation, shell: &mut Shell) -> Handled {
        match wish {
            Manage::Windows(known) => {
                self.watchers.push(Watcher {
                    window: call.from.window,
                    id: call.id,
                    known,
                });
                Handled::Later
            }
            Manage::SwitchTo(to) => {
                self.with_window(&to, shell::SWITCH_TO, shell, Command::SwitchTo)
            }
            Manage::End(to) => {
                let before = self.workers.len();
                self.workers
                    .retain(|worker| worker.peer().window != to.window);

                if self.workers.len() < before {
                    shell::END.answer(&())
                } else {
                    self.with_window(&to, shell::END, shell, Command::End)
                }
            }
            Manage::Cascade => {
                shell.send(Command::Cascade);
                shell::CASCADE.answer(&())
            }
            Manage::Tile => {
                shell.send(Command::Tile);
                shell::TILE.answer(&())
            }
            Manage::Exit => {
                shell.send(Command::Exit);
                shell::EXIT.answer(&())
            }
            Manage::Make(make) => self.make(make, call.id),
        }
    }

    /// Sends a command about a window if that is still there.
    fn with_window(
        &self,
        to: &Peer,
        method: Method<Peer, ()>,
        shell: &mut Shell,
        command: fn(WindowId) -> Command,
    ) -> Handled {
        let Some(window) = self.window(to.window) else {
            return refuse("The window is gone.");
        };
        shell.send(command(window.id()));

        method.answer(&())
    }

    /// Answers those who wait for a change of the list of windows, if there is one.
    fn answer_watchers(&mut self) {
        let mut watchers = std::mem::take(&mut self.watchers);
        watchers.retain(|watcher| self.window(watcher.window).is_some());

        if !watchers.is_empty() {
            let tasks = self.tasks();
            watchers.retain(|watcher| {
                let others = tasks
                    .iter()
                    .filter(|task| task.peer.window != watcher.window);
                let list: Vec<_> = others.cloned().collect();
                let is_known = list == watcher.known;
                if !is_known {
                    self.answer(watcher.id, shell::WINDOWS.answer(&list));
                }

                is_known
            });
        }

        self.watchers = watchers;
    }

    /// Whether a window may do everything without asking. The name of a module does not count, as
    /// anyone can call a file like that.
    fn is_trusted(&self, peer: &Peer) -> bool {
        peer.module.is_none() || peer.window == self.program_manager.number()
    }

    /// Runs a program for another one, after asking the user if that is a module.
    fn run_for(&self, call: &Invocation, number: u32, shell: &mut Shell) -> Handled {
        let index = usize::try_from(number).ok();
        let Some((_, entry)) = index.and_then(|index| self.programs.get(index)) else {
            return refuse("There is no such program.");
        };
        let run = Run {
            from: call.from.clone(),
            id: call.id,
            entry: entry.clone(),
        };

        if self.is_trusted(&run.from) {
            shell.send(Command::Decide(run, true));
            return Handled::Later;
        }

        let module = run.from.module.as_ref();
        if module.is_some_and(|module| self.refused.contains(module)) {
            return refuse(NOT_ALLOWED);
        }

        let is_asking = self.windows.by_age().iter().any(|window| {
            window.content.module().is_none() && window.content.title() == service::TITLE
        });
        if is_asking {
            return refuse("There is another question at the moment.");
        }
        shell.send(Command::Launch(Box::new(Question::new(run))));

        Handled::Later
    }

    /// Runs a program for another one if that is `allowed`.
    fn decide(&mut self, Run { from, id, entry }: Run, allowed: bool) {
        if allowed {
            self.start(&entry.start, Some(id));
        } else {
            self.refused.extend(from.module);
            self.answer(id, refuse(NOT_ALLOWED));
        }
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
                    peer: peer(window),
                    title: window.content.title(),
                    owner: None,
                };

                std::iter::once(task).chain(self.worker_tasks(window))
            })
            .collect()
    }

    /// The workers of a window and its dialogs.
    fn worker_tasks(&self, window: &Window<Box<dyn Program>>) -> Vec<Task> {
        let mut tasks = Vec::new();
        let mut next = Some(window);

        while let Some(window) = next {
            let owner = peer(window);
            let workers = self.workers.iter();
            for worker in workers.filter(|worker| worker.owner() == owner.window) {
                let state = if worker.is_busy() { " (busy)" } else { "" };
                tasks.push(Task {
                    peer: worker.peer().clone(),
                    title: format!("    Worker {}{state}", tasks.len() + 1),
                    owner: Some(owner.clone()),
                });
            }

            let dialog = self.windows.dialog_of(window.id());
            next = dialog.and_then(|dialog| self.windows.get(dialog));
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
            Command::Launch(program) => {
                self.launch(program);
            }
            Command::Ask { owner, dialog } => {
                self.windows.switch_to(owner);
                if self.windows.dialog_of(owner).is_none() {
                    self.open(dialog, Some(owner));
                }
            }
            Command::Post(to, message) => self.post(to, message),
            Command::Call(to, call) => self.call(to, call),
            Command::Respond(from, response) => self.mail.respond(from.number(), response),
            Command::Decide(run, allowed) => self.decide(run, allowed),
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
            Command::ShowTaskList => {
                let module = Ok(bundle::TASK_LIST.into());
                self.launch_module("taskman.wasm", Origin::Bundle, module, None);
            }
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
    fn launch(&mut self, program: Box<dyn Program>) -> WindowId {
        let title = program.title();
        let open = self.windows.by_age().into_iter().find(|window| {
            // A module could take the title of a message to keep it away.
            program.layout().border == Border::Dialog
                && window.content.title() == title
                && window.content.module() == program.module()
        });

        if let Some(id) = open.map(Window::id) {
            self.windows.switch_to(id);
            id
        } else {
            self.open(program, None)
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

/// Why a program does not run another one.
const NOT_ALLOWED: &str = "You have not allowed that.";

/// The answer to a call that the desktop does not carry out.
fn refuse(reason: &str) -> Handled {
    Handled::Refused(reason.into())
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
    /// Who makes a program out of it, and what is to be added.
    made: Option<(CallId, Vec<u8>)>,
}

/// Adds data to a module and keeps the result, which is returned.
fn keep(file: &str, module: &[u8], resource: &[u8]) -> Result<Vec<u8>, String> {
    let module = attach(module, resource);
    storage::save_application(file, &module, loader::has_resource)?;

    Ok(module)
}

/// Where modules arrive. Browsers read files in the background.
type Inbox = Rc<RefCell<Vec<Arrival>>>;

/// Reads the files that were just dropped on the desktop into `inbox`.
fn read_dropped(ui: &Ui, inbox: &Inbox) {
    let arrival = |file, bytes| Arrival {
        file,
        origin: Origin::User,
        bytes,
        made: None,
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
    use std::{
        thread,
        time::{Duration, Instant},
    };

    use eframe::egui::vec2;
    use retroui_app::{
        Application, CallId, Handled, Image, Layout, Method, Response, System, Topic, Ui,
    };

    use super::*;
    use crate::calls::MAX_OPEN;

    /// What a window got, for the test to look at.
    type Log = Rc<RefCell<Vec<String>>>;
    /// The answers that a window got.
    type Responses = Rc<RefCell<Vec<Response>>>;

    /// Answers with the same text, or never if that is empty.
    const ECHO: Method<String, String> = Method::new("test:echo/echo#echo");

    /// Writes down all messages, and answers each of them with the same topic.
    struct Echo(Log, Responses);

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
            self.1.borrow_mut().push(response);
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
        /// The answers that the first window got.
        responses: Responses,
        /// The windows.
        windows: [WindowId; 2],
    }

    impl Fixture {
        /// Opens two windows.
        fn new() -> Self {
            let mut desktop = Desktop::new();
            let logs = [Log::default(), Log::default()];
            let responses = Responses::default();
            let windows = logs.clone().map(|log| {
                let program = Hosted::new(Box::new(Echo(log, responses.clone())));
                desktop.open(Box::new(program), None)
            });

            Self {
                desktop,
                logs,
                responses,
                windows,
            }
        }

        /// What happens in a frame besides drawing, after the commands.
        fn step(&mut self, commands: Vec<Command>) {
            let mut shell = Shell {
                window: self.desktop.program_manager,
                active: true,
                services: self.desktop.services(),
                commands,
            };
            self.desktop.execute_all(&mut shell);
            self.desktop.deliver(&mut shell);
            self.desktop.execute_all(&mut shell);
            self.desktop.answer_watchers();
        }

        /// Sends a message from the first window.
        fn post(&mut self, to: u64, topic: Topic, text: &str) {
            let message = Message {
                from: Peer {
                    window: self.windows[0].number(),
                    module: None,
                },
                topic,
                data: text.into(),
            };
            self.step(vec![Command::Post(to, message)]);
        }

        /// Calls a method from the first window.
        fn call<A: serde::Serialize, R>(&mut self, to: u64, method: Method<A, R>, arguments: &A) {
            self.call_as(None, to, method, arguments);
        }

        /// The same, while the window may pretend to be a module.
        fn call_as<A: serde::Serialize, R>(
            &mut self,
            module: Option<&str>,
            to: u64,
            method: Method<A, R>,
            arguments: &A,
        ) {
            let call = self.command(module, to, method, arguments);

            self.step(vec![call]);
        }

        /// The command for such a call.
        fn command<A: serde::Serialize, R>(
            &self,
            module: Option<&str>,
            to: u64,
            method: Method<A, R>,
            arguments: &A,
        ) -> Command {
            let call = Invocation {
                from: Peer {
                    window: self.windows[0].number(),
                    module: module.map(String::from),
                },
                id: CallId(WindowId::next().number()),
                method: method.name().into(),
                data: postcard::to_stdvec(arguments).expect("it can be encoded"),
            };

            Command::Call(to, call)
        }

        /// The answers to the first window since the last time, after another frame.
        fn responses(&mut self) -> Vec<Response> {
            self.step(Vec::new());

            self.responses.take()
        }

        /// The number of a program.
        fn program(&self, name: &str) -> u32 {
            let mut programs = (0..).zip(&self.desktop.programs);
            let found = programs.find(|(_, (_, entry))| entry.name == name);

            found.expect("it comes with retroui").0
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
        fixture.post(second.number(), Topic(1), "1");
        assert_eq!(*fixture.logs[1].borrow(), ["start", "Topic(1) 1 2"]);
        assert_eq!(*fixture.logs[0].borrow(), ["start"]);

        fixture.step(Vec::new());
        fixture.step(Vec::new());
        assert_eq!(fixture.logs[0].borrow().len(), 2);
        assert_eq!(fixture.logs[1].borrow().len(), 3);

        fixture.step(vec![Command::Dismiss(second)]);
        let gone = format!("gone {}", second.number());
        assert_eq!(fixture.logs[0].borrow().last(), Some(&gone));
        fixture.step(vec![Command::Dismiss(first)]);
    }

    /// The first call gets its answer in the next frame, the others fail: one with a wrong type, one
    /// to a window that is not there, and one to a window that closes.
    #[test]
    fn calls_are_answered() {
        let mut fixture = Fixture::new();
        let second = fixture.windows[1];
        let results = |fixture: &mut Fixture| -> Vec<_> {
            let responses = fixture.responses().into_iter();
            responses.map(|response| response.result(ECHO)).collect()
        };

        fixture.call(second.number(), ECHO, &"hello".into());
        fixture.call(second.number(), Method::<u8, u8>::new(ECHO.name()), &200);
        fixture.call(1 << 40, ECHO, &"nobody".into());
        fixture.call(second.number(), ECHO, &String::new());
        assert_eq!(
            results(&mut fixture),
            [
                Ok("hello".into()),
                Err(CallError::Unknown),
                Err(CallError::Gone)
            ]
        );

        fixture.step(vec![Command::Dismiss(second)]);
        assert_eq!(results(&mut fixture), [Err(CallError::Gone)]);
        assert_eq!(results(&mut fixture), []);
    }

    /// Messages to windows that do not exist leave nothing behind. Otherwise a program could answer
    /// each notice about a closed window with many more of them.
    #[test]
    fn unknown_receivers() {
        let mut fixture = Fixture::new();
        for number in 0..16 {
            fixture.post(1 << 40 | number, Topic(1), "");
        }
        fixture.step(Vec::new());

        assert!(fixture.desktop.mail.is_empty());
        assert_eq!(*fixture.logs[0].borrow(), ["start"]);
    }

    /// Programs of retroui may run others, and get their windows. Unknown numbers are refused.
    #[test]
    fn programs_run_others() {
        let mut fixture = Fixture::new();
        fixture.call(service::DESKTOP, shell::PROGRAMS, &0);
        let programs = fixture.responses()[0].result(shell::PROGRAMS);
        let programs = programs.expect("everyone may ask");
        assert_eq!(programs.len(), fixture.desktop.programs.len());

        let clock = programs.iter().find(|program| program.name == "Clock");
        let clock = clock.expect("it comes with retroui");
        assert_eq!(clock.group, "Accessories");
        fixture.call(service::DESKTOP, shell::RUN, &clock.id);
        let window = fixture.responses()[0].result(shell::RUN);
        let window = window.expect("it can run").window;
        let window = fixture.desktop.window(window).expect("it is open");
        assert_eq!(window.content.icon(), clock.icon);

        fixture.call(service::DESKTOP, shell::RUN, &1000);
        let refused = fixture.responses()[0].result(shell::RUN);
        assert!(matches!(refused, Err(CallError::Refused(_))));
        fixture.call(service::DESKTOP, shell::PROGRAMS, &1000);
        let rest = fixture.responses()[0].result(shell::PROGRAMS);
        assert_eq!(rest, Ok(Vec::new()));
    }

    /// However long the names of programs are, a page of them fits into an answer.
    #[test]
    fn pages_of_programs_fit() {
        let mut fixture = Fixture::new();
        let mut program = fixture.desktop.programs.remove(0);
        program.1.name = "😀".repeat(200).into();
        fixture.desktop.programs = vec![program; PAGE + 3];

        for (first, count) in [(0, PAGE), (32, 3), (35, 0)] {
            fixture.call(service::DESKTOP, shell::PROGRAMS, &first);
            let page = fixture.responses()[0].result(shell::PROGRAMS);
            assert_eq!(page.map(|page| page.len()), Ok(count));
        }
    }

    /// The shell may do everything. A file with the same name may not.
    #[test]
    fn only_the_shell_is_trusted() {
        let mut fixture = Fixture::new();
        let [clock, calculator] = ["Clock", "Calculator"].map(|name| fixture.program(name));
        let progman = Some("progman");
        fixture.call_as(progman, service::DESKTOP, shell::EXIT, &());
        fixture.call_as(progman, service::DESKTOP, shell::WINDOWS, &Vec::new());
        let refused = fixture.responses();
        assert_eq!(refused.len(), 2);
        for response in refused {
            assert!(matches!(response.data, Err(CallError::Refused(_))));
        }
        assert!(fixture.desktop.ending.is_none());
        fixture.call_as(progman, service::DESKTOP, shell::RUN, &clock);
        assert_eq!(fixture.count(service::TITLE), 1);

        fixture.windows[0] = fixture.desktop.program_manager;
        fixture.call_as(progman, service::DESKTOP, shell::RUN, &calculator);
        assert_eq!(fixture.count("Calculator"), 1);
        fixture.call_as(progman, service::DESKTOP, shell::EXIT, &());
        assert!(fixture.desktop.ending.is_some());
    }

    /// Programs of the desktop can make new ones, which never take the place of any other.
    #[test]
    fn programs_are_made() {
        let mut fixture = Fixture::new();
        storage::install("mine.wasm", crate::bundle::TASK_LIST);
        let program = |name: &str| NewProgram {
            name: name.into(),
            resource: b"nonsense".into(),
        };

        // The runtime says that the program is damaged, but it is one.
        for _ in 0..2 {
            fixture.call(service::DESKTOP, shell::MAKE, &program("New"));
            fixture.step(Vec::new());
            let made = fixture.responses()[0].result(shell::MAKE).unwrap();
            assert_eq!(made.module.as_deref(), Some("New"));
        }
        assert_eq!(fixture.count("Visual Basic Runtime"), 2);
        let saved = storage::read_application("New.wasm").unwrap();
        assert!(loader::has_resource(&saved));

        for name in ["mine", "SOL", "winbas.wasm", "basrun", "progman", "a/b", ""] {
            fixture.call(service::DESKTOP, shell::MAKE, &program(name));
            fixture.step(Vec::new());
            let refused = fixture.responses()[0].result(shell::MAKE);
            assert!(matches!(refused, Err(CallError::Refused(_))), "{name}");
        }
        assert_eq!(storage::applications(), ["mine.wasm", "New.wasm"]);
        let mine = storage::read_application("mine.wasm").unwrap();
        assert_eq!(mine, crate::bundle::TASK_LIST);

        fixture.call_as(Some("winbas"), service::DESKTOP, shell::MAKE, &program("x"));
        let refused = fixture.responses()[0].result(shell::MAKE);
        assert!(matches!(refused, Err(CallError::Refused(_))));
        assert!(storage::read_application("x.wasm").is_err());
    }

    /// A trusted window gets the list of the others, and again as soon as that changes. It can close
    /// and arrange them.
    #[test]
    fn windows_can_be_managed() {
        let mut fixture = Fixture::new();
        let second = fixture.windows[1];
        let list = |fixture: &mut Fixture| {
            let responses = fixture.responses();
            let [response] = &responses[..] else {
                panic!("{responses:?}");
            };
            response.result(shell::WINDOWS).expect("it may ask")
        };
        let titles =
            |tasks: &[Task]| -> Vec<_> { tasks.iter().map(|task| task.title.clone()).collect() };

        fixture.call(service::DESKTOP, shell::WINDOWS, &Vec::new());
        let tasks = list(&mut fixture);
        assert_eq!(titles(&tasks), ["Program Manager", "Echo"]);
        assert_eq!(tasks[1].peer.window, second.number());

        fixture.call(service::DESKTOP, shell::WINDOWS, &tasks);
        assert_eq!(fixture.responses(), []);
        fixture.step(vec![Command::Dismiss(second)]);
        assert_eq!(titles(&list(&mut fixture)), ["Program Manager"]);

        for _ in 0..2 {
            fixture.call(service::DESKTOP, shell::SWITCH_TO, &tasks[0].peer);
        }
        let active = fixture.desktop.windows.active().map(Window::id);
        assert_eq!(active, Some(fixture.desktop.program_manager));
        fixture.call(service::DESKTOP, shell::END, &tasks[1].peer);
        let results: Vec<_> = fixture.responses().into_iter().map(|r| r.data).collect();
        assert!(matches!(
            &results[..],
            [Ok(_), Ok(_), Err(CallError::Refused(_))]
        ));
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
        let calculator = fixture.program("Calculator");
        fixture.call(service::DESKTOP, shell::RUN, &calculator);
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
            fixture.desktop.start(&entry.start, None);
            fixture.step(Vec::new());

            let windows = fixture.desktop.windows.by_age();
            assert_eq!(windows.len(), before + 1, "{}", entry.name);
            let window = windows.last().expect("it was opened");
            assert_eq!(window.content.icon(), entry.icon, "{}", entry.name);
            assert_eq!(window.content.module(), None, "{}", entry.name);
        }

        let missing = Entry {
            name: "Missing".into(),
            icon: program_manager::GROUP,
            start: Start::Bundled("missing.wasm"),
        };
        fixture.desktop.programs.push(("Games", missing));
        let number = fixture.program("Missing");
        fixture.call(service::DESKTOP, shell::RUN, &number);
        assert_eq!(fixture.count("Application Error - MISSING.WASM"), 1);
        let refused = fixture.responses()[0].result(shell::RUN);
        assert!(matches!(refused, Err(CallError::Refused(_))));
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
        assert_eq!(*fixture.logs[0].borrow(), ["start".into(), gone(last)]);

        fixture.step(vec![kill(second)]);
        assert_eq!(fixture.desktop.workers.len(), MAX_WORKERS);
        let results = |fixture: &mut Fixture| -> Vec<_> {
            let responses = fixture.responses().into_iter();
            responses.map(|response| response.data).collect()
        };
        fixture.windows.swap(0, 1);
        fixture.call(1 << 40, ECHO, &"foreign".into());
        fixture.windows.swap(0, 1);
        assert_eq!(results(&mut fixture), [Err(CallError::Gone)]);

        let call = fixture.command(None, 1 << 40, ECHO, &"late".into());
        fixture.step(vec![call, kill(first)]);
        assert_eq!(results(&mut fixture), [Err(CallError::Gone)]);
        assert_eq!(fixture.desktop.workers.len(), MAX_WORKERS - 1);
        assert_eq!(
            *fixture.logs[0].borrow(),
            ["start".into(), gone(last), gone(0)]
        );

        fixture.step(vec![Command::Dismiss(second)]);
        assert_eq!(fixture.desktop.workers.len(), MAX_WORKERS - 1);
        fixture.step(vec![Command::Dismiss(first)]);
        assert_eq!(fixture.desktop.workers.len(), 0);
    }

    /// Calls of a worker fail if it crashes or has too much to do, so that nobody waits forever.
    #[test]
    fn workers_fail_calls() {
        let endless = loader::tests::worker("(loop $again (br $again))", Vec::new());

        for (code, calls, error) in [
            (b"MZ".to_vec(), 1, CallError::Gone),
            (endless, MAX_OPEN, CallError::Busy),
        ] {
            let mut fixture = Fixture::new();
            let [owner, peer] = [fixture.windows[0].number(), 1 << 40].map(|window| Peer {
                window,
                module: None,
            });
            let fork = Command::Fork(Fork {
                owner,
                peer,
                origin: Origin::Bundle,
                code: code.into(),
            });
            let call = |_| fixture.command(None, 1 << 40, ECHO, &String::new());
            let calls: Vec<_> = (0..calls).map(call).collect();
            fixture.step(vec![fork]);
            // This keeps the endless one busy, so that there is no room for the last call.
            fixture.post(1 << 40, Topic(0), "");
            fixture.step(calls);

            let start = Instant::now();
            let mut responses = fixture.responses();
            while responses.is_empty() {
                assert!(start.elapsed() < Duration::from_secs(60), "{error}");
                thread::sleep(Duration::from_millis(5));
                responses = fixture.responses();
            }
            assert!(responses.iter().all(|r| r.data == Err(error.clone())));
        }
    }

    /// The user decides about modules, and is not asked again after refusing.
    #[test]
    fn shell_asks_about_modules() {
        let mut fixture = Fixture::new();
        let [calculator, notepad] = ["Calculator", "Notepad"].map(|name| fixture.program(name));
        let evil = Some("evil");
        fixture.call_as(evil, service::DESKTOP, shell::RUN, &calculator);
        fixture.call_as(evil, service::DESKTOP, shell::RUN, &notepad);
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
        fixture.call_as(evil, service::DESKTOP, shell::RUN, &calculator);
        assert_eq!(fixture.count(service::TITLE), 0);
        assert_eq!(fixture.count("Calculator"), 0);

        let results: Vec<_> = fixture.responses().into_iter().map(|r| r.data).collect();
        let refused = |reason: &str| Err(CallError::Refused(reason.into()));
        assert_eq!(
            results,
            [
                refused("There is another question at the moment."),
                refused(NOT_ALLOWED),
                refused(NOT_ALLOWED)
            ]
        );
    }
}
