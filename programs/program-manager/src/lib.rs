//! Program Manager: the shell, with program groups as windows inside of its own window.
//!
//! It is a program like any other and lets the desktop do everything by calls, see [`shell`].

mod group;

use std::{collections::BTreeMap, fmt::Write as _};

use retroui_app::{
    Application, Border, CallId, Closing, Entry, Image, Key, Layout, Menu, Modifiers, Peer, Pos2,
    Reply, Response, System, Ui, WindowId,
    dialogs::MessageBox,
    pos2, shell, vec2,
    windows::{self, Child, Window, Windows},
};

use group::{Change, Group, Program};

/// A window full of icons.
pub const ICON: Image = Image::new(include_str!("../assets/program_manager.txt"));
/// A program group.
pub const GROUP: Image = Image::new(include_str!("../assets/group.txt"));

/// Keeps the places of icons that the user has arranged, one `group/program=x,y` per line.
const SETTINGS: &str = "progman.ini";

/// No icon is further away from the corner of its group, so that a damaged file cannot hide it.
const FAR: f32 = 4096.0;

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
    /// Line up the icons of the active group.
    ArrangeIcons,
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
    /// The saved places of icons by group and program, once they were read.
    places: Option<BTreeMap<String, Pos2>>,
    /// The call that returns the next programs.
    asked: Option<CallId>,
}

impl Default for ProgramManager {
    fn default() -> Self {
        Self {
            groups: windows::windows(),
            minimize_on_use: false,
            arranged: false,
            system: String::new(),
            places: None,
            asked: None,
        }
    }
}

impl ProgramManager {
    /// Asks the desktop for its programs, beginning with this number.
    fn ask_programs(&mut self, first: u32, system: &mut System) {
        self.asked = system.call(&Peer::DESKTOP, shell::PROGRAMS, &first).ok();
    }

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
            Entry::new("&Arrange Icons", Action::ArrangeIcons).enabled(active.is_some()),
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
            Action::ArrangeIcons => {
                if let Some(id) = self.groups.active().map(Window::id)
                    && let Some(window) = self.groups.get_mut(id)
                {
                    window.content.content.arrange();
                }
            }
            Action::Switch(group) => self.groups.switch_to(group),
            Action::About => system.about("Program Manager"),
        }
    }

    /// Lets the desktop start the program with this number.
    fn start(&self, number: u32, system: &mut System) {
        // If the program cannot run, the desktop tells that by itself.
        let _ = system.call(&Peer::DESKTOP, shell::RUN, &number);

        if self.minimize_on_use {
            system.minimize();
        }
    }

    /// Saves what the user has done to the icons of a group. Another desktop may have saved places
    /// in the meantime, so only those change that the user has touched here.
    fn save(&self, id: WindowId, change: Change, system: &mut System) {
        let Some(group) = self.groups.get(id) else {
            return;
        };
        let Child { title, content, .. } = &group.content;
        let mut places = load(system);

        for (index, (name, place)) in content.saved().enumerate() {
            let key = key(title, name);
            match place {
                Some(place) if change == Change::Moved(index) => {
                    places.insert(key, place);
                }
                Some(place) => {
                    places.entry(key).or_insert(place);
                }
                None => {
                    places.remove(&key);
                }
            }
        }

        let mut text = String::new();
        for (key, place) in places {
            let _ = writeln!(text, "{key}={},{}", place.x, place.y);
        }

        // Without storage the icons only stay until the end of the session.
        let _ = system.write_file(SETTINGS, &text);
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
            client: vec2(632.0, 372.0),
            min_client: vec2(160.0, 100.0),
        }
    }

    fn on_start(&mut self, system: &mut System) {
        self.ask_programs(0, system);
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

        let ids: Vec<_> = self.groups.by_age().into_iter().map(Window::id).collect();
        for id in ids {
            let group = self.groups.get_mut(id);
            if let Some(change) = group.and_then(|group| group.content.content.take_change()) {
                self.save(id, change, ui);
            }
        }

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

    fn on_response(&mut self, response: Response, system: &mut System) {
        if Some(response.id) != self.asked {
            return;
        }
        let programs = response.result(shell::PROGRAMS).unwrap_or_default();

        // There may be more, and the last answer is empty.
        if let Some(last) = programs.last() {
            self.ask_programs(last.id + 1, system);
        }

        for program in programs {
            let group = program.group.clone();
            let places = self.places.get_or_insert_with(|| load(system));
            let place = places.get(&key(&group, &program.name)).copied();
            self.add(Program::new(program, place), &group);
        }
    }

    /// The only question with a choice is whether to end the session.
    fn on_reply(&mut self, reply: Reply, system: &mut System) {
        if reply == Reply::Yes {
            let _ = system.call(&Peer::DESKTOP, shell::EXIT, &());
        }
    }

    /// Closing the shell ends the session, so ask first.
    fn on_close(&mut self, system: &mut System) -> Closing {
        self.ask_exit(system);

        Closing::Keep
    }
}

/// Identifies an icon in the settings.
fn key(group: &str, program: &str) -> String {
    format!("{group}/{program}")
}

/// The saved places of icons. Damaged lines are ignored.
fn load(system: &mut System) -> BTreeMap<String, Pos2> {
    let text = system.read_file(SETTINGS).ok().flatten();

    text.unwrap_or_default().lines().filter_map(parse).collect()
}

/// A line of the settings.
fn parse(line: &str) -> Option<(String, Pos2)> {
    let (key, place) = line.rsplit_once('=')?;
    let (x, y) = place.split_once(',')?;
    let [x, y] = [x, y].map(|number| number.parse().ok().filter(|n| (0.0..=FAR).contains(n)));

    Some((key.into(), pos2(x?, y?)))
}
