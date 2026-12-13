//! Everything a program for the retroui desktop needs.
//!
//! A program implements [`Application`]. The desktop owns the loop: it calls
//! [`Application::ui`] whenever the window has to be drawn or the user did something, and the
//! program answers by calling the methods of [`Ui`]. A program must never wait for anything, as
//! the whole desktop would wait with it.
//!
//! ```mermaid
//! flowchart TD
//!     program["impl Application"] --> elements["elements: rows and columns"]
//!     program --> ui["Ui: components, canvas, input"]
//!     elements --> ui
//!     ui -->|Request| host(["trait Host"])
//!     host -->|Answer| ui
//! ```
//!
//! There are three ways to fill a window, and they can be mixed:
//!
//! - [`elements`] arranges components in rows and columns that follow the size of the window.
//! - The methods of [`Ui`] put components at fixed rectangles.
//! - Other methods of [`Ui`] draw shapes, texts and images, and tell what the pointer does.
//!
//! Programs reach each other and the desktop in two ways: a call with [`System::call`] gets an
//! answer, a message with [`System::post`] does not. [`shell`] has what the desktop can do, and
//! [`tasks`] helps with several calls in a row.
//!
//! ```
//! use retroui_app::{Application, Border, Image, Layout, Ui, elements::{button, column, label}, vec2};
//!
//! /// Counts clicks.
//! #[derive(Default)]
//! struct Counter(u32);
//!
//! impl Application for Counter {
//!     fn title(&self) -> String {
//!         "Counter".into()
//!     }
//!
//!     fn icon(&self) -> Image {
//!         Image::new("04\n40")
//!     }
//!
//!     fn layout(&self) -> Layout {
//!         Layout::fixed(Border::Fixed, vec2(120.0, 80.0))
//!     }
//!
//!     fn ui(&mut self, ui: &mut Ui) {
//!         let text = format!("{} clicks", self.0);
//!         let content = column([label(text), button("More", 1)]).gap(8.0).padding(12.0, 12.0);
//!
//!         for more in ui.show(ui.client(), content) {
//!             self.0 += more;
//!         }
//!     }
//! }
//! ```

pub mod abi;
mod application;
mod call;
mod color;
pub mod dialogs;
pub mod document;
pub mod elements;
pub mod files;
#[cfg(target_arch = "wasm32")]
pub mod guest;
mod image;
mod input;
mod menu;
mod message;
mod random;
pub mod request;
pub mod shell;
mod system;
pub mod tasks;
mod ui;
pub mod windows;

pub use application::{Application, Closing, Reply};
pub use call::{CallError, CallId, Handled, Invocation, MAX_METHOD, Method, Response};
pub use color::Color;
pub use emath::{Align2, Pos2, Rect, Vec2, pos2, vec2};
pub use image::{Image, Pixels, TRANSPARENT};
pub use input::{Area, Cursor, Drag, Event, Interaction, Key, Modifiers, Pointer, Role, Sense};
pub use menu::{Entry, Menu};
pub use message::{MAX_MESSAGE, Message, Peer, Topic};
pub use random::Random;
pub use request::{Bars, Edit, LocalTime, Picked, TextArea, View};
pub use retroui_wm::{Border, Layout, WindowId};
pub use system::{Effect, FileQuery, Host, MAX_EFFECTS, System, invoke};
pub use ui::{Frame, LINE, MENU_HEIGHT, TEXT_HEIGHT, Ui, step};
