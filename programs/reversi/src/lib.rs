//! Reversi.
//!
//! The player has the red discs and begins, the computer has the blue ones. Every disc has to
//! enclose others in a line, which then change their colour.
#![forbid(unsafe_code)]

mod board;
mod search;
mod task;

use retroui_app::{
    Align2, Application, Area, Border, CallId, Color, Cursor, Entry, Handled, Image, Invocation,
    Key, Layout, MENU_HEIGHT, Menu, Method, Modifiers, Peer, Pixels, Pos2, Random, Rect, Response,
    Role, System, Ui, Vec2, pos2, vec2,
};

use board::{Board, CELLS, cells, count};
use search::Search;
use task::Task;

/// The icon of the program.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// Edge length of a cell.
const CELL: f32 = 36.0;
/// Diameter of a disc.
const DISC: u8 = 30;
/// Space around the board.
const MARGIN: f32 = 12.0;
/// Height of the line below the board.
const STATUS: f32 = 22.0;
/// Seconds that the computer waits, so that the player sees what happens.
const DELAY: f64 = 0.7;
/// How many moves the computer tries per frame if there is no worker. Modules are interpreted, so
/// that takes about 7 ms in a browser.
const PACE: usize = 500;

/// Finds the number of the best cell, if there is one. Only workers do this.
const SEARCH: Method<Task, Option<u8>> = Method::new("retroui:reversi/worker#search");

/// How far the computer looks ahead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Skill {
    /// One move.
    Beginner,
    /// Two moves.
    Novice,
    /// Four moves.
    Expert,
    /// Six moves.
    Master,
}

impl Skill {
    /// The number of moves.
    const fn depth(self) -> u8 {
        match self {
            Self::Beginner => 1,
            Self::Novice => 2,
            Self::Expert => 4,
            Self::Master => 6,
        }
    }
}

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Start over.
    New,
    /// Show a good move.
    Hint,
    /// Change how well the computer plays.
    Skill(Skill),
    /// Close the window.
    Exit,
    /// Show the version.
    About,
}

/// Who puts discs on the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    /// The user, with red discs.
    Player,
    /// The program, with blue discs.
    Computer,
}

/// A search for the best move of whoever's turn it is.
struct Thought {
    /// When it began, in the time of [`Ui::now`].
    start: f64,
    /// How far it is.
    state: State,
}

/// How far a search is.
enum State {
    /// The worker searches, which is this call.
    Away(CallId, Task),
    /// There is no worker. The search goes on while the window is drawn.
    Here(Search),
    /// This is the best move, if there is any.
    Done(Option<usize>),
}

/// The game program.
pub struct Reversi {
    /// The discs, as seen by `turn`.
    board: Board,
    /// Whose turn it is.
    turn: Side,
    /// How well the computer plays.
    skill: Skill,
    /// The cell that was chosen by keyboard.
    cursor: Option<usize>,
    /// The suggested cell.
    hint: Option<usize>,
    /// Who could not move most recently.
    passed: Option<Side>,
    /// The next move of the computer, or a hint for the player.
    thinking: Option<Thought>,
    /// Searches in the background. It has at most one task.
    worker: Option<Peer>,
    /// Chooses between equally good moves.
    random: Random,
}

impl Reversi {
    /// A new game. What the computer does depends on `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self {
            board: Board::START,
            turn: Side::Player,
            skill: Skill::Beginner,
            cursor: None,
            hint: None,
            passed: None,
            thinking: None,
            worker: None,
            random: Random::new(seed),
        }
    }

    /// The numbers of red and blue discs.
    #[must_use]
    pub fn score(&self) -> (i32, i32) {
        let (red, blue) = self.discs();

        (count(red), count(blue))
    }

    /// The red and the blue discs.
    const fn discs(&self) -> (u64, u64) {
        match self.turn {
            Side::Player => (self.board.own, self.board.other),
            Side::Computer => (self.board.other, self.board.own),
        }
    }

    /// The menu bar in its current state.
    fn menus(&self) -> [Menu<Action>; 3] {
        let skill =
            |label, skill| Entry::new(label, Action::Skill(skill)).checked(self.skill == skill);

        [
            Menu {
                title: "&Game",
                entries: vec![
                    Entry::new("&New", Action::New).shortcut("F2"),
                    Entry::new("&Hint", Action::Hint)
                        .shortcut("F3")
                        .enabled(self.moves() != 0),
                    Entry::separator(),
                    Entry::new("E&xit", Action::Exit),
                ],
            },
            Menu {
                title: "&Skill",
                entries: vec![
                    skill("&Beginner", Skill::Beginner),
                    skill("&Novice", Skill::Novice),
                    skill("&Expert", Skill::Expert),
                    skill("&Master", Skill::Master),
                ],
            },
            Menu {
                title: "&Help",
                entries: vec![Entry::new("&About Reversi...", Action::About)],
            },
        ]
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, ui: &mut Ui) {
        match action {
            Action::New => {
                self.board = Board::START;
                self.turn = Side::Player;
                self.hint = None;
                self.passed = None;
                self.stop_thinking(ui);
            }
            Action::Hint if self.turn == Side::Player => {
                self.start_thinking(Skill::Expert, ui);
            }
            Action::Hint => {}
            Action::Skill(skill) => self.skill = skill,
            Action::Exit => ui.close(),
            Action::About => ui.about("Reversi"),
        }
    }

    /// The cells on which the player may put a disc now.
    fn moves(&self) -> u64 {
        match self.turn {
            Side::Player => self.board.moves(),
            Side::Computer => 0,
        }
    }

    /// Puts a disc on a cell if that is allowed. Who cannot move then has to pass.
    fn play(&mut self, cell: usize, system: &mut System) {
        let Some(board) = self.board.play(cell) else {
            return;
        };
        let other = match self.turn {
            Side::Player => Side::Computer,
            Side::Computer => Side::Player,
        };
        self.hint = None;
        self.stop_thinking(system);

        if board.moves() == 0 && !board.is_over() {
            self.board = board.pass();
            self.passed = Some(other);
        } else {
            self.board = board;
            self.turn = other;
            self.passed = None;
        }
    }

    /// Starts to look for the best move in the current position.
    fn start_thinking(&mut self, skill: Skill, ui: &mut Ui) {
        self.stop_thinking(ui);

        let task = Task {
            board: self.board,
            depth: skill.depth(),
            seed: self.random.bits(),
        };
        self.worker = self.worker.take().or_else(|| ui.fork());
        let call = self
            .worker
            .as_ref()
            .and_then(|worker| ui.call(worker, SEARCH, &task).ok());

        self.thinking = Some(Thought {
            state: match call {
                Some(id) => State::Away(id, task),
                None => State::Here(task.search()),
            },
            start: ui.now(),
        });
    }

    /// Forgets the current search. A worker cannot be interrupted, so the next search needs a new
    /// one.
    fn stop_thinking(&mut self, system: &mut System) {
        let thought = self.thinking.take();

        if thought.is_some_and(|thought| matches!(thought.state, State::Away(..)))
            && let Some(worker) = self.worker.take()
        {
            system.kill(worker);
        }
    }

    /// Goes on with the search for a while. The computer then moves, but not too soon, and the
    /// player gets a hint.
    fn think(&mut self, ui: &mut Ui) {
        if self.turn == Side::Computer && self.thinking.is_none() && !self.board.is_over() {
            self.start_thinking(self.skill, ui);
        }

        let Some(thought) = &mut self.thinking else {
            return;
        };

        if let State::Here(search) = &mut thought.state
            && search.run(PACE)
        {
            thought.state = State::Done(search.best());
        }

        let best = match thought.state {
            // The answer of the worker leads to a new frame.
            State::Away(..) => return,
            State::Here(_) => {
                ui.repaint_after(0.0);
                return;
            }
            State::Done(best) => best,
        };

        if self.turn == Side::Computer && ui.now() - thought.start < DELAY {
            ui.repaint_after(0.1);
            return;
        }

        self.thinking = None;

        match (self.turn, best) {
            (Side::Player, hint) => self.hint = hint,
            (Side::Computer, Some(cell)) => self.play(cell, ui),
            (Side::Computer, None) => {}
        }
        ui.repaint_after(0.0);
    }

    /// Moves the cursor with the arrow keys. Space or Enter puts a disc there.
    fn handle_keys(&mut self, ui: &mut Ui) {
        let cell = self.cursor.unwrap_or(27);
        let (column, row) = (cell % 8, cell / 8);

        let next = if ui.pressed(Modifiers::NONE, Key::ArrowLeft) {
            Some(cell - usize::from(column > 0))
        } else if ui.pressed(Modifiers::NONE, Key::ArrowRight) {
            Some(cell + usize::from(column < 7))
        } else if ui.pressed(Modifiers::NONE, Key::ArrowUp) {
            Some(if row > 0 { cell - 8 } else { cell })
        } else if ui.pressed(Modifiers::NONE, Key::ArrowDown) {
            Some(if row < 7 { cell + 8 } else { cell })
        } else {
            None
        };
        self.cursor = next.or(self.cursor);

        let confirmed =
            ui.pressed(Modifiers::NONE, Key::Space) || ui.pressed(Modifiers::NONE, Key::Enter);
        if confirmed
            && self.turn == Side::Player
            && let Some(cell) = self.cursor
        {
            self.play(cell, ui);
        }
    }

    /// Draws the board and handles clicks on it.
    fn show_board(&mut self, ui: &mut Ui, corner: Pos2) {
        let board = Rect::from_min_size(corner, Vec2::splat(8.0 * CELL + 1.0));
        ui.fill(board, Color::rgb(0x00, 0x80, 0x00));

        for line in 0..9u8 {
            let offset = f32::from(line) * CELL;
            ui.hline(corner + vec2(0.0, offset), board.width(), Color::BLACK);
            ui.vline(corner + vec2(offset, 0.0), board.height(), Color::BLACK);
        }

        let (red, blue) = self.discs();
        let moves = self.moves();
        let mut clicked = None;

        for cell in 0..CELLS {
            let place = cell_rect(corner, cell);
            let is_move = moves >> cell & 1 == 1;
            let content = match (red >> cell & 1, blue >> cell & 1) {
                (1, _) => "red",
                (_, 1) => "blue",
                _ if is_move => "possible",
                _ => "empty",
            };
            let label = format!("{}, {content}", name(cell));
            let area = Area::new(cell, place, Role::Button, &label);
            let cursor = if is_move {
                Cursor::Crosshair
            } else {
                Cursor::Arrow
            };

            if ui.area(area.cursor(cursor)).clicked() && is_move {
                clicked = Some(cell);
            }
        }

        show_discs(ui, corner, red, "red", [9, 1]);
        show_discs(ui, corner, blue, "blue", [12, 4]);

        if let Some(cell) = self.hint {
            let center = cell_rect(corner, cell).center();
            ui.fill(
                Rect::from_center_size(center, Vec2::splat(7.0)),
                Color::WHITE,
            );
        }

        if let Some(cell) = self.cursor {
            ui.outline(cell_rect(corner, cell).shrink(1.0), Color::WHITE);
        }

        if let Some(cell) = clicked {
            self.cursor = None;
            self.play(cell, ui);
        }
    }

    /// The line below the board.
    fn status(&self) -> String {
        let (red, blue) = self.score();

        if self.board.is_over() {
            return match red - blue {
                0 => "A tie.".into(),
                ahead if ahead > 0 => format!("You won by {ahead}."),
                behind => format!("You lost by {}.", -behind),
            };
        }

        match (self.passed, self.turn) {
            (Some(Side::Computer), _) => "The computer has to pass.".into(),
            (Some(Side::Player), _) => "You have to pass.".into(),
            (None, Side::Player) => "Your turn.".into(),
            (None, Side::Computer) => "Thinking...".into(),
        }
    }
}

/// The name of a cell, like `d3`.
fn name(cell: usize) -> String {
    let column = (b'a'..=b'h').nth(cell % 8).map_or(' ', char::from);

    format!("{column}{}", cell / 8 + 1)
}

/// The inside of a cell, without the lines around it.
fn cell_rect(corner: Pos2, cell: usize) -> Rect {
    let at = |index: usize| f32::from(u8::try_from(index).unwrap_or(0)) * CELL + 1.0;

    Rect::from_min_size(
        corner + vec2(at(cell % 8), at(cell / 8)),
        Vec2::splat(CELL - 1.0),
    )
}

/// Draws all discs of one colour, which is given by its light and its dark index.
fn show_discs(ui: &mut Ui, corner: Pos2, discs: u64, name: &str, [light, dark]: [u8; 2]) {
    let offset = Vec2::splat(((CELL - 1.0 - f32::from(DISC)) / 2.0).floor());
    let corners: Vec<_> = cells(discs)
        .map(|cell| cell_rect(corner, cell).min + offset)
        .collect();

    ui.images(name, &corners, || Pixels::ball(DISC, light, dark));
}

impl Application for Reversi {
    fn title(&self) -> String {
        "Reversi".into()
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        let board = 8.0 * CELL + 1.0 + 2.0 * MARGIN;

        Layout::fixed(
            Border::Fixed,
            vec2(board, MENU_HEIGHT + 1.0 + board + STATUS),
        )
    }

    fn on_call(&mut self, call: Invocation, system: &mut System) -> Handled {
        // Everyone can call the window, which must not compute for so long.
        if system.parent().as_ref() != Some(&call.from) {
            return Handled::Unknown;
        }
        // A search has to look ahead.
        let Some(task) = call.arguments(SEARCH).filter(|task| task.depth > 0) else {
            return Handled::Unknown;
        };

        let mut search = task.search();
        while !search.run(PACE) {}

        let best = search.best().and_then(|cell| u8::try_from(cell).ok());
        SEARCH.answer(&best)
    }

    fn on_response(&mut self, response: Response, _system: &mut System) {
        if let Some(thought) = &mut self.thinking
            && let State::Away(id, task) = &thought.state
            && *id == response.id
        {
            thought.state = match response.result(SEARCH) {
                Ok(cell) => State::Done(cell.map(usize::from)),
                // The worker is gone, or never came.
                Err(_) => State::Here(task.search()),
            };
        }
    }

    fn on_disconnect(&mut self, peer: Peer, _system: &mut System) {
        self.worker.take_if(|worker| *worker == peer);
    }

    fn ui(&mut self, ui: &mut Ui) {
        let (client, action) = ui.menu_bar(&self.menus());
        ui.fill(client, Color::FACE);

        let key = if ui.pressed(Modifiers::NONE, Key::Function(2)) {
            Some(Action::New)
        } else if ui.pressed(Modifiers::NONE, Key::Function(3)) {
            Some(Action::Hint)
        } else {
            None
        };
        for action in action.into_iter().chain(key) {
            self.run(action, ui);
        }

        self.handle_keys(ui);
        self.think(ui);
        self.show_board(ui, client.min + Vec2::splat(MARGIN));

        let line = client.bottom() - STATUS;
        let (red, blue) = self.score();
        let left = pos2(MARGIN, line);
        ui.text(left, Align2::LEFT_TOP, &self.status(), Color::BLACK);
        let right = pos2(client.right() - MARGIN, line);
        let score = format!("Red {red}  Blue {blue}");
        ui.text(right, Align2::RIGHT_TOP, &score, Color::BLACK);

        if self.thinking.is_none() && self.turn == Side::Computer {
            ui.repaint_after(0.0);
        }
    }
}
