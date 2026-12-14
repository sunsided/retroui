//! What only shows with certain values. `cargo mutants` has found that nothing else tests it.

use crate::value::MAX_TEXT;

use super::{
    Event, Fault, Machine, Pause, Project, Screen, fails,
    files::{Disk, run as run_with_files},
    finish,
    forms::{FORM2, prints as form_prints, two_forms, with_arrays},
    image, machine, prints, problem, program_prints, run,
};

/// The type of a result decides how many digits there are, and when it is too large.
#[test]
fn types_of_results() {
    prints(
        "? 1 / 3; 1& / 3; 1 / 3&; 1 / 3#",
        &[".3333333  .333333333333333  .333333333333333  .333333333333333"],
    );
    prints("? .1! + 1; .1! + 1&", &["1.1  1.10000000149012"]);
    prints("? 300 * 300&; 30000 - -30000&", &["90000  60000"]);
    prints(
        "? 70000 \\ 2; 70000 Mod 65536; 1 Or 65536",
        &["35000  4464  65537"],
    );
    prints("? -32768& \\ -1", &["32768"]);
    fails("? 300 * 300", Fault::OVERFLOW, 2);
    fails("? (-32767 - 1) \\ -1", Fault::OVERFLOW, 2);
    fails("? (-32767 - 1) \\ 1 - 1", Fault::OVERFLOW, 2);
}

/// Comparisons, logic and powers at their edges.
#[test]
fn operators() {
    prints(
        "? 1 > 2; 2 > 2; 3 > 2; 1 >= 2; 2 >= 2; 3 >= 2",
        &["0  0 -1  0 -1 -1"],
    );
    prints(
        "? 6 Or 3; 6 Xor 3; 6 Eqv 3; 6 Imp 3; Not 5&",
        &["7  5 -6 -5 -6"],
    );
    prints(
        "? (-2) ^ 3; 0 ^ 2; 0 ^ 0; 4 ^ .5; 0 ^ .5",
        &["-8  0  1  2  0"],
    );
    fails("? 0 ^ -1", Fault::DIVISION, 2);
    fails("? (-8) ^ .5", Fault::ILLEGAL_CALL, 2);
}

/// Functions for numbers at their edges.
#[test]
fn functions_of_numbers() {
    prints(
        "? Abs(-3.5); Abs(2); Sgn(-.5); Sgn(0); Sgn(.5)",
        &["3.5  2 -1  0  1"],
    );
    prints(
        "? Atn(1); Tan(1); Sqr(0); Log(1)",
        &[".785398163397448  1.5574077246549  0  0"],
    );
    prints(
        "? Hex$(-1); \" \"; Hex$(-1&); \" \"; Oct$(-1)",
        &["FFFF FFFFFFFF 177777"],
    );
    prints(
        "? Format$(1234567, \"#,##0\"); Format$(0, \"0;-;\"\"a;b\"\"\")",
        &["1,234,567a;b"],
    );
    fails("? Log(0)", Fault::ILLEGAL_CALL, 2);
    fails("? Sqr(-1)", Fault::ILLEGAL_CALL, 2);
    fails("Error 0", Fault::ILLEGAL_CALL, 2);
}

/// Functions for texts at their edges.
#[test]
fn functions_of_texts() {
    prints(
        "? LCase$(\"AbÄ\"); \"<\"; LTrim$(\"  a \"); \"|\"; RTrim$(\" b  \"); \">\"",
        &["abä<a | b>"],
    );
    prints(
        "? InStr(3, \"abc\", \"c\"); InStr(4, \"abc\", \"\"); InStr(5, \"abc\", \"\"); InStr(\"\", \"\")",
        &["3  4  0  0"],
    );
    prints("? \"abc\"; Tab(4); \"d\"; Tab(3); \"e\"", &["abcd", "e"]);

    for (largest, larger) in [
        ("Space$(n&)", "Space$(n& + 1)"),
        ("String$(n&, \"a\")", "String$(n& + 1, \"a\")"),
        ("Space$(n& - 1) + \"a\"", "Space$(n&) + \"a\""),
    ] {
        prints(
            &format!("n& = {MAX_TEXT}\n? Len({largest})"),
            &[&MAX_TEXT.to_string()],
        );
        let body = format!("n& = {MAX_TEXT}\na$ = {larger}");
        fails(&body, Fault::STRING_SPACE, 3);
    }
}

/// Arguments that are no variables reach a procedure as copies.
#[test]
fn arguments() {
    let program = |body: &str| {
        format!(
            "Const C = 2\nSub Twice (n)\nn = n * 2\n? n;\nEnd Sub\n\
             Function Four ()\nFour = 4\nEnd Function\n\
             Sub Main ()\n{body}\nEnd Sub"
        )
    };
    let body = "Twice C: Twice Four: Twice True: Twice Err: Twice new\n? C; new";
    program_prints(&program(body), &["4  8 -2  0  0  2  0"]);
    assert_eq!(
        problem(&program("Dim a(2)\nTwice a()")),
        "11:7: The parameter has another type"
    );

    for header in ["ByVal a()", "ByVal p As P"] {
        let text = format!("Type P\nx\nEnd Type\nSub S ({header})\nEnd Sub");
        let expected = "4:14: ByVal is only for single values";
        assert_eq!(problem(&text), expected);
    }
}

/// An error leaves exactly the procedures that do not handle it, and references stay valid.
#[test]
fn errors_in_procedures() {
    program_prints(
        "Sub Inner ()\nError 7\n? \"no\"\nEnd Sub\n\
         Sub Outer (a, ByVal b, c)\nOn Error GoTo oops\nTake a, c, 1 / 0\n? \"no\"\n\
         oops: Inner2 a\na = a + 1: b = b + 1: c = c + 1\nEnd Sub\n\
         Sub Inner2 (a)\na = a + 10\nEnd Sub\n\
         Sub Take (a, b, c)\nEnd Sub\n\
         Sub Main ()\nx = 1: y = 2: z = 3\nOuter x, y, z\n? x; y; z\n\
         On Error GoTo last\nInner\n? \"no\"\nlast: ? Err\nEnd Sub",
        &["12  2  4", "7"],
    );
    fails(
        "If 0 Then\na = 1\nElseIf 1 / 0 Then\nEnd If",
        Fault::DIVISION,
        4,
    );
}

/// Sizes of arrays can be constants, and only the last dimension changes with `Preserve`.
#[test]
fn sizes_of_arrays() {
    program_prints(
        "Option Explicit\nOption Base 0\nConst Two = 2, Four = Two * 2, No = False\n\
         Dim a(Two To Four), b(Two To 2), c(No To 1)\n\
         Sub Main ()\n? LBound(a); UBound(a); LBound(b); UBound(b); LBound(c)\nEnd Sub",
        &["2  4  2  2  0"],
    );
    prints(
        "ReDim a(1, 1 To 2)\na(1, 1) = 5\nReDim Preserve a(1, 1 To 3)\n? a(1, 1); a(1, 3)",
        &["5  0"],
    );
    for other in ["a(2, 1 To 2)", "a(1, 0 To 2)"] {
        let body = format!("ReDim a(1, 1 To 2)\nReDim Preserve {other}");
        fails(&body, Fault::SUBSCRIPT, 3);
    }

    let many = vec!["0"; 61].join(", ");
    let most = vec!["0"; 60].join(", ");
    prints(
        &format!("Dim a({most})\na({most}) = 3\n? a({most})"),
        &["3"],
    );
    for body in [format!("Dim a({many})"), format!("Dim a(1)\n? a({many})")] {
        let problem = problem(&format!("Sub Main ()\n{body}\nEnd Sub"));
        assert!(problem.ends_with("Too many dimensions"), "{problem}");
    }
}

/// Elements of records are found in variables, arrays and arguments.
#[test]
fn places_in_records() {
    program_prints(
        "Type P\nx As Integer\ny As Integer\nEnd Type\nType L\na As P\nb As P\nEnd Type\n\
         Dim g As L, f As L\n\
         Sub Show (l As L)\n? l.a.x; l.a.y; l.b.x; l.b.y\nEnd Sub\n\
         Sub Main ()\nDim k As Integer, l As L\n\
         l.a.x = 1: l.a.y = 2: l.b.x = 3: l.b.y = 4\nShow l\n\
         f.a.x = 5: f.b.y = 6: g.b.x = 7\nShow f: Show g\nEnd Sub",
        &["1  2  3  4", "5  0  0  6", "0  0  7  0"],
    );
}

/// Whole arrays and records are no values, and their elements need a subscript.
#[test]
fn places_without_values() {
    for (body, expected) in [
        ("Dim p(2) As P\np.x = 1", "Subscript missing"),
        ("Dim p As P, q As Q\np = q", "Type mismatch"),
        ("Dim p As P\np(1).x = 1", "No array: p"),
    ] {
        let types = "Type P\nx\nEnd Type\nType Q\ny\nEnd Type";
        let problem = problem(&format!("{types}\nSub Main ()\n{body}\nEnd Sub"));
        assert!(problem.ends_with(expected), "{body}: {problem}");
    }
}

/// Spellings that are rare, but allowed.
#[test]
fn rare_spellings() {
    prints("Let a = 5\n? a", &["5"]);
    prints("GoTo 100000\n? 1\n100000 ? 2", &["2"]);
    program_prints(
        ": Private Sub One ()\n? 1;\nEnd Sub\n\nType T\n\na As Integer\n\nEnd Type\n\
         Public Function Two ()\nTwo = 2\nEnd Function\n\
         Sub Main ()\nOne\n? Two()\nEnd Sub",
        &["1  2"],
    );

    let mut machine = machine("Sub Main ()\nMsgBox \"a\", , \"T\"\nEnd Sub");
    let pause = finish(&mut machine, &mut Screen::default());
    assert!(matches!(pause, Pause::Ask(_)));
}

/// Mistakes that the compiler has to find, because the machine would not.
#[test]
fn rare_problems() {
    for (body, expected) in [
        ("For s$ = 1 To 2\nNext", "For needs a number variable"),
        (
            "Dim a As Integer\na$ = \"x\"",
            "The variable has another type",
        ),
        (
            "Dim a() As Integer\nReDim a(3) As String",
            "The array has another type",
        ),
        (
            "Dim a() As Integer\nReDim a$(3)",
            "The array has another type",
        ),
        (
            "Dim a(3)\nReDim a(4)",
            "Only arrays without a size can be changed",
        ),
        ("ReDim a", "Expected: size of the array"),
        ("Dim a(3)\n? a", "Subscript missing"),
        ("Dim a(3)\n? LBound(a(1))", "Expected: array"),
        ("? LBound(b)", "Expected: array"),
        ("Dim a(5 To 4)", "Subscript out of range"),
        ("MsgBox", "Wrong number of arguments"),
        ("MsgBox , 1", "Wrong number of arguments"),
        ("MsgBox 1, 2, 3, 4", "Wrong number of arguments"),
        ("DoEvents 1", "Wrong number of arguments"),
        ("GoTo If", "Expected: label"),
        ("Dim a% As String", "The type does not match the name"),
    ] {
        let problem = problem(&format!("Sub Main ()\n{body}\nEnd Sub"));
        assert!(problem.ends_with(expected), "{body}: {problem}");
    }
    for (text, expected) in [
        ("Option Base 2", "1:13: Expected: 0 or 1"),
        (
            "Option Base 1 Sub A ()\nEnd Sub",
            "1:15: Expected: end of statement",
        ),
        (
            "Sub A () As Integer\nEnd Sub",
            "1:5: Only a Function has a type",
        ),
    ] {
        assert_eq!(problem(text), expected, "{text}");
    }
}

/// A statement can have 250 operators, and a record 1000 elements.
#[test]
fn limits_of_programs() {
    let sum = |count: usize| format!("Sub Main ()\na = 1{}\n? a\nEnd Sub", "+1".repeat(count));
    program_prints(&sum(250), &["251"]);
    assert!(problem(&sum(251)).ends_with("Expression too complex"));

    let record = |count: usize| {
        let fields: Vec<_> = (0..count).map(|index| format!("a{index}\n")).collect();
        let fields = fields.concat();
        format!("Type T\n{fields}End Type\nSub Main ()\nEnd Sub")
    };
    assert_eq!(
        image(&record(1000)).code.len(),
        image(&record(1)).code.len()
    );
    assert!(problem(&record(1001)).ends_with("Type too large"));
}

/// Arrays can have 262144 elements together.
#[test]
fn limits_of_memory() {
    prints("n& = 262143\nReDim a(n&)\na(n&) = 1\n? a(n&)", &["1"]);
    fails("n& = 262144\nReDim a(n&)", Fault::OUT_OF_MEMORY, 3);
}

/// What was removed from forms makes room for something else.
#[test]
fn room_on_forms() {
    let big = "a$ = String$(50000, \"a\")\nFor i = 1 To 20\n";
    for body in [
        "List1.AddItem a$: List1.RemoveItem 0",
        "List1.AddItem a$: List1.AddItem a$: List1.Clear",
        "List1.AddItem \"\": List1.List(0) = a$: List1.List(0) = \"\"",
        "Label1.Tag = a$: Label1 = a$: Label1 = \"\"",
    ] {
        form_prints(&format!("{big}{body}\nNext\n? i"), &["21"]);
    }
    // Nothing of this is ever removed.
    for body in [
        "List1.AddItem a$",
        "List1.AddItem \"\": List1.List(i - 1) = a$",
    ] {
        let body = format!("On Error GoTo full\n{big}{body}\nNext\nfull: ? i; Err");
        form_prints(&body, &["6  7"]);
    }

    let body = "a$ = String$(60000, \"a\")\nOn Error GoTo full\n\
                Tag = a$: Label1.Tag = a$: Text1 = a$: Text1.Tag = a$: ? 4: Caption = a$: ? 5\n\
                full: ? Err: Tag = \"\": Caption = a$: ? Len(Caption)";
    form_prints(body, &["4", "7", "60000"]);

    let mut machine = with_arrays(
        "Sub Form_Load ()\nFor i = 1 To 20\nLoad Text1(5): Text1(5).Tag = String$(50000, \"a\")\n\
         Unload Text1(5)\nNext\n? i\nEnd Sub",
    );
    let mut screen = Screen::default();
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(screen.0, " 21 \n");
}

/// The selected line of a list stays selected, whatever happens to the others.
#[test]
fn selected_lines() {
    let fill = "For i = 0 To 3: List1.AddItem Chr$(97 + i): Next\nList1.ListIndex = 1\n";
    for (body, expected) in [
        ("List1.AddItem \"x\", 1", "2 b"),
        ("List1.AddItem \"x\", 2", "1 b"),
        ("List1.RemoveItem 0", "0 b"),
        ("List1.RemoveItem 1", "-1"),
        ("List1.RemoveItem 2", "1 b"),
    ] {
        form_prints(
            &format!("{fill}{body}\n? List1.ListIndex; List1"),
            &[expected],
        );
    }
}

/// The random numbers depend on the seed, and on all of its bits.
#[test]
fn seeds() {
    let first = |seed: &str| run(&format!("Sub Main ()\nRandomize {seed}\n? Rnd\nEnd Sub")).0;

    assert_eq!(first("1"), first("1"));
    let all: std::collections::BTreeSet<_> =
        ["0", "1", "2", "-1", "1.5", "1E200"].map(first).into();
    assert_eq!(all.len(), 6);
}

/// A file only has forms and modules, and forms only have controls with known properties.
#[test]
fn mistakes_in_files() {
    let outside = "Expected: Begin Form or Begin Module";
    let unknown = "Expected: Begin, End or a property";
    for (text, expected) in [
        ("Begin Thing A\nEnd", outside),
        ("Start Form A\nEnd", unknown),
        ("Begin Form A$\nEnd", unknown),
        ("Begin Form If\nEnd", unknown),
        (
            "Begin Form A\nBegin Label Form\nEnd\nEnd",
            "Duplicate definition: Form",
        ),
        (
            "Begin Form A\nBegin Label a\nEnd\nEnd",
            "Duplicate definition: a",
        ),
        (
            "Begin Form A\nInterval = 1\nEnd",
            "Property not found: Interval",
        ),
        (
            "Begin Form A\nBegin ListBox B\nListCount = 1\nEnd\nEnd",
            "Property not found: ListCount",
        ),
    ] {
        let problem = Project::parse(text).expect_err(text).to_string();
        assert!(problem.ends_with(expected), "{text}: {problem}");
    }
    assert!(Project::parse("Begin Form A\nBegin Label B\nEnabled = Maybe\nEnd\nEnd").is_err());

    // Neither of these lines begins another module.
    let code = "begin other\nstart module B\n";
    let project = Project::parse(&format!("Begin Module A\nEnd\n{code}")).unwrap();
    assert_eq!(project.units.len(), 1);
}

/// Each form closes on its own, and tells when its size has changed.
#[test]
fn events_of_forms() {
    let first = "Sub Form_Load ()\nForm2.Show\nWidth = 100\nEnd Sub\n\
                 Sub Form_Resize ()\n? \"size\"\nEnd Sub";
    let mut machine = two_forms(first, "");
    let mut screen = Screen::default();
    assert!(!machine.is_there(FORM2));
    assert!(machine.is_handling(Event::Load) && !machine.is_handling(Event::Resize));
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(screen.0, "load2\nsize\n");
    assert!(machine.is_there(FORM2) && !machine.is_handling(Event::Load));

    assert!(machine.close(FORM2) && machine.close(0));
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(machine.visible(), [0; 0]);
}

/// `FreeFile` is the least number that no open file has.
#[test]
fn free_numbers_of_files() {
    let mut disk = Disk::default();
    run_with_files(
        &mut disk,
        "Open \"a\" For Output As #1: Open \"b\" For Output As #3\n\
         Debug.Print FreeFile;: Open \"c\" For Output As #2: Debug.Print FreeFile",
    );
    assert_eq!(disk.printed(), " 2  4 \n");
}

/// A line in the Immediate window changes nothing about the dialog that is open.
#[test]
fn dialogs_survive_a_line() {
    let project = Project::parse(
        "Begin Form Form1\nEnd\nSub Form_Load ()\nForm2.Show 1\n? \"then\"\nEnd Sub\n\
         Begin Form Form2\nEnd\nSub Form_Click ()\nStop\nHide\nEnd Sub",
    );
    let (image, mut debugger) = project.unwrap().compile_for_debugger().unwrap();
    let mut machine = Machine::new(image);
    let mut screen = Screen::default();
    machine.open(0);
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    machine.fire(1, Event::Click);
    assert!(matches!(finish(&mut machine, &mut screen), Pause::Break(_)));

    for (line, expected) in [
        ("? 1;", Ok(())),
        ("Form1.Hide: Form1.Show 1", Err(Fault::ILLEGAL_CALL)),
    ] {
        let snippet = debugger.compile(line, machine.procedure().unwrap());
        assert_eq!(machine.execute(&snippet.unwrap(), &mut screen), expected);
        assert_eq!(machine.dialog(), Some(1), "{line}");
    }

    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!((&*screen.0, machine.dialog()), (" 1 then\n", None));
}
