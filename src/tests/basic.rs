//! Compiled Visual Basic programs, from their source text to the window.

use basic_forms::{decode, encode};
use retroui_app::abi::attach;
use retroui_basic::Project;

use super::*;
use crate::bundle;

/// The message after a crash.
const ERROR: &str = "Application Error - DEMO.WASM";

/// Compiles a program to a module.
pub fn compile(text: &str) -> Vec<u8> {
    let project = Project::parse(text).unwrap_or_else(|problem| panic!("{problem}\n{text}"));
    let image = project.compile();
    let mut image = image.unwrap_or_else(|problem| panic!("{problem}\n{text}"));
    image.name = "demo".into();

    attach(&runtime(), &encode(&image))
}

/// The module without a program.
fn runtime() -> Vec<u8> {
    let mut runtime = None;
    bundle::load("basrun.wasm", |bytes| runtime = bytes.ok());

    runtime.expect("the build script makes it")
}

/// Drops a compiled program on the desktop.
fn run(text: &str) -> Harness<'static, App> {
    let mut harness = desktop(vec2(1024.0, 768.0));
    drop_file(&mut harness, "demo.wasm", &compile(text));

    harness
}

/// Clicks what has this label.
fn click_on(harness: &mut Harness<'static, App>, label: &str) {
    let place = find(harness, label).center();
    click(harness, place, 1);
}

/// A form with a button that has this code.
fn with_button(code: &str) -> String {
    format!(
        "Begin Form Form1\nCaption = \"Demo\"\nWidth = 240\nHeight = 160\n\
         Begin Label Label1\nCaption = \"Nothing\"\nLeft = 10\nTop = 10\nWidth = 200\nEnd\n\
         Begin CommandButton Command1\nCaption = \"&Go\"\nLeft = 10\nTop = 60\nEnd\nEnd\n\
         Sub Command1_Click ()\n{code}\nEnd Sub"
    )
}

/// The classic first program: a button counts in a label, whose window closes.
#[test]
fn counter() {
    let mut harness = run(&with_button(
        "Static n\nn = n + 1\nLabel1 = \"Clicks:\" & n",
    ));
    assert!(exists(&harness, "Nothing"));

    click_on(&mut harness, "Go");
    click_on(&mut harness, "Go");
    assert!(exists(&harness, "Clicks:2"));

    press(&mut harness, Modifiers::CTRL, Key::F4);
    assert!(!exists(&harness, "Demo"));
    assert!(!exists(&harness, ERROR));
}

/// All controls change what the program sees, and the keyboard reaches both kinds of text fields.
#[test]
fn controls() {
    let text = "Begin Form Form1\nCaption = \"Demo\"\nWidth = 300\nHeight = 260\n\
                Begin TextBox Text1\nLeft = 10\nTop = 10\nEnd\n\
                Begin TextBox Text2\nMultiLine = True\nLeft = 10\nTop = 40\nHeight = 60\nEnd\n\
                Begin CheckBox Check1\nCaption = \"Upper\"\nLeft = 150\nTop = 10\nEnd\n\
                Begin ListBox List1\nLeft = 150\nTop = 40\nEnd\n\
                Begin Label Label1\nLeft = 10\nTop = 200\nWidth = 280\nEnd\nEnd\n\
                Sub Form_Load ()\nList1.AddItem \"one\"\nList1.AddItem \"two\"\nEnd Sub\n\
                Sub Text1_Change ()\nShowAll\nEnd Sub\n\
                Sub Text2_Change ()\nShowAll\nEnd Sub\n\
                Sub Check1_Click ()\nShowAll\nEnd Sub\n\
                Sub List1_Click ()\nShowAll\nEnd Sub\n\
                Sub ShowAll ()\nLabel1 = Text1 & \"|\" & Text2 & \"|\" & Check1 & \"|\" & List1\nEnd Sub";
    let mut harness = run(text);

    // The first field has the keyboard from the beginning.
    harness.event(Event::Text("a".into()));
    harness.run_steps(5);
    assert!(exists(&harness, "a||0|"));

    press(&mut harness, Modifiers::NONE, Key::Tab);
    harness.event(Event::Text("b".into()));
    harness.run_steps(5);
    assert!(exists(&harness, "a|b|0|"));

    click_on(&mut harness, "Upper");
    click_on(&mut harness, "two");
    assert!(exists(&harness, "a|b|1|two"));

    // Shift and the tabulator lead out of the editor again.
    press(&mut harness, Modifiers::SHIFT, Key::Tab);
}

/// Dialogs wait for the user, and answer with the numbers of Visual Basic.
#[test]
fn dialogs() {
    let code = "Label1 = \"Button\" & MsgBox(\"Sure?\", 4)\nLabel1 = InputBox$(\"Name?\", \"Who\", \"me\")";
    let mut harness = run(&with_button(code));

    click_on(&mut harness, "Go");
    assert!(exists(&harness, "Sure?"));
    click_on(&mut harness, "No");
    assert!(exists(&harness, "Button7"));
    assert!(exists(&harness, "Who"));
    click_on(&mut harness, "OK");
    assert!(exists(&harness, "me"));
    assert!(!exists(&harness, "Who"));
}

/// Errors are shown with their line, and then the program is over.
#[test]
fn errors() {
    let mut harness = run(&with_button("a = 0\na = 1 / a"));
    click_on(&mut harness, "Go");
    assert!(exists(
        &harness,
        "Run-time error 11: Division by zero (Line 19)"
    ));

    click_on(&mut harness, "OK");
    assert!(!exists(&harness, "Demo"));
    assert!(!exists(&harness, ERROR));
}

/// Timers run, `Form_Unload` too, and the size of the form is that of the window.
#[test]
fn form_events() {
    let text = "Begin Form Form1\nCaption = \"Demo\"\n\
                Begin Label Label1\nEnd\n\
                Begin Timer Timer1\nInterval = 100\nEnd\nEnd\n\
                Sub Timer1_Timer ()\nLabel1 = Label1 & \"x\"\nIf Label1 = \"xxx\" Then Timer1 = 0: Width = 400\nEnd Sub\n\
                Sub Form_Resize ()\nLabel1 = \"size\" & Width\nEnd Sub\n\
                Sub Form_Unload ()\nMsgBox \"Bye\"\nEnd Sub";
    let mut harness = run(text);
    let before = find(&harness, "Demo").width();

    harness.run_steps(60);
    assert!(exists(&harness, "size400"));
    assert_eq!(find(&harness, "Demo").width(), before + 80.0);

    press(&mut harness, Modifiers::CTRL, Key::F4);
    assert!(exists(&harness, "Bye"));
    click_on(&mut harness, "OK");
    assert!(!exists(&harness, "Demo"));
    assert!(!exists(&harness, ERROR));
}

/// A program that never ends still draws its window, which closes, whatever it does in its loop.
#[test]
fn endless_loops_do_no_harm() {
    for body in [
        "",
        "n = n + 1",
        "a$ = Space$(60000): b$ = a$ + \"x\"",
        "a$ = UCase$(Space$(60000))",
        "Label1 = Label1 & \"x\"",
        "ReDim a(250000)",
        "Text$ = Str$(Sqr(2)): n = Val(Text$)",
        "Help n",
        "DoEvents",
        "If InStr(Space$(60000) & \"x\", Space$(30000) & \"y\") Then n = 1",
        "t$ = Format$(1234.5678, \"#,##0.00\")",
    ] {
        let code =
            format!("On Error Resume Next\nDo\n{body}\nLoop\nEnd Sub\nSub Help (n)\nn = n + 1");
        let mut harness = run(&with_button(&code));
        click_on(&mut harness, "Go");
        harness.run_steps(3);
        assert!(!exists(&harness, ERROR), "{body}");
        assert!(exists(&harness, "Demo"), "{body}");

        // The first time waits for `Form_Unload`, which never gets its turn.
        press(&mut harness, Modifiers::CTRL, Key::F4);
        press(&mut harness, Modifiers::CTRL, Key::F4);
        assert!(!exists(&harness, "Demo"), "{body}");
        assert!(!exists(&harness, ERROR), "{body}");
    }
}

/// The largest contents that a form can have are still drawn in time, while the program is busy.
#[test]
fn full_forms_are_drawn() {
    let text = "Begin Form Form1\nCaption = \"Demo\"\nWidth = 400\nHeight = 300\n\
                Begin ListBox List1\nEnd\n\
                Begin ListBox List2\nLeft = 150\nEnd\n\
                Begin TextBox Text1\nMultiLine = -1\nTop = 100\nHeight = 80\nEnd\n\
                Begin Label Label1\nTop = 200\nWidth = 300\nHeight = 80\nEnd\nEnd\n\
                Sub Form_Load ()\nOn Error GoTo Full\n\
                Text1 = Space$(60000)\nLabel1 = String$(60000, \"x\")\n\
                Do: List1.AddItem \"\": List2.AddItem \"\": Loop\n\
                Full: Caption = \"Full\"\nDo: Loop\nEnd Sub";
    let mut harness = run(text);
    harness.run_steps(10);

    assert!(!exists(&harness, ERROR));
    assert!(exists(&harness, "Full"));
}

/// Without a program, or with a damaged one, the module says so.
#[test]
fn damaged_programs() {
    let whole = compile("Begin Form Form1\nEnd");
    let image = encode(
        &Project::parse("Begin Form F\nEnd")
            .unwrap()
            .compile()
            .unwrap(),
    );
    assert!(decode(&image).is_some());
    assert!(decode(&image[..image.len() - 1]).is_none());
    assert!(decode(&[0]).is_none());

    let runtime = runtime();
    for module in [
        runtime.clone(),
        attach(&runtime, b""),
        attach(&runtime, b"\x01nonsense"),
        attach(&runtime, &vec![1; 2 << 20]),
    ] {
        assert_ne!(module, whole);
        let mut harness = desktop(vec2(1024.0, 768.0));
        drop_file(&mut harness, "demo.wasm", &module);
        assert!(exists(&harness, "Visual Basic Runtime"));
        assert!(!exists(&harness, ERROR));
        press(&mut harness, Modifiers::CTRL, Key::F4);
        assert!(!exists(&harness, "Visual Basic Runtime"));
    }
}

/// Two forms: a click on the first one shows the second one with this argument.
fn two_forms(argument: &str, more: &str) -> String {
    let second = "Begin Form Form2\nCaption = \"Second\"\nWidth = 160\nHeight = 80\n\
                  Begin CommandButton Command1\nCaption = \"Done\"\nLeft = 10\nTop = 10\nEnd\nEnd\n\
                  Sub Command1_Click ()\nUnload Form2\nEnd Sub";

    with_button(&format!(
        "Form2.Show {argument}\nLabel1 = \"After\"\n{more}"
    )) + "\n"
        + second
}

/// Forms have their own windows, and the program ends with the last one.
#[test]
fn several_forms() {
    let mut harness = run(&two_forms("", "Form1.Hide"));
    click_on(&mut harness, "Go");
    harness.run_steps(5);
    assert!(exists(&harness, "Second"));
    assert!(!exists(&harness, "Demo"));

    click_on(&mut harness, "Done");
    harness.run_steps(5);
    assert!(!exists(&harness, "Second"));
    assert!(!exists(&harness, ERROR));
}

/// The end of a program closes all windows, also those that are icons.
#[test]
fn end_closes_all_windows() {
    let mut harness = run(&two_forms("", "").replace("Unload Form2", "End"));
    let ends = |harness: &mut Harness<'static, App>| {
        click_on(harness, "Go");
        harness.run_steps(5);
    };
    ends(&mut harness);
    assert!(exists(&harness, "Demo"));
    assert!(exists(&harness, "Second"));

    click_on(&mut harness, "Done");
    harness.run_steps(5);
    assert!(!exists(&harness, "Demo"));
    assert!(!exists(&harness, "Second"));
}

/// A dialog blocks the other form, and the procedure that has shown it.
#[test]
fn modal_forms() {
    let mut harness = run(&two_forms("1", ""));
    click_on(&mut harness, "Go");
    harness.run_steps(5);
    assert!(exists(&harness, "Second"));
    assert!(exists(&harness, "Nothing"));

    // The blocked form does not stay in front of it.
    click_on(&mut harness, "Demo");
    click_on(&mut harness, "Done");
    harness.run_steps(5);
    assert!(!exists(&harness, "Second"));
    assert!(exists(&harness, "After"));
}

/// Options, combo boxes and scroll bars react to the pointer, and the form to the keyboard.
#[test]
fn more_controls() {
    let text = "Begin Form Form1\nCaption = \"Demo\"\nWidth = 320\nHeight = 200\n\
                Begin Frame Frame1\nCaption = \"Colour\"\nLeft = 10\nTop = 10\n\
                Begin OptionButton Option1\nCaption = \"Red\"\nLeft = 8\nTop = 20\nValue = True\nEnd\n\
                Begin OptionButton Option2\nCaption = \"Green\"\nLeft = 8\nTop = 40\nEnd\nEnd\n\
                Begin ComboBox Combo1\nStyle = 2\nLeft = 180\nTop = 10\nEnd\n\
                Begin CommandButton Command1\nCaption = \"Below\"\nLeft = 180\nTop = 40\nEnd\n\
                Begin HScrollBar HScroll1\nLeft = 10\nTop = 120\nMax = 100\nEnd\n\
                Begin Label Label1\nLeft = 10\nTop = 160\nWidth = 300\nEnd\nEnd\n\
                Sub Form_Load ()\nCombo1.AddItem \"one\": Combo1.AddItem \"two\"\nEnd Sub\n\
                Sub Form_KeyDown (KeyCode As Integer, Shift As Integer)\nLabel1 = KeyCode & \",\" & Shift\nEnd Sub\n\
                Sub Option2_Click ()\nLabel1 = Option1 & \"|\" & Option2\nEnd Sub\n\
                Sub Combo1_Click ()\nLabel1 = \"Chosen \" & Combo1\nEnd Sub\n\
                Sub Command1_Click ()\nLabel1 = \"Wrong\"\nEnd Sub\n\
                Sub HScroll1_Change ()\nLabel1 = \"At \" & HScroll1\nEnd Sub";
    let mut harness = run(text);

    press(&mut harness, Modifiers::SHIFT, Key::A);
    assert!(exists(&harness, "65,1"));
    click_on(&mut harness, "Green");
    assert!(exists(&harness, "0|-1"));

    // The open list covers the button.
    let combo = find(&harness, "Below").center() - vec2(0.0, 32.0);
    click(&mut harness, combo, 1);
    click_on(&mut harness, "two");
    assert!(exists(&harness, "Chosen two"));
    click_on(&mut harness, "Below");
    assert!(exists(&harness, "Wrong"));

    let bar = find(&harness, "Scroll Bar");
    click(&mut harness, bar.right_center() - vec2(5.0, 0.0), 1);
    assert!(exists(&harness, "At 1"));
    let thumb = bar.left_center() + vec2(22.0, 0.0);
    drag(&mut harness, thumb, thumb + vec2(200.0, 0.0));
    assert!(exists(&harness, "At 100"));
}

/// Controls that the program has made are drawn and react, and know their number.
#[test]
fn control_arrays() {
    let text = "Begin Form Form1\nCaption = \"Demo\"\nWidth = 320\nHeight = 200\n\
                Begin CommandButton Command1\nCaption = \"Button 0\"\nIndex = 0\nEnd\nEnd\n\
                Sub Form_Load ()\nFor i = 1 To 3\nLoad Command1(i)\nCommand1(i).Top = i * 40\n\
                Command1(i).Caption = \"Button\" & Str$(i)\nCommand1(i).Visible = True\nNext\nEnd Sub\n\
                Sub Command1_Click (Index As Integer)\nIf Index > 0 Then Unload Command1(Index)\n\
                Caption = \"Was\" & Str$(Index)\nEnd Sub";
    let mut harness = run(text);
    click_on(&mut harness, "Button 2");
    assert!(exists(&harness, "Was 2"));
    assert!(!exists(&harness, "Button 2"));
    assert!(exists(&harness, "Button 3"));
    click_on(&mut harness, "Button 0");
    assert!(exists(&harness, "Was 0"));
}

/// The menu bar is above the form, whose places stay as they are. Entries can be checked, grey and new.
#[test]
fn menus() {
    let text = "Begin Form Form1\nCaption = \"Demo\"\nHeight = 100\n\
                Begin Menu Game\nCaption = \"&Game\"\n\
                Begin Menu Level\nCaption = \"Level 0\"\nIndex = 0\nEnd\n\
                Begin Menu Line\nCaption = \"-\"\nEnd\n\
                Begin Menu Never\nCaption = \"Never\"\nEnabled = False\nEnd\nEnd\n\
                Begin CommandButton Command1\nCaption = \"Here\"\nLeft = 10\nTop = 10\nEnd\n\
                Begin Label Label1\nTop = 50\nEnd\nEnd\n\
                Sub Form_Load ()\nLoad Level(1)\nLevel(1).Caption = \"Level &1\"\n\
                Level(1).Visible = True\nEnd Sub\n\
                Sub Level_Click (Index As Integer)\nLevel(Index).Checked = True\n\
                Label1 = \"Chosen\" & Str$(Index)\nEnd Sub\n\
                Sub Never_Click ()\nLabel1 = \"Wrong\"\nEnd Sub\n\
                Sub Command1_Click ()\nLabel1 = Str$(Height)\nGame.Visible = False\nEnd Sub";
    let mut harness = run(text);
    let title = find(&harness, "Game");
    let button = find(&harness, "Here");
    assert!(title.bottom() < button.top());

    click_on(&mut harness, "Game");
    let [old, new, never] =
        ["Level 0", "Level 1", "Never"].map(|label| find(&harness, label).top());
    assert!(old < new && new < never);
    click_on(&mut harness, "Never");
    assert!(!exists(&harness, "Wrong"));
    click_on(&mut harness, "Level 1");
    assert!(exists(&harness, "Chosen 1"));

    // Without its menu bar, the form moves up and stays as high as it was.
    click_on(&mut harness, "Here");
    harness.run_steps(3);
    assert!(exists(&harness, " 100"));
    assert!(!exists(&harness, "Game"));
    assert!(find(&harness, "Here").top() < button.top());
}

/// Forms and picture boxes know where the mouse is, and a drawing follows it.
#[test]
fn drawing_with_the_mouse() {
    let text = "Begin Form Form1\nCaption = \"Demo\"\n\
                Begin Menu Title\nCaption = \"Title\"\nEnd\n\
                Begin PictureBox Picture1\nLeft = 10\nTop = 10\nWidth = 100\nEnd\n\
                Begin Label Label1\nTop = 130\nWidth = 300\nEnd\nEnd\n\
                Dim Seen$\n\
                Sub Form_Load ()\nPicture1.Print \"wide\";\nSeen$ = Str$(Picture1.CurrentX > 20)\n\
                Label1 = Seen$\nEnd Sub\n\
                Sub Add (Text$)\nSeen$ = Seen$ & Text$: Label1 = Seen$\nEnd Sub\n\
                Sub Picture1_MouseDown (Button As Integer, Shift As Integer, X As Single, Y As Single)\n\
                Seen$ = \"\": Add \"D\" & X & \",\" & Y: Picture1.PSet (X, Y)\nEnd Sub\n\
                Sub Picture1_MouseMove (Button As Integer, Shift As Integer, X As Single, Y As Single)\n\
                If Button Then Picture1.Line -(X, Y): Add \"M\" & Picture1.CurrentX\nEnd Sub\n\
                Sub Picture1_MouseUp (Button As Integer, Shift As Integer, X As Single, Y As Single)\n\
                Add \"U\" & X\nEnd Sub\n\
                Sub Form_MouseDown (Button As Integer, Shift As Integer, X As Single, Y As Single)\n\
                Label1 = \"Form \" & X & \",\" & Y\nEnd Sub";
    let mut harness = run(text);
    harness.run_steps(3);
    // The text was measured, although there was no window at first.
    assert!(exists(&harness, "-1"));

    let picture = find(&harness, "Picture");
    let from = picture.min + vec2(20.0, 30.0);
    drag(&mut harness, from, from + vec2(130.0, 0.0));
    let seen = "D20,30M20";
    let label = harness
        .query_by_label_contains(seen)
        .expect("the mouse went down");
    let label = label.accesskit_node();
    let label = label.value().or(label.label()).expect("it has a text");
    assert!(label.ends_with("M150U150"), "{label}");

    click(&mut harness, picture.min - vec2(4.0, 3.0), 1);
    assert!(exists(&harness, "Form 6,7"));
}

/// The largest drawings are still drawn in time, while the program is busy.
#[test]
fn full_drawings_are_drawn() {
    for figure in [
        "Print \"x\"",
        "Circle (50, 50), 9",
        "FillStyle = 0: Circle (50, 50), 9",
        "Line (0, 0)-(99, 50)",
    ] {
        let text = format!(
            "Begin Form Form1\nCaption = \"Demo\"\nEnd\nSub Form_Load ()\nOn Error GoTo Full\n\
             Do: {figure}: Loop\nFull: Caption = \"Full\"\nDo: Loop\nEnd Sub"
        );
        let mut harness = run(&text);
        harness.run_steps(20);
        assert!(!exists(&harness, ERROR), "{figure}");
        assert!(exists(&harness, "Full"), "{figure}");
    }
}

/// A program has files of its own, which other programs do not see. They are also written if it fails
/// or ends without closing them, and nothing else can be reached.
#[test]
fn files() {
    storage::write("other.txt", "secret").unwrap();
    let mut harness = run(&with_button(
        "Open \"Scores.txt\" For Append As 1\nPrint #1, \"more\"\nClose\n\
         Open \"scores.txt\" For Input As 1\nWhile Not EOF(1)\nLine Input #1, t$\nn = n + 1\nWend\n\
         Label1 = t$ & n\nOpen \"log.txt\" For Output As 2\nPrint #2, \"open\";",
    ));
    click_on(&mut harness, "Go");
    assert!(exists(&harness, "more1"));
    assert_eq!(storage::read("demo.log.txt"), Ok(None));
    click_on(&mut harness, "Go");
    assert!(exists(
        &harness,
        "Run-time error 55: File already open (Line 18)"
    ));
    assert_eq!(storage::read("demo.log.txt"), Ok(Some("open".into())));

    let mut harness = run(&with_button(
        "On Error Resume Next\nOpen \"../other.txt\" For Input As 1\nt$ = Str$(Err)\n\
         Open \"\" For Output As 1\nt$ = t$ & Err\nOpen \"other.txt\" For Input As 1\n\
         Label1 = t$ & Str$(Err)\nOpen \"log.txt\" For Output As 1\nPrint #1, \"end\";\nEnd",
    ));
    click_on(&mut harness, "Go");
    harness.run_steps(3);
    assert!(!exists(&harness, "Demo"));
    assert_eq!(storage::read("demo.log.txt"), Ok(Some("end".into())));
    assert_eq!(storage::read("other.txt"), Ok(Some("secret".into())));
}

/// Files that are as large as they can be are still written and read within the limits.
#[test]
fn large_files() {
    let mut harness = run(&with_button(
        "For i = 1 To 8\nOpen \"f\" & i For Output As i\nt$ = String$(32000, \"x\")\n\
         Print #i, t$\nNext\nClose\n\
         For i = 1 To 8\nOpen \"f\" & i For Input As i\nLine Input #i, t$\nn = n + Len(t$)\nNext\n\
         Label1 = \"\" & n",
    ));
    click_on(&mut harness, "Go");
    harness.run_steps(40);
    assert!(exists(&harness, "256000"));
    assert!(!exists(&harness, ERROR));
}

/// All files that a program leaves open are written in a single call when its window closes.
#[test]
fn large_files_at_the_end() {
    let mut harness = run(&with_button(
        "For i = 1 To 8\nOpen \"f\" & i For Output As i\nPrint #i, String$(32000, \"x\")\nNext\n\
         Label1 = \"Ready\"",
    ));
    click_on(&mut harness, "Go");
    harness.run_steps(40);
    assert!(exists(&harness, "Ready"));
    assert_eq!(storage::read("demo.f1"), Ok(None));

    press(&mut harness, Modifiers::CTRL, Key::F4);
    harness.run_steps(10);
    assert!(!exists(&harness, ERROR));
    assert!(!exists(&harness, "Demo"));
    for i in 1..=8 {
        let file = storage::read(&format!("demo.f{i}")).unwrap();
        assert_eq!(file.map(|file| file.len()), Some(32001), "{i}");
    }
}
