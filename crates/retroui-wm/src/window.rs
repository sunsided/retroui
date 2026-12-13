//! Windows: their identity, border, place and state.

use std::sync::atomic::{AtomicU64, Ordering};

use emath::{Rect, Vec2, pos2};

use crate::{
    Metrics,
    layout::{Item, reachable},
};

/// Identifies a window for as long as the program runs, across all managers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(u64);

impl WindowId {
    /// Returns an identifier that was never used before.
    pub fn next() -> Self {
        /// The next free number.
        static NEXT: AtomicU64 = AtomicU64::new(0);

        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    /// The identifier as a number, for use outside of Rust.
    #[must_use]
    pub const fn number(self) -> u64 {
        self.0
    }
}

/// How a window is currently shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    /// At its own place.
    Normal,
    /// Filling the whole area.
    Maximized,
    /// As an icon at the bottom. Remembers whether to restore to [`Show::Maximized`].
    Minimized {
        /// Whether the window was maximized before.
        maximized: bool,
    },
}

/// A place on the area, together with the conditions under which it was chosen.
#[derive(Clone, Copy, Debug)]
struct Placement {
    /// Outer rectangle, relative to the top left corner of the area.
    rect: Rect,
    /// Size of the area when the user chose `rect`, or `None` if nobody chose it yet.
    chosen_in: Option<Vec2>,
}

/// The border style of a window, which also decides what the user can do with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Border {
    /// Thick frame: can be resized, minimized and maximized.
    Sizable,
    /// Thin line: has a fixed size and can be minimized.
    Fixed,
    /// Thick coloured line: has a fixed size, opens centred and cannot be minimized. At most one
    /// dialog of the same title is open, unless it belongs to another window.
    Dialog,
}

/// Initial geometry of a window.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Layout {
    /// Border style.
    pub border: Border,
    /// Initial size of the client area, in pixels.
    pub client: Vec2,
    /// Smallest client area the user can drag a [`Border::Sizable`] window to.
    pub min_client: Vec2,
}

impl Layout {
    /// A window whose client area always has the size `client`.
    #[must_use]
    pub const fn fixed(border: Border, client: Vec2) -> Self {
        Self {
            border,
            client,
            min_client: client,
        }
    }
}

/// A window and its contents.
#[derive(Debug)]
pub struct Window<T> {
    /// What is inside of the window.
    pub content: T,
    /// Its identity.
    id: WindowId,
    /// The window that waits for this dialog. It stays directly below and cannot be used.
    owner: Option<WindowId>,
    /// Border style and size limits.
    pub(crate) layout: Layout,
    /// Where it belongs while [`Show::Normal`].
    placement: Placement,
    /// How it is shown.
    pub(crate) show: Show,
}

impl<T> Window<T> {
    /// A new window with its corner at `offset` until the user places it.
    pub(crate) fn new(
        content: T,
        layout: Layout,
        owner: Option<WindowId>,
        offset: f32,
        metrics: &Metrics,
    ) -> Self {
        let size = metrics.outer_size(layout.border, layout.client);

        Self {
            content,
            id: WindowId::next(),
            owner,
            layout,
            placement: Placement {
                rect: Rect::from_min_size(pos2(offset, offset), size),
                chosen_in: None,
            },
            show: Show::Normal,
        }
    }

    /// Its identity.
    pub const fn id(&self) -> WindowId {
        self.id
    }

    /// The window that waits for this dialog, if this is one.
    pub const fn owner(&self) -> Option<WindowId> {
        self.owner
    }

    /// Its border style.
    pub const fn border(&self) -> Border {
        self.layout.border
    }

    /// How it is shown.
    pub const fn show(&self) -> Show {
        self.show
    }

    /// Whether the window is an icon.
    pub const fn is_minimized(&self) -> bool {
        matches!(self.show, Show::Minimized { .. })
    }

    /// Describes the window for the layout in an area of size `area`.
    pub(crate) fn item(&self, area: Vec2, metrics: &Metrics) -> Item {
        let rect = self.placement.rect;
        let is_sizable = self.layout.border == Border::Sizable;
        let is_dialog = self.layout.border == Border::Dialog;

        // As long as nobody chose a place, it depends on nothing but the area.
        let rect = match self.placement.chosen_in {
            Some(_) => rect,
            None if is_dialog => {
                let corner = ((area - rect.size()) / 2.0).floor().max(Vec2::ZERO);
                Rect::from_min_size(corner.to_pos2(), rect.size())
            }
            None => contain(rect, area, is_sizable),
        };

        Item {
            rect,
            chosen_in: self.placement.chosen_in.unwrap_or(area),
            min: is_sizable.then(|| metrics.outer_size(self.layout.border, self.layout.min_client)),
            magnetic: !is_dialog,
        }
    }

    /// Moves the window to the rectangle the user chose, keeping the title bar reachable.
    pub(crate) fn place(&mut self, rect: Rect, area: Vec2, caption: f32) {
        let corner = reachable(rect, area, caption);

        self.show = Show::Normal;
        self.placement = Placement {
            rect: Rect::from_min_size(corner.round(), rect.size().round()),
            chosen_in: Some(area),
        };
    }

    /// Moves the window to `rect`, or only its corner if its size is fixed.
    pub(crate) fn arrange(&mut self, rect: Rect, area: Vec2, caption: f32) {
        let rect = if self.layout.border == Border::Sizable {
            rect
        } else {
            Rect::from_min_size(rect.min, self.placement.rect.size())
        };

        self.place(contain(rect, area, false), area, caption);
    }

    /// Takes `rect`, where the window is now, as chosen in an area of size `area`.
    pub(crate) const fn settle(&mut self, rect: Rect, area: Vec2) {
        self.placement = Placement {
            rect,
            chosen_in: Some(area),
        };
    }

    /// Takes the chosen place as chosen in an area of size `area`.
    pub(crate) const fn rechoose(&mut self, area: Vec2) {
        self.placement.chosen_in = Some(area);
    }
}

/// Moves `rect` into an area of size `area`, and shrinks it if it is too large and `sizable`.
fn contain(rect: Rect, area: Vec2, sizable: bool) -> Rect {
    let size = if sizable {
        rect.size().min(area)
    } else {
        rect.size()
    };
    let corner = rect.min.to_vec2().min(area - size).max(Vec2::ZERO);

    Rect::from_min_size(corner.to_pos2(), size)
}
