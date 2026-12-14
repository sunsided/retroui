//! Runs programs from WebAssembly files.
//!
//! A module cannot do anything but compute and send requests, see [`abi`](retroui_app::abi). It
//! is not trusted:
//!
//! - Memory and computing time are limited, so a module cannot block the desktop.
//! - Every number in a request is checked before egui sees it.
//! - It can only touch files that are named like itself or that the user has chosen. That is why
//!   the dialog for files runs outside of the module.
//!
//! A module can also have workers, see [`worker`], which only compute.
//!
//! When a module breaks a rule or crashes, all its windows close, and a message tells why.
//!
//! ```mermaid
//! flowchart LR
//!     desktop --> loaded["Loaded: one per window"]
//!     loaded -->|shared| instance["Instance: the module"]
//!     instance -->|Call| module[("guest memory")]
//!     module -->|Request| guard["State::answer: checks"]
//!     guard --> host["EguiHost"]
//! ```

mod check;
pub mod worker;

use std::{cell::RefCell, collections::BTreeMap, rc::Rc, sync::Arc};

use eframe::egui;
use retroui_app::{
    CallId, Closing, Host as _, Image, Invocation, Layout, MAX_EFFECTS, Message, Peer, Reply,
    Response, System,
    abi::{Call, Effect, OLDEST, Outcome, RESOURCE, VERSION, Window},
    dialogs::{FileDialog, MessageBox},
    files::file_name,
    request::{Answer, Request},
};
use retroui_wm::WindowId;
use wasmi::{
    Caller, Config, Engine, Linker, Memory, Module, Store, StoreLimits, StoreLimitsBuilder,
    TrapCode, TypedFunc, TypedResumableCall,
};

use crate::{
    host::EguiHost,
    hosted::Hosted,
    program::{Command, Program, Shell},
    storage,
};

use worker::{Fork, MAX_WORKERS};

/// How much a module may compute per call, roughly in instructions. The largest field of Minesweeper
/// takes a tenth of it per frame.
const FUEL: u64 = 100_000_000;
/// How much smaller the limit is for a message, as many of them can arrive in one frame.
const MESSAGE_SHARE: u64 = 16;
/// How much a program that comes with retroui may compute. That ends endless loops, but not honest
/// work on a large picture, which would be lost.
const BUNDLE_FUEL: u64 = 100 * FUEL;
/// The same for their memory, in bytes.
const BUNDLE_MEMORY: usize = 8 * MEMORY;
/// What a request costs in addition, as the desktop works for the module then.
const REQUEST_FUEL: u64 = 1000;
/// The same for each byte of a request.
const BYTE_FUEL: u64 = 64;
/// How much room the files of a module of the user may take together, in bytes.
const MAX_FILES: usize = 1 << 20;
/// What each of them takes at least, so that there cannot be too many.
const FILE_SIZE: usize = 4 << 10;
/// Most data that can be added to a module, in bytes. More is ignored.
const MAX_RESOURCE: usize = 1 << 20;
/// Most windows of a module, with its dialogs.
const MAX_WINDOWS: usize = 32;
/// How much memory a module may use, in bytes.
const MEMORY: usize = 64 << 20;

/// Who has provided a module, which decides how far it is trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// It comes with retroui. It counts as a part of that, with limits that only catch mistakes.
    Bundle,
    /// It is a file of the user, and may come from anywhere.
    User,
}

impl Origin {
    /// How much the module may compute per call.
    const fn fuel(self) -> u64 {
        match self {
            Self::Bundle => BUNDLE_FUEL,
            Self::User => FUEL,
        }
    }

    /// How much memory the module may use, in bytes.
    const fn memory(self) -> usize {
        match self {
            Self::Bundle => BUNDLE_MEMORY,
            Self::User => MEMORY,
        }
    }
}

/// What belongs to a module while it runs.
struct State {
    /// Carries out the requests.
    host: EguiHost,
    /// Limits the memory.
    limits: StoreLimits,
    /// Who has provided it.
    origin: Origin,
    /// The data that was added to the module.
    resource: Option<Vec<u8>>,
    /// The contents of the file, for workers.
    code: Arc<[u8]>,
    /// Whether this is a worker. Its requests are not answered.
    is_worker: bool,
    /// The workers it wants to have since the last call. `None` until it has a window.
    forks: Option<Vec<Peer>>,
    /// Name of the module without extension, which its files share.
    name: String,
    /// The files that the user has chosen.
    chosen: Vec<String>,
    /// The windows by the numbers of their programs, as soon as they were used.
    windows: BTreeMap<u32, WindowId>,
    /// The encoded answer that the module has not fetched yet.
    answer: Vec<u8>,
}

impl State {
    /// Whether the module may use a file.
    fn may_use(&self, file: &str) -> bool {
        let is_valid = file
            .rsplit_once('.')
            .is_some_and(|(_, extension)| file_name(file, extension).as_deref() == Some(file));

        is_valid && (self.is_own(file) || self.chosen.iter().any(|chosen| chosen == file))
    }

    /// Whether a file is named like the module.
    fn is_own(&self, file: &str) -> bool {
        file.split_at_checked(self.name.len())
            .is_some_and(|(stem, rest)| {
                stem.eq_ignore_ascii_case(&self.name) && rest.starts_with('.')
            })
    }

    /// Whether the module may write a file of `size` bytes. What the user has chosen may always be
    /// saved, but nobody knows about the other files.
    fn has_room(&self, file: &str, size: usize) -> Result<bool, String> {
        if self.origin == Origin::Bundle || self.chosen.iter().any(|chosen| chosen == file) {
            return Ok(true);
        }

        let others = storage::size(|name| self.is_own(name) && name != file, FILE_SIZE)?;

        Ok(others.saturating_add(size.max(FILE_SIZE)) <= MAX_FILES)
    }

    /// The name of the module, if it is not trusted.
    fn module(&self) -> Option<String> {
        (self.origin == Origin::User).then(|| self.name.clone())
    }

    /// Reserves a number for a worker, which starts after the call.
    fn fork(&mut self) -> Answer {
        let peer = Peer {
            window: WindowId::next().number(),
            module: self.module(),
        };

        match &mut self.forks {
            Some(forks) if forks.len() < MAX_WORKERS => {
                forks.push(peer.clone());
                Answer::Peers(vec![peer])
            }
            _ => Answer::Done,
        }
    }

    /// Carries out a request if that is allowed.
    fn answer(&mut self, request: Request<'_>) -> Answer {
        let denied = || "This program may not use that file.".into();

        match request {
            Request::ReadFile(name) if !self.may_use(name) => Answer::File(Err(denied())),
            Request::WriteFile { name, .. } | Request::RemoveFile(name) if !self.may_use(name) => {
                Answer::Written(Err(denied()))
            }
            Request::WriteFile { name, text } => match self.has_room(name, text.len()) {
                Ok(true) => self.host.call(request),
                Ok(false) => Answer::Written(Err("Its files take too much room.".into())),
                Err(problem) => Answer::Written(Err(problem)),
            },
            Request::Fork => self.fork(),
            Request::Resource => Answer::Resource(self.resource.clone()),
            Request::ListFiles(_) => match self.host.call(request) {
                Answer::Files(Ok(mut files)) => {
                    files.retain(|file| self.may_use(file));
                    Answer::Files(Ok(files))
                }
                answer => answer,
            },
            request if check::is_valid(&request) => self.host.call(request),
            _ => Answer::Done,
        }
    }
}

/// A module in memory, with all its windows.
struct Instance {
    /// Memory and state of the module.
    store: Store<State>,
    /// The memory alone.
    memory: Memory,
    /// See [`abi`](retroui_app::abi).
    buffer: TypedFunc<u32, u32>,
    /// See [`abi`](retroui_app::abi).
    handle: TypedFunc<(), u64>,
    /// Whether the module has crashed. It is never called again then.
    crashed: bool,
}

impl Instance {
    /// Prepares a module, which may be a worker.
    fn new(
        name: &str,
        origin: Origin,
        code: Arc<[u8]>,
        is_worker: bool,
    ) -> Result<Self, wasmi::Error> {
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, &code)?;

        let limits = StoreLimitsBuilder::new()
            .memory_size(origin.memory())
            .table_elements(100_000)
            .memories(1)
            .build();
        let state = State {
            host: EguiHost::default(),
            limits,
            origin,
            resource: module
                .custom_sections()
                .find(|section| section.name() == RESOURCE)
                .map(|section| section.data().to_vec())
                .filter(|data| data.len() <= MAX_RESOURCE),
            code,
            is_worker,
            forks: None,
            name: name.into(),
            chosen: Vec::new(),
            windows: BTreeMap::new(),
            answer: Vec::new(),
        };
        let mut store = Store::new(&engine, state);
        store.limiter(|state| &mut state.limits);
        store.set_fuel(origin.fuel())?;

        let mut linker = Linker::new(&engine);
        linker.func_wrap("retroui", "request", request)?;
        linker.func_wrap("retroui", "answer", answer)?;
        let instance = linker.instantiate_and_start(&mut store, &module)?;

        let version = instance.get_typed_func::<(), u32>(&store, "retroui_version")?;
        let version = version.call(&mut store, ())?;
        if !(OLDEST..=VERSION).contains(&version) {
            return Err(wasmi::Error::new(format!(
                "it was made for version {version} of the interface, not {VERSION}"
            )));
        }

        Ok(Self {
            memory: instance
                .get_memory(&store, "memory")
                .ok_or_else(|| wasmi::Error::new("it has no memory"))?,
            buffer: instance.get_typed_func(&store, "retroui_buffer")?,
            handle: instance.get_typed_func(&store, "retroui_handle")?,
            store,
            crashed: false,
        })
    }

    /// Lets the module do something. Fails if it crashes or sends nonsense.
    fn call(&mut self, call: &Call) -> Result<Outcome, wasmi::Error> {
        let invalid = |_| wasmi::Error::new("it sent an invalid message");
        let limit = self.store.data().origin.fuel();
        let fuel = match call {
            Call::Message(..) | Call::Invoke(..) | Call::Response(..) | Call::Disconnect(..) => {
                limit / MESSAGE_SHARE
            }
            _ => limit,
        };
        let call = postcard::to_stdvec(call).map_err(invalid)?;
        let outcome = self.run(&call, fuel, || false)?;

        postcard::from_bytes(outcome).map_err(invalid)
    }

    /// Carries out an encoded call and returns the encoded outcome. Whenever the module has used up
    /// its `fuel`, `go_on` decides whether it gets the same amount again.
    fn run(
        &mut self,
        call: &[u8],
        fuel: u64,
        go_on: impl Fn() -> bool,
    ) -> Result<&[u8], wasmi::Error> {
        let length = u32::try_from(call.len()).expect("calls are small");

        self.store.set_fuel(fuel)?;
        let address = self.buffer.call(&mut self.store, length)?;
        let address = usize::try_from(address).expect("at least 32 bits");
        self.memory.write(&mut self.store, address, call)?;

        let mut progress = self.handle.call_resumable(&mut self.store, ())?;
        let place = loop {
            progress = match progress {
                TypedResumableCall::Finished(place) => break place,
                TypedResumableCall::HostTrap(trap) => {
                    return Err(copy(trap.host_error()));
                }
                TypedResumableCall::OutOfFuel(pause) if go_on() => {
                    self.store.set_fuel(fuel.max(pause.required_fuel()))?;
                    pause.resume(&mut self.store)?
                }
                TypedResumableCall::OutOfFuel(_) => return Err(TrapCode::OutOfFuel.into()),
            };
        };
        let [address, length] = [place >> 32, place & u64::from(u32::MAX)]
            .map(|half| usize::try_from(half).expect("at least 32 bits"));

        self.memory
            .data(&self.store)
            .get(address..)
            .and_then(|rest| rest.get(..length))
            .ok_or_else(|| wasmi::Error::new("it sent an invalid message"))
    }
}

/// Carries out a request of a module. Returns the length of the answer, or zero if that is
/// [`Answer::Done`].
fn request(mut caller: Caller<'_, State>, address: u32, length: u32) -> Result<u32, wasmi::Error> {
    if caller.data().is_worker {
        return Ok(0);
    }

    charge(&mut caller, REQUEST_FUEL + BYTE_FUEL * u64::from(length))?;

    let [address, length] =
        [address, length].map(|number| usize::try_from(number).expect("at least 32 bits"));
    let fuel = caller.get_fuel()?;
    let memory = memory(&caller)?;
    let (data, state) = memory.data_and_store_mut(&mut caller);
    let request = data
        .get(address..)
        .and_then(|rest| rest.get(..length))
        .and_then(|bytes| postcard::from_bytes(bytes).ok())
        .ok_or_else(|| wasmi::Error::new("it sent an invalid message"))?;

    let left = fuel
        .checked_sub(check::fuel(&request))
        .ok_or(TrapCode::OutOfFuel)?;
    let answer = state.answer(request);
    let too_large = |_| wasmi::Error::new("it asked for too much");
    state.answer = match answer {
        Answer::Done => Vec::new(),
        answer => postcard::to_stdvec(&answer).map_err(too_large)?,
    };

    let length = u32::try_from(state.answer.len());
    caller.set_fuel(left)?;

    length.map_err(|_| wasmi::Error::new("it asked for too much"))
}

/// Takes fuel away from a module for what the desktop does for it.
fn charge(caller: &mut Caller<'_, State>, cost: u64) -> Result<(), wasmi::Error> {
    let left = caller.get_fuel()?.checked_sub(cost);

    caller.set_fuel(left.ok_or(TrapCode::OutOfFuel)?)
}

/// Copies the last answer into the memory of the module.
fn answer(mut caller: Caller<'_, State>, address: u32) -> Result<(), wasmi::Error> {
    let answer = std::mem::take(&mut caller.data_mut().answer);
    let address = usize::try_from(address).expect("at least 32 bits");
    memory(&caller)?.write(&mut caller, address, &answer)?;

    Ok(())
}

/// The memory of the module that calls.
fn memory(caller: &Caller<'_, State>) -> Result<Memory, wasmi::Error> {
    caller
        .get_export("memory")
        .and_then(wasmi::Extern::into_memory)
        .ok_or_else(|| wasmi::Error::new("it has no memory"))
}

/// Whether something was added to a module, see [`attach`](retroui_app::abi::attach).
pub fn has_resource(bytes: &[u8]) -> bool {
    Module::new(&Engine::default(), bytes).is_ok_and(|module| {
        let mut sections = module.custom_sections();
        sections.any(|section| section.name() == RESOURCE)
    })
}

/// A window of a loaded program.
pub struct Loaded {
    /// The module, which is shared by all windows of the program.
    instance: Rc<RefCell<Instance>>,
    /// Number of the program inside of the module.
    program: u32,
    /// Number of the window, once it was used.
    window: Option<u64>,
    /// The title after the last call.
    title: String,
    /// The icon.
    icon: Image,
    /// Size and border of the window.
    layout: Layout,
    /// The service it offers.
    service: Option<String>,
}

impl Loaded {
    /// Starts a program from the contents of a file.
    ///
    /// # Errors
    /// Describes the problem if it is no program, or crashes right away.
    pub fn start(file: &str, origin: Origin, bytes: &[u8]) -> Result<Self, String> {
        let name = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
        let start = || {
            let mut instance = Instance::new(name, origin, bytes.into(), false)?;
            let outcome = instance.call(&Call::Start(None))?;
            instance.store.data_mut().forks = Some(Vec::new());

            Ok((instance, outcome))
        };
        let (instance, outcome) = start().map_err(|error| reason(&error))?;

        match outcome.effects.into_iter().next() {
            Some(Effect::Open(window)) => Ok(Self::open(Rc::new(RefCell::new(instance)), window)),
            _ => Err("It has no window.".into()),
        }
    }

    /// A window that the module wants to open.
    fn open(instance: Rc<RefCell<Instance>>, window: Window) -> Self {
        Self {
            instance,
            program: window.program,
            window: None,
            title: check::title(window.title),
            icon: check::icon(window.icon),
            layout: check::layout(window.layout),
            service: window.service.filter(|name| check::service(name)),
        }
    }

    /// Lets the module do something, and carries out what it wants. Returns its decision about
    /// closing.
    fn call(&mut self, call: &Call, shell: &mut Shell) -> Option<Closing> {
        self.window = Some(shell.window.number());
        let result = {
            let mut instance = self.instance.borrow_mut();
            if instance.crashed {
                shell.send(Command::Dismiss(shell.window));
                return None;
            }

            let state = instance.store.data_mut();
            state.windows.insert(self.program, shell.window);
            state.host.enter(shell);
            let result = instance.call(call);
            instance.crashed = result.is_err();
            result
        };

        match result {
            Ok(outcome) => {
                self.title = check::title(outcome.title);
                self.start_workers(shell);
                // The answer to a call comes in addition.
                for effect in outcome.effects.into_iter().take(1 + MAX_EFFECTS) {
                    self.carry_out(effect, shell);
                }

                outcome.closing
            }
            Err(error) => {
                let name = self.instance.borrow().store.data().name.to_uppercase();
                shell.send(Command::Dismiss(shell.window));
                shell.send(Command::Launch(Box::new(fault(&name, &reason(&error)))));

                None
            }
        }
    }

    /// Starts the workers the program has asked for, before anything is sent to them.
    fn start_workers(&self, shell: &mut Shell) {
        let mut instance = self.instance.borrow_mut();
        let state = instance.store.data_mut();
        let forks = state.forks.as_mut().map(std::mem::take);

        for peer in forks.into_iter().flatten() {
            shell.send(Command::Fork(Fork {
                owner: Peer {
                    window: shell.window.number(),
                    module: state.module(),
                },
                peer,
                origin: state.origin,
                code: state.code.clone(),
            }));
        }
    }

    /// Uses a number for a call, if this window has reserved it.
    fn may_call(&self, id: CallId) -> bool {
        let mut instance = self.instance.borrow_mut();

        instance.store.data_mut().host.calls.send(id)
    }

    /// The window of another program of this module.
    fn window_of(&self, program: u32) -> Option<WindowId> {
        let instance = self.instance.borrow();

        instance.store.data().windows.get(&program).copied()
    }

    /// Carries out what a program wants to happen to its window.
    fn carry_out(&self, effect: Effect, shell: &mut Shell) {
        match effect {
            Effect::Open(window) => shell.ask(Self::open(self.instance.clone(), window)),
            Effect::AskFile(query) => {
                let dialog = Hosted::with(|system: &mut System| FileDialog::new(query, system));
                shell.ask(dialog);
            }
            Effect::Post { to, topic, data } if check::message(&data) => {
                shell.post(self.module(), &to, topic, data);
            }
            Effect::Call {
                to,
                id,
                method,
                data,
            } if check::call(&method, &data) && self.may_call(id) => {
                shell.call(self.module(), &to, id, method, data);
            }
            Effect::Post { .. } | Effect::Call { .. } => {}
            Effect::Respond { id, data } => shell.respond(id, check::result(data)),
            // Only the dialog of the desktop may tell that the user has chosen a file.
            Effect::Reply(Reply::File(_)) => shell.reply(Reply::Dismissed),
            Effect::Reply(reply) => shell.reply(reply),
            Effect::Resize(size) => {
                let size = check::size(size);
                shell.send(Command::Resize(shell.window, size));
            }
            Effect::Minimize => shell.send(Command::Minimize(shell.window)),
            Effect::Close => shell.send(Command::Dismiss(shell.window)),
            Effect::Kill(worker) => shell.send(Command::Kill(shell.window, worker)),
            Effect::Launch(window) => {
                // Each window has a share of the module.
                let has_room = Rc::strong_count(&self.instance) < MAX_WINDOWS;
                let window = Self::open(self.instance.clone(), window);
                // Otherwise the module gets to know with `Call::Drop`.
                if has_room {
                    shell.send(Command::Launch(Box::new(window)));
                }
            }
            Effect::Dismiss(program) => {
                if let Some(window) = self.window_of(program) {
                    shell.send(Command::Dismiss(window));
                }
            }
            Effect::Raise(program) => {
                if let Some(window) = self.window_of(program) {
                    shell.send(Command::SwitchTo(window));
                }
            }
        }
    }
}

impl Drop for Loaded {
    fn drop(&mut self) {
        let mut instance = self.instance.borrow_mut();
        if let Some(window) = self.window {
            instance.store.data_mut().host.calls.forget(window);
        }
        instance.store.data_mut().windows.remove(&self.program);

        if !instance.crashed {
            instance.crashed = instance.call(&Call::Drop(self.program)).is_err();
        }
    }
}

impl Program for Loaded {
    fn title(&self) -> String {
        self.title.clone()
    }

    fn icon(&self) -> Image {
        self.icon.clone()
    }

    fn layout(&self) -> Layout {
        self.layout
    }

    fn on_start(&mut self, shell: &mut Shell) {
        self.call(&Call::Started(self.program), shell);
    }

    fn ui(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let frame = {
            let mut instance = self.instance.borrow_mut();
            instance
                .store
                .data_mut()
                .host
                .begin(ui, shell.active, self.layout.border)
        };
        self.call(&Call::Show(self.program, frame), shell);

        self.instance.borrow_mut().store.data_mut().host.end();
    }

    fn module(&self) -> Option<String> {
        self.instance.borrow().store.data().module()
    }

    fn service(&self) -> Option<String> {
        self.service.clone()
    }

    fn on_message(&mut self, message: Message, shell: &mut Shell) {
        self.call(&Call::Message(self.program, message), shell);
    }

    fn on_call(&mut self, call: Invocation, shell: &mut Shell) {
        self.call(&Call::Invoke(self.program, call), shell);
    }

    fn on_response(&mut self, response: Response, shell: &mut Shell) {
        let mut instance = self.instance.borrow_mut();
        instance.store.data_mut().host.calls.finish(response.id);
        drop(instance);

        self.call(&Call::Response(self.program, response), shell);
    }

    fn on_disconnect(&mut self, peer: Peer, shell: &mut Shell) {
        self.call(&Call::Disconnect(self.program, peer), shell);
    }

    fn on_reply(&mut self, reply: Reply, shell: &mut Shell) {
        if let Reply::File(name) = &reply {
            let mut instance = self.instance.borrow_mut();
            instance.store.data_mut().chosen.push(name.clone());
        }

        self.call(&Call::Reply(self.program, reply), shell);
    }

    fn on_close(&mut self, shell: &mut Shell) -> Closing {
        self.call(&Call::Close(self.program), shell)
            .unwrap_or(Closing::Close)
    }
}

/// The message that a file cannot run.
pub fn refusal(file: &str, problem: String) -> Hosted<MessageBox> {
    let file = file.to_uppercase();
    let lines = [format!("Cannot run {file}."), problem];

    error(&file, &lines)
}

/// The message after a crash, which every user of Windows 3.1 knows.
fn fault(name: &str, reason: &str) -> Hosted<MessageBox> {
    let lines = [
        format!("{name} caused a General Protection Fault"),
        format!("in module {name}.WASM."),
        reason.into(),
    ];

    error(&format!("{name}.WASM"), &lines)
}

/// A message about a file. The desktop shows messages with the same title only once, so that has to
/// name the file.
fn error(file: &str, lines: &[String]) -> Hosted<MessageBox> {
    let title = format!("Application Error - {file}");

    Hosted::new(Box::new(MessageBox::inform(title, lines)))
}

/// The same error again, as far as [`reason`] needs it.
fn copy(error: &wasmi::Error) -> wasmi::Error {
    match error.as_trap_code() {
        Some(code) => code.into(),
        None => wasmi::Error::new(error.to_string()),
    }
}

/// Why a module cannot run, in a sentence.
fn reason(error: &wasmi::Error) -> String {
    match error.as_trap_code() {
        Some(TrapCode::OutOfFuel) => "It did not respond in time.".into(),
        Some(_) => "It crashed.".into(),
        None => format!("Reason: {error}."),
    }
}

#[cfg(test)]
pub mod tests;
