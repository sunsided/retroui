//! Plays Minesweeper, as a part of retroui and as a module.

use eframe::egui::{Event, Key, Modifiers, PointerButton, Vec2, vec2};
use egui_kittest::Harness;
use minesweeper::{
    CELL, Clock, Minesweeper,
    field::{Cover, Field, Level, Status},
};
use retroui_app::Random;

use crate::{hosted::Hosted, storage, tests};

/// Length of `count` cells in pixels.
fn cells(count: usize) -> f32 {
    f32::from(u16::try_from(count).expect("fields are small")) * CELL
}

/// The left button opens, the right one marks, and F2 starts over.
#[test]
fn plays_by_pointer() {
    let mut harness = tests::program(Minesweeper::new(1, Level::Beginner));
    let field = tests::find(&harness, "Mine field");
    let cell = |column: f32, row: f32| field.min + vec2(column, row) * CELL + vec2(8.0, 8.0);

    for pressed in [true, false] {
        harness.event(Event::PointerMoved(cell(7.0, 0.0)));
        harness.event(Event::PointerButton {
            pos: cell(7.0, 0.0),
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        harness.run_steps(1);
    }
    assert_eq!(harness.state().field.cells[7].cover, Cover::Flag);
    assert_eq!(harness.state().field.mines_left(), 9);

    tests::click(&mut harness, cell(2.0, 3.0), 1);
    assert_eq!(harness.state().field.cells[26].cover, Cover::Open);
    assert!(matches!(harness.state().clock, Clock::Running(_)));

    tests::press(&mut harness, Modifiers::NONE, Key::F2);
    assert_eq!(harness.state().field.status, Status::Ready);
}

/// Presses and releases a button on a cell.
fn click_cell(harness: &mut Harness<Hosted<Minesweeper>>, index: usize, button: PointerButton) {
    let columns = harness.state().field.columns;
    let corner = vec2(cells(index % columns), cells(index / columns));
    let pos = tests::find(harness, "Mine field").min + corner + vec2(8.0, 8.0);

    for pressed in [true, false] {
        harness.event(Event::PointerMoved(pos));
        harness.event(Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        });
        harness.run_steps(1);
    }
}

/// The first cell that is closed and has a mine, or has none.
fn closed(harness: &Harness<Hosted<Minesweeper>>, mine: bool) -> Option<usize> {
    let mut cells = harness.state().field.cells.iter();

    cells.position(|cell| cell.mine == mine && cell.cover == Cover::Closed)
}

/// After a lost game, a safe cell that was flagged and questioned first still counts for
/// the win once it is opened.
#[test]
fn wins_after_marking_a_safe_cell() {
    let (left, right) = (PointerButton::Primary, PointerButton::Secondary);
    let mut harness = tests::program(Minesweeper::new(1, Level::Beginner));
    click_cell(&mut harness, 27, left);
    let mine = closed(&harness, true).expect("the mines are laid");
    click_cell(&mut harness, mine, left);
    assert_eq!(harness.state().field.status, Status::Lost(mine));

    let face = tests::find(&harness, "New game").center();
    tests::click(&mut harness, face, 1);
    assert_eq!(harness.state().field.status, Status::Ready);

    click_cell(&mut harness, 27, left);
    let marked = closed(&harness, false).expect("one click does not win");
    click_cell(&mut harness, marked, right);
    assert_eq!(harness.state().field.mines_left(), 9);
    click_cell(&mut harness, marked, left);
    assert_eq!(harness.state().field.cells[marked].cover, Cover::Flag);
    click_cell(&mut harness, marked, right);
    assert_eq!(harness.state().field.cells[marked].cover, Cover::Question);
    click_cell(&mut harness, marked, left);
    assert_eq!(harness.state().field.cells[marked].cover, Cover::Open);

    while let Some(cell) = closed(&harness, false) {
        click_cell(&mut harness, cell, left);
    }
    assert_eq!(harness.state().field.status, Status::Won);
    assert_eq!(harness.state().field.mines_left(), 0);
}

/// Opening everything but the mines wins on every level, also after a lost game.
#[test]
fn every_level_can_be_won() {
    for level in Level::ALL {
        let mut harness = tests::program(Minesweeper::new(1, level));
        let field = tests::find(&harness, "Mine field");
        harness.state_mut().field.status = Status::Lost(0);
        tests::press(&mut harness, Modifiers::NONE, Key::F2);

        for index in 0..harness.state().field.cells.len() {
            let Field {
                columns,
                cells: ref all,
                ..
            } = harness.state().field;
            let is_done = all[index].mine || all[index].cover == Cover::Open;
            if is_done && harness.state().field.status != Status::Ready {
                continue;
            }

            let corner = vec2(cells(index % columns), cells(index / columns));
            let place = field.min + corner + vec2(8.0, 8.0);
            tests::button(&mut harness, place, true);
            tests::button(&mut harness, place, false);
            assert_eq!(harness.state().field.cells[index].cover, Cover::Open);
        }

        assert_eq!(harness.state().field.status, Status::Won, "{level:?}");
        assert_eq!(harness.state().field.mines_left(), 0);
    }
}

/// The module as `task module:build` makes it.
fn module() -> Vec<u8> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/target/wasm32-unknown-unknown/release/winmine.wasm"
    );

    std::fs::read(path).expect("run `task module:build` first")
}

/// Wins a game on the desktop and enters a name, whoever runs the program.
fn beat_the_best_time(harness: &mut Harness<'static, crate::app::App>) {
    // Tests always get the same seed, so the mines are known.
    let mut solved = Field::new(Level::Beginner);
    solved.open(27, &mut Random::new(1));
    let corner = tests::find(harness, "Mine field").min;

    for index in std::iter::once(27).chain(0..solved.cells.len()) {
        if !solved.cells[index].mine {
            let (column, row) = (index % solved.columns, index / solved.columns);
            let place = corner + vec2(cells(column), cells(row)) + Vec2::splat(CELL / 2.0);
            tests::button(harness, place, true);
            tests::button(harness, place, false);
        }
    }

    harness.run_steps(3);
    harness.event(Event::Text("Ada".into()));
    tests::press(harness, Modifiers::NONE, Key::Enter);
    let scores = storage::read("winmine.ini").expect("the storage works");
    assert_eq!(
        scores.as_deref(),
        Some("Beginner=4 Ada\nIntermediate=999 Anonymous\nExpert=999 Anonymous\n")
    );

    // The list of best times, which is the second dialog.
    assert!(tests::exists(harness, "OK"));
    tests::press(harness, Modifiers::NONE, Key::Enter);
    assert!(!tests::exists(harness, "OK"));

    tests::press(harness, Modifiers::ALT, Key::G);
    tests::press(harness, Modifiers::NONE, Key::X);
    assert!(!tests::exists(harness, "Mine field"));
}

/// The program that is part of retroui can be won and remembers the best time.
#[test]
fn built_in_from_start_to_close() {
    let mut harness = tests::desktop(vec2(1024.0, 768.0));
    let icon = tests::find(&harness, "Minesweeper").center();
    tests::click(&mut harness, icon, 2);

    beat_the_best_time(&mut harness);
}

/// The same program behaves in the same way when it was dropped on the desktop.
#[test]
fn module_from_start_to_close() {
    let mut harness = tests::desktop(vec2(1024.0, 768.0));
    tests::drop_file(&mut harness, "winmine.wasm", &module());

    beat_the_best_time(&mut harness);
}

/// Modules in the folder of applications appear in a group of their own.
#[test]
fn installed_module() {
    storage::install("winmine.wasm", &module());
    let mut harness = tests::desktop(vec2(1024.0, 768.0));
    assert!(tests::exists(&harness, "Applications"));

    let start = crate::programs::applications().remove(0);
    assert_eq!(start.name, "Minesweeper");
    assert_eq!(start.icon, minesweeper::ICON);
    harness.run_steps(1);
}
