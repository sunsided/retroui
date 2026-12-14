//! A subset of Visual Basic.
//!
//! [`compile`] turns source text into an [`Image`], and a [`Machine`] runs that. The machine never
//! waits: it returns a [`Pause`] when a dialog has to be answered, a breakpoint is reached, or it has
//! worked for long enough. Whoever runs it goes on later, as often as necessary.
//!
//! ```
//! use retroui_basic::{Machine, Moment, Outside, Pause, Source, compile};
//!
//! /// Keeps what the program prints.
//! #[derive(Default)]
//! struct Screen(String);
//!
//! impl Outside for Screen {
//!     fn print(&mut self, text: &str) {
//!         self.0.push_str(text);
//!     }
//!
//!     fn time(&mut self) -> Moment {
//!         Moment::default()
//!     }
//! }
//!
//! let text = "Sub Main ()\n  Debug.Print 6 * 7\nEnd Sub";
//! let image = compile(&[Source { text, line: 1, items: &[] }]).unwrap();
//!
//! let mut machine = Machine::new(image);
//! let main = machine.find(0, "main").unwrap();
//! machine.start(main, Vec::new()).unwrap();
//!
//! let mut screen = Screen::default();
//! assert_eq!(machine.run(1000, &mut screen), Pause::Idle);
//! assert_eq!(screen.0, " 42 \n");
//! ```
//!
//! What differs from Visual Basic: all sizes are in pixels, menus have no menus inside of them,
//! drawings have a limit, arcs are never filled, the events of the mouse do not know the keys that are
//! held, records contain no arrays, strings have no fixed length, and there is neither `Variant` nor a
//! type for money or dates. Files only contain text, are in no folders, and are written when they close.

#![forbid(unsafe_code)]

mod compiler;
mod fault;
pub mod image;
mod lexer;
mod machine;
pub mod object;
mod parser;
mod problem;
pub mod project;
mod syntax;
mod value;

pub use compiler::{Debugger, Item, Snippet, Source, compile, compile_for_debugger};
pub use fault::Fault;
pub use image::Image;
pub(crate) use machine::BEHIND;
pub use machine::{Machine, Moment, NotStarted, Outside, Pause, Place, Question, Reply, Step};
pub use object::Object;
pub use problem::{Position, Problem};
pub use project::Project;
pub use value::{Binary, Kind, MAX_TEXT, Unary, Value};

#[cfg(test)]
mod tests;
