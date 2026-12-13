//! Controls that do not react to the user: those that are not enabled, and all of them while a form
//! is designed.

use retroui_app::{Align2, Color, LINE, Rect, TEXT_HEIGHT, Ui, vec2};
use retroui_basic::object::{Class, Object, Property};

use super::{color, combo_box, drawing, label, scroll_bar, without_mnemonic};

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
        Class::OptionButton => option(ui, rect, &caption, object.is(Property::Value), ink),
        Class::Frame => frame(ui, rect, &caption, object, ink),
        Class::PictureBox => {
            ui.fill(rect, color(object, Property::BackColor));
            drawing::show(ui, rect, object);
            if object.is(Property::BorderStyle) {
                ui.outline(rect, Color::BLACK);
            }
        }
        Class::ComboBox => combo_box(ui, rect, object, ink),
        Class::HScrollBar | Class::VScrollBar => scroll_bar::draw(ui, rect, object, ink, None),
        Class::TextBox => field(ui, rect, object.text(Property::Text).lines(), ink),
        Class::ListBox => field(ui, rect, object.lines.iter().map(|line| &**line), ink),
        Class::Form | Class::Timer | Class::Menu => {}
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

/// Draws an option button.
fn option(ui: &mut Ui, rect: Rect, caption: &str, is_chosen: bool, ink: Color) {
    let center = rect.min + vec2(6.5, 8.5);
    ui.circle(center, 5.5, 1.0, ink);
    if is_chosen {
        // The line is around the radius, so nothing is left of the hole.
        ui.circle(center, 0.1, 2.9, ink);
    }

    let corner = rect.min + vec2(19.0, 0.0);
    ui.text(corner, Align2::LEFT_TOP, caption, ink);
}

/// Draws a frame, whose caption is a part of its upper edge.
fn frame(ui: &mut Ui, rect: Rect, caption: &str, object: &Object, ink: Color) {
    let background = color(object, Property::BackColor);
    ui.fill(rect, background);
    ui.outline(rect.with_min_y(rect.top() + TEXT_HEIGHT / 2.0), ink);
    if caption.is_empty() {
        return;
    }

    let corner = rect.min + vec2(8.0, 0.0);
    let size = vec2(ui.text_width(caption) + 4.0, TEXT_HEIGHT);
    ui.fill(Rect::from_min_size(corner, size), background);
    let ink = if object.is(Property::Enabled) {
        color(object, Property::ForeColor)
    } else {
        ink
    };
    ui.text(corner + vec2(2.0, 0.0), Align2::LEFT_TOP, caption, ink);
}

/// Draws a combo box with its button or list.
fn combo_box(ui: &mut Ui, rect: Rect, object: &Object, ink: Color) {
    let [line, behind] = combo_box::parts(object, rect);

    if combo_box::style(object) == combo_box::Style::Simple {
        field(ui, behind, object.lines.iter().map(|line| &**line), ink);
    } else {
        ui.outline(behind, Color::BLACK);
        ui.bevel(behind.shrink(1.0), 1, false);
        scroll_bar::arrow(ui, behind.center(), false, 1.0, ink);
    }
    field(ui, line, object.text(Property::Text).lines(), ink);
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
