//! Mahjong for one player.
//!
//! The player takes pairs of tiles off a pile, until nothing is left.
#![forbid(unsafe_code)]

mod board;
mod picture;
mod tiles;

use retroui_app::{
    Align2, Application, Area, Border, Color, Entry, Image, Key, Layout, MENU_HEIGHT, Menu,
    Modifiers, Pos2, Random, Rect, Role, Sense, System, Ui, dialogs::MessageBox, vec2,
};

use board::{Board, TILES};
use picture::{Mark, SIZE, paint_tile, tile_rect};

/// The icon of the program.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// The table.
const GREEN: Color = Color::PALETTE[2];
/// Space around the tiles, which includes their sides.
const MARGIN: f32 = 22.0;
/// Width and height of the whole pile in tiles.
const PILE: (f32, f32) = (15.0, 8.0);
/// Height of the line at the bottom.
const STATUS: f32 = 24.0;

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Start over with other tiles.
    New,
    /// Put all tiles back.
    Restart,
    /// Put the last pair back.
    Undo,
    /// Show a pair.
    Hint,
    /// Close the window.
    Exit,
    /// Explain the rules.
    Controls,
    /// Show the version.
    About,
}

/// The game program.
pub struct Mahjong {
    /// The tiles.
    board: Board,
    /// The pairs that can be taken at the moment.
    moves: Vec<[usize; 2]>,
    /// The first tile of the next pair.
    selected: Option<usize>,
    /// Index of the pair in `moves` that is suggested.
    hint: Option<usize>,
    /// Shuffles the tiles.
    random: Random,
}

impl Mahjong {
    /// A new game. The tiles depend on `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut random = Random::new(seed);
        let board = Board::new(&mut random);

        Self {
            moves: board.moves(),
            board,
            selected: None,
            hint: None,
            random,
        }
    }

    /// Number of tiles that are left.
    #[must_use]
    pub fn left(&self) -> usize {
        self.board.left()
    }

    /// Whether a tile waits for another one.
    #[must_use]
    pub const fn is_selected(&self) -> bool {
        self.selected.is_some()
    }

    /// Where the tiles of a pair are that can be taken.
    #[must_use]
    pub fn pair(&self) -> Option<[Rect; 2]> {
        let pair = self.moves.first()?;

        Some(pair.map(|tile| tile_rect(origin(), self.board.places[tile])))
    }

    /// Adapts everything to a change of the board.
    fn refresh(&mut self) {
        self.moves = self.board.moves();
        self.selected = None;
        self.hint = None;
    }

    /// The menu bar in its current state.
    fn menus(&self) -> [Menu<Action>; 2] {
        let has_started = self.left() < TILES;

        [
            Menu {
                title: "&Game",
                entries: vec![
                    Entry::new("&New", Action::New).shortcut("F2"),
                    Entry::new("&Restart", Action::Restart).enabled(has_started),
                    Entry::separator(),
                    Entry::new("&Undo", Action::Undo)
                        .shortcut("Ctrl+Z")
                        .enabled(has_started),
                    Entry::new("&Hint", Action::Hint)
                        .shortcut("F3")
                        .enabled(!self.moves.is_empty()),
                    Entry::separator(),
                    Entry::new("E&xit", Action::Exit),
                ],
            },
            Menu {
                title: "&Help",
                entries: vec![
                    Entry::new("&Controls...", Action::Controls),
                    Entry::separator(),
                    Entry::new("&About Mahjong...", Action::About),
                ],
            },
        ]
    }

    /// The menu action of a shortcut that was just pressed.
    fn shortcut(ui: &mut Ui) -> Option<Action> {
        [
            (Modifiers::NONE, Key::Function(2), Action::New),
            (Modifiers::NONE, Key::Function(3), Action::Hint),
            (Modifiers::COMMAND, Key::Char('Z'), Action::Undo),
        ]
        .into_iter()
        .find_map(|(modifiers, key, action)| ui.pressed(modifiers, key).then_some(action))
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, system: &mut System) {
        match action {
            Action::New => {
                self.board = Board::new(&mut self.random);
                self.refresh();
            }
            Action::Restart => {
                self.board.restart();
                self.refresh();
            }
            Action::Undo => {
                self.board.undo();
                self.refresh();
            }
            Action::Hint => {
                self.selected = None;
                // Another pair every time.
                let next = self.hint.map_or(0, |hint| hint + 1);
                self.hint = next.checked_rem(self.moves.len());
            }
            Action::Exit => system.close(),
            Action::Controls => {
                let lines = [
                    "Click two tiles with the same picture to take them.".into(),
                    "Any two flowers (pink) and any two seasons (teal) are a pair, too.".into(),
                    "A tile is free if nothing lies on it, and nothing on its left or right."
                        .into(),
                    "Every game can be won.".into(),
                ];
                system.open(MessageBox::inform("Controls", &lines));
            }
            Action::About => system.about("Mahjong"),
        }
    }

    /// Selects a tile, or takes it together with the selected one.
    fn click(&mut self, tile: usize, system: &mut System) {
        self.hint = None;
        if !self.board.is_free(tile) {
            return;
        }

        match self.selected {
            Some(selected) if selected == tile => self.selected = None,
            Some(selected) if self.board.take([selected, tile]) => {
                self.refresh();
                self.tell(system);
            }
            _ => self.selected = Some(tile),
        }
    }

    /// Tells when the game has ended.
    fn tell(&self, system: &mut System) {
        let lines = match (self.left(), self.moves.len()) {
            (0, _) => vec![
                "You have taken all tiles!".into(),
                "Press F2 to play again.".into(),
            ],
            (_, 0) => vec![
                "No pair is free any more.".into(),
                "Press Ctrl+Z to put the last one back, or F2 for other tiles.".into(),
            ],
            _ => return,
        };

        system.open(MessageBox::inform("Mahjong", &lines));
    }

    /// Draws all tiles. Returns the one that was clicked.
    fn show_tiles(&self, ui: &mut Ui) -> Option<usize> {
        let mut clicked = None;

        for tile in (0..TILES).filter(|tile| self.board.present[*tile]) {
            let (place, face) = (self.board.places[tile], self.board.faces[tile]);
            let rect = tile_rect(origin(), place);
            let name = face.name();
            let is_selected = self.selected == Some(tile);
            let area = Area::new(("tile", tile), rect, Role::Button, &name).selected(is_selected);

            // Tiles that are drawn later also lie above others for the pointer.
            if ui.area(area).clicked() {
                clicked = Some(tile);
            }
            paint_tile(ui, rect, face, self.mark(tile));
        }

        clicked
    }

    /// How a tile stands out.
    fn mark(&self, tile: usize) -> Mark {
        let hint = self.hint.and_then(|hint| self.moves.get(hint));

        if self.selected == Some(tile) {
            Mark::Selected
        } else if hint.is_some_and(|pair| pair.contains(&tile)) {
            Mark::Hint
        } else {
            Mark::None
        }
    }

    /// Draws the line at the bottom.
    fn paint_status(&self, ui: &mut Ui, rect: Rect) {
        let text = format!(
            "Tiles: {}     Free pairs: {}",
            self.left(),
            self.moves.len()
        );

        ui.fill(rect, Color::FACE);
        ui.hline(rect.min, rect.width(), Color::BLACK);
        ui.area(Area::new("status", rect, Role::Label, &text).sense(Sense::Nothing));
        let position = rect.left_center() + vec2(8.0, 0.0);
        ui.text(position, Align2::LEFT_CENTER, &text, Color::BLACK);
    }
}

/// The top left corner of the pile.
const fn origin() -> Pos2 {
    Pos2::new(MARGIN, MENU_HEIGHT + 1.0 + MARGIN)
}

impl Application for Mahjong {
    fn title(&self) -> String {
        "Mahjong".into()
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        let pile = vec2(PILE.0, PILE.1) * SIZE;
        let size = pile + vec2(2.0 * MARGIN, MENU_HEIGHT + 1.0 + 2.0 * MARGIN + STATUS);

        Layout::fixed(Border::Fixed, size)
    }

    fn ui(&mut self, ui: &mut Ui) {
        let (client, action) = ui.menu_bar(&self.menus());
        if let Some(action) = action.or_else(|| Self::shortcut(ui)) {
            self.run(action, ui);
        }

        let (table, line) = client.split_top_bottom_at_y(client.bottom() - STATUS);
        ui.fill(table, GREEN);
        if let Some(tile) = self.show_tiles(ui) {
            self.click(tile, ui);
            ui.repaint_after(0.0);
        }
        self.paint_status(ui, line);
    }
}
