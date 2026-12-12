//! The dialogs to open a file and to save one under a new name.

use eframe::egui::{Align2, Key, Modifiers, Pos2, Rect, Ui, vec2};

use super::MessageBox;
use crate::{
    controls,
    icons::Icon,
    program::{Border, Closing, Layout, Program, Reply, Shell},
    storage, theme,
};

/// What the file is needed for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    /// It must exist.
    Open,
    /// It may exist, but is only replaced after asking.
    Save,
}

/// Asks for a file name. It answers with [`Reply::File`].
pub struct FileDialog {
    /// What the file is needed for.
    purpose: Purpose,
    /// Only files with this extension are shown.
    extension: &'static str,
    /// The existing files.
    files: Vec<String>,
    /// What is in the text field.
    name: String,
    /// Why the last attempt failed. Shown at the bottom.
    problem: String,
}

impl FileDialog {
    /// Asks for an existing file.
    pub fn open(extension: &'static str) -> Self {
        Self::new(Purpose::Open, extension, "")
    }

    /// Asks where to save, and suggests `name`.
    pub fn save(extension: &'static str, name: &str) -> Self {
        Self::new(Purpose::Save, extension, name)
    }

    /// Reads the list of files.
    fn new(purpose: Purpose, extension: &'static str, name: &str) -> Self {
        let (files, problem) = match storage::list(extension) {
            Ok(files) => (files, String::new()),
            Err(problem) => (Vec::new(), problem),
        };

        Self {
            purpose,
            extension,
            files,
            name: name.into(),
            problem,
        }
    }

    /// Answers with the file in the text field, if it is suitable.
    fn confirm(&mut self, shell: &mut Shell) {
        let Some(name) = storage::file_name(&self.name, self.extension) else {
            self.problem = "This is not a valid file name.".into();
            return;
        };

        let existing = storage::find(&self.files, &name);

        match self.purpose {
            Purpose::Open => match existing {
                Some(file) => shell.reply(Reply::File(file.clone())),
                None => self.problem = format!("Cannot find {name}."),
            },
            Purpose::Save if existing.is_some() => shell.ask(MessageBox::confirm(
                "Save As",
                &[format!("{name} already exists."), "Replace it?".into()],
            )),
            Purpose::Save => shell.reply(Reply::File(name)),
        }
    }

    /// Reads the keyboard before the text field does. Returns the answer, if any.
    fn keys(&mut self, ui: &Ui) -> Option<bool> {
        if let Some(index) = controls::step_selection(ui, self.selected(), self.files.len()) {
            self.name.clone_from(&self.files[index]);
        }

        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));

        if pressed(Key::Enter) {
            Some(true)
        } else if pressed(Key::Escape) {
            Some(false)
        } else {
            None
        }
    }

    /// The line of the file that is in the text field.
    fn selected(&self) -> Option<usize> {
        self.files.iter().position(|file| *file == self.name)
    }
}

/// Draws a line of text.
fn label(ui: &Ui, position: Pos2, text: &str) {
    ui.painter().text(
        position,
        Align2::LEFT_TOP,
        text,
        theme::system_font(),
        theme::BLACK,
    );
}

impl Program for FileDialog {
    fn title(&self) -> String {
        match self.purpose {
            Purpose::Open => "Open".into(),
            Purpose::Save => "Save As".into(),
        }
    }

    fn icon(&self) -> Icon {
        Icon::Group
    }

    fn layout(&self) -> Layout {
        Layout::fixed(Border::Dialog, vec2(310.0, 218.0))
    }

    fn ui(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let origin = ui.max_rect().min;
        let mut answer = if shell.active { self.keys(ui) } else { None };

        label(ui, origin + vec2(12.0, 8.0), "File Name:");
        label(ui, origin + vec2(12.0, 196.0), &self.problem);

        let field = Rect::from_min_size(origin + vec2(12.0, 28.0), vec2(190.0, 22.0));
        let id = ui.scope_id().with("name");
        controls::text_field(ui, id, field, &mut self.name, shell.active);

        let list = Rect::from_min_size(origin + vec2(12.0, 56.0), vec2(190.0, 136.0));
        let names = self.files.iter().map(String::as_str);
        let picked = controls::list_box(ui, "files", list, names, self.selected());
        if let Some(picked) = picked {
            self.name.clone_from(&self.files[picked.index]);
            if picked.confirmed {
                answer = Some(true);
            }
        }

        for (text, top, value) in [("OK", 26.0, true), ("Cancel", 58.0, false)] {
            let rect = Rect::from_min_size(origin + vec2(216.0, top), vec2(82.0, 26.0));
            let id = ui.scope_id().with(text);
            if theme::push_button(ui, id, rect, text, theme::BLACK).clicked() {
                answer = Some(value);
            }
        }

        match answer {
            Some(true) => self.confirm(shell),
            Some(false) => shell.reply(Reply::Dismissed),
            None => {}
        }
    }

    /// The only question this dialog asks is whether to replace the file.
    fn on_reply(&mut self, reply: Reply, shell: &mut Shell) {
        if reply == Reply::Yes
            && let Some(name) = storage::file_name(&self.name, self.extension)
        {
            let file = storage::find(&self.files, &name).cloned();
            shell.reply(Reply::File(file.unwrap_or(name)));
        }
    }

    fn on_close(&mut self, shell: &mut Shell) -> Closing {
        shell.reply(Reply::Dismissed);

        Closing::Keep
    }
}
