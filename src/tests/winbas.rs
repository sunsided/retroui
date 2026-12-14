//! Basic Workshop itself, from the file to the finished program.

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

/// Starts Basic Workshop and opens the file `demo.bas` with this text.
fn open(text: &str) -> Harness<'static, App> {
    storage::write("demo.bas", text).unwrap();
    let mut harness = desktop(vec2(1280.0, 900.0));
    let icon = find(&harness, "Basic Workshop").center();
    click(&mut harness, icon, 2);
    assert!(exists(&harness, "Basic Workshop - (Untitled)"));

    press(&mut harness, Modifiers::ALT, Key::F);
    press(&mut harness, Modifiers::NONE, Key::O);
    harness.event(Event::Text("demo".into()));
    harness.run_steps(3);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(exists(&harness, "Basic Workshop - DEMO.BAS"));

    harness
}

/// Clicks what has this label.
fn click_on(harness: &mut Harness<'static, App>, label: &str) {
    let place = find(harness, label).center();
    click(harness, place, 1);
}

/// A program runs inside of Basic Workshop. The file that is made of it does the same on its own.
#[test]
fn run_and_make() {
    let mut harness = open(COUNTER);
    press(&mut harness, Modifiers::NONE, Key::F5);
    assert!(exists(&harness, "Basic Workshop - DEMO.BAS [run]"));
    click_on(&mut harness, "More");
    click_on(&mut harness, "More");
    assert!(exists(&harness, "Counted2"));
    press(&mut harness, Modifiers::ALT, Key::R);
    press(&mut harness, Modifiers::NONE, Key::E);
    assert!(!exists(&harness, "Counted2"));
    assert!(exists(&harness, "Basic Workshop - DEMO.BAS"));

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
        "Run-time error 11: Division by zero (Line 2)"
    ));
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(exists(&harness, "Basic Workshop - DEMO.BAS [break]"));
    press(&mut harness, Modifiers::ALT, Key::R);
    press(&mut harness, Modifiers::NONE, Key::E);
    assert!(exists(&harness, "Form1.Code - Line 2"));

    press(&mut harness, Modifiers::ALT, Key::F);
    press(&mut harness, Modifiers::NONE, Key::K);
    harness.event(Event::Text("winmine".into()));
    harness.run_steps(3);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    harness.run_steps(5);
    assert!(exists(&harness, "A program of the desktop has this name."));
}

/// Draws a form with a button, gives both another caption, writes code and runs it. Everything is in the file
/// afterwards.
#[test]
fn design() {
    let mut harness = desktop(vec2(1280.0, 900.0));
    let icon = find(&harness, "Basic Workshop").center();
    click(&mut harness, icon, 2);

    let form = find(&harness, "Form Design");
    click_on(&mut harness, "CommandButton");
    let corner = form.min + vec2(41.0, 38.0);
    drag(&mut harness, corner, corner + vec2(96.0, 32.0));
    let button = find(&harness, "Command1");
    assert_eq!(button.min, form.min + vec2(40.0, 40.0));
    assert_eq!(button.size(), vec2(96.0, 32.0));

    // Move it, then make it smaller at the right side.
    drag(
        &mut harness,
        button.center(),
        button.center() + vec2(16.0, 8.0),
    );
    let moved = find(&harness, "Command1");
    assert_eq!(moved, button.translate(vec2(16.0, 8.0)));
    drag(
        &mut harness,
        moved.right_center(),
        moved.right_center() - vec2(16.0, 0.0),
    );
    assert_eq!(find(&harness, "Command1").size(), vec2(80.0, 32.0));

    // Labels are unique, as the list says "Caption: Command1".
    click_on(&mut harness, "Caption: Command1");
    press(&mut harness, Modifiers::COMMAND, Key::A);
    harness.event(Event::Text("Press me".into()));
    harness.run_steps(3);
    assert!(exists(&harness, "Caption: Press me"));

    let place = find(&harness, "Command1").center();
    click(&mut harness, place, 2);
    assert!(exists(&harness, "Form1.Code - Line 3"));
    harness.event(Event::Text("Form1.Caption = \"Well done\"".into()));
    harness.run_steps(3);

    press(&mut harness, Modifiers::NONE, Key::F5);
    assert!(!exists(&harness, "Form Design"));
    click_on(&mut harness, "Press me");
    assert!(exists(&harness, "Well done"));
    press(&mut harness, Modifiers::ALT, Key::R);
    press(&mut harness, Modifiers::NONE, Key::E);
    assert!(exists(&harness, "Form Design"));

    press(&mut harness, Modifiers::COMMAND, Key::S);
    harness.event(Event::Text("mine".into()));
    harness.run_steps(3);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    let file = storage::read("mine.bas").unwrap().unwrap();
    assert!(
        file.contains("Begin CommandButton Command1\n    Caption = \"Press me\"\n"),
        "{file}"
    );
    assert!(
        file.contains("Sub Command1_Click ()\nForm1.Caption = \"Well done\"\nEnd Sub"),
        "{file}"
    );
}

/// The last control is removed by a key, but not while that belongs to a text.
#[test]
fn delete_key() {
    let mut harness = open(COUNTER);
    let button = find(&harness, "Command1").center();
    click(&mut harness, button, 1);
    click_on(&mut harness, "Caption: More");
    press(&mut harness, Modifiers::NONE, Key::Delete);
    assert!(exists(&harness, "Command1"));

    click(&mut harness, button, 1);
    press(&mut harness, Modifiers::NONE, Key::Delete);
    assert!(!exists(&harness, "Command1"));
}

/// Problems are shown where they are.
#[test]
fn compiler_messages() {
    let mut harness = open("Begin Form Form1\nEnd\n\nSub Form_Load ()\nx = \nEnd Sub");
    press(&mut harness, Modifiers::NONE, Key::F5);
    assert!(exists(&harness, "Expected: expression. (Line 3)"));
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(exists(&harness, "Form1.Code - Line 3"));
}

/// Pauses at a breakpoint, shows and changes a variable, goes a step further and then on.
#[test]
fn debugging() {
    let mut harness = open(COUNTER);
    press(&mut harness, Modifiers::NONE, Key::F7);
    assert!(exists(&harness, "Form1.Code - Line 1"));
    for _ in 0..3 {
        press(&mut harness, Modifiers::NONE, Key::ArrowDown);
    }
    press(&mut harness, Modifiers::NONE, Key::F9);
    assert!(exists(&harness, "Form1.Code - Line 4 (Breakpoint)"));

    press(&mut harness, Modifiers::ALT, Key::R);
    press(&mut harness, Modifiers::NONE, Key::W);
    harness.event(Event::Text("Count * 2".into()));
    harness.run_steps(3);
    press(&mut harness, Modifiers::NONE, Key::Enter);

    press(&mut harness, Modifiers::NONE, Key::F5);
    click_on(&mut harness, "More");
    assert!(exists(&harness, "Basic Workshop - DEMO.BAS [break]"));
    assert!(exists(&harness, "*>   Count = Count + 1"));
    assert!(exists(&harness, "Count * 2 = 0"));
    press(&mut harness, Modifiers::NONE, Key::F8);
    assert!(exists(&harness, "Count * 2 = 2"));
    assert!(exists(&harness, "  >   Caption = \"Counted\" & Count"));

    click_on(&mut harness, "Immediate");
    harness.event(Event::Text("Count = 41: ? Count + 1".into()));
    harness.run_steps(3);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(exists(&harness, "Count * 2 = 82"));
    // `Print` means this window, but not if it names a file.
    for line in ["Open \"b.txt\" For Output As 1", "Print #1, 7;: Close"] {
        harness.event(Event::Text(line.into()));
        harness.run_steps(3);
        press(&mut harness, Modifiers::NONE, Key::Enter);
    }
    assert_eq!(storage::read("winbas.demo.b.txt"), Ok(Some(" 7 ".into())));
    press(&mut harness, Modifiers::NONE, Key::F5);
    assert!(exists(&harness, "Basic Workshop - DEMO.BAS [run]"));
    assert!(exists(&harness, "Counted41"));
}

/// Every visible form has a window in Basic Workshop as well.
#[test]
fn several_forms() {
    let text = "Begin Form Form1\nCaption = \"First\"\nBegin CommandButton Command1\nCaption = \"Go\"\nEnd\nEnd\n\
                Sub Command1_Click ()\nForm2.Show 1\nCaption = \"Back\"\nEnd Sub\n\
                Begin Form Form2\nCaption = \"Second\"\nBegin CommandButton Command1\nCaption = \"Done\"\nEnd\nEnd\n\
                Sub Command1_Click ()\nHide\nEnd Sub";
    let mut harness = open(text);
    press(&mut harness, Modifiers::NONE, Key::F5);
    click_on(&mut harness, "Go");
    assert!(exists(&harness, "First"));
    click_on(&mut harness, "Done");
    assert!(!exists(&harness, "Second"));
    assert!(exists(&harness, "Back"));
    assert!(exists(&harness, "Basic Workshop - DEMO.BAS [run]"));
}

/// The files of a program carry its name, inside of Basic Workshop as well as on its own. They are
/// written even if the user ends it.
#[test]
fn files_of_programs() {
    let mut harness = open(
        "Begin Form Form1\nEnd\nSub Form_Load ()\nOpen \"a.txt\" For Output As 1\n\
         Print #1, \"saved\"\nEnd Sub",
    );
    press(&mut harness, Modifiers::NONE, Key::F5);
    press(&mut harness, Modifiers::ALT, Key::R);
    press(&mut harness, Modifiers::NONE, Key::E);
    assert_eq!(
        storage::read("winbas.demo.a.txt"),
        Ok(Some("saved\n".into()))
    );

    press(&mut harness, Modifiers::ALT, Key::F);
    press(&mut harness, Modifiers::NONE, Key::K);
    harness.event(Event::Text(" Chess ".into()));
    harness.run_steps(3);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    harness.run_steps(5);
    assert_eq!(storage::applications(), ["Chess.wasm"]);
    press(&mut harness, Modifiers::CTRL, Key::F4);
    harness.run_steps(3);
    assert_eq!(storage::read("Chess.a.txt"), Ok(Some("saved\n".into())));
}

/// Another project ends the running program like "End" does, so that its files are written.
#[test]
fn files_before_another_project() {
    let text = "Begin Form Form1\nEnd\nSub Form_Load ()\nOpen \"a.txt\" For Output As 1\n\
                Print #1, \"saved\"\nEnd Sub";
    for entry in [Key::N, Key::L] {
        let mut harness = open(text);
        press(&mut harness, Modifiers::NONE, Key::F5);
        assert_eq!(storage::read("winbas.demo.a.txt"), Ok(None));
        press(&mut harness, Modifiers::ALT, Key::F);
        press(&mut harness, Modifiers::NONE, entry);
        assert!(exists(&harness, "Basic Workshop - (Untitled)"));
        assert_eq!(
            storage::read("winbas.demo.a.txt"),
            Ok(Some("saved\n".into()))
        );
        storage::remove("winbas.demo.a.txt").unwrap();
    }
}

/// The example runs, asks and tells, and is not opened before changes are saved or given up.
#[test]
fn example() {
    let mut harness = open(COUNTER);
    press(&mut harness, Modifiers::ALT, Key::F);
    press(&mut harness, Modifiers::NONE, Key::F);
    let open_example = |harness: &mut Harness<'static, App>| {
        press(harness, Modifiers::ALT, Key::F);
        press(harness, Modifiers::NONE, Key::L);
    };
    open_example(&mut harness);
    press(&mut harness, Modifiers::NONE, Key::Escape);
    assert!(exists(&harness, "Basic Workshop - DEMO.BAS"));
    open_example(&mut harness);
    click_on(&mut harness, "No");
    assert!(exists(&harness, "Basic Workshop - (Untitled)"));

    // Program Manager has a menu with the same name, behind this one.
    let open_options = |harness: &mut Harness<'static, App>| {
        let menus = harness.query_all_by_label("Options");
        let place = menus.last().expect("there is a menu").rect().center();
        click(harness, place, 1);
    };
    press(&mut harness, Modifiers::NONE, Key::F5);
    click_on(&mut harness, "7");
    harness.event(Event::Text("*6".into()));
    harness.run_steps(3);
    click_on(&mut harness, "=");
    assert!(exists(&harness, "42"));
    assert!(exists(&harness, "7 * 6 = 42"));

    harness.event(Event::Text("/0=".into()));
    harness.run_steps(5);
    assert!(exists(&harness, "Division by zero."));
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(!exists(&harness, "Division by zero."));

    harness.event(Event::Text("200".into()));
    harness.run_steps(3);
    open_options(&mut harness);
    click_on(&mut harness, "Add Percent...");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(exists(&harness, "238"));

    open_options(&mut harness);
    click_on(&mut harness, "Clear History...");
    click_on(&mut harness, "Yes");
    assert!(!exists(&harness, "7 * 6 = 42"));
}

/// The larger example runs on the desktop. Its own tests are those of the program `basic`.
#[test]
fn budget() {
    let mut harness = desktop(vec2(1280.0, 900.0));
    let icon = find(&harness, "Basic Workshop").center();
    click(&mut harness, icon, 2);
    press(&mut harness, Modifiers::ALT, Key::F);
    press(&mut harness, Modifiers::NONE, Key::B);
    press(&mut harness, Modifiers::NONE, Key::F5);
    harness.run_steps(10);
    let question = "There is no budget yet. Begin with an example?";
    assert!(exists(&harness, question));

    press(&mut harness, Modifiers::NONE, Key::Enter);
    harness.run_steps(10);
    assert!(exists(&harness, "Entries: 22\nBalance:\n2,532.85"));
    assert!(exists(&harness, "Washing machine"));

    // The finished program has files of its own, so it asks again.
    press(&mut harness, Modifiers::ALT, Key::R);
    press(&mut harness, Modifiers::NONE, Key::E);
    assert!(!exists(&harness, "Washing machine"));
    press(&mut harness, Modifiers::ALT, Key::F);
    press(&mut harness, Modifiers::NONE, Key::K);
    press(&mut harness, Modifiers::COMMAND, Key::A);
    harness.event(Event::Text("money".into()));
    harness.run_steps(3);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    harness.run_steps(10);
    assert_eq!(storage::applications(), ["money.wasm"]);
    assert!(exists(&harness, question));

    // It can save them as well.
    press(&mut harness, Modifiers::NONE, Key::Enter);
    press(&mut harness, Modifiers::ALT, Key::F);
    press(&mut harness, Modifiers::NONE, Key::S);
    harness.run_steps(10);
    assert!(exists(&harness, "The budget was saved."));
    let files = storage::list("txt").unwrap();
    assert_eq!(files, ["money.budget.txt"]);
    assert_eq!(storage::list("tmp").unwrap(), [""; 0]);
}
