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
//!     A->>B: post(peer, "price", "EUR")
//!     Note over B: on_message, in the next frame
//!     B->>A: post(message.from, "price", "1.08")
//!     B--xA: closed
//!     Note over A: on_disconnect
//! ```
//!
//! Nothing ever waits for a message to arrive. Programs define by themselves what their topics
//! mean, and must expect anything from others. The desktop itself offers the service [`SHELL`].
//!
//! [`Application::service`]: crate::Application::service
//! [`System::find`]: crate::System::find
//! [`System::post`]: crate::System::post

use serde::{Deserialize, Serialize};

/// The service of the desktop. It understands these topics:
///
/// | Topic | Data | Answer |
/// | --- | --- | --- |
/// | `programs` | | `programs` with the names of all programs, one per line |
/// | `groups` | | `program` for each program: its number, group and name, one per line, and then its icon, see [`Image`](crate::Image) |
/// | `run` | the number or name of a program | `started` or `refused` with its name |
/// | `exit` | | Ends the session. Only for programs that are a part of the desktop |
///
/// Before it runs something for a program that was loaded from a file, it asks the user. Once
/// the user refuses, it does not ask again for that program. Only the shell, which is Program
/// Manager, may do everything. It also gets the answer to `groups` when it starts.
pub const SHELL: &str = "shell";

/// How many bytes topic and data of a message may have together.
pub const MAX_MESSAGE: usize = 64 << 10;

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
    pub topic: String,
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
