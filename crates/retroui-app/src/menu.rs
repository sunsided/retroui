//! Menus, as a program describes them.

use std::borrow::Cow;

/// One line of a drop-down menu.
#[derive(Clone, Debug)]
pub struct Entry<A> {
    /// Text with an `&` before its mnemonic letter.
    pub(crate) label: Cow<'static, str>,
    /// Key combination shown at the right edge.
    pub(crate) shortcut: &'static str,
    /// Disabled entries are grey and do nothing.
    pub(crate) enabled: bool,
    /// Draws a check mark.
    pub(crate) checked: bool,
    /// What choosing the entry means, or `None` for a separator line.
    pub(crate) action: Option<A>,
}

impl<A> Entry<A> {
    /// An enabled entry. The letter after `&` in the label is its key.
    pub fn new(label: impl Into<Cow<'static, str>>, action: A) -> Self {
        Self {
            label: label.into(),
            shortcut: "",
            enabled: true,
            checked: false,
            action: Some(action),
        }
    }

    /// A horizontal line between groups of entries.
    #[must_use]
    pub const fn separator() -> Self {
        Self {
            label: Cow::Borrowed(""),
            shortcut: "",
            enabled: false,
            checked: false,
            action: None,
        }
    }

    /// Shows a key combination next to the label. The program has to handle it by itself, see
    /// [`Ui::pressed`](crate::Ui::pressed).
    #[must_use]
    pub const fn shortcut(mut self, shortcut: &'static str) -> Self {
        self.shortcut = shortcut;
        self
    }

    /// Greys the entry out unless `enabled`.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Puts a check mark in front of the label if `checked`.
    #[must_use]
    pub const fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }
}

/// A title in the menu bar with its drop-down. Titles that are not known before have another type of text.
#[derive(Clone, Debug)]
pub struct Menu<A, T = &'static str> {
    /// Text with an `&` before its mnemonic letter.
    pub title: T,
    /// The drop-down, from top to bottom.
    pub entries: Vec<Entry<A>>,
}
