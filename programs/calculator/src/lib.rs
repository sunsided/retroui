//! The standard calculator.

#![forbid(unsafe_code)]

mod engine;

use retroui_app::{
    Align2, Application, Area, Border, Color, Entry, Event, Image, Layout, MENU_HEIGHT, Menu,
    Modifiers, Pos2, Rect, Role, Sense, Ui, pos2, vec2,
};

use engine::{Engine, Key, Operator};

/// The icon of the program: a pocket calculator.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// Width of the keys in the grid.
const KEY_WIDTH: f32 = 36.0;
/// Height of all keys.
const KEY_HEIGHT: f32 = 26.0;
/// Space between keys.
const GAP: f32 = 6.0;
/// Space around the keys and next to the memory column.
const MARGIN: f32 = 10.0;

/// The grid of keys: memory, digits, operators and functions.
const KEYS: [[(&str, Key); 6]; 4] = [
    [
        ("MC", Key::MemoryClear),
        ("7", Key::Digit(7)),
        ("8", Key::Digit(8)),
        ("9", Key::Digit(9)),
        ("/", Key::Operator(Operator::Divide)),
        ("sqrt", Key::SquareRoot),
    ],
    [
        ("MR", Key::MemoryRecall),
        ("4", Key::Digit(4)),
        ("5", Key::Digit(5)),
        ("6", Key::Digit(6)),
        ("*", Key::Operator(Operator::Multiply)),
        ("%", Key::Percent),
    ],
    [
        ("MS", Key::MemoryStore),
        ("1", Key::Digit(1)),
        ("2", Key::Digit(2)),
        ("3", Key::Digit(3)),
        ("-", Key::Operator(Operator::Subtract)),
        ("1/x", Key::Reciprocal),
    ],
    [
        ("M+", Key::MemoryAdd),
        ("0", Key::Digit(0)),
        (".", Key::Point),
        ("+/-", Key::Negate),
        ("+", Key::Operator(Operator::Add)),
        ("=", Key::Equals),
    ],
];

/// The keys above the grid.
const CLEAR_KEYS: [(&str, Key); 3] = [
    ("C", Key::Clear),
    ("CE", Key::ClearEntry),
    ("Back", Key::Backspace),
];

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Put the displayed number on the clipboard.
    Copy,
    /// Show the version.
    About,
}

/// The calculator program.
#[derive(Default)]
pub struct Calculator {
    /// The arithmetic.
    engine: Engine,
}

impl Calculator {
    /// Puts the displayed number on the clipboard, without a trailing point.
    fn copy(&self, ui: &mut Ui) {
        let text = self.engine.display();
        ui.copy(text.trim_end_matches('.'));
    }

    /// Draws the number, right aligned in a white field.
    fn show_display(&self, ui: &mut Ui, rect: Rect) {
        let text = self.engine.display();
        ui.area(Area::new("display", rect, Role::Label, &text).sense(Sense::Nothing));

        ui.field(rect);
        let corner = pos2(rect.right() - 5.0, rect.top() + 4.0);
        ui.text(corner, Align2::RIGHT_TOP, &text, Color::BLACK);
    }

    /// Draws the sunken box that shows an M while the memory is in use.
    fn show_memory(&self, ui: &mut Ui, rect: Rect) {
        ui.bevel(rect, 1, true);

        if self.engine.has_memory() {
            ui.text(rect.center(), Align2::CENTER_CENTER, "M", Color::BLACK);
        }
    }

    /// Draws all keys with the top left corner at `origin` and presses what was clicked.
    fn show_keys(&mut self, ui: &mut Ui, origin: Pos2) {
        let grid = origin.x + KEY_WIDTH + MARGIN;
        let wide = (5.0 * KEY_WIDTH + 2.0 * GAP) / 3.0;
        let mut rect = Rect::from_min_size(pos2(grid, origin.y), vec2(wide.floor(), KEY_HEIGHT));

        for (label, key) in CLEAR_KEYS {
            self.show_key(ui, rect, label, key);
            rect = rect.translate(vec2(rect.width() + GAP, 0.0));
        }

        let mut top = origin.y;
        for row in KEYS {
            top += KEY_HEIGHT + GAP;
            let mut left = origin.x;

            for (label, key) in row {
                let corner = pos2(left, top);
                let rect = Rect::from_min_size(corner, vec2(KEY_WIDTH, KEY_HEIGHT));
                self.show_key(ui, rect, label, key);
                left = if left < grid {
                    grid
                } else {
                    rect.right() + GAP
                };
            }
        }
    }

    /// Draws one key.
    fn show_key(&mut self, ui: &mut Ui, rect: Rect, label: &str, key: Key) {
        if ui.colored_button(rect, label, color(key)) {
            self.engine.press(key);
            ui.repaint_after(0.0);
        }
    }

    /// Reads numbers, operators and the clipboard shortcuts from the keyboard.
    fn handle_keys(&mut self, ui: &mut Ui) {
        for event in ui.events() {
            match event {
                Event::Text(text) => text
                    .chars()
                    .filter_map(Key::from_char)
                    .for_each(|key| self.engine.press(key)),
                Event::Paste(text) => {
                    if let Ok(value) = text.trim().parse::<f64>()
                        && value.is_finite()
                    {
                        self.engine.enter(value);
                    }
                }
                Event::Copy => self.copy(ui),
                Event::Key(Modifiers::NONE, key) => {
                    if let Some(key) = control_key(key) {
                        self.engine.press(key);
                    }
                }
                Event::Key(..) | Event::Cut => {}
            }
        }
    }
}

/// The calculator key for a key that types no character.
const fn control_key(key: retroui_app::Key) -> Option<Key> {
    match key {
        retroui_app::Key::Enter => Some(Key::Equals),
        retroui_app::Key::Escape => Some(Key::Clear),
        retroui_app::Key::Delete => Some(Key::ClearEntry),
        retroui_app::Key::Backspace => Some(Key::Backspace),
        retroui_app::Key::Function(9) => Some(Key::Negate),
        _ => None,
    }
}

/// Text colour of a key: numbers are blue, operators and memory red, functions navy.
const fn color(key: Key) -> Color {
    match key {
        Key::Digit(_) | Key::Point | Key::Negate => Color::BLUE,
        Key::SquareRoot | Key::Percent | Key::Reciprocal => Color::NAVY,
        _ => Color::RED,
    }
}

impl Application for Calculator {
    fn title(&self) -> String {
        "Calculator".into()
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        let width = 6.0 * KEY_WIDTH + 4.0 * GAP + 3.0 * MARGIN;
        let height = 6.0 * KEY_HEIGHT + 4.0 * GAP + 3.0 * MARGIN + MENU_HEIGHT + 1.0;

        Layout::fixed(Border::Fixed, vec2(width, height))
    }

    fn ui(&mut self, ui: &mut Ui) {
        let menus = [
            Menu {
                title: "&Edit",
                entries: vec![Entry::new("&Copy", Action::Copy).shortcut("Ctrl+C")],
            },
            Menu {
                title: "&Help",
                entries: vec![Entry::new("&About Calculator...", Action::About)],
            },
        ];

        let (body, action) = ui.menu_bar(&menus);

        match action {
            Some(Action::Copy) => self.copy(ui),
            Some(Action::About) => ui.about("Calculator"),
            None => {}
        }

        self.handle_keys(ui);
        ui.fill(body, Color::FACE);

        let display = Rect::from_min_size(
            body.min + vec2(MARGIN, MARGIN),
            vec2(body.width() - 2.0 * MARGIN, KEY_HEIGHT),
        );
        let keys = display.left_bottom() + vec2(0.0, MARGIN);
        self.show_memory(
            ui,
            Rect::from_min_size(keys, vec2(KEY_WIDTH, KEY_HEIGHT)).shrink(2.0),
        );
        self.show_keys(ui, keys);
        self.show_display(ui, display);
    }
}
