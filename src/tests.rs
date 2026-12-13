//! Drives the whole desktop without a window, through the same input and accessibility tree as
//! a user.

mod dialogs;
mod games;
mod menus;
mod messages;
mod minesweeper;
mod paintbrush;
mod program_manager;
mod solitaire;
mod windows;

use std::{
    ops::{Deref, DerefMut},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use eframe::egui::{
    DroppedFile, Event, Key, Modifiers, PointerButton, Pos2, Rect, UiBuilder, Vec2, vec2,
};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use retroui_app::Application;
use retroui_wm::WindowId;

use crate::{
    app::App,
    hosted::Hosted,
    program::{Program, Shell},
    storage, theme,
};

/// A desktop of the given size, right after the start.
pub fn desktop(size: Vec2) -> Harness<'static, App> {
    let mut harness = Harness::builder()
        .with_size(size)
        .with_step_dt(1.0 / 60.0)
        .build_eframe(|cc| App::new(&cc.egui_ctx));
    harness.run_steps(3);

    harness
}

/// Lets tests look into a program.
impl<A> Deref for Hosted<A> {
    type Target = A;

    fn deref(&self) -> &A {
        &self.application
    }
}

/// Lets tests change a program.
impl<A> DerefMut for Hosted<A> {
    fn deref_mut(&mut self) -> &mut A {
        &mut self.application
    }
}

/// A program that fills the whole screen and whose requests to the desktop are ignored.
pub fn program<A: Application>(program: A) -> Harness<'static, Hosted<A>> {
    let window = WindowId::next();
    let size = program.layout().client;
    let mut harness = Harness::builder()
        .with_size(size)
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(
            move |ui, program: &mut Hosted<A>| {
                // The fonts are there from the second frame on.
                if ui.ctx().cumulative_pass_nr() == 0 {
                    theme::install(ui.ctx());
                    return;
                }

                let mut shell = Shell {
                    window,
                    active: true,
                    tasks: &[],
                    services: Rc::default(),
                    commands: Vec::new(),
                };
                let screen = ui.ctx().content_rect();
                let mut ui = ui.new_child(UiBuilder::new().max_rect(screen));
                program.ui(&mut ui, &mut shell);
            },
            Hosted::new(Box::new(program)),
        );
    harness.run_steps(3);

    harness
}

/// A file that only exists in the test.
#[derive(Debug)]
struct File {
    /// Its name.
    name: PathBuf,
    /// Its contents.
    bytes: Vec<u8>,
}

impl DroppedFile for File {
    fn path(&self) -> &Path {
        &self.name
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(self.bytes.clone())
    }
}

/// Drops a file on the desktop.
pub fn drop_file(harness: &mut Harness<'static, App>, name: &str, bytes: &[u8]) {
    harness.input_mut().dropped_files.push(Arc::new(File {
        name: name.into(),
        bytes: bytes.into(),
    }));
    harness.run_steps(5);
}

/// A module as `task module:build` makes it.
pub fn module(name: &str) -> Vec<u8> {
    let folder = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/target/wasm32-unknown-unknown/release"
    );

    std::fs::read(format!("{folder}/{name}.wasm")).expect("run `task module:build` first")
}

/// Presses or releases the primary button.
pub fn button<S>(harness: &mut Harness<S>, position: Pos2, pressed: bool) {
    harness.event(Event::PointerMoved(position));
    harness.event(Event::PointerButton {
        pos: position,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    harness.run_steps(1);
}

/// Clicks `count` times in quick succession, long enough after any click before.
pub fn click<S>(harness: &mut Harness<S>, position: Pos2, count: usize) {
    harness.run_steps(40);

    for _ in 0..count {
        button(harness, position, true);
        button(harness, position, false);
        // As slow as a person, so that whatever the first click opens is in place.
        harness.run_steps(6);
    }

    harness.run_steps(3);
}

/// Drags from one place to another.
pub fn drag<S>(harness: &mut Harness<S>, from: Pos2, to: Pos2) {
    button(harness, from, true);
    harness.event(Event::PointerMoved(from + (to - from) / 2.0));
    harness.run_steps(1);
    harness.event(Event::PointerMoved(to));
    harness.run_steps(1);
    button(harness, to, false);
    harness.run_steps(3);
}

/// Presses a key together with `modifiers`.
pub fn press<S>(harness: &mut Harness<S>, modifiers: Modifiers, key: Key) {
    harness.key_press_modifiers(modifiers, key);
    harness.run_steps(3);
}

/// Where the only widget with this label is.
pub fn find<S>(harness: &Harness<S>, label: &str) -> Rect {
    harness.get_by_label(label).rect()
}

/// Whether there is a widget with this label.
pub fn exists<S>(harness: &Harness<S>, label: &str) -> bool {
    harness.query_all_by_label(label).count() > 0
}

/// Starts a program from its group, calculates by keyboard and mouse, and closes the window.
#[test]
fn calculator_from_start_to_close() {
    let mut harness = desktop(vec2(1024.0, 768.0));
    let icon = find(&harness, "Calculator").center();
    click(&mut harness, icon, 2);

    harness.event(Event::Text("2+3".into()));
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(exists(&harness, "5."));

    let seven = find(&harness, "7").center();
    click(&mut harness, seven, 1);
    assert!(exists(&harness, "7."));

    press(&mut harness, Modifiers::CTRL, Key::F4);
    assert!(!exists(&harness, "7."));
    assert!(exists(&harness, "Program Manager"));
}

/// Opens a menu by keyboard, and ends the session through the dialog.
#[test]
fn exit_by_keyboard() {
    let mut harness = desktop(vec2(1024.0, 768.0));
    press(&mut harness, Modifiers::ALT, Key::F);
    assert!(exists(
        &harness,
        concat!("Exit ", env!("CARGO_PKG_NAME"), "...")
    ));

    press(&mut harness, Modifiers::NONE, Key::X);
    assert!(exists(&harness, "Cancel"));

    press(&mut harness, Modifiers::NONE, Key::Escape);
    assert!(!exists(&harness, "Cancel"));
    assert!(exists(&harness, "Program Manager"));

    press(&mut harness, Modifiers::CTRL, Key::F4);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(!exists(&harness, "Program Manager"));
}

/// Pressing a menu title, dragging to an entry and releasing there chooses the entry.
#[test]
fn menu_by_press_drag_release() {
    let mut harness = desktop(vec2(1024.0, 768.0));
    let title = find(&harness, "Help").center();
    button(&mut harness, title, true);
    harness.run_steps(3);

    let entry = find(&harness, "About Program Manager...").center();
    harness.event(Event::PointerMoved(entry));
    harness.run_steps(1);
    button(&mut harness, entry, false);
    harness.run_steps(3);

    assert!(exists(&harness, "OK"));
}

/// The title bar moves a window, the border resizes it.
#[test]
fn move_and_resize() {
    let mut harness = desktop(vec2(1024.0, 768.0));
    let before = find(&harness, "Program Manager");

    let grip = before.center();
    drag(&mut harness, grip, grip + vec2(100.0, 50.0));
    let moved = find(&harness, "Program Manager");
    assert_eq!(moved, before.translate(vec2(100.0, 50.0)));

    // Two pixels outside of the caption is the right border, some way below the corner mark.
    let border = moved.right_bottom() + vec2(2.0, 60.0);
    drag(&mut harness, border, border + vec2(40.0, 0.0));
    let resized = find(&harness, "Program Manager");
    assert_eq!(resized.width(), moved.width() + 40.0);
    assert_eq!(resized.min, moved.min);
}

/// On a phone everything moves into view, and back once there is room.
#[test]
fn follows_the_window_size() {
    let mut harness = desktop(vec2(1024.0, 768.0));
    let before = find(&harness, "Program Manager");

    harness.set_size(vec2(320.0, 400.0));
    harness.run_steps(3);
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(320.0, 400.0));
    for label in ["Program Manager", "Help", "Calculator", "Clock"] {
        assert!(screen.contains_rect(find(&harness, label)), "{label}");
    }

    harness.set_size(vec2(1024.0, 768.0));
    harness.run_steps(3);
    assert_eq!(find(&harness, "Program Manager"), before);
}

/// A double click on the desktop opens the Task List, which lists and closes windows.
#[test]
fn task_list_ends_tasks() {
    let mut harness = desktop(vec2(1024.0, 768.0));
    let icon = find(&harness, "Calculator").center();
    click(&mut harness, icon, 2);
    click(&mut harness, Pos2::new(1000.0, 700.0), 2);

    let line = harness
        .get_all_by_label("Calculator")
        .find(|node| node.accesskit_node().role() == eframe::egui::accesskit::Role::ListItem)
        .expect("the calculator is listed")
        .rect()
        .center();
    click(&mut harness, line, 1);
    let end_task = find(&harness, "End Task").center();
    click(&mut harness, end_task, 1);

    assert!(!exists(&harness, "End Task"));
    assert!(!exists(&harness, "sqrt"));
}

/// A minimized window comes back to its place by a double click on its icon, even though the
/// first of the two clicks opens the control menu.
#[test]
fn minimize_and_restore_by_icon() {
    let mut harness = desktop(vec2(1024.0, 768.0));
    let before = find(&harness, "Program Manager");

    // The group inside has the same buttons, but the outer window is drawn first.
    let minimize = harness
        .get_all_by_label("Minimize")
        .map(|node| node.rect())
        .min_by(|a, b| a.top().total_cmp(&b.top()))
        .expect("there is a minimize button");
    click(&mut harness, minimize.center(), 1);
    let icon = find(&harness, "Program Manager");
    assert!(icon.bottom() >= 760.0, "the icon is at the bottom");

    click(&mut harness, icon.center(), 1);
    for entry in ["Restore", "Switch To..."] {
        assert!(!find(&harness, entry).intersects(icon), "{entry}");
    }
    press(&mut harness, Modifiers::NONE, Key::Escape);

    click(&mut harness, icon.center(), 2);
    assert_eq!(find(&harness, "Program Manager"), before);
    assert!(!exists(&harness, "Restore"));
}

/// Double clicks on the title bar maximize and restore, on the control box they close.
#[test]
fn double_clicks_on_the_frame() {
    let mut harness = desktop(vec2(1024.0, 768.0));
    let before = find(&harness, "Program Manager");

    click(&mut harness, before.center(), 2);
    let maximized = find(&harness, "Program Manager");
    assert_eq!(maximized.min, Pos2::ZERO);
    assert_eq!(maximized.width(), 1024.0);

    click(&mut harness, maximized.center(), 2);
    assert_eq!(find(&harness, "Program Manager"), before);

    let icon = find(&harness, "Calculator").center();
    click(&mut harness, icon, 2);
    let key = find(&harness, "sqrt");
    let caption = harness
        .get_all_by_label("Calculator")
        .find(|node| node.accesskit_node().role() == eframe::egui::accesskit::Role::TitleBar)
        .expect("the calculator has a title bar")
        .rect();
    assert!(caption.bottom() < key.top());
    click(&mut harness, caption.left_center() + vec2(9.0, 0.0), 2);
    assert!(!exists(&harness, "sqrt"));
}

/// Types a text.
fn type_text<S>(harness: &mut Harness<S>, text: &str) {
    harness.event(Event::Text(text.into()));
    harness.run_steps(3);
}

/// Whether a text field contains exactly this text.
fn shows_text<S>(harness: &Harness<S>, text: &str) -> bool {
    harness.query_all_by_value(text).count() > 0
}

/// Starts a program by a double click on its icon.
fn launch(harness: &mut Harness<App>, name: &str) {
    let icon = find(harness, name).center();
    click(harness, icon, 2);
}

/// A text is saved under a new name, and survives every way to lose it: closing the window
/// asks, cancelling keeps the window, and the file can be opened again.
#[test]
fn notepad_keeps_texts() {
    let mut harness = desktop(vec2(1024.0, 768.0));
    launch(&mut harness, "Notepad");
    type_text(&mut harness, "Hello");
    press(&mut harness, Modifiers::COMMAND, Key::S);
    type_text(&mut harness, "flow");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(exists(&harness, "Notepad - FLOW.TXT"));
    assert_eq!(storage::read("flow.txt"), Ok(Some("Hello".into())));

    // The cursor is still behind the text.
    type_text(&mut harness, " there");
    press(&mut harness, Modifiers::CTRL, Key::F4);
    assert!(exists(&harness, "Yes"));
    press(&mut harness, Modifiers::NONE, Key::Escape);
    assert!(exists(&harness, "Notepad - FLOW.TXT"));

    press(&mut harness, Modifiers::CTRL, Key::F4);
    press(&mut harness, Modifiers::NONE, Key::Y);
    assert!(!exists(&harness, "Notepad - FLOW.TXT"));
    assert_eq!(storage::read("flow.txt"), Ok(Some("Hello there".into())));

    launch(&mut harness, "Notepad");
    press(&mut harness, Modifiers::ALT, Key::F);
    press(&mut harness, Modifiers::NONE, Key::O);
    type_text(&mut harness, "flow");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(exists(&harness, "Notepad - FLOW.TXT"));
    assert!(shows_text(&harness, "Hello there"));
}

/// Choosing from menus and dialogs by letter does not type the letters into the text.
#[test]
fn letters_for_menus_are_not_typed() {
    // Both events come in the same frame, as they do outside of tests.
    let letter = |harness: &mut Harness<App>, key: Key| {
        harness.input_mut().events.extend([
            Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            },
            Event::Text(key.name().to_lowercase()),
        ]);
        harness.run_steps(3);
    };
    let mut harness = desktop(vec2(1024.0, 768.0));
    launch(&mut harness, "Notepad");
    type_text(&mut harness, "text");

    press(&mut harness, Modifiers::ALT, Key::F);
    letter(&mut harness, Key::A);
    press(&mut harness, Modifiers::NONE, Key::Escape);
    assert!(shows_text(&harness, "text"));

    press(&mut harness, Modifiers::CTRL, Key::F4);
    letter(&mut harness, Key::Y);
    type_text(&mut harness, "letters");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert_eq!(storage::read("letters.txt"), Ok(Some("text".into())));
}

/// Names and texts may use any script, and all of it can be displayed.
#[test]
fn files_in_any_script() {
    let name = "Größe, Ελλάδα и 日記 🙂";
    let text = "żółć €5 – „Ω“ שלום 你好 🚀";
    let mut harness = desktop(vec2(1024.0, 768.0));
    launch(&mut harness, "Notepad");
    type_text(&mut harness, text);
    press(&mut harness, Modifiers::COMMAND, Key::S);
    type_text(&mut harness, name);
    press(&mut harness, Modifiers::NONE, Key::Enter);

    assert!(exists(&harness, &format!("Notepad - {name}.txt")));
    let file = storage::read(&format!("{name}.txt"));
    assert_eq!(file, Ok(Some(text.into())));

    let shown = format!("{name}{text}");
    let font = theme::system_font();
    assert!(
        harness
            .ctx
            .fonts_mut(|fonts| fonts.has_glyphs(&font, &shown))
    );
}

/// Saving over an existing file asks first.
#[test]
fn existing_files_are_not_replaced_silently() {
    storage::write("kept.txt", "old").unwrap();
    let mut harness = desktop(vec2(1024.0, 768.0));
    launch(&mut harness, "Notepad");
    type_text(&mut harness, "new");
    press(&mut harness, Modifiers::COMMAND, Key::S);
    type_text(&mut harness, "kept");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert_eq!(
        harness.query_all_by_label("OK").count(),
        2,
        "the question is above the dialog"
    );
    press(&mut harness, Modifiers::NONE, Key::Escape);
    assert_eq!(storage::read("kept.txt"), Ok(Some("old".into())));

    press(&mut harness, Modifiers::NONE, Key::Enter);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert_eq!(storage::read("kept.txt"), Ok(Some("new".into())));
}

/// The session does not end while a text is unsaved, unless the user gives it up.
#[test]
fn unsaved_changes_hold_the_exit() {
    let mut harness = desktop(vec2(1024.0, 768.0));
    launch(&mut harness, "Notepad");
    type_text(&mut harness, "precious");

    for (answer, stays) in [(Key::Escape, true), (Key::N, false)] {
        press(&mut harness, Modifiers::CTRL, Key::F6);
        press(&mut harness, Modifiers::ALT, Key::F);
        press(&mut harness, Modifiers::NONE, Key::X);
        press(&mut harness, Modifiers::NONE, Key::Enter);
        assert!(exists(&harness, "Yes"));

        press(&mut harness, Modifiers::NONE, answer);
        assert_eq!(exists(&harness, "Program Manager"), stays);
        assert_eq!(exists(&harness, "Notepad - (Untitled)"), stays);
    }
}

/// The search selects what it finds, so that typing replaces it.
#[test]
fn notepad_finds_text() {
    let mut harness = desktop(vec2(1024.0, 768.0));
    launch(&mut harness, "Notepad");
    type_text(&mut harness, "one two one two");
    press(&mut harness, Modifiers::COMMAND, Key::Home);
    press(&mut harness, Modifiers::COMMAND, Key::F);
    type_text(&mut harness, "TWO");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    press(&mut harness, Modifiers::NONE, Key::F3);
    type_text(&mut harness, "three");
    assert!(shows_text(&harness, "one two one three"));

    press(&mut harness, Modifiers::NONE, Key::F3);
    assert!(exists(&harness, "OK"), "nothing is left to find");
}

/// Every program starts and closes on a phone as well as on a large screen.
#[test]
fn all_programs_start() {
    for size in [vec2(360.0, 640.0), vec2(1600.0, 1000.0)] {
        for name in [
            "Notepad",
            "Paintbrush",
            "Minesweeper",
            "Solitaire",
            "Reversi",
            "Mastermind",
            "Dungeon",
        ] {
            let mut harness = desktop(size);
            harness.get_by_label(name).scroll_to_me();
            harness.run_steps(3);
            launch(&mut harness, name);
            assert!(
                exists(&harness, "Game") || exists(&harness, "Edit"),
                "{name}"
            );

            press(&mut harness, Modifiers::CTRL, Key::F4);
            assert!(
                !exists(&harness, "Game") && !exists(&harness, "Edit"),
                "{name}"
            );
        }
    }
}
