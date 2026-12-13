//! The running program inside of Visual Basic.

use basic_forms::{failure, session::Session};
use retroui_app::{
    Reply, System, Ui, Vec2, WindowId,
    dialogs::MessageBox,
    windows::{Child, Windows},
};
use retroui_basic::{Pause, Project};

use crate::{ICON, Pane};

/// The program with its window.
pub struct Run {
    /// The program.
    session: Session,
    /// The window of its form.
    window: WindowId,
    /// The size that the form wants for its window.
    resized: Option<Vec2>,
}

/// The end of a program.
pub struct End {
    /// Why it has ended, unless it was its own wish.
    pub message: Option<MessageBox>,
}

impl Run {
    /// Compiles a program and opens its first form.
    ///
    /// # Errors
    /// Describes the first problem in the text.
    pub fn start(text: &str, windows: &mut Windows<Pane>) -> Result<Self, String> {
        let image = Project::parse(text).and_then(|project| project.compile());
        let image = image.map_err(|problem| problem.to_string())?;
        let session = Session::new(image).ok_or("The first part must be a form.")?;

        let child = Child {
            title: session.title(),
            icon: ICON,
            content: Pane::Form,
        };
        let window = windows.open(child, session.layout(), None);

        Ok(Self {
            session,
            window,
            resized: None,
        })
    }

    /// Closes the window.
    pub fn end(self, windows: &mut Windows<Pane>) {
        windows.remove(self.window);
    }

    /// Draws the form.
    pub fn show(&mut self, ui: &mut Ui) {
        self.resized = self.session.fit(ui.client().size());
        self.session.show(ui);
        self.session.advance_timers(ui);
    }

    /// Runs the program for a while. Returns something once it is over.
    pub fn advance(&mut self, windows: &mut Windows<Pane>, system: &mut System) -> Option<End> {
        let pause = self.session.advance(system);
        self.session.output.clear();

        if let Some(window) = windows.get_mut(self.window) {
            window.content.title = self.session.title();
        }
        if let Some(size) = self.resized.take() {
            windows.resize(self.window, size);
        }

        match pause {
            Pause::Failed(fault, place) => Some(End {
                message: Some(failure(&self.session.title(), fault, place)),
            }),
            Pause::Ended | Pause::Break(_) => Some(End { message: None }),
            _ => None,
        }
    }

    /// Whether the user has to answer something first.
    pub const fn is_asking(&self) -> bool {
        self.session.is_asking()
    }

    /// Goes on with the answer of a dialog.
    pub fn answer(&mut self, reply: Reply) {
        self.session.answer(reply);
    }

    /// Lets the form close. Returns whether the program is over at once.
    pub fn close(&mut self) -> bool {
        self.session.close()
    }
}
