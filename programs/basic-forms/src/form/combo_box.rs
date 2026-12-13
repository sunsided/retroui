//! The control `ComboBox`.

use retroui_app::{Area, Color, LINE, Rect, Ui, vec2};
use retroui_basic::{
    Value,
    object::{Object, Property},
};

use super::{Input, View, list_box, still};

/// Height of the field above the list.
pub const FIELD: f32 = 22.0;
/// Width of the button that opens the list.
pub const BUTTON: f32 = 18.0;
/// Most lines of the list that are visible at the same time.
const LINES: u8 = 8;

/// What it looks like, see [`Property::Style`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// A field for any text, and a list that opens.
    DropDown,
    /// The same, but the list is always there.
    Simple,
    /// Only the lines of the list can be chosen.
    List,
}

/// The style of a combo box.
pub fn style(object: &Object) -> Style {
    match object.get(Property::Style).to_long() {
        Ok(1) => Style::Simple,
        Ok(2) => Style::List,
        _ => Style::DropDown,
    }
}

/// The field, and the button beside it or the list below it.
pub fn parts(object: &Object, rect: Rect) -> [Rect; 2] {
    let field = Rect::from_min_size(rect.min, vec2(rect.width(), FIELD));

    if style(object) == Style::Simple {
        return [field, rect.with_min_y(field.bottom() - 1.0)];
    }
    let (field, button) = field.split_left_right_at_x((field.right() - BUTTON).max(field.left()));

    [field, button]
}

/// Draws a combo box without its list, unless that is always there.
pub fn show(ui: &mut Ui, index: u32, rect: Rect, object: &Object, view: &mut View) -> Vec<Input> {
    let [field, behind] = parts(object, rect);
    let text = object.text(Property::Text);
    let mut inputs = Vec::new();

    let style = style(object);
    if style == Style::Simple {
        inputs = list_box(ui, ("list", index), behind, object);
    } else {
        still::show(ui, rect, object, Color::BLACK);
        let area = if style == Style::List {
            field.union(behind)
        } else {
            behind
        };
        let is_open = view.open == Some(index);
        let area = Area::button(("open", index), area, &text).selected(is_open);
        if ui.area(area).clicked() {
            view.open = if is_open { None } else { Some(index) };
        }
    }

    if style != Style::List {
        let mut line = text.to_string();
        if ui.text_field(("text", index), field, &mut line) {
            inputs.push(Input::Set(Property::Text, Value::Text(line.into())));
        }
    }

    inputs
}

/// Draws the open list, above if there is no room below.
pub fn show_list(
    ui: &mut Ui,
    index: u32,
    rect: Rect,
    object: &Object,
    view: &mut View,
) -> Vec<Input> {
    let lines = object.lines.len().clamp(1, LINES.into());
    let lines = u8::try_from(lines).unwrap_or(LINES);
    let size = vec2(rect.width(), f32::from(lines) * LINE + 2.0);
    let [field, _] = parts(object, rect);
    let below = field.bottom() - 1.0;
    let above = field.top() + 1.0 - size.y;
    let top = if below + size.y > ui.client().bottom() && above >= 0.0 {
        above
    } else {
        below
    };
    let list = Rect::from_min_size(rect.min, size).translate(vec2(0.0, top - rect.top()));

    let is_outside = ui.pointer().pressed
        && ui.pointer().position.is_some_and(|position| {
            !list.contains(position) && !rect.with_max_y(field.bottom()).contains(position)
        });
    let inputs = list_box(ui, ("open list", index), list, object);
    if !inputs.is_empty() || is_outside || !ui.is_active() {
        view.open = None;
    }

    inputs
}
