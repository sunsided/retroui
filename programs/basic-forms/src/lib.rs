//! Runs compiled Visual Basic programs.
//!
//! [`Player`] is a program that shows the forms of an [`Image`] and runs the code behind them.
//! Everything about the forms is inside of the [`Machine`](retroui_basic::Machine); [`form`] draws that and passes on what the
//! user does. [`Session`] keeps both together, for Visual Basic as well.
//!
//! ```mermaid
//! sequenceDiagram
//!     loop every frame
//!         Player->>form: show
//!         form->>Machine: set, fire
//!         Player->>Machine: run with a budget
//!         Machine-->>Player: Pause
//!     end
//!     Player->>desktop: dialogs, windows, the next frame
//! ```

#![forbid(unsafe_code)]

pub mod dialog;
pub mod form;
pub mod session;
pub mod timers;

use std::{cell::RefCell, rc::Rc};

use retroui_app::{
    Align2, Application, Border, Closing, Color, Image as Icon, Layout, Reply, System, Ui,
    dialogs::MessageBox, vec2,
};
use retroui_basic::{Fault, Image, Pause, Place};

use session::{FORM, Session};

/// The icon of all programs: a form with a button.
pub const ICON: Icon = Icon::new(include_str!("../assets/icon.txt"));

/// Comes before every encoded program. Changes whenever the encoding does.
const VERSION: u8 = 1;

/// Encodes a program for [`Player::start`].
///
/// # Panics
/// Never, as all parts of a program can be encoded.
#[must_use]
pub fn encode(image: &Image) -> Vec<u8> {
    postcard::to_extend(image, vec![VERSION]).expect("programs can be encoded")
}

/// Decodes a program. Returns `None` if it is damaged, or was made for another version.
#[must_use]
pub fn decode(data: &[u8]) -> Option<Image> {
    let (VERSION, data) = data.split_first().map(|(version, data)| (*version, data))? else {
        return None;
    };

    postcard::from_bytes(data).ok()
}

/// The message about an error that the program does not handle.
#[must_use]
pub fn failure(title: &str, fault: Fault, place: Place) -> MessageBox {
    let lines = [
        format!("Run-time error {}:", fault.0),
        fault.to_string(),
        format!("(Line {})", place.line),
    ];

    MessageBox::inform(title, &lines)
}

/// What all windows of a compiled program share.
struct Shared {
    /// The program.
    session: Session,
    /// Whether the message about an error is open, after which the program is over.
    has_failed: bool,
}

impl Shared {
    /// Draws a form in its window.
    fn show(&mut self, form: u32, ui: &mut Ui) {
        let session = &mut self.session;
        if !session.has_window(form) {
            // The form was hidden before this window was there.
            ui.close();
            return;
        }

        if let Some(size) = session.fit(form, ui.client().size()) {
            ui.resize(size);
        }
        session.show(form, self.has_failed, ui);

        if ui.is_active()
            && let Some(dialog) = session.blocker(form)
        {
            ui.raise(dialog);
        }
    }
}

/// A window of a compiled program, which shows one of its forms.
pub struct Player {
    /// Index of the form.
    form: u32,
    /// The program, unless it is missing or damaged.
    shared: Option<Rc<RefCell<Shared>>>,
}

impl Player {
    /// Runs the program that was added to this module.
    pub fn start(system: &mut System) -> Self {
        let image = system.resource().and_then(|data| decode(&data));

        Self::new(image)
    }

    /// Runs a program, or tells that there is none.
    #[must_use]
    pub fn new(image: Option<Image>) -> Self {
        let session = image.and_then(Session::new);
        let shared = session.map(|session| Shared {
            session,
            has_failed: false,
        });

        Self {
            form: FORM,
            shared: shared.map(|shared| Rc::new(RefCell::new(shared))),
        }
    }

    /// Runs the program for a while, and does what it waits for.
    fn advance(&self, system: &mut System) {
        let Some(shared) = &self.shared else {
            return;
        };
        let Shared {
            session,
            has_failed,
        } = &mut *shared.borrow_mut();
        if *has_failed {
            return;
        }

        let pause = session.advance(system);
        // Nobody sees this in a finished program.
        session.output.clear();

        match pause {
            Pause::Failed(fault, place) => {
                *has_failed = true;
                system.open(failure(&session.title(FORM), fault, place));
            }
            // There is no debugger, so `Stop` is the end as well.
            Pause::Ended | Pause::Break(_) => end(session, system),
            _ => {
                let changes = session.update_windows();
                for form in changes.closed {
                    system.dismiss(form);
                }
                for form in changes.opened {
                    let window = Self {
                        form,
                        shared: Some(shared.clone()),
                    };
                    system.launch(form, window);
                }
            }
        }
    }
}

/// Closes all files and windows of a program.
fn end(session: &mut Session, system: &mut System) {
    // There is no window left for a message.
    let _ = session.close_files(system);
    for form in session.windows() {
        system.dismiss(form);
    }
}

impl Application for Player {
    fn title(&self) -> String {
        match &self.shared {
            Some(shared) => shared.borrow().session.title(self.form),
            None => "Visual Basic Runtime".into(),
        }
    }

    fn icon(&self) -> Icon {
        ICON
    }

    fn layout(&self) -> Layout {
        match &self.shared {
            Some(shared) => shared.borrow().session.layout(self.form),
            None => Layout::fixed(Border::Fixed, vec2(320.0, 80.0)),
        }
    }

    fn on_start(&mut self, system: &mut System) {
        self.advance(system);
    }

    fn ui(&mut self, ui: &mut Ui) {
        let Some(shared) = &self.shared else {
            let center = ui.client().center();
            let text = "This file contains no program.";
            ui.text(center, Align2::CENTER_CENTER, text, Color::BLACK);
            return;
        };

        shared.borrow_mut().show(self.form, ui);
        self.advance(ui);
    }

    fn on_reply(&mut self, reply: Reply, system: &mut System) {
        if let Some(shared) = &self.shared {
            let Shared {
                session,
                has_failed,
            } = &mut *shared.borrow_mut();
            if *has_failed {
                end(session, system);
                return;
            }
            session.answer(reply);
        }
        self.advance(system);
    }

    fn on_close(&mut self, system: &mut System) -> Closing {
        let Some(shared) = &self.shared else {
            return Closing::Close;
        };

        let is_stuck = shared.borrow_mut().session.close(self.form);
        if is_stuck {
            end(&mut shared.borrow_mut().session, system);
        } else {
            // A minimized window is not drawn.
            self.advance(system);
        }

        Closing::Keep
    }
}
