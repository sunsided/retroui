//! Tiles.
//!
//! Every tile has a number at each edge. The player drags all of them from the tray to the board, so
//! that touching edges have the same number.
#![forbid(unsafe_code)]

mod board;

use retroui_app::{
    Align2, Application, Area, Border, Color, Drag, Entry, Image, Interaction, Key, Layout,
    MENU_HEIGHT, Menu, Modifiers, Pos2, Random, Rect, Role, Sense, System, Ui, Vec2,
    dialogs::MessageBox, vec2,
};

use board::{NUMBERS, Place, Puzzle, Tile};

/// The icon of the program.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// Edge length of a tile.
const TILE: f32 = 48.0;
/// Space around the board and the tray.
const MARGIN: f32 = 12.0;
/// Number of tiles in a row at first.
const FIRST_SIZE: usize = 3;
/// The colour of each number in the palette, in the order of the stripes on resistors.
const COLORS: [usize; NUMBERS] = [0, 1, 9, 3, 11, 2, 12, 5, 8, 15];
/// The numbers whose colours need black digits.
const BRIGHT: [u8; 3] = [4, 8, 9];

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Start over with other tiles.
    New,
    /// The same with this many tiles in a row.
    Size(usize),
    /// Close the window.
    Exit,
    /// Explain the rules.
    Controls,
    /// Show the version.
    About,
}

/// A tile that follows the pointer.
#[derive(Clone, Copy)]
struct Held {
    /// Where it comes from.
    from: Place,
    /// Distance from its corner to the pointer.
    grip: Vec2,
}

/// The game program.
pub struct Tiles {
    /// The tiles.
    puzzle: Puzzle,
    /// The tile that is being moved.
    held: Option<Held>,
    /// Makes the tiles.
    random: Random,
}

impl Tiles {
    /// A new game. The tiles depend on `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut random = Random::new(seed);

        Self {
            puzzle: Puzzle::new(FIRST_SIZE, &mut random),
            held: None,
            random,
        }
    }

    /// Number of tiles on the board.
    #[must_use]
    pub fn placed(&self) -> usize {
        let is_placed =
            |place: &Place| matches!(place, Place::Board(_)) && self.puzzle.tile(*place).is_some();

        self.puzzle.places().filter(is_placed).count()
    }

    /// The menu bar in its current state.
    fn menus(&self) -> [Menu<Action>; 2] {
        let size = |size| {
            Entry::new(format!("&{size} x {size}"), Action::Size(size))
                .checked(self.puzzle.size() == size)
        };

        [
            Menu {
                title: "&Game",
                entries: vec![
                    Entry::new("&New", Action::New).shortcut("F2"),
                    Entry::separator(),
                    size(2),
                    size(3),
                    size(4),
                    size(5),
                    Entry::separator(),
                    Entry::new("E&xit", Action::Exit),
                ],
            },
            Menu {
                title: "&Help",
                entries: vec![
                    Entry::new("&Controls...", Action::Controls),
                    Entry::separator(),
                    Entry::new("&About Tiles...", Action::About),
                ],
            },
        ]
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, system: &mut System) {
        match action {
            Action::New => self.restart(self.puzzle.size()),
            Action::Size(size) => {
                self.restart(size);
                system.resize(client_size(size));
            }
            Action::Exit => system.close(),
            Action::Controls => {
                let lines = [
                    "Drag all tiles from the right to the board on the left.".into(),
                    "Edges that touch there must have the same number.".into(),
                ];
                system.open(MessageBox::inform("Controls", &lines));
            }
            Action::About => system.about("Tiles"),
        }
    }

    /// Starts over with other tiles.
    fn restart(&mut self, size: usize) {
        self.puzzle = Puzzle::new(size, &mut self.random);
        self.held = None;
    }

    /// Where a place is in the window.
    fn rect(&self, place: Place) -> Rect {
        let size = self.puzzle.size();
        let (cell, left) = match place {
            Place::Board(cell) => (cell, 0.0),
            Place::Tray(cell) => (cell, tiles(size) + MARGIN),
        };
        let corner = vec2(left + tiles(cell % size), tiles(cell / size));

        Rect::from_min_size(origin() + corner, Vec2::splat(TILE))
    }

    /// Lets the player take and drop tiles.
    fn handle_pointer(&mut self, ui: &mut Ui) {
        for place in self.puzzle.places() {
            let rect = self.rect(place);
            let label = label(place, self.puzzle.tile(place));
            let area = Area::new(id(place), rect, Role::Button, &label).sense(Sense::ClickAndDrag);
            let interaction = ui.area(area);

            self.drag(ui, place, interaction);
        }
    }

    /// Moves the tile at `place` as far as the pointer drags it.
    fn drag(&mut self, ui: &mut Ui, place: Place, interaction: Interaction) {
        let pointer = ui.pointer();
        let can_move = !self.puzzle.is_solved() && self.puzzle.tile(place).is_some();

        if interaction.drag == Drag::Started
            && can_move
            && let Some(origin) = pointer.origin
        {
            self.held = Some(Held {
                from: place,
                grip: origin - self.rect(place).min,
            });
        }

        if interaction.drag == Drag::Stopped
            && let Some(held) = self.held.take()
            && let Some(position) = pointer.position
        {
            self.drop_tile(
                ui,
                held.from,
                position - held.grip + Vec2::splat(TILE / 2.0),
            );
        }
    }

    /// Drops a tile whose middle is at `center`, and tells when the board is full.
    fn drop_tile(&mut self, system: &mut System, from: Place, center: Pos2) {
        let target = self
            .puzzle
            .places()
            .find(|place| self.rect(*place).contains(center));

        if target.is_some_and(|to| self.puzzle.play(from, to)) && self.puzzle.is_solved() {
            system.open(MessageBox::inform("Tiles", &["All tiles match!".into()]));
        }
    }

    /// Draws all places, and the held tile above them.
    fn paint(&self, ui: &mut Ui) {
        let held = self.held.map(|held| held.from);
        let last = self.puzzle.size() * self.puzzle.size() - 1;
        for [first, last] in [
            [Place::Board(0), Place::Board(last)],
            [Place::Tray(0), Place::Tray(last)],
        ] {
            let part = self.rect(first).union(self.rect(last));
            ui.outline(part.expand(1.0), Color::SHADOW);
        }

        for place in self.puzzle.places() {
            let rect = self.rect(place);
            match self.puzzle.tile(place) {
                Some(tile) if held != Some(place) => paint_tile(ui, rect, tile),
                _ => ui.bevel(rect, 1, true),
            }
        }

        if let Some(held) = self.held
            && let Some(tile) = self.puzzle.tile(held.from)
            && let Some(position) = ui.pointer().position
        {
            let corner = (position - held.grip).round();
            paint_tile(ui, Rect::from_min_size(corner, Vec2::splat(TILE)), tile);
        }
    }
}

/// The top left corner of the board.
fn origin() -> Pos2 {
    Pos2::new(MARGIN, MENU_HEIGHT + 1.0 + MARGIN)
}

/// Length of `count` tiles in pixels.
fn tiles(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX)) * TILE
}

/// Size of the client area with `size` tiles in a row.
fn client_size(size: usize) -> Vec2 {
    vec2(
        2.0 * tiles(size) + 3.0 * MARGIN,
        MENU_HEIGHT + 1.0 + tiles(size) + 2.0 * MARGIN,
    )
}

/// Identifies a place within the window.
const fn id(place: Place) -> (&'static str, usize) {
    match place {
        Place::Board(cell) => ("board", cell),
        Place::Tray(cell) => ("tray", cell),
    }
}

/// Describes a place for screen readers.
fn label(place: Place, tile: Option<Tile>) -> String {
    let name = match place {
        Place::Board(cell) => format!("Board {}", cell + 1),
        Place::Tray(cell) => format!("Tray {}", cell + 1),
    };

    match tile {
        None => format!("{name}, empty"),
        Some(Tile {
            top,
            right,
            bottom,
            left,
        }) => format!("{name}, top {top}, right {right}, bottom {bottom}, left {left}"),
    }
}

/// Draws a tile: a triangle with a number for each edge.
fn paint_tile(ui: &mut Ui, rect: Rect, tile: Tile) {
    let center = rect.center();
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ];
    let numbers = [tile.top, tile.right, tile.bottom, tile.left];
    let directions = [
        vec2(0.0, -1.0),
        vec2(1.0, 0.0),
        vec2(0.0, 1.0),
        vec2(-1.0, 0.0),
    ];

    for (edge, number) in numbers.into_iter().enumerate() {
        let triangle = [corners[edge], corners[(edge + 1) % 4], center];
        ui.polygon(&triangle, Color::PALETTE[COLORS[usize::from(number)]]);
    }

    // Two neighbours can have the same colour.
    ui.line([corners[0], corners[2]], 1.0, Color::FACE);
    ui.line([corners[1], corners[3]], 1.0, Color::FACE);

    for (number, direction) in numbers.into_iter().zip(directions) {
        let color = if BRIGHT.contains(&number) {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let position = center + direction * (TILE / 2.0 - 9.0);
        ui.text(position, Align2::CENTER_CENTER, &number.to_string(), color);
    }

    ui.outline(rect, Color::BLACK);
}

impl Application for Tiles {
    fn title(&self) -> String {
        "Tiles".into()
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        Layout::fixed(Border::Fixed, client_size(self.puzzle.size()))
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.fill(ui.client(), Color::FACE);

        let (_, action) = ui.menu_bar(&self.menus());
        let key = ui.pressed(Modifiers::NONE, Key::Function(2));
        for action in action.into_iter().chain(key.then_some(Action::New)) {
            self.run(action, ui);
        }

        self.handle_pointer(ui);
        self.paint(ui);
    }
}
