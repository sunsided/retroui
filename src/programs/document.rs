//! New, Open, Save, Save As and Exit for programs that edit files.
//!
//! Nothing that would lose unsaved changes happens without asking first:
//!
//! ```mermaid
//! stateDiagram-v2
//!     [*] --> Changed: New, Open or Exit
//!     Changed --> Act: no changes
//!     Changed --> AskSave: unsaved changes
//!     AskSave --> Act: No
//!     AskSave --> Save: Yes
//!     AskSave --> [*]: Cancel
//!     Save --> SaveAs: no name yet
//!     SaveAs --> Act: written
//!     Save --> Act: written
//!     SaveAs --> [*]: Cancel
//!     Act --> [*]
//! ```

use super::{FileDialog, MessageBox};
use crate::{
    menu::Entry,
    program::{Closing, Command, Reply, Shell},
    storage,
};

/// What a program keeps in its files.
pub trait Content {
    /// Extension of the files, in lower case and without the dot.
    const EXTENSION: &'static str;
    /// Name of the program, for titles.
    const PROGRAM: &'static str;

    /// The contents as a file.
    fn encode(&self) -> String;

    /// Replaces the contents by those of a file.
    ///
    /// # Errors
    /// Describes the problem if the file is damaged. The contents are unchanged then.
    fn decode(&mut self, file: &str) -> Result<(), String>;

    /// Empties the contents.
    fn clear(&mut self);

    /// Whether there are changes since the last call of [`Content::mark_saved`].
    fn is_changed(&self) -> bool;

    /// Takes the current contents as saved.
    fn mark_saved(&mut self);
}

/// The entries of the File menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Start over.
    New,
    /// Open another file.
    Open,
    /// Save under the current name.
    Save,
    /// Save under a new name.
    SaveAs,
    /// Close the window.
    Exit,
}

impl Action {
    /// The File menu, with every action wrapped by `wrap`.
    pub fn menu<A>(wrap: fn(Self) -> A) -> Vec<Entry<A>> {
        vec![
            Entry::new("&New", wrap(Self::New)),
            Entry::new("&Open...", wrap(Self::Open)),
            Entry::new("&Save", wrap(Self::Save)).shortcut("Ctrl+S"),
            Entry::new("Save &As...", wrap(Self::SaveAs)),
            Entry::separator(),
            Entry::new("E&xit", wrap(Self::Exit)),
        ]
    }
}

/// The question the program waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Question {
    /// Whether to save the changes.
    SaveChanges,
    /// Which file to open.
    Open,
    /// Under which name to save.
    SaveAs,
}

/// The file behind the contents of a window.
#[derive(Default)]
pub struct Document {
    /// Name of the file, or `None` before it was first saved.
    name: Option<String>,
    /// The question that is open.
    question: Option<Question>,
    /// What to do once the changes are saved or given up.
    next: Option<Action>,
}

impl Document {
    /// Title of the window.
    pub fn title<C: Content>(&self) -> String {
        format!("{} - {}", C::PROGRAM, self.display_name())
    }

    /// Name of the file for titles and messages.
    fn display_name(&self) -> String {
        self.name
            .as_ref()
            .map_or_else(|| "(Untitled)".into(), |name| storage::display_name(name))
    }

    /// Starts an action. It may take several dialogs to finish it.
    pub fn run<C: Content>(&mut self, action: Action, content: &mut C, shell: &mut Shell) {
        match action {
            Action::Save => self.save(content, shell),
            Action::SaveAs => self.save_as::<C>(shell),
            Action::New | Action::Open | Action::Exit => {
                if content.is_changed() {
                    self.next = Some(action);
                    self.question = Some(Question::SaveChanges);
                    shell.ask(MessageBox::save_changes(C::PROGRAM, &self.display_name()));
                } else {
                    self.perform(action, content, shell);
                }
            }
        }
    }

    /// Answers a request to close the window.
    pub fn on_close<C: Content>(&mut self, content: &mut C, shell: &mut Shell) -> Closing {
        if !content.is_changed() {
            return Closing::Close;
        }

        self.run(Action::Exit, content, shell);

        Closing::Keep
    }

    /// Goes on with the answer of a dialog.
    pub fn on_reply<C: Content>(&mut self, reply: Reply, content: &mut C, shell: &mut Shell) {
        match (self.question.take(), reply) {
            (Some(Question::SaveChanges), Reply::Yes) => self.save(content, shell),
            (Some(Question::SaveChanges), Reply::No) => self.perform_next(content, shell),
            (Some(Question::SaveAs), Reply::File(name)) => self.write(name, content, shell),
            (Some(Question::Open), Reply::File(name)) => self.read(name, content, shell),
            _ => self.next = None,
        }
    }

    /// Does what would lose unsaved changes.
    fn perform<C: Content>(&mut self, action: Action, content: &mut C, shell: &mut Shell) {
        match action {
            Action::New => {
                content.clear();
                content.mark_saved();
                self.name = None;
            }
            Action::Open => {
                self.question = Some(Question::Open);
                shell.ask(FileDialog::open(C::EXTENSION));
            }
            Action::Exit => shell.send(Command::Dismiss(shell.window)),
            Action::Save | Action::SaveAs => {}
        }
    }

    /// Goes on with the action that was interrupted by saving, if any.
    fn perform_next<C: Content>(&mut self, content: &mut C, shell: &mut Shell) {
        if let Some(action) = self.next.take() {
            self.perform(action, content, shell);
        }
    }

    /// Saves under the current name, or asks for one.
    fn save<C: Content>(&mut self, content: &mut C, shell: &mut Shell) {
        match self.name.clone() {
            Some(name) => self.write(name, content, shell),
            None => self.save_as::<C>(shell),
        }
    }

    /// Asks for a new name.
    fn save_as<C: Content>(&mut self, shell: &mut Shell) {
        self.question = Some(Question::SaveAs);
        let name = match &self.name {
            Some(name) => name.clone(),
            None => format!("untitled.{}", C::EXTENSION),
        };
        shell.ask(FileDialog::save(C::EXTENSION, &name));
    }

    /// Writes the file. Only a success continues with what would lose the changes.
    fn write<C: Content>(&mut self, name: String, content: &mut C, shell: &mut Shell) {
        if let Err(problem) = storage::write(&name, &content.encode()) {
            self.next = None;
            report::<C>(format!("Cannot save {name}."), problem, shell);
            return;
        }

        content.mark_saved();
        self.name = Some(name);
        self.perform_next(content, shell);
    }

    /// Reads a file. The current contents stay if that fails.
    fn read<C: Content>(&mut self, name: String, content: &mut C, shell: &mut Shell) {
        let result = storage::read(&name)
            .and_then(|file| file.ok_or_else(|| "It does not exist any more.".into()))
            .and_then(|file| content.decode(&file));

        if let Err(problem) = result {
            report::<C>(format!("Cannot open {name}."), problem, shell);
            return;
        }

        content.mark_saved();
        self.name = Some(name);
    }
}

/// Tells the user why something failed.
fn report<C: Content>(summary: String, problem: String, shell: &mut Shell) {
    shell.ask(MessageBox::inform(C::PROGRAM, &[summary, problem]));
}
