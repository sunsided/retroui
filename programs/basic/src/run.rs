//! The running program inside of Visual Basic.

use basic_forms::{failure, session::Session};
use retroui_app::{
    Rect, Reply, System, Ui, WindowId,
    dialogs::MessageBox,
    windows::{self, Child, Windows},
};
use retroui_basic::{Image, Pause, Place};

use crate::ICON;

/// The program with its windows. Those of the [`Workshop`](crate::workshop::Workshop) are not there
/// in the meantime.
pub struct Run {
    /// The program.
    session: Session,
    /// The window of its form.
    windows: Windows<()>,
    /// The same one.
    form: WindowId,
    /// Whether the form was closed while the program did not get around to that.
    is_closed: bool,
}

/// The end of a program.
pub struct End {
    /// Why and where it has ended, unless it was its own wish.
    pub failure: Option<(MessageBox, Place)>,
}

impl Run {
    /// Opens the first form. Returns `None` if there is none.
    pub fn start(image: Image) -> Option<Self> {
        let session = Session::new(image)?;

        let child = Child {
            title: session.title(),
            icon: ICON,
            content: (),
        };
        let mut windows = windows::windows();
        let form = windows.open(child, session.layout(), None);

        Some(Self {
            session,
            windows,
            form,
            is_closed: false,
        })
    }

    /// Draws the form.
    pub fn show(&mut self, area: Rect, ui: &mut Ui) {
        let (session, mut resized) = (&mut self.session, None);
        let closing = ui.windows(area, &mut self.windows, |ui, ()| {
            resized = session.fit(ui.client().size());
            session.show(ui);
            session.advance_timers(ui);
        });

        if let Some(size) = resized {
            self.windows.resize(self.form, size);
        }
        if !closing.is_empty() {
            self.is_closed |= self.session.close();
        }
    }

    /// Runs the program for a while. Returns something once it is over.
    pub fn advance(&mut self, system: &mut System) -> Option<End> {
        if self.is_closed {
            return Some(End { failure: None });
        }

        let pause = self.session.advance(system);
        self.session.output.clear();
        if let Some(window) = self.windows.get_mut(self.form) {
            window.content.title = self.session.title();
        }

        match pause {
            Pause::Failed(fault, place) => {
                let message = failure(&self.session.title(), fault, place);
                Some(End {
                    failure: Some((message, place)),
                })
            }
            Pause::Ended | Pause::Break(_) => Some(End { failure: None }),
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
}
