//! Grouse.
//!
//! Birds fly over a moor, and the player has 90 seconds to hit as many as possible. Those that are far
//! away are small and worth the most.
#![forbid(unsafe_code)]

mod bird;
mod canvas;
mod noise;
mod scene;
mod world;

use retroui_app::{
    Align2, Application, Area, Border, Color, Cursor, Entry, Image, Key, Layout, MENU_HEIGHT, Menu,
    Modifiers, Pos2, Random, Rect, Role, System, Ui, Vec2, dialogs::MessageBox, pos2, vec2,
};

use noise::Noises;
use scene::Scene;
use world::{Depth, HEIGHT, SECONDS, SHELLS, Shot, WIDTH, World};

/// The icon of the program.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// The file with the best score.
const FILE: &str = "wingrous.ini";
/// Seconds between two steps of the birds.
const STEP: f64 = 1.0 / 60.0;
/// The longest time between two frames that counts. After a longer one, the game goes on from where
/// the player has seen it.
const MAX_FRAME: f64 = 0.1;
/// How close to the side of the window the pointer moves the view.
const EDGE: f32 = 56.0;

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Start over.
    New,
    /// Fill the gun.
    Reload,
    /// Turn the sound on or off.
    Sound,
    /// Close the window.
    Exit,
    /// Explain the controls.
    Controls,
    /// Show the version.
    About,
}

/// The game program.
pub struct Grouse {
    /// The birds and the gun.
    world: World,
    /// What is behind the birds.
    scene: Scene,
    /// What can be heard.
    noises: Noises,
    /// Whether it can be heard.
    has_sound: bool,
    /// Whether the player has begun to hunt.
    is_hunting: bool,
    /// The time of the last frame. `None` while the game rests.
    last: Option<f64>,
    /// Seconds that have passed since the last step.
    rest: f64,
    /// The best score of all games.
    best: u32,
    /// Makes the games.
    random: Random,
}

impl Grouse {
    /// A new game. The birds depend on `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut random = Random::new(seed);

        Self {
            world: World::new(Random::new(random.bits())),
            scene: Scene::new(),
            noises: Noises::new(),
            has_sound: true,
            is_hunting: false,
            last: None,
            rest: 0.0,
            best: 0,
            random,
        }
    }

    /// The points so far.
    #[must_use]
    pub const fn score(&self) -> u32 {
        self.world.score
    }

    /// How many shells are in the gun.
    #[must_use]
    pub const fn shells(&self) -> usize {
        self.world.shells
    }

    /// How many seconds are left.
    #[must_use]
    pub const fn seconds_left(&self) -> u16 {
        self.world.seconds_left()
    }

    /// Where the closest bird in the field is that still flies and nothing hides, if there is one.
    #[must_use]
    pub fn target(&self) -> Option<Pos2> {
        let field = Rect::from_min_size(Pos2::ZERO, field_size());
        let birds = self.world.birds.iter();
        let places = birds
            .filter(|bird| bird.pose() != bird::Pose::Hit)
            .map(|bird| (bird.depth, self.world.seen(bird.depth, bird.place)));
        let scroll = self.world.scroll;
        let seen = places.filter(|(depth, place)| {
            field.contains(*place) && !self.scene.hides(*depth, *place, scroll)
        });

        seen.max_by_key(|(depth, _)| depth.index())
            .map(|(_, place)| place)
    }

    /// The menu bar.
    fn menus(&self) -> [Menu<Action>; 2] {
        [
            Menu {
                title: "&Game",
                entries: vec![
                    Entry::new("&New", Action::New).shortcut("F2"),
                    Entry::new("&Reload", Action::Reload).shortcut("Space"),
                    Entry::separator(),
                    Entry::new("&Sound", Action::Sound).checked(self.has_sound),
                    Entry::separator(),
                    Entry::new("E&xit", Action::Exit),
                ],
            },
            Menu {
                title: "&Help",
                entries: vec![
                    Entry::new("&Controls...", Action::Controls),
                    Entry::separator(),
                    Entry::new("&About Grouse...", Action::About),
                ],
            },
        ]
    }

    /// The menu action of a shortcut that was just pressed.
    fn shortcut(ui: &mut Ui) -> Option<Action> {
        [
            (Key::Function(2), Action::New),
            (Key::Space, Action::Reload),
        ]
        .into_iter()
        .find_map(|(key, action)| ui.pressed(Modifiers::NONE, key).then_some(action))
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, system: &mut System) {
        match action {
            Action::New => {
                self.world = World::new(Random::new(self.random.bits()));
                self.is_hunting = false;
            }
            Action::Reload => self.reload(system),
            Action::Sound => self.has_sound = !self.has_sound,
            Action::Exit => system.close(),
            Action::Controls => {
                let lines = [
                    "Click to shoot.".into(),
                    format!("Right button, long touch or Space: reload all {SHELLS} shells"),
                    "Move the pointer to a side, or use the arrow keys, to look around.".into(),
                    "Birds are worth 25, 10 or 5 points. The small ones are worth the most.".into(),
                ];
                system.open(MessageBox::inform("Controls", &lines));
            }
            Action::About => system.about("Grouse"),
        }
    }

    /// Plays a sound if the player wants to hear it.
    fn play(&self, system: &mut System, sound: &[u8]) {
        if self.has_sound {
            system.play(noise::RATE.into(), sound);
        }
    }

    /// Fills the gun during a game.
    fn reload(&mut self, system: &mut System) {
        if self.is_hunting && !self.world.is_over() && self.world.reload() {
            self.play(system, &self.noises.reload);
        }
    }

    /// Shoots at a point of the field. The first shot only begins the game.
    fn shoot(&mut self, system: &mut System, point: Pos2) {
        if self.world.is_over() {
            return;
        }
        if !self.is_hunting {
            self.is_hunting = true;
            self.play(system, &self.noises.reload);
            return;
        }

        let sound = match self.world.shoot(point, &self.scene) {
            Shot::Empty => &self.noises.click,
            Shot::Missed => &self.noises.shot,
            Shot::Hit => &self.noises.hit,
        };
        self.play(system, sound);
    }

    /// Lets the player shoot, reload and look around. Returns the direction of the view.
    fn handle_input(&mut self, ui: &mut Ui, field: Rect) -> f32 {
        // A click would come too late, as it only counts when the button goes up.
        let pressed = ui.pressed_at(field);
        let area = Area::new("field", field, Role::Canvas, "Moor").cursor(Cursor::Crosshair);
        let interaction = ui.area(area);
        if !ui.is_active() {
            return 0.0;
        }

        if interaction.secondary_clicked {
            self.reload(ui);
        } else if let Some(point) = pressed.filter(|_| ui.pointer().pressed) {
            self.shoot(ui, (point - field.min).to_pos2());
        }

        let pointer = ui.pointer().position.filter(|_| interaction.hovered);
        let is_at = |from: f32, to: f32| pointer.is_some_and(|place| (from..to).contains(&place.x));
        let left = ui.held(Key::ArrowLeft) || is_at(field.left(), field.left() + EDGE);
        let right = ui.held(Key::ArrowRight) || is_at(field.right() - EDGE, field.right());

        f32::from(i8::from(right) - i8::from(left))
    }

    /// Lets the time pass since the last frame. The game rests while another window is active.
    fn advance(&mut self, ui: &mut Ui, direction: f32) {
        let last = self.last.take();
        if !ui.is_active() || self.world.is_over() {
            return;
        }
        let now = ui.now();
        self.last = Some(now);
        self.rest += last.map_or(0.0, |last| (now - last).min(MAX_FRAME));

        while self.rest >= STEP {
            self.rest -= STEP;
            self.world.look(direction);
            if self.world.step(self.is_hunting) {
                self.finish(ui);
                break;
            }
        }

        ui.repaint_after(0.0);
    }

    /// Tells the result, and keeps it if it is the best one.
    fn finish(&mut self, system: &mut System) {
        self.play(system, &self.noises.gong);

        let score = self.world.score;
        let mut lines = vec![
            "The time is up.".into(),
            format!("You have {score} points."),
        ];
        if score > self.best {
            self.best = score;
            lines.push("Nobody was better than that!".into());
            lines.extend(system.write_file(FILE, &format!("best={score}\n")).err());
        }
        system.open(MessageBox::inform("Grouse", &lines));
    }

    /// Draws the moor with the birds, from the back to the front.
    fn paint(&self, ui: &mut Ui, field: Rect) {
        ui.images("sky", &[field.min], || self.scene.sky.clone());
        for depth in Depth::ALL {
            let corner = self.world.seen(depth, Pos2::ZERO).to_vec2();
            ui.images(("layer", depth), &[(field.min + corner).round()], || {
                self.scene.layer(depth).clone()
            });

            for bird in self.world.birds.iter().filter(|bird| bird.depth == depth) {
                let (pose, to_left) = (bird.pose(), bird.is_to_left());
                let half = Vec2::splat(f32::from(depth.size()) / 2.0);
                let corner = self.world.seen(depth, bird.place) - half;
                let corner = (field.min + corner.to_vec2()).round();
                ui.images(("bird", depth, pose, to_left), &[corner], || {
                    bird::draw(depth.size(), pose, to_left)
                });
            }
        }

        for note in &self.world.notes {
            let place = field.min + self.world.seen(note.depth, note.place).to_vec2();
            outlined(
                ui,
                place,
                Align2::CENTER_CENTER,
                1.0,
                &note.points.to_string(),
            );
        }
    }

    /// Draws time, points and shells, and what the player has to do.
    fn paint_status(&self, ui: &mut Ui, field: Rect) {
        let score = format!("Score: {}     Best: {}", self.world.score, self.best);
        let time = self.world.seconds_left().to_string();
        outlined(
            ui,
            field.min + vec2(8.0, 6.0),
            Align2::LEFT_TOP,
            1.0,
            &score,
        );
        outlined(
            ui,
            field.right_top() + vec2(-8.0, 6.0),
            Align2::RIGHT_TOP,
            2.0,
            &time,
        );

        for index in 0..self.world.shells {
            let right = 14.0 * f32::from(u8::try_from(index).unwrap_or(u8::MAX));
            let corner = field.left_bottom() + vec2(8.0 + right, -34.0);
            paint_shell(ui, corner);
        }

        let hint = if self.world.is_over() {
            "Press F2 to start again."
        } else if !self.is_hunting {
            "Click to begin. Right button: reload"
        } else if self.world.shells == 0 {
            "Reload!"
        } else {
            return;
        };
        outlined(ui, field.center(), Align2::CENTER_CENTER, 2.0, hint);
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

/// Draws a shell of the gun.
fn paint_shell(ui: &mut Ui, corner: Pos2) {
    let part = |top: f32, bottom: f32| {
        Rect::from_min_max(corner + vec2(0.0, top), corner + vec2(10.0, bottom))
    };

    ui.fill(part(0.0, 26.0), Color::BLACK);
    ui.fill(part(1.0, 18.0).shrink2(vec2(1.0, 0.0)), Color::RED);
    ui.fill(part(19.0, 25.0).shrink2(vec2(1.0, 0.0)), Color::PALETTE[11]);
    ui.vline(corner + vec2(3.0, 2.0), 15.0, Color::WHITE);
}

/// Size of the field in the window.
fn field_size() -> Vec2 {
    vec2(WIDTH.into(), HEIGHT.into())
}

impl Application for Grouse {
    fn title(&self) -> String {
        "Grouse".into()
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
            Err(problem) => system.open(MessageBox::inform("Grouse", &[problem])),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        let (client, action) = ui.menu_bar(&self.menus());
        if let Some(action) = action.or_else(|| Self::shortcut(ui)) {
            self.run(action, ui);
        }

        let field = Rect::from_min_size(pos2(client.left(), client.top()), field_size());
        let direction = self.handle_input(ui, field);
        self.advance(ui, direction);

        ui.clip(Some(field));
        self.paint(ui, field);
        self.paint_status(ui, field);
        ui.clip(None);

        let seconds = if self.is_hunting {
            self.world.seconds_left()
        } else {
            SECONDS
        };
        let status = format!("Score: {}, seconds: {seconds}", self.world.score);
        ui.area(Area::new(
            "status",
            Rect::from_min_size(field.min, Vec2::ZERO),
            Role::Label,
            &status,
        ));
    }
}
