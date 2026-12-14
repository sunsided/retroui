//! What a program has drawn on a form or picture box.

use std::f32::consts::TAU;

use retroui_app::{Align2, Color, Pos2, Rect, Ui, Vec2};
use retroui_basic::object::{Mark, Object};

use super::to_color;

/// How many corners an ellipse has.
const CORNERS: u8 = 32;

/// Draws everything on an object at this place.
pub fn show(ui: &mut Ui, rect: Rect, object: &Object) {
    if object.marks.is_empty() {
        return;
    }

    ui.clip(Some(rect));
    for mark in &object.marks {
        draw(ui, rect.min.to_vec2(), mark);
    }
    ui.clip(None);
}

/// Draws a mark on an object whose corner is at `origin`.
fn draw(ui: &mut Ui, origin: Vec2, mark: &Mark) {
    let corner = |pixel: [f32; 2]| Pos2::from(pixel).round() + origin;
    // Lines go through the middle of pixels.
    let center = |pixel| corner(pixel) + Vec2::splat(0.5);
    let area = |corners: &[[f32; 2]; 2]| {
        let [first, last] = corners.map(corner);
        let rect = Rect::from_two_pos(first, last);
        rect.with_max_x(rect.max.x + 1.0)
            .with_max_y(rect.max.y + 1.0)
    };

    match mark {
        Mark::Line { ends, width, color } => {
            ui.line(ends.map(center), *width, to_color(*color));
        }
        Mark::Area { corners, color } => ui.fill(area(corners), to_color(*color)),
        Mark::Outline {
            corners,
            width,
            color,
        } => outline(ui, area(corners), *width, to_color(*color)),
        Mark::Circle {
            center: middle,
            radius,
            width,
            color,
        } => {
            // The desktop draws thick lines around the radius.
            let radius = (radius - width / 2.0).max(0.1);
            ui.circle(center(*middle), radius, *width, to_color(*color));
        }
        Mark::Disc {
            center: middle,
            radii,
            color,
        } => ui.polygon(&ellipse(center(*middle), *radii), to_color(*color)),
        Mark::Text {
            corner: place,
            text,
            color,
        } => ui.text(corner(*place), Align2::LEFT_TOP, text, to_color(*color)),
    }
}

/// The corners of something that looks like an ellipse.
fn ellipse(center: Pos2, radii: [f32; 2]) -> Vec<Pos2> {
    let angles = (0..CORNERS).map(|index| TAU * f32::from(index) / f32::from(CORNERS));

    angles
        .map(|angle| center + Vec2::angled(angle) * Vec2::from(radii))
        .collect()
}

/// Draws the border of a rectangle. A thick one is half inside of it.
fn outline(ui: &mut Ui, rect: Rect, width: f32, color: Color) {
    if width <= 1.0 {
        ui.outline(rect, color);
        return;
    }

    let outer = rect.expand((width / 2.0).floor());
    let inner = outer.shrink(width);
    if !inner.is_positive() {
        ui.fill(outer, color);
        return;
    }
    for side in [
        outer.with_max_y(inner.top()),
        outer.with_min_y(inner.bottom()),
        outer.with_max_x(inner.left()),
        outer.with_min_x(inner.right()),
    ] {
        ui.fill(side, color);
    }
}
