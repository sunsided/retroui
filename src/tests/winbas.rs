//! Visual Basic itself, from the file to the finished program.

use super::*;

/// A program that counts clicks.
const COUNTER: &str = "Begin Form Form1
  Caption = \"Counter\"
  Width = 200
  Height = 100
  Begin CommandButton Command1
    Caption = \"More\"
    Left = 10
    Top = 10
  End
End

Sub Command1_Click ()
  Static Count
  Count = Count + 1
  Caption = \"Counted\" & Count
End Sub
";

/// Starts Visual Basic and opens the file `demo.bas` with this text.
fn open(text: &str) -> Harness<'static, App> {
    storage::write("demo.bas", text).unwrap();
    let mut harness = desktop(vec2(1280.0, 900.0));
    let icon = find(&harness, "Visual Basic").center();
    click(&mut harness, icon, 2);
    assert!(exists(&harness, "Visual Basic - (Untitled)"));

    press(&mut harness, Modifiers::ALT, Key::F);
    press(&mut harness, Modifiers::NONE, Key::O);
    harness.event(Event::Text("demo".into()));
    harness.run_steps(3);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(exists(&harness, "Visual Basic - DEMO.BAS"));

    harness
}

/// Clicks what has this label.
fn click_on(harness: &mut Harness<'static, App>, label: &str) {
    let place = find(harness, label).center();
    click(harness, place, 1);
}

/// A program runs inside of Visual Basic. The file that is made of it does the same on its own.
#[test]
fn run_and_make() {
    let mut harness = open(COUNTER);
    press(&mut harness, Modifiers::NONE, Key::F5);
    assert!(exists(&harness, "Visual Basic - DEMO.BAS [run]"));
    click_on(&mut harness, "More");
    click_on(&mut harness, "More");
    assert!(exists(&harness, "Counted2"));
    press(&mut harness, Modifiers::ALT, Key::R);
    press(&mut harness, Modifiers::NONE, Key::E);
    assert!(!exists(&harness, "Counted2"));
    assert!(exists(&harness, "Visual Basic - DEMO.BAS"));

    press(&mut harness, Modifiers::ALT, Key::F);
    press(&mut harness, Modifiers::NONE, Key::K);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    harness.run_steps(5);
    assert_eq!(storage::applications(), ["demo.wasm"]);
    assert!(exists(&harness, "Counter"));
    click_on(&mut harness, "More");
    assert!(exists(&harness, "Counted1"));

    // The next start of the desktop knows it.
    let harness = desktop(vec2(1280.0, 900.0));
    assert!(exists(&harness, "Counter"));
}

/// Problems are told, whether the compiler finds them, the machine or the desktop.
#[test]
fn problems() {
    let mut harness = open("Begin Form Form1\nEnd\nSub Form_Load ()\nx = 1 / 0\nEnd Sub");
    press(&mut harness, Modifiers::NONE, Key::F5);
    assert!(exists(
        &harness,
        "Run-time error 11: Division by zero (Line 4)"
    ));
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(exists(&harness, "Visual Basic - DEMO.BAS"));

    press(&mut harness, Modifiers::ALT, Key::F);
    press(&mut harness, Modifiers::NONE, Key::K);
    harness.event(Event::Text("winmine".into()));
    harness.run_steps(3);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    harness.run_steps(5);
    assert!(exists(&harness, "A program of the desktop has this name."));
}
