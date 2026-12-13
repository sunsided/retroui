//! Window management without a GUI.
//!
//! A [`Manager`] knows which windows there are, where they are, which one is active and what
//! happens when the user drags, minimizes or tiles them. It neither draws nor reads input, so it
//! works below any frontend: in every frame, or after every event, the frontend reports what the
//! user did and draws what [`Manager::visible`] and [`Manager::minimized`] return.
//!
//! ```mermaid
//! flowchart LR
//!     input -->|"window_at, raise, drag, ..."| Manager
//!     Manager -->|"visible, minimized, outlines"| drawing
//! ```
//!
//! The content of the windows can be of any type. All coordinates are relative to the top left
//! corner of the area that the windows live on. Nothing stops a window from containing an area
//! with a manager of its own.
//!
//! The manager is responsive without resize events. A window remembers the rectangle the user
//! gave it and the size of the area back then. While the area has another size, the window keeps
//! its share of the free space on both sides: at an edge it sticks to that edge, in the centre it
//! stays centred. If necessary, it also shrinks. With the old size of the area it is back at its
//! old place.
//!
//! Edges are magnetic: a dragged window snaps to the area and to other windows. Windows that touch
//! are attached, and follow the area as one. If they reach from one side of it to the other, they
//! are stretched with it. Dragging the border between them resizes both, and dragging a window
//! away detaches it. Whenever a group changes, its windows are taken as placed where they are at
//! that moment, and no longer return to older places.
//!
//! ```
//! use emath::{pos2, vec2};
//! use retroui_wm::{Border, Grip, Layout, Manager, Metrics};
//!
//! let mut windows = Manager::new(Metrics {
//!     caption: 18.0,
//!     caption_line: 1.0,
//!     sizable_border: 4.0,
//!     fixed_border: 1.0,
//!     dialog_border: 5.0,
//!     icon: vec2(76.0, 72.0),
//!     magnet: 8.0,
//! });
//! windows.set_area(vec2(800.0, 600.0));
//! let editor = windows.open("text", Layout::fixed(Border::Sizable, vec2(300.0, 200.0)), None);
//! let before = windows.visible()[0].rect;
//!
//! // The user grabs the title bar, moves the pointer and lets go.
//! assert_eq!(windows.window_at(before.center()), Some(editor));
//! windows.drag(editor, Grip::Caption, vec2(50.0, 30.0));
//! windows.drop_dragged();
//!
//! let window = &windows.visible()[0];
//! assert!(window.active);
//! assert_eq!(window.rect, before.translate(vec2(50.0, 30.0)));
//! ```
#![forbid(unsafe_code)]

mod layout;
mod magnet;
mod manager;
mod metrics;
mod seam;
mod window;

pub use manager::{Manager, Visible};
pub use metrics::{Edge, Grip, Metrics};
pub use window::{Border, Layout, Show, Window, WindowId};
