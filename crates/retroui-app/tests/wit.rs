//! Compares the types of the interface with their description in `wit/retroui.wit`.
//!
//! Samples of all types are encoded, and the bytes are read with nothing but the description. That
//! also has to find the names of all fields and cases in the same order. So whoever follows the
//! description understands the same as the desktop.
//!
//! The size of a number and whether it is signed leave no trace in the bytes, so nothing here notices
//! if those are wrong.

use std::{collections::BTreeSet, fmt::Debug};

use serde::{Deserialize, Serialize};
use wit_parser::{Resolve, Type, TypeDefKind, TypeId};

use retroui_app::{
    Align2, Area, Bars, Border, CallError, CallId, Closing, Color, Cursor, Drag, Edit, Event,
    FileQuery, Frame, Image, Interaction, Invocation, Key, Layout, LocalTime, Message, Method,
    Modifiers, Peer, Picked, Pointer, Pos2, Rect, Reply, Response, Role, Sense, TextArea, Topic,
    Vec2, View,
    abi::{Call, Effect, Outcome, Window},
    pos2,
    request::{self, Answer, Entry, Menu, Operation, Request},
    shell::{self, NewProgram, Program, Task},
    vec2,
};
use retroui_wm::Grip;

/// The description.
const SOURCE: &str = include_str!("../../../wit/retroui.wit");
/// Types that write themselves in a short form without names.
const UNNAMED: [&str; 3] = ["pos", "size", "rect"];

/// Reads samples with the description.
struct Reader {
    /// The description.
    wit: Resolve,
    /// All cases of variants that had a sample, with the name of their type.
    seen: BTreeSet<(String, String)>,
    /// The functions that had a sample.
    called: BTreeSet<String>,
    /// The names of the fields and cases in the current sample.
    names: Vec<String>,
}

impl Reader {
    /// Reads the description.
    fn new() -> Self {
        let mut wit = Resolve::default();
        wit.push_str("retroui.wit", SOURCE)
            .expect("the description is valid");

        Self {
            wit,
            seen: BTreeSet::new(),
            called: BTreeSet::new(),
            names: Vec::new(),
        }
    }

    /// The type with a name like `host/request`.
    fn find(&self, path: &str) -> TypeId {
        let (interface, name) = path.split_once('/').expect("it has an interface");
        let mut interfaces = self.wit.interfaces.iter();
        let found = interfaces.find(|(_, other)| other.name.as_deref() == Some(interface));

        found.expect("the interface is described").1.types[name]
    }

    /// Checks a sample of the type with this path.
    fn check<T: Serialize + Deserialize<'static> + Debug>(&mut self, path: &str, sample: &T) {
        self.read(Type::Id(self.find(path)), sample);
    }

    /// Encodes a sample of this type and reads it, once in Rust and once with the description.
    fn read<T: Serialize + Deserialize<'static> + Debug>(&mut self, ty: Type, sample: &T) {
        let text = format!("{sample:?}");
        let bytes: &'static [u8] = postcard::to_stdvec(sample)
            .expect("it can be encoded")
            .leak();
        let decoded: T = postcard::from_bytes(bytes).expect("it can be decoded");
        assert_eq!(format!("{decoded:?}"), text);

        self.names.clear();
        let mut rest = bytes;
        self.walk(ty, &mut rest);
        assert_eq!(rest, [], "{text} has more bytes than it should");

        let mut words = text.split(|c: char| !c.is_alphanumeric() && c != '_');
        for name in &self.names {
            let is_there = words.any(|word| kebab(word) == *name);
            assert!(is_there, "{name} is missing or misplaced in {text}");
        }
    }

    /// Reads a value of this type.
    fn walk(&mut self, ty: Type, bytes: &mut &[u8]) {
        match ty {
            Type::Bool => assert!(take(bytes, 1)[0] < 2),
            Type::U8 | Type::S8 => {
                take(bytes, 1);
            }
            Type::U16 | Type::U32 | Type::U64 | Type::S16 | Type::S32 | Type::S64 => {
                varint(bytes);
            }
            Type::F32 => {
                take(bytes, 4);
            }
            Type::F64 => {
                take(bytes, 8);
            }
            Type::Char | Type::String => {
                let length = varint(bytes);
                std::str::from_utf8(take(bytes, length)).expect("it is a text");
            }
            Type::Id(id) => self.walk_defined(id, bytes),
            Type::ErrorContext => panic!("{ty:?} is not used"),
        }
    }

    /// Reads a value of a type that is made of others.
    fn walk_defined(&mut self, id: TypeId, bytes: &mut &[u8]) {
        let definition = self.wit.types[id].clone();
        let name = definition.name.unwrap_or_default();

        match definition.kind {
            TypeDefKind::Type(ty) => self.walk(ty, bytes),
            TypeDefKind::Record(record) => {
                for field in record.fields {
                    if !UNNAMED.contains(&name.as_str()) {
                        self.names.push(field.name);
                    }
                    self.walk(field.ty, bytes);
                }
            }
            TypeDefKind::Tuple(tuple) => {
                for ty in tuple.types {
                    self.walk(ty, bytes);
                }
            }
            TypeDefKind::List(ty) => {
                for _ in 0..varint(bytes) {
                    self.walk(ty, bytes);
                }
            }
            TypeDefKind::Option(ty) => self.walk_case(&[None, Some(ty)], bytes),
            TypeDefKind::Result(result) => self.walk_case(&[result.ok, result.err], bytes),
            TypeDefKind::Enum(cases) => {
                let case = &cases.cases[varint(bytes)];
                self.names.push(case.name.clone());
                self.seen.insert((name, case.name.clone()));
            }
            TypeDefKind::Variant(variant) => {
                let case = &variant.cases[varint(bytes)];
                self.names.push(case.name.clone());
                self.seen.insert((name, case.name.clone()));
                if let Some(ty) = case.ty {
                    self.walk(ty, bytes);
                }
            }
            kind => panic!("{kind:?} is not used"),
        }
    }

    /// Reads the payload of one of these cases.
    fn walk_case(&mut self, cases: &[Option<Type>], bytes: &mut &[u8]) {
        if let Some(ty) = cases[varint(bytes)] {
            self.walk(ty, bytes);
        }
    }

    /// The names of all cases, if the type has some.
    fn cases(&self, id: TypeId) -> Vec<String> {
        match &self.wit.types[id].kind {
            TypeDefKind::Enum(cases) => cases.cases.iter().map(|c| c.name.clone()).collect(),
            TypeDefKind::Variant(variant) => variant.cases.iter().map(|c| c.name.clone()).collect(),
            _ => Vec::new(),
        }
    }

    /// Checks that a type has no more cases than the description. The first bytes after the last
    /// case would be another one, whose payload can be read from zeros.
    fn check_last<T: Deserialize<'static>>(&self, path: &str) {
        let count = self.cases(self.find(path)).len();
        assert!(count > 0, "{path} has no cases");
        let mut bytes = vec![0; 1000];
        bytes[0] = u8::try_from(count).expect("there are few cases");

        assert!(
            postcard::take_from_bytes::<T>(bytes.leak()).is_err(),
            "{path} has a case that is not described"
        );
    }

    /// Checks a function of the desktop with samples of its parameter and result.
    fn check_method<A, R>(&mut self, method: Method<A, R>, arguments: &A, result: &R)
    where
        A: Serialize + Deserialize<'static> + Debug,
        R: Serialize + Deserialize<'static> + Debug,
    {
        let name = method.name().strip_prefix("retroui:desktop/shell#");
        let name = name.expect("it belongs to the desktop");
        let id = self.find("shell/task");
        let wit_parser::TypeOwner::Interface(interface) = self.wit.types[id].owner else {
            panic!("the type belongs to the interface");
        };
        let function = self.wit.interfaces[interface].functions[name].clone();
        self.called.insert(name.into());

        match &function.params[..] {
            [] => assert_eq!(format!("{arguments:?}"), "()"),
            [parameter] => self.read(parameter.ty, arguments),
            _ => panic!("{name} has several parameters"),
        }
        match function.result {
            None => assert_eq!(format!("{result:?}"), "()"),
            Some(ty) => self.read(ty, result),
        }
    }

    /// Checks that there was a sample for everything that is described.
    fn assert_complete(&self) {
        for (_, definition) in &self.wit.types {
            let Some(name) = &definition.name else {
                continue;
            };
            let cases: Vec<_> = match &definition.kind {
                TypeDefKind::Enum(cases) => cases.cases.iter().map(|c| &c.name).collect(),
                TypeDefKind::Variant(variant) => variant.cases.iter().map(|c| &c.name).collect(),
                _ => continue,
            };
            for case in cases {
                let is_seen = self.seen.contains(&(name.clone(), case.clone()));
                assert!(is_seen, "there is no sample of {name}.{case}");
            }
        }

        for (_, interface) in &self.wit.interfaces {
            for name in interface.functions.keys() {
                assert!(self.called.contains(name), "there is no sample of {name}");
            }
        }
    }
}

/// Takes some bytes away.
fn take<'a>(bytes: &mut &'a [u8], count: usize) -> &'a [u8] {
    let (taken, rest) = bytes.split_at(count);
    *bytes = rest;

    taken
}

/// Takes a number of variable length away.
fn varint(bytes: &mut &[u8]) -> usize {
    let mut number = 0;

    for shift in (0..).step_by(7) {
        let byte = take(bytes, 1)[0];
        number |= u64::from(byte & 0x7F) << shift;
        if byte < 0x80 {
            break;
        }
    }

    usize::try_from(number).expect("tests run with 64 bits")
}

/// A name in Rust as it is in WIT.
fn kebab(name: &str) -> String {
    let mut text = String::new();

    for (index, letter) in name.char_indices() {
        if letter == '_' {
            text.push('-');
        } else {
            if letter.is_uppercase() && index > 0 {
                text.push('-');
            }
            text.extend(letter.to_lowercase());
        }
    }

    text
}

/// Some points.
const CORNERS: &[Pos2] = &[pos2(0.0, 1.0), pos2(2.0, 3.0)];

/// Some place.
fn rect() -> Rect {
    Rect::from_min_size(pos2(1.5, -2.0), vec2(3.0, 4.0))
}

/// A window of a module.
fn peer() -> Peer {
    Peer {
        window: 300,
        module: Some("chess".into()),
    }
}

/// Requests that draw.
fn drawing() -> Vec<Request<'static>> {
    let corners = CORNERS;
    let aligned = |align| Request::Text {
        position: corners[0],
        align,
        scale: 2.0,
        text: "größe 日記",
        color: Color::BLACK,
    };

    vec![
        Request::Fill(rect(), Color::TEAL),
        Request::Line {
            ends: [corners[0], corners[1]],
            width: 1.0,
            color: Color::NAVY,
        },
        Request::Polygon(corners.into(), Color::RED),
        Request::Circle {
            center: corners[1],
            radius: 20.0,
            width: 5.0,
            color: Color::WHITE,
        },
        aligned(Align2::LEFT_BOTTOM),
        aligned(Align2::CENTER_CENTER),
        Request::MeasureText("wide"),
        Request::Image {
            key: u64::MAX,
            corners: corners.into(),
        },
        Request::DefineImage {
            key: 0,
            width: 200,
            pixels: &[0, 16, 3, 4],
        },
        Request::Clip(Some(rect())),
        Request::Clip(None),
        Request::Bevel {
            rect: rect(),
            depth: 2,
            pressed: true,
        },
        Request::Outline(rect(), Color::BLACK),
    ]
}

/// Requests that show components.
fn components() -> Vec<Request<'static>> {
    let area = |role| Request::Area(Area::new("a", rect(), role, "Grid").selected(true));
    let sensing = |sense, cursor| {
        let mut area = Area::button("b", rect(), "Dice").sense(sense);
        area.cursor = cursor;
        Request::Area(area)
    };
    let area_with = |edit| TextArea {
        id: 1,
        rect: rect(),
        text: "a\nb",
        wrap: true,
        replaced: false,
        edit,
        select: Some([1, 200]),
    };
    let editing = |edit| Request::TextArea(area_with(Some(edit)));
    let entry = Entry {
        label: "E&xit",
        shortcut: "",
        enabled: true,
        checked: false,
    };
    let mut requests = vec![
        Request::SharedTextArea(area_with(None)),
        sensing(Sense::Nothing, Cursor::Arrow),
        sensing(Sense::Click, Cursor::Crosshair),
        sensing(Sense::ClickAndDrag, Cursor::Arrow),
        Request::Button {
            id: 7,
            rect: rect(),
            label: "OK",
            color: Color::BLACK,
        },
        Request::CheckBox {
            id: 8,
            rect: rect(),
            label: "Case",
            checked: true,
        },
        Request::TextField {
            id: 9,
            rect: rect(),
            text: "name",
        },
        Request::ListBox {
            id: 2,
            rect: rect(),
            lines: vec!["one", "", "three"],
            selected: Some(200),
        },
        Request::Scroll {
            id: 3,
            rect: rect(),
            content: vec2(500.0, 600.0),
            bars: [Bars::Never, Bars::Always],
        },
        Request::Scroll {
            id: 3,
            rect: rect(),
            content: Vec2::ZERO,
            bars: [Bars::Auto, Bars::Auto],
        },
        Request::MenuBar(vec![Menu {
            title: "&File",
            entries: vec![entry],
        }]),
        Request::Icon {
            id: 1,
            rect: rect(),
            image: 2,
            label: "Clock",
            selected: true,
        },
    ];
    requests.extend(
        [
            Role::Button,
            Role::ListItem,
            Role::Label,
            Role::Canvas,
            Role::Grid,
            Role::Group,
        ]
        .map(area),
    );
    requests.extend(
        [
            Edit::Undo,
            Edit::Cut,
            Edit::Copy,
            Edit::Paste,
            Edit::Delete,
            Edit::SelectAll,
            Edit::Insert("x".into()),
        ]
        .map(editing),
    );

    requests
}

/// Requests for windows inside of windows.
fn windows() -> Vec<Request<'static>> {
    let minimized = |border| Request::MinimizedWindow {
        id: 3,
        rect: rect(),
        image: 4,
        title: "Games",
        border,
    };

    vec![
        Request::PressedAt(rect()),
        minimized(Border::Sizable),
        minimized(Border::Fixed),
        minimized(Border::Dialog),
        Request::Window(request::Window {
            id: 5,
            title: "Games",
            border: Border::Fixed,
            maximized: true,
            rect: rect(),
            caption: rect(),
            client: rect(),
            active: true,
            blocked: false,
            hovered: Some((-1, 1)),
            pressed: None,
        }),
        Request::EndWindow,
        Request::DragOutline(rect()),
    ]
}

/// Requests that work also while nothing is drawn, and those about the keyboard.
fn services() -> Vec<Request<'static>> {
    let mut requests = vec![
        Request::Pressed(Modifiers::COMMAND, Key::Char('Ä')),
        Request::Held(Key::Function(12)),
        Request::Events,
        Request::Copy("text"),
        Request::RepaintAfter(0.5),
        Request::Time,
        Request::Seed,
        Request::Version,
        Request::Find("ledger"),
        Request::Fork,
        Request::ReserveCall,
        Request::ListFiles("txt"),
        Request::ReadFile("a.txt"),
        Request::WriteFile {
            name: "a.txt",
            text: "b",
        },
        Request::RemoveFile("a.txt"),
        Request::Resource,
        Request::Play {
            rate: 11_025,
            samples: &[128, 0, 255],
        },
    ];
    requests.extend(Key::NAMED.map(Request::Held));

    requests
}

/// Answers to all requests.
fn answers() -> Vec<Answer> {
    let dragged = |drag| {
        Answer::Interaction(Interaction {
            hovered: true,
            held: false,
            secondary_clicked: true,
            clicks: 2,
            drag,
            position: Some(pos2(1.0, 2.0)),
        })
    };
    let operations = vec![
        Operation::Restore,
        Operation::Minimize,
        Operation::ToggleMaximized,
        Operation::Close,
        Operation::TaskList,
        Operation::Drag(Grip::Caption, vec2(1.0, 2.0)),
        Operation::Drag(Grip::Border((0, -1)), vec2(1.0, 2.0)),
        Operation::Drop,
    ];
    let events = vec![
        Event::Text("a".into()),
        Event::Key(Modifiers::SHIFT, Key::Enter),
        Event::Copy,
        Event::Cut,
        Event::Paste("b".into()),
    ];
    let time = LocalTime {
        year: -2026,
        month: 12,
        day: 31,
        hour: 23,
        minute: 59,
        second: 58,
        millisecond: 999,
    };

    vec![
        Answer::Done,
        Answer::Flag(true),
        Answer::Width(2.5),
        dragged(Drag::None),
        dragged(Drag::Started),
        dragged(Drag::Moving),
        dragged(Drag::Stopped),
        Answer::Text(Some("a".into())),
        Answer::TextArea {
            text: Some("a".into()),
            selection: [1, 200],
        },
        Answer::Picked(Some(Picked {
            index: 200,
            confirmed: true,
        })),
        Answer::View(View {
            visible: rect(),
            origin: pos2(1.0, 2.0),
        }),
        Answer::Chosen(Some((1, 200))),
        Answer::Events(events),
        Answer::Time(time),
        Answer::Seed(u64::MAX),
        Answer::Position(None),
        Answer::Operations(operations),
        Answer::Peers(vec![Peer::DESKTOP, peer()]),
        Answer::Call(Some(CallId(5))),
        Answer::Files(Ok(vec!["a.txt".into()])),
        Answer::Files(Err("damaged".into())),
        Answer::File(Ok(None)),
        Answer::File(Err("damaged".into())),
        Answer::Written(Ok(())),
        Answer::Written(Err("full".into())),
        Answer::Resource(Some(vec![1, 200])),
        Answer::Resource(None),
    ]
}

/// The answer to a call without a result.
fn failure(error: CallError) -> Response {
    Response {
        id: CallId(300),
        data: Err(error),
    }
}

/// What the desktop wants from a module.
fn calls() -> Vec<Call> {
    let message = Message {
        from: peer(),
        topic: Topic(500),
        data: vec![1, 200],
    };
    let invocation = Invocation {
        from: peer(),
        id: CallId(300),
        method: "example:ledger/totals#total".into(),
        data: vec![1, 200],
    };
    let frame = Frame {
        size: vec2(3.0, 4.0),
        active: true,
        can_paste: false,
        time: 1.5,
        pointer: Pointer {
            position: Some(pos2(1.0, 2.0)),
            origin: None,
            held: true,
            pressed: false,
            released: true,
        },
    };
    let typed = Reply::Text {
        text: "a".into(),
        checked: true,
    };

    vec![
        Call::Start(Some(peer())),
        Call::Started(1),
        Call::Show(200, frame),
        Call::Reply(1, Reply::Dismissed),
        Call::Reply(1, Reply::Yes),
        Call::Reply(1, Reply::No),
        Call::Reply(1, Reply::File("a.txt".into())),
        Call::Reply(1, typed),
        Call::Message(1, message),
        Call::Invoke(1, invocation),
        Call::Response(1, failure(CallError::Gone)),
        Call::Response(1, failure(CallError::Busy)),
        Call::Response(1, failure(CallError::Unknown)),
        Call::Response(1, failure(CallError::Refused("no".into()))),
        Call::Disconnect(1, peer()),
        Call::Close(1),
        Call::Drop(1),
    ]
}

/// A window with everything.
fn window() -> Window {
    Window {
        program: 1,
        title: "Chess".into(),
        icon: Image::new("0F\n.."),
        layout: Layout {
            border: Border::Sizable,
            client: vec2(3.0, 4.0),
            min_client: vec2(1.0, 2.0),
        },
        service: Some("chess".into()),
    }
}

/// What a module wants.
fn effects() -> Vec<Effect> {
    vec![
        Effect::Open(window()),
        Effect::AskFile(FileQuery {
            extension: "txt".into(),
            save_as: Some("a".into()),
        }),
        Effect::Post {
            to: peer(),
            topic: Topic(500),
            data: vec![1, 200],
        },
        Effect::Call {
            to: peer(),
            id: CallId(300),
            method: "example".into(),
            data: vec![1, 200],
        },
        Effect::Respond {
            id: CallId(300),
            data: Ok(vec![1, 200]),
        },
        Effect::Reply(Reply::Yes),
        Effect::Resize(vec2(3.0, 4.0)),
        Effect::Minimize,
        Effect::Close,
        Effect::Kill(peer()),
        Effect::Launch(window()),
        Effect::Dismiss(300),
        Effect::Raise(300),
    ]
}

/// Checks the functions of the desktop.
fn check_methods(reader: &mut Reader) {
    let program = Program {
        id: 300,
        group: "Games".into(),
        name: "Chess".into(),
        icon: Image::new("0F\n.."),
    };
    let task = Task {
        peer: peer(),
        title: "Worker 1".into(),
        owner: Some(Peer::DESKTOP),
    };

    reader.check_method(shell::PROGRAMS, &300, &vec![program]);
    reader.check_method(shell::RUN, &300, &peer());
    reader.check_method(shell::WINDOWS, &Vec::new(), &vec![task]);
    reader.check_method(shell::SWITCH_TO, &peer(), &());
    reader.check_method(shell::END, &peer(), &());
    reader.check_method(shell::CASCADE, &(), &());
    reader.check_method(shell::TILE, &(), &());
    reader.check_method(shell::EXIT, &(), &());
    let make = NewProgram {
        name: "Chess".into(),
        resource: vec![1, 200],
    };
    reader.check_method(shell::MAKE, &make, &peer());
}

/// The description and the types in Rust have the same contents, in both directions.
#[test]
fn description_is_complete() {
    let mut reader = Reader::new();

    for requests in [drawing(), components(), windows(), services()] {
        for request in requests {
            reader.check("host/request", &request);
        }
    }
    for answer in answers() {
        reader.check("host/answer", &answer);
    }
    for call in calls() {
        reader.check("program/call", &call);
    }
    for effect in effects() {
        reader.check("program/effect", &effect);
    }
    for closing in [Closing::Close, Closing::Minimize, Closing::Keep] {
        let outcome = Outcome {
            title: "Chess".into(),
            effects: effects(),
            closing: Some(closing),
        };
        reader.check("program/outcome", &outcome);
    }
    check_methods(&mut reader);

    reader.assert_complete();
}

/// Nothing was added in Rust alone.
#[test]
fn types_have_no_other_cases() {
    let reader = Reader::new();

    reader.check_last::<Request<'_>>("host/request");
    reader.check_last::<Answer>("host/answer");
    reader.check_last::<Operation>("host/operation");
    reader.check_last::<Edit>("host/edit");
    reader.check_last::<Bars>("host/bars");
    reader.check_last::<Call>("program/call");
    reader.check_last::<Effect>("program/effect");
    reader.check_last::<Reply>("program/reply");
    reader.check_last::<Closing>("program/closing");
    reader.check_last::<CallError>("messages/call-error");
    reader.check_last::<Event>("input/event");
    reader.check_last::<Key>("input/key");
    reader.check_last::<Role>("input/role");
    reader.check_last::<Sense>("input/sense");
    reader.check_last::<Cursor>("input/cursor");
    reader.check_last::<Drag>("input/drag");
    reader.check_last::<Border>("geometry/border");
    reader.check_last::<Grip>("geometry/grip");
}
