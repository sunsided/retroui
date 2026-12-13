//! A window full of program icons.

use retroui_app::{Bars, Image, Key, Modifiers, Rect, Ui, pos2, vec2, windows::ICON_CELL};

/// Space between the border and the icons.
const MARGIN: f32 = 4.0;

/// A program that can be started.
pub struct Program {
    /// Its number at the desktop.
    number: usize,
    /// Label below the icon.
    name: String,
    /// The icon.
    icon: Image,
}

impl Program {
    /// Reads the message `program` of the desktop, see [`SHELL`](retroui_app::SHELL). Also returns
    /// the name of the group.
    pub fn parse(text: &str) -> Option<(Self, &str)> {
        let mut lines = text.splitn(4, '\n');
        let number = lines.next()?.parse().ok()?;
        let group = lines.next()?;
        let name = lines.next()?.into();
        let icon = lines.next()?.to_owned().into();

        Some((Self { number, name, icon }, group))
    }
}

/// The contents of a program group.
pub struct Group {
    /// The programs. Never empty.
    programs: Vec<Program>,
    /// Index of the highlighted program.
    selected: usize,
}

impl Group {
    /// A group with its first program.
    pub fn new(program: Program) -> Self {
        Self {
            programs: vec![program],
            selected: 0,
        }
    }

    /// Adds a program at the end.
    pub fn add(&mut self, program: Program) {
        self.programs.push(program);
    }

    /// Number of the highlighted program.
    pub fn selected(&self) -> usize {
        self.programs[self.selected].number
    }

    /// Draws the group. Returns the number of the program to start.
    pub fn show(&mut self, ui: &mut Ui) -> Option<usize> {
        let mut columns = 1;
        let mut right = MARGIN + 2.0 * ICON_CELL.x;
        while right <= ui.client().right() {
            columns += 1;
            right += ICON_CELL.x;
        }

        let by_key = self.handle_keys(ui, columns);
        let by_click = self.show_icons(ui, columns);

        by_key.or(by_click)
    }

    /// Moves the highlight with the arrow keys and starts a program with Enter.
    fn handle_keys(&mut self, ui: &mut Ui, columns: usize) -> Option<usize> {
        let mut pressed = |key| ui.pressed(Modifiers::NONE, key);
        let last = self.programs.len() - 1;

        if pressed(Key::ArrowRight) {
            self.selected = (self.selected + 1).min(last);
        }

        if pressed(Key::ArrowLeft) {
            self.selected = self.selected.saturating_sub(1);
        }

        if pressed(Key::ArrowDown) && self.selected + columns <= last {
            self.selected += columns;
        }

        if pressed(Key::ArrowUp) && self.selected >= columns {
            self.selected -= columns;
        }

        pressed(Key::Enter).then(|| self.selected())
    }

    /// Draws the icons in rows of `columns`. Returns the number of the one with a double click.
    fn show_icons(&mut self, ui: &mut Ui, columns: usize) -> Option<usize> {
        let rows = self.programs.chunks(columns);
        let height = rows.clone().fold(MARGIN, |height, _| height + ICON_CELL.y);
        let bars = [Bars::Never, Bars::Auto];
        let view = ui.scroll("icons", ui.client(), vec2(1.0, height), bars);
        ui.clip(Some(view.visible));

        let mut started = None;
        let mut selected = self.selected;
        let mut top = view.origin.y + MARGIN;

        for (row, programs) in rows.enumerate() {
            let mut left = view.origin.x + MARGIN;

            for (column, program) in programs.iter().enumerate() {
                let index = row * columns + column;
                let cell = Rect::from_min_size(pos2(left, top), ICON_CELL);
                let is_selected = ui.is_active() && index == self.selected;
                let icon = ui.icon(index, cell, &program.icon, &program.name, is_selected);

                if icon.clicked() {
                    selected = index;
                }

                if icon.clicks == 2 {
                    started = Some(program.number);
                }

                left = cell.right();
            }

            top += ICON_CELL.y;
        }

        self.selected = selected;
        ui.clip(None);

        started
    }
}
