//! The dialogs to open a file and to save one under a new name.

use emath::vec2;

use super::{INFORMATION, MessageBox};
use crate::{
    Application, Border, Closing, FileQuery, Image, Key, Layout, Modifiers, Picked, Reply, System,
    Ui,
    elements::{button, column, label, list_box, row, space, text_field},
    files,
};

/// Asks for a file name. It answers with [`Reply::File`].
///
/// This is for those who run programs. Programs call [`System::ask_open`] and
/// [`System::ask_save`].
pub struct FileDialog {
    /// Which file to ask for.
    query: FileQuery,
    /// The existing files.
    files: Vec<String>,
    /// What is in the text field.
    name: String,
    /// Why the last attempt failed. Shown at the bottom.
    problem: String,
    /// The file that the user was asked whether to delete.
    deleting: Option<String>,
}

impl FileDialog {
    /// Reads the list of files.
    pub fn new(query: FileQuery, system: &mut System) -> Self {
        let (files, problem) = match system.list_files(&query.extension) {
            Ok(files) => (files, String::new()),
            Err(problem) => (Vec::new(), problem),
        };

        Self {
            name: query.save_as.clone().unwrap_or_default(),
            query,
            files,
            problem,
            deleting: None,
        }
    }

    /// Asks whether to delete the file in the text field.
    fn ask_delete(&mut self, system: &mut System) {
        let name = files::file_name(&self.name, &self.query.extension);
        self.deleting = name.and_then(|name| files::find(&self.files, &name).cloned());

        match &self.deleting {
            Some(file) => system.open(MessageBox::confirm(
                "Delete",
                &[format!("Delete {}?", files::display_name(file))],
            )),
            None => self.problem = "There is no such file.".into(),
        }
    }

    /// Deletes a file and shows those that are left.
    fn delete(&mut self, file: &str, system: &mut System) {
        let result = system
            .remove_file(file)
            .and_then(|()| system.list_files(&self.query.extension));

        match result {
            Ok(files) => {
                self.files = files;
                self.name.clear();
                self.problem.clear();
            }
            Err(problem) => self.problem = problem,
        }
    }

    /// Answers with the file in the text field, if it is suitable.
    fn confirm(&mut self, system: &mut System) {
        let Some(name) = files::file_name(&self.name, &self.query.extension) else {
            self.problem = "This is not a valid file name.".into();
            return;
        };

        let existing = files::find(&self.files, &name);

        match (existing, &self.query.save_as) {
            (Some(file), None) => system.reply(Reply::File(file.clone())),
            (None, None) => self.problem = format!("Cannot find {name}."),
            (Some(_), Some(_)) => system.open(MessageBox::confirm(
                "Save As",
                &[format!("{name} already exists."), "Replace it?".into()],
            )),
            (None, Some(_)) => system.reply(Reply::File(name)),
        }
    }

    /// The line of the file that is in the text field.
    fn selected(&self) -> Option<usize> {
        self.files.iter().position(|file| *file == self.name)
    }
}

/// What the user does.
#[derive(Clone)]
enum Message {
    /// Change the name.
    Name(String),
    /// Click a file.
    Pick(Picked),
    /// Answer with the name.
    Ok,
    /// Do not answer.
    Cancel,
    /// Delete the file.
    Delete,
}

impl Application for FileDialog {
    fn title(&self) -> String {
        match self.query.save_as {
            None => "Open".into(),
            Some(_) => "Save As".into(),
        }
    }

    fn icon(&self) -> Image {
        INFORMATION
    }

    fn layout(&self) -> Layout {
        Layout::fixed(Border::Dialog, vec2(310.0, 218.0))
    }

    fn ui(&mut self, ui: &mut Ui) {
        // Before the text field, which would swallow the keys.
        if let Some(index) = ui.step_selection(self.selected(), self.files.len()) {
            self.name.clone_from(&self.files[index]);
        }

        let key = if ui.pressed(Modifiers::NONE, Key::Enter) {
            Some(Message::Ok)
        } else if ui.pressed(Modifiers::NONE, Key::Escape) {
            Some(Message::Cancel)
        } else {
            None
        };

        let names = self.files.iter().map(String::as_str);
        let content = row([
            column([
                label("File Name:").height(20.0),
                text_field("name", self.name.as_str(), Message::Name),
                space().height(6.0),
                list_box("files", names, self.selected(), Message::Pick).height(136.0),
                space().height(4.0),
                label(self.problem.as_str()),
            ])
            .width(190.0),
            column([
                space().height(18.0),
                button("OK", Message::Ok).width(82.0),
                space().height(6.0),
                button("Cancel", Message::Cancel).width(82.0),
                space().height(6.0),
                button("Delete...", Message::Delete).width(82.0),
            ]),
        ])
        .gap(14.0)
        .padding(12.0, 8.0);

        for message in ui.show(ui.client(), content).into_iter().chain(key) {
            match message {
                Message::Name(name) => self.name = name,
                Message::Pick(picked) => {
                    self.name.clone_from(&self.files[picked.index]);
                    if picked.confirmed {
                        self.confirm(ui);
                    }
                }
                Message::Ok => self.confirm(ui),
                Message::Cancel => ui.reply(Reply::Dismissed),
                Message::Delete => self.ask_delete(ui),
            }
        }
    }

    /// This dialog asks whether to delete a file, or else whether to replace it.
    fn on_reply(&mut self, reply: Reply, system: &mut System) {
        let deleting = self.deleting.take();
        if reply != Reply::Yes {
            return;
        }

        if let Some(file) = deleting {
            self.delete(&file, system);
        } else if let Some(name) = files::file_name(&self.name, &self.query.extension) {
            let file = files::find(&self.files, &name).cloned();
            system.reply(Reply::File(file.unwrap_or(name)));
        }
    }

    fn on_close(&mut self, system: &mut System) -> Closing {
        system.reply(Reply::Dismissed);

        Closing::Keep
    }
}
