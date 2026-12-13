//! Mouse.
//!
//! Cats chase a mouse, which pushes blocks around to trap them.
#![forbid(unsafe_code)]

mod world;

use retroui_app::{
    Align2, Application, Area, Border, Color, Entry, Image, Interaction, Key, Layout, MENU_HEIGHT,
    Menu, Modifiers, Pos2, Random, Rect, Role, Sense, System, Ui, Vec2, dialogs::MessageBox, vec2,
};

use world::{Cell, Direction, Notice, SIZE, World};

/// The icon of the program.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// The player.
const MOUSE: Image = Image::new(include_str!("../assets/mouse.txt"));
/// A cat on its way.
const CAT: Image = Image::new(include_str!("../assets/cat.txt"));
/// A cat that has nowhere to go.
const TRAPPED: Image = Image::new(include_str!("../assets/trapped.txt"));
/// Something to push.
const BLOCK: Image = Image::new(include_str!("../assets/block.txt"));
/// The edge of the field.
const BORDER: Image = Image::new(include_str!("../assets/border.txt"));
/// What has become of a cat.
const CHEESE: Image = Image::new(include_str!("../assets/cheese.txt"));

/// Edge length of a cell.
const CELL: f32 = 16.0;
/// The floor.
const FLOOR: Color = Color::PALETTE[3];
/// Space around everything.
const MARGIN: f32 = 8.0;
/// Height of the line at the bottom.
const STATUS: f32 = 20.0;
/// Seconds between two steps of the cats.
const CAT_PAUSE: f64 = 0.6;
/// Seconds between two steps of the mouse while the button is held.
const MOUSE_PAUSE: f64 = 0.15;
/// Seconds between two frames, short enough for everything that moves.
const FRAME: f32 = 0.05;

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Start over.
    New,
    /// Close the window.
    Exit,
    /// Explain the keys.
    Controls,
    /// Show the version.
    About,
}

/// The game program.
pub struct Mouse {
    /// The field with the animals.
    world: World,
    /// When the cats take their next step. `None` while the game rests.
    next_chase: Option<f64>,
    /// When the mouse takes its next step. `None` while the button is not held.
    next_step: Option<f64>,
    /// Places the animals.
    random: Random,
}

impl Mouse {
    /// A new game. Where the cats appear depends on `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut random = Random::new(seed);

        Self {
            world: World::new(Random::new(random.bits())),
            next_chase: None,
            next_step: None,
            random,
        }
    }

    /// The column and row of the mouse.
    #[must_use]
    pub const fn place(&self) -> (usize, usize) {
        (self.world.mouse % SIZE, self.world.mouse / SIZE)
    }

    /// The cells of all cats, counted row by row.
    #[must_use]
    pub fn cats(&self) -> &[usize] {
        &self.world.cats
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
                    Entry::new("&About Mouse...", Action::About),
                ],
            },
        ]
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, system: &mut System) {
        match action {
            Action::New => {
                self.world = World::new(Random::new(self.random.bits()));
                self.next_chase = None;
                self.next_step = None;
            }
            Action::Exit => system.close(),
            Action::Controls => {
                let lines = [
                    "Arrow keys: walk and push blocks".into(),
                    "Or hold the mouse button where you want to go.".into(),
                    "Trap all cats between blocks to turn them into cheese.".into(),
                ];
                system.open(MessageBox::inform("Controls", &lines));
            }
            Action::About => system.about("Mouse"),
        }
    }

    /// Moves everyone whose time has come. The game rests while another window is active.
    fn advance(&mut self, ui: &mut Ui, field: Rect) {
        let interaction =
            ui.area(Area::new("field", field, Role::Grid, "Field").sense(Sense::ClickAndDrag));
        if !ui.is_active() || self.world.is_over() {
            self.next_chase = None;
            self.next_step = None;
            return;
        }

        let direction = key(ui).or_else(|| self.pointed(ui.now(), interaction, field));
        if let Some(direction) = direction {
            let notice = self.world.step_mouse(direction);
            self.handle(ui, notice);
        }
        self.advance_cats(ui);

        ui.repaint_after(FRAME);
    }

    /// Moves the cats if their time has come.
    fn advance_cats(&mut self, ui: &mut Ui) {
        let now = ui.now();

        if now >= *self.next_chase.get_or_insert(now + CAT_PAUSE) {
            self.next_chase = Some(now + CAT_PAUSE);
            let notice = self.world.step_cats();
            self.handle(ui, notice);
        }
    }

    /// Where the held pointer wants the mouse to go, if it is time for another step.
    fn pointed(&mut self, now: f64, interaction: Interaction, field: Rect) -> Option<Direction> {
        let Some(position) = interaction.position.filter(|_| interaction.held) else {
            self.next_step = None;
            return None;
        };
        if self.next_step.is_some_and(|time| now < time) {
            return None;
        }

        self.next_step = Some(now + MOUSE_PAUSE);
        towards(position - (corner(field, self.world.mouse) + Vec2::splat(CELL / 2.0)))
    }

    /// Gives new cats time before their first step, and tells when the game is over.
    fn handle(&mut self, ui: &mut Ui, notice: Option<Notice>) {
        match notice {
            None => {}
            Some(Notice::NextLevel | Notice::Caught) => {
                self.next_chase = Some(ui.now() + 2.0 * CAT_PAUSE);
                // The mouse must not run on in a place the player has not seen yet.
                self.next_step = Some(ui.now() + CAT_PAUSE);
            }
            Some(Notice::Over) => {
                let lines = [
                    "The cats have won.".into(),
                    format!("You have reached level {}.", self.world.level),
                ];
                ui.open(MessageBox::inform("Mouse", &lines));
            }
        }
    }

    /// Draws the field.
    fn paint(&self, ui: &mut Ui, field: Rect) {
        let world = &self.world;
        let with = |wanted: Cell| {
            let cells = world.cells.iter().enumerate();
            cells.filter_map(move |(index, cell)| (*cell == wanted).then_some(index))
        };
        let cats = |trapped| {
            let cats = world.cats.iter().copied();
            cats.filter(move |cat| world.is_trapped(*cat) == trapped)
        };
        let mouse = (!world.is_over()).then_some(world.mouse);

        ui.fill(field, FLOOR);
        paint_all(ui, field, &BORDER, with(Cell::Border));
        paint_all(ui, field, &BLOCK, with(Cell::Block));
        paint_all(ui, field, &CHEESE, with(Cell::Cheese));
        paint_all(ui, field, &MOUSE, mouse);
        paint_all(ui, field, &CAT, cats(false));
        paint_all(ui, field, &TRAPPED, cats(true));
    }

    /// Draws the line at the bottom.
    fn paint_status(&self, ui: &mut Ui, rect: Rect) {
        let World {
            level,
            lives,
            eaten,
            ..
        } = self.world;
        let text = if self.world.is_over() {
            format!("Game over in level {level}. Press F2 to start again.")
        } else {
            format!("Level: {level}     Lives: {lives}     Cheese: {eaten}")
        };

        ui.area(Area::new("status", rect, Role::Label, &text).sense(Sense::Nothing));
        ui.text(rect.left_center(), Align2::LEFT_CENTER, &text, Color::BLACK);
    }
}

/// The direction of an arrow key that went down or repeats.
fn key(ui: &mut Ui) -> Option<Direction> {
    [
        (Key::ArrowUp, Direction::Up),
        (Key::ArrowLeft, Direction::Left),
        (Key::ArrowRight, Direction::Right),
        (Key::ArrowDown, Direction::Down),
    ]
    .into_iter()
    .find_map(|(key, direction)| ui.pressed(Modifiers::NONE, key).then_some(direction))
}

/// The direction that leads along most of a way. `None` if the way ends in the same cell.
fn towards(way: Vec2) -> Option<Direction> {
    if way.abs().max_elem() <= CELL / 2.0 {
        return None;
    }

    Some(
        match (way.x.abs() > way.y.abs(), way.x > 0.0, way.y > 0.0) {
            (true, true, _) => Direction::Right,
            (true, false, _) => Direction::Left,
            (false, _, true) => Direction::Down,
            (false, _, false) => Direction::Up,
        },
    )
}

/// Length of `count` cells in pixels.
fn cells(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX)) * CELL
}

/// The top left corner of a cell in the window.
fn corner(field: Rect, cell: usize) -> Pos2 {
    field.min + vec2(cells(cell % SIZE), cells(cell / SIZE))
}

/// Draws the same image into several cells.
fn paint_all(ui: &mut Ui, field: Rect, image: &Image, all: impl IntoIterator<Item = usize>) {
    let corners: Vec<_> = all.into_iter().map(|cell| corner(field, cell)).collect();

    ui.images(image.key(), &corners, || image.pixels());
}

impl Application for Mouse {
    fn title(&self) -> String {
        "Mouse".into()
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        let size = vec2(
            cells(SIZE) + 2.0 * MARGIN,
            MENU_HEIGHT + 1.0 + cells(SIZE) + 2.0 * MARGIN + STATUS,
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

        let corner = client.min + Vec2::splat(MARGIN);
        let field = Rect::from_min_size(corner, Vec2::splat(cells(SIZE)));
        self.advance(ui, field);
        self.paint(ui, field);

        let line = Rect::from_min_size(
            field.left_bottom() + vec2(0.0, MARGIN),
            vec2(field.width(), STATUS),
        );
        self.paint_status(ui, line);
    }
}
