//! The dialogs of `MsgBox` and `InputBox$`, and the one after an error.

use retroui_app::{
    Reply, System,
    dialogs::{Buttons, MessageBox, Prompt},
};
use retroui_basic::{Fault, Place, Question, Reply as Answer};

/// What the user is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    /// A message with these buttons.
    Message(Buttons),
    /// A question that is answered by a text.
    Input,
    /// An error. The program is over.
    Failure,
}

impl Dialog {
    /// Asks a question of the program, which has this `title`.
    pub fn ask(question: Question, title: &str, system: &mut System) -> Self {
        let or_usual = |own: &str| String::from(if own.is_empty() { title } else { own });

        match question {
            Question::Message { text, style, title } => {
                let lines: Vec<_> = text.lines().map(str::to_owned).collect();
                let buttons = buttons(style);
                system.open(MessageBox::ask(or_usual(&title), &lines, buttons));
                Self::Message(buttons)
            }
            Question::Input {
                text,
                title,
                suggestion,
            } => {
                system.open(Prompt::new(or_usual(&title), &*text, &*suggestion));
                Self::Input
            }
        }
    }

    /// Tells about an error that the program does not handle.
    pub fn fail(fault: Fault, place: Place, title: &str, system: &mut System) -> Self {
        let lines = [
            format!("Run-time error {}:", fault.0),
            fault.to_string(),
            format!("(Line {})", place.line),
        ];
        system.open(MessageBox::inform(title, &lines));

        Self::Failure
    }

    /// What the program gets to know.
    #[must_use]
    pub fn answer(self, reply: Reply) -> Answer {
        let (Self::Message(buttons), reply) = (self, &reply) else {
            return Answer::Text(match reply {
                Reply::Text { text, .. } => text,
                _ => String::new(),
            });
        };

        // The numbers are those of Visual Basic.
        Answer::Button(match (buttons, reply) {
            (Buttons::OkCancel, Reply::Yes) | (Buttons::Ok, _) => 1,
            (Buttons::AbortRetryIgnore, Reply::Dismissed) => 3,
            (Buttons::AbortRetryIgnore | Buttons::RetryCancel, Reply::Yes) => 4,
            (Buttons::AbortRetryIgnore, _) => 5,
            (Buttons::YesNoCancel | Buttons::YesNo, Reply::Yes) => 6,
            (Buttons::YesNoCancel, Reply::No) | (Buttons::YesNo, _) => 7,
            _ => 2,
        })
    }
}

/// The buttons for the type of a message. There is only one icon, and the first button always is the
/// one for Enter, so the rest of the number does not matter.
const fn buttons(style: i32) -> Buttons {
    match style & 7 {
        1 => Buttons::OkCancel,
        2 => Buttons::AbortRetryIgnore,
        3 => Buttons::YesNoCancel,
        4 => Buttons::YesNo,
        5 => Buttons::RetryCancel,
        _ => Buttons::Ok,
    }
}
