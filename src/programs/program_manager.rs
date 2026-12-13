//! Program Manager: the shell, with program groups as windows inside of its own window.

use std::borrow::Cow;

use eframe::egui::{Key, Modifiers, Rect, Sense, Ui, pos2, vec2};

use retroui_wm::{Window, WindowId};

use retroui_app::{Bars, Image, dialogs::MessageBox};

use super::{ACCESSORIES, Entry, GAMES};
use crate::{
    controls,
    frame::{self, Host, Windows},
    hosted::Hosted,
    icons,
    menu::{self, Entry as MenuEntry, Menu},
    program::{Border, Closing, Command, Layout, Program, Reply, Shell},
};

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Start the selected program.
    Open,
    /// End the session.
    Exit,
    /// Turn [`ProgramManager::minimize_on_use`] on or off.
    ToggleMinimizeOnUse,
    /// Stack the groups.
    Cascade,
    /// Lay the groups out side by side.
    Tile,
    /// Activate a group.
    Switch(WindowId),
    /// Show the version.
    About,
}

/// The program that starts all others.
pub struct ProgramManager {
    /// The program groups.
    groups: Windows<Group>,
    /// Whether starting a program minimizes this window.
    minimize_on_use: bool,
    /// Whether the groups got their places, which needs the size of the window.
    arranged: bool,
}

impl ProgramManager {
    /// Opens all groups.
    pub fn new(applications: Vec<Entry>) -> Self {
        let mut groups = frame::windows();

        for (name, entries) in [
            ("Applications", applications.into()),
            ("Games", GAMES.into()),
            ("Accessories", ACCESSORIES.into()),
        ] {
            let entries: Cow<'static, [Entry]> = entries;
            if entries.is_empty() {
                continue;
            }

            let group = Group {
                name,
                entries,
                selected: 0,
            };
            frame::open(&mut groups, Box::new(group), None);
        }

        Self {
            groups,
            minimize_on_use: false,
            arranged: false,
        }
    }

    /// The menu bar in its current state.
    fn menus(&self) -> [Menu<'static, Action>; 4] {
        let open = MenuEntry::new("&Open", Action::Open)
            .shortcut("Enter")
            .enabled(self.groups.active().is_some());
        let mut window = vec![
            MenuEntry::new("&Cascade", Action::Cascade).shortcut("Shift+F5"),
            MenuEntry::new("&Tile", Action::Tile).shortcut("Shift+F4"),
            MenuEntry::separator(),
        ];
        let active = self.groups.active().map(Window::id);
        window.extend(self.groups.by_age().into_iter().map(|group| {
            MenuEntry::new(group.content.name, Action::Switch(group.id()))
                .checked(active == Some(group.id()))
        }));

        [
            Menu {
                title: "&File",
                entries: vec![
                    open,
                    MenuEntry::separator(),
                    MenuEntry::new(
                        concat!("E&xit ", env!("CARGO_PKG_NAME"), "..."),
                        Action::Exit,
                    ),
                ],
            },
            Menu {
                title: "&Options",
                entries: vec![
                    MenuEntry::new("&Minimize on Use", Action::ToggleMinimizeOnUse)
                        .checked(self.minimize_on_use),
                ],
            },
            Menu {
                title: "&Window",
                entries: window,
            },
            Menu {
                title: "&Help",
                entries: vec![MenuEntry::new("&About Program Manager...", Action::About)],
            },
        ]
    }

    /// The menu action of a shortcut that was just pressed.
    fn shortcut(ui: &Ui) -> Option<Action> {
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::SHIFT, key));

        if pressed(Key::F5) {
            Some(Action::Cascade)
        } else if pressed(Key::F4) {
            Some(Action::Tile)
        } else {
            None
        }
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, shell: &mut Shell) {
        match action {
            Action::Open => {
                if let Some(group) = self.groups.active_mut() {
                    group.content.start_selected(shell);
                }
            }
            Action::Exit => shell.ask(exit_dialog()),
            Action::ToggleMinimizeOnUse => self.minimize_on_use = !self.minimize_on_use,
            Action::Cascade => self.groups.cascade(),
            Action::Tile => self.groups.tile(),
            Action::Switch(group) => self.groups.switch_to(group),
            Action::About => shell.ask(about_dialog()),
        }
    }
}

impl Program for ProgramManager {
    fn title(&self) -> String {
        "Program Manager".into()
    }

    fn icon(&self) -> Image {
        icons::PROGRAM_MANAGER
    }

    fn layout(&self) -> Layout {
        Layout {
            border: Border::Sizable,
            client: vec2(480.0, 300.0),
            min_client: vec2(160.0, 100.0),
        }
    }

    fn ui(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let client = ui.max_rect();
        let bar = client.with_max_y(client.top() + menu::HEIGHT);
        let mut action = menu::bar(ui, bar, &self.menus(), shell.active);

        if shell.active {
            action = action.or_else(|| Self::shortcut(ui));
        }

        let before = shell.commands.len();

        if let Some(action) = action {
            self.run(action, shell);
        }

        let workspace = client.with_min_y(bar.bottom() + 1.0);
        ui.shrink_clip_rect(workspace);
        frame::show(&mut self.groups, ui, workspace, Host::Window, shell);

        if !self.arranged {
            self.arranged = true;
            self.groups.tile();
            ui.ctx().request_repaint();
        }

        let started = shell.commands[before..]
            .iter()
            .any(|command| matches!(command, Command::Launch(_)));

        if started && self.minimize_on_use {
            shell.send(Command::Minimize(shell.window));
        }
    }

    /// The only question with a choice is whether to end the session.
    fn on_reply(&mut self, reply: Reply, shell: &mut Shell) {
        if reply == Reply::Yes {
            shell.send(Command::Exit);
        }
    }

    /// Closing the shell ends the session, so ask first.
    fn on_close(&mut self, shell: &mut Shell) -> Closing {
        shell.ask(exit_dialog());

        Closing::Keep
    }
}

/// Asks before ending the session.
fn exit_dialog() -> Hosted<MessageBox> {
    let lines = [
        "This will end your".into(),
        concat!(env!("CARGO_PKG_NAME"), " session.").into(),
    ];
    let dialog = MessageBox::confirm(concat!("Exit ", env!("CARGO_PKG_NAME")), &lines);

    Hosted::new(Box::new(dialog))
}

/// Shows name and version.
fn about_dialog() -> Hosted<MessageBox> {
    let version = concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION"));
    let lines = ["Program Manager".into(), version.into()];

    Hosted::new(Box::new(MessageBox::inform(
        "About Program Manager",
        &lines,
    )))
}

/// A window full of program icons.
struct Group {
    /// Title of the window.
    name: &'static str,
    /// The programs. Never empty.
    entries: Cow<'static, [Entry]>,
    /// Index of the highlighted program.
    selected: usize,
}

impl Group {
    /// Starts the highlighted program.
    fn start_selected(&self, shell: &mut Shell) {
        shell.send(self.entries[self.selected].start.command());
    }

    /// Moves the highlight with the arrow keys and starts a program with Enter.
    fn handle_keys(&mut self, ui: &Ui, columns: usize, shell: &mut Shell) {
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let last = self.entries.len() - 1;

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

        if pressed(Key::Enter) {
            self.start_selected(shell);
        }
    }

    /// Draws the icons in rows of `columns`.
    fn show_icons(&mut self, ui: &mut Ui, columns: usize, shell: &mut Shell) {
        let origin = ui.max_rect().min;
        let mut top = origin.y + 4.0;

        let entries = self.entries.clone();
        for (row, entries) in entries.chunks(columns).enumerate() {
            let mut left = origin.x + 4.0;

            for (column, entry) in entries.iter().enumerate() {
                let index = row * columns + column;
                let cell = Rect::from_min_size(pos2(left, top), icons::CELL);
                let id = ui.scope_id().with((row * columns + column, &*entry.name));
                let selected = shell.active && index == self.selected;
                let response = icons::labelled(ui, id, cell, &entry.icon, &entry.name, selected);

                if response.clicked() {
                    self.selected = index;
                }

                if response.double_clicked() {
                    self.start_selected(shell);
                }

                left = cell.right();
            }

            top += icons::CELL.y;
        }

        ui.allocate_rect(
            Rect::from_min_max(origin, pos2(origin.x + 1.0, top)),
            Sense::hover(),
        );
    }
}

impl Program for Group {
    fn title(&self) -> String {
        self.name.into()
    }

    fn icon(&self) -> Image {
        icons::GROUP
    }

    fn layout(&self) -> Layout {
        Layout {
            border: Border::Sizable,
            client: vec2(320.0, 160.0),
            min_client: vec2(90.0, 80.0),
        }
    }

    fn ui(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let mut columns = 1;
        let mut right = ui.max_rect().left() + 4.0 + 2.0 * icons::CELL.x;
        while right <= ui.max_rect().right() {
            columns += 1;
            right += icons::CELL.x;
        }

        if shell.active && !menu::is_open(ui.ctx()) {
            self.handle_keys(ui, columns, shell);
        }

        let client = ui.max_rect();
        let bars = [Bars::Never, Bars::Auto];
        controls::scroll_view(ui, "icons", client, bars, |ui| {
            self.show_icons(ui, columns, shell);
        });
    }

    /// Groups never go away, they only shrink to an icon.
    fn on_close(&mut self, _shell: &mut Shell) -> Closing {
        Closing::Minimize
    }
}
