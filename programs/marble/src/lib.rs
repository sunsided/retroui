//! Marble.
//!
//! A marble rolls down a winding road in the sky, faster and faster. The player steers it and lets
//! it jump over the holes. The game ends when the marble falls.
#![forbid(unsafe_code)]

mod ball;
mod view;
mod world;

use retroui_app::{
    Align2, Application, Area, Border, Color, Entry, Image, Key, Layout, MENU_HEIGHT, Menu,
    Modifiers, Pos2, Random, Rect, Role, System, Ui, Vec2, dialogs::MessageBox, pos2, vec2,
};

use view::{HEIGHT, WIDTH};
use world::{STEP, World};

/// The icon of the program.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// The file with the best score.
const FILE: &str = "winmarb.ini";
/// The longest time between two frames that counts. After a longer one, the game goes on from where
/// the player has seen it.
const MAX_FRAME: f64 = 0.1;

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Start over.
    New,
    /// Close the window.
    Exit,
    /// Explain the controls.
    Controls,
    /// Show the version.
    About,
}

/// What the player does in one frame.
#[derive(Clone, Copy, Default)]
struct Input {
    /// -1 to steer left, 1 to steer right, 0 to go straight on.
    steer: f32,
    /// Whether the player wants to start or jump.
    jump: bool,
}

/// The game program.
pub struct Marble {
    /// The road and the marble.
    world: World,
    /// Whether the marble rolls. It waits at the start until the player begins.
    is_rolling: bool,
    /// The time of the last frame. `None` while the game rests.
    last: Option<f64>,
    /// Seconds that have passed since the last step.
    rest: f64,
    /// The best score of all games.
    best: u32,
    /// Makes the roads.
    random: Random,
}

impl Marble {
    /// A new game. The road depends on `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut random = Random::new(seed);

        Self {
            world: World::new(Random::new(random.bits())),
            is_rolling: false,
            last: None,
            rest: 0.0,
            best: 0,
            random,
        }
    }

    /// The whole rows that the marble has rolled.
    #[must_use]
    pub fn score(&self) -> u32 {
        self.world.score()
    }

    /// Height of the marble above the road. It is negative while the marble falls.
    #[must_use]
    pub const fn height(&self) -> f32 {
        self.world.height
    }

    /// Whether the marble has fallen, so that the game is over.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.world.is_over()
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
                    Entry::new("&Controls...", Action::Controls),
                    Entry::separator(),
                    Entry::new("&About Marble...", Action::About),
                ],
            },
        ]
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, system: &mut System) {
        match action {
            Action::New => self.new_road(false),
            Action::Exit => system.close(),
            Action::Controls => {
                let lines = [
                    "Left and right arrow: steer".into(),
                    "Space or arrow up: jump over the holes".into(),
                    "With the mouse or a finger: hold at a side to steer, press in the middle to jump."
                        .into(),
                    "Every row is one point. The marble gets faster as it rolls.".into(),
                ];
                system.open(MessageBox::inform("Controls", &lines));
            }
            Action::About => system.about("Marble"),
        }
    }

    /// Reads the keys and the pointer. Before the start and after a fall, a press anywhere counts.
    fn read_input(&self, ui: &mut Ui, field: Rect) -> Input {
        // A click would come too late, as it only counts when the button goes up.
        let pressed = ui.pressed_at(field).filter(|_| ui.pointer().pressed);
        let area = ui.area(Area::new("field", field, Role::Canvas, "Road"));
        if !ui.is_active() {
            return Input::default();
        }

        let pointer = ui.pointer();
        let held = pointer.position.filter(|_| pointer.held && area.hovered);
        let quarter = field.width() / 4.0;
        let at_left = held.is_some_and(|place| place.x < field.left() + quarter);
        let at_right = held.is_some_and(|place| place.x > field.right() - quarter);
        let left = ui.held(Key::ArrowLeft) || at_left;
        let right = ui.held(Key::ArrowRight) || at_right;
        let in_middle = pressed.is_some_and(|place| (place.x - field.center().x).abs() <= quarter);
        let begins = pressed.is_some() && (!self.is_rolling || self.world.is_over());
        let jump = ui.pressed(Modifiers::NONE, Key::Space)
            || ui.pressed(Modifiers::NONE, Key::ArrowUp)
            || in_middle;

        Input {
            steer: f32::from(i8::from(right) - i8::from(left)),
            jump: jump || begins,
        }
    }

    /// Makes a new road with the marble at its start. `rolls` lets it roll at once.
    fn new_road(&mut self, rolls: bool) {
        self.world = World::new(Random::new(self.random.bits()));
        self.is_rolling = rolls;
    }

    /// Starts the game, lets the marble jump, or starts again after a fall.
    fn act(&mut self, input: Input) {
        if !input.jump {
            return;
        }

        if self.world.is_over() {
            self.new_road(true);
        } else if self.is_rolling {
            self.world.jump();
        } else {
            self.is_rolling = true;
        }
    }

    /// Lets the time pass since the last frame. The game rests while another window is active.
    fn advance(&mut self, ui: &mut Ui, steer: f32) {
        let last = self.last.take();
        if !ui.is_active() || !self.is_rolling || self.world.is_over() {
            return;
        }

        let now = ui.now();
        self.last = Some(now);
        self.rest += last.map_or(0.0, |last| (now - last).min(MAX_FRAME));
        while self.rest >= f64::from(STEP) {
            self.rest -= f64::from(STEP);
            if self.world.step(steer) {
                self.finish(ui);
                break;
            }
        }

        ui.repaint_after(0.0);
    }

    /// Keeps the result if it is the best one. Only a problem with the file opens a window, so
    /// the player can roll again at once.
    fn finish(&mut self, system: &mut System) {
        let score = self.world.score();
        if score <= self.best {
            return;
        }

        self.best = score;
        if let Err(problem) = system.write_file(FILE, &format!("best={score}\n")) {
            system.open(MessageBox::inform("Marble", &[problem]));
        }
    }

    /// Draws the score, and what the player has to do.
    fn paint_status(&self, ui: &mut Ui, field: Rect) {
        let score = format!("Rows: {}     Best: {}", self.world.score(), self.best);
        outlined(
            ui,
            field.min + vec2(8.0, 6.0),
            Align2::LEFT_TOP,
            1.0,
            &score,
        );

        let hint = if self.world.is_over() {
            "Fallen! Space or click: again"
        } else if !self.is_rolling {
            "Press Space or click to roll."
        } else {
            return;
        };
        let place = field.center_top() + vec2(0.0, 40.0);
        outlined(ui, place, Align2::CENTER_CENTER, 2.0, hint);
    }
}

/// Draws a text that can be read on any background.
fn outlined(ui: &mut Ui, place: Pos2, align: Align2, scale: f32, text: &str) {
    for way in [
        vec2(-1.0, 0.0),
        vec2(1.0, 0.0),
        vec2(0.0, -1.0),
        vec2(0.0, 1.0),
    ] {
        ui.scaled_text(place + scale * way, align, scale, text, Color::BLACK);
    }
    ui.scaled_text(place, align, scale, text, Color::WHITE);
}

/// Size of the field in the window.
fn field_size() -> Vec2 {
    vec2(WIDTH.into(), HEIGHT.into())
}

impl Application for Marble {
    fn title(&self) -> String {
        "Marble".into()
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        Layout::fixed(Border::Fixed, field_size() + vec2(0.0, MENU_HEIGHT + 1.0))
    }

    fn on_start(&mut self, system: &mut System) {
        match system.read_file(FILE) {
            Ok(text) => {
                let text = text.unwrap_or_default();
                let best = text.trim().strip_prefix("best=");
                self.best = best.and_then(|best| best.parse().ok()).unwrap_or(0);
            }
            Err(problem) => system.open(MessageBox::inform("Marble", &[problem])),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        let (client, action) = ui.menu_bar(&Self::menus());
        let new = ui
            .pressed(Modifiers::NONE, Key::Function(2))
            .then_some(Action::New);
        if let Some(action) = action.or(new) {
            self.run(action, ui);
        }

        let field = Rect::from_min_size(pos2(client.left(), client.top()), field_size());
        let input = self.read_input(ui, field);
        self.act(input);
        self.advance(ui, input.steer);

        ui.clip(Some(field));
        view::paint(ui, field, &self.world);
        self.paint_status(ui, field);
        ui.clip(None);

        let status = format!("Rows: {}, best: {}", self.world.score(), self.best);
        ui.area(Area::new(
            "status",
            Rect::from_min_size(field.min, Vec2::ZERO),
            Role::Label,
            &status,
        ));
    }
}
