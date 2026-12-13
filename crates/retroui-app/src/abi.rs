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
//! All messages are encoded with [postcard](https://postcard.jamesmunns.com/).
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
pub const VERSION: u32 = 8;

/// The oldest version that the desktop still understands. Since then, new kinds of messages were
/// only added at the end.
pub const OLDEST: u32 = 8;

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
    /// Do something in a worker, see [`Application::on_work`].
    Work(u32, Message),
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
        | Call::Close(id)
        | Call::Work(id, _)) = call
        else {
            let mut outcome = Outcome::default();

            match call {
                Call::Drop(id) => {
                    self.running.remove(&id);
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
                Call::Work(_, message) => program.on_work(message, &mut system),
                Call::Disconnect(_, peer) => program.on_disconnect(peer, &mut system),
                _ => closing = Some(program.on_close(&mut system)),
            }
            answer.into_iter().chain(system.finish()).collect()
        };

        Outcome {
            title: program.title(),
            effects: effects.into_iter().map(|e| self.convert(e)).collect(),
            closing,
        }
    }

    /// Starts the main program. A worker can write to its parent right away.
    fn start(&mut self, start: Start, host: &mut dyn Host) -> Vec<Effect> {
        let mut system = System::with_parent(host, self.parent.clone());
        let program = start(&mut system);
        let mut effects = vec![Effect::Open(self.open(program))];

        if self.parent.is_some() {
            effects.extend(system.finish().into_iter().map(|e| self.convert(e)));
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

    /// Replaces dialogs by their numbers.
    fn convert(&mut self, effect: system::Effect) -> Effect {
        match effect {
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
        }
    }
}

#[cfg(test)]
mod tests {
    use emath::{Align2, Rect, pos2, vec2};

    use super::*;
    use crate::{
        Area, Bars, Border, Closing, Color, Edit, Handled, Key, Method, Modifiers, Role, TextArea,
        request::{self, Answer, Entry, Menu, Request},
    };

    /// Encodes and decodes a request, and compares how it looks.
    fn assert_survives(request: &Request<'_>) {
        let bytes = postcard::to_stdvec(request).expect("it can be encoded");
        let decoded: Request<'_> = postcard::from_bytes(&bytes).expect("it can be decoded");

        assert_eq!(format!("{decoded:?}"), format!("{request:?}"));
    }

    /// Requests that draw or ask for something survive the way out of a module.
    #[test]
    fn requests_round_trip() {
        let rect = Rect::from_min_size(pos2(1.5, -2.0), vec2(3.0, 4.0));
        let corners = [pos2(0.0, 1.0), pos2(2.0, 3.0)];

        for request in [
            Request::Fill(rect, Color::TEAL),
            Request::Polygon(corners.as_slice().into(), Color::RED),
            Request::Text {
                position: corners[0],
                align: Align2::RIGHT_TOP,
                scale: 2.0,
                text: "größe 日記",
                color: Color::BLACK,
            },
            Request::Image {
                key: u64::MAX,
                corners: corners.as_slice().into(),
            },
            Request::DefineImage {
                key: 0,
                width: 2,
                pixels: &[0, 16, 3, 4],
            },
            Request::Line {
                ends: corners,
                width: 1.0,
                color: Color::NAVY,
            },
            Request::Circle {
                center: corners[1],
                radius: 20.0,
                width: 5.0,
                color: Color::WHITE,
            },
            Request::MeasureText("wide"),
            Request::Bevel {
                rect,
                depth: 2,
                pressed: true,
            },
            Request::Outline(rect, Color::BLACK),
            Request::Copy("text"),
            Request::RepaintAfter(0.5),
            Request::Time,
            Request::Seed,
            Request::Version,
            Request::Find("shell"),
            Request::ListFiles("txt"),
            Request::ReadFile("a.txt"),
            Request::Clip(Some(rect)),
            Request::Clip(None),
            Request::WriteFile {
                name: "a.txt",
                text: "b",
            },
            Request::RemoveFile("a.txt"),
        ] {
            assert_survives(&request);
        }
    }

    /// So do those for windows inside of windows.
    #[test]
    fn windows_round_trip() {
        let rect = Rect::from_min_size(pos2(1.5, -2.0), vec2(3.0, 4.0));

        for request in [
            Request::Icon {
                id: 1,
                rect,
                image: 2,
                label: "Clock",
                selected: true,
            },
            Request::PressedAt(rect),
            Request::MinimizedWindow {
                id: 3,
                rect,
                image: 4,
                title: "Games",
                border: Border::Sizable,
            },
            Request::Window(request::Window {
                id: 5,
                title: "Games",
                border: Border::Fixed,
                maximized: true,
                rect,
                caption: rect,
                client: rect,
                active: true,
                blocked: false,
                hovered: Some((-1, 1)),
                pressed: None,
            }),
            Request::EndWindow,
            Request::DragOutline(rect),
        ] {
            assert_survives(&request);
        }
    }

    /// So do those for components, which borrow in many places.
    #[test]
    fn components_round_trip() {
        let rect = Rect::from_min_size(pos2(1.5, -2.0), vec2(3.0, 4.0));

        for request in [
            Request::Button {
                id: 7,
                rect,
                label: "OK",
                color: Color::BLACK,
            },
            Request::CheckBox {
                id: 8,
                rect,
                label: "Case",
                checked: true,
            },
            Request::TextField {
                id: 9,
                rect,
                text: "name",
            },
            Request::Events,
            Request::Area(Area::new("a", rect, Role::Grid, "Grid").selected(true)),
            Request::TextArea(TextArea {
                id: 1,
                rect,
                text: "a\nb",
                wrap: true,
                replaced: false,
                edit: Some(Edit::Insert("x".into())),
                select: Some([1, 2]),
            }),
            Request::ListBox {
                id: 2,
                rect,
                lines: vec!["one", "", "three"],
                selected: Some(2),
            },
            Request::Scroll {
                id: 3,
                rect,
                content: vec2(500.0, 600.0),
                bars: [Bars::Never, Bars::Always],
            },
            Request::MenuBar(vec![Menu {
                title: "&File",
                entries: vec![Entry {
                    label: "E&xit",
                    shortcut: "",
                    enabled: true,
                    checked: false,
                }],
            }]),
            Request::Pressed(Modifiers::COMMAND, Key::Char('Z')),
            Request::Held(Key::ArrowUp),
        ] {
            assert_survives(&request);
        }
    }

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
            assert!(system.post(&to, Topic::Custom(0), "").is_err());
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
                let sent = system.post(&parent, Topic::Custom(0), "ready");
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
