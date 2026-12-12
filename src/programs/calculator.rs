//! The standard calculator.

mod engine;

use eframe::egui::{
    self, Align2, Color32, Event, Modifiers, Rect, Sense, Ui, WidgetInfo, accesskit::Role, pos2,
    vec2,
};

use engine::{Engine, Key, Operator};

use super::MessageBox;
use crate::{
    icons::Icon,
    menu::{self, Entry, Menu},
    program::{Border, Command, Layout, Program, Shell},
    theme,
};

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
    fn copy(&self, ui: &Ui) {
        let text = self.engine.display();
        ui.ctx().copy_text(text.trim_end_matches('.').into());
    }

    /// Draws the number, right aligned in a white field.
    fn show_display(&self, ui: &Ui, rect: Rect) {
        let text = self.engine.display();
        ui.interact(rect, ui.scope_id().with("display"), Sense::hover())
            .widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));

        theme::field(ui.painter(), rect);
        ui.painter().text(
            pos2(rect.right() - 5.0, rect.top() + 4.0),
            Align2::RIGHT_TOP,
            text,
            theme::system_font(),
            theme::BLACK,
        );
    }

    /// Draws the sunken box that shows an M while the memory is in use.
    fn show_memory(&self, ui: &Ui, rect: Rect) {
        theme::bevel(ui.painter(), rect, 1, true);

        if self.engine.has_memory() {
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                "M",
                theme::system_font(),
                theme::BLACK,
            );
        }
    }

    /// Draws all keys with the top left corner at `origin` and presses what was clicked.
    fn show_keys(&mut self, ui: &Ui, origin: egui::Pos2) {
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
    fn show_key(&mut self, ui: &Ui, rect: Rect, label: &str, key: Key) {
        if theme::push_button(ui, ui.scope_id().with(label), rect, label, color(key)).clicked() {
            self.engine.press(key);
            ui.ctx().request_repaint();
        }
    }

    /// Reads numbers, operators and the clipboard shortcuts from the keyboard.
    fn handle_keys(&mut self, ui: &Ui) {
        let events = ui.input(|input| input.events.clone());

        for event in events {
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
                Event::Key {
                    key,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                    ..
                } => {
                    if let Some(key) = control_key(key) {
                        self.engine.press(key);
                    }
                }
                _ => {}
            }
        }
    }
}

/// The calculator key for a key that types no character.
const fn control_key(key: egui::Key) -> Option<Key> {
    match key {
        egui::Key::Enter => Some(Key::Equals),
        egui::Key::Escape => Some(Key::Clear),
        egui::Key::Delete => Some(Key::ClearEntry),
        egui::Key::Backspace => Some(Key::Backspace),
        egui::Key::F9 => Some(Key::Negate),
        _ => None,
    }
}

/// Text colour of a key: numbers are blue, operators and memory red, functions navy.
const fn color(key: Key) -> Color32 {
    match key {
        Key::Digit(_) | Key::Point | Key::Negate => theme::BLUE,
        Key::SquareRoot | Key::Percent | Key::Reciprocal => theme::NAVY,
        _ => theme::RED,
    }
}

impl Program for Calculator {
    fn title(&self) -> String {
        "Calculator".into()
    }

    fn icon(&self) -> Icon {
        Icon::Calculator
    }

    fn layout(&self) -> Layout {
        let width = 6.0 * KEY_WIDTH + 4.0 * GAP + 3.0 * MARGIN;
        let height = 6.0 * KEY_HEIGHT + 4.0 * GAP + 3.0 * MARGIN + menu::HEIGHT + 1.0;

        Layout::fixed(Border::Fixed, vec2(width, height))
    }

    fn ui(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let client = ui.max_rect();
        let bar = client.with_max_y(client.top() + menu::HEIGHT);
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

        // Ask first: the key that closes a menu must not reach the engine.
        let menu_was_open = menu::is_open(ui.ctx());

        match menu::bar(ui, bar, &menus, shell.active) {
            Some(Action::Copy) => self.copy(ui),
            Some(Action::About) => {
                let about = MessageBox::about("Calculator");
                shell.send(Command::Launch(Box::new(about)));
            }
            None => {}
        }

        if shell.active && !menu_was_open {
            self.handle_keys(ui);
        }

        let body = client.with_min_y(bar.bottom() + 1.0);
        theme::fill(ui.painter(), body, theme::FACE);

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
