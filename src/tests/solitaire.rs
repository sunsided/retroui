//! Plays Solitaire.

use eframe::egui::{Key, Modifiers, vec2};
use retroui_cards::{Card, Suit};
use solitaire::{Places, Solitaire, game::Table};

use crate::tests;

/// Drawing, dragging, playing home by double click and undoing, as a user would do it.
#[test]
fn plays_by_pointer() {
    let card = |rank, suit| Card { rank, suit };
    let mut game = Solitaire::new(1);
    game.draw = 1;
    game.table = Table {
        stock: vec![card(1, Suit::Hearts)],
        ..Table::default()
    };
    game.table.columns[0].hidden = vec![card(5, Suit::Clubs)];
    game.table.columns[0].shown = vec![card(8, Suit::Hearts), card(7, Suit::Spades)];
    game.table.columns[1].shown = vec![card(9, Suit::Clubs)];

    let mut harness = tests::program(game);
    let area = tests::find(&harness, "Card table");
    let places = Places::new(area);
    tests::click(&mut harness, places.top(0).center(), 1);
    assert_eq!(harness.state().table.waste, [card(1, Suit::Hearts)]);

    tests::click(&mut harness, places.waste(1).center(), 2);
    assert_eq!(harness.state().table.foundations[0].len(), 1);

    let (_, shown) = places.column(&harness.state().table, 0);
    let target = places.column_end(&harness.state().table, 1).center();
    tests::drag(&mut harness, shown[0].min + vec2(30.0, 6.0), target);
    assert_eq!(harness.state().table.columns[1].shown.len(), 3);
    assert_eq!(
        harness.state().table.columns[0].shown,
        [card(5, Suit::Clubs)]
    );

    tests::press(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(harness.state().table.columns[0].shown.len(), 2);
}

/// The last card starts the cascade, and the next game starts after the answer.
#[test]
fn winning() {
    let mut game = Solitaire::new(1);
    game.table = Table::default();
    for (pile, suit) in game.table.foundations.iter_mut().zip(Suit::ALL) {
        pile.extend((1..=13).map(|rank| Card { rank, suit }));
    }
    let last = game.table.foundations[3].pop().expect("the king");
    game.table.columns[6].shown = vec![last];

    let mut harness = tests::program(game);
    let places = Places::new(tests::find(&harness, "Card table"));
    tests::click(&mut harness, places.top(6).center() + vec2(0.0, 107.0), 2);
    assert!(harness.state().table.is_won());

    tests::click(&mut harness, places.table.center(), 1);
    assert!(harness.state().asking);
}
