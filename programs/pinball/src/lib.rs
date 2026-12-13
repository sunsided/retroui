//! Pinball.
//!
//! The player keeps a ball on a sloping table with two flippers, and hits what gives points.
#![forbid(unsafe_code)]

mod picture;
mod table;
mod world;

use retroui_app::{
    Align2, Application, Area, Border, Color, Entry, Image, Key, Layout, MENU_HEIGHT, Menu,
    Modifiers, Random, Rect, Role, Sense, System, Ui, Vec2, dialogs::MessageBox, pos2, vec2,
};

use world::{BALLS, Controls, Notice, STEP, World};

/// The icon of the program.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// The file with the best score.
const FILE: &str = "winball.ini";
/// Space around everything.
const MARGIN: f32 = 4.0;
/// Height of the display with the score.
const DISPLAY: f32 = 48.0;
/// The longest time between two frames that counts, in seconds. After a longer one, the game goes on
/// from where the player has seen it.
const MAX_FRAME: f64 = 0.1;

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Start over.
    New,
    /// Stop the ball, or let it go on.
    Pause,
    /// Close the window.
    Exit,
    /// Explain the controls.
    Controls,
    /// Show the version.
    About,
}

/// The game program.
pub struct Pinball {
    /// The table with the ball.
    world: World,
    /// The best score of all games.
    best: usize,
    /// Whether the player has stopped the ball.
    is_paused: bool,
    /// The time of the last frame. `None` while the game rests.
    last: Option<f64>,
    /// Seconds that have passed since the last step of the ball.
    rest: f64,
    /// Starts the games.
    random: Random,
}

impl Pinball {
    /// A new game, which depends on `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut random = Random::new(seed);

        Self {
            world: World::new(Random::new(random.bits())),
            best: 0,
            is_paused: false,
            last: None,
            rest: 0.0,
            random,
        }
    }

    /// Whether the ball waits for the plunger.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.world.is_ready()
    }

    /// Which flippers are raised completely, the left one first.
    #[must_use]
    pub fn raised(&self) -> [bool; 2] {
        self.world.flippers().map(|raised| raised >= 1.0)
    }

    /// How far the ball is above the lower end of the table, in pixels.
    #[must_use]
    pub fn height(&self) -> f32 {
        table::SIZE.y - self.world.ball().y
    }

    /// The menu bar.
    fn menus(&self) -> [Menu<Action>; 2] {
        [
            Menu {
                title: "&Game",
                entries: vec![
                    Entry::new("&New", Action::New).shortcut("F2"),
                    Entry::new("&Pause", Action::Pause)
                        .shortcut("F3")
                        .checked(self.is_paused),
                    Entry::separator(),
                    Entry::new("E&xit", Action::Exit),
                ],
            },
            Menu {
                title: "&Help",
                entries: vec![
                    Entry::new("&Controls...", Action::Controls),
                    Entry::separator(),
                    Entry::new("&About Pinball...", Action::About),
                ],
            },
        ]
    }

    /// The menu action of a shortcut that was just pressed.
    fn shortcut(ui: &mut Ui) -> Option<Action> {
        [
            (Key::Function(2), Action::New),
            (Key::Function(3), Action::Pause),
        ]
        .into_iter()
        .find_map(|(key, action)| ui.pressed(Modifiers::NONE, key).then_some(action))
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, system: &mut System) {
        match action {
            Action::New => {
                self.world = World::new(Random::new(self.random.bits()));
                self.is_paused = false;
            }
            Action::Pause => self.is_paused = !self.is_paused,
            Action::Exit => system.close(),
            Action::Controls => {
                let lines = [
                    "Hold Space or the arrow down and let go: launch the ball".into(),
                    "Arrows left and right, or Z and M: flippers".into(),
                    "You can also hold the button on the left or right half of the table.".into(),
                    "All three lights at the top raise the multiplier.".into(),
                    "All six targets at the sides give an extra ball.".into(),
                ];
                system.open(MessageBox::inform("Controls", &lines));
            }
            Action::About => system.about("Pinball"),
        }
    }

    /// What the player holds down. The pointer launches the ball first, and then moves the flipper on
    /// its side.
    fn controls(&self, ui: &mut Ui, field: Rect) -> Controls {
        ui.area(Area::new("table", field, Role::Canvas, "Table"));
        let pointer = ui.pointer();
        let origin = pointer.origin.filter(|_| pointer.held && ui.is_active());
        let touched = origin.filter(|origin| field.contains(*origin));

        let is_ready = self.world.is_ready();
        let is_left = touched.is_some_and(|origin| origin.x < field.center().x);
        let mut is_held = |keys: [Key; 2]| keys.into_iter().any(|key| ui.held(key));

        Controls {
            flippers: [
                is_held([Key::ArrowLeft, Key::Char('Z')])
                    || touched.is_some() && !is_ready && is_left,
                is_held([Key::ArrowRight, Key::Char('M')])
                    || touched.is_some() && !is_ready && !is_left,
            ],
            plunger: is_held([Key::Space, Key::ArrowDown]) || touched.is_some() && is_ready,
        }
    }

    /// Lets the time pass since the last frame. The game rests while another window is active.
    fn advance(&mut self, ui: &mut Ui, controls: Controls) {
        let last = self.last.take();
        if !ui.is_active() || self.is_paused || self.world.is_over() {
            return;
        }
        let now = ui.now();
        self.last = Some(now);
        self.rest += last.map_or(0.0, |last| (now - last).min(MAX_FRAME));

        while self.rest >= f64::from(STEP) {
            self.rest -= f64::from(STEP);
            if self.world.step(controls) == Some(Notice::Over) {
                self.finish(ui);
            }
        }

        ui.repaint_after(0.0);
    }

    /// Tells the score after the last ball, and keeps the best one.
    fn finish(&mut self, system: &mut System) {
        let score = self.world.score();
        let mut lines = vec![format!("You have {} points.", grouped(score))];

        if score > self.best {
            self.best = score;
            lines.push("That is the best score so far!".into());
            lines.extend(system.write_file(FILE, &format!("best={score}\n")).err());
        }

        system.open(MessageBox::inform("Pinball", &lines));
    }

    /// What the display says below the score.
    fn news(&self) -> String {
        let world = &self.world;

        if world.is_over() {
            return "Press F2 to play again.".into();
        }
        if self.is_paused {
            return "Press F3 to go on.".into();
        }
        if world.is_ready() && world.score() == 0 {
            return "Hold Space, then let go.".into();
        }

        let extra = if world.has_extra() { " + extra" } else { "" };
        format!("Ball {} of {BALLS}{extra}", world.number())
    }

    /// Draws the display at the top.
    fn paint_display(&self, ui: &mut Ui, rect: Rect) {
        let score = grouped(self.world.score());
        let news = self.news();
        let best = format!("Best: {}", grouped(self.best.max(self.world.score())));
        let label = format!("Score: {score}. {news} {best}");

        ui.fill(rect, Color::BLACK);
        ui.area(Area::new("display", rect, Role::Label, &label).sense(Sense::Nothing));

        let upper = rect.top() + 16.0;
        let lower = rect.bottom() - 10.0;
        let (left, right) = (rect.left() + 8.0, rect.right() - 8.0);
        let multiplier = format!("x{}", self.world.multiplier());
        let mut text = |x, y, align, scale, text: &str, color| {
            ui.scaled_text(pos2(x, y), align, scale, text, color);
        };
        text(
            left,
            upper,
            Align2::LEFT_CENTER,
            2.0,
            &multiplier,
            Color::PALETTE[11],
        );
        text(right, upper, Align2::RIGHT_CENTER, 2.0, &score, Color::RED);
        text(left, lower, Align2::LEFT_CENTER, 1.0, &news, Color::WHITE);
        text(right, lower, Align2::RIGHT_CENTER, 1.0, &best, Color::WHITE);
    }
}

/// A number with a comma after each group of three digits.
fn grouped(number: usize) -> String {
    let digits = number.to_string();
    let mut text = String::new();

    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }

    text
}

impl Application for Pinball {
    fn title(&self) -> String {
        "Pinball".into()
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        let space = vec2(2.0 * MARGIN, MENU_HEIGHT + 1.0 + 3.0 * MARGIN + DISPLAY);

        Layout::fixed(Border::Fixed, table::SIZE + space)
    }

    fn on_start(&mut self, system: &mut System) {
        match system.read_file(FILE) {
            Ok(text) => {
                let text = text.unwrap_or_default();
                let best = text.trim().strip_prefix("best=");
                self.best = best.and_then(|best| best.parse().ok()).unwrap_or(0);
            }
            Err(problem) => system.open(MessageBox::inform("Pinball", &[problem])),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        let (client, action) = ui.menu_bar(&self.menus());
        ui.fill(client, Color::FACE);

        if let Some(action) = action.or_else(|| Self::shortcut(ui)) {
            self.run(action, ui);
        }

        let corner = client.min + Vec2::splat(MARGIN);
        let display = Rect::from_min_size(corner, vec2(table::SIZE.x, DISPLAY));
        let field = Rect::from_min_size(pos2(corner.x, display.bottom() + MARGIN), table::SIZE);

        let controls = self.controls(ui, field);
        self.advance(ui, controls);
        self.paint_display(ui, display);
        ui.clip(Some(field));
        picture::paint(ui, field.min, &self.world);
        ui.clip(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Large numbers are easy to read.
    #[test]
    fn numbers_have_groups() {
        for (number, text) in [
            (0, "0"),
            (999, "999"),
            (1000, "1,000"),
            (1_234_567, "1,234,567"),
        ] {
            assert_eq!(grouped(number), text);
        }
    }
}
