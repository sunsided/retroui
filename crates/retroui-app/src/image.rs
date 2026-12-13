//! Pixel images in the 16 VGA colours.

use std::borrow::Cow;

use emath::{Vec2, vec2};
use serde::{Deserialize, Serialize};

/// The index of a transparent pixel in [`Pixels`].
pub const TRANSPARENT: u8 = 16;

/// An image as text, with one line per row.
///
/// Each pixel is a hexadecimal digit, the index into [`Color::PALETTE`](crate::Color::PALETTE),
/// or `.` if it is transparent. So images can be edited and reviewed as text. All lines must
/// have the same length.
///
/// ```
/// use retroui_app::{Image, vec2};
///
/// const CROSS: Image = Image::new("0.0\n.0.\n0.0");
/// assert_eq!(CROSS.size(), vec2(3.0, 3.0));
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub struct Image {
    /// Identifies the image, so that it is uploaded only once.
    key: u64,
    /// Number of pixels in a row.
    width: u16,
    /// Number of rows.
    height: u16,
    /// The text.
    source: Cow<'static, str>,
}

impl Image {
    /// An image from its text. Assign it to a constant, so that this costs nothing at run time.
    #[must_use]
    pub const fn new(source: &'static str) -> Self {
        let (key, width, height) = Self::scan(source.as_bytes());

        Self {
            key,
            width,
            height,
            source: Cow::Borrowed(source),
        }
    }

    /// Key, width and height of an image.
    const fn scan(bytes: &[u8]) -> (u64, u16, u16) {
        let mut key = FNV_OFFSET;
        let (mut width, mut height, mut column) = (0, 0_u16, 0_u16);
        let mut index = 0;

        while index < bytes.len() {
            key = (key ^ bytes[index] as u64).wrapping_mul(FNV_PRIME);

            if bytes[index] == b'\n' {
                column = 0;
            } else {
                column = column.saturating_add(1);
                if column == 1 {
                    height = height.saturating_add(1);
                }
                if height == 1 {
                    width = column;
                }
            }

            index += 1;
        }

        (key, width, height)
    }

    /// Identifies the image.
    #[must_use]
    pub const fn key(&self) -> u64 {
        self.key
    }

    /// Width and height in pixels.
    #[must_use]
    pub fn size(&self) -> Vec2 {
        vec2(self.width.into(), self.height.into())
    }

    /// The pixels.
    #[must_use]
    pub fn pixels(&self) -> Pixels {
        Pixels::decode(&self.source)
    }
}

impl From<String> for Image {
    fn from(source: String) -> Self {
        let (key, width, height) = Self::scan(source.as_bytes());

        Self {
            key,
            width,
            height,
            source: Cow::Owned(source),
        }
    }
}

impl From<Image> for String {
    fn from(image: Image) -> Self {
        image.source.into_owned()
    }
}

/// The first value of an FNV-1a hash.
pub const FNV_OFFSET: u64 = 0xCBF2_9CE4_8422_2325;
/// The factor of an FNV-1a hash.
pub const FNV_PRIME: u64 = 0x0100_0000_01B3;

/// An image that is made or changed at run time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pixels {
    /// Number of pixels in a row.
    pub width: usize,
    /// One index into [`Color::PALETTE`](crate::Color::PALETTE) per pixel, row by row, or
    /// [`TRANSPARENT`].
    pub indices: Vec<u8>,
}

impl Pixels {
    /// Reads the format of [`Image`]. Unknown characters are transparent.
    #[must_use]
    pub fn decode(source: &str) -> Self {
        let digit = |byte: u8| match byte {
            b'0'..=b'9' => byte - b'0',
            b'A'..=b'F' => byte - b'A' + 10,
            b'a'..=b'f' => byte - b'a' + 10,
            _ => TRANSPARENT,
        };

        Self {
            width: source.lines().next().map_or(0, str::len),
            indices: source.lines().flat_map(str::bytes).map(digit).collect(),
        }
    }

    /// A ball with a black outline, lit from the top left. `light` and `dark` are the indices of its
    /// colours.
    #[must_use]
    pub fn ball(diameter: u8, light: u8, dark: u8) -> Self {
        let size = i32::from(diameter);
        // Twice the distance from the centre, which is a whole number then.
        let square = |x: i32, y: i32, shift: i32| {
            let (x, y) = (2 * x + 1 - size + shift, 2 * y + 1 - size + shift);
            x * x + y * y
        };
        let pixel = |x, y| {
            if square(x, y, 0) > size * size {
                TRANSPARENT
            } else if square(x, y, 0) > (size - 2) * (size - 2) {
                0
            } else if 25 * square(x, y, size * 3 / 8) < size * size && light != 0 {
                15
            } else if square(x, y, size / 4) > size * size {
                dark
            } else {
                light
            }
        };

        Self {
            width: diameter.into(),
            indices: (0..size)
                .flat_map(|y| (0..size).map(move |x| pixel(x, y)))
                .collect(),
        }
    }

    /// Number of rows.
    #[must_use]
    pub fn height(&self) -> usize {
        self.indices.len().checked_div(self.width).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The size is known without decoding, whether or not the text ends with a line break.
    #[test]
    fn size_and_pixels_agree() {
        for image in [Image::new("0F.\n.a0"), Image::new("0F.\n.a0\n")] {
            let pixels = image.pixels();

            assert_eq!(image.size(), vec2(3.0, 2.0));
            assert_eq!((pixels.width, pixels.height()), (3, 2));
            assert_eq!(pixels.indices, [0, 15, TRANSPARENT, TRANSPARENT, 10, 0]);
        }
    }
}
