//! Messages between windows.
//!
//! A program offers a service by naming it in [`Application::service`]. Others find it with
//! [`System::find`], and send it messages with [`System::post`]. The receiver knows who sent a
//! message and can answer in the same way:
//!
//! ```mermaid
//! sequenceDiagram
//!     participant A as Program A
//!     participant B as Program B
//!     A->>B: post(peer, PRICE, "EUR")
//!     Note over B: on_message, in the next frame
//!     B->>A: post(message.from, PRICE, "1.08")
//!     B--xA: closed
//!     Note over A: on_disconnect
//! ```
//!
//! Nothing ever waits for a message to arrive. Programs number their own topics with
//! [`Topic::Custom`], define by themselves what these mean, and must expect anything from others.
//! The desktop itself offers the service [`SHELL`].
//!
//! [`Application::service`]: crate::Application::service
//! [`System::find`]: crate::System::find
//! [`System::post`]: crate::System::post

use serde::{Deserialize, Serialize};

/// The service of the desktop. It understands these topics:
///
/// | Topic | Data | Answer |
/// | --- | --- | --- |
/// | [`Topic::Programs`] | | [`Topic::Programs`] with the names of all programs, one per line |
/// | [`Topic::Groups`] | | [`Topic::Program`] for each program: its number, group and name, one per line, and then its icon, see [`Image`](crate::Image) |
/// | [`Topic::Run`] | the number or name of a program | [`Topic::Started`] or [`Topic::Refused`] with its name |
/// | [`Topic::Exit`] | | Ends the session. Only for programs that are a part of the desktop |
///
/// Before it runs something for a program that was loaded from a file, it asks the user. Once
/// the user refuses, it does not ask again for that program. Only the shell, which is Program
/// Manager, may do everything. It also gets the answer to [`Topic::Groups`] when it starts.
pub const SHELL: &str = "shell";

/// How many bytes the data of a message may have.
pub const MAX_MESSAGE: usize = 64 << 10;

/// The first number for topics of programs, like `WM_USER` in Windows. Those below belong to retroui.
const CUSTOM: usize = 0x400;

/// What a message is about. It travels as a number.
///
/// A program gives its own topics numbers of its choice:
///
/// ```
/// use retroui_app::Topic;
///
/// /// Asks for a price, or tells it.
/// const PRICE: Topic = Topic::Custom(0);
/// /// The market has closed.
/// const CLOSED: Topic = Topic::Custom(1);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "usize", into = "usize")]
#[non_exhaustive]
pub enum Topic {
    /// Asks for the names of all programs, or tells them.
    Programs,
    /// Asks for all programs with their groups.
    Groups,
    /// Describes a program.
    Program,
    /// Runs a program.
    Run,
    /// A program was started.
    Started,
    /// A program must not be started, or does not exist.
    Refused,
    /// Ends the session.
    Exit,
    /// A topic of retroui that this version does not know, with its number.
    Unknown(usize),
    /// A topic of a program, numbered from zero on. What it means is up to sender and receiver.
    Custom(usize),
}

impl Topic {
    /// Whether the number fits into 32 bits, which is all that a module can read.
    #[must_use]
    pub fn is_portable(self) -> bool {
        u32::try_from(usize::from(self)).is_ok()
    }
}

impl From<usize> for Topic {
    fn from(number: usize) -> Self {
        match number {
            1 => Self::Programs,
            2 => Self::Groups,
            3 => Self::Program,
            4 => Self::Run,
            5 => Self::Started,
            6 => Self::Refused,
            7 => Self::Exit,
            CUSTOM.. => Self::Custom(number - CUSTOM),
            _ => Self::Unknown(number),
        }
    }
}

impl From<Topic> for usize {
    fn from(topic: Topic) -> Self {
        match topic {
            Topic::Programs => 1,
            Topic::Groups => 2,
            Topic::Program => 3,
            Topic::Run => 4,
            Topic::Started => 5,
            Topic::Refused => 6,
            Topic::Exit => 7,
            Topic::Unknown(number) => number,
            Topic::Custom(number) => number.saturating_add(CUSTOM),
        }
    }
}

/// A window, as seen by other windows.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Peer {
    /// Number of the window, which is never used again. Only the desktop needs it.
    pub window: u64,
    /// The name of the file without extension if the program was loaded from one. The desktop
    /// fills this in, so nobody can pose as someone else.
    pub module: Option<String>,
}

/// Something that another window has sent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// Who sent it.
    pub from: Peer,
    /// What it is about.
    pub topic: Topic,
    /// The contents, whose format depends on the topic.
    pub data: Vec<u8>,
}

impl Message {
    /// The contents as text, if they are.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        std::str::from_utf8(&self.data).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every number survives, also those of topics that only a later version knows.
    #[test]
    fn topics_are_numbers() {
        for number in (0..2 * CUSTOM).chain([usize::MAX]) {
            assert_eq!(usize::from(Topic::from(number)), number);
        }

        assert_eq!(Topic::from(CUSTOM), Topic::Custom(0));
        assert_eq!(Topic::from(CUSTOM - 1), Topic::Unknown(CUSTOM - 1));
        assert!(Topic::Custom(5).is_portable());
        assert!(!Topic::Custom(usize::MAX).is_portable());
    }
}
