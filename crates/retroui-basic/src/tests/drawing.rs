//! Tests of everything that draws.

use std::rc::Rc;

use super::{Screen, finish};
use crate::{
    Fault, Machine, Outside, Pause, Project,
    object::{Event, Mark, Property},
};

/// A form with two picture boxes in an array, whose procedure for `Form_Load` has this code.
fn form(code: &str) -> Machine {
    let text = format!(
        "Begin Form Form1\nBegin PictureBox Picture1\nIndex = 0\nEnd\n\
         Begin PictureBox Picture1\nIndex = 1\nEnd\nEnd\n\
         Sub Form_Load ()\n{code}\nEnd Sub\n\
         Function Pick (n)\nDebug.Print \"pick\";\nPick = n\nEnd Function\n\
         Sub Form_MouseMove (Button As Integer, Shift As Integer, X As Single, Y As Single)\n\
         Debug.Print \"move\"; X; Y;\nEnd Sub\n\
         Sub Picture1_MouseDown (Index As Integer, Button As Integer, Shift As Integer, X As Single, Y As Single)\n\
         Debug.Print \"down\"; Index; Button; X;\nEnd Sub"
    );
    let project = Project::parse(&text).unwrap();
    let mut machine = Machine::new(
        project
            .compile()
            .unwrap_or_else(|problem| panic!("{problem}\n{text}")),
    );
    machine.open(0);

    machine
}

/// Runs such a program. Returns what it has drawn on the form, and what it has printed.
fn drawn(code: &str) -> (Vec<Mark>, String) {
    let mut machine = form(code);
    let mut screen = Screen::default();
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle, "{code}");

    (machine.objects()[0].marks.clone(), screen.0)
}

/// Lines begin at the last place unless they tell another one.
#[test]
fn lines() {
    let ends = |code: &str| {
        let marks = drawn(code).0.into_iter();
        let ends = marks.map(|mark| match mark {
            Mark::Line { ends, .. } => ends,
            other => panic!("{other:?}"),
        });
        ends.collect::<Vec<_>>()
    };
    assert_eq!(
        ends("Line (1, 2)-(3, 4): Line -(5, 6): Line -Step(1, 1): Line Step(-6, 0)-Step(1, 2)"),
        [
            [[1.0, 2.0], [3.0, 4.0]],
            [[3.0, 4.0], [5.0, 6.0]],
            [[5.0, 6.0], [6.0, 7.0]],
            [[0.0, 7.0], [1.0, 9.0]],
        ]
    );
    // Nothing is farther away than this.
    assert_eq!(ends("Line (0, 0)-(1E30, -1E30)"), [[[0.0; 2], [1e4, -1e4]]]);
    assert_eq!(
        ends("Line = 5: Circle = Line: Form1.Line (Circle, 0)-(0, 0)"),
        [[[5.0, 0.0], [0.0; 2]]]
    );
}

/// Every figure has a colour of its own, or that of the form.
#[test]
fn figures() {
    let corners = [[1.0, 2.0], [5.0, 6.0]];
    let (width, radius, center) = (3.0, 4.0, [5.0, 6.0]);
    let (marks, printed) = drawn(
        "ForeColor = 7: DrawWidth = 3: Line (1, 2)-(5, 6), , B: Line (1, 2)-(5, 6), 8, BF\n\
         Circle (5, 6), 4: PSet (5, 6), 9: FillStyle = 0: FillColor = 1: Line (1, 2)-(5, 6), , B\n\
         Circle Step(0, 0), 4: Debug.Print CurrentX; CurrentY;",
    );
    assert_eq!(
        marks,
        [
            Mark::Outline {
                corners,
                width,
                color: 7
            },
            Mark::Area { corners, color: 8 },
            Mark::Circle {
                center,
                radius,
                width,
                color: 7
            },
            Mark::Area {
                corners: [[4.0, 5.0], [6.0, 7.0]],
                color: 9
            },
            Mark::Area { corners, color: 1 },
            Mark::Outline {
                corners,
                width,
                color: 7
            },
            Mark::Disc {
                center,
                radii: [radius; 2],
                color: 1
            },
            Mark::Circle {
                center,
                radius,
                width,
                color: 7
            },
        ]
    );
    assert_eq!(printed, " 5  6 ");
}

/// Arcs consist of lines against the clock, and have lines to the centre for angles below 0.
#[test]
fn arcs() {
    let ends = |code: &str| {
        let marks = drawn(code).0;
        let corner = |mark: &Mark, index: usize| match mark {
            Mark::Line { ends, .. } => ends[index].map(f32::round),
            other => panic!("{other:?}"),
        };
        (
            corner(&marks[0], 0),
            corner(&marks[marks.len() - 1], 1),
            marks.len(),
        )
    };
    assert_eq!(
        ends("Circle (50, 50), 10, , 0, 1.5707963"),
        ([60.0, 50.0], [50.0, 40.0], 12)
    );
    assert_eq!(
        ends("Circle (50, 50), 10, , -1.5707963, -3.1415926"),
        ([50.0; 2], [50.0; 2], 14)
    );
    assert_eq!(
        ends("Circle (50, 50), 10, , 1.5707963, 0"),
        ([50.0, 40.0], [60.0, 50.0], 36)
    );
    let (first, last, count) = ends("Circle (50, 50), 10, , , 3.1415926, .5");
    assert_eq!((first, last, count), ([60.0, 50.0], [40.0, 50.0], 24));
    assert_eq!(drawn("Circle (50, 50), 10, , , , .5").0.len(), 48);
    let filled =
        drawn("FillStyle = 0: Circle (50, 50), 10, , , , 2: Circle (50, 50), 10, , 1, 2").0;
    let radii = [5.0, 10.0];
    assert_eq!(
        filled[0],
        Mark::Disc {
            center: [50.0; 2],
            radii,
            color: 0
        }
    );
    assert!(
        filled[1..]
            .iter()
            .all(|mark| matches!(mark, Mark::Line { .. }))
    );
}

/// `Print` goes on behind the last text, in columns, or in the next line.
#[test]
fn printing() {
    let texts = |marks: &[Mark]| {
        let texts = marks.iter().map(|mark| match mark {
            Mark::Text { corner, text, .. } => (corner[0], corner[1], text.clone()),
            other => panic!("{other:?}"),
        });
        texts.collect::<Vec<_>>()
    };
    let text = |x: u8, y: u8, text: &str| (f32::from(x), f32::from(y), Rc::from(text));

    let (marks, _) = drawn(
        "Print \"ab\"; 1, \"c\"\nForm1.Print \"x\" + Chr$(10) + \"y\";\nPrint: Print Tab(3); \"z\"; Tab(2); \"w\"; Spc(2); \"v\"\n\
         CurrentX = 100: CurrentY = 7: Print \"far\"",
    );
    assert_eq!(
        texts(&marks),
        [
            text(0, 0, "ab"),
            text(16, 0, " 1 "),
            text(112, 0, "c"),
            text(0, 16, "x"),
            text(0, 32, "y"),
            text(16, 48, "z"),
            text(8, 64, "w"),
            text(32, 64, "v"),
            text(100, 7, "far"),
        ]
    );

    // The element is found once.
    let mut machine =
        form("Picture1(Pick(1)).Print 1; 2\nPicture1(0).Print \"gone\": Picture1(0).Cls: Cls");
    let mut screen = Screen::default();
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(screen.0, "pick");
    assert_eq!(machine.objects()[1].marks, []);
    assert_eq!(
        texts(&machine.objects()[2].marks),
        [text(0, 0, " 1 "), text(24, 0, " 2 ")]
    );
}

/// Before there is a window, nobody knows the width of texts, so the program waits for that.
#[test]
fn printing_waits_for_a_window() {
    /// A screen without a window.
    struct Nowhere;

    impl Outside for Nowhere {
        fn print(&mut self, _: &str) {}

        fn time(&mut self) -> crate::Moment {
            crate::Moment::default()
        }

        fn text_width(&mut self, _: &str) -> Option<f32> {
            None
        }
    }

    let mut machine = form("Picture1(1).Print 12");
    assert_eq!(machine.run(1000, &mut Nowhere), Pause::Budget);
    assert_eq!(machine.run(1000, &mut Nowhere), Pause::Budget);
    assert_eq!(finish(&mut machine, &mut Screen::default()), Pause::Idle);
    assert_eq!(machine.objects()[2].marks.len(), 1);
}

/// Drawings are limited like all other contents, and make room again.
#[test]
fn drawings_are_limited() {
    let mut machine = form(
        "On Error GoTo Full\nDo: PSet (1, 1): n& = n& + 1: Loop\n\
         Full: Debug.Print Err; n&;: Cls: PSet (1, 1): Resume Rest\nRest: On Error Resume Next\nCircle (1, 1), -1: Debug.Print Err;: \
         PSet (1, 1), &H1000000: Debug.Print Err;",
    );
    let mut screen = Screen::default();
    let pause = loop {
        match finish(&mut machine, &mut screen) {
            Pause::Budget => {}
            pause => break pause,
        }
    };
    assert_eq!(pause, Pause::Idle);
    assert_eq!(screen.0, " 7  5461  5  5 ");
    assert_eq!(machine.objects()[0].marks.len(), 1);
    assert_eq!(Fault::OUT_OF_MEMORY.0, 7);
}

/// Of many movements only the last one counts, unless something else has happened in between.
#[test]
fn mouse_events() {
    let mut machine = form("");
    let mut screen = Screen::default();
    finish(&mut machine, &mut screen);
    for x in 1..4 {
        machine.fire_with(0, Event::MouseMove, &[0, 0, x, 9]);
    }
    machine.fire_with(2, Event::MouseDown, &[1, 0, 4, 9]);
    machine.fire_with(0, Event::MouseMove, &[1, 0, 5, 9]);
    assert_eq!(finish(&mut machine, &mut screen), Pause::Idle);
    assert_eq!(screen.0, "move 3  9 down 1  1  4 move 5  9 ");
    assert_eq!(machine.objects()[0].number(Property::CurrentX), 0.0);
}

/// Only forms and picture boxes have drawings.
#[test]
fn wrong_drawings() {
    let problem = |line: &str| {
        let text = format!(
            "Begin Form Form1\nBegin Label Label1\nEnd\nEnd\nSub Form_Load ()\n{line}\nEnd Sub"
        );
        Project::parse(&text)
            .unwrap()
            .compile()
            .map(|_| ())
            .unwrap_err()
            .text
    };
    assert_eq!(problem("Label1.Print 1"), "Expected: form or picture box");
    assert_eq!(problem("Label1.Cls"), "Method not found: Cls");
    assert_eq!(problem("Line (1, 2)"), "Expected: -");
    assert_eq!(problem("Line (1, 2)-(3, 4), , X"), "Expected: B or BF");
    assert_eq!(problem("PSet 1, 2"), "Expected: (");
    assert_eq!(
        problem("Form1.CurrentZ = 1"),
        "Property not found: CurrentZ"
    );
}
