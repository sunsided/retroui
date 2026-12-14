//! Runs whole programs.

mod details;
mod drawing;
mod files;
mod forms;
mod objects;
mod properties;

use std::collections::BTreeSet;

use crate::{
    Fault, Image, Item, Machine, Moment, NotStarted, Object, Outside, Pause, Place, Project,
    Question, Reply, Source, Step, Value, compile, compile_for_debugger,
    object::{Class, Event, Property},
};

/// Keeps what a program prints. It is always the same time there.
#[derive(Default)]
struct Screen(String);

impl Outside for Screen {
    fn print(&mut self, text: &str) {
        self.0.push_str(text);
    }

    fn time(&mut self) -> Moment {
        Moment {
            year: 1992,
            month: 4,
            day: 6,
            hour: 13,
            minute: 5,
            second: 9,
        }
    }
}

/// A form without controls.
fn form(name: &str) -> Vec<Item> {
    vec![Item {
        name: name.into(),
        object: Object::new(Class::Form),
    }]
}

/// Compiles a program that is a single module.
fn image(text: &str) -> Image {
    let source = Source {
        text,
        line: 1,
        items: &[],
    };

    compile(&[source]).unwrap_or_else(|problem| panic!("{problem}\n{text}"))
}

/// Prepares a program whose procedure `Main` runs next.
fn machine(text: &str) -> Machine {
    let mut machine = Machine::new(image(text));
    let main = machine.find(0, "main").expect("there is a Sub Main");
    machine
        .start(main, Vec::new())
        .expect("nothing else is running");

    machine
}

/// Runs a program with a small budget again and again, until something else stops it.
fn finish(machine: &mut Machine, screen: &mut Screen) -> Pause {
    for _ in 0..100_000 {
        match machine.run(7, screen) {
            Pause::Budget => {}
            pause => return pause,
        }
    }

    panic!("the program does not end");
}

/// Runs a program and returns what it prints and how it ends.
fn run(text: &str) -> (String, Pause) {
    let mut screen = Screen::default();
    let pause = finish(&mut machine(text), &mut screen);

    (screen.0, pause)
}

/// Runs statements as the body of `Main` and compares the printed lines without spaces around them.
#[track_caller]
fn prints(body: &str, expected: &[&str]) {
    program_prints(&format!("Sub Main ()\n{body}\nEnd Sub"), expected);
}

/// The same for a whole module.
#[track_caller]
fn program_prints(text: &str, expected: &[&str]) {
    let (printed, pause) = run(text);
    let lines: Vec<_> = printed.lines().map(str::trim).collect();

    assert_eq!((lines.as_slice(), pause), (expected, Pause::Idle), "{text}");
}

/// The problem of a module, with its position.
fn problem(text: &str) -> String {
    let source = Source {
        text,
        line: 1,
        items: &[],
    };

    match compile(&[source]) {
        Ok(_) => panic!("this should not compile:\n{text}"),
        Err(problem) => problem.to_string(),
    }
}

/// The error that ends statements, with its line.
#[track_caller]
fn fails(body: &str, fault: Fault, line: u32) {
    let (_, pause) = run(&format!("Sub Main ()\n{body}\nEnd Sub"));

    assert_eq!(
        pause,
        Pause::Failed(fault, Place { unit: 0, line }),
        "{body}"
    );
}

/// Operators bind as in Visual Basic, and the types of the operands decide about the result.
#[test]
fn arithmetic() {
    prints("? 2 + 3 * 4 ^ 2", &["50"]);
    prints("? -2 ^ 2; 2 ^ -1", &["-4  .5"]);
    prints("? 10 - 4 - 3; 2 ^ 3 ^ 2", &["3  64"]);
    prints("? 7 \\ 2 * 2; 7 Mod 4 + 1; -7 \\ 2", &["1  4 -3"]);
    prints("? 1 / 4; 7 / 2", &[".25  3.5"]);
    prints("? 5 > 3 And 2 > 3; Not 0; 6 Or 1", &["0 -1  7"]);
    prints("? 1 = 1; 1 <> 1; \"a\" < \"b\"", &["-1  0 -1"]);
    prints("? 30000& + 30000", &["60000"]);
    prints("? \"a\" + \"b\" & 1.5", &["ab1.5"]);
    prints("? CInt(2.5); CInt(3.5); CLng(-2.5)", &["2  4 -2"]);
    prints("? 5 Xor 1; 1 Eqv 1; 1 Imp 0", &["4 -1 -2"]);
}

/// Variables convert what is assigned to them.
#[test]
fn variables() {
    prints("a% = 2.6\nb$ = \"x\"\n? a%; b$; c; d$", &["3 x 0"]);
    prints("Dim n As Long, s As String\nn = 70000\n? n; s", &["70000"]);
    prints("Const Pi = 3.5, Name$ = \"k\"\n? Pi * 2; Name", &["7 k"]);
    program_prints(
        "DefInt A-C\nDefStr S\nGlobal total\nSub Main ()\na = 1.6\ns = \"q\"\ntotal = .5\n? a; s; total\nEnd Sub",
        &["2 q .5"],
    );
    assert_eq!(
        problem("Option Explicit\nSub Main ()\n  x = 1\nEnd Sub"),
        "3:3: Variable not defined: x"
    );
}

/// All kinds of loops, and leaving them.
#[test]
fn loops() {
    prints("For i = 1 To 3\n? i;\nNext i\n? i", &["1  2  3  4"]);
    prints("For i = 3 To 1 Step -1: ? i;: Next", &["3  2  1"]);
    prints("For i = 1 To 0\n? i\nNext\n? \"none\"", &["none"]);
    prints("For i = 1 To 9\nIf i = 3 Then Exit For\nNext\n? i", &["3"]);
    prints("Do While i < 3\ni = i + 1\nLoop\n? i", &["3"]);
    prints("Do\ni = i + 1\nLoop Until i >= 5\n? i", &["5"]);
    prints("Do\ni = i + 1\nIf i = 4 Then Exit Do\nLoop\n? i", &["4"]);
    prints("While i < 2\ni = i + 1\nWend\n? i", &["2"]);
    prints(
        "For i = 1 To 2\nFor j = 1 To 9\nIf j = 2 Then Exit For\n? i; j\nNext j\nNext i",
        &["1  1", "2  1"],
    );
}

/// `If` in one line and in several, and `Select Case`.
#[test]
fn decisions() {
    prints("If 1 Then ? \"a\": ? \"b\" Else ? \"c\"", &["a", "b"]);
    prints("If 0 Then ? \"a\" Else ? \"c\"", &["c"]);
    prints(
        "x = 2\nIf x = 1 Then\n? 1\nElseIf x = 2 Then\n? 2\nElse\n? 3\nEnd If",
        &["2"],
    );
    for (value, expected) in [(1, "one"), (3, "few"), (5, "few"), (50, "many"), (-1, "?")] {
        let body = format!(
            "Select Case {value}\nCase 1\n? \"one\"\nCase 2, 3, 4 To 6\n? \"few\"\n\
             Case Is > 6\n? \"many\"\nCase Else\n? \"?\"\nEnd Select"
        );
        prints(&body, &[expected]);
    }
}

/// `GoTo`, `GoSub` and their relatives.
#[test]
fn jumps() {
    prints("GoTo there\n? 1\nthere:\n? 2", &["2"]);
    prints("10 i = i + 1\nIf i < 3 Then 10\n? i", &["3"]);
    prints("GoSub part\n? 2\nExit Sub\npart: ? 1\nReturn", &["1", "2"]);
    prints(
        "For i = 0 To 3\nOn i GoSub a, b\nNext\nExit Sub\na: ? \"a\"\nReturn\nb: ? \"b\"\nReturn",
        &["a", "b"],
    );
    fails("Return", Fault::RETURN_WITHOUT_GOSUB, 2);
    assert_eq!(
        problem("Sub Main ()\nGoTo nowhere\nEnd Sub"),
        "2:6: Label not defined: nowhere"
    );
}

/// Arguments are references unless they are in brackets, are something else than a variable, or the
/// procedure wants a copy.
#[test]
fn procedures() {
    let add = "Sub Add (n, ByVal m)\nn = n + m\nm = 0\nEnd Sub\n";
    let with = |body: &str| format!("{add}Sub Main ()\n{body}\nEnd Sub");

    program_prints(&with("a = 1: b = 2\nAdd a, b\n? a; b"), &["3  2"]);
    program_prints(&with("a = 1\nCall Add(a, 2)\n? a"), &["3"]);
    program_prints(&with("a = 1\nAdd (a), 2\nAdd a + 0, 2\n? a"), &["1"]);
    program_prints(&with("Dim x(3)\nx(2) = 5\nAdd x(2), 1\n? x(2)"), &["6"]);
    program_prints(
        "Function Fact# (n As Integer)\nIf n < 2 Then\nFact = 1\nElse\nFact = n * Fact(n - 1)\nEnd If\nEnd Function\n\
         Sub Main ()\n? Fact(10)\nEnd Sub",
        &["3628800"],
    );
    program_prints(
        "Sub Count ()\nStatic n\nn = n + 1\n? n;\nEnd Sub\nSub Main ()\nCall Count: Count: Count\nEnd Sub",
        &["1  2  3"],
    );
    program_prints(
        "Sub Twice (n)\nOnce n\nOnce n\nEnd Sub\nSub Once (m)\nm = m + 1\nEnd Sub\n\
         Sub Main ()\nTwice k\n? k\nEnd Sub",
        &["2"],
    );
    assert_eq!(
        problem(&with("i% = 1\nAdd i%, 2")),
        "7:5: The parameter has another type"
    );
    assert_eq!(problem(&with("Add 1")), "6:1: Wrong number of arguments");
}

/// Arrays of one and more dimensions, which can change and be passed on.
#[test]
fn arrays() {
    prints(
        "Dim a(1 To 2, 3) As Integer\na(1, 0) = 1: a(2, 3) = 2\n? a(1, 0); a(2, 3); a(2, 2); LBound(a); UBound(a, 2)",
        &["1  2  0  1  3"],
    );
    prints(
        "ReDim a(2)\na(1) = 7\nReDim Preserve a(4)\n? a(1); UBound(a)\nReDim a(1)\n? a(1)",
        &["7  4", "0"],
    );
    prints("Dim a(2)\na(1) = 1\nErase a\n? a(1)", &["0"]);
    program_prints(
        "Option Base 1\nDim list() As String\nSub Fill (a() As String)\nFor i = LBound(a) To UBound(a)\na(i) = Chr$(64 + i)\nNext\nEnd Sub\n\
         Sub Main ()\nReDim list(3)\nFill list()\n? list(1); list(3)\nEnd Sub",
        &["AC"],
    );
    fails("Dim a(3)\na(4) = 1", Fault::SUBSCRIPT, 3);
    fails("Dim a()\na(0) = 1", Fault::SUBSCRIPT, 3);
    fails("n& = 300000\nReDim a(n&)", Fault::OUT_OF_MEMORY, 3);
    fails(
        "ReDim a(-2147483647 To 2147483647)",
        Fault::OUT_OF_MEMORY,
        2,
    );
    fails(
        "ReDim a(1 To 2)\ni& = -2147483647 - 1\na(i&) = 1",
        Fault::SUBSCRIPT,
        4,
    );
}

/// Types made of others.
#[test]
fn records() {
    let types = "Type Point\nx As Integer\ny As Integer\nEnd Type\n\
                 Type Line\nfrom As Point\nto2 As Point\nlabel As String\nEnd Type\n";

    program_prints(
        &format!(
            "{types}Sub Move (p As Point)\np.x = p.x + 1\nEnd Sub\n\
             Sub Main ()\nDim a As Line, b(2) As Line\na.to2.y = 4: a.label = \"L\"\nb(1) = a\nMove b(1).to2\na.to2.y = 5\n\
             ? b(1).to2.x; b(1).to2.y; b(1).label; a.to2.y\nEnd Sub"
        ),
        &["1  4 L 5"],
    );
    assert_eq!(
        problem(&format!(
            "{types}Sub Main ()\nDim a As Point\na.z = 1\nEnd Sub"
        )),
        "12:1: Element not defined: z"
    );
}

/// The functions for texts count characters, not bytes.
#[test]
fn texts() {
    prints(
        "? Len(\"Größe\"); UCase$(\"ä\"); Left$(\"äöü\", 2)",
        &["5 Ääö"],
    );
    prints(
        "? Mid$(\"abcdef\", 2, 3); Mid$(\"abc\", 3); Right$(\"abc\", 2)",
        &["bcdcbc"],
    );
    prints(
        "? Left$(\"ab\", 9); Right$(\"ab\", 9); Mid$(\"ab\", 9)",
        &["abab"],
    );
    prints(
        "? InStr(\"äbcb\", \"b\"); InStr(3, \"äbcb\", \"b\"); InStr(\"a\", \"x\")",
        &["2  4  0"],
    );
    prints(
        "? \"[\" & Trim$(\"  a \") & \"]\" & String$(3, \"*\") & String$(2, 65)",
        &["[a]***AA"],
    );
    prints(
        "? Asc(\"A\"); Chr$(66); Val(\"12abc\"); Str$(5); Str$(-5)",
        &["65 B 12  5-5"],
    );
    prints(
        "? Hex$(255); Hex$(-1); Oct$(8); Format$(1234.5, \"#,##0.00\")",
        &["FFFFFF101,234.50"],
    );
    prints(
        "a$ = \"abcdef\"\nMid$(a$, 2, 3) = \"XYZW\"\n? a$",
        &["aXYZef"],
    );
    prints(
        "Dim a$(2)\na$(1) = \"abc\"\nMid$(a$(1), 3) = \"XYZW\"\n? a$(1)",
        &["abX"],
    );
    prints(
        "? Date$; \" \"; Time$; Timer",
        &["04-06-1992 13:05:09 47109"],
    );
    fails("a$ = Space$(70000)", Fault::STRING_SPACE, 2);
    fails("a$ = \"x\"\nDo\na$ = a$ + a$\nLoop", Fault::STRING_SPACE, 4);
    fails("? Chr$(-1)", Fault::ILLEGAL_CALL, 2);
}

/// The functions for numbers, and colours.
#[test]
fn numbers() {
    prints("? Int(-2.5); Fix(-2.5); Abs(-3); Sgn(-2)", &["-3 -2  3 -1"]);
    prints(
        "? Sqr(16); Exp(0); Log(1); Sin(0); Cos(0)",
        &["4  1  0  0  1"],
    );
    prints("? RGB(1, 2, 3); QBColor(12); &HFF", &["197121  255  255"]);
    prints("a = Rnd: b = Rnd(0)\n? a = b; Rnd <> a", &["-1 -1"]);
    // The first two numbers are famous.
    prints("? Rnd; Rnd", &[".7055475  .533424"]);
    prints(
        "Randomize 5\na = Rnd\nRandomize 5\n? a = Rnd; a >= 0 And a < 1",
        &["-1 -1"],
    );
}

/// `Debug.Print` with columns and spaces.
#[test]
fn printing() {
    prints(
        "Debug.Print \"a\", \"b\"; Tab(20); \"c\"; Spc(2); \"d\"",
        &["a             b    c  d"],
    );
    prints("? 1;\n? 2\n?", &["1  2", ""]);
}

/// Errors have the numbers of Visual Basic and tell the line.
#[test]
fn errors() {
    fails("a = 0\n? 1 / a", Fault::DIVISION, 3);
    fails("i% = 32767\ni% = i% + 1", Fault::OVERFLOW, 3);
    fails("a! = 1E30\na! = a! * a!", Fault::OVERFLOW, 3);
    fails("? Sqr(-1)", Fault::ILLEGAL_CALL, 2);
    fails("Error 99", Fault(99), 2);
    fails("Resume", Fault::RESUME, 2);

    let (_, pause) = run("Sub Main ()\nMain\nEnd Sub");
    assert!(matches!(pause, Pause::Failed(Fault::STACK, _)));
}

/// Programs can handle errors, also those of procedures they call.
#[test]
fn error_handlers() {
    prints("On Error Resume Next\na = 1 / 0\n? Err", &["11"]);
    prints(
        "On Error GoTo oops\na = 1 / z\n? a\nExit Sub\noops: ? Err; Error$\nz = 2\nResume",
        &["11 Division by zero", ".5"],
    );
    prints(
        "On Error GoTo oops\nError 7\n? \"on\"\nExit Sub\noops: Resume Next",
        &["on"],
    );
    prints(
        "On Error GoTo oops\nError 7\n? \"no\"\nlast: ? \"last\"\nExit Sub\noops: Resume last",
        &["last"],
    );
    program_prints(
        "Sub Inner (a)\nDim x(2)\nGoSub deep\ndeep: a = 5\nx(9) = 1\nEnd Sub\n\
         Sub Main ()\nOn Error Resume Next\nInner b\n? Err; b\nEnd Sub",
        &["9  5"],
    );

    // A handler does not handle its own errors.
    fails("On Error GoTo oops\nError 7\noops: Error 8", Fault(8), 4);
    fails(
        "On Error Resume Next\nError 7\nOn Error GoTo 0\nError 8",
        Fault(8),
        5,
    );
}

/// Values and references are in order after an error in the middle of an expression.
#[test]
fn errors_leave_nothing_behind() {
    prints(
        "On Error Resume Next\nDim a(3)\nFor i = 1 To 3000\na(1) = 1 + (2 + a(i + 3))\nNext\n? i; a(1)",
        &["3001  0"],
    );
}

/// An endless loop always comes back, and goes on where it was.
#[test]
fn endless_loops_pause() {
    let mut machine = machine("Sub Main ()\nDo\nn& = n& + 1\nLoop\nEnd Sub");
    let mut screen = Screen::default();

    for _ in 0..10 {
        assert_eq!(machine.run(1000, &mut screen), Pause::Budget);
    }
    assert!(!machine.can_start());
    assert_eq!(machine.start(0, Vec::new()), Err(NotStarted::Busy));
}

/// Long texts use up more of the budget.
#[test]
fn long_texts_cost_more() {
    let rounds = |length: u32| {
        let text = format!(
            "Sub Main ()\na$ = Space$({length})\nDo\nb$ = UCase$(a$)\n? \".\";\nLoop\nEnd Sub"
        );
        let mut screen = Screen::default();
        machine(&text).run(100_000, &mut screen);
        screen.0.len()
    };

    assert!(rounds(60_000) * 100 < rounds(1));
}

/// Dialogs pause the program until there is an answer.
#[test]
fn dialogs() {
    let text = "Sub Main ()\nMsgBox \"Hi\"\na = 1 + MsgBox(\"Sure?\", 4, \"T\")\n\
                ? a; InputBox$(\"Name\", , \"me\")\nEnd Sub";
    let mut machine = machine(text);
    let mut screen = Screen::default();

    let Pause::Ask(Question::Message { text, style, title }) = finish(&mut machine, &mut screen)
    else {
        panic!("there is no message");
    };
    assert_eq!((&*text, style, &*title), ("Hi", 0, ""));

    // The question stays until the right kind of answer.
    machine.answer(Reply::Text("no".into()));
    assert!(matches!(finish(&mut machine, &mut screen), Pause::Ask(_)));
    assert!(!machine.can_start());
    machine.answer(Reply::Button(1));

    let Pause::Ask(Question::Message { style, title, .. }) = finish(&mut machine, &mut screen)
    else {
        panic!("there is no second message");
    };
    assert_eq!((style, &*title), (4, "T"));
    machine.answer(Reply::Button(6));

    let Pause::Ask(Question::Input { suggestion, .. }) = finish(&mut machine, &mut screen) else {
        panic!("there is no question");
    };
    assert_eq!(&*suggestion, "me");
    machine.answer(Reply::Text("you".into()));

    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(screen.0, " 7 you\n");
}

/// Only `DoEvents` lets another procedure start on top of one that is running.
#[test]
fn events_interrupt() {
    let text = "Dim done\nSub Main ()\nDo\nDoEvents\nLoop Until done\n? \"end\"\nEnd Sub\n\
                Sub Click (index As Integer, ByVal name As String)\nindex = index + 1\n? index; name\ndone = 1\nEnd Sub\n\
                Sub Bad ()\nError 5\nEnd Sub";
    let mut machine = machine(text);
    let mut screen = Screen::default();
    let click = machine.find(0, "click").unwrap();
    let bad = machine.find(0, "bad").unwrap();

    assert_eq!(finish(&mut machine, &mut screen), Pause::DoEvents);
    assert_eq!(finish(&mut machine, &mut screen), Pause::DoEvents);
    assert!(machine.can_start());
    assert_eq!(
        machine.start(click, vec![Value::Integer(1)]),
        Err(NotStarted::Arguments)
    );
    let arguments = vec![Value::Long(1), "x".into()];
    assert_eq!(machine.start(click, arguments), Ok(()));
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(screen.0, " 2 x\nend\n");

    assert_eq!(machine.start(bad, Vec::new()), Ok(()));
    assert!(matches!(
        finish(&mut machine, &mut screen),
        Pause::Failed(Fault::ILLEGAL_CALL, Place { line: 14, .. })
    ));
    assert!(!machine.can_start());
}

/// The handler of the interrupted procedure is not for errors of an event.
#[test]
fn events_have_their_own_errors() {
    let text = "Sub Main ()\nOn Error Resume Next\nDoEvents\nEnd Sub\nSub Bad ()\nError 5\nEnd Sub";
    let mut machine = machine(text);
    let mut screen = Screen::default();

    assert_eq!(finish(&mut machine, &mut screen), Pause::DoEvents);
    let bad = machine.find(0, "bad").unwrap();
    assert_eq!(machine.start(bad, Vec::new()), Ok(()));
    assert!(matches!(
        finish(&mut machine, &mut screen),
        Pause::Failed(Fault(5), _)
    ));
}

/// `End` is the end.
#[test]
fn programs_end() {
    let mut machine = machine("Sub Main ()\n? 1\nEnd\n? 2\nEnd Sub");
    let mut screen = Screen::default();

    assert_eq!(finish(&mut machine, &mut screen), Pause::Ended);
    assert_eq!(finish(&mut machine, &mut screen), Pause::Ended);
    assert_eq!(screen.0, " 1 \n");
    assert!(!machine.can_start());
}

/// The line of a pause of the debugger.
#[track_caller]
fn line(pause: &Pause) -> u32 {
    match pause {
        Pause::Break(place) => place.line,
        other => panic!("this is no break: {other:?}"),
    }
}

/// Breakpoints, single steps and `Stop`.
#[test]
fn debugging() {
    let text = "Sub Main ()\na = 1\nHelp a\n? a\nStop\n? 2\nEnd Sub\nSub Help (b)\nb = 5\nb = b + 1\nEnd Sub";
    let mut machine = machine(text);
    let mut screen = Screen::default();
    let mut go = |machine: &mut Machine, step: Option<Step>| {
        if let Some(step) = step {
            machine.pause_after(step);
        }
        finish(machine, &mut screen)
    };

    machine.set_breakpoints(BTreeSet::from([Place { unit: 0, line: 3 }]));
    assert_eq!(line(&go(&mut machine, None)), 3);
    assert_eq!(line(&go(&mut machine, Some(Step::Into))), 8);
    assert_eq!(line(&go(&mut machine, Some(Step::Over))), 9);
    let lines: Vec<_> = machine.places().iter().map(|place| place.line).collect();
    assert_eq!(lines, [9, 3]);
    assert_eq!(line(&go(&mut machine, Some(Step::Out))), 4);
    assert_eq!(line(&go(&mut machine, None)), 5);
    assert_eq!(line(&go(&mut machine, Some(Step::Over))), 6);
    assert_eq!(go(&mut machine, None), Pause::Idle);
    assert_eq!(screen.0, " 6 \n 2 \n");
}

/// While the program is paused, single lines see the names of the procedure and can change everything.
/// Then the program goes on as if nothing had happened.
#[test]
fn lines_while_paused() {
    let text = "Dim shared1\nSub Main ()\nDim a(3), b$\nOn Error Resume Next\nn = 2: a(1) = 5\nFor i = 1 To 2\nStop\nNext\n? n; a(1); shared1; b$\nEnd Sub\n\
                Function Twice (x)\nTwice = 2 * x\nEnd Function\nSub Bad ()\nError 5\nEnd Sub\nSub Forever ()\nDo\nLoop\nEnd Sub";
    let source = Source {
        text,
        line: 1,
        items: &[],
    };
    let (image, mut debugger) = compile_for_debugger(&[source]).unwrap();
    let mut machine = Machine::new(image);
    machine.start(0, Vec::new()).unwrap();
    let mut screen = Screen::default();
    assert_eq!(line(&finish(&mut machine, &mut screen)), 7);

    let mut run = |machine: &mut Machine, line: &str, screen: &mut Screen| {
        let snippet = debugger.compile(line, machine.procedure().unwrap())?;
        let result = machine.execute(&snippet, screen);
        result.map_err(|fault| fault.to_string())
    };
    for (line, printed) in [
        ("? n, Twice(n + 1)", " 2             6 \n"),
        ("n = Twice(21): a(1) = a(1) + 1", ""),
        ("shared1 = 3: b$ = \"x\"", ""),
        ("For i = i To 1: ? i: Next: i = 1", " 1 \n"),
        ("Print_ = 1", "!Variable not defined: Print_"),
        ("new = 1", "!Variable not defined: new"),
        ("? 1 / 0", "!Division by zero"),
        ("Bad", "!Illegal function call"),
        ("Forever", "!Illegal function call"),
        ("MsgBox \"a\"", "!Illegal function call"),
        ("End", "!Illegal function call"),
        ("Dim c(5)", "!This is not possible here"),
        ("Exit Sub", "!This is not possible here"),
        ("On Error GoTo 0", "!This is not possible here"),
        ("Return", "!This is not possible here"),
        ("? \"still\"; n", "still 42 \n"),
    ] {
        screen.0.clear();
        let result = run(&mut machine, line, &mut screen);
        let seen = result.map_or_else(|problem| format!("!{problem}"), |()| screen.0.clone());
        assert_eq!(seen, printed, "{line}");
    }

    screen.0.clear();
    assert_eq!(line(&finish(&mut machine, &mut screen)), 7);
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(screen.0, " 42  6  3 x\n");
    assert!(machine.procedure().is_none());
}

/// A step over a call does not stop inside of it.
#[test]
fn steps_over_calls() {
    let mut machine = machine("Sub Main ()\nHelp\n? 1\nEnd Sub\nSub Help ()\na = 1\nEnd Sub");
    let mut screen = Screen::default();

    let mut lines = Vec::new();
    for _ in 0..4 {
        machine.pause_after(Step::Over);
        lines.push(line(&finish(&mut machine, &mut screen)));
    }
    assert_eq!(lines, [1, 2, 3, 4]);
}

/// Forms keep their procedures and variables to themselves, modules share them.
#[test]
fn units() {
    let own = "Dim own\nSub Main ()\nown = 1\nShared = 2\nHelp\n? own; Shared; Size\nEnd Sub\nSub Click ()\nEnd Sub";
    let other = "Dim own\nSub Click ()\nEnd Sub";
    let module =
        "Global Shared\nGlobal Const Size = 9\nSub Help ()\nown = 7\nShared = Shared + 1\nEnd Sub";
    let sources = [
        (own, form("Form1")),
        (other, form("Form2")),
        (module, Vec::new()),
    ];
    let sources = sources.each_ref().map(|(text, items)| Source {
        text,
        line: 1,
        items,
    });
    let mut machine = Machine::new(compile(&sources).expect("it is valid"));
    let mut screen = Screen::default();

    assert_ne!(machine.find(0, "click"), machine.find(1, "click"));
    let main = machine.find(0, "main").unwrap();
    machine.start(main, Vec::new()).unwrap();
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(screen.0, " 1  3  9 \n");

    let twice = [Source {
        text: "Sub A ()\nEnd Sub",
        line: 1,
        items: &[],
    }; 2];
    let problem = compile(&twice).expect_err("both have the same name");
    assert_eq!(
        (problem.unit, problem.to_string().as_str()),
        (1, "1:5: Duplicate definition: A")
    );
}

/// Problems in the source text tell where they are.
#[test]
fn problems() {
    for (body, expected) in [
        ("x = ", "2:5: Expected: expression"),
        ("x = \"a\" + 1", "2:5: Type mismatch"),
        ("x% = \"a\"", "2:6: Type mismatch"),
        ("If x Then\n? 1", "4:5: Expected: End If"),
        ("For i = 1 To 2\nNext k", "3:6: Next without For"),
        ("Exit For", "2:1: There is nothing to exit"),
        ("Foo 1", "2:1: Sub or Function not defined: Foo"),
        ("? Foo(1)", "2:3: Function or array not defined: Foo"),
        ("Dim a, A", "2:8: Duplicate definition: A"),
        ("x = 1 2", "2:7: Expected: end of statement"),
        ("Timer = 1", "2:1: Cannot be assigned: Timer"),
        ("Next", "2:1: Expected: End Sub"),
        ("x% = 99999", "2:6: Overflow"),
        ("Dim a(n)", "2:7: Constant expression required"),
        ("a$ = 1", "2:6: Type mismatch"),
        ("Dim x As Thing", "2:10: Type not defined: Thing"),
        ("? Left$(\"a\")", "2:3: Wrong number of arguments"),
    ] {
        let text = format!("Sub Main ()\n{body}\nEnd Sub");
        assert_eq!(problem(&text), expected, "{text}");
    }
    assert_eq!(problem("Sub Main ()\nx = 1"), "2:6: Expected: End Sub");
    assert_eq!(problem("x = 1"), "1:1: Invalid outside of a procedure");
}

/// Strange texts give a problem instead of exhausting the stack.
#[test]
fn deep_nesting_is_refused() {
    let many = |part: &str| part.repeat(50_000);

    for body in [
        format!("x = {}1", many("(")),
        format!("x = {}1", many("-")),
        format!("x = {}1", many("Not ")),
        format!("x = 1{}", many("+1")),
        many("Do\n"),
        many("If 1 Then "),
    ] {
        problem(&format!("Sub Main ()\n{body}\nEnd Sub"));
    }
}

/// Incomplete programs never make the compiler panic.
#[test]
fn every_beginning_of_a_program_is_handled() {
    let text = "Type T\na As Integer\nEnd Type\nDim v(1 To 3) As T, s$\nFunction F% (x, ByVal y&)\n\
                Select Case x\nCase 1 To 2, Is > 3: F = 1\nCase Else\nEnd Select\nEnd Function\n\
                Sub Main ()\nOn Error GoTo e\nFor i% = 1 To 3 Step 1\nv(i%).a = F((i), 2) ^ -&H1F\nNext i%\n\
                Do Until i > 3: i = i + 1: Loop\nMid$(s$, 1, 2) = \"ä\"\"\"\nDebug.Print Tab(3); s$,\ne: Resume Next\nEnd Sub";
    image(text);

    for (end, _) in text.char_indices() {
        let source = Source {
            text: &text[..end],
            line: 1,
            items: &form("Form1"),
        };
        let _ = compile(&[source]);
    }
}
