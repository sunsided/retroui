//! What a loaded program and the desktop say to each other.
//!
//! A loaded program is a WebAssembly module, made by the macro `export!`. It exports:
//!
//! - `retroui_version() -> u32`: the [`VERSION`] it was made for.
//! - `retroui_buffer(length: u32) -> u32`: room in its memory for a [`Call`].
//! - `retroui_handle() -> u64`: carries out the call in that room. The address of the
//!   [`Outcome`] is in the upper half of the result, its length in the lower half.
//!
//! It imports two functions from the module `retroui`:
//!
//! - `request(address: u32, length: u32) -> u32`: carries out a [`Request`](crate::request::Request).
//!   Returns the length of the [`Answer`](crate::request::Answer), or zero for
//!   [`Answer::Done`](crate::request::Answer::Done).
//! - `answer(address: u32)`: copies that answer into the memory of the module.
//!
//! The file `wit/retroui.wit` describes all types in a way that does not depend on Rust. They are
//! encoded with [postcard](https://postcard.jamesmunns.com/wire-format.html), which follows from
//! the WIT type:
//!
//! - `bool`, `u8` and `s8` are one byte, `f32` and `f64` have their usual bytes, the lowest first.
//! - Larger whole numbers are a _varint_: seven bits per byte, the lowest first, where the highest
//!   bit tells that more follow. Signed ones are zigzag encoded before.
//! - A `string` is its length in bytes as a varint, and then UTF-8. A `char` is such a string.
//! - A `list` is its length as a varint, and then the items.
//! - A `record` or `tuple` is all of its fields, with nothing in between.
//! - An `enum` or `variant` is the index of the case as a varint, and then its payload.
//! - An `option` is the byte 0, or 1 and the value. A `result` is 0 and the value, or 1 and the
//!   error.
//!
//! New types must be possible in WIT, so there are no maps and no recursion.
//!
//! ```mermaid
//! sequenceDiagram
//!     desktop->>module: handle(Call::Show)
//!     loop everything the program draws or asks
//!         module->>desktop: request(Request)
//!         desktop-->>module: answer(Answer)
//!     end
//!     module-->>desktop: Outcome
//! ```

use std::collections::BTreeMap;

use emath::Vec2;
use serde::{Deserialize, Serialize};

use crate::{
    Application, CallError, CallId, Closing, FileQuery, Frame, Host, Image, Invocation, Layout,
    Message, Peer, Reply, Response, System, Topic, Ui, system,
};

/// Changes whenever a message does.
pub const VERSION: u32 = 10;

/// The oldest version that the desktop still understands. Since then, new kinds of messages were
/// only added at the end.
pub const OLDEST: u32 = 8;

/// The name of a custom section with data that belongs to a module, see [`System::resource`]. Tools
/// can add it to a finished module with [`attach`], so that the same code becomes many programs.
pub const RESOURCE: &str = "retroui.resource";

/// Adds data to a module, which must not have any yet.
///
/// ```
/// use retroui_app::abi::attach;
///
/// let empty = b"\0asm\x01\0\0\0";
/// let module = attach(empty, b"data");
/// assert_eq!(&module[8..10], [0, 21]);
/// assert_eq!(&module[10..], b"\x10retroui.resourcedata");
/// ```
#[must_use]
pub fn attach(module: &[u8], data: &[u8]) -> Vec<u8> {
    let mut contents = Vec::new();
    push_length(&mut contents, RESOURCE.len());
    contents.extend(RESOURCE.as_bytes());
    contents.extend(data);

    // Custom sections have the number 0 and can be anywhere.
    let mut module = module.to_vec();
    module.push(0);
    push_length(&mut module, contents.len());
    module.extend(contents);

    module
}

/// Adds a length as WebAssembly encodes it: seven bits per byte, the lowest first.
fn push_length(bytes: &mut Vec<u8>, mut length: usize) {
    loop {
        let [low, ..] = length.to_le_bytes();
        length >>= 7;
        if length == 0 {
            bytes.push(low);
            return;
        }
        bytes.push(low | 0x80);
    }
}

/// The number of the main program, which always starts first.
pub const MAIN: u32 = 1;

/// Starts a program.
pub type Start = fn(&mut System) -> Box<dyn Application>;

/// What a module has to do. Its programs are the main window and its dialogs, by number.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Call {
    /// Start the main program, as a worker if there is a parent. The first effect is
    /// [`Effect::Open`]. It is the only one for a window, and has no meaning for a worker.
    Start(Option<Peer>),
    /// The window is open, see [`Application::on_start`].
    Started(u32),
    /// Draw a window, see [`Application::ui`].
    Show(u32, Frame),
    /// Receive an answer, see [`Application::on_reply`].
    Reply(u32, Reply),
    /// Receive a message, see [`Application::on_message`].
    Message(u32, Message),
    /// Answer a call, see [`Application::on_call`]. The first effect is [`Effect::Respond`], unless
    /// the answer follows later.
    Invoke(u32, Invocation),
    /// Receive the answer to a call, see [`Application::on_response`].
    Response(u32, Response),
    /// Learn that a window is gone, see [`Application::on_disconnect`].
    Disconnect(u32, Peer),
    /// Decide about closing, see [`Application::on_close`].
    Close(u32),
    /// Forget a program whose window is gone.
    Drop(u32),
}

/// What came out of a [`Call`].
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Outcome {
    /// The current title of the window.
    pub title: String,
    /// What to do with the windows, in order.
    pub effects: Vec<Effect>,
    /// The decision, if the call was [`Call::Close`].
    pub closing: Option<Closing>,
}

/// Something that happens to windows, see [`Effect`](system::Effect).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Effect {
    /// Open a program of the module in a window.
    Open(Window),
    /// Open the dialog that asks for a file.
    AskFile(FileQuery),
    /// Send a message to another window.
    Post {
        /// The receiver.
        to: Peer,
        /// What it is about.
        topic: Topic,
        /// The contents.
        data: Vec<u8>,
    },
    /// Call a method of another window.
    Call {
        /// The receiver.
        to: Peer,
        /// The number that [`Request::ReserveCall`](crate::request::Request::ReserveCall) has given.
        id: CallId,
        /// The name of the method.
        method: String,
        /// The encoded arguments.
        data: Vec<u8>,
    },
    /// Answer a call of another window.
    Respond {
        /// The call.
        id: CallId,
        /// The encoded result.
        data: Result<Vec<u8>, CallError>,
    },
    /// Close this dialog and answer the window that opened it.
    Reply(Reply),
    /// Give this window another size of the client area.
    Resize(Vec2),
    /// Shrink this window to an icon.
    Minimize,
    /// Remove this window without asking.
    Close,
    /// End a worker.
    Kill(Peer),
    /// Open a program of the module in a window that does not block this one.
    Launch(Window),
    /// Remove the window of the program with this number without asking.
    Dismiss(u32),
    /// Bring the window of the program with this number to the front.
    Raise(u32),
}

/// A new window.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Window {
    /// The number of the program in it.
    pub program: u32,
    /// See [`Application::title`].
    pub title: String,
    /// See [`Application::icon`].
    pub icon: Image,
    /// See [`Application::layout`].
    pub layout: Layout,
    /// See [`Application::service`].
    pub service: Option<String>,
}

/// The running programs inside of a module.
#[derive(Default)]
pub struct Programs {
    /// The programs by number.
    running: BTreeMap<u32, Box<dyn Application>>,
    /// The numbers of programs by those for [`System::dismiss`].
    windows: BTreeMap<u32, u32>,
    /// How many were started so far.
    started: u32,
    /// The window that has made this copy of the module, if it is a worker.
    parent: Option<Peer>,
}

impl Programs {
    /// Carries out a call of the desktop. Calls for unknown programs do nothing.
    pub fn handle(&mut self, call: Call, start: Start, host: &mut dyn Host) -> Outcome {
        let (Call::Started(id)
        | Call::Show(id, _)
        | Call::Reply(id, _)
        | Call::Message(id, _)
        | Call::Invoke(id, _)
        | Call::Response(id, _)
        | Call::Disconnect(id, _)
        | Call::Close(id)) = call
        else {
            let mut outcome = Outcome::default();

            match call {
                Call::Drop(id) => {
                    self.running.remove(&id);
                    self.windows.retain(|_, program| *program != id);
                }
                Call::Start(parent) => {
                    self.parent = parent;
                    outcome.effects = self.start(start, host);
                }
                _ => {}
            }

            return outcome;
        };

        let Some(program) = self.running.get_mut(&id) else {
            return Outcome::default();
        };

        let mut closing = None;
        let effects = if let Call::Show(_, frame) = call {
            let mut ui = Ui::new(host, frame);
            program.ui(&mut ui);
            ui.into_system().finish()
        } else {
            let mut system = System::with_parent(host, self.parent.clone());
            let mut answer = None;
            match call {
                Call::Started(_) => program.on_start(&mut system),
                Call::Invoke(_, call) => answer = system::invoke(&mut **program, call, &mut system),
                Call::Response(_, response) => program.on_response(response, &mut system),
                Call::Reply(_, reply) => program.on_reply(reply, &mut system),
                Call::Message(_, message) => program.on_message(message, &mut system),
                Call::Disconnect(_, peer) => program.on_disconnect(peer, &mut system),
                _ => closing = Some(program.on_close(&mut system)),
            }
            answer.into_iter().chain(system.finish()).collect()
        };

        Outcome {
            title: program.title(),
            effects: effects
                .into_iter()
                .filter_map(|e| self.convert(e))
                .collect(),
            closing,
        }
    }

    /// Starts the main program. A worker can write to its parent right away.
    fn start(&mut self, start: Start, host: &mut dyn Host) -> Vec<Effect> {
        let mut system = System::with_parent(host, self.parent.clone());
        let program = start(&mut system);
        let window = self.open(program);
        self.windows.insert(0, window.program);
        let mut effects = vec![Effect::Open(window)];

        if self.parent.is_some() {
            effects.extend(system.finish().into_iter().filter_map(|e| self.convert(e)));
        }

        effects
    }

    /// Keeps a program and describes its window.
    fn open(&mut self, program: Box<dyn Application>) -> Window {
        self.started += 1;

        let window = Window {
            program: self.started,
            title: program.title(),
            icon: program.icon(),
            layout: program.layout(),
            service: program.service(),
        };
        self.running.insert(self.started, program);

        window
    }

    /// Replaces windows by the numbers of their programs. Returns `None` if there is no such window.
    fn convert(&mut self, effect: system::Effect) -> Option<Effect> {
        Some(match effect {
            system::Effect::Open(dialog) => Effect::Open(self.open(dialog)),
            system::Effect::AskFile(query) => Effect::AskFile(query),
            system::Effect::Post { to, topic, data } => Effect::Post { to, topic, data },
            system::Effect::Call {
                to,
                id,
                method,
                data,
            } => Effect::Call {
                to,
                id,
                method,
                data,
            },
            system::Effect::Respond { id, data } => Effect::Respond { id, data },
            system::Effect::Reply(reply) => Effect::Reply(reply),
            system::Effect::Resize(size) => Effect::Resize(size),
            system::Effect::Minimize => Effect::Minimize,
            system::Effect::Close => Effect::Close,
            system::Effect::Kill(worker) => Effect::Kill(worker),
            system::Effect::Launch(number, program) => {
                let window = self.open(program);
                self.windows.insert(number, window.program);
                Effect::Launch(window)
            }
            system::Effect::Dismiss(number) => Effect::Dismiss(*self.windows.get(&number)?),
            system::Effect::Raise(number) => Effect::Raise(*self.windows.get(&number)?),
        })
    }
}

#[cfg(test)]
mod tests {
    use emath::vec2;

    use super::*;
    use crate::{
        Border, Closing, Handled, Method,
        request::{Answer, Request},
    };

    /// A program with a dialog.
    struct Asking;

    impl Application for Asking {
        fn title(&self) -> String {
            "Asking".into()
        }

        fn icon(&self) -> Image {
            Image::new("0")
        }

        fn layout(&self) -> Layout {
            Layout::fixed(crate::Border::Fixed, vec2(1.0, 1.0))
        }

        fn ui(&mut self, _ui: &mut Ui) {}

        fn on_close(&mut self, system: &mut System) -> Closing {
            system.open(Self);

            Closing::Keep
        }
    }

    /// A host that knows nothing.
    struct Nobody;

    impl Host for Nobody {
        fn call(&mut self, _request: Request<'_>) -> Answer {
            Answer::Done
        }
    }

    /// Windows get their own numbers, and dropped ones are forgotten.
    #[test]
    fn programs_by_number() {
        let mut programs = Programs::default();
        let mut handle = |call| programs.handle(call, |_| Box::new(Asking), &mut Nobody);

        let started = handle(Call::Start(None));
        assert!(matches!(&started.effects[..], [Effect::Open(w)] if w.program == 1));

        let asked = handle(Call::Close(1));
        assert_eq!(asked.closing, Some(Closing::Keep));
        assert!(matches!(&asked.effects[..], [Effect::Open(w)] if w.program == 2));

        handle(Call::Drop(1));
        assert_eq!(handle(Call::Close(1)).closing, None);
        assert_eq!(handle(Call::Close(2)).title, "Asking");
    }

    /// A window that is launched can be dismissed by its number, until it is gone.
    #[test]
    fn launched_windows() {
        let mut programs = Programs::default();
        let mut convert = |effect| programs.convert(effect);
        let launch = system::Effect::Launch(5, Box::new(Asking));
        assert!(matches!(convert(launch), Some(Effect::Launch(w)) if w.program == 1));
        let dismissed = convert(system::Effect::Dismiss(5));
        assert!(matches!(dismissed, Some(Effect::Dismiss(1))));
        assert!(convert(system::Effect::Dismiss(6)).is_none());

        programs.handle(Call::Drop(1), |_| Box::new(Asking), &mut Nobody);
        assert!(programs.convert(system::Effect::Dismiss(5)).is_none());
    }

    /// Adds one, after asking another window to do the same.
    const ADD: Method<u8, u8> = Method::new("test:abi/numbers#add");

    /// A program that answers calls.
    struct Adding;

    impl Application for Adding {
        fn title(&self) -> String {
            "Adding".into()
        }

        fn icon(&self) -> Image {
            Image::new("0")
        }

        fn layout(&self) -> Layout {
            Layout::fixed(Border::Fixed, vec2(1.0, 1.0))
        }

        fn ui(&mut self, _ui: &mut Ui) {}

        fn on_start(&mut self, system: &mut System) {
            let to = peer();
            for _ in 0..system::MAX_EFFECTS {
                system.call(&to, ADD, &1).expect("there is room");
            }
            assert_eq!(system.call(&to, ADD, &1), Err(CallError::Busy));
            assert!(system.post(&to, Topic(0), "").is_err());
        }

        fn on_call(&mut self, call: Invocation, system: &mut System) -> Handled {
            system.minimize();

            call.arguments(ADD)
                .map_or(Handled::Unknown, |number| ADD.answer(&(number + 1)))
        }
    }

    /// Gives every call the same number.
    struct Numbers;

    impl Host for Numbers {
        fn call(&mut self, request: Request<'_>) -> Answer {
            match request {
                Request::ReserveCall => Answer::Call(Some(CallId(3))),
                _ => Answer::Done,
            }
        }
    }

    /// Some window.
    fn peer() -> Peer {
        Peer {
            window: 7,
            module: None,
        }
    }

    /// A program can call others as soon as its window is open, but not too many at once. Its own
    /// answer comes before everything else.
    #[test]
    fn calls_and_answers() {
        let mut programs = Programs::default();
        let mut handle = |call| programs.handle(call, |_| Box::new(Adding), &mut Numbers);
        handle(Call::Start(None));

        let started = handle(Call::Started(MAIN));
        assert_eq!(started.effects.len(), system::MAX_EFFECTS);

        let call = Invocation {
            from: peer(),
            id: CallId(9),
            method: ADD.name().into(),
            data: vec![41],
        };
        let answered = handle(Call::Invoke(MAIN, call));
        assert!(matches!(
            &answered.effects[..],
            [Effect::Respond { id: CallId(9), data: Ok(data) }, Effect::Minimize] if *data == [42]
        ));
    }

    /// A worker knows its parent from the start, and can write to it. A window has none.
    #[test]
    fn workers_know_their_parent() {
        let parent = Peer {
            window: 7,
            module: None,
        };
        let start: Start = |system| {
            if let Some(parent) = system.parent() {
                let sent = system.post(&parent, Topic(0), "ready");
                sent.expect("it is short");
            }

            Box::new(Asking)
        };

        let mut worker = Programs::default();
        let started = worker.handle(Call::Start(Some(parent.clone())), start, &mut Nobody);
        assert!(matches!(
            &started.effects[..],
            [Effect::Open(_), Effect::Post { to, .. }] if *to == parent
        ));

        let started = Programs::default().handle(Call::Start(None), start, &mut Nobody);
        assert!(matches!(&started.effects[..], [Effect::Open(_)]));
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// A length can be read again as WebAssembly defines it, and takes five bytes at most.
    #[kani::proof]
    #[kani::unwind(7)]
    fn lengths_can_be_read() {
        // Modules have addresses of 32 bits.
        let length: u32 = kani::any();
        let mut bytes = Vec::new();
        push_length(&mut bytes, length as usize);

        assert!((1..=5).contains(&bytes.len()));
        let mut read = 0_u64;
        for (index, byte) in bytes.iter().enumerate() {
            read |= u64::from(byte & 0x7F) << (7 * index);
            // Only the last byte has no mark.
            assert!((byte & 0x80 == 0) == (index + 1 == bytes.len()));
        }
        assert!(read == length.into());
    }
}
