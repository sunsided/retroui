//! Colours.

use serde::{Deserialize, Serialize};

/// An opaque colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Color {
    /// Red.
    pub red: u8,
    /// Green.
    pub green: u8,
    /// Blue.
    pub blue: u8,
}

impl Color {
    /// The background of dialogs and buttons.
    pub const FACE: Self = Self::rgb(0xC0, 0xC0, 0xC0);
    /// The shaded side of raised things.
    pub const SHADOW: Self = Self::rgb(0x80, 0x80, 0x80);
    /// Active title bars and selections.
    pub const NAVY: Self = Self::rgb(0x00, 0x00, 0x80);
    /// The hands of the clock.
    pub const TEAL: Self = Self::rgb(0x00, 0x80, 0x80);
    /// Pure red.
    pub const RED: Self = Self::rgb(0xFF, 0x00, 0x00);
    /// Pure blue.
    pub const BLUE: Self = Self::rgb(0x00, 0x00, 0xFF);
    /// Text and outlines.
    pub const BLACK: Self = Self::rgb(0x00, 0x00, 0x00);
    /// The background of documents.
    pub const WHITE: Self = Self::rgb(0xFF, 0xFF, 0xFF);

    /// The VGA palette in the order of the hexadecimal digits in an [`Image`](crate::Image).
    pub const PALETTE: [Self; 16] = [
        Self::BLACK,
        Self::rgb(0x80, 0x00, 0x00),
        Self::rgb(0x00, 0x80, 0x00),
        Self::rgb(0x80, 0x80, 0x00),
        Self::NAVY,
        Self::rgb(0x80, 0x00, 0x80),
        Self::TEAL,
        Self::FACE,
        Self::SHADOW,
        Self::RED,
        Self::rgb(0x00, 0xFF, 0x00),
        Self::rgb(0xFF, 0xFF, 0x00),
        Self::BLUE,
        Self::rgb(0xFF, 0x00, 0xFF),
        Self::rgb(0x00, 0xFF, 0xFF),
        Self::WHITE,
    ];

    /// A colour from its parts.
    #[must_use]
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }
}
