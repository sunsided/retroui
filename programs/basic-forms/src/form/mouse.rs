//! The mouse, as forms and picture boxes see it.

use retroui_app::{Interaction, Pos2, Rect, Ui};
use retroui_basic::object::Event;

use super::Input;

/// The mouse as it was in the last frame.
#[derive(Default)]
pub struct Mouse {
    /// The object on which the button went down, while it is held.
    held: Option<u32>,
    /// The object that was told about a movement last, and where the mouse was.
    last: Option<(u32, Pos2)>,
}

impl Mouse {
    /// Finds out what has happened to an object at this place: buttons, movements and clicks, in this order.
    pub fn follow(&mut self, object: u32, rect: Rect, area: &Interaction, ui: &Ui) -> Vec<Input> {
        let pointer = ui.pointer();
        let mut inputs = Vec::new();

        if let Some(position) = pointer.position {
            let place = (position - rect.min).round();
            let place = [place.x, place.y].map(to_number);
            let input =
                |event, is_held| Input::Mouse(event, [i16::from(is_held), 0, place[0], place[1]]);

            if area.hovered && pointer.pressed {
                self.held = Some(object);
                inputs.push(input(Event::MouseDown, true));
            }
            let is_held = self.held == Some(object) && (pointer.held || pointer.released);
            if (area.hovered || is_held) && self.last != Some((object, position)) {
                self.last = Some((object, position));
                inputs.push(input(Event::MouseMove, is_held));
            }
            if is_held && pointer.released {
                self.held = None;
                inputs.push(input(Event::MouseUp, true));
            }
        }

        inputs.extend(super::clicked(area.clicks));

        inputs
    }
}

/// A distance in pixels as a parameter.
fn to_number(distance: f32) -> i16 {
    #[expect(clippy::cast_possible_truncation, reason = "no screen is that large")]
    let number = distance as i16;

    number
}
