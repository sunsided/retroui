//! Properties that hold for all programs and values.

use std::collections::BTreeMap;

use proptest::{collection::vec, prelude::*, sample::select};

use super::{Screen, finish, machine};
use crate::{
    Fault, Item, Kind, Object, Pause, Project, Source, Value, compile,
    object::{Class, Property},
    project::{self, Unit},
    value::{Binary, MAX_TEXT, format, parse, text},
};

/// Parts of the language, which are more likely to make sense in a row than any characters.
const WORDS: &[&str] = &[
    "\n",
    "\n",
    "\n",
    ":",
    "(",
    ")",
    ",",
    ";",
    "=",
    "<>",
    "+",
    "-",
    "*",
    "/",
    "\\",
    "^",
    "&",
    "#",
    ".",
    "_",
    "'",
    "\"",
    "1",
    "0",
    "32767",
    "&HFFFF",
    "1.5E3",
    "\"text\"",
    "a",
    "a$",
    "b%",
    "c()",
    "Sub Main ()",
    "End Sub",
    "End",
    "If",
    "Then",
    "Else",
    "ElseIf",
    "End If",
    "For",
    "To",
    "Step",
    "Next",
    "Do",
    "Loop",
    "While",
    "Wend",
    "Until",
    "Exit",
    "Select Case",
    "Case",
    "Is",
    "End Select",
    "GoTo",
    "GoSub",
    "Return",
    "On Error",
    "Resume",
    "Dim",
    "ReDim",
    "Preserve",
    "Static",
    "Const",
    "Global",
    "Type",
    "End Type",
    "As",
    "Integer",
    "String",
    "Function",
    "End Function",
    "Call",
    "Print",
    "Debug.Print",
    "Open",
    "Close",
    "Input",
    "Line Input",
    "Write",
    "Line",
    "Circle",
    "PSet",
    "Cls",
    "Form1",
    "Text1",
    "Caption",
    "Show",
    "Hide",
    "Load",
    "Unload",
    "MsgBox",
    "Len",
    "Mid$",
    "Not",
    "And",
    "Mod",
    "DefInt",
    "Option Explicit",
    "Let",
    "Kill",
];

/// Any text, or words of the language in any order.
fn source() -> impl Strategy<Value = String> {
    prop_oneof![
        any::<String>(),
        vec(select(WORDS), 0..60).prop_map(|words| words.join(" ")),
        vec(select(WORDS), 0..60)
            .prop_map(|words| format!("Sub Main ()\n{}\nEnd Sub", words.join(" "))),
    ]
}

/// A value of any type that programs can have.
fn value() -> impl Strategy<Value = Value> {
    prop_oneof![
        any::<i16>().prop_map(Value::Integer),
        any::<i32>().prop_map(Value::Long),
        single().prop_map(Value::Single),
        double().prop_map(Value::Double),
        ".{0,8}".prop_map(|text| Value::Text(text.into())),
    ]
}

/// Any finite number with the precision of [`Kind::Single`].
fn single() -> impl Strategy<Value = f32> {
    any::<f32>().prop_filter("numbers are finite", |number| number.is_finite())
}

/// Any finite number.
fn double() -> impl Strategy<Value = f64> {
    any::<f64>().prop_filter("numbers are finite", |number| number.is_finite())
}

/// An expression that is a number, of the variables `a` to `c`, `d(0)` to `d(3)` and `i`.
fn number() -> impl Strategy<Value = String> {
    let leaf = prop_oneof![
        (-40_000..40_000_i32).prop_map(|number| number.to_string()),
        select(&["a", "b%", "c#", "d(1)", "d(i And 3)", "i", "Err", "Len(t$)"][..])
            .prop_map(String::from),
    ];

    leaf.prop_recursive(3, 12, 2, |inner| {
        let operators = [
            "+", "-", "*", "/", "\\", "Mod", "^", "=", "<", "And", "Or", "Xor", "Imp",
        ];
        prop_oneof![
            (inner.clone(), select(operators.to_vec()), inner.clone())
                .prop_map(|(left, operator, right)| format!("({left} {operator} {right})")),
            inner.prop_map(|argument| format!("Twice(({argument}))")),
        ]
    })
}

/// Statements that always come to an end.
fn statements() -> impl Strategy<Value = String> {
    let leaf = prop_oneof![
        (select(&["a", "b%", "c#", "d(i And 3)"][..]), number())
            .prop_map(|(variable, value)| format!("{variable} = {value}")),
        number().prop_map(|value| format!("Debug.Print {value}; t$")),
        number().prop_map(|value| format!("t$ = Left$(t$ & Str$({value}), 20)")),
        Just("On Error Resume Next".into()),
        Just("On Error GoTo 0".into()),
        Just("DoEvents".into()),
    ]
    .boxed();
    // Loops are not inside of each other, as they share their variable and might not end.
    let simple = block(leaf.clone());

    let nested = leaf.prop_recursive(3, 24, 4, move |inner| {
        let body = block(inner);
        prop_oneof![
            (number(), body.clone(), body.clone()).prop_map(|(condition, yes, no)| format!(
                "If {condition} Then\n{yes}\nElse\n{no}\nEnd If"
            )),
            (0..4, simple.clone())
                .prop_map(|(last, body)| format!("For i = 0 To {last}\n{body}\nNext")),
            (number(), body.clone(), body).prop_map(|(choice, one, other)| format!(
                "Select Case {choice}\nCase Is < 0, 1 To 9\n{one}\nCase Else\n{other}\nEnd Select"
            )),
        ]
    });

    block(nested.boxed())
}

/// A few statements in a row.
fn block(statement: BoxedStrategy<String>) -> BoxedStrategy<String> {
    vec(statement, 1..4)
        .prop_map(|lines| lines.join("\n"))
        .boxed()
}

/// Runs a program in steps of `budget` up to its end. Returns what it prints and how it ends.
fn in_steps(text: &str, budget: u32) -> (String, Pause) {
    let (mut machine, mut screen) = (machine(text), Screen::default());

    for _ in 0..1_000_000 {
        match machine.run(budget, &mut screen) {
            Pause::Budget | Pause::DoEvents => {}
            pause => return (screen.0, pause),
        }
    }

    panic!("the program does not end:\n{text}");
}

/// A property of a control with a value that the designer can give to it.
fn property(class: Class) -> impl Strategy<Value = (Property, Value)> {
    // Control characters have no place in a file.
    let value = prop_oneof![
        (-500..500_i32).prop_map(Value::Long),
        (-500..500_i16).prop_map(|number| Value::Single(f32::from(number) / 8.0)),
        "\\PC{0,12}".prop_map(|text| Value::Text(text.into())),
    ];

    (select(class.properties()), value)
}

/// A control that contains no others.
fn control() -> impl Strategy<Value = Object> {
    let classes = vec![
        Class::Label,
        Class::TextBox,
        Class::CommandButton,
        Class::CheckBox,
        Class::ListBox,
        Class::Timer,
        Class::OptionButton,
        Class::ComboBox,
        Class::HScrollBar,
        Class::VScrollBar,
    ];

    select(classes).prop_flat_map(|class| {
        vec(property(class), 0..6).prop_map(move |changes| {
            let mut object = Object::new(class);
            for (property, value) in changes {
                // Not all of them are valid.
                let _ = object.set(property, value);
            }

            object
        })
    })
}

proptest! {
    /// Whatever somebody types, it compiles or is a problem inside of the text.
    #[test]
    fn any_text_compiles_or_has_a_problem(text in source()) {
        let items = [Item { name: "Form1".into(), object: Object::new(Class::Form) }];
        let source = Source { text: &text, line: 1, items: &items };

        if let Err(problem) = compile(&[source]) {
            let lines = u32::try_from(text.lines().count()).unwrap();
            prop_assert!((1..=lines + 1).contains(&problem.position.line), "{problem}");
            prop_assert!(problem.position.column > 0);
            prop_assert!(!problem.text.is_empty());
        }
    }

    /// The same for a whole file. What can be read can also be written and read again.
    #[test]
    fn any_file_is_read_or_has_a_problem(text in source(), head in any::<bool>()) {
        let text = if head { format!("Begin Form Form1\nEnd\n{text}") } else { text };

        if let Ok(project) = Project::parse(&text) {
            let file = project.to_text();
            let again = Project::parse(&file);
            prop_assert_eq!(again.map(|project| project.to_text()), Ok(file));
        }
    }

    /// It makes no difference how often a program is interrupted.
    #[test]
    fn interruptions_change_nothing(body in statements()) {
        let text = format!(
            "Dim d(3) As Single\nSub Main ()\n{body}\nDebug.Print a; b%; c#; t$\nEnd Sub\n\
             Function Twice (n)\nTwice = n * 2\nEnd Function",
        );

        // The compiler finds numbers that never fit.
        let source = Source { text: &text, line: 1, items: &[] };
        prop_assume!(compile(&[source]).is_ok());

        let expected = in_steps(&text, u32::MAX);
        for budget in [1, 2, 13] {
            prop_assert_eq!(in_steps(&text, budget), expected.clone(), "{} in {}", budget, text);
        }
    }

    /// All properties of a project survive in its file.
    #[test]
    fn projects_survive_in_a_file(controls in vec(control(), 0..6), code in "[a-z' \n]{0,40}") {
        let mut unit = Unit::form("Form1");
        for (index, object) in controls.into_iter().enumerate() {
            unit.items.push(Item { name: format!("Item{index}"), object });
        }
        unit.code = code;
        let project = Project { units: vec![unit, Unit::module("Module1")] };

        let read = Project::parse(&project.to_text()).unwrap();
        prop_assert_eq!(read.units.len(), 2);
        for (item, expected) in read.units[0].items.iter().zip(&project.units[0].items) {
            prop_assert_eq!(&item.name, &expected.name);
            for property in expected.object.class.properties() {
                let (value, expected) = (item.object.get(*property), expected.object.get(*property));
                prop_assert!(is_close(&value, &expected), "{:?}: {:?}", value, expected);
            }
        }
        prop_assert_eq!(read.to_text(), project.to_text());
    }

    /// What the designer shows can be typed again.
    #[test]
    fn shown_properties_can_be_typed(object in control()) {
        for property in object.class.properties() {
            let value = object.get(*property);
            let typed = project::typed(*property, &project::shown(*property, &value));
            let typed = typed.and_then(|typed| typed.convert(value.kind()).ok());
            prop_assert!(typed.is_some_and(|typed| is_close(&typed, &value)), "{:?}", value);
        }
    }

    /// Whole numbers are exact as texts, and the others have their precision.
    #[test]
    fn numbers_survive_as_texts(whole in any::<i32>(), single in single(), double in double()) {
        prop_assert_eq!(parse(&text(&Value::Long(whole))).to_bits(), f64::from(whole).to_bits());

        let close = |shown: f64, number: f64, precision: f64| {
            (shown - number).abs() <= number.abs() * precision + f64::MIN_POSITIVE
        };
        // The largest numbers round up to something that is too large.
        prop_assume!(double.abs() < 1.797_693_134_862_31e308);
        let shown = parse(&text(&Value::Double(double)));
        prop_assert!(close(shown, double, 5.1e-15), "{double:e} is {shown:e}");
        let shown = parse(&text(&Value::Single(single)));
        prop_assert!(close(shown, single.into(), 5.1e-7), "{single:e} is {shown:e}");
    }

    /// `Val` takes anything, and `Format$` any pattern. Both know no infinity.
    #[test]
    fn any_text_is_a_number_and_a_pattern(text in any::<String>(), number in double()) {
        prop_assert!(parse(&text).is_finite());
        let _ = format(number, &text);
    }

    /// `Format$` rounds to the right number of decimals and only adds commas.
    #[test]
    fn formats_round(number in -1e9..1e9_f64, decimals in 1..6_usize) {
        let shown = format(number, &format!("#,##0.{}", "0".repeat(decimals)));

        let (_, fraction) = shown.split_once('.').unwrap();
        prop_assert_eq!(fraction.len(), decimals);
        let error = (parse(&shown.replace(',', "")) - number).abs();
        let half = 0.5 * 10_f64.powi(-i32::try_from(decimals).unwrap());
        prop_assert!(error <= half + number.abs() * 1e-15, "{shown}");
    }

    /// Operators follow the types they promise, and their results stay finite and short.
    #[test]
    fn operators_keep_their_promise(operator in operator(), left in value(), right in value()) {
        let promised = operator.kind(left.kind(), right.kind());

        match operator.apply(&left, &right) {
            Ok(result) => {
                prop_assert_eq!(Some(result.kind()), promised);
                prop_assert!(result.to_double().is_ok_and(f64::is_finite) || result.kind() == Kind::Text);
                if let Value::Text(text) = result {
                    prop_assert!(text.len() <= MAX_TEXT);
                }
            }
            Err(Fault::TYPE_MISMATCH) => prop_assert_eq!(promised, None),
            Err(_) => prop_assert!(promised.is_some()),
        }
    }

    /// Arrays keep what is written to them, also when the last dimension grows or shrinks.
    #[test]
    fn arrays_keep_their_values(
        writes in vec((0..4_i32, -2..5_i32, any::<i16>()), 1..20),
        last in -2..8_i32,
    ) {
        let mut expected = BTreeMap::new();
        let mut lines = vec![String::from("ReDim a(3, -2 To 4) As Integer")];
        for (row, column, value) in writes {
            lines.push(format!("a({row}, {column}) = {value}"));
            expected.insert((row, column), value);
        }
        lines.push(format!("ReDim Preserve a(3, -2 To {last}) As Integer"));
        lines.push(format!("For i = -2 To {last}: For j = 0 To 3: Debug.Print a(j, i): Next: Next"));
        let body = lines.join("\n");

        let mut screen = Screen::default();
        let pause = finish(&mut machine(&format!("Sub Main ()\n{body}\nEnd Sub")), &mut screen);
        prop_assert_eq!(pause, Pause::Idle);
        let printed: Vec<i16> = screen.0.lines().map(|line| line.trim().parse().unwrap()).collect();
        let places = (-2..=last).flat_map(|column| (0..4).map(move |row| (row, column)));
        let expected: Vec<_> = places
            .map(|place| expected.get(&place).copied().unwrap_or(0))
            .collect();
        prop_assert_eq!(printed, expected);
    }

    /// `Input #` reads what `Write #` has written.
    #[test]
    fn files_keep_their_values(words in vec("[^\"\\pC]{0,12}", 1..6), number in any::<i32>()) {
        let mut disk = super::files::Disk::default();
        let list = words.join("\", \"");
        let reads = "Input #1, t$: Debug.Print t$\n".repeat(words.len());
        super::files::run(&mut disk, &format!(
            "Open \"f\" For Output As 1: Write #1, {number}, \"{list}\": Close\n\
             Open \"f\" For Input As 1: Input #1, n&: Debug.Print n&\n{reads}Debug.Print EOF(1);",
        ));

        let expected = words.join("\n");
        let sign = if number < 0 { "" } else { " " };
        prop_assert_eq!(disk.printed(), format!("{sign}{number} \n{expected}\n-1 "));
    }
}

/// Any operator between two values.
fn operator() -> impl Strategy<Value = Binary> {
    select(vec![
        Binary::Power,
        Binary::Multiply,
        Binary::Divide,
        Binary::DivideWhole,
        Binary::Modulo,
        Binary::Add,
        Binary::Subtract,
        Binary::Join,
        Binary::Equal,
        Binary::Less,
        Binary::GreaterOrEqual,
        Binary::And,
        Binary::Xor,
        Binary::Equivalent,
        Binary::Implies,
    ])
}

/// Whether two values are the same up to the digits that a text shows.
fn is_close(left: &Value, right: &Value) -> bool {
    match (left.to_double(), right.to_double()) {
        (Ok(a), Ok(b)) => (a - b).abs() <= b.abs() * 1e-6,
        _ => left == right,
    }
}
