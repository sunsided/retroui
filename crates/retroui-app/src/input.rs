//! What the user does with pointer and keyboard.

use std::hash::{Hash, Hasher};

use emath::{Pos2, Rect};
use serde::{Deserialize, Serialize};

use crate::image::{FNV_OFFSET, FNV_PRIME};

/// A key of the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Key {
    /// A letter or digit. Letters are in upper case.
    Char(char),
    /// A function key, from 1 on.
    Function(u8),
    /// The arrow up.
    ArrowUp,
    /// The arrow down.
    ArrowDown,
    /// The arrow to the left.
    ArrowLeft,
    /// The arrow to the right.
    ArrowRight,
    /// Return or Enter.
    Enter,
    /// Escape.
    Escape,
    /// The tabulator.
    Tab,
    /// The space bar.
    Space,
    /// Deletes to the left.
    Backspace,
    /// Deletes to the right.
    Delete,
    /// Insert.
    Insert,
    /// To the beginning.
    Home,
    /// To the end.
    End,
    /// One page up.
    PageUp,
    /// One page down.
    PageDown,
}

impl Key {
    /// All keys that have a name of their own.
    pub const NAMED: [Self; 15] = [
        Self::ArrowUp,
        Self::ArrowDown,
        Self::ArrowLeft,
        Self::ArrowRight,
        Self::Enter,
        Self::Escape,
        Self::Tab,
        Self::Space,
        Self::Backspace,
        Self::Delete,
        Self::Insert,
        Self::Home,
        Self::End,
        Self::PageUp,
        Self::PageDown,
    ];
}

/// Keys that are held together with another one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modifiers {
    /// Shift.
    pub shift: bool,
    /// Ctrl, or ⌘ on a Mac.
    pub command: bool,
    /// Alt.
    pub alt: bool,
}

impl Modifiers {
    /// None of them.
    pub const NONE: Self = Self {
        shift: false,
        command: false,
        alt: false,
    };
    /// Only Shift.
    pub const SHIFT: Self = Self {
        shift: true,
        ..Self::NONE
    };
    /// Only Ctrl, or ⌘ on a Mac.
    pub const COMMAND: Self = Self {
        command: true,
        ..Self::NONE
    };
}

/// Something that came from the keyboard.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    /// Typed characters.
    Text(String),
    /// A key went down, or repeats.
    Key(Modifiers, Key),
    /// The user wants to copy.
    Copy,
    /// The user wants to cut.
    Cut,
    /// The user wants to paste this.
    Paste(String),
}

/// The pointer at the beginning of the frame. Positions are relative to the window's contents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pointer {
    /// Where it is, or was when the finger was lifted.
    pub position: Option<Pos2>,
    /// Where the button went down, while it is held.
    pub origin: Option<Pos2>,
    /// Whether the primary button is held.
    pub held: bool,
    /// Whether the primary button just went down.
    pub pressed: bool,
    /// Whether the primary button was just released.
    pub released: bool,
}

/// What an [`Area`] reacts to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sense {
    /// Nothing. It only has a name for screen readers.
    Nothing,
    /// Clicks.
    Click,
    /// Clicks and dragging.
    ClickAndDrag,
}

/// The shape of the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cursor {
    /// The usual arrow.
    Arrow,
    /// For precise work.
    Crosshair,
}

/// What an [`Area`] is, for screen readers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    /// Something to press.
    Button,
    /// A line of a list.
    ListItem,
    /// Something to look at.
    Label,
    /// A drawing.
    Canvas,
    /// Cells in rows and columns.
    Grid,
    /// Something with parts.
    Group,
}

/// A part of the window that the program draws itself and that reacts to the pointer.
///
/// ```
/// use retroui_app::{Area, Rect};
///
/// let area = Area::button("dice", Rect::ZERO, "Roll the dice").selected(false);
/// ```
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Area<'a> {
    /// Identifies it within the window.
    pub id: u64,
    /// Where it is.
    pub rect: Rect,
    /// What it reacts to.
    pub sense: Sense,
    /// What it is.
    pub role: Role,
    /// Its name for screen readers.
    pub label: &'a str,
    /// Whether it is selected, if it can be.
    pub selected: Option<bool>,
    /// The pointer above it.
    pub cursor: Cursor,
}

impl<'a> Area<'a> {
    /// Any kind of area. `id` must be unique in the window.
    pub fn new(id: impl Hash, rect: Rect, role: Role, label: &'a str) -> Self {
        Self {
            id: hash(id),
            rect,
            sense: Sense::Click,
            role,
            label,
            selected: None,
            cursor: Cursor::Arrow,
        }
    }

    /// Something to click.
    pub fn button(id: impl Hash, rect: Rect, label: &'a str) -> Self {
        Self::new(id, rect, Role::Button, label)
    }

    /// Changes what it reacts to.
    #[must_use]
    pub const fn sense(mut self, sense: Sense) -> Self {
        self.sense = sense;
        self
    }

    /// Makes it something that can be selected.
    #[must_use]
    pub const fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }

    /// Changes the pointer above it.
    #[must_use]
    pub const fn cursor(mut self, cursor: Cursor) -> Self {
        self.cursor = cursor;
        self
    }
}

/// The progress of dragging.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Drag {
    /// Nothing is dragged.
    #[default]
    None,
    /// The pointer just moved far enough to be no click any more.
    Started,
    /// The pointer moves.
    Moving,
    /// The button was released.
    Stopped,
}

/// What the pointer does to an [`Area`] or a component.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Interaction {
    /// Whether the pointer is above it and nothing is in between.
    pub hovered: bool,
    /// Whether the primary button went down on it and is still held.
    pub held: bool,
    /// Whether it was clicked with the secondary button, or touched for long.
    pub secondary_clicked: bool,
    /// How often it was clicked in quick succession, counted up to 2. Zero if not in this frame.
    pub clicks: u8,
    /// The progress of dragging it.
    pub drag: Drag,
    /// Where the pointer is, if it does something with this.
    pub position: Option<Pos2>,
}

impl Interaction {
    /// Whether it was clicked just now, once or twice.
    #[must_use]
    pub const fn clicked(&self) -> bool {
        self.clicks > 0
    }

    /// Whether the second click of a double click happened just now.
    #[must_use]
    pub const fn double_clicked(&self) -> bool {
        self.clicks == 2
    }

    /// Whether to draw it as pressed.
    #[must_use]
    pub const fn pressed(&self) -> bool {
        self.held && self.hovered
    }
}

/// An FNV-1a hash, which is the same on all platforms.
struct Fnv(u64);

impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(FNV_PRIME);
        }
    }
}

/// The number that stands for an identity.
pub fn hash(id: impl Hash) -> u64 {
    let mut hasher = Fnv(FNV_OFFSET);
    id.hash(&mut hasher);

    hasher.finish()
}
