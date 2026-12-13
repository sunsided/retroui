//! Plays the smaller games.

use eframe::egui::{Key, Modifiers, Pos2};
use egui_kittest::{Harness, kittest::Queryable as _};
use mastermind::Mastermind;
use reversi::Reversi;

use crate::{hosted::Hosted, tests};

/// The centres of all cells the player can choose from.
fn possible(harness: &Harness<Hosted<Reversi>>) -> Vec<Pos2> {
    let cells = harness.query_all_by_label_contains("possible");

    cells.map(|cell| cell.rect().center()).collect()
}

/// The player moves, the computer answers after a while, and a new game starts over.
#[test]
fn reversi_takes_turns() {
    let mut harness = tests::program(Reversi::new(1));
    assert_eq!(possible(&harness).len(), 4);

    let empty = tests::find(&harness, "a1, empty").center();
    tests::click(&mut harness, empty, 1);
    assert_eq!(harness.state().score(), (2, 2));

    // The same cell again while the computer thinks changes nothing.
    let cell = possible(&harness)[0];
    tests::button(&mut harness, cell, true);
    tests::button(&mut harness, cell, false);
    tests::button(&mut harness, cell, true);
    tests::button(&mut harness, cell, false);
    assert_eq!(harness.state().score(), (4, 1));

    harness.run_steps(60);
    assert_eq!(harness.state().score(), (3, 3));
    assert_ne!(possible(&harness).len(), 0);

    tests::press(&mut harness, Modifiers::NONE, Key::F2);
    assert_eq!(harness.state().score(), (2, 2));
}

/// Pegs are placed by pointer and keyboard. The right code ends the game.
#[test]
fn mastermind_is_won() {
    let mut harness = tests::program(Mastermind::new(1));
    let secret = harness.state().secret;

    for name in ["Red", "Blue"] {
        let color = tests::find(&harness, name).center();
        tests::click(&mut harness, color, 1);
    }
    assert_eq!(harness.state().next, [Some(0), Some(3), None, None]);

    // Incomplete guesses do not count.
    tests::press(&mut harness, Modifiers::NONE, Key::Enter);
    assert_eq!(harness.state().guesses.len(), 0);

    let hole = tests::find(&harness, "Hole 1, Red").center();
    tests::click(&mut harness, hole, 1);
    tests::press(&mut harness, Modifiers::NONE, Key::Backspace);
    assert_eq!(harness.state().next, [None; 4]);

    let keys = [
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
    ];
    for color in secret {
        tests::press(&mut harness, Modifiers::NONE, keys[color]);
    }
    let check = tests::find(&harness, "Check").center();
    tests::click(&mut harness, check, 1);
    assert_eq!(harness.state().guesses[0].1.black, 4);

    tests::press(&mut harness, Modifiers::NONE, Key::Num1);
    assert_eq!(harness.state().next, [None; 4], "the game is over");
}
