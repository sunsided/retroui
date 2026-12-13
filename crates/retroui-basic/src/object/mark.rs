//! What a program has drawn on a form or picture box.

use std::rc::Rc;

/// A part of a drawing. All places count in pixels from the corner of the object, and colours are those of
/// `RGB`.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    /// A straight line.
    Line {
        /// Both ends, which are centres of pixels.
        ends: [[f32; 2]; 2],
        /// How thick it is.
        width: f32,
        /// Its colour.
        color: i32,
    },
    /// A rectangle in one colour.
    Area {
        /// The pixels in two opposite corners, which belong to it.
        corners: [[f32; 2]; 2],
        /// Its colour.
        color: i32,
    },
    /// The border of a rectangle.
    Outline {
        /// The pixels in two opposite corners, which belong to it.
        corners: [[f32; 2]; 2],
        /// How thick the border is.
        width: f32,
        /// Its colour.
        color: i32,
    },
    /// A circle.
    Circle {
        /// The pixel in the middle.
        center: [f32; 2],
        /// The distance from there to the middle of the line.
        radius: f32,
        /// How thick the line is.
        width: f32,
        /// Its colour.
        color: i32,
    },
    /// An ellipse in one colour.
    Disc {
        /// The pixel in the middle.
        center: [f32; 2],
        /// Half of its width and of its height.
        radii: [f32; 2],
        /// Its colour.
        color: i32,
    },
    /// A line of text.
    Text {
        /// The upper left corner.
        corner: [f32; 2],
        /// The text.
        text: Rc<str>,
        /// Its colour.
        color: i32,
    },
}
