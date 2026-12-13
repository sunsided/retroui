//! Draws forms and passes on what the user does.

mod label;

use std::{collections::BTreeMap, ops::Range, rc::Rc};

use retroui_app::{Align2, Area, Color, LINE, Rect, Role, TextArea, Ui, pos2, vec2};
use retroui_basic::{
    Machine, Value,
    object::{Class, Event, Object, Property},
};

/// The texts in editors with several lines as they were drawn last, by the index of the object. If
/// the program changes one, the editor has to start over.
pub type Texts = BTreeMap<u32, Rc<str>>;

/// Something the user has done to an object.
enum Input {
    /// A property is another one now.
    Set(Property, Value),
    /// An event without any change.
    Fire(Event),
}

/// The index of the form with this number.
#[must_use]
pub fn find(machine: &Machine, number: usize) -> Option<u32> {
    let forms = machine.objects().iter().enumerate();
    let mut forms = forms.filter(|(_, object)| object.class == Class::Form);

    forms
        .nth(number)
        .and_then(|(index, _)| u32::try_from(index).ok())
}

/// The indices of all controls on a form.
#[must_use]
pub fn controls(machine: &Machine, form: u32) -> Range<u32> {
    let objects = machine.objects().iter().skip(form as usize + 1);
    let count = objects
        .take_while(|object| object.class != Class::Form)
        .count();

    form + 1..form + 1 + u32::try_from(count).unwrap_or(0)
}

/// Draws a form in the window and tells the machine what the user does.
pub fn show(machine: &mut Machine, form: u32, texts: &mut Texts, ui: &mut Ui) {
    let background = color(&machine.objects()[form as usize], Property::BackColor);
    ui.fill(ui.client(), background);
    let clicks = ui
        .area(Area::new(("form", form), ui.client(), Role::Group, "Form"))
        .clicks;
    pass_on(machine, form, clicked(clicks));

    for index in controls(machine, form) {
        let object = &machine.objects()[index as usize];
        if object.class != Class::Timer && object.is(Property::Visible) {
            let inputs = control(ui, index, object, texts);
            pass_on(machine, index, inputs);
        }
    }
}

/// Tells the machine what the user has done.
fn pass_on(machine: &mut Machine, object: u32, inputs: Vec<Input>) {
    for input in inputs {
        match input {
            Input::Set(property, value) => {
                // A text that is too long stays as it was.
                let _ = machine.set(object, property, value);
            }
            Input::Fire(event) => machine.fire(object, event),
        }
    }
}

/// The events for a number of clicks. The first click of two was in an earlier frame.
fn clicked(clicks: u8) -> Vec<Input> {
    match clicks {
        0 => Vec::new(),
        1 => vec![Input::Fire(Event::Click)],
        _ => vec![Input::Fire(Event::DblClick)],
    }
}

/// Draws a control.
fn control(ui: &mut Ui, index: u32, object: &Object, texts: &mut Texts) -> Vec<Input> {
    let rect = place(object);
    let is_enabled = object.is(Property::Enabled);
    let caption = object.text(Property::Caption);

    match object.class {
        Class::Label => {
            label::show(ui, rect, object);
            let area = Area::new(("label", index), rect, Role::Label, &caption);
            let clicks = ui.area(area).clicks;
            if is_enabled {
                clicked(clicks)
            } else {
                Vec::new()
            }
        }
        Class::CommandButton if is_enabled => {
            let caption = without_mnemonic(&caption);
            let is_pressed = ui.named_button(("button", index), rect, &caption, Color::BLACK);
            clicked(u8::from(is_pressed))
        }
        Class::CommandButton => {
            let face = rect.shrink(1.0);
            ui.outline(rect, Color::BLACK);
            ui.bevel(face, 2, false);
            let caption = without_mnemonic(&caption);
            ui.text(
                rect.center(),
                Align2::CENTER_CENTER,
                &caption,
                Color::SHADOW,
            );
            Vec::new()
        }
        Class::CheckBox => check_box(ui, index, rect, &caption, object),
        Class::TextBox if is_enabled => text_box(ui, index, rect, object, texts),
        Class::TextBox => {
            let text = object.text(Property::Text);
            disabled(ui, rect, text.lines());
            Vec::new()
        }
        Class::ListBox if is_enabled => list_box(ui, index, rect, object),
        Class::ListBox => {
            disabled(ui, rect, object.lines.iter().map(|line| &**line));
            Vec::new()
        }
        Class::Form | Class::Timer => Vec::new(),
    }
}

/// Where a control is. All edges are between pixels.
fn place(object: &Object) -> Rect {
    let number = |property| object.number(property).round();

    Rect::from_min_size(
        pos2(number(Property::Left), number(Property::Top)),
        vec2(number(Property::Width), number(Property::Height)),
    )
}

/// The colour that a property describes: red is in the lowest byte.
fn color(object: &Object, property: Property) -> Color {
    let number = object.get(property).to_long().unwrap_or(0);
    let [red, green, blue, _] = number.to_le_bytes();

    Color::rgb(red, green, blue)
}

/// A caption as it is shown. An `&` is in front of the letter for the keyboard, and two of them are a
/// real one.
fn without_mnemonic(caption: &str) -> String {
    let mut shown = String::new();
    let mut letters = caption.chars();

    while let Some(letter) = letters.next() {
        shown.extend(if letter == '&' {
            letters.next()
        } else {
            Some(letter)
        });
    }

    shown
}

/// Draws a check box.
fn check_box(ui: &mut Ui, index: u32, rect: Rect, caption: &str, object: &Object) -> Vec<Input> {
    let caption = without_mnemonic(caption);
    let mut is_checked = object.is(Property::Value);

    if object.is(Property::Enabled) {
        if ui.named_check_box(("check", index), rect, &caption, &mut is_checked) {
            let value = Value::Integer(i16::from(is_checked));
            return vec![Input::Set(Property::Value, value)];
        }
        return Vec::new();
    }

    let square = Rect::from_min_size(rect.min + vec2(0.0, 2.0), vec2(13.0, 13.0));
    ui.field(square);
    if is_checked {
        ui.line(
            [square.left_top(), square.right_bottom()],
            1.0,
            Color::SHADOW,
        );
        ui.line(
            [square.right_top(), square.left_bottom()],
            1.0,
            Color::SHADOW,
        );
    }
    let corner = rect.min + vec2(19.0, 0.0);
    ui.text(corner, Align2::LEFT_TOP, &caption, Color::SHADOW);

    Vec::new()
}

/// Draws a text that the user can change.
fn text_box(ui: &mut Ui, index: u32, rect: Rect, object: &Object, texts: &mut Texts) -> Vec<Input> {
    let text = object.text(Property::Text);

    let changed = if object.is(Property::MultiLine) {
        let is_known = texts.get(&index).is_some_and(|known| *known == text);
        ui.outline(rect, Color::BLACK);
        let area = TextArea {
            id: u64::from(index),
            rect: rect.shrink(1.0),
            text: &text,
            wrap: true,
            replaced: !is_known,
            edit: None,
            select: None,
        };
        let changed = ui.shared_text_area(area).0;
        texts.insert(index, changed.as_deref().map_or(text, Rc::from));
        changed
    } else {
        let mut line = text.to_string();
        let is_changed = ui.text_field(("text", index), rect, &mut line);
        is_changed.then_some(line)
    };

    changed
        .map(|text| Input::Set(Property::Text, Value::Text(text.into())))
        .into_iter()
        .collect()
}

/// Draws a list.
fn list_box(ui: &mut Ui, index: u32, rect: Rect, object: &Object) -> Vec<Input> {
    let lines = object.lines.iter().map(|line| &**line).collect();
    let selected = object.selected();

    let Some(picked) = ui.list_box(("list", index), rect, lines, selected) else {
        return Vec::new();
    };
    if picked.confirmed {
        return vec![Input::Fire(Event::DblClick)];
    }
    if selected == Some(picked.index) {
        return vec![Input::Fire(Event::Click)];
    }
    let line = Value::Long(i32::try_from(picked.index).unwrap_or(-1));

    vec![Input::Set(Property::ListIndex, line)]
}

/// Draws a field with lines that the user cannot use.
fn disabled<'a>(ui: &mut Ui, rect: Rect, lines: impl Iterator<Item = &'a str>) {
    ui.field(rect);
    ui.clip(Some(rect.shrink(1.0)));

    let mut corner = rect.min + vec2(5.0, 3.0);
    for line in lines {
        if corner.y >= rect.bottom() {
            break;
        }
        ui.text(corner, Align2::LEFT_TOP, line, Color::SHADOW);
        corner.y += LINE;
    }

    ui.clip(None);
}
