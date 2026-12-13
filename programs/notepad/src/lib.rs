//! Notepad: a plain text editor.

#![forbid(unsafe_code)]

mod search;

use retroui_app::{
    Application, Border, Closing, Edit, Entry, Image, Key, Layout, Menu, Modifiers, Reply, System,
    TextArea, Ui,
    dialogs::{MessageBox, Prompt},
    document::{self, Content, Document},
    vec2,
};

/// The icon of the program: a pad and a pencil.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// The entries of the menu bar.
#[derive(Clone)]
enum Action {
    /// An entry of the File menu.
    File(document::Action),
    /// Something the text field does by itself on a key press.
    Edit(Edit),
    /// Insert date and time at the cursor.
    TimeDate,
    /// Break lines at the window border or not.
    ToggleWrap,
    /// Ask for a text and search for it.
    Find,
    /// Search for the same text again.
    FindNext,
    /// Show the version.
    About,
}

/// The text with what is needed to find changes.
#[derive(Default)]
struct Text {
    /// The text as it is edited.
    current: String,
    /// The text as it is in the file.
    saved: String,
    /// Set when the text was replaced, so that cursor and undo history start over.
    replaced: bool,
}

impl Content for Text {
    const EXTENSION: &'static str = "txt";
    const PROGRAM: &'static str = "Notepad";

    fn encode(&self) -> String {
        self.current.clone()
    }

    fn decode(&mut self, file: &str) -> Result<(), String> {
        self.current = file.replace("\r\n", "\n");
        self.replaced = true;

        Ok(())
    }

    fn clear(&mut self) {
        self.current.clear();
        self.replaced = true;
    }

    fn is_changed(&self) -> bool {
        self.current != self.saved
    }

    fn mark_saved(&mut self) {
        self.saved.clone_from(&self.current);
    }
}

/// The question Notepad itself waits for. All others belong to the [`Document`].
#[derive(Default)]
struct Search {
    /// Whether the Find dialog is open.
    asking: bool,
    /// What to search for. Empty before the first search.
    needle: String,
    /// Whether upper and lower case are different.
    match_case: bool,
    /// Set until the text field is drawn and can select the next match.
    pending: bool,
}

/// The editor program.
#[derive(Default)]
pub struct Notepad {
    /// The text.
    text: Text,
    /// The file.
    document: Document,
    /// Whether long lines are broken at the window border.
    wrap: bool,
    /// The current search.
    search: Search,
    /// The selected characters.
    selection: [usize; 2],
    /// What the text field has to do next.
    edit: Option<Edit>,
}

impl Notepad {
    /// The menu bar in its current state.
    fn menus(&self, can_paste: bool) -> [Menu<Action>; 4] {
        let edit = |label, edit| Entry::new(label, Action::Edit(edit));

        [
            Menu {
                title: "&File",
                entries: document::Action::menu(Action::File),
            },
            Menu {
                title: "&Edit",
                entries: vec![
                    edit("&Undo", Edit::Undo).shortcut("Ctrl+Z"),
                    Entry::separator(),
                    edit("Cu&t", Edit::Cut).shortcut("Ctrl+X"),
                    edit("&Copy", Edit::Copy).shortcut("Ctrl+C"),
                    edit("&Paste", Edit::Paste)
                        .shortcut("Ctrl+V")
                        .enabled(can_paste),
                    edit("&Delete", Edit::Delete).shortcut("Del"),
                    Entry::separator(),
                    edit("Select &All", Edit::SelectAll).shortcut("Ctrl+A"),
                    Entry::new("Time/&Date", Action::TimeDate).shortcut("F5"),
                    Entry::new("&Word Wrap", Action::ToggleWrap).checked(self.wrap),
                ],
            },
            Menu {
                title: "&Search",
                entries: vec![
                    Entry::new("&Find...", Action::Find).shortcut("Ctrl+F"),
                    Entry::new("Find &Next", Action::FindNext)
                        .shortcut("F3")
                        .enabled(!self.search.needle.is_empty()),
                ],
            },
            Menu {
                title: "&Help",
                entries: vec![Entry::new("&About Notepad...", Action::About)],
            },
        ]
    }

    /// The menu action of a shortcut that the text field does not handle itself.
    fn shortcut(ui: &mut Ui) -> Option<Action> {
        let mut pressed = |modifiers, key| ui.pressed(modifiers, key);

        if pressed(Modifiers::COMMAND, Key::Char('S')) {
            Some(Action::File(document::Action::Save))
        } else if pressed(Modifiers::COMMAND, Key::Char('F')) {
            Some(Action::Find)
        } else if pressed(Modifiers::NONE, Key::Function(3)) {
            Some(Action::FindNext)
        } else if pressed(Modifiers::NONE, Key::Function(5)) {
            Some(Action::TimeDate)
        } else {
            None
        }
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, system: &mut System) {
        match action {
            Action::File(action) => self.document.run(action, &mut self.text, system),
            Action::Edit(edit) => self.edit = Some(edit),
            Action::TimeDate => {
                let now = system.time();
                let text = format!("{} {}", now.minutes(), now.date());
                self.edit = Some(Edit::Insert(text));
            }
            Action::ToggleWrap => self.wrap = !self.wrap,
            Action::FindNext if !self.search.needle.is_empty() => self.search.pending = true,
            Action::Find | Action::FindNext => {
                self.search.asking = true;
                system.open(
                    Prompt::new("Find", "Find What:", &*self.search.needle)
                        .check_box("Match Case", self.search.match_case),
                );
            }
            Action::About => system.about("Notepad"),
        }
    }

    /// The next match behind the cursor. Tells if there is none.
    fn find_next(&self, system: &mut System) -> Option<[usize; 2]> {
        let needle = &self.search.needle;
        let [_, start] = self.selection;
        let found = search::find(&self.text.current, needle, start, self.search.match_case);

        if found.is_none() {
            system.open(MessageBox::inform(
                "Notepad",
                &["Cannot find".into(), format!("\"{needle}\".")],
            ));
        }

        found.map(|found| [found.start, found.end])
    }
}

impl Application for Notepad {
    fn title(&self) -> String {
        self.document.title::<Text>()
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        Layout {
            border: Border::Sizable,
            client: vec2(440.0, 300.0),
            min_client: vec2(160.0, 100.0),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        let (body, action) = ui.menu_bar(&self.menus(ui.can_paste()));

        if let Some(action) = action.or_else(|| Self::shortcut(ui)) {
            self.run(action, ui);
        }

        let replaced = std::mem::take(&mut self.text.replaced);
        if replaced {
            self.selection = [0, 0];
        }

        let select = std::mem::take(&mut self.search.pending)
            .then(|| self.find_next(ui))
            .flatten();
        let (changed, selection) = ui.text_area(TextArea {
            id: 0,
            rect: body,
            text: &self.text.current,
            wrap: self.wrap,
            replaced,
            edit: self.edit.take(),
            select,
        });

        self.selection = selection;
        if let Some(text) = changed {
            self.text.current = text;
        }
    }

    fn on_reply(&mut self, reply: Reply, system: &mut System) {
        if std::mem::take(&mut self.search.asking) {
            if let Reply::Text { text, checked } = reply
                && !text.is_empty()
            {
                self.search = Search {
                    needle: text,
                    match_case: checked,
                    pending: true,
                    asking: false,
                };
            }
            return;
        }

        self.document.on_reply(reply, &mut self.text, system);
    }

    fn on_close(&mut self, system: &mut System) -> Closing {
        self.document.on_close(&mut self.text, system)
    }
}
