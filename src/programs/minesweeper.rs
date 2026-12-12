//! Minesweeper.
//!
//! The left button opens cells, the right button or a long touch marks them. Pressing an open
//! number opens everything around it once enough flags are set.

mod field;
mod scores;

use eframe::egui::{
    Align2, Color32, Key, Modifiers, Painter, PointerButton, Pos2, Rect, Sense, Ui, Vec2,
    WidgetInfo, accesskit::Role, pos2, vec2,
};

use field::{Cell, Cover, Field, Level, Status};
use scores::{MAX_SECONDS, Score, Scores};

use super::{MessageBox, Prompt};
use crate::{
    icons::Icon,
    menu::{self, Entry, Menu},
    program::{Border, Command, Layout, Program, Reply, Shell},
    random::Random,
    sprite, theme,
};

/// Edge length of a cell.
const CELL: f32 = 16.0;
/// Space around the two panels.
const MARGIN: f32 = 9.0;
/// Height of the upper panel with the counters.
const PANEL: f32 = 33.0;
/// Size of one digit of a counter.
const DIGIT: Vec2 = vec2(13.0, 23.0);
/// Colours of the numbers from 1 to 8.
const NUMBERS: [usize; 8] = [12, 2, 9, 4, 1, 6, 0, 8];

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
#[derive(Clone, Copy)]
enum Clock {
    /// Nothing was opened yet.
    Waiting,
    /// Runs since this time of [`egui`](eframe::egui), in seconds.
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
    level: Level,
    /// The field.
    field: Field,
    /// The time.
    clock: Clock,
    /// Whether marking goes from flags to question marks.
    marks: bool,
    /// Whether the left button went down on the field.
    pressing: bool,
    /// The time that waits for the name of the player.
    record: Option<u16>,
    /// Lays the mines.
    random: Random,
}

impl Default for Minesweeper {
    fn default() -> Self {
        Self {
            level: Level::Beginner,
            field: Field::new(Level::Beginner),
            clock: Clock::Waiting,
            marks: true,
            pressing: false,
            record: None,
            random: Random::from_clock(),
        }
    }
}

/// Size of the client area for a level.
fn client_size(level: Level) -> Vec2 {
    let (columns, rows, _) = level.size();

    vec2(
        cells(columns) + 2.0 * MARGIN,
        menu::HEIGHT + 1.0 + PANEL + cells(rows) + 3.0 * MARGIN,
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
    fn run(&mut self, action: Action, shell: &mut Shell) {
        match action {
            Action::New => self.restart(),
            Action::Level(level) => {
                self.level = level;
                self.restart();
                shell.send(Command::Resize(shell.window, client_size(level)));
            }
            Action::ToggleMarks => self.marks = !self.marks,
            Action::BestTimes => show_best_times(shell),
            Action::Exit => shell.send(Command::Dismiss(shell.window)),
            Action::About => shell.ask(MessageBox::about("Minesweeper")),
        }
    }

    /// Starts or stops the clock after a cell was opened, and checks for a record.
    fn update_clock(&mut self, now: f64, shell: &mut Shell) {
        match (self.field.status, self.clock) {
            (Status::Playing, Clock::Waiting) => self.clock = Clock::Running(now),
            (Status::Won | Status::Lost(_), Clock::Waiting | Clock::Running(_)) => {
                // Even the luckiest game takes a second.
                let seconds = self.clock.seconds(now).max(1);
                self.clock = Clock::Stopped(seconds);

                if self.field.status == Status::Won {
                    self.check_record(seconds, shell);
                }
            }
            _ => {}
        }
    }

    /// Asks for the name of the player if the time beats the best one.
    fn check_record(&mut self, seconds: u16, shell: &mut Shell) {
        match Scores::load() {
            Ok(scores) if seconds < scores.best(self.level).seconds => {
                self.record = Some(seconds);
                let message = format!("Fastest time for {}! Your name:", self.level.name());
                shell.ask(Prompt::new("Minesweeper", message, "Anonymous"));
            }
            Ok(_) => {}
            Err(problem) => report(problem, shell),
        }
    }

    /// Draws the upper panel and restarts when the face is clicked.
    fn show_panel(&mut self, ui: &Ui, rect: Rect) {
        let painter = ui.painter();
        let now = ui.input(|input| input.time);
        sunken_frame(painter, rect, 2.0);

        let mines = self.field.mines_left();
        paint_counter(painter, rect.min + vec2(5.0, 5.0), mines);
        let time = i32::from(self.clock.seconds(now));
        let right = pos2(rect.right() - 5.0 - 3.0 * DIGIT.x, rect.top() + 5.0);
        paint_counter(painter, right, time);

        let corner = (rect.center() - vec2(12.0, 12.0)).round();
        let button = Rect::from_min_size(corner, vec2(24.0, 24.0));
        let response = ui.interact(button, ui.scope_id().with("face"), Sense::CLICK);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "New game"));

        let pressed = response.is_pointer_button_down_on() && response.contains_pointer();
        theme::fill(painter, button, theme::SHADOW);
        theme::bevel(painter, button.shrink(1.0), 2, pressed);

        let (name, face) = match self.field.status {
            Status::Won => (
                "face-cool",
                include_str!("../../assets/sprites/face_cool.txt"),
            ),
            Status::Lost(_) => (
                "face-dead",
                include_str!("../../assets/sprites/face_dead.txt"),
            ),
            _ if self.pressing => (
                "face-ooh",
                include_str!("../../assets/sprites/face_ooh.txt"),
            ),
            _ => (
                "face-smile",
                include_str!("../../assets/sprites/face_smile.txt"),
            ),
        };
        let offset = if pressed { 1.0 } else { 0.0 };
        sprite::paint_centered(painter, name, face, button.center() + Vec2::splat(offset));

        if response.clicked() {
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
    fn show_field(&mut self, ui: &Ui, rect: Rect, shell: &mut Shell) {
        sunken_frame(ui.painter(), rect, 3.0);

        let response = ui.interact(rect, ui.scope_id().with("field"), Sense::CLICK);
        response.widget_info(|| WidgetInfo::labeled(Role::Grid, true, "Mine field"));

        let pointer = ui.input(|input| input.pointer.interact_pos());
        let cell = pointer.and_then(|position| self.cell_at(rect, position));

        if response.secondary_clicked() {
            // A long touch also counts as this, and must not open the cell when it ends.
            self.pressing = false;
            if let Some(cell) = cell {
                self.field.mark(cell, self.marks);
            }
        }

        let (pressed, released) = ui.input(|input| {
            (
                input.pointer.button_pressed(PointerButton::Primary),
                input.pointer.button_released(PointerButton::Primary),
            )
        });

        if pressed && self.field.is_running() && response.is_pointer_button_down_on() {
            self.pressing = true;
        }

        if released
            && std::mem::take(&mut self.pressing)
            && let Some(cell) = cell
        {
            self.field.open(cell, &mut self.random);
            self.update_clock(ui.input(|input| input.time), shell);
            ui.ctx().request_repaint();
        }

        let pressed = cell.filter(|_| self.pressing);
        for (index, cell) in self.field.cells.iter().enumerate() {
            let (column, row) = (index % self.field.columns, index / self.field.columns);
            let corner = rect.min + vec2(cells(column), cells(row));
            let place = Rect::from_min_size(corner, Vec2::splat(CELL));
            paint_cell(
                ui.painter(),
                place,
                *cell,
                self.field.status,
                index,
                pressed,
            );
        }
    }
}

/// Shows the best times of all levels.
fn show_best_times(shell: &mut Shell) {
    match Scores::load() {
        Ok(scores) => {
            let lines = Level::ALL.into_iter().map(|level| {
                let Score { seconds, name } = scores.best(level);
                format!("{}: {seconds} seconds, {name}", level.name())
            });
            let lines: Vec<_> = lines.collect();
            shell.ask(MessageBox::inform("Best Times", &lines));
        }
        Err(problem) => report(problem, shell),
    }
}

/// Tells that the best times cannot be read or written.
fn report(problem: String, shell: &mut Shell) {
    shell.ask(MessageBox::inform(
        "Minesweeper",
        &["The best times are not available.".into(), problem],
    ));
}

/// Draws the border of a panel that lies `depth` pixels deeper than its surroundings.
fn sunken_frame(painter: &Painter, rect: Rect, depth: f32) {
    let outer = rect.expand(depth);
    theme::fill(painter, outer, theme::WHITE);
    theme::fill(
        painter,
        outer.with_max_x(rect.right()).with_max_y(rect.bottom()),
        theme::SHADOW,
    );
    theme::fill(painter, rect, theme::FACE);
}

/// Draws a number with three digits, like on a display of light-emitting diodes.
fn paint_counter(painter: &Painter, corner: Pos2, value: i32) {
    let value = value.clamp(-99, 999);
    let text = if value < 0 {
        format!("-{:02}", -value)
    } else {
        format!("{value:03}")
    };

    let mut corner = corner;
    for digit in text.chars() {
        paint_digit(painter, corner, digit);
        corner.x += DIGIT.x;
    }
}

/// Draws a digit or minus sign with seven segments.
fn paint_digit(painter: &Painter, corner: Pos2, digit: char) {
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
    theme::fill(painter, Rect::from_min_size(corner, DIGIT), theme::BLACK);

    let origin = corner + vec2(1.0, 1.0);
    for segment in "abcdefg".chars() {
        let color = if lit.contains(segment) {
            theme::RED
        } else {
            Color32::from_rgb(0x40, 0x00, 0x00)
        };

        for step in [0.0, 1.0, 2.0] {
            let length = 9.0 - 2.0 * step;
            let at = |x: f32, y: f32| origin + vec2(x, y);
            match segment {
                'a' => theme::hline(painter, at(1.0 + step, step), length, color),
                'b' => theme::vline(painter, at(10.0 - step, 1.0 + step), length, color),
                'c' => theme::vline(painter, at(10.0 - step, 11.0 + step), length, color),
                'd' => theme::hline(painter, at(1.0 + step, 20.0 - step), length, color),
                'e' => theme::vline(painter, at(step, 11.0 + step), length, color),
                'f' => theme::vline(painter, at(step, 1.0 + step), length, color),
                _ if step == 0.0 => theme::hline(painter, at(1.0, 10.0), length, color),
                _ => theme::hline(painter, at(2.0, 8.0 + 2.0 * step - 1.0), 7.0, color),
            }
        }
    }
}

/// Draws one cell. `pressed` is the cell below the pointer while the button is down.
fn paint_cell(
    painter: &Painter,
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
            theme::RED
        } else {
            theme::FACE
        };
        theme::fill(painter, rect, background);
        theme::hline(painter, rect.min, rect.width(), theme::SHADOW);
        theme::vline(painter, rect.min, rect.height(), theme::SHADOW);
    } else {
        paint_raised(painter, rect);
    }

    let center = rect.center() + if is_flat { vec2(0.5, 0.5) } else { Vec2::ZERO };
    if shows_mine || wrong_flag {
        let mine = include_str!("../../assets/sprites/mine.txt");
        sprite::paint_centered(painter, "mine", mine, center);
    }

    if wrong_flag {
        paint_cross(painter, rect);
    } else if !shows_mine {
        paint_mark(painter, center, cell);
    }
}

/// Draws the face of a closed cell.
fn paint_raised(painter: &Painter, rect: Rect) {
    theme::bevel(painter, rect, 2, false);
    theme::hline(
        painter,
        rect.min + vec2(1.0, 1.0),
        rect.width() - 3.0,
        theme::WHITE,
    );
    theme::vline(
        painter,
        rect.min + vec2(1.0, 1.0),
        rect.height() - 3.0,
        theme::WHITE,
    );
}

/// Draws the red cross over a flag that was wrong.
fn paint_cross(painter: &Painter, rect: Rect) {
    for step in (0..13u8).map(f32::from) {
        theme::hline(
            painter,
            rect.min + vec2(1.0 + step, 2.0 + step),
            2.0,
            theme::RED,
        );
        theme::hline(
            painter,
            rect.min + vec2(13.0 - step, 2.0 + step),
            2.0,
            theme::RED,
        );
    }
}

/// Draws a flag, question mark or number.
fn paint_mark(painter: &Painter, center: Pos2, cell: Cell) {
    let (text, color) = match cell.cover {
        Cover::Flag => {
            let flag = include_str!("../../assets/sprites/flag.txt");
            sprite::paint_centered(painter, "flag", flag, center);
            return;
        }
        Cover::Question => ("?".to_owned(), theme::BLACK),
        Cover::Open if cell.around > 0 => {
            let color = NUMBERS[usize::from(cell.around) - 1];
            (cell.around.to_string(), sprite::PALETTE[color])
        }
        Cover::Open | Cover::Closed => return,
    };

    painter.text(
        center,
        Align2::CENTER_CENTER,
        text,
        theme::system_font(),
        color,
    );
}

impl Program for Minesweeper {
    fn title(&self) -> String {
        "Minesweeper".into()
    }

    fn icon(&self) -> Icon {
        Icon::Minesweeper
    }

    fn layout(&self) -> Layout {
        Layout::fixed(Border::Fixed, client_size(self.level))
    }

    fn ui(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let client = ui.max_rect();
        let bar = client.with_max_y(client.top() + menu::HEIGHT);
        theme::fill(ui.painter(), client, theme::FACE);

        let mut action = menu::bar(ui, bar, &self.menus(), shell.active);
        if shell.active && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F2)) {
            action = Some(Action::New);
        }

        let origin = pos2(client.left() + MARGIN, bar.bottom() + 1.0 + MARGIN);
        let size = vec2(cells(self.field.columns), cells(self.field.rows));
        let panel = Rect::from_min_size(origin, vec2(size.x, PANEL));
        self.show_panel(ui, panel);
        let field = Rect::from_min_size(panel.left_bottom() + vec2(0.0, MARGIN), size);
        self.show_field(ui, field, shell);

        if let Some(action) = action {
            self.run(action, shell);
        }

        if matches!(self.clock, Clock::Running(_)) {
            let soon = std::time::Duration::from_millis(100);
            ui.ctx().request_repaint_after(soon);
        }
    }

    fn on_reply(&mut self, reply: Reply, shell: &mut Shell) {
        let Some(seconds) = self.record.take() else {
            return;
        };
        let Reply::Text { text, .. } = reply else {
            return;
        };

        let saved = Scores::load().and_then(|mut scores| {
            let name = text.trim().to_owned();
            scores.set(self.level, Score { seconds, name });
            scores.save()
        });

        match saved {
            Ok(()) => show_best_times(shell),
            Err(problem) => report(problem, shell),
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Event;
    use egui_kittest::Harness;

    use super::*;
    use crate::tests;

    /// The left button opens, the right one marks, and F2 starts over.
    #[test]
    fn plays_by_pointer() {
        let mut harness = tests::program(Minesweeper::default());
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
    fn click_cell(harness: &mut Harness<Minesweeper>, index: usize, button: PointerButton) {
        let columns = harness.state().field.columns;
        let corner = vec2(super::cells(index % columns), super::cells(index / columns));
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
    fn closed(harness: &Harness<Minesweeper>, mine: bool) -> Option<usize> {
        let mut cells = harness.state().field.cells.iter();

        cells.position(|cell| cell.mine == mine && cell.cover == Cover::Closed)
    }

    /// After a lost game, a safe cell that was flagged and questioned first still counts for
    /// the win once it is opened.
    #[test]
    fn wins_after_marking_a_safe_cell() {
        let (left, right) = (PointerButton::Primary, PointerButton::Secondary);
        let mut harness = tests::program(Minesweeper::default());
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
            let mut harness = tests::program(Minesweeper {
                level,
                field: Field::new(level),
                ..Minesweeper::default()
            });
            let field = tests::find(&harness, "Mine field");
            harness.state_mut().field.status = Status::Lost(0);
            tests::press(&mut harness, Modifiers::NONE, Key::F2);

            for index in 0..harness.state().field.cells.len() {
                let Field {
                    columns, ref cells, ..
                } = harness.state().field;
                let is_done = cells[index].mine || cells[index].cover == Cover::Open;
                if is_done && harness.state().field.status != Status::Ready {
                    continue;
                }

                let corner = vec2(super::cells(index % columns), super::cells(index / columns));
                let place = field.min + corner + vec2(8.0, 8.0);
                tests::button(&mut harness, place, true);
                tests::button(&mut harness, place, false);
                assert_eq!(harness.state().field.cells[index].cover, Cover::Open);
            }

            assert_eq!(harness.state().field.status, Status::Won, "{level:?}");
            assert_eq!(harness.state().field.mines_left(), 0);
        }
    }
}
