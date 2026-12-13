//! Controls that do not react to the user: those that are not enabled, and all of them while a form
//! is designed.

use retroui_app::{Align2, Color, LINE, Rect, Ui, vec2};
use retroui_basic::object::{Class, Object, Property};

use super::{label, without_mnemonic};

/// Draws a control with its texts in the colour `ink`.
pub fn show(ui: &mut Ui, rect: Rect, object: &Object, ink: Color) {
    let caption = without_mnemonic(&object.text(Property::Caption));

    match object.class {
        Class::Label => label::show(ui, rect, object),
        Class::CommandButton => {
            ui.outline(rect, Color::BLACK);
            ui.bevel(rect.shrink(1.0), 2, false);
            ui.text(rect.center(), Align2::CENTER_CENTER, &caption, ink);
        }
        Class::CheckBox => check_box(ui, rect, &caption, object.is(Property::Value), ink),
        Class::TextBox => field(ui, rect, object.text(Property::Text).lines(), ink),
        Class::ListBox => field(ui, rect, object.lines.iter().map(|line| &**line), ink),
        Class::Form | Class::Timer => {}
    }
}

/// Draws a check box.
fn check_box(ui: &mut Ui, rect: Rect, caption: &str, is_checked: bool, ink: Color) {
    let square = Rect::from_min_size(rect.min + vec2(0.0, 2.0), vec2(13.0, 13.0));
    ui.field(square);
    if is_checked {
        let falling = [square.left_top(), square.right_bottom()];
        let rising = [square.right_top(), square.left_bottom()];
        ui.line(falling, 1.0, ink);
        ui.line(rising, 1.0, ink);
    }

    let corner = rect.min + vec2(19.0, 0.0);
    ui.text(corner, Align2::LEFT_TOP, caption, ink);
}

/// Draws a field with as many lines as it has room for.
fn field<'a>(ui: &mut Ui, rect: Rect, lines: impl Iterator<Item = &'a str>, ink: Color) {
    ui.field(rect);
    ui.clip(Some(rect.shrink(1.0)));

    let mut corner = rect.min + vec2(5.0, 3.0);
    for line in lines {
        if corner.y >= rect.bottom() {
            break;
        }
        ui.text(corner, Align2::LEFT_TOP, line, ink);
        corner.y += LINE;
    }

    ui.clip(None);
}
