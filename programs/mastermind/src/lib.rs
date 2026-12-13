//! Mastermind.
//!
//! The computer hides a code of four coloured pegs. After each guess, a black pin stands for a peg
//! of the right colour at the right place, and a white one for a right colour at another place.
#![forbid(unsafe_code)]

pub mod code;

use retroui_app::{
    Align2, Application, Area, Border, Color, Entry, Image, Key, Layout, MENU_HEIGHT, Menu,
    Modifiers, Pixels, Pos2, Random, Rect, Role, System, Ui, Vec2, dialogs::MessageBox, pos2, vec2,
};

use code::{COLORS, Code, PEGS, Score, compare, secret};

/// The icon of the program.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// How many guesses there are.
const ROWS: usize = 10;
/// Edge length of the space for a peg.
const CELL: f32 = 28.0;
/// Diameter of a peg.
const PEG: u8 = 22;
/// Diameter of an empty hole.
const HOLE: u8 = 8;
/// Diameter of a pin.
const PIN: u8 = 9;
/// Space around everything.
const MARGIN: f32 = 12.0;
/// Width of the column with the pins.
const PINS: f32 = 36.0;
/// Width of the column at the right.
const SIDE: f32 = 80.0;
/// Height of the line below the board.
const STATUS: f32 = 22.0;
/// Names of the colours with their light and dark index.
const PALETTE: [(&str, u8, u8); COLORS] = [
    ("Red", 9, 1),
    ("Yellow", 11, 3),
    ("Green", 10, 2),
    ("Blue", 12, 4),
    ("Magenta", 13, 5),
    ("Cyan", 14, 6),
];

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Start over.
    New,
    /// Close the window.
    Exit,
    /// Explain the pins.
    Rules,
    /// Show the version.
    About,
}

/// The game program.
pub struct Mastermind {
    /// The hidden code.
    pub secret: Code,
    /// The guesses so far, and how well they match.
    pub guesses: Vec<(Code, Score)>,
    /// The next guess.
    pub next: [Option<usize>; PEGS],
    /// Makes the codes.
    random: Random,
}

impl Mastermind {
    /// A new game. The code depends on `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut random = Random::new(seed);

        Self {
            secret: secret(&mut random),
            guesses: Vec::new(),
            next: [None; PEGS],
            random,
        }
    }

    /// Whether the last guess was right.
    fn is_won(&self) -> bool {
        self.guesses
            .last()
            .is_some_and(|(_, score)| score.black == PEGS)
    }

    /// Whether there is nothing left to guess.
    fn is_over(&self) -> bool {
        self.is_won() || self.guesses.len() == ROWS
    }

    /// The next guess, if it is complete.
    fn complete(&self) -> Option<Code> {
        let mut code = [0; PEGS];
        for (peg, next) in code.iter_mut().zip(self.next) {
            *peg = next?;
        }

        Some(code)
    }

    /// The menu bar.
    fn menus() -> [Menu<Action>; 2] {
        [
            Menu {
                title: "&Game",
                entries: vec![
                    Entry::new("&New", Action::New).shortcut("F2"),
                    Entry::separator(),
                    Entry::new("E&xit", Action::Exit),
                ],
            },
            Menu {
                title: "&Help",
                entries: vec![
                    Entry::new("&Rules...", Action::Rules),
                    Entry::separator(),
                    Entry::new("&About Mastermind...", Action::About),
                ],
            },
        ]
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, system: &mut System) {
        match action {
            Action::New => {
                self.secret = secret(&mut self.random);
                self.guesses.clear();
                self.next = [None; PEGS];
            }
            Action::Exit => system.close(),
            Action::Rules => {
                let lines = [
                    "Find the hidden code. Colors can be repeated.".into(),
                    "Black pin: right color, right place.".into(),
                    "White pin: right color, wrong place.".into(),
                ];
                system.open(MessageBox::inform("Rules", &lines));
            }
            Action::About => system.about("Mastermind"),
        }
    }

    /// Puts a peg into the first empty hole.
    fn add(&mut self, color: usize) {
        if !self.is_over()
            && let Some(hole) = self.next.iter_mut().find(|hole| hole.is_none())
        {
            *hole = Some(color);
        }
    }

    /// Takes the last peg back.
    fn take_back(&mut self) {
        if let Some(hole) = self.next.iter_mut().rfind(|hole| hole.is_some()) {
            *hole = None;
        }
    }

    /// Compares the next guess with the code, if it is complete.
    fn check(&mut self) {
        if let Some(code) = self.complete() {
            self.guesses.push((code, compare(&self.secret, &code)));
            self.next = [None; PEGS];
        }
    }

    /// Digits choose colours, Backspace takes them back, and Enter checks.
    fn handle_keys(&mut self, ui: &mut Ui) {
        for (color, digit) in ('1'..='6').enumerate() {
            if ui.pressed(Modifiers::NONE, Key::Char(digit)) {
                self.add(color);
            }
        }

        if ui.pressed(Modifiers::NONE, Key::Backspace) {
            self.take_back();
        }

        if ui.pressed(Modifiers::NONE, Key::Enter) {
            self.check();
        }
    }

    /// Draws the hidden code and all guesses, from bottom to top.
    fn show_board(&mut self, ui: &mut Ui, board: Rect) {
        ui.fill(board.expand(2.0), Color::BLACK);
        ui.fill(board.expand(1.0), Color::rgb(0x80, 0x80, 0x00));
        ui.hline(
            pos2(board.left(), board.top() + CELL + 3.0),
            board.width(),
            Color::BLACK,
        );

        for (column, color) in self.secret.into_iter().enumerate() {
            let corner = board.min + vec2(offset(column), 2.0);

            if self.is_over() {
                show_peg(ui, corner, Some(color));
            } else {
                let cover = Rect::from_min_size(corner, Vec2::splat(CELL)).shrink(2.0);
                ui.bevel(cover, 1, false);
                ui.text(cover.center(), Align2::CENTER_CENTER, "?", Color::BLACK);
            }
        }

        for row in 0..ROWS {
            let corner = pos2(board.left(), board.bottom() - offset(row + 1));
            let guess = self.guesses.get(row).copied();

            for column in 0..PEGS {
                let corner = corner + vec2(offset(column), 0.0);

                if row == self.guesses.len() && !self.is_over() {
                    self.show_next(ui, corner, column);
                } else {
                    show_peg(ui, corner, guess.map(|(code, _)| code[column]));
                }
            }

            if let Some((_, score)) = guess {
                show_pins(ui, corner + vec2(offset(PEGS) + 6.0, 4.0), score);
            }
        }
    }

    /// Draws a hole of the next guess. A click takes the peg out.
    fn show_next(&mut self, ui: &mut Ui, corner: Pos2, column: usize) {
        let place = Rect::from_min_size(corner, Vec2::splat(CELL));
        let content = self.next[column].map_or("empty", |color| PALETTE[color].0);
        let label = format!("Hole {}, {content}", column + 1);
        let clicked = ui
            .area(Area::new(("hole", column), place, Role::Button, &label))
            .clicked();

        ui.outline(place.shrink(1.0), Color::WHITE);
        show_peg(ui, corner, self.next[column]);

        if clicked {
            self.next[column] = None;
        }
    }

    /// Draws the colours to choose from, and the button that checks the guess.
    fn show_side(&mut self, ui: &mut Ui, side: Rect) {
        for (color, (name, ..)) in PALETTE.into_iter().enumerate() {
            let corner = side.min + vec2((SIDE - 32.0) / 2.0, offset(color) * 36.0 / CELL);
            let button = Rect::from_min_size(corner, Vec2::splat(32.0));
            let interaction = ui.area(Area::button(("color", color), button, name));
            let pressed = interaction.pressed();
            ui.outline(button, Color::BLACK);
            ui.bevel(button.shrink(1.0), 1, pressed);
            let shift = if pressed { 1.0 } else { 0.0 };
            show_peg(ui, corner + Vec2::splat(2.0 + shift), Some(color));

            if interaction.clicked() {
                self.add(color);
            }
        }

        let button = side.with_min_y(side.bottom() - 26.0);
        let color = if self.complete().is_some() {
            Color::BLACK
        } else {
            Color::SHADOW
        };
        if ui.colored_button(button, "Check", color) {
            self.check();
        }
    }

    /// The line below the board.
    fn status(&self) -> String {
        match self.guesses.len() {
            1 if self.is_won() => "Right at once!".into(),
            count if self.is_won() => format!("You needed {count} guesses."),
            ROWS => "That was the last guess.".into(),
            count => format!("Guess {} of {ROWS}", count + 1),
        }
    }
}

/// Length of `count` spaces for pegs in pixels.
fn offset(count: usize) -> f32 {
    f32::from(u8::try_from(count).unwrap_or(u8::MAX)) * CELL
}

/// Draws a peg in the middle of its space, or the empty hole.
fn show_peg(ui: &mut Ui, corner: Pos2, color: Option<usize>) {
    let place = |size: u8| corner + Vec2::splat(((CELL - f32::from(size)) / 2.0).floor());

    if let Some((name, light, dark)) = color.map(|color| PALETTE[color]) {
        ui.images(name, &[place(PEG)], || Pixels::ball(PEG, light, dark));
    } else {
        ui.images("hole", &[place(HOLE)], || Pixels::ball(HOLE, 0, 0));
    }
}

/// Draws the pins in two rows, first the black ones.
fn show_pins(ui: &mut Ui, corner: Pos2, score: Score) {
    let places = [(0.0, 0.0), (11.0, 0.0), (0.0, 11.0), (11.0, 11.0)];
    let places = places.map(|(x, y)| corner + vec2(x, y));
    let (black, rest) = places.split_at(score.black);

    ui.images("black", black, || Pixels::ball(PIN, 0, 0));
    ui.images("white", &rest[..score.white], || Pixels::ball(PIN, 15, 7));
}

impl Application for Mastermind {
    fn title(&self) -> String {
        "Mastermind".into()
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        let size = vec2(
            offset(PEGS) + PINS + SIDE + 3.0 * MARGIN,
            MENU_HEIGHT + 1.0 + offset(ROWS + 1) + 6.0 + 2.0 * MARGIN + STATUS,
        );

        Layout::fixed(Border::Fixed, size)
    }

    fn ui(&mut self, ui: &mut Ui) {
        let (client, action) = ui.menu_bar(&Self::menus());
        ui.fill(client, Color::FACE);

        let key = ui.pressed(Modifiers::NONE, Key::Function(2));
        for action in action.into_iter().chain(key.then_some(Action::New)) {
            self.run(action, ui);
        }

        self.handle_keys(ui);

        let size = vec2(offset(PEGS) + PINS, offset(ROWS + 1) + 6.0);
        let board = Rect::from_min_size(client.min + Vec2::splat(MARGIN), size);
        self.show_board(ui, board);

        let corner = board.right_top() + vec2(MARGIN, 0.0);
        self.show_side(ui, Rect::from_min_size(corner, vec2(SIDE, size.y)));

        let line = pos2(MARGIN, client.bottom() - STATUS);
        ui.text(line, Align2::LEFT_TOP, &self.status(), Color::BLACK);
    }
}
