//! Dungeon.
//!
//! The player walks through a maze and looks for the way out. A gate opens with a lever, behind it is
//! the key, and that opens the door to the stairs.
#![forbid(unsafe_code)]

mod level;
mod view;
mod world;

use retroui_app::{
    Align2, Application, Area, Border, Color, Entry, Image, Key, Layout, MENU_HEIGHT, Menu,
    Modifiers, Pixels, Pos2, Random, Rect, Role, Sense, System, Ui, Vec2, dialogs::MessageBox,
    pos2, vec2,
};

use level::Level;
use view::View;
use world::{Motion, Notice, World};

/// The icon of the program.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// The key.
const KEY: Image = Image::new(include_str!("../assets/key.txt"));

/// Space around everything.
const MARGIN: f32 = 8.0;
/// Edge length of the space for the map.
const MAP: u8 = 100;
/// Height of the line at the bottom.
const STATUS: f32 = 20.0;

/// How large a dungeon is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// For a short walk.
    Small,
    /// In between.
    Medium,
    /// For a long walk.
    Large,
}

impl Size {
    /// All sizes.
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    /// Number of cells in a row, and of rows.
    #[must_use]
    pub const fn cells(self) -> usize {
        match self {
            Self::Small => 6,
            Self::Medium => 9,
            Self::Large => 12,
        }
    }
}

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Start over in another dungeon.
    New,
    /// The same with another size.
    Size(Size),
    /// Close the window.
    Exit,
    /// Explain the keys.
    Controls,
    /// Show the version.
    About,
}

/// The game program.
pub struct Dungeon {
    /// The dungeon with the player.
    world: World,
    /// How large it is.
    size: Size,
    /// Draws it.
    view: View,
    /// What the player has to know.
    status: &'static str,
    /// The time of the last frame, if something moved there.
    last: Option<f64>,
    /// Whether the pictures have to be drawn again.
    is_stale: bool,
    /// Makes the dungeons.
    random: Random,
}

impl Dungeon {
    /// A new game. The dungeon depends on `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut random = Random::new(seed);
        let size = Size::Small;

        Self {
            world: World::new(Level::new(size.cells(), &mut random)),
            size,
            view: View::new(),
            status: START,
            last: None,
            is_stale: true,
            random,
        }
    }

    /// Where the player is, in tiles, and in which direction they look.
    #[must_use]
    pub fn place(&self) -> (Pos2, Vec2) {
        (self.world.position, self.world.direction())
    }

    /// The menu bar.
    fn menus(&self) -> [Menu<Action>; 2] {
        let size = |label, size| Entry::new(label, Action::Size(size)).checked(self.size == size);

        [
            Menu {
                title: "&Game",
                entries: vec![
                    Entry::new("&New", Action::New).shortcut("F2"),
                    Entry::separator(),
                    size("&Small", Size::Small),
                    size("&Medium", Size::Medium),
                    size("&Large", Size::Large),
                    Entry::separator(),
                    Entry::new("E&xit", Action::Exit),
                ],
            },
            Menu {
                title: "&Help",
                entries: vec![
                    Entry::new("&Controls...", Action::Controls),
                    Entry::separator(),
                    Entry::new("&About Dungeon...", Action::About),
                ],
            },
        ]
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, system: &mut System) {
        match action {
            Action::New => self.restart(),
            Action::Size(size) => {
                self.size = size;
                self.restart();
            }
            Action::Exit => system.close(),
            Action::Controls => {
                let lines = [
                    "Up, Down or W, S: walk".into(),
                    "Left, Right: turn".into(),
                    "A, D: walk sideways".into(),
                    "Or hold the mouse button where you want to go.".into(),
                    "Walk against levers and doors to use them.".into(),
                ];
                system.open(MessageBox::inform("Controls", &lines));
            }
            Action::About => system.about("Dungeon"),
        }
    }

    /// Enters another dungeon.
    fn restart(&mut self) {
        self.world = World::new(Level::new(self.size.cells(), &mut self.random));
        self.status = START;
        self.last = None;
        self.is_stale = true;
    }

    /// What the player wants to do, by keyboard or pointer.
    fn motion(ui: &mut Ui, place: Rect) -> Motion {
        let mut axis = |more: &[Key], less: &[Key]| {
            let mut held = |keys: &[Key]| keys.iter().any(|key| ui.held(*key));
            let (more, less) = (held(more), held(less));
            f32::from(i8::from(more) - i8::from(less))
        };
        let keys = Motion {
            forward: axis(
                &[Key::ArrowUp, Key::Char('W')],
                &[Key::ArrowDown, Key::Char('S')],
            ),
            side: axis(&[Key::Char('D')], &[Key::Char('A')]),
            turn: axis(&[Key::ArrowRight], &[Key::ArrowLeft]),
        };

        let area = Area::new("view", place, Role::Canvas, "View").sense(Sense::ClickAndDrag);
        let interaction = ui.area(area);
        let way = interaction
            .position
            .filter(|_| interaction.held)
            .map_or(Vec2::ZERO, |position| {
                (position - place.center()) / (place.size() / 3.0)
            });

        Motion {
            forward: (keys.forward - way.y).clamp(-1.0, 1.0),
            side: keys.side,
            turn: (keys.turn + way.x).clamp(-1.0, 1.0),
        }
    }

    /// Lets the time pass since the last frame, while something moves.
    fn advance(&mut self, ui: &mut Ui, motion: Motion) {
        let now = ui.now();
        let last = self.last.take();
        if self.world.has_escaped || motion == Motion::default() && !self.world.is_moving() {
            return;
        }

        self.last = Some(now);
        self.is_stale = true;
        ui.repaint_after(0.0);

        let notice = last.and_then(|last| self.world.update(motion, seconds(now - last)));
        if let Some(notice) = notice {
            self.status = status(notice);
        }
        if notice == Some(Notice::Escaped) {
            let time = format!("You found the way out in {:.0} seconds.", self.world.time);
            ui.open(MessageBox::inform("Dungeon", &[time]));
        }
    }

    /// The map, as large as the space for it allows.
    fn map(&self) -> Pixels {
        view::map(&self.world, usize::from(MAP) / self.world.level.tiles())
    }

    /// Draws the view into `place`. Only what has changed goes to the host.
    fn show_view(&mut self, ui: &mut Ui, place: Rect) {
        if std::mem::take(&mut self.is_stale) {
            self.view.draw(&mut self.world);
            ui.replace_image("view", &self.view.pixels);
            ui.replace_image("map", &self.map());
        }

        ui.outline(place.expand(1.0), Color::BLACK);
        ui.images("view", &[place.min], || self.view.pixels.clone());
    }

    /// Draws the map and what the player has.
    fn show_side(&self, ui: &mut Ui, corner: Pos2) {
        let space = Rect::from_min_size(corner, Vec2::splat(MAP.into()));
        ui.fill(space.expand(1.0), Color::BLACK);

        let unused = usize::from(MAP) % self.world.level.tiles() / 2;
        let margin = f32::from(u8::try_from(unused).unwrap_or(0));
        ui.images("map", &[corner + Vec2::splat(margin)], || self.map());

        if self.world.progress.key {
            ui.centered_image(&KEY, space.center_bottom() + vec2(0.0, 30.0));
        }
    }
}

/// What to do in a new dungeon.
const START: &str = "Find the way out.";

/// The line for something that happened.
const fn status(notice: Notice) -> &'static str {
    match notice {
        Notice::GateClosed => "The gate is closed. There must be a lever somewhere.",
        Notice::LeverPulled => "You pull the lever. Somewhere a gate rattles.",
        Notice::KeyFound => "You have the key. Now find the door.",
        Notice::DoorLocked => "The door is locked. You need the key.",
        Notice::DoorOpened => "The key fits.",
        Notice::Escaped => "You are free!",
    }
}

/// Converts the time between two frames.
#[expect(
    clippy::cast_possible_truncation,
    reason = "it is short and needs no precision"
)]
const fn seconds(time: f64) -> f32 {
    time as f32
}

impl Application for Dungeon {
    fn title(&self) -> String {
        "Dungeon".into()
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        let size = vec2(
            f32::from(view::WIDTH) + f32::from(MAP) + 3.0 * MARGIN,
            MENU_HEIGHT + 1.0 + f32::from(view::HEIGHT) + 2.0 * MARGIN + STATUS,
        );

        Layout::fixed(Border::Fixed, size)
    }

    fn ui(&mut self, ui: &mut Ui) {
        let (client, action) = ui.menu_bar(&self.menus());
        ui.fill(client, Color::FACE);

        let key = ui.pressed(Modifiers::NONE, Key::Function(2));
        for action in action.into_iter().chain(key.then_some(Action::New)) {
            self.run(action, ui);
        }

        let size = vec2(view::WIDTH.into(), view::HEIGHT.into());
        let place = Rect::from_min_size(client.min + Vec2::splat(MARGIN), size);
        let motion = Self::motion(ui, place);
        self.advance(ui, motion);

        self.show_view(ui, place);
        self.show_side(ui, place.right_top() + vec2(MARGIN, 0.0));
        let line = pos2(MARGIN, client.bottom() - STATUS);
        ui.text(line, Align2::LEFT_TOP, self.status, Color::BLACK);
    }
}
