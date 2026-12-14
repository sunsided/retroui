//! Modules that misbehave.

use std::fmt::Write as _;

use eframe::egui::{Key, Modifiers, vec2};
use egui_kittest::kittest::Queryable as _;

use retroui_app::{CallError, request::MAX_SOUND};

use super::*;
use crate::{app::App, storage, tests};

/// Title of the message after a crash of the module.
const ERROR: &str = "Application Error - EVIL.WASM";

/// A module in text format that exports everything, with these bodies of functions.
fn module(version: &str, handle: &str, more: &str) -> Vec<u8> {
    let text = format!(
        r#"(module
            (import "retroui" "request" (func $request (param i32 i32) (result i32)))
            (import "retroui" "answer" (func $answer (param i32)))
            (memory (export "memory") 1)
            {more}
            (func (export "retroui_version") (result i32) {version})
            (func (export "retroui_buffer") (param i32) (result i32) (i32.const 0))
            (func (export "retroui_handle") (result i64) (local $count i32) {handle}))"#
    );

    wat::parse_str(text).expect("the module is valid")
}

/// Bytes as a string in the text format.
fn escape(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "\\{byte:02x}");
        text
    })
}

/// A module that opens a window at first, and runs `then` in every later call.
fn window(then: &str) -> Vec<u8> {
    worker(then, Vec::new())
}

/// The same, where every later call has these effects.
pub fn worker(then: &str, effects: Vec<Effect>) -> Vec<u8> {
    let window = Window {
        program: 1,
        title: "Evil".into(),
        icon: Image::new("0"),
        layout: Layout::fixed(retroui_app::Border::Fixed, vec2(f32::NAN, 1e30)),
        service: Some("Shell".into()),
    };
    let outcome = |effects| {
        let outcome = Outcome {
            title: "Evil".into(),
            effects,
            closing: None,
        };
        postcard::to_stdvec(&outcome).unwrap()
    };
    let (first, later) = (outcome(vec![Effect::Open(window)]), outcome(effects));
    let seed = postcard::to_stdvec(&Request::Seed).unwrap();
    let data = format!(
        r#"(global $started (mut i32) (i32.const 0))
           (data (i32.const 1000) "{}")
           (data (i32.const 3000) "{}")
           (data (i32.const 0) "{}")"#,
        escape(&first),
        escape(&later),
        escape(&seed)
    );
    let handle = format!(
        "(if (i32.eqz (global.get $started))
            (then
                (global.set $started (i32.const 1))
                (return (i64.const {}))))
         {then}
         (i64.const {})",
        1000_u64 << 32 | first.len() as u64,
        3000_u64 << 32 | later.len() as u64,
    );

    module(&format!("(i32.const {VERSION})"), &handle, &data)
}

/// Drops the module on a desktop and returns that.
fn run(bytes: &[u8]) -> egui_kittest::Harness<'static, App> {
    let mut harness = tests::desktop(vec2(1024.0, 768.0));
    tests::drop_file(&mut harness, "evil.wasm", bytes);

    harness
}

/// Checks that the window is gone and the desktop still works.
fn assert_closed(mut harness: egui_kittest::Harness<'static, App>) {
    assert!(tests::exists(&harness, ERROR));
    assert!(!tests::exists(&harness, "Evil"));

    tests::press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(!tests::exists(&harness, ERROR));
    assert!(tests::exists(&harness, "Program Manager"));
}

/// An honest module with a nonsensical size and icon gets a usable window.
#[test]
fn opens_a_window() {
    let harness = run(&window(""));

    assert!(tests::exists(&harness, "Evil"));
    assert!(!tests::exists(&harness, ERROR));
}

/// Endless loops, traps, lots of work for the desktop and wrong addresses end the program only.
#[test]
fn crashes_stay_inside() {
    for then in [
        "(loop $again (br $again))",
        "unreachable",
        "(loop $again (drop (call $request (i32.const 0) (i32.const 1))) (br $again))",
        "(drop (call $request (i32.const -1) (i32.const -1)))",
        "(drop (call $request (i32.const 65536) (i32.const 1)))",
        "(call $answer (i32.const -1)) (return (i64.const -1))",
        "(return (i64.const -1))",
    ] {
        assert_closed(run(&window(then)));
    }
}

/// A message by the module, with a request at the address 8000.
fn sends(origin: Origin, request: &Request<'_>, then: &str) -> Result<Outcome, wasmi::Error> {
    let bytes = postcard::to_stdvec(request).unwrap();
    let data = format!(r#"(data (i32.const 8000) "{}")"#, escape(&bytes));
    let send = format!(
        "(drop (call $request (i32.const 8000) (i32.const {})))",
        bytes.len()
    );
    let handle = then.replace("SEND", &send);
    let version = format!("(i32.const {VERSION})");

    Instance::new(
        "evil",
        origin,
        module(&version, &handle, &data).into(),
        false,
    )?
    .call(&Call::Start(None))
}

/// The desktop's own work counts as well, so short requests cannot keep it busy.
#[test]
fn requests_cost_time() {
    let is_late = |origin, request: &Request<'_>, then: &str| {
        let result = sends(origin, request, then);
        result.is_err_and(|error| reason(&error) == "It did not respond in time.")
    };
    let list = Request::ListBox {
        id: 0,
        rect: eframe::egui::Rect::ZERO,
        lines: vec![""; 50_000],
        selected: None,
    };

    assert!(is_late(
        Origin::User,
        &Request::Seed,
        "(loop $again SEND (br $again)) (i64.const 0)"
    ));
    assert!(is_late(Origin::User, &list, "SEND (i64.const 0)"));

    // Programs of retroui may do more at once, as they can have unsaved work.
    assert!(!is_late(Origin::Bundle, &list, "SEND (i64.const 0)"));
}

/// A program that refuses to close has to go when it is ended for the second time.
#[test]
fn stubborn_programs_can_be_ended() {
    let keep = postcard::to_stdvec(&Outcome {
        title: "Evil".into(),
        effects: Vec::new(),
        closing: Some(Closing::Keep),
    });
    let keep = keep.unwrap();
    // Writes the outcome over the later one, which is shorter.
    let then = keep
        .iter()
        .enumerate()
        .fold(String::new(), |mut text, (index, byte)| {
            let _ = write!(
                text,
                "(i32.store8 (i32.const {}) (i32.const {byte}))",
                3000 + index
            );
            text
        });
    let place = 3000_u64 << 32 | keep.len() as u64;
    let mut harness = run(&window(&format!("{then} (return (i64.const {place}))")));

    tests::press(&mut harness, Modifiers::CTRL, Key::F4);
    tests::press(&mut harness, Modifiers::CTRL, Key::F4);
    assert!(tests::exists(&harness, "Evil"));

    for is_left in [true, false] {
        tests::click(&mut harness, eframe::egui::pos2(900.0, 700.0), 2);
        let line = harness
            .query_all_by_label("Evil")
            .last()
            .expect("it is listed")
            .rect()
            .center();
        tests::click(&mut harness, line, 1);
        let end = tests::find(&harness, "End Task").center();
        tests::click(&mut harness, end, 1);
        assert_eq!(tests::exists(&harness, "Evil"), is_left);
    }
}

/// Files that are no programs, or for another version, are refused with a reason.
#[test]
fn refuses_other_files() {
    let refusal = |bytes: &[u8]| {
        Loaded::start("evil.wasm", Origin::User, bytes)
            .err()
            .unwrap()
    };

    assert!(refusal(b"MZ").contains("Reason"));
    for version in [OLDEST - 1, VERSION + 1, 999] {
        let module = module(&format!("(i32.const {version})"), "(i64.const 0)", "");
        assert!(refusal(&module).contains(&format!("version {version}")));
    }
    assert!(refusal(&wat::parse_str("(module)").unwrap()).contains("Reason"));
    assert_closed(run(b"MZ"));
}

/// Modules for an older version still run as long as their messages mean the same.
#[test]
fn older_modules_run() {
    let module = module(&format!("(i32.const {OLDEST})"), "(i64.const 0)", "");

    assert!(Instance::new("evil", Origin::User, module.into(), false).is_ok());
}

/// Memory is limited, whether a module starts with it or asks for it later.
#[test]
fn memory_is_limited() {
    let grow = "(if (i32.ne (memory.grow (i32.const 2000)) (i32.const -1)) (then (unreachable)))";
    assert!(tests::exists(&run(&window(grow)), "Evil"));

    let large = wat::parse_str(r#"(module (memory (export "memory") 2000))"#).unwrap();
    assert!(Loaded::start("evil.wasm", Origin::User, &large).is_err());
}

/// A module only reaches its own files and those the user has chosen.
#[test]
fn files_of_others_are_out_of_reach() {
    let instance = Instance::new("evil", Origin::User, window("").into(), false);
    let mut instance = instance.expect("the module is fine");
    let state = instance.store.data_mut();

    storage::write("letter.ini", "private").unwrap();
    storage::write("evil.ini", "own").unwrap();
    let read = |state: &mut State, name| match state.answer(Request::ReadFile(name)) {
        Answer::File(file) => file.ok().flatten(),
        _ => None,
    };

    assert_eq!(read(state, "evil.ini").as_deref(), Some("own"));
    for name in [
        "letter.ini",
        "evil",
        "evil./letter.ini",
        "evil.x/../letter.ini",
        "évil.ini",
    ] {
        assert_eq!(read(state, name), None, "{name}");
    }

    let listed = state.answer(Request::ListFiles("ini"));
    assert!(matches!(listed, Answer::Files(Ok(files)) if files == ["evil.ini"]));
    let write = Request::WriteFile {
        name: "letter.ini",
        text: "",
    };
    assert!(matches!(state.answer(write), Answer::Written(Err(_))));

    state.chosen.push("letter.ini".into());
    assert_eq!(read(state, "letter.ini").as_deref(), Some("private"));
}

/// Impossible numbers never reach egui.
#[test]
fn numbers_are_checked() {
    use eframe::egui::{Pos2, Rect, pos2};
    use retroui_app::Color;

    let fill = |min: Pos2, max: Pos2| Request::Fill(Rect { min, max }, Color::RED);
    assert!(check::is_valid(&fill(pos2(-5.0, 0.0), pos2(1.0, 1.0))));

    for corner in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e9, -1.0] {
        assert!(!check::is_valid(&fill(pos2(0.0, 0.0), pos2(corner, 1.0))));
    }

    for (scale, expected) in [(2.0, true), (1.5, false), (0.0, false), (33.0, false)] {
        let text = Request::Text {
            position: pos2(0.0, 0.0),
            align: eframe::egui::Align2::LEFT_TOP,
            scale,
            text: "",
            color: Color::RED,
        };
        assert_eq!(check::is_valid(&text), expected, "{scale}");
    }

    assert!(check::service("ledger"));
    assert!(check::message(&[0; 1000]));
    let too_long = vec![0; retroui_app::MAX_MESSAGE + 1];
    assert!(!check::message(&too_long));
    assert!(!check::call("", &too_long));
    assert!(!check::call(&"x".repeat(300), &[]));
    assert!(matches!(
        check::result(Ok(too_long)),
        Err(CallError::Refused(_))
    ));

    let lines = format!("{}\n", "0".repeat(32)).repeat(32);
    let icon = |text: &str| check::icon(Image::from(String::from(text)));
    assert_eq!(icon(&lines), Image::from(lines.clone()));
    assert_ne!(
        icon(&lines.replace('\n', "\n\n\n")).key(),
        Image::from(lines).key()
    );

    assert_eq!(check::size(vec2(f32::NAN, -3.0)), vec2(1.0, 1.0));
    assert_eq!(check::size(vec2(1e9, 50.0)), vec2(4096.0, 50.0));
    assert_eq!(check::title("ä".repeat(300)).chars().count(), 200);
}

/// Whether a module runs out of time when it sends a request `count` times.
fn is_late(request: &Request<'_>, count: u32) -> bool {
    let then = format!(
        "(loop $again SEND
            (local.set $count (i32.add (local.get $count) (i32.const 1)))
            (br_if $again (i32.lt_u (local.get $count) (i32.const {count}))))
         (i64.const 0)"
    );
    let result = sends(Origin::User, request, &then);

    result.is_err_and(|error| reason(&error) == "It did not respond in time.")
}

/// Every image goes to the graphics card, however small it is.
#[test]
fn images_cost_time() {
    let image = Request::DefineImage {
        key: 1,
        width: 1,
        pixels: &[0],
    };

    assert!(!is_late(&image, 1000));
    assert!(is_late(&image, 5000));
}

/// Files keep the desktop waiting for the disk, so a module cannot use many of them at once.
#[test]
fn files_cost_time() {
    let write = Request::WriteFile {
        name: "evil.ini",
        text: "",
    };
    for request in [
        write,
        Request::ReadFile("evil.ini"),
        Request::ListFiles("ini"),
        Request::RemoveFile("evil.ini"),
    ] {
        assert!(!is_late(&request, 40), "{request:?}");
        assert!(is_late(&request, 60), "{request:?}");
    }
}

/// The files of a module have a limit, both in size and in number. Those the user has chosen do not.
#[test]
fn files_have_a_limit() {
    let instance = Instance::new("evil", Origin::User, window("").into(), false);
    let mut instance = instance.expect("the module is fine");
    let state = instance.store.data_mut();
    let write = |state: &mut State, name: &str, text: &str| {
        let answer = state.answer(Request::WriteFile { name, text });
        matches!(answer, Answer::Written(Ok(())))
    };
    let large = "x".repeat(MAX_FILES - FILE_SIZE);

    assert!(write(state, "evil.one", &large));
    assert!(write(state, "evil.one", &large), "it replaces itself");
    assert!(write(state, "evil.two", ""));
    assert!(!write(state, "evil.three", ""));
    assert!(!write(state, "evil.two", &large));

    state.chosen.push("evil.two".into());
    assert!(write(state, "evil.two", &large));

    let removed = state.answer(Request::RemoveFile("evil.one"));
    assert!(matches!(removed, Answer::Written(Ok(()))));
    let foreign = state.answer(Request::RemoveFile("letter.ini"));
    assert!(matches!(foreign, Answer::Written(Err(_))));
}

/// What a module wants after it has got a call, if every call has these effects.
fn commands(then: &str, effects: Vec<Effect>) -> Vec<Command> {
    let module = worker(then, effects);
    let mut loaded = Loaded::start("evil.wasm", Origin::User, &module).expect("it can start");
    let mut shell = Shell {
        window: WindowId::next(),
        active: true,
        services: Rc::new([]),
        commands: Vec::new(),
    };
    loaded.on_call(
        Invocation {
            from: Peer::DESKTOP,
            id: CallId(5),
            method: String::new(),
            data: Vec::new(),
        },
        &mut shell,
    );

    shell.commands
}

/// Numbers of calls cannot be made up, as the limit for open calls depends on them. Answers go to
/// the desktop, which knows who has to answer what.
#[test]
fn calls_cannot_be_forged() {
    let forged = Effect::Call {
        to: Peer::DESKTOP,
        id: CallId(1 << 40),
        method: "retroui:desktop/shell#exit".into(),
        data: Vec::new(),
    };
    let answer = Effect::Respond {
        id: CallId(5),
        data: Ok(vec![3]),
    };
    let commands = commands("", vec![forged, answer]);

    assert!(matches!(
        &commands[..],
        [Command::Respond(_, response)]
            if response.id == CallId(5) && response.data == Ok(vec![3])
    ));
}

/// A module that crashes during a call does not answer, but its window goes away. Whoever waits gets
/// to know then.
#[test]
fn crashes_end_calls() {
    let commands = commands("unreachable", Vec::new());

    assert!(matches!(
        &commands[..],
        [Command::Dismiss(_), Command::Launch(_)]
    ));
}

/// Every file that cannot run is reported.
#[test]
fn errors_name_their_file() {
    let mut harness = run(b"MZ");
    tests::drop_file(&mut harness, "bad.wasm", b"MZ");

    assert!(tests::exists(&harness, ERROR));
    assert!(tests::exists(&harness, "Application Error - BAD.WASM"));
}

/// A crash while a menu is open does not leave the keyboard to that menu.
#[test]
fn crash_with_an_open_menu() {
    let menu = Request::MenuBar(vec![retroui_app::request::Menu {
        title: "&Zoo",
        entries: vec![retroui_app::request::Entry {
            label: "Ape",
            shortcut: "",
            enabled: true,
            checked: false,
        }],
    }]);
    let bytes = postcard::to_stdvec(&menu).unwrap();
    let writes = bytes
        .iter()
        .enumerate()
        .fold(String::new(), |mut text, (index, byte)| {
            let _ = write!(
                text,
                "(i32.store8 (i32.const {}) (i32.const {byte}))",
                8000 + index
            );
            text
        });
    let then = format!(
        "{writes}
         (global.set $started (i32.add (global.get $started) (i32.const 1)))
         (if (i32.gt_u (global.get $started) (i32.const 30)) (then unreachable))
         (drop (call $request (i32.const 8000) (i32.const {})))",
        bytes.len()
    );
    let mut harness = run(&window(&then));

    tests::press(&mut harness, Modifiers::ALT, Key::Z);
    assert!(tests::exists(&harness, "Ape"));
    harness.run_steps(40);
    assert_closed(harness);
}

/// A module cannot cover the desktop with windows, and can close them by the numbers of their programs.
#[test]
fn windows_are_limited() {
    let window = Window {
        program: 7,
        title: "More".into(),
        icon: Image::new("0"),
        layout: Layout::fixed(retroui_app::Border::Fixed, vec2(50.0, 50.0)),
        service: None,
    };
    let count = |effects| {
        let mut harness = run(&worker("", effects));
        harness.run_steps(MAX_WINDOWS + 10);
        // After its first call, each window has this title.
        harness.query_all_by_label("Evil").count()
    };

    assert_eq!(count(vec![Effect::Launch(window)]), MAX_WINDOWS);
    assert_eq!(count(vec![Effect::Dismiss(1)]), 0);
}

/// Sounds have a limit, and a rate that all devices can play.
#[test]
fn sounds_are_checked() {
    let is_valid = |rate, count| {
        let samples = vec![128; count];
        check::is_valid(&Request::Play {
            rate,
            samples: &samples,
        })
    };

    assert!(is_valid(8000, 0) && is_valid(48_000, MAX_SOUND));
    assert!(!is_valid(0, 1) && !is_valid(7999, 1) && !is_valid(u32::MAX, 1));
    assert!(!is_valid(8000, MAX_SOUND + 1));
}
