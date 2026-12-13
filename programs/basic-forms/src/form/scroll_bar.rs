//! The controls `HScrollBar` and `VScrollBar`.

use retroui_app::{Area, Color, Pos2, Rect, Role, Sense, Ui, pos2, vec2};
use retroui_basic::{
    Value,
    object::{Class, Object, Property},
};

use super::Input;

/// Seconds until a held arrow begins to repeat.
const DELAY: f64 = 0.4;
/// Seconds between two repetitions.
const REPEAT: f64 = 0.05;

/// What the user holds.
#[derive(Clone, Copy, Debug)]
pub struct Grip {
    /// Index of the scroll bar.
    object: u32,
    /// The part of it.
    part: Part,
    /// When it changes the value again.
    next: f64,
}

/// A part of a scroll bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    /// The arrow at the beginning for -1, or the one at the end for 1.
    Arrow(f32),
    /// The way between an arrow and the thumb, with the same numbers.
    Way(f32),
    /// The thumb, at this distance from its beginning.
    Thumb(f32),
}

/// Where the parts of a scroll bar are, measured along it. The arrows are at both ends.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Measures {
    /// Its whole length.
    length: f32,
    /// Length of each arrow.
    arrow: f32,
    /// Where the thumb begins.
    thumb: f32,
    /// Length of the thumb, or 0 if there is no room for it.
    size: f32,
}

impl Measures {
    /// Measures a scroll bar whose thumb is at `share` of its way, from 0 to 1.
    fn new(length: f32, width: f32, share: f32) -> Self {
        let arrow = width.min(length / 2.0);
        let way = 2.0f32.mul_add(-arrow, length);
        let size = if way > arrow { arrow } else { 0.0 };

        Self {
            length,
            arrow,
            thumb: ((way - size).mul_add(share, arrow)).round(),
            size,
        }
    }

    /// The part at a place.
    fn part(&self, place: f32) -> Part {
        if place < self.arrow {
            Part::Arrow(-1.0)
        } else if place >= self.length - self.arrow {
            Part::Arrow(1.0)
        } else if place < self.thumb {
            Part::Way(-1.0)
        } else if place < self.thumb + self.size {
            Part::Thumb(place - self.thumb)
        } else {
            Part::Way(1.0)
        }
    }

    /// The share of its way for a thumb that begins at a place.
    fn share(&self, thumb: f32) -> f32 {
        let way = 2.0f32.mul_add(-self.arrow, self.length) - self.size;

        ((thumb - self.arrow) / way.max(1.0)).clamp(0.0, 1.0)
    }
}

/// The measures of the scroll bar that an object is.
fn measures(object: &Object, rect: Rect) -> Measures {
    let [first, last, value] =
        [Property::Min, Property::Max, Property::Value].map(|property| object.number(property));
    #[expect(clippy::float_cmp, reason = "they are whole numbers")]
    let share = if first == last {
        0.0
    } else {
        (value - first) / (last - first)
    };
    let [length, width] = along(object, rect);

    Measures::new(length, width, share)
}

/// Length and width.
fn along(object: &Object, rect: Rect) -> [f32; 2] {
    match object.class {
        Class::HScrollBar => [rect.width(), rect.height()],
        _ => [rect.height(), rect.width()],
    }
}

/// Draws a scroll bar whose arrows have the colour `ink`.
pub fn draw(ui: &mut Ui, rect: Rect, object: &Object, ink: Color, held: Option<Part>) {
    let measures = measures(object, rect);
    let is_flat = object.class == Class::HScrollBar;
    let part = |start: f32, length: f32| {
        let (offset, size) = if is_flat {
            (vec2(start, 0.0), vec2(length, rect.height()))
        } else {
            (vec2(0.0, start), vec2(rect.width(), length))
        };
        Rect::from_min_size(rect.min + offset, size)
    };

    ui.fill(rect, Color::FACE);
    ui.outline(rect, Color::BLACK);
    if measures.size > 0.0 {
        button(ui, part(measures.thumb, measures.size), false);
    }
    let last = measures.length - measures.arrow;
    for (start, direction) in [(0.0, -1.0), (last, 1.0)] {
        let rect = part(start, measures.arrow);
        button(ui, rect, held == Some(Part::Arrow(direction)));
        arrow(ui, rect.center(), is_flat, direction, ink);
    }
}

/// Draws a small button.
fn button(ui: &mut Ui, rect: Rect, is_pressed: bool) {
    ui.outline(rect, Color::BLACK);
    ui.bevel(rect.shrink(1.0), 1, is_pressed);
}

/// Draws an arrow that points along the bar, or downwards for a combo box.
pub fn arrow(ui: &mut Ui, center: Pos2, is_flat: bool, direction: f32, ink: Color) {
    let corner = |along: f32, across: f32| {
        let (along, across) = (along * direction, across * direction);
        if is_flat {
            center + vec2(along, across)
        } else {
            // Turned, so that the corners keep their order.
            center + vec2(-across, along)
        }
    };

    ui.polygon(
        &[corner(2.5, 0.0), corner(-1.5, 4.0), corner(-1.5, -4.0)],
        ink,
    );
}

/// Draws a scroll bar and lets the user change its value.
pub fn show(
    ui: &mut Ui,
    index: u32,
    rect: Rect,
    object: &Object,
    grip: &mut Option<Grip>,
) -> Vec<Input> {
    let area = Area::new(("scroll", index), rect, Role::Group, "Scroll Bar");
    let is_hovered = ui.area(area.sense(Sense::ClickAndDrag)).hovered;
    let pointer = ui.pointer();
    let value = object.number(Property::Value);

    let mut held = grip.filter(|grip| grip.object == index && pointer.held);
    let mut wanted = value;
    if let Some(position) = pointer.position {
        let measures = measures(object, rect);
        let place = match object.class {
            Class::HScrollBar => position - rect.min,
            _ => pos2(position.y, position.x) - pos2(rect.top(), rect.left()),
        }
        .x;

        if is_hovered && pointer.pressed {
            held = Some(Grip {
                object: index,
                part: measures.part(place),
                next: ui.now(),
            });
        }
        if let Some(grip) = &mut held {
            wanted = grip.value(object, &measures, place, ui.now());
            ui.repaint_after(0.02);
        }
    }
    if held.is_some() || grip.is_some_and(|grip| grip.object == index) {
        *grip = held;
    }
    draw(ui, rect, object, Color::BLACK, held.map(|grip| grip.part));

    #[expect(clippy::float_cmp, reason = "they are whole numbers")]
    let is_changed = wanted != value;
    if is_changed {
        vec![Input::Set(Property::Value, Value::Single(wanted))]
    } else {
        Vec::new()
    }
}

impl Grip {
    /// The value that the user wants now, while the pointer is at this `place`.
    fn value(&mut self, object: &Object, measures: &Measures, place: f32, now: f64) -> f32 {
        let [first, last, value] =
            [Property::Min, Property::Max, Property::Value].map(|property| object.number(property));

        match self.part {
            Part::Thumb(offset) => {
                let share = measures.share(place - offset);
                (last - first).mul_add(share, first).round()
            }
            Part::Arrow(direction) | Part::Way(direction) if now >= self.next => {
                let property = match self.part {
                    Part::Arrow(_) => Property::SmallChange,
                    _ => Property::LargeChange,
                };
                // The values can also shrink along the bar.
                let step = object.number(property) * direction * (last - first).signum();
                // The first time comes at once.
                #[expect(clippy::float_cmp, reason = "it is the same number or was changed")]
                let is_first = self.next == now;
                self.next = now + if is_first { DELAY } else { REPEAT };

                (value + step).clamp(first.min(last), first.max(last))
            }
            Part::Arrow(_) | Part::Way(_) => value,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parts follow each other, and the thumb comes to both ends.
    #[test]
    fn parts() {
        let measures = Measures::new(100.0, 10.0, 0.5);
        assert_eq!(measures.thumb.to_bits(), 45.0f32.to_bits());
        for (place, part) in [
            (0.0, Part::Arrow(-1.0)),
            (10.0, Part::Way(-1.0)),
            (45.0, Part::Thumb(0.0)),
            (54.0, Part::Thumb(9.0)),
            (55.0, Part::Way(1.0)),
            (90.0, Part::Arrow(1.0)),
        ] {
            assert_eq!(measures.part(place), part, "{place}");
        }
        for (thumb, share) in [
            (0.0, 0.0),
            (10.0, 0.0),
            (45.0, 0.5),
            (80.0, 1.0),
            (99.0, 1.0),
        ] {
            assert_eq!(measures.share(thumb).to_bits(), f32::to_bits(share));
        }

        // Without room for a thumb there are only arrows.
        let short = Measures::new(16.0, 10.0, 0.5);
        assert_eq!(short.part(7.0), Part::Arrow(-1.0));
        assert_eq!(short.part(8.0), Part::Arrow(1.0));
    }
}
