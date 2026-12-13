//! Windows inside of a window of a program.

use eframe::egui::{Modifiers, Pos2, pos2};
use retroui_app::{
    Application, Area, Border, Cursor, Image, Key, Layout, Rect, Role, Sense, Ui, vec2,
    windows::{self, Child, Windows},
};

use crate::tests;

/// A program with two windows inside. Each counts what it gets.
struct Nested {
    /// The windows. The contents are clicks and presses of the space bar.
    windows: Windows<[usize; 2]>,
    /// How often the window around them was clicked.
    outside: usize,
}

impl Nested {
    /// Opens both windows.
    fn new() -> Self {
        let mut windows = windows::windows();

        for title in ["One", "Two"] {
            let child = Child {
                title: title.into(),
                icon: program_manager::GROUP,
                content: [0; 2],
            };
            let layout = Layout::fixed(Border::Sizable, vec2(100.0, 60.0));
            windows.open(child, layout, None);
        }

        Self {
            windows,
            outside: 0,
        }
    }

    /// What the windows have counted.
    fn counts(&self) -> Vec<[usize; 2]> {
        let windows = self.windows.by_age().into_iter();

        windows.map(|window| window.content.content).collect()
    }
}

/// An area that is much larger than any window.
fn huge() -> Area<'static> {
    Area {
        id: 1,
        rect: Rect::from_min_max(Pos2::new(-1000.0, -1000.0), pos2(1000.0, 1000.0)),
        label: "Huge",
        sense: Sense::Click,
        role: Role::Canvas,
        selected: None,
        cursor: Cursor::Arrow,
    }
}

impl Application for Nested {
    fn title(&self) -> String {
        "Nested".into()
    }

    fn icon(&self) -> Image {
        program_manager::GROUP
    }

    fn layout(&self) -> Layout {
        Layout::fixed(Border::Sizable, vec2(400.0, 300.0))
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.outside += usize::from(ui.area(huge()).clicked());

        let closing = ui.windows(ui.client(), &mut self.windows, |ui, [clicks, keys]| {
            assert_eq!(ui.client().size(), vec2(100.0, 60.0));
            *clicks += usize::from(ui.area(huge()).clicked());
            *keys += usize::from(ui.pressed(retroui_app::Modifiers::NONE, Key::Space));
        });

        for window in closing {
            self.windows.remove(window);
        }
    }
}

/// Each window only gets the clicks inside of it, and only the active one gets keys.
#[test]
fn input_stays_inside() {
    let mut harness = tests::program(Nested::new());
    let space = eframe::egui::Key::Space;
    tests::press(&mut harness, Modifiers::NONE, space);
    assert_eq!(harness.state().counts(), [[0, 0], [0, 1]]);

    tests::click(&mut harness, pos2(380.0, 280.0), 1);
    assert_eq!(harness.state().outside, 1);

    // One lies behind two, but its corner shows.
    let one = tests::find(&harness, "One");
    tests::click(&mut harness, one.left_bottom() + vec2(5.0, 20.0), 1);
    tests::press(&mut harness, Modifiers::NONE, space);
    assert_eq!(harness.state().counts(), [[1, 1], [0, 1]]);
    assert_eq!(harness.state().outside, 1);
}

/// A double click on the control box only tells the program, which then removes the window.
#[test]
fn programs_close_their_windows() {
    let mut harness = tests::program(Nested::new());
    let two = tests::find(&harness, "Two");
    tests::click(&mut harness, two.left_center() + vec2(9.0, 0.0), 2);

    assert!(!tests::exists(&harness, "Two"));
    assert_eq!(harness.state().counts().len(), 1);
}
