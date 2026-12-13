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
//! Nothing ever waits for a message to arrive, and nobody tells when it is lost. Programs number
//! their topics, define by themselves what these mean, and must expect anything from others. To ask
//! for something, use a [`Method`](crate::Method), which has types and always gets an answer.
//!
//! [`Application::service`]: crate::Application::service
//! [`System::find`]: crate::System::find
//! [`System::post`]: crate::System::post

use serde::{Deserialize, Serialize};

/// How many bytes the data of a message may have.
pub const MAX_MESSAGE: usize = 64 << 10;

/// What a message is about. Every program gives its topics numbers of its choice:
///
/// ```
/// use retroui_app::Topic;
///
/// /// The price has changed.
/// const PRICE: Topic = Topic(0);
/// /// The market has closed.
/// const CLOSED: Topic = Topic(1);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Topic(pub u32);

/// A window, as seen by other windows.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Peer {
    /// Number of the window, which is never used again. Only the desktop needs it.
    pub window: u64,
    /// The name of the file without extension if the program was loaded from one. The desktop
    /// fills this in, so nobody can pose as someone else.
    pub module: Option<String>,
}

impl Peer {
    /// The desktop itself, which offers what is in [`shell`](crate::shell).
    pub const DESKTOP: Self = Self {
        window: u64::MAX,
        module: None,
    };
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
