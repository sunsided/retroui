//! Selects and arranges icons in Program Manager.

use eframe::egui::{Key, Modifiers, Rect, accesskit::Toggled, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use crate::{app::App, storage, tests};

/// Whether the icon with this label is highlighted.
fn is_selected(harness: &Harness<App>, label: &str) -> bool {
    let node = harness.get_by_label(label);
    let node = node.accesskit_node();

    node.is_selected() == Some(true) || node.toggled() == Some(Toggled::True)
}

/// Chooses "Arrange Icons" from the menu.
fn arrange(harness: &mut Harness<App>) {
    tests::press(harness, Modifiers::ALT, Key::W);
    tests::press(harness, Modifiers::NONE, Key::A);
}

/// Going to another group highlights the clicked icon at once, and never the one from before.
#[test]
fn groups_do_not_flash() {
    let mut harness = tests::desktop(vec2(1024.0, 768.0));
    let [solitaire, clock] =
        ["Solitaire", "Clock"].map(|name| tests::find(&harness, name).center());
    tests::click(&mut harness, solitaire, 1);
    assert!(is_selected(&harness, "Solitaire"));
    tests::click(&mut harness, clock, 1);
    let reversi = tests::find(&harness, "Reversi").center();

    harness.run_steps(40);
    for pressed in [true, false] {
        tests::button(&mut harness, reversi, pressed);
        assert!(is_selected(&harness, "Reversi"));
        assert!(!is_selected(&harness, "Solitaire"));
        assert!(!is_selected(&harness, "Clock"));
    }
}

/// Icons stay where they are dropped, also in the next session, until they are lined up again.
#[test]
fn icons_can_be_arranged() {
    let mut harness = tests::desktop(vec2(1024.0, 768.0));
    let places = |harness: &Harness<App>| -> Vec<Rect> {
        let names = ["Minesweeper", "Solitaire", "Reversi", "Mastermind", "Clock"];
        names.map(|name| tests::find(harness, name)).into()
    };
    let before = places(&harness);

    let distance = vec2(118.0, 100.0);
    let from = before[0].center();
    tests::drag(&mut harness, from, from + distance);
    let mut expected = before.clone();
    expected[0] = before[0].translate(distance);
    assert_eq!(places(&harness), expected);
    assert!(is_selected(&harness, "Minesweeper"));

    // Not even a long way leads out of the group.
    tests::drag(&mut harness, from + distance, from + vec2(-500.0, 900.0));
    let corner = tests::find(&harness, "Minesweeper");
    assert!(corner.left() >= before[0].left() - 4.0);
    assert!(corner.top() > expected[0].top());
    assert_eq!(places(&harness)[1..], before[1..]);

    let after = places(&harness);
    drop(harness);
    let mut harness = tests::desktop(vec2(1024.0, 768.0));
    assert_eq!(places(&harness), after);

    // Only the active group is lined up.
    arrange(&mut harness);
    assert_eq!(places(&harness), after);
    tests::click(&mut harness, after[1].center(), 1);
    arrange(&mut harness);
    assert_eq!(places(&harness), before);
    assert_eq!(storage::read("progman.ini"), Ok(Some(String::new())));
}

/// An icon that was dropped on another one stays on top. What another desktop has saved for other
/// icons is kept.
#[test]
fn dropped_icons_stay_on_top() {
    let mut harness = tests::desktop(vec2(1024.0, 768.0));
    let [first, last] = ["Minesweeper", "Reversi"].map(|name| tests::find(&harness, name).center());
    storage::write(
        "progman.ini",
        "Elsewhere/Chess=10,20\nGames/Minesweeper=1,1\nGames/Solitaire=5,150\n",
    )
    .unwrap();

    tests::drag(&mut harness, first, last);
    tests::click(&mut harness, last, 1);
    assert!(is_selected(&harness, "Minesweeper"));
    assert!(!is_selected(&harness, "Reversi"));

    let saved = storage::read("progman.ini").unwrap().unwrap();
    assert!(saved.contains("Elsewhere/Chess=10,20\n"));
    assert!(saved.contains("Games/Solitaire=5,150\n"));
    assert!(saved.contains("Games/Minesweeper="));
    assert!(!saved.contains("Games/Minesweeper=1,1\n"));
}
