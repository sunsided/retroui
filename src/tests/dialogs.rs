//! Dialogs by keyboard, and what screen readers know about them.

use super::*;

/// Presses the tabulator until something with this label has the keyboard.
fn tab_to(harness: &mut Harness<App>, label: &str) {
    for _ in 0..10 {
        press(harness, Modifiers::NONE, Key::Tab);

        if harness.get_by_label(label).is_focused() {
            return;
        }
    }

    panic!("{label} cannot be reached");
}

/// The tabulator reaches all controls. The space bar and Enter press what has the keyboard, and the
/// text field gets it back.
#[test]
fn controls_by_keyboard() {
    let mut harness = desktop(vec2(1024.0, 768.0));
    launch(&mut harness, "Notepad");
    type_text(&mut harness, "one ONE");
    press(&mut harness, Modifiers::COMMAND, Key::Home);

    press(&mut harness, Modifiers::COMMAND, Key::F);
    tab_to(&mut harness, "Match Case");
    press(&mut harness, Modifiers::NONE, Key::Space);
    let check = harness.get_by_label("Match Case");
    let toggled = check.accesskit_node().toggled();
    assert_eq!(toggled, Some(eframe::egui::accesskit::Toggled::True));

    for _ in 0..3 {
        press(&mut harness, Modifiers::NONE, Key::Tab);
    }
    type_text(&mut harness, "ONE");
    assert!(shows_text(&harness, "ONE"));
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(!exists(&harness, "Match Case"));

    press(&mut harness, Modifiers::COMMAND, Key::S);
    type_text(&mut harness, "cancelled");
    tab_to(&mut harness, "Cancel");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(!exists(&harness, "Cancel"));
    assert_eq!(storage::read("cancelled.txt"), Ok(None));

    // The editor has the keyboard again, and not the button that is gone.
    type_text(&mut harness, "!");
    assert!(exists(&harness, "Notepad - (Untitled)"));
}

/// Screen readers read a message box aloud. It has no text field, but the tabulator still reaches
/// its buttons.
#[test]
fn message_box_by_keyboard() {
    let mut harness = desktop(vec2(1024.0, 768.0));
    launch(&mut harness, "Notepad");
    type_text(&mut harness, "hello");
    press(&mut harness, Modifiers::CTRL, Key::F4);
    let question = harness.get_by_label("(Untitled) has changed. Save the changes?");
    let live = question.accesskit_node().live();
    assert_eq!(
        live,
        eframe::egui::accesskit::Live::Polite,
        "It is read aloud"
    );

    tab_to(&mut harness, "No");
    press(&mut harness, Modifiers::NONE, Key::Space);
    assert!(!exists(&harness, "Notepad - (Untitled)"));
}

/// Keys belong to the active window, and Enter never presses what was only clicked.
#[test]
fn buttons_leave_the_keyboard_alone() {
    let mut harness = desktop(vec2(1024.0, 768.0));
    launch(&mut harness, "Calculator");
    let seven = find(&harness, "7").center();
    click(&mut harness, seven, 1);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(exists(&harness, "7."));

    tab_to(&mut harness, "8");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(
        exists(&harness, "8."),
        "Enter is not taken for the equals sign"
    );

    // Another window becomes active.
    press(&mut harness, Modifiers::CTRL, Key::F6);
    press(&mut harness, Modifiers::NONE, Key::Space);
    assert!(exists(&harness, "8."));
}

/// Screen readers get to know the question, and files can be deleted after one.
#[test]
fn files_can_be_deleted() {
    storage::write("old.txt", "old").unwrap();
    storage::write("new.txt", "new").unwrap();
    let mut harness = desktop(vec2(1024.0, 768.0));
    launch(&mut harness, "Notepad");
    press(&mut harness, Modifiers::ALT, Key::F);
    press(&mut harness, Modifiers::NONE, Key::O);
    let delete = find(&harness, "Delete...").center();

    click(&mut harness, delete, 1);
    assert!(exists(&harness, "There is no such file."));

    type_text(&mut harness, "old");
    click(&mut harness, delete, 1);
    assert!(exists(&harness, "Delete OLD.TXT?"));
    press(&mut harness, Modifiers::NONE, Key::Escape);
    assert_eq!(storage::read("old.txt"), Ok(Some("old".into())));

    click(&mut harness, delete, 1);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert_eq!(storage::read("old.txt"), Ok(None));
    assert!(!exists(&harness, "old.txt"));
    assert!(exists(&harness, "new.txt"));

    // Enter in the dialog still means to open the file.
    type_text(&mut harness, "new");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(exists(&harness, "Notepad - NEW.TXT"));
}
