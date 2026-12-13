//! Minesweeper.
//!
//! The left button opens cells, the right button or a long touch marks them. Pressing an open
//! number opens everything around it once enough flags are set.
#![forbid(unsafe_code)]

pub mod field;
mod scores;

use retroui_app::{
    Align2, Application, Area, Border, Color, Entry, Image, Key, Layout, MENU_HEIGHT, Menu,
    Modifiers, Pos2, Random, Rect, Reply, Role, System, Ui, Vec2,
    dialogs::{MessageBox, Prompt},
    pos2, vec2,
};

use field::{Cell, Cover, Field, Level, Status};
use scores::{MAX_SECONDS, Score, Scores};

/// The icon of the program.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// Edge length of a cell.
pub const CELL: f32 = 16.0;
/// Space around the two panels.
const MARGIN: f32 = 9.0;
/// Height of the upper panel with the counters.
const PANEL: f32 = 33.0;
/// Size of one digit of a counter.
const DIGIT: Vec2 = vec2(13.0, 23.0);
/// Colours of the numbers from 1 to 8.
const NUMBERS: [usize; 8] = [12, 2, 9, 4, 1, 6, 0, 8];
/// The face after a win.
const FACE_COOL: Image = Image::new(include_str!("../assets/face_cool.txt"));
/// The face after hitting a mine.
const FACE_DEAD: Image = Image::new(include_str!("../assets/face_dead.txt"));
/// The face while a cell is pressed.
const FACE_OOH: Image = Image::new(include_str!("../assets/face_ooh.txt"));
/// The face at all other times.
const FACE_SMILE: Image = Image::new(include_str!("../assets/face_smile.txt"));
/// A mine.
const MINE: Image = Image::new(include_str!("../assets/mine.txt"));
/// A flag.
const FLAG: Image = Image::new(include_str!("../assets/flag.txt"));

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Start over.
    New,
    /// Start over on another field.
    Level(Level),
    /// Use question marks or not.
    ToggleMarks,
    /// Show the best times.
    BestTimes,
    /// Close the window.
    Exit,
    /// Show the version.
    About,
}

/// The time of a game.
#[derive(Clone, Copy, Debug)]
pub enum Clock {
    /// Nothing was opened yet.
    Waiting,
    /// Runs since this time of [`Ui::now`], in seconds.
    Running(f64),
    /// The game is over after this many seconds.
    Stopped(u16),
}

impl Clock {
    /// The time to display.
    fn seconds(self, now: f64) -> u16 {
        match self {
            Self::Waiting => 0,
            Self::Stopped(seconds) => seconds,
            Self::Running(start) => (0..MAX_SECONDS)
                .take_while(|second| f64::from(*second) < now - start)
                .last()
                .map_or(1, |second| second + 1),
        }
    }
}

/// The game program.
pub struct Minesweeper {
    /// Size of the field.
    pub level: Level,
    /// The field.
    pub field: Field,
    /// The time.
    pub clock: Clock,
    /// Whether marking goes from flags to question marks.
    marks: bool,
    /// Whether the left button went down on the field.
    pressing: bool,
    /// The time that waits for the name of the player.
    record: Option<u16>,
    /// Lays the mines.
    random: Random,
}

impl Minesweeper {
    /// A new game. The mines depend on `seed`.
    #[must_use]
    pub fn new(seed: u64, level: Level) -> Self {
        Self {
            level,
            field: Field::new(level),
            clock: Clock::Waiting,
            marks: true,
            pressing: false,
            record: None,
            random: Random::new(seed),
        }
    }
}

/// Size of the client area for a level.
fn client_size(level: Level) -> Vec2 {
    let (columns, rows, _) = level.size();

    vec2(
        cells(columns) + 2.0 * MARGIN,
        MENU_HEIGHT + 1.0 + PANEL + cells(rows) + 3.0 * MARGIN,
    )
}

/// Length of `count` cells in pixels.
fn cells(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX)) * CELL
}

impl Minesweeper {
    /// The menu bar in its current state.
    fn menus(&self) -> [Menu<Action>; 2] {
        let level =
            |label, level| Entry::new(label, Action::Level(level)).checked(self.level == level);

        [
            Menu {
                title: "&Game",
                entries: vec![
                    Entry::new("&New", Action::New).shortcut("F2"),
                    Entry::separator(),
                    level("&Beginner", Level::Beginner),
                    level("&Intermediate", Level::Intermediate),
                    level("&Expert", Level::Expert),
                    Entry::separator(),
                    Entry::new("&Marks (?)", Action::ToggleMarks).checked(self.marks),
                    Entry::separator(),
                    Entry::new("Best &Times...", Action::BestTimes),
                    Entry::separator(),
                    Entry::new("E&xit", Action::Exit),
                ],
            },
            Menu {
                title: "&Help",
                entries: vec![Entry::new("&About Minesweeper...", Action::About)],
            },
        ]
    }

    /// Closes all cells and resets the clock.
    fn restart(&mut self) {
        self.field = Field::new(self.level);
        self.clock = Clock::Waiting;
        self.pressing = false;
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, system: &mut System) {
        match action {
            Action::New => self.restart(),
            Action::Level(level) => {
                self.level = level;
                self.restart();
                system.resize(client_size(level));
            }
            Action::ToggleMarks => self.marks = !self.marks,
            Action::BestTimes => show_best_times(system),
            Action::Exit => system.close(),
            Action::About => system.about("Minesweeper"),
        }
    }

    /// Starts or stops the clock after a cell was opened, and checks for a record.
    fn update_clock(&mut self, now: f64, system: &mut System) {
        match (self.field.status, self.clock) {
            (Status::Playing, Clock::Waiting) => self.clock = Clock::Running(now),
            (Status::Won | Status::Lost(_), Clock::Waiting | Clock::Running(_)) => {
                // Even the luckiest game takes a second.
                let seconds = self.clock.seconds(now).max(1);
                self.clock = Clock::Stopped(seconds);

                if self.field.status == Status::Won {
                    self.check_record(seconds, system);
                }
            }
            _ => {}
        }
    }

    /// Asks for the name of the player if the time beats the best one.
    fn check_record(&mut self, seconds: u16, system: &mut System) {
        match Scores::load(system) {
            Ok(scores) if seconds < scores.best(self.level).seconds => {
                self.record = Some(seconds);
                let message = format!("Fastest time for {}! Your name:", self.level.name());
                system.open(Prompt::new("Minesweeper", message, "Anonymous"));
            }
            Ok(_) => {}
            Err(problem) => report(problem, system),
        }
    }

    /// Draws the upper panel and restarts when the face is clicked.
    fn show_panel(&mut self, ui: &mut Ui, rect: Rect) {
        sunken_frame(ui, rect, 2.0);

        let mines = self.field.mines_left();
        paint_counter(ui, rect.min + vec2(5.0, 5.0), mines);
        let time = i32::from(self.clock.seconds(ui.now()));
        let right = pos2(rect.right() - 5.0 - 3.0 * DIGIT.x, rect.top() + 5.0);
        paint_counter(ui, right, time);

        let corner = (rect.center() - vec2(12.0, 12.0)).round();
        let button = Rect::from_min_size(corner, vec2(24.0, 24.0));
        let interaction = ui.area(Area::button("face", button, "New game"));
        let pressed = interaction.pressed();
        ui.fill(button, Color::SHADOW);
        ui.bevel(button.shrink(1.0), 2, pressed);

        let face = match self.field.status {
            Status::Won => FACE_COOL,
            Status::Lost(_) => FACE_DEAD,
            _ if self.pressing => FACE_OOH,
            _ => FACE_SMILE,
        };
        let offset = if pressed { 1.0 } else { 0.0 };
        ui.centered_image(&face, button.center() + Vec2::splat(offset));

        if interaction.clicked() {
            self.restart();
        }
    }

    /// The cell at a position on the screen.
    fn cell_at(&self, field: Rect, position: Pos2) -> Option<usize> {
        if !field.contains(position) {
            return None;
        }

        let local = (position - field.min) / CELL;
        let find = |value: f32, count: usize| (0..count).find(|i| cells(i + 1) / CELL > value);

        Some(
            find(local.y, self.field.rows)? * self.field.columns
                + find(local.x, self.field.columns)?,
        )
    }

    /// Draws the field and opens or marks the cells under the pointer.
    fn show_field(&mut self, ui: &mut Ui, rect: Rect) {
        sunken_frame(ui, rect, 3.0);

        let interaction = ui.area(Area::new("field", rect, Role::Grid, "Mine field"));
        let pointer = ui.pointer();
        let cell = pointer
            .position
            .and_then(|position| self.cell_at(rect, position));

        if interaction.secondary_clicked {
            // A long touch also counts as this, and must not open the cell when it ends.
            self.pressing = false;
            if let Some(cell) = cell {
                self.field.mark(cell, self.marks);
            }
        }

        if pointer.pressed && self.field.is_running() && interaction.held {
            self.pressing = true;
        }

        if pointer.released
            && std::mem::take(&mut self.pressing)
            && let Some(cell) = cell
        {
            self.field.open(cell, &mut self.random);
            self.update_clock(ui.now(), ui);
            ui.repaint_after(0.0);
        }

        let pressed = cell.filter(|_| self.pressing);
        for (index, cell) in self.field.cells.iter().enumerate() {
            let (column, row) = (index % self.field.columns, index / self.field.columns);
            let corner = rect.min + vec2(cells(column), cells(row));
            let place = Rect::from_min_size(corner, Vec2::splat(CELL));
            paint_cell(ui, place, *cell, self.field.status, index, pressed);
        }
    }
}

/// Shows the best times of all levels.
fn show_best_times(system: &mut System) {
    match Scores::load(system) {
        Ok(scores) => {
            let lines = Level::ALL.into_iter().map(|level| {
                let Score { seconds, name } = scores.best(level);
                format!("{}: {seconds} seconds, {name}", level.name())
            });
            let lines: Vec<_> = lines.collect();
            system.open(MessageBox::inform("Best Times", &lines));
        }
        Err(problem) => report(problem, system),
    }
}

/// Tells that the best times cannot be read or written.
fn report(problem: String, system: &mut System) {
    system.open(MessageBox::inform(
        "Minesweeper",
        &["The best times are not available.".into(), problem],
    ));
}

/// Draws the border of a panel that lies `depth` pixels deeper than its surroundings.
fn sunken_frame(ui: &mut Ui, rect: Rect, depth: f32) {
    let outer = rect.expand(depth);
    ui.fill(outer, Color::WHITE);
    ui.fill(
        outer.with_max_x(rect.right()).with_max_y(rect.bottom()),
        Color::SHADOW,
    );
    ui.fill(rect, Color::FACE);
}

/// Draws a number with three digits, like on a display of light-emitting diodes.
fn paint_counter(ui: &mut Ui, corner: Pos2, value: i32) {
    let value = value.clamp(-99, 999);
    let text = if value < 0 {
        format!("-{:02}", -value)
    } else {
        format!("{value:03}")
    };

    let mut corner = corner;
    for digit in text.chars() {
        paint_digit(ui, corner, digit);
        corner.x += DIGIT.x;
    }
}

/// Draws a digit or minus sign with seven segments.
fn paint_digit(ui: &mut Ui, corner: Pos2, digit: char) {
    // Top, right above and below, bottom, left below and above, middle.
    let lit = match digit {
        '0' => "abcdef",
        '1' => "bc",
        '2' => "abged",
        '3' => "abgcd",
        '4' => "fgbc",
        '5' => "afgcd",
        '6' => "afgecd",
        '7' => "abc",
        '8' => "abcdefg",
        '9' => "abcdfg",
        _ => "g",
    };
    ui.fill(Rect::from_min_size(corner, DIGIT), Color::BLACK);

    let origin = corner + vec2(1.0, 1.0);
    for segment in "abcdefg".chars() {
        let color = if lit.contains(segment) {
            Color::RED
        } else {
            Color::rgb(0x40, 0x00, 0x00)
        };

        for step in [0.0, 1.0, 2.0] {
            let length = 9.0 - 2.0 * step;
            let at = |x: f32, y: f32| origin + vec2(x, y);
            match segment {
                'a' => ui.hline(at(1.0 + step, step), length, color),
                'b' => ui.vline(at(10.0 - step, 1.0 + step), length, color),
                'c' => ui.vline(at(10.0 - step, 11.0 + step), length, color),
                'd' => ui.hline(at(1.0 + step, 20.0 - step), length, color),
                'e' => ui.vline(at(step, 11.0 + step), length, color),
                'f' => ui.vline(at(step, 1.0 + step), length, color),
                _ if step == 0.0 => ui.hline(at(1.0, 10.0), length, color),
                _ => ui.hline(at(2.0, 8.0 + 2.0 * step - 1.0), 7.0, color),
            }
        }
    }
}

/// Draws one cell. `pressed` is the cell below the pointer while the button is down.
fn paint_cell(
    ui: &mut Ui,
    rect: Rect,
    cell: Cell,
    status: Status,
    index: usize,
    pressed: Option<usize>,
) {
    let lost = matches!(status, Status::Lost(_));
    let shows_mine = lost && cell.mine && cell.cover != Cover::Flag;
    let wrong_flag = lost && !cell.mine && cell.cover == Cover::Flag;
    let is_pressed = pressed == Some(index) && cell.cover != Cover::Flag;
    let is_flat = cell.cover == Cover::Open || shows_mine || wrong_flag || is_pressed;

    if is_flat {
        let background = if status == Status::Lost(index) {
            Color::RED
        } else {
            Color::FACE
        };
        ui.fill(rect, background);
        ui.hline(rect.min, rect.width(), Color::SHADOW);
        ui.vline(rect.min, rect.height(), Color::SHADOW);
    } else {
        paint_raised(ui, rect);
    }

    let center = rect.center() + if is_flat { vec2(0.5, 0.5) } else { Vec2::ZERO };
    if shows_mine || wrong_flag {
        ui.centered_image(&MINE, center);
    }

    if wrong_flag {
        paint_cross(ui, rect);
    } else if !shows_mine {
        paint_mark(ui, center, cell);
    }
}

/// Draws the face of a closed cell.
fn paint_raised(ui: &mut Ui, rect: Rect) {
    ui.bevel(rect, 2, false);
    ui.hline(rect.min + vec2(1.0, 1.0), rect.width() - 3.0, Color::WHITE);
    ui.vline(rect.min + vec2(1.0, 1.0), rect.height() - 3.0, Color::WHITE);
}

/// Draws the red cross over a flag that was wrong.
fn paint_cross(ui: &mut Ui, rect: Rect) {
    for step in (0..13u8).map(f32::from) {
        ui.hline(rect.min + vec2(1.0 + step, 2.0 + step), 2.0, Color::RED);
        ui.hline(rect.min + vec2(13.0 - step, 2.0 + step), 2.0, Color::RED);
    }
}

/// Draws a flag, question mark or number.
fn paint_mark(ui: &mut Ui, center: Pos2, cell: Cell) {
    let (text, color) = match cell.cover {
        Cover::Flag => {
            ui.centered_image(&FLAG, center);
            return;
        }
        Cover::Question => ("?".to_owned(), Color::BLACK),
        Cover::Open if cell.around > 0 => {
            let color = NUMBERS[usize::from(cell.around) - 1];
            (cell.around.to_string(), Color::PALETTE[color])
        }
        Cover::Open | Cover::Closed => return,
    };

    ui.text(center, Align2::CENTER_CENTER, &text, color);
}

impl Application for Minesweeper {
    fn title(&self) -> String {
        "Minesweeper".into()
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        Layout::fixed(Border::Fixed, client_size(self.level))
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.fill(ui.client(), Color::FACE);

        let (body, mut action) = ui.menu_bar(&self.menus());
        if ui.pressed(Modifiers::NONE, Key::Function(2)) {
            action = Some(Action::New);
        }

        let origin = body.min + vec2(MARGIN, MARGIN);
        let size = vec2(cells(self.field.columns), cells(self.field.rows));
        let panel = Rect::from_min_size(origin, vec2(size.x, PANEL));
        self.show_panel(ui, panel);
        let field = Rect::from_min_size(panel.left_bottom() + vec2(0.0, MARGIN), size);
        self.show_field(ui, field);

        if let Some(action) = action {
            self.run(action, ui);
        }

        if matches!(self.clock, Clock::Running(_)) {
            ui.repaint_after(0.1);
        }
    }

    fn on_reply(&mut self, reply: Reply, system: &mut System) {
        let Some(seconds) = self.record.take() else {
            return;
        };
        let Reply::Text { text, .. } = reply else {
            return;
        };

        let saved = Scores::load(system).and_then(|mut scores| {
            let name = text.trim().to_owned();
            scores.set(self.level, Score { seconds, name });
            scores.save(system)
        });

        match saved {
            Ok(()) => show_best_times(system),
            Err(problem) => report(problem, system),
        }
    }
}
