//! Forms, controls, and what happens to them.

use crate::project::{is_name, shown, typed};

use super::{Class, Event, Fault, Machine, Pause, Place, Project, Property, Screen, Value, finish};

/// A form with a control of each kind, whose code is `code`. That begins in line 19.
fn project(code: &str) -> String {
    let controls = "Begin Label Label1\nCaption = \"None\"\nEnd\n\
                    Begin TextBox Text1\nText = \"old\"\nEnd\n\
                    Begin CommandButton Command1\nEnd\n\
                    Begin CheckBox Check1\nEnd\n\
                    Begin ListBox List1\nEnd\n\
                    Begin Timer Timer1\nInterval = 100\nEnd";

    format!("Begin Form Form1\nCaption = \"Test\"\n{controls}\nEnd\n{code}")
}

/// Starts such a program.
fn machine(code: &str) -> Machine {
    let project = Project::parse(&project(code)).expect("the description is valid");
    let image = project.compile();

    Machine::new(image.unwrap_or_else(|problem| panic!("{problem}\n{code}")))
}

/// The index of a control in [`project`].
const LABEL: u32 = 1;
/// The same.
const TEXT: u32 = 2;
/// The same.
const COMMAND: u32 = 3;
/// The same.
const CHECK: u32 = 4;
/// The same.
const LIST: u32 = 5;
/// The same.
const TIMER: u32 = 6;

/// Runs statements when the form loads, and compares the printed lines without spaces around them.
#[track_caller]
pub fn prints(body: &str, expected: &[&str]) {
    let mut screen = Screen::default();
    let mut machine = machine(&format!("Sub Form_Load ()\n{body}\nEnd Sub"));
    machine.open(0);

    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle, "{body}");
    let lines: Vec<_> = screen.0.lines().map(str::trim).collect();
    assert_eq!(lines, expected, "{body}");
}

/// The problem of a program with these statements.
fn problem(body: &str) -> String {
    let text = project(&format!("Sub Form_Load ()\n{body}\nEnd Sub"));
    let project = Project::parse(&text).expect("the description is valid");

    project.compile().expect_err("this is wrong").to_string()
}

/// Properties are read and changed, with and without their names.
#[test]
fn properties() {
    prints("? Text1.Text; Text1; Label1; Caption", &["oldoldNoneTest"]);
    prints(
        "Text1 = \"a\": Form1.Text1.Text = Text1 + \"b\"\n? Text1",
        &["ab"],
    );
    prints(
        "Width = 100: Form1.Height = Width / 2\n? Form1.Width; Height",
        &["100  50"],
    );
    prints(
        "Check1 = 1: Timer1.Enabled = 0\n? Check1.Value; Timer1; Label1.Visible",
        &["1  0 -1"],
    );
    prints(
        "Label1.Tag = 5 & \"\"\n? Label1.Tag; Label1.BackColor = RGB(255, 255, 255)",
        &["5-1"],
    );
    prints(
        "Text1 = \"a\" + Chr$(13) + Chr$(10) + \"b\"\n? Len(Text1)",
        &["3"],
    );
    // Variables hide properties, and arguments are copies of them.
    prints(
        "Dim Caption\nCaption = 5\n? Caption; Form1.Caption",
        &["5 Test"],
    );
}

/// Lists of lines.
#[test]
fn lists() {
    prints(
        "List1.AddItem \"b\": List1.AddItem \"a\", 0\n? List1.ListCount; List1.List(0); List1.List(1); List1.ListIndex",
        &["2 ab-1"],
    );
    prints(
        "For i = 1 To 3: List1.AddItem Str$(i): Next\nList1.ListIndex = 1\nList1.RemoveItem 0\n? List1.ListIndex; List1\nList1.List(0) = \"x\"\n? List1.Text\nList1.RemoveItem 0\n? List1.ListIndex\nList1.Clear\n? List1.ListCount",
        &["0  2", "x", "-1", "0"],
    );
}

/// Wrong values are errors that a program can handle.
#[test]
fn invalid_values() {
    for (statement, fault) in [
        ("List1.ListIndex = 0", Fault::INVALID_PROPERTY),
        ("Check1.Value = 3", Fault::INVALID_PROPERTY),
        ("Width = -1", Fault::INVALID_PROPERTY),
        ("? List1.List(0)", Fault::INVALID_INDEX),
        ("List1.RemoveItem 0", Fault::INVALID_INDEX),
        ("List1.AddItem \"x\", 1", Fault::INVALID_INDEX),
        ("Do: List1.AddItem Space$(5000): Loop", Fault::OUT_OF_MEMORY),
        ("Do: List1.AddItem \"\": Loop", Fault::OUT_OF_MEMORY),
    ] {
        let mut machine = machine(&format!("Sub Form_Load ()\n{statement}\nEnd Sub"));
        machine.open(0);
        let pause = finish(&mut machine, &mut Screen::default());
        // Lines are those of the file.
        let place = Place { unit: 0, line: 20 };
        assert_eq!(pause, Pause::Failed(fault, place), "{statement}");
    }
}

/// What the user and the program do leads to events, one after the other.
#[test]
fn events() {
    let code = "Sub Text1_Change ()\n? \"change \" & Text1\nIf Text1 = \"a\" Then Text1 = \"b\"\n? \"done\"\nEnd Sub\n\
                Sub Check1_Click ()\n? \"check\"; Check1\nEnd Sub\n\
                Sub List1_Click ()\n? \"list\"; List1.ListIndex\nEnd Sub\n\
                Sub Timer1_Timer ()\n? \"timer\"\nEnd Sub";
    let mut machine = machine(code);
    let mut screen = Screen::default();

    machine.set(TEXT, Property::Text, "a".into()).unwrap();
    machine
        .set(CHECK, Property::Value, Value::Integer(1))
        .unwrap();
    machine
        .set(CHECK, Property::Value, Value::Integer(1))
        .unwrap();
    machine.fire(TIMER, Event::Timer);
    machine.fire(TIMER, Event::Timer);
    machine.fire(COMMAND, Event::Click);
    machine.fire(LABEL, Event::Click);
    assert!(machine.is_handling(Event::Timer));
    assert!(
        machine
            .set(LIST, Property::ListIndex, Value::Integer(5))
            .is_err()
    );

    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(
        screen.0,
        "change a\ndone\ncheck 1 \ntimer\nchange b\ndone\n"
    );
    assert!(!machine.is_handling(Event::Timer));
}

/// `DoEvents` runs all events that wait, also inside of each other.
#[test]
fn events_during_others() {
    let code = "Dim done\nSub Form_Load ()\nDo\n? DoEvents();\nLoop Until done = 2\n? \"end\"\nEnd Sub\n\
                Sub Command1_Click ()\n? \"in\"\nDoEvents\ndone = done + 1\n? \"out\"\nEnd Sub";
    let mut machine = machine(code);
    let mut screen = Screen::default();

    machine.open(0);
    assert_eq!(finish(&mut machine, &mut screen), Pause::DoEvents);
    machine.fire(COMMAND, Event::Click);
    machine.fire(COMMAND, Event::Click);
    assert_eq!(finish(&mut machine, &mut screen), Pause::DoEvents);
    assert_eq!(finish(&mut machine, &mut screen), Pause::DoEvents);
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(screen.0, "in\nin\nout\nout\n 1 end\n");
}

/// Forms see each other's controls, and modules those of all forms.
#[test]
fn several_units() {
    let text = "' A comment.\nBegin Form Form1\nBegin Label Same\nCaption = \"1\"\nEnd\nEnd\n\
                Sub Form_Load ()\n? Same; Form2.Same; Form2.Caption\nShow\nEnd Sub\n\
                Begin Form Form2\nCaption = \"two\"\nBegin Label Same\nCaption = \"2\"\nEnd\nEnd\n\
                Begin Module Module1\nEnd\n\nSub Show ()\n? Form1.Same.Caption\nEnd Sub";
    let image = Project::parse(text).unwrap().compile().unwrap();
    let mut machine = Machine::new(image);
    let mut screen = Screen::default();

    machine.open(0);
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(screen.0, "12two\n1\n");
    assert_eq!(machine.objects()[2].class, Class::Form);
}

/// Problems with objects, with the lines of the file.
#[test]
fn problems() {
    for (body, expected) in [
        ("Text1.Foo = 1", "20:1: Property not found: Foo"),
        ("Text1.Interval = 1", "20:1: Property not found: Interval"),
        (
            "List1.ListCount = 1",
            "20:1: This property cannot be changed here",
        ),
        (
            "Text1.MultiLine = 1",
            "20:1: This property cannot be changed here",
        ),
        ("Command1 = 1", "20:1: Property missing: Command1"),
        ("Text1.AddItem \"x\"", "20:1: Method not found: AddItem"),
        ("List1.AddItem", "20:1: Wrong number of arguments"),
        ("Width = \"x\"", "20:9: Type mismatch"),
        ("Text1(1) = 1", "20:1: No array: Text1"),
        (
            "For Width = 1 To 2: Next",
            "20:5: Cannot be assigned: Width",
        ),
    ] {
        assert_eq!(problem(body), expected, "{body}");
    }

    let unit = |code: &str| {
        let project = Project::parse(&project(code)).unwrap();
        project.compile().expect_err("this is wrong").to_string()
    };
    assert_eq!(unit("Dim Text1"), "19:5: Duplicate definition: Text1");
    assert_eq!(
        unit("Sub Command1_Click (x)\nEnd Sub"),
        "19:5: An event needs a Sub without parameters"
    );
}

/// Problems in the descriptions.
#[test]
fn wrong_descriptions() {
    for (text, expected) in [
        ("x = 1", "1:1: Expected: Begin Form or Begin Module"),
        ("Begin Form Form1", "2:1: Expected: End"),
        (
            "Begin Form Form1\nFoo = 1\nEnd",
            "2:1: Property not found: Foo",
        ),
        (
            "Begin Form Form1\nFoo\nEnd",
            "2:1: Expected: Begin, End or a property",
        ),
        (
            "Begin Form F\nBegin Foo Foo1\nEnd\nEnd",
            "2:1: Unknown control: Foo",
        ),
        (
            "Begin Form F\nBegin Label A\nEnd\nBegin Label a\nEnd\nEnd",
            "4:1: Duplicate definition: a",
        ),
        (
            "Begin Form F\nWidth = 1e9\nEnd",
            "2:1: Invalid property value",
        ),
        (
            "Begin Form F\nEnd\nBegin Module\nEnd",
            "3:1: Expected: Begin, End or a property",
        ),
    ] {
        let problem = Project::parse(text).expect_err("this is wrong");
        assert_eq!(problem.to_string(), expected, "{text}");
    }

    let only_code = Project::parse("Begin Module M\nEnd").unwrap();
    assert!(only_code.compile().is_err());
}

/// What was written is read as the same, whatever somebody has typed.
#[test]
fn projects_round_trip() {
    let text = "Begin Form Main\n  Caption = \"say \"\"hi\"\"\"\n  Height = 50.5\n  BackColor = &HC0C0C0&\n  \
                Begin TextBox Text1\n    Enabled = False\n    Left = -5\n    MultiLine = True\n  End\n  \
                Begin Timer Timer1\n    Interval = 500\n  End\nEnd\n\nSub Form_Load ()\nEnd Sub\n\
                Begin Module Tools\nEnd\nGlobal x\n";
    let mut project = Project::parse(text).unwrap();
    let written = project.to_text();
    let again = Project::parse(&written).unwrap();
    assert_eq!(again.to_text(), written);
    assert_eq!(project.units.len(), 2);
    for line in text.lines() {
        assert!(written.contains(line), "{line} is missing in\n{written}");
    }

    project.units[1].code = "Begin Form Trap\nno end".into();
    let object = &mut project.units[0].items[1].object;
    let text = Value::Text("two\nlines".into());
    object.set(Property::Text, text).unwrap();
    let again = Project::parse(&project.to_text()).unwrap();
    assert_eq!(again.units.len(), 2);
    assert_eq!(again.units[1].code.trim(), "Begin Form Trap\nno end");
    let text = again.units[0].items[1].object.text(Property::Text);
    assert_eq!(&*text, "two lines");
}

/// Names and values are checked while they are typed.
#[test]
fn typed_names_and_values() {
    for name in ["Form1", "a_b", "Größe"] {
        assert!(is_name(name), "{name}");
    }
    for name in ["", "1a", "a b", "Sub", "form", "a$", " a", "a'b", "\""] {
        assert!(!is_name(name), "{name}");
    }

    for (property, text) in [
        (Property::Caption, "It's \"me\""),
        (Property::Left, "-12.5"),
        (Property::BackColor, "&H0000FF&"),
        (Property::Visible, "False"),
    ] {
        let value = typed(property, text).unwrap();
        let value = value.convert(property.kind()).unwrap();
        assert_eq!(shown(property, &value), text);
    }
    assert_eq!(typed(Property::Left, "1 2"), None);
    assert_eq!(typed(Property::Left, "-"), None);
    assert_eq!(typed(Property::Left, "\""), None);
}

/// Two forms: `Form1` has a button, and `Form2` a label and a procedure for `Unload`.
pub fn two_forms(first: &str, second: &str) -> Machine {
    let text = format!(
        "Begin Form Form1\nBegin CommandButton Command1\nEnd\nEnd\n{first}\n\
         Begin Form Form2\nBegin Label Label1\nCaption = \"new\"\nEnd\nEnd\n\
         Sub Form_Load ()\n? \"load2\"\nEnd Sub\n{second}"
    );
    let project = Project::parse(&text).unwrap();
    let image = project.compile();
    let mut machine = Machine::new(image.unwrap_or_else(|problem| panic!("{problem}\n{text}")));
    machine.open(0);

    machine
}

/// Index of `Form2` there.
pub const FORM2: u32 = 2;

/// A form is loaded when it is used, and is new again after it was unloaded.
#[test]
fn loading_and_unloading() {
    let first = "Sub Form_Load ()\n? DoEvents(); Form2.Label1\nForm2.Label1 = \"old\"\n? DoEvents()\n\
                 Load Form2\nForm2.Show\nForm2.Show\n? Form2.Label1\nUnload Form2\nUnload Form2\n? Form2.Label1\n\
                 Form2.Hide\nForm2.Show 0\nHide\nEnd Sub";
    let second = "Sub Form_Unload (Cancel As Integer)\n? \"unload2\"\nUnload Me\nEnd Sub";
    let mut machine = two_forms(first, second);
    let mut screen = Screen::default();

    assert_eq!(machine.visible(), [0]);
    while finish(&mut machine, &mut screen) == Pause::DoEvents {}
    assert_eq!(screen.0, " 1 load2\nnew\n 2 \nold\nunload2\nload2\nnew\n");
    assert_eq!(machine.visible(), [FORM2]);

    assert!(machine.close(FORM2));
    assert!(!machine.close(FORM2));
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(machine.visible(), [0; 0]);
}

/// `Form_Unload` can keep the form, whoever wants to close it.
#[test]
fn cancelled_unload() {
    let first = "Sub Form_Load ()\nForm2.Show\nUnload Form2\n? Form2.Label1\nEnd Sub";
    for (parameter, stays) in [("Cancel As Integer", true), ("ByVal Cancel", false)] {
        let second =
            format!("Sub Form_Unload ({parameter})\nLabel1 = \"kept\": Cancel = True\nEnd Sub");
        let mut machine = two_forms(first, &second);
        let mut screen = Screen::default();
        assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
        let expected = if stays {
            "load2\nkept\n"
        } else {
            "load2\nload2\nnew\n"
        };
        assert_eq!(screen.0, expected);

        machine.close(FORM2);
        finish(&mut machine, &mut screen);
        assert_eq!(machine.visible().len(), 1 + usize::from(stays));
    }
}

/// The program waits for a dialog, while events still happen.
#[test]
fn dialogs() {
    let first = "Sub Form_Load ()\nForm2.Show 1\n? \"then \"; Form2.Label1\nEnd Sub\n\
                 Sub Command1_Click ()\nOn Error Resume Next\nForm1.Hide: Form1.Show: ? Err\nForm2.Show 1: ? Err\nEnd Sub";
    let second = "Sub Label1_Click ()\nLabel1 = \"done\"\nHide\nEnd Sub";
    let mut machine = two_forms(first, second);
    let mut screen = Screen::default();

    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert!(machine.is_idle());
    assert_eq!(machine.visible(), [0, FORM2]);
    assert_eq!(machine.dialog(), Some(FORM2));

    machine.fire(1, Event::Click);
    assert!(!machine.is_idle());
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(screen.0, "load2\n 401 \n 400 \n");

    screen.0.clear();
    machine.fire(FORM2 + 1, Event::Click);
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(screen.0, "then done\n");
    assert_eq!(machine.dialog(), None);
}

/// Only forms can be loaded.
#[test]
fn wrong_forms() {
    assert_eq!(
        problem("Load Text1"),
        "20:1: Expected: form or element of a control array"
    );
    let many = |count| {
        let forms = (0..count).map(|index| format!("Begin Form Form{index}\nEnd\n"));
        let project = Project::parse(&forms.collect::<String>()).unwrap();
        project
            .compile()
            .map(|_| ())
            .map_err(|problem| problem.text)
    };
    assert_eq!(many(24), Ok(()));
    assert_eq!(many(25), Err("Too many forms".into()));
    assert_eq!(
        problem("Unload"),
        "20:1: Expected: form or element of a control array"
    );
    assert_eq!(problem("Text1.Show"), "20:1: Method not found: Show");
    assert_eq!(problem("Show 1, 2"), "20:1: Wrong number of arguments");
}

/// A form with two frames and options on and around them, whose code is in `Form_Load`.
fn options(body: &str) -> String {
    let option = |name: &str| format!("Begin OptionButton {name}\nEnd\n");

    format!(
        "Begin Form Form1\n{}{}Begin Frame Frame1\n{}{}Begin Frame Frame2\n{}End\nEnd\n\
         Begin HScrollBar HScroll1\nMax = 10\nEnd\n\
         Begin ComboBox Combo1\nText = \"none\"\nEnd\n\
         Begin ComboBox Combo2\nStyle = 2\nEnd\nEnd\nSub Form_Load ()\n{body}\nEnd Sub",
        option("A1"),
        option("A2"),
        option("B1"),
        option("B2"),
        option("C1")
    )
}

/// Runs statements on the form of [`options`] and compares what they print.
#[track_caller]
fn prints_options(body: &str, more: &str, expected: &str) {
    let text = options(body) + more;
    let project = Project::parse(&text).unwrap();
    let image = project.compile();
    let mut machine = Machine::new(image.unwrap_or_else(|problem| panic!("{problem}\n{text}")));
    let mut screen = Screen::default();
    machine.open(0);

    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle, "{body}");
    assert_eq!(screen.0, expected, "{body}");

    // The file says the same, whatever the order of the controls is.
    let again = Project::parse(&project.to_text()).unwrap();
    assert_eq!(again.to_text(), project.to_text());
    let parents = |project: &Project| {
        let items = project.units[0].items.iter();
        items.map(|item| item.object.parent).collect::<Vec<_>>()
    };
    assert_eq!(parents(&project), [0, 0, 0, 0, 3, 3, 3, 6, 0, 0, 0]);
    assert_eq!(parents(&again), parents(&project));
}

/// Only one option of each frame is chosen.
#[test]
fn option_buttons() {
    prints_options(
        "A1 = True: B1 = True: C1 = True\nA2 = 5: A2 = True: B1 = False\n? A1; A2; B1; B2; C1",
        "\nSub A1_Click ()\n? \"A1\"\nEnd Sub\nSub A2_Click ()\n? \"A2\"\nEnd Sub\nSub B1_Click ()\n? \"B1\"\nEnd Sub",
        " 0 -1  0  0 -1 \nA1\nB1\nA2\n",
    );
}

/// The value of a scroll bar stays between its ends, which can be in any order.
#[test]
fn scroll_bars() {
    prints_options(
        "On Error Resume Next\nHScroll1 = 11: ? Err; HScroll1\nHScroll1 = 8\nHScroll1.Max = 5: ? HScroll1\n\
         HScroll1.Min = 20: ? HScroll1.Value\nHScroll1 = 6: ? HScroll1\nHScroll1.SmallChange = 0: ? HScroll1.SmallChange",
        "\nSub HScroll1_Change ()\n? \"to\"; HScroll1\nEnd Sub",
        " 380  0 \n 5 \n 5 \n 6 \n 1 \nto 6 \nto 6 \n",
    );
}

/// A combo box has the text of its selected line, or any other one unless its style is 2.
#[test]
fn combo_boxes() {
    prints_options(
        "On Error Resume Next\nCombo1.AddItem \"a\": Combo1.AddItem \"b\"\nCombo2.AddItem \"c\"\n\
         ? Combo1; Combo1.ListIndex; Combo2; Combo2.ListIndex\n\
         Combo1.ListIndex = 1: Combo2.ListIndex = 0: ? Combo1; Combo2; Combo1.List(0)\n\
         Combo1 = \"x\": Combo2 = \"x\": ? Err; Combo1; Combo1.ListIndex; Combo2\n\
         Combo2.RemoveItem 0: Combo2.Clear: Combo1.Clear: ? Combo2; Combo1",
        "\nSub Combo1_Click ()\n? \"click\"\nEnd Sub\nSub Combo1_Change ()\n? \"change\"\nEnd Sub",
        "none-1 -1 \nbca\n 380 x-1 c\nx\nclick\nchange\n",
    );
}

/// Texts of combo boxes count towards the limit, and are free again afterwards.
#[test]
fn combo_boxes_are_counted() {
    prints_options(
        "For i = 1 To 50\nCombo1.AddItem Space$(30000): Combo1.ListIndex = 0: Combo1 = \"\": Combo1.ListIndex = 0\nCombo1.Clear: Combo1 = \"\"\n\
         Combo2.AddItem Space$(30000): Combo2.ListIndex = 0: Combo2.Clear\nNext\n? \"ok\"",
        "",
        "ok\n",
    );
}

/// Events can have numbers as parameters, which can also be left out.
#[test]
fn parameters_of_events() {
    let code = "Sub Form_KeyDown (KeyCode As Integer, Shift As Integer)\n? KeyCode; Shift\nEnd Sub\n\
                Sub Form_KeyPress ()\n? \"press\"\nEnd Sub";
    let mut machine = machine(code);
    let mut screen = Screen::default();
    assert!(machine.handles(0, Event::KeyDown) && !machine.handles(0, Event::Click));
    machine.open(0);
    machine.fire_with(0, Event::KeyDown, &[65, 1]);
    machine.fire_with(0, Event::KeyPress, &[97]);
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(screen.0, " 65  1 \npress\n");

    for parameters in ["a", "a, b$", "a(), b"] {
        let text = project(&format!("Sub Form_KeyDown ({parameters})\nEnd Sub"));
        let problem = Project::parse(&text).unwrap().compile().unwrap_err();
        assert_eq!(
            problem.text,
            "This event needs a Sub with numbers as parameters: 2"
        );
    }
}

/// A form with two texts in an array and a list in another one.
pub fn with_arrays(code: &str) -> Machine {
    let text = |index: u8| {
        format!("Begin TextBox Text1\nIndex = {index}\nLeft = 5\nText = \"t{index}\"\nEnd\n")
    };
    let text = format!(
        "Begin Form Form1\n{}{}Begin ListBox List1\nIndex = 3\nEnd\n\
         Begin TextBox Other\nText = \"9\"\nEnd\nEnd\n{code}",
        text(1),
        text(0)
    );
    let project = Project::parse(&text).unwrap();
    assert_eq!(
        Project::parse(&project.to_text()).unwrap().to_text(),
        project.to_text()
    );

    let image = project.compile();
    let mut machine = Machine::new(image.unwrap_or_else(|problem| panic!("{problem}\n{text}")));
    machine.open(0);

    machine
}

/// Elements of control arrays are found by their number, which can be any expression.
#[test]
fn control_arrays() {
    let mut machine = with_arrays(
        "Sub Form_Load ()\nOn Error Resume Next\nFor i = 0 To 1: ? Text1(i); Text1(1 - i).Index;: Next: ?\n\
         Text1(Text1(0).Index + 1) = Text1(0) & Form1.Text1(1).Text: ? Text1(1)\n\
         ? Text1(2): ? Err\n\
         List1(3).AddItem \"b\": List1(3).AddItem \"a\", 0: List1(3).List(1) = \"c\"\n\
         ? List1(3).List(0); List1(3).List(Val(\"1\")); List1(3).ListCount\nEnd Sub\n\
         Sub Text1_Change (Index As Integer)\n? \"change\"; Index\nEnd Sub",
    );
    let mut screen = Screen::default();
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(screen.0, "t0 1 t1 0 \nt0t1\n 340 \nac 2 \nchange 1 \n");
}

/// Programs can make elements, which are gone again with their form.
#[test]
fn loaded_elements() {
    let mut machine = with_arrays(
        "Sub Form_Load ()\nOn Error Resume Next\nText1(0).Left = 7\nLoad Text1(5)\n\
         ? Text1(5); Text1(5).Left; Text1(5).Visible; Text1(5).Index\n\
         On Error Resume Next: Load Text1(5): ? Err;: Unload Text1(0): ? Err;: Unload Text1(6): ? Err;: Load Text1(-1): ? Err\n\
         Text1(5) = \"new\"\nEnd Sub\n\
         Sub Text1_Change (Index As Integer)\n? \"change\"; Index\nUnload Text1(5): Load Text1(6): Load Text1(7)\nEnd Sub\n\
         Sub Other_Change ()\nUnload Form1\nLoad Form1\nEnd Sub",
    );
    let mut screen = Screen::default();
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(screen.0, "t0 7  0  5 \n 360  362  340  5 \nchange 5 \n");
    // The first one uses the place of the removed one.
    assert_eq!(machine.controls(0), [1, 2, 3, 4, 5, 6]);
    assert!(machine.is_there(6) && !machine.is_there(7));

    screen.0.clear();
    machine.fire(4, Event::Change);
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(machine.controls(0).len(), 5 + 1);
}

/// Nobody can make more controls than fit on a form.
#[test]
fn elements_are_limited() {
    let mut machine = with_arrays(
        "Sub Form_Load ()\nOn Error GoTo Full\nFor i = 2 To 1000: Load Text1(i): Next\n\
         Full: ? Err; i\nEnd Sub",
    );
    let mut screen = Screen::default();
    while finish(&mut machine, &mut screen) == Pause::Budget {}
    assert_eq!(screen.0, " 7  254 \n");
}

/// Names can only be the same in an array.
#[test]
fn wrong_arrays() {
    let control = |class: &str, index: &str| format!("Begin {class} Same\n{index}\nEnd\n");
    for (first, second, works) in [
        (("Label", "Index = 0"), ("Label", "Index = 1"), true),
        (("Label", "Index = 0"), ("Label", "Index = 0"), false),
        (("Label", "Index = 0"), ("Label", ""), false),
        (("Label", "Index = 0"), ("TextBox", "Index = 1"), false),
    ] {
        let text = [
            "Begin Form Form1\n",
            &control(first.0, first.1),
            &control(second.0, second.1),
            "End",
        ];
        let result = Project::parse(&text.concat());
        let problem = "5:1: Duplicate definition: Same";
        match result {
            Ok(_) => assert!(works, "{text:?}"),
            Err(error) => assert_eq!((error.to_string().as_str(), works), (problem, false)),
        }
    }

    let problem = |line: &str| {
        let text = format!(
            "Begin Form Form1\n{}End\nSub Form_Load ()\n{line}\nEnd Sub",
            control("TextBox", "Index = 0")
        );
        let project = Project::parse(&text).unwrap();
        project.compile().map(|_| ()).unwrap_err().text
    };
    assert_eq!(problem("Same = 1"), "Subscript missing");
    assert_eq!(problem("Same(1, 2) = 1"), "Subscript missing");
    assert_eq!(
        problem("Same(0).Index = 1"),
        "This property cannot be changed here"
    );
    assert_eq!(problem("Form1(0).Same(0) = 1"), "No array: Form1");
    assert_eq!(problem("Load Same"), "Subscript missing");
}

/// Menus consist of titles and entries. New ones come after those that were designed.
#[test]
fn menus() {
    let form = |inside: &str| format!("Begin Form Form1\n{inside}\nEnd\n");
    let menu = "Begin Menu File\nCaption = \"&File\"\nBegin Menu Recent\nIndex = 0\nEnd\n\
                Begin Menu Quit\nChecked = True\nEnd\nEnd";
    let code = "Sub Form_Load ()\nLoad Recent(1)\nQuit.Checked = Not Quit.Checked: ? Quit.Checked\nEnd Sub\n\
                Sub Recent_Click (Index As Integer)\n? Index\nEnd Sub";
    let project = Project::parse(&(form(menu) + code)).unwrap();
    assert_eq!(
        Project::parse(&project.to_text()).unwrap().to_text(),
        project.to_text()
    );

    let mut machine = Machine::new(project.compile().unwrap());
    let mut screen = Screen::default();
    machine.open(0);
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    machine.fire(4, Event::Click);
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(screen.0, " 0 \n 1 \n");
    let parents = machine.objects().iter().map(|object| object.parent);
    assert_eq!(parents.collect::<Vec<_>>(), [0, 0, 1, 1, 1]);
    assert_eq!(
        [1, 2, 3, 4].map(|object| machine.predecessor(object)),
        [1, 2, 3, 2]
    );

    for (inside, works) in [
        ("Begin Menu A\nBegin Menu B\nEnd\nEnd", true),
        (
            "Begin Menu A\nBegin Menu B\nBegin Menu C\nEnd\nEnd\nEnd",
            false,
        ),
        ("Begin Menu A\nBegin Label B\nEnd\nEnd", false),
        ("Begin Frame A\nBegin Menu B\nEnd\nEnd", false),
    ] {
        assert_eq!(Project::parse(&form(inside)).is_ok(), works, "{inside}");
    }
}
