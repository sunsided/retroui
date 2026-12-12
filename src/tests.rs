//! Drives the whole desktop without a window, through the same input and accessibility tree as
//! a user.

use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use crate::app::App;

/// A desktop of the given size, right after the start.
fn desktop(size: Vec2) -> Harness<'static, App> {
    let mut harness = Harness::builder()
        .with_size(size)
        .with_step_dt(1.0 / 60.0)
        .build_eframe(|cc| App::new(&cc.egui_ctx));
    harness.run_steps(3);

    harness
}

/// Presses or releases the primary button.
fn button(harness: &mut Harness<App>, position: Pos2, pressed: bool) {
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
fn click(harness: &mut Harness<App>, position: Pos2, count: usize) {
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
fn drag(harness: &mut Harness<App>, from: Pos2, to: Pos2) {
    button(harness, from, true);
    harness.event(Event::PointerMoved(from + (to - from) / 2.0));
    harness.run_steps(1);
    harness.event(Event::PointerMoved(to));
    harness.run_steps(1);
    button(harness, to, false);
    harness.run_steps(3);
}

/// Presses a key together with `modifiers`.
fn press(harness: &mut Harness<App>, modifiers: Modifiers, key: Key) {
    harness.key_press_modifiers(modifiers, key);
    harness.run_steps(3);
}

/// Where the only widget with this label is.
fn find(harness: &Harness<App>, label: &str) -> Rect {
    harness.get_by_label(label).rect()
}

/// Whether there is a widget with this label.
fn exists(harness: &Harness<App>, label: &str) -> bool {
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
