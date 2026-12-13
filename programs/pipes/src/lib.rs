//! Pipes.
//!
//! The player lays pipes in the order they come, so that the liquid flows as far as possible.
#![forbid(unsafe_code)]

mod board;
mod picture;

use retroui_app::{
    Align2, Application, Area, Border, Color, Entry, Image, Key, Layout, MENU_HEIGHT, Menu,
    Modifiers, Pos2, Random, Rect, Reply, Role, Sense, System, Ui, Vec2, dialogs::MessageBox, vec2,
};

use board::{Board, Cell, HEIGHT, VISIBLE, WIDTH};
use picture::{CELL, cell_rect, paint_liquid, paint_pipe, paint_source};

/// The icon of the program.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// Space around everything.
const MARGIN: f32 = 10.0;
/// Space between the pipes that come next, which then are as high as the board.
const GAP: f32 = 20.0;
/// Height of the line at the bottom.
const STATUS: f32 = 20.0;
/// Seconds between two frames while time passes.
const FRAME: f32 = 0.05;
/// The longest time that can pass in a frame, so that nothing happens in a hidden window.
const MAX_STEP: f64 = 0.2;
/// How much faster the liquid flows when the player does not want to wait.
const RUSH: f64 = 12.0;

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Start over.
    New,
    /// Let the liquid flow at once, and fast.
    Rush,
    /// Close the window.
    Exit,
    /// Explain the rules.
    Controls,
    /// Show the version.
    About,
}

/// The game program.
pub struct Pipes {
    /// The pipes of this level.
    board: Board,
    /// Number of the level, from 1 on.
    level: u16,
    /// The points so far.
    score: usize,
    /// Seconds until the liquid comes.
    delay: f64,
    /// Whether the player does not want to wait.
    is_rushed: bool,
    /// The time of the last frame. `None` while the game rests.
    last_frame: Option<f64>,
    /// The cell that was chosen by keyboard.
    cursor: Option<usize>,
    /// Whether the player was told about the end of the level.
    is_told: bool,
    /// Makes the boards.
    random: Random,
}

impl Pipes {
    /// A new game. The pipes depend on `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut random = Random::new(seed);

        Self {
            board: Board::new(Random::new(random.bits())),
            level: 1,
            score: 0,
            delay: delay(1),
            is_rushed: false,
            last_frame: None,
            cursor: None,
            is_told: false,
            random,
        }
    }

    /// Number of the level.
    #[must_use]
    pub const fn level(&self) -> u16 {
        self.level
    }

    /// How many pipes were laid.
    #[must_use]
    pub fn laid(&self) -> usize {
        let cells = self.board.cells.iter();

        cells.filter(|cell| matches!(cell, Cell::Pipe(_))).count()
    }

    /// Whether the liquid has run out.
    #[must_use]
    pub const fn is_spilled(&self) -> bool {
        self.board.is_spilled
    }

    /// Starts a level with an empty board.
    fn enter(&mut self, level: u16) {
        self.board = Board::new(Random::new(self.random.bits()));
        self.level = level;
        self.delay = delay(level);
        self.is_rushed = false;
        self.last_frame = None;
        self.is_told = false;
    }

    /// Whether the liquid has come far enough for the next level.
    fn is_done(&self) -> bool {
        self.board.length() >= goal(self.level)
    }

    /// The menu bar in its current state.
    fn menus(&self) -> [Menu<Action>; 2] {
        [
            Menu {
                title: "&Game",
                entries: vec![
                    Entry::new("&New", Action::New).shortcut("F2"),
                    Entry::new("&Let It Flow", Action::Rush)
                        .shortcut("F3")
                        .enabled(!self.is_rushed && !self.board.is_spilled),
                    Entry::separator(),
                    Entry::new("E&xit", Action::Exit),
                ],
            },
            Menu {
                title: "&Help",
                entries: vec![
                    Entry::new("&Controls...", Action::Controls),
                    Entry::separator(),
                    Entry::new("&About Pipes...", Action::About),
                ],
            },
        ]
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, system: &mut System) {
        match action {
            Action::New => {
                self.score = 0;
                self.enter(1);
            }
            Action::Rush => self.is_rushed = true,
            Action::Exit => system.close(),
            Action::Controls => {
                let lines = [
                    "Click a cell to lay the lowest pipe on the left there.".into(),
                    "Or use the arrow keys and Space.".into(),
                    "Soon the liquid comes, and has to flow through enough pipes.".into(),
                    "Dry pipes can be replaced, which costs points.".into(),
                    "F3 lets the liquid flow at once.".into(),
                ];
                system.open(MessageBox::inform("Controls", &lines));
            }
            Action::About => system.about("Pipes"),
        }
    }

    /// Lets time pass, unless another window is active.
    fn advance(&mut self, ui: &mut Ui) {
        if !ui.is_active() || self.board.is_spilled {
            self.last_frame = None;
            return;
        }

        let now = ui.now();
        let passed = now - self.last_frame.replace(now).unwrap_or(now);
        self.flow(passed.clamp(0.0, MAX_STEP));

        if self.board.is_spilled {
            self.tell(ui);
        }
        ui.repaint_after(FRAME);
    }

    /// Lets the liquid flow for some seconds, after it has come.
    fn flow(&mut self, mut seconds: f64) {
        if self.is_rushed {
            self.delay = 0.0;
            seconds *= RUSH;
        }

        let waited = seconds.min(self.delay);
        self.delay -= waited;
        self.score += self.board.advance((seconds - waited) / pause(self.level));
    }

    /// Tells how the level has ended.
    fn tell(&mut self, system: &mut System) {
        self.is_told = true;
        let length = format!(
            "Filled pipes: {} of {}.",
            self.board.length(),
            goal(self.level)
        );
        let next = if self.is_done() {
            format!("Level {} is next.", self.level + 1)
        } else {
            format!("The game is over. You have {} points.", self.score)
        };

        system.open(MessageBox::inform("Pipes", &[length, next]));
    }

    /// Lets the player lay pipes by pointer.
    fn handle_pointer(&mut self, ui: &mut Ui, origin: Pos2) {
        for cell in 0..WIDTH * HEIGHT {
            let (column, row) = (cell % WIDTH, cell / WIDTH);
            let content = match self.board.cells[cell] {
                Cell::Empty => "empty",
                Cell::Source(_) => "source",
                Cell::Pipe(pipe) => pipe.name(),
            };
            let label = format!("Row {}, column {}, {content}", row + 1, column + 1);
            let area = Area::button(("cell", cell), cell_rect(origin, column, row), &label);

            if ui.area(area.sense(Sense::Click)).clicked() {
                self.cursor = None;
                self.place(cell);
            }
        }
    }

    /// Lets the player lay pipes by keyboard.
    fn handle_keys(&mut self, ui: &mut Ui) {
        for (key, columns, rows) in [
            (Key::ArrowLeft, WIDTH - 1, 0),
            (Key::ArrowRight, 1, 0),
            (Key::ArrowUp, 0, HEIGHT - 1),
            (Key::ArrowDown, 0, 1),
        ] {
            if ui.pressed(Modifiers::NONE, key) {
                // The first key shows where the cursor is.
                self.cursor = Some(self.cursor.map_or(0, |cell| {
                    let column = (cell % WIDTH + columns) % WIDTH;
                    let row = (cell / WIDTH + rows) % HEIGHT;
                    row * WIDTH + column
                }));
            }
        }

        if ui.pressed(Modifiers::NONE, Key::Space)
            && let Some(cell) = self.cursor
        {
            self.place(cell);
        }
    }

    /// Lays the next pipe, if that is possible.
    fn place(&mut self, cell: usize) {
        if let Some(cost) = self.board.place(cell) {
            self.score = self.score.saturating_sub(cost);
        }
    }

    /// Draws the pipes that come next, with the first one at the bottom.
    fn paint_queue(&self, ui: &mut Ui, origin: Pos2) {
        for (index, pipe) in self.board.queue.iter().enumerate() {
            let place = VISIBLE - 1 - index;
            let gap = vec2(0.0, f32::from(u8::try_from(place).unwrap_or(0)) * GAP);
            let rect = cell_rect(origin + gap, 0, place);
            let is_next = index == 0;

            ui.bevel(rect, 1, !is_next);
            paint_pipe(ui, rect, *pipe);
            if is_next {
                ui.outline(rect.expand(1.0), Color::BLACK);
                let label = format!("Next: {}", pipe.name());
                let area = Area::new("next", rect, Role::Label, &label);
                ui.area(area.sense(Sense::Nothing));
            }
        }
    }

    /// Draws the board.
    fn paint_board(&self, ui: &mut Ui, origin: Pos2) {
        let rect = |cell| cell_rect(origin, cell % WIDTH, cell / WIDTH);

        for (cell, content) in self.board.cells.iter().enumerate() {
            let rect = rect(cell);
            ui.bevel(rect, 1, false);
            match content {
                Cell::Empty => {}
                Cell::Source(exit) => paint_source(ui, rect, *exit),
                Cell::Pipe(pipe) => paint_pipe(ui, rect, *pipe),
            }
        }

        let last = self.board.length();
        for (index, flow) in self.board.flow.iter().enumerate() {
            let is_full = index < last;
            let progress = if is_full {
                1.0
            } else {
                narrow(self.board.progress)
            };
            paint_liquid(ui, rect(flow.cell), *flow, progress);
        }

        if let Some(cell) = self.cursor {
            ui.outline(rect(cell), Color::BLACK);
            ui.outline(rect(cell).shrink(1.0), Color::WHITE);
        }
    }

    /// Draws the line at the bottom.
    fn paint_status(&self, ui: &mut Ui, rect: Rect) {
        let text = format!(
            "Level: {}     Pipes: {} of {}     Score: {}",
            self.level,
            self.board.length(),
            goal(self.level),
            self.score
        );
        let hint = if self.board.is_spilled && !self.is_done() {
            "Press F2 to start again.".into()
        } else if self.delay > 0.0 {
            format!("Liquid in {:.0} s", self.delay.ceil())
        } else {
            String::new()
        };

        ui.area(Area::new("status", rect, Role::Label, &text).sense(Sense::Nothing));
        ui.text(rect.left_center(), Align2::LEFT_CENTER, &text, Color::BLACK);
        ui.text(
            rect.right_center(),
            Align2::RIGHT_CENTER,
            &hint,
            Color::BLACK,
        );
    }
}

/// How many pipes the liquid has to reach in a level.
fn goal(level: u16) -> usize {
    (6 + 2 * usize::from(level)).min(30)
}

/// Seconds until the liquid comes.
fn delay(level: u16) -> f64 {
    (21.0 - f64::from(level)).max(8.0)
}

/// Seconds that the liquid needs for a pipe.
fn pause(level: u16) -> f64 {
    (3.2 - 0.2 * f64::from(level)).max(0.8)
}

/// A part of a pipe, as needed for drawing.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the precision of a pixel is enough"
)]
const fn narrow(part: f64) -> f32 {
    part as f32
}

impl Application for Pipes {
    fn title(&self) -> String {
        "Pipes".into()
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        let board = cell_rect(Pos2::ZERO, WIDTH, HEIGHT).min;
        let size = vec2(
            CELL + board.x + 3.0 * MARGIN,
            MENU_HEIGHT + 1.0 + board.y + 2.0 * MARGIN + STATUS,
        );

        Layout::fixed(Border::Fixed, size)
    }

    fn ui(&mut self, ui: &mut Ui) {
        let (client, action) = ui.menu_bar(&self.menus());
        ui.fill(client, Color::FACE);

        let mut shortcuts = vec![(2, Action::New), (3, Action::Rush)];
        shortcuts.retain(|(number, _)| ui.pressed(Modifiers::NONE, Key::Function(*number)));
        let shortcuts = shortcuts.into_iter().map(|(_, action)| action);
        for action in action.into_iter().chain(shortcuts) {
            self.run(action, ui);
        }

        let queue = client.min + Vec2::splat(MARGIN);
        let board = queue + vec2(CELL + MARGIN, 0.0);
        self.handle_pointer(ui, board);
        self.handle_keys(ui);
        self.advance(ui);

        self.paint_queue(ui, queue);
        self.paint_board(ui, board);
        let line = Rect::from_min_max(
            cell_rect(queue, 0, HEIGHT).min + vec2(0.0, MARGIN / 2.0),
            client.max - Vec2::splat(MARGIN / 2.0),
        );
        self.paint_status(ui, line);
    }

    fn on_reply(&mut self, _reply: Reply, _system: &mut System) {
        if std::mem::take(&mut self.is_told) && self.is_done() {
            self.enter(self.level + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use retroui_app::{
        Host,
        request::{Answer, Request},
    };

    use super::*;
    use crate::board::{Flow, Pipe, Side};

    /// A desktop that does nothing.
    struct Nothing;

    impl Host for Nothing {
        fn call(&mut self, _request: Request<'_>) -> Answer {
            Answer::Done
        }
    }

    /// The next level starts after the message, but only if enough pipes are full.
    #[test]
    fn levels_have_a_goal() {
        for (count, level) in [(goal(1), 2), (goal(1) - 1, 1)] {
            let mut game = Pipes::new(1);
            let source = WIDTH + 1;
            let exit = Side::Right;
            game.board.cells.fill(Cell::Empty);
            game.board.cells[source] = Cell::Source(exit);
            game.board.cells[source + 1..=source + count].fill(Cell::Pipe(Pipe::Horizontal));
            game.board.flow = vec![Flow {
                cell: source,
                entry: None,
                exit,
            }];

            game.flow(delay(1) - 1.0);
            assert_eq!(game.board.progress, 0.0, "the liquid comes later");
            game.flow(1000.0);
            assert!(game.is_spilled());

            let mut host = Nothing;
            let mut system = System::new(&mut host);
            game.tell(&mut system);
            game.on_reply(Reply::Dismissed, &mut system);
            assert_eq!(game.level(), level);
            assert_eq!(game.is_spilled(), level == 1);
            assert_eq!(game.score, 50 * count);
        }
    }
}
