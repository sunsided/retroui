//! Notepad: a plain text editor.

mod search;

use eframe::egui::{
    Align, Event, Frame, Id, Key, Margin, Modifiers, Ui, ViewportCommand, text::CCursor,
    text_edit::TextEditState, text_selection::CCursorRange, vec2,
};
use jiff::ZonedDateTime;

use super::{
    MessageBox, Prompt,
    document::{self, Content, Document},
};
use crate::{
    controls::{Bars, scroll_view},
    icons::Icon,
    menu::{self, Entry, Menu},
    program::{Border, Closing, Layout, Program, Reply, Shell},
    theme,
};

/// The entries of the menu bar.
#[derive(Clone, Copy)]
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

/// An editing command that is passed to the text field as if it came from the keyboard.
#[derive(Clone, Copy)]
enum Edit {
    /// Take back the last change.
    Undo,
    /// Move the selection to the clipboard.
    Cut,
    /// Copy the selection to the clipboard.
    Copy,
    /// Insert the clipboard.
    Paste,
    /// Delete the selection.
    Delete,
    /// Select everything.
    SelectAll,
}

impl Edit {
    /// Sends the command to the text field, which has to be drawn afterwards.
    fn send(self, ui: &Ui) {
        let key = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let event = match self {
            Self::Undo => key(Key::Z, Modifiers::COMMAND),
            Self::Cut => Event::Cut,
            Self::Copy => Event::Copy,
            Self::Delete => key(Key::Delete, Modifiers::NONE),
            Self::SelectAll => key(Key::A, Modifiers::COMMAND),
            Self::Paste => {
                ui.ctx().send_viewport_cmd(ViewportCommand::RequestPaste);
                return;
            }
        };

        ui.input_mut(|input| input.events.push(event));
    }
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
}

impl Notepad {
    /// The menu bar in its current state.
    fn menus(&self) -> [Menu<Action>; 4] {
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
                    // Browsers only hand out the clipboard for a real Ctrl+V.
                    edit("&Paste", Edit::Paste)
                        .shortcut("Ctrl+V")
                        .enabled(cfg!(not(target_arch = "wasm32"))),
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
    fn shortcut(ui: &Ui) -> Option<Action> {
        let pressed = |modifiers, key| ui.input_mut(|input| input.consume_key(modifiers, key));

        if pressed(Modifiers::COMMAND, Key::S) {
            Some(Action::File(document::Action::Save))
        } else if pressed(Modifiers::COMMAND, Key::F) {
            Some(Action::Find)
        } else if pressed(Modifiers::NONE, Key::F3) {
            Some(Action::FindNext)
        } else if pressed(Modifiers::NONE, Key::F5) {
            Some(Action::TimeDate)
        } else {
            None
        }
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, ui: &Ui, shell: &mut Shell) {
        match action {
            Action::File(action) => self.document.run(action, &mut self.text, shell),
            Action::Edit(edit) => edit.send(ui),
            Action::TimeDate => {
                let now = ZonedDateTime::now().strftime("%H:%M %Y-%m-%d").to_string();
                ui.input_mut(|input| input.events.push(Event::Text(now)));
            }
            Action::ToggleWrap => self.wrap = !self.wrap,
            Action::FindNext if !self.search.needle.is_empty() => self.search.pending = true,
            Action::Find | Action::FindNext => {
                self.search.asking = true;
                shell.ask(
                    Prompt::new("Find", "Find What:", &*self.search.needle)
                        .check_box("Match Case", self.search.match_case),
                );
            }
            Action::About => shell.ask(MessageBox::about("Notepad")),
        }
    }

    /// Selects the next match behind the cursor, or tells that there is none.
    fn find_next(&mut self, ui: &Ui, id: Id, shell: &mut Shell) {
        let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
        let start = state
            .cursor
            .char_range()
            .map_or(0, |range| range.as_sorted_char_range().end.into());
        let found = search::find(
            &self.text.current,
            &self.search.needle,
            start,
            self.search.match_case,
        );

        let Some(found) = found else {
            let needle = &self.search.needle;
            shell.ask(MessageBox::inform(
                "Notepad",
                &["Cannot find".into(), format!("\"{needle}\".")],
            ));
            return;
        };

        let range = CCursorRange::two(CCursor::new(found.start), CCursor::new(found.end));
        state.cursor.set_char_range(Some(range));
        state.store(ui.ctx(), id);
    }

    /// Draws the text with its scroll bars.
    fn show_text(&mut self, ui: &mut Ui, active: bool, shell: &mut Shell) {
        let id = ui.scope_id().with("text");
        let rect = ui.max_rect();

        if std::mem::take(&mut self.text.replaced) {
            TextEditState::default().store(ui.ctx(), id);
        }

        let searched = std::mem::take(&mut self.search.pending);
        if searched {
            self.find_next(ui, id, shell);
        }

        // Keep the focus, so that menus act on the selection.
        if active {
            ui.memory_mut(|memory| memory.request_focus(id));
        } else if !shell.active {
            // Answering a dialog by letter must not type into the text behind it.
            ui.memory_mut(|memory| memory.surrender_focus(id));
        }

        let horizontal = if self.wrap { Bars::Never } else { Bars::Always };
        scroll_view(ui, "scroll", rect, [horizontal, Bars::Always], |ui| {
            let view = ui.available_size();
            let width = if self.wrap { view.x } else { f32::INFINITY };
            let output = eframe::egui::TextEdit::multiline(&mut self.text.current)
                .id(id)
                .frame(Frame::NONE.inner_margin(Margin::symmetric(4, 2)))
                .min_size(view)
                .desired_width(width)
                .lock_focus(true)
                .interactive(active || !shell.active)
                .show(ui);

            if searched && let Some(range) = output.cursor_range {
                let cursor = output.galley.pos_from_cursor(range.primary);
                let place = cursor.translate(output.galley_pos.to_vec2());
                ui.scroll_to_rect(place.expand2(vec2(40.0, 0.0)), Some(Align::Center));
            }
        });
    }
}

impl Program for Notepad {
    fn title(&self) -> String {
        self.document.title::<Text>()
    }

    fn icon(&self) -> Icon {
        Icon::Notepad
    }

    fn layout(&self) -> Layout {
        Layout {
            border: Border::Sizable,
            client: vec2(440.0, 300.0),
            min_client: vec2(160.0, 100.0),
        }
    }

    fn ui(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let client = ui.max_rect();
        let bar = client.with_max_y(client.top() + menu::HEIGHT);
        let menu_was_open = menu::is_open(ui.ctx());
        let mut action = menu::bar(ui, bar, &self.menus(), shell.active);

        if shell.active && !menu_was_open {
            action = action.or_else(|| Self::shortcut(ui));
        }

        if let Some(action) = action {
            self.run(action, ui, shell);
        }

        let mut body = ui.new_child(
            eframe::egui::UiBuilder::new()
                .id_salt("body")
                .max_rect(client.with_min_y(bar.bottom() + 1.0)),
        );
        let active = shell.active && !menu::is_open(ui.ctx());
        theme::fill(body.painter(), body.max_rect(), theme::WHITE);
        self.show_text(&mut body, active, shell);
    }

    fn on_reply(&mut self, reply: Reply, shell: &mut Shell) {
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

        self.document.on_reply(reply, &mut self.text, shell);
    }

    fn on_close(&mut self, shell: &mut Shell) -> Closing {
        self.document.on_close(&mut self.text, shell)
    }
}
