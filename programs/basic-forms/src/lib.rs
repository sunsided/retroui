//! Runs compiled Visual Basic programs.
//!
//! [`Player`] is a program that shows the first form of an [`Image`] and runs the code behind it.
//! Everything about the form is inside of the [`Machine`](retroui_basic::Machine); [`form`] draws that and passes on what the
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
//!     Player->>desktop: dialogs, closing, the next frame
//! ```

#![forbid(unsafe_code)]

pub mod dialog;
pub mod form;
pub mod session;
pub mod timers;

use retroui_app::{
    Align2, Application, Border, Closing, Color, Image as Icon, Layout, Reply, System, Ui,
    dialogs::MessageBox, vec2,
};
use retroui_basic::{Fault, Image, Pause, Place};

use session::Session;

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

/// A compiled program in its window.
pub struct Player {
    /// The program, unless it is missing or damaged.
    session: Option<Session>,
    /// Whether the message about an error is open, after which the program is over.
    has_failed: bool,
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
        Self {
            session: image.and_then(Session::new),
            has_failed: false,
        }
    }

    /// Runs the program for a while, and does what it waits for.
    fn advance(&mut self, system: &mut System) {
        let Some(session) = &mut self.session else {
            return;
        };
        if self.has_failed {
            return;
        }

        let pause = session.advance(system);
        // Nobody sees this in a finished program.
        session.output.clear();

        match pause {
            Pause::Failed(fault, place) => {
                self.has_failed = true;
                system.open(failure(&session.title(), fault, place));
            }
            // There is no debugger, so `Stop` is the end as well.
            Pause::Ended | Pause::Break(_) => system.close(),
            _ => {}
        }
    }
}

impl Application for Player {
    fn title(&self) -> String {
        let title = self.session.as_ref().map(Session::title);

        title.unwrap_or_else(|| "Visual Basic Runtime".into())
    }

    fn icon(&self) -> Icon {
        ICON
    }

    fn layout(&self) -> Layout {
        match &self.session {
            Some(session) => session.layout(),
            None => Layout::fixed(Border::Fixed, vec2(320.0, 80.0)),
        }
    }

    fn on_start(&mut self, system: &mut System) {
        self.advance(system);
    }

    fn ui(&mut self, ui: &mut Ui) {
        let Some(session) = &mut self.session else {
            let center = ui.client().center();
            let text = "This file contains no program.";
            ui.text(center, Align2::CENTER_CENTER, text, Color::BLACK);
            return;
        };

        if let Some(size) = session.fit(ui.client().size()) {
            ui.resize(size);
        }
        session.show(ui);
        session.advance_timers(ui);

        self.advance(ui);
    }

    fn on_reply(&mut self, reply: Reply, system: &mut System) {
        if self.has_failed {
            system.close();
            return;
        }

        if let Some(session) = &mut self.session {
            session.answer(reply);
        }
        self.advance(system);
    }

    fn on_close(&mut self, system: &mut System) -> Closing {
        if self.session.as_mut().is_none_or(Session::close) {
            return Closing::Close;
        }
        self.advance(system);

        Closing::Keep
    }
}
