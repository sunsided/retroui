//! Plays the smaller games.

use std::{
    thread,
    time::{Duration, Instant},
};

use dungeon::Dungeon;
use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
use freecell::{FreeCell, Places};
use grouse::Grouse;
use mahjong::Mahjong;
use marble::Marble;
use mastermind::Mastermind;
use mouse::Mouse;
use pinball::Pinball;
use pipes::Pipes;
use reversi::Reversi;
use snake::Snake;
use tiles::Tiles;
use uiiai::Uiiai;
use walls::Walls;

use crate::{app::App, hosted::Hosted, sound, storage, tests};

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

/// As a module, the game thinks in a worker. That ends when it is not needed any more.
#[test]
fn reversi_thinks_in_the_background() {
    let mut harness = tests::desktop(vec2(1024.0, 768.0));
    tests::launch(&mut harness, "Reversi");
    let workers = |harness: &Harness<App>| -> Vec<u64> {
        let session = harness.state().session.as_ref();
        let workers = &session.expect("the session runs").workers;
        workers.iter().map(|worker| worker.peer().window).collect()
    };
    let is_answered = |harness: &Harness<App>| {
        harness.query_all_by_label_contains(", blue").count() > 1
            && harness.query_all_by_label_contains("possible").count() > 0
    };
    let play = |harness: &mut Harness<App>| {
        let cell = harness.query_all_by_label_contains("possible").next();
        let cell = cell.expect("there are moves").rect().center();
        tests::click(harness, cell, 1);
    };
    let wait = |harness: &mut Harness<App>| {
        let start = Instant::now();
        while !is_answered(harness) {
            assert!(start.elapsed() < Duration::from_secs(60), "too slow");
            thread::sleep(Duration::from_millis(5));
            harness.run_steps(1);
        }
    };
    assert_eq!(workers(&harness), []);

    play(&mut harness);
    assert_eq!(workers(&harness).len(), 1);
    wait(&mut harness);
    assert_eq!(workers(&harness).len(), 1);

    // A worker gets its task in the next frame, so it is still busy then. A new search replaces it,
    // and a new game ends it.
    let press = |harness: &mut Harness<App>, key| {
        harness.input_mut().events.push(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        harness.step();
    };
    let first = workers(&harness);
    press(&mut harness, Key::F3);
    assert_eq!(workers(&harness), first);
    press(&mut harness, Key::F3);
    assert_eq!(workers(&harness).len(), 1);
    assert_ne!(workers(&harness), first);
    press(&mut harness, Key::F2);
    assert_eq!(workers(&harness), []);
    play(&mut harness);
    wait(&mut harness);

    // The Task List ends the worker alone, and the game goes on with a new one.
    tests::click(&mut harness, pos2(1000.0, 700.0), 2);
    let line = tests::find(&harness, "    Worker 1").center();
    tests::click(&mut harness, line, 1);
    let end_task = tests::find(&harness, "End Task").center();
    tests::click(&mut harness, end_task, 1);
    assert_eq!(workers(&harness), []);
    play(&mut harness);
    wait(&mut harness);

    assert_eq!(workers(&harness).len(), 1);
    tests::press(&mut harness, Modifiers::CTRL, Key::F4);
    assert_eq!(workers(&harness), []);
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

/// The player walks as long as a key or the button is held, but not while a menu is open.
#[test]
fn dungeon_is_walked_through() {
    let mut harness = tests::program(Dungeon::new(1));
    let place = |harness: &Harness<Hosted<Dungeon>>| harness.state().place().0;
    let hold = |harness: &mut Harness<Hosted<Dungeon>>, pressed| {
        harness.input_mut().events.push(Event::Key {
            key: Key::ArrowUp,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        harness.run_steps(10);
    };
    let start = place(&harness);
    let direction = harness.state().place().1;

    hold(&mut harness, true);
    let way = place(&harness) - start;
    assert!(way.length() > 0.2);
    assert!((way.normalized() - direction).length() < 0.01);

    hold(&mut harness, false);
    let end = place(&harness);
    harness.run_steps(10);
    assert_eq!(place(&harness), end);

    // Below the middle of the view is backwards.
    let view = tests::find(&harness, "View");
    tests::button(&mut harness, view.center_bottom() - vec2(0.0, 5.0), true);
    harness.run_steps(5);
    assert!((place(&harness) - start).length() < way.length());
    tests::button(&mut harness, view.center_bottom() - vec2(0.0, 5.0), false);

    let menu = tests::find(&harness, "Game").center();
    tests::click(&mut harness, menu, 1);
    let end = place(&harness);
    hold(&mut harness, true);
    assert_eq!(place(&harness), end);
}

/// A tile goes to the board and back, and a new game takes it away.
#[test]
fn tiles_are_dragged() {
    let mut harness = tests::program(Tiles::new(1));
    let place = |harness: &Harness<Hosted<Tiles>>, name: &str| {
        harness.get_by_label_contains(name).rect().center()
    };
    let tray = place(&harness, "Tray 1,");
    let board = place(&harness, "Board 5,");

    tests::drag(&mut harness, tray, board);
    assert_eq!(harness.state().placed(), 1);
    assert!(tests::exists(&harness, "Tray 1, empty"));
    assert!(!tests::exists(&harness, "Board 5, empty"));

    // The place is taken, and the menu bar is none.
    let other = place(&harness, "Tray 2,");
    tests::drag(&mut harness, other, board);
    tests::drag(&mut harness, board, pos2(board.x, 5.0));
    assert_eq!(harness.state().placed(), 1);
    assert!(!tests::exists(&harness, "Tray 2, empty"));

    tests::drag(&mut harness, board, tray);
    assert_eq!(harness.state().placed(), 0);

    tests::drag(&mut harness, tray, board);
    tests::press(&mut harness, Modifiers::NONE, Key::F2);
    assert_eq!(harness.state().placed(), 0);
    assert!(!tests::exists(&harness, "Tray 1, empty"));
}

/// The mouse walks by key and towards the held pointer, while the cats come closer by themselves.
#[test]
fn mouse_runs_from_cats() {
    let mut harness = tests::program(Mouse::new(1));
    let start = harness.state().place();
    let cats = harness.state().cats().to_vec();
    assert_eq!(cats.len(), 1);

    tests::press(&mut harness, Modifiers::NONE, Key::ArrowUp);
    assert_eq!(harness.state().place(), (start.0, start.1 - 1));

    // One step at once, and others after a pause.
    let field = tests::find(&harness, "Field");
    let right = field.right_center() - vec2(24.0, 8.0);
    tests::button(&mut harness, right, true);
    assert_eq!(harness.state().place(), (start.0 + 1, start.1 - 1));
    harness.run_steps(15);
    assert_eq!(harness.state().place(), (start.0 + 2, start.1 - 1));
    tests::button(&mut harness, right, false);
    harness.run_steps(15);
    assert_eq!(harness.state().place(), (start.0 + 2, start.1 - 1));

    harness.run_steps(40);
    assert_ne!(harness.state().cats(), cats);
    assert!(tests::exists(
        &harness,
        "Level: 1     Lives: 3     Cheese: 0"
    ));

    tests::press(&mut harness, Modifiers::NONE, Key::F2);
    assert_eq!(harness.state().place(), start);
}

/// Nothing moves while another window is active.
#[test]
fn games_rest_in_the_background() {
    for (program, field) in [("Mouse", "Field"), ("Walls", "Room")] {
        let mut harness = tests::desktop(vec2(1024.0, 768.0));
        tests::launch(&mut harness, program);
        let field = tests::find(&harness, field);
        let picture = |harness: &mut Harness<App>| {
            harness.run_steps(60);
            let shapes = harness.output().shapes.iter().map(|shape| &shape.shape);
            let inside = shapes.filter(|shape| field.contains_rect(shape.visual_bounding_rect()));
            inside.map(|shape| format!("{shape:?}")).collect::<Vec<_>>()
        };
        let first = picture(&mut harness);
        assert_ne!(picture(&mut harness), first, "{program}");

        // The Task List opens above the desktop.
        tests::click(&mut harness, pos2(1000.0, 700.0), 2);
        let resting = picture(&mut harness);
        assert_eq!(picture(&mut harness), resting, "{program}");
    }
}

/// A click builds a wall in the direction that Space, the menu and the secondary button change.
#[test]
fn walls_are_built() {
    let mut harness = tests::program(Walls::new(1));
    let room = tests::find(&harness, "Room");
    assert!(harness.state().is_vertical());

    tests::press(&mut harness, Modifiers::NONE, Key::Space);
    assert!(!harness.state().is_vertical());
    for pressed in [true, false] {
        harness.event(Event::PointerButton {
            pos: room.center(),
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        harness.run_steps(1);
    }
    assert!(harness.state().is_vertical());
    assert!(!harness.state().is_building());

    // The border is solid already.
    tests::click(&mut harness, room.min + vec2(5.0, 5.0), 1);
    assert!(!harness.state().is_building());

    // Sooner or later no ball is in the way.
    let mut percent = 0;
    for _ in 0..10 {
        tests::click(&mut harness, room.min + vec2(40.0, 100.0), 1);
        assert!(harness.state().is_building());
        harness.run_steps(120);
        assert!(!harness.state().is_building());
        percent = harness.state().percent();
        if percent > 0 {
            break;
        }
        tests::press(&mut harness, Modifiers::NONE, Key::F2);
    }
    assert_ne!(percent, 0);

    tests::press(&mut harness, Modifiers::NONE, Key::F2);
    assert_eq!(harness.state().percent(), 0);
}

/// Cards go to a free cell by double click and to another column by dragging, and moves can be taken
/// back.
#[test]
fn freecell_is_played() {
    let mut harness = tests::program(FreeCell::new(1));
    harness.state_mut().table = freecell::game::Table::deal(1);
    let start = harness.state().table.clone();
    let places = Places::new(tests::find(&harness, "Card table"));
    let top = |harness: &Harness<Hosted<FreeCell>>, column| {
        let cards = places.column(&harness.state().table, column);
        cards.last().expect("there is a card").center()
    };

    let six = top(&harness, 0);
    tests::click(&mut harness, six, 2);
    assert_eq!(
        harness.state().table.cells[0],
        start.columns[0].last().copied()
    );

    // This card does not fit on the other column, but a free cell takes any card.
    let from = top(&harness, 5);
    let to = top(&harness, 6);
    tests::drag(&mut harness, from, to);
    assert_eq!(harness.state().table.columns[5], start.columns[5]);
    tests::drag(&mut harness, from, places.cell(2).center());
    assert_eq!(
        harness.state().table.cells[2],
        start.columns[5].last().copied()
    );

    for _ in 0..2 {
        tests::press(&mut harness, Modifiers::COMMAND, Key::Z);
    }
    assert_eq!(harness.state().table, start);
}

/// The player can choose a game by its number.
#[test]
fn freecell_games_have_numbers() {
    let mut harness = tests::desktop(vec2(1024.0, 768.0));
    tests::launch(&mut harness, "FreeCell");

    for (number, is_valid) in [("617", true), ("0", false)] {
        tests::press(&mut harness, Modifiers::NONE, Key::F3);
        tests::press(&mut harness, Modifiers::COMMAND, Key::A);
        tests::type_text(&mut harness, number);
        tests::press(&mut harness, Modifiers::NONE, Key::Enter);
        assert!(tests::exists(&harness, "FreeCell - Game 617"));
        assert_eq!(tests::exists(&harness, "OK"), !is_valid);
    }
}

/// As a module, the game finds out in a worker whether it can be won. The worker ends with its answer.
#[test]
fn freecell_looks_ahead() {
    let mut harness = tests::desktop(vec2(1024.0, 768.0));
    tests::launch(&mut harness, "FreeCell");

    // The solution of this one is easy to find.
    tests::press(&mut harness, Modifiers::NONE, Key::F3);
    tests::press(&mut harness, Modifiers::COMMAND, Key::A);
    tests::type_text(&mut harness, "217");
    tests::press(&mut harness, Modifiers::NONE, Key::Enter);

    let start = Instant::now();
    while !tests::exists(&harness, "This game can be won.") {
        assert!(start.elapsed() < Duration::from_secs(60), "too slow");
        thread::sleep(Duration::from_millis(5));
        harness.run_steps(1);
    }

    harness.run_steps(2);
    let session = harness.state().session.as_ref();
    let workers = &session.expect("the session runs").workers;
    assert_eq!(workers.len(), 0);
}

/// The snake waits for the player, turns by key and pointer, and rests when it is told to.
#[test]
fn snake_is_steered() {
    let mut harness = tests::program(Snake::new(1));
    let start = harness.state().head();
    harness.run_steps(60);
    assert_eq!(harness.state().head(), start);

    tests::press(&mut harness, Modifiers::NONE, Key::ArrowUp);
    harness.run_steps(30);
    let up = harness.state().head();
    assert_eq!(up.0, start.0);
    assert!(up.1 < start.1);

    let field = tests::find(&harness, "Field");
    let right = field.right_center() - vec2(24.0, 0.0);
    for pressed in [true, false] {
        tests::button(&mut harness, right, pressed);
    }
    harness.run_steps(30);
    let end = harness.state().head();
    assert!(end.0 > up.0);

    tests::press(&mut harness, Modifiers::NONE, Key::Space);
    assert!(harness.state().is_waiting());
    let end = harness.state().head();
    harness.run_steps(60);
    assert_eq!(harness.state().head(), end);

    // Sooner or later there is a wall.
    while harness.state().lives() > 0 {
        tests::press(&mut harness, Modifiers::NONE, Key::ArrowRight);
        harness.run_steps(60);
    }
    tests::press(&mut harness, Modifiers::NONE, Key::F2);
    assert_eq!(
        (harness.state().lives(), harness.state().head()),
        (3, start)
    );
}

/// The snail needs ten times as long as the snake for each cell.
#[test]
fn snail_is_slow() {
    let mut harness = tests::program(Snake::snail(1));
    let start = harness.state().head();
    tests::press(&mut harness, Modifiers::NONE, Key::ArrowRight);
    harness.run_steps(60);
    assert_eq!(harness.state().head(), (start.0 + 1, start.1));
    harness.run_steps(60);
    assert_eq!(harness.state().head(), (start.0 + 2, start.1));
}

/// Pipes are laid by pointer and keyboard, until the liquid has run out.
#[test]
fn pipes_are_laid() {
    let mut harness = tests::program(Pipes::new(1));
    let empty = harness.query_all_by_label_contains(", empty").next();
    let empty = empty.expect("the board is empty").rect().center();
    tests::click(&mut harness, empty, 1);
    assert_eq!(harness.state().laid(), 1);

    // The first key only shows the cursor, in the first cell.
    for key in [Key::ArrowRight, Key::ArrowRight, Key::Space] {
        tests::press(&mut harness, Modifiers::NONE, key);
    }
    assert_eq!(harness.state().laid(), 2);
    assert!(!tests::exists(&harness, "Row 1, column 2, empty"));

    assert!(!harness.state().is_spilled());
    tests::press(&mut harness, Modifiers::NONE, Key::F3);
    harness.run_steps(300);
    assert!(harness.state().is_spilled());
    tests::click(&mut harness, empty, 1);
    assert_eq!(harness.state().laid(), 2);

    tests::press(&mut harness, Modifiers::NONE, Key::F2);
    assert_eq!((harness.state().laid(), harness.state().level()), (0, 1));
    assert!(!harness.state().is_spilled());
}

/// The ball is launched by holding a key or the pointer, which then raise the flippers.
#[test]
fn pinball_is_played() {
    let mut harness = tests::program(Pinball::new(1));
    let table = tests::find(&harness, "Table");
    let [left, right] = [table.left_center(), table.right_center()];
    let [left, right] = [left + vec2(40.0, 0.0), right - vec2(40.0, 0.0)];
    assert!(harness.state().is_ready());

    for by_key in [true, false] {
        for pressed in [true, false] {
            if by_key {
                harness.event(Event::Key {
                    key: Key::Space,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                });
            } else {
                tests::button(&mut harness, left, pressed);
            }
            harness.run_steps(60);
            assert_eq!(harness.state().is_ready(), pressed);
        }
        assert!(harness.state().height() > 100.0);

        for (place, raised) in [(left, [true, false]), (right, [false, true])] {
            tests::button(&mut harness, place, true);
            harness.run_steps(15);
            assert_eq!(harness.state().raised(), raised);
            tests::button(&mut harness, place, false);
            harness.run_steps(15);
            assert_eq!(harness.state().raised(), [false; 2]);
        }

        tests::press(&mut harness, Modifiers::NONE, Key::F3);
        let height = harness.state().height();
        harness.run_steps(30);
        assert!((harness.state().height() - height).abs() < f32::EPSILON);

        tests::press(&mut harness, Modifiers::NONE, Key::F2);
        harness.run_steps(5);
        assert!(harness.state().is_ready());
    }
}

/// Two clicks take a pair, and undoing brings it back.
#[test]
fn mahjong_tiles_are_taken() {
    let mut harness = tests::program(Mahjong::new(1));
    let [one, other] = harness.state().pair().expect("there is a pair");

    for _ in 0..2 {
        tests::click(&mut harness, one.center(), 1);
    }
    assert!(!harness.state().is_selected(), "the same tile is no pair");
    tests::click(&mut harness, one.center(), 1);
    assert!(harness.state().is_selected());
    tests::click(&mut harness, other.center(), 1);
    assert_eq!(harness.state().left(), 142);

    tests::press(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(harness.state().left(), 144);
}

/// The cat stands, spins with one song, and stands again. Without sound it spins all the same.
#[test]
fn cat_spins_and_sings() {
    let mut harness = tests::program(Uiiai::new());
    assert!(tests::exists(&harness, "Standing cat"));
    assert_eq!(sound::played(), []);

    harness.run_steps(80);
    assert!(harness.state().is_spinning());
    assert!(tests::exists(&harness, "Spinning cat"));
    let played = sound::played();
    assert!(matches!(played[..], [samples] if samples > 10_000));

    // The menu stops the song at once.
    tests::press(&mut harness, Modifiers::ALT, Key::C);
    tests::press(&mut harness, Modifiers::NONE, Key::S);
    assert_eq!(sound::played(), [0]);
    for is_spinning in [false, true] {
        while harness.state().is_spinning() != is_spinning {
            harness.run_steps(1);
        }
    }
    assert_eq!(sound::played(), []);
}

/// The module can be heard, and is quiet as soon as its window closes.
#[test]
fn closing_stops_the_song() {
    let mut harness = tests::desktop(vec2(1280.0, 900.0));
    let games = tests::find(&harness, "Games").center();
    tests::click(&mut harness, games, 2);
    let icon = tests::find(&harness, "uiiai").center();
    tests::click(&mut harness, icon, 2);
    while !tests::exists(&harness, "Spinning cat") {
        harness.run_steps(1);
    }
    assert_eq!(sound::played().len(), 1);

    tests::press(&mut harness, Modifiers::CTRL, Key::F4);
    assert!(!tests::exists(&harness, "Spinning cat"));
    assert_eq!(sound::played(), [0]);
}

/// The first click only begins. Then every press shoots, and the right button reloads.
#[test]
fn grouse_is_hunted() {
    let mut harness = tests::program(Grouse::new(1));
    let field = tests::find(&harness, "Moor");
    harness.run_steps(120);
    assert_eq!(harness.state().seconds_left(), 90);

    tests::click(&mut harness, field.center(), 1);
    assert_eq!((harness.state().score(), harness.state().shells()), (0, 8));
    assert_eq!(sound::played().len(), 1);

    // The button counts as soon as it goes down.
    while harness.state().score() == 0 {
        let Some(bird) = harness.state().target() else {
            harness.run_steps(1);
            continue;
        };
        let place = field.min + vec2(bird.x, bird.y);
        tests::button(&mut harness, place, true);
        tests::button(&mut harness, place, false);
        assert!(harness.state().seconds_left() > 60, "no bird was hit");
        if harness.state().shells() == 0 {
            tests::press(&mut harness, Modifiers::NONE, Key::Space);
        }
    }
    tests::press(&mut harness, Modifiers::NONE, Key::Space);
    assert_eq!(harness.state().shells(), 8);

    // An empty gun does nothing until it is filled.
    for left in [7, 6, 5, 4, 3, 2, 1, 0, 0] {
        tests::button(&mut harness, field.center(), true);
        tests::button(&mut harness, field.center(), false);
        assert_eq!(harness.state().shells(), left);
    }
    for pressed in [true, false] {
        harness.event(Event::PointerButton {
            pos: field.center(),
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        harness.run_steps(1);
    }
    assert_eq!(harness.state().shells(), 8);

    // The time runs out once, and the result is kept.
    while harness.state().seconds_left() > 0 {
        harness.run_steps(30);
    }
    harness.run_steps(5);
    let score = harness.state().score();
    let best = storage::read("wingrous.ini").unwrap();
    assert_eq!(best, Some(format!("best={score}\n")));
}

/// The marble waits for the first press, jumps on Space, falls into the first hole it meets, and
/// rolls again on the next press.
#[test]
fn marble_rolls_until_it_falls() {
    let mut harness = tests::program(Marble::new(1));
    let road = tests::find(&harness, "Road");
    harness.run_steps(60);
    assert_eq!(harness.state().score(), 0);

    tests::click(&mut harness, road.center(), 1);
    harness.run_steps(30);
    assert!(harness.state().score() > 0);
    assert!(
        harness.state().height().abs() < f32::EPSILON,
        "the click only starts"
    );

    tests::press(&mut harness, Modifiers::NONE, Key::Space);
    harness.run_steps(5);
    assert!(harness.state().height() > 0.0);

    // Without help, the marble does not steer or jump, so a hole stops it.
    let mut steps = 0;
    while !harness.state().is_over() {
        harness.run_steps(30);
        steps += 30;
        assert!(steps < 60 * 120, "the marble never fell");
    }
    harness.run_steps(5);
    let score = harness.state().score();
    let best = storage::read("winmarb.ini").unwrap();
    assert_eq!(best, Some(format!("best={score}\n")));

    // No window stops the player: Space rolls a new road at once.
    tests::press(&mut harness, Modifiers::NONE, Key::Space);
    harness.run_steps(5);
    assert!(!harness.state().is_over());
    harness.run_steps(30);
    assert!((1..score).contains(&harness.state().score()));
}
