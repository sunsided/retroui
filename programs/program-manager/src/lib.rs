//! Program Manager: the shell, with program groups as windows inside of its own window.
//!
//! It is a program like any other and talks to the desktop with messages, see
//! [`SHELL`]. The desktop tells it all programs when it starts.

mod group;

use retroui_app::{
    Application, Border, Closing, Entry, Image, Key, Layout, Menu, Message, Modifiers, Reply,
    SHELL, System, Ui, WindowId,
    dialogs::MessageBox,
    vec2,
    windows::{self, Child, Window, Windows},
};

use group::{Group, Program};

/// A window full of icons.
pub const ICON: Image = Image::new(include_str!("../assets/program_manager.txt"));
/// A program group.
pub const GROUP: Image = Image::new(include_str!("../assets/group.txt"));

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
    /// Name of the desktop, once it is known.
    system: String,
}

impl Default for ProgramManager {
    fn default() -> Self {
        Self {
            groups: windows::windows(),
            minimize_on_use: false,
            arranged: false,
            system: String::new(),
        }
    }
}

impl ProgramManager {
    /// Puts a program into its group, which is opened if it is the first one.
    fn add(&mut self, program: Program, group: &str) {
        let groups = self.groups.by_age();
        let open = groups.iter().find(|window| window.content.title == group);

        if let Some(id) = open.map(|window| window.id())
            && let Some(window) = self.groups.get_mut(id)
        {
            window.content.content.add(program);
            return;
        }

        let layout = Layout {
            border: Border::Sizable,
            client: vec2(320.0, 160.0),
            min_client: vec2(90.0, 80.0),
        };
        let child = Child {
            title: group.into(),
            icon: GROUP,
            content: Group::new(program),
        };
        self.groups.open(child, layout, None);
        self.arranged = false;
    }

    /// The menu bar in its current state.
    fn menus(&self) -> [Menu<Action>; 4] {
        let active = self.groups.active().map(Window::id);
        let open = Entry::new("&Open", Action::Open)
            .shortcut("Enter")
            .enabled(active.is_some());
        let mut window = vec![
            Entry::new("&Cascade", Action::Cascade).shortcut("Shift+F5"),
            Entry::new("&Tile", Action::Tile).shortcut("Shift+F4"),
            Entry::separator(),
        ];
        window.extend(self.groups.by_age().into_iter().map(|group| {
            Entry::new(group.content.title.clone(), Action::Switch(group.id()))
                .checked(active == Some(group.id()))
        }));

        [
            Menu {
                title: "&File",
                entries: vec![
                    open,
                    Entry::separator(),
                    Entry::new(format!("E&xit {}...", self.system), Action::Exit),
                ],
            },
            Menu {
                title: "&Options",
                entries: vec![
                    Entry::new("&Minimize on Use", Action::ToggleMinimizeOnUse)
                        .checked(self.minimize_on_use),
                ],
            },
            Menu {
                title: "&Window",
                entries: window,
            },
            Menu {
                title: "&Help",
                entries: vec![Entry::new("&About Program Manager...", Action::About)],
            },
        ]
    }

    /// The menu action of a shortcut that was just pressed.
    fn shortcut(ui: &mut Ui) -> Option<Action> {
        if ui.pressed(Modifiers::SHIFT, Key::Function(5)) {
            Some(Action::Cascade)
        } else if ui.pressed(Modifiers::SHIFT, Key::Function(4)) {
            Some(Action::Tile)
        } else {
            None
        }
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, system: &mut System) {
        match action {
            Action::Open => {
                let number = self
                    .groups
                    .active()
                    .map(|group| group.content.content.selected());
                if let Some(number) = number {
                    self.start(number, system);
                }
            }
            Action::Exit => self.ask_exit(system),
            Action::ToggleMinimizeOnUse => self.minimize_on_use = !self.minimize_on_use,
            Action::Cascade => self.groups.cascade(),
            Action::Tile => self.groups.tile(),
            Action::Switch(group) => self.groups.switch_to(group),
            Action::About => system.about("Program Manager"),
        }
    }

    /// Lets the desktop start the program with this number.
    fn start(&self, number: usize, system: &mut System) {
        send(system, "run", &number.to_string());

        if self.minimize_on_use {
            system.minimize();
        }
    }

    /// Asks before ending the session.
    fn ask_exit(&self, system: &mut System) {
        let lines = [
            "This will end your".into(),
            format!("{} session.", self.system),
        ];

        system.open(MessageBox::confirm(format!("Exit {}", self.system), &lines));
    }
}

impl Application for ProgramManager {
    fn title(&self) -> String {
        "Program Manager".into()
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        Layout {
            border: Border::Sizable,
            client: vec2(480.0, 300.0),
            min_client: vec2(160.0, 100.0),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        if self.system.is_empty() {
            let version = ui.version();
            let name = version.split(' ').next().unwrap_or_default();
            name.clone_into(&mut self.system);
        }

        let (workspace, action) = ui.menu_bar(&self.menus());
        if let Some(action) = action.or_else(|| Self::shortcut(ui)) {
            self.run(action, ui);
        }

        let mut started = None;
        let closing = ui.windows(workspace, &mut self.groups, |ui, group| {
            started = started.or(group.show(ui));
        });

        // Groups never go away, they only shrink to an icon.
        for group in closing {
            self.groups.minimize(group);
        }

        if let Some(number) = started {
            self.start(number, ui);
        }

        if !self.arranged {
            self.arranged = true;
            self.groups.tile();
            ui.repaint_after(0.0);
        }
    }

    fn on_message(&mut self, message: Message, system: &mut System) {
        // Anyone can send messages, but only the desktop knows its programs.
        if message.topic == "program"
            && system.find(SHELL).first() == Some(&message.from)
            && let Some((program, group)) = message.text().and_then(Program::parse)
        {
            self.add(program, group);
        }
    }

    /// The only question with a choice is whether to end the session.
    fn on_reply(&mut self, reply: Reply, system: &mut System) {
        if reply == Reply::Yes {
            send(system, "exit", "");
        }
    }

    /// Closing the shell ends the session, so ask first.
    fn on_close(&mut self, system: &mut System) -> Closing {
        self.ask_exit(system);

        Closing::Keep
    }
}

/// Sends a message to the desktop.
fn send(system: &mut System, topic: &str, text: &str) {
    if let Some(shell) = system.find(SHELL).first() {
        // These messages are much shorter than the limit, which is the only problem there is.
        let _ = system.post(shell, topic, text);
    }
}
