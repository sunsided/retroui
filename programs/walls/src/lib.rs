//! Walls.
//!
//! Balls bounce through a room. The player builds walls to take away most of it, but a ball that hits
//! a wall too early breaks it.
#![forbid(unsafe_code)]

mod room;

use retroui_app::{
    Align2, Application, Area, Border, Color, Entry, Image, Key, Layout, MENU_HEIGHT, Menu,
    Modifiers, Pixels, Pos2, Random, Rect, Role, Sense, System, Ui, Vec2, dialogs::MessageBox,
    pos2, vec2,
};

use room::{BALL, CELL, COLUMNS, GOAL, Notice, ROWS, Room};

/// The icon of the program.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// A cell where balls can be.
const OPEN: Image = Image::new(include_str!("../assets/open.txt"));
/// A cell that is filled.
const FILLED: Image = Image::new(include_str!("../assets/filled.txt"));

/// Space around everything.
const MARGIN: f32 = 8.0;
/// Height of the line at the bottom.
const STATUS: f32 = 20.0;
/// Seconds between two steps of the balls.
const STEP: f64 = 1.0 / 90.0;
/// The longest time between two frames that counts. After a longer one, the game goes on from where
/// the player has seen it.
const MAX_FRAME: f64 = 0.1;

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Start over.
    New,
    /// Build the next wall in the other direction.
    Turn,
    /// Close the window.
    Exit,
    /// Explain the controls.
    Controls,
    /// Show the version.
    About,
}

/// The game program.
pub struct Walls {
    /// The room with the balls.
    room: Room,
    /// Whether the next wall goes up and down instead of left and right.
    vertical: bool,
    /// The time of the last frame. `None` while the game rests.
    last: Option<f64>,
    /// Seconds that have passed since the last step of the balls.
    rest: f64,
    /// Places the balls.
    random: Random,
}

impl Walls {
    /// A new game. The balls depend on `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut random = Random::new(seed);

        Self {
            room: Room::new(Random::new(random.bits())),
            vertical: true,
            last: None,
            rest: 0.0,
            random,
        }
    }

    /// Whether the next wall goes up and down instead of left and right.
    #[must_use]
    pub const fn is_vertical(&self) -> bool {
        self.vertical
    }

    /// Whether a wall grows at the moment.
    #[must_use]
    pub const fn is_building(&self) -> bool {
        self.room.is_building()
    }

    /// How much of the room is filled, in percent.
    #[must_use]
    pub fn percent(&self) -> usize {
        self.room.percent()
    }

    /// The menu bar.
    fn menus(&self) -> [Menu<Action>; 2] {
        [
            Menu {
                title: "&Game",
                entries: vec![
                    Entry::new("&New", Action::New).shortcut("F2"),
                    Entry::separator(),
                    Entry::new("&Vertical Wall", Action::Turn)
                        .shortcut("Space")
                        .checked(self.vertical),
                    Entry::separator(),
                    Entry::new("E&xit", Action::Exit),
                ],
            },
            Menu {
                title: "&Help",
                entries: vec![
                    Entry::new("&Controls...", Action::Controls),
                    Entry::separator(),
                    Entry::new("&About Walls...", Action::About),
                ],
            },
        ]
    }

    /// The menu action of a shortcut that was just pressed.
    fn shortcut(ui: &mut Ui) -> Option<Action> {
        [(Key::Function(2), Action::New), (Key::Space, Action::Turn)]
            .into_iter()
            .find_map(|(key, action)| ui.pressed(Modifiers::NONE, key).then_some(action))
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, system: &mut System) {
        match action {
            Action::New => {
                self.room = Room::new(Random::new(self.random.bits()));
                self.last = None;
            }
            Action::Turn => self.vertical = !self.vertical,
            Action::Exit => system.close(),
            Action::Controls => {
                let lines = [
                    "Click to build a wall.".into(),
                    "Right button, long touch or Space: turn the next wall".into(),
                    "A ball that hits a growing wall takes a life.".into(),
                    format!("Fill {GOAL}% of the room to get to the next level."),
                ];
                system.open(MessageBox::inform("Controls", &lines));
            }
            Action::About => system.about("Walls"),
        }
    }

    /// Lets the player build and turn walls. Returns the cell below the pointer.
    fn handle_pointer(&mut self, ui: &mut Ui, field: Rect) -> Option<usize> {
        let interaction = ui.area(Area::new("room", field, Role::Canvas, "Room"));
        // Interactions only know the position while a button is used.
        let cell = cell_at(field, ui.pointer().position?)?;

        if interaction.secondary_clicked {
            self.vertical = !self.vertical;
        } else if interaction.clicked() {
            self.room.build(cell, self.vertical);
        }

        interaction.hovered.then_some(cell)
    }

    /// Lets the time pass since the last frame. The game rests while another window is active.
    fn advance(&mut self, ui: &mut Ui) {
        let last = self.last.take();
        if !ui.is_active() || self.room.is_over() {
            return;
        }
        let now = ui.now();
        self.last = Some(now);
        self.rest += last.map_or(0.0, |last| (now - last).min(MAX_FRAME));

        while self.rest >= STEP {
            self.rest -= STEP;
            if self.room.step() == Some(Notice::Over) {
                let lines = [
                    "The balls have won.".into(),
                    format!("You have reached level {}.", self.room.level()),
                ];
                ui.open(MessageBox::inform("Walls", &lines));
            }
        }

        ui.repaint_after(0.0);
    }

    /// Draws the room with the balls, and how a wall would go through the cell below the pointer.
    fn paint(&self, ui: &mut Ui, field: Rect, pointed: Option<usize>) {
        let corners = |filled: bool| -> Vec<Pos2> {
            let cells = 0..COLUMNS * ROWS;
            cells
                .filter(|cell| self.room.is_filled(*cell) == filled)
                .map(|cell| corner(field, cell))
                .collect()
        };
        ui.images("open", &corners(false), || OPEN.pixels());
        ui.images("filled", &corners(true), || FILLED.pixels());

        for cell in self.room.growing() {
            ui.fill(rect(field, cell), Color::BLUE);
        }
        if let Some(cell) = pointed.filter(|cell| !self.room.is_filled(*cell)) {
            self.paint_marker(ui, rect(field, cell));
        }

        let balls = self.room.balls().iter();
        let balls: Vec<_> = balls
            .map(|ball| field.min + vec2(pixels(ball.x), pixels(ball.y)))
            .collect();
        ui.images("ball", &balls, || {
            Pixels::ball(u8::try_from(BALL).unwrap_or(u8::MAX), 9, 1)
        });
    }

    /// Draws a double arrow in the direction of the next wall.
    fn paint_marker(&self, ui: &mut Ui, cell: Rect) {
        let place = |along: f32, across: f32| {
            let way = if self.vertical {
                vec2(across, along)
            } else {
                vec2(along, across)
            };
            cell.min + way
        };

        // Lines across the arrow: one for each pixel along it, wide where its heads are.
        for along in 1..15u8 {
            let half = along.min(15 - along).min(4);
            let half = if half == 4 { 1 } else { half };
            let from = place(along.into(), 8.0 - f32::from(half));
            let to = place(f32::from(along) + 1.0, 8.0 + f32::from(half));
            ui.fill(Rect::from_two_pos(from, to), Color::NAVY);
        }
    }

    /// Draws the line at the bottom.
    fn paint_status(&self, ui: &mut Ui, rect: Rect) {
        let (level, lives) = (self.room.level(), self.room.lives());
        let text = if self.room.is_over() {
            format!("Game over in level {level}. Press F2 to start again.")
        } else {
            let percent = self.room.percent();
            format!("Level: {level}     Lives: {lives}     Filled: {percent}% of {GOAL}%")
        };

        ui.area(Area::new("status", rect, Role::Label, &text).sense(Sense::Nothing));
        ui.text(rect.left_center(), Align2::LEFT_CENTER, &text, Color::BLACK);
    }
}

/// Converts a number of pixels.
fn pixels(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

/// Size of the room in the window.
fn room_size() -> Vec2 {
    vec2(pixels(COLUMNS * CELL), pixels(ROWS * CELL))
}

/// The top left corner of a cell in the window.
fn corner(field: Rect, cell: usize) -> Pos2 {
    let (column, row) = (cell % COLUMNS, cell / COLUMNS);

    field.min + vec2(pixels(column * CELL), pixels(row * CELL))
}

/// The place of a cell in the window.
fn rect(field: Rect, cell: usize) -> Rect {
    Rect::from_min_size(corner(field, cell), Vec2::splat(pixels(CELL)))
}

/// The cell at a position in the window.
fn cell_at(field: Rect, position: Pos2) -> Option<usize> {
    (0..COLUMNS * ROWS).find(|cell| rect(field, *cell).contains(position))
}

impl Application for Walls {
    fn title(&self) -> String {
        "Walls".into()
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        let space = vec2(2.0 * MARGIN, MENU_HEIGHT + 1.0 + 2.0 * MARGIN + STATUS);

        Layout::fixed(Border::Fixed, room_size() + space)
    }

    fn ui(&mut self, ui: &mut Ui) {
        let (client, action) = ui.menu_bar(&self.menus());
        ui.fill(client, Color::FACE);

        if let Some(action) = action.or_else(|| Self::shortcut(ui)) {
            self.run(action, ui);
        }

        let field = Rect::from_min_size(client.min + Vec2::splat(MARGIN), room_size());
        let pointed = self.handle_pointer(ui, field);
        self.advance(ui);
        self.paint(ui, field, pointed);

        let line = pos2(field.left(), field.bottom() + MARGIN);
        self.paint_status(ui, Rect::from_min_size(line, vec2(field.width(), STATUS)));
    }
}
