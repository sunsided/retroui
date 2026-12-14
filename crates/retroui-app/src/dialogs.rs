//! Dialogs that many programs need. Open them with [`System::open`](crate::System::open).

mod file_dialog;
mod message_box;
mod prompt;

pub use file_dialog::FileDialog;
pub use message_box::{Buttons, MessageBox};
pub use prompt::Prompt;

use crate::Image;

/// The blue "i" of message boxes.
pub const INFORMATION: Image = Image::new(include_str!("../assets/information.txt"));
