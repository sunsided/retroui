//! Draws forms and passes on what the user does.

mod combo_box;
mod drawing;
mod keys;
mod label;
pub mod menu_bar;
mod mouse;
mod scroll_bar;
pub mod still;

use std::{collections::BTreeMap, hash::Hash, rc::Rc};

use retroui_app::{Area, Color, Rect, Role, Sense, TextArea, Ui, Vec2, pos2, vec2};
use retroui_basic::{
    Machine, Value,
    object::{Class, Event, Object, Property},
};

use mouse::Mouse;
use scroll_bar::Grip;

/// What belongs to the screen and not to the program.
#[derive(Default)]
pub struct View {
    /// The texts in editors with several lines as they were drawn last, by the index of the object.
    /// If the program changes one, the editor has to start over.
    texts: BTreeMap<u32, Rc<str>>,
    /// The combo box whose list is open.
    open: Option<u32>,
    /// The scroll bar that the user holds.
    grip: Option<Grip>,
    /// What the mouse does on forms and picture boxes.
    mouse: Mouse,
}

/// Something the user has done to an object.
enum Input {
    /// A property is another one now.
    Set(Property, Value),
    /// An event without any change.
    Fire(Event),
    /// An event of the mouse with its numbers.
    Mouse(Event, [i16; 4]),
}

/// What the containers of a control mean for it.
#[derive(Clone, Copy)]
struct Surroundings {
    /// The corner from which its place counts.
    origin: Vec2,
    /// Whether all of them are visible.
    is_visible: bool,
    /// Whether all of them react to the user.
    is_enabled: bool,
}

/// Draws a form in the window and tells the machine what the user does, unless the form `is_blocked`.
pub fn show(machine: &mut Machine, form: u32, view: &mut View, is_blocked: bool, ui: &mut Ui) {
    let background = color(&machine.objects()[form as usize], Property::BackColor);
    let workspace = menu_bar::show(machine, form, is_blocked, ui);
    ui.fill(workspace, background);
    drawing::show(ui, workspace, &machine.objects()[form as usize]);
    let area = ui.area(Area::new(("form", form), workspace, Role::Group, "Form"));
    let inputs = view.mouse.follow(form, workspace, &area, ui);
    if !is_blocked {
        pass_on(machine, form, inputs);
        keys::pass_on(machine, form, ui);
    }

    // Containers are in front of what they contain.
    let mut known = vec![Surroundings {
        origin: workspace.min.to_vec2(),
        is_visible: true,
        is_enabled: true,
    }];
    let mut opened = None;
    for index in machine.controls(form) {
        let object = &machine.objects()[index as usize];
        let around = known.get(object.parent as usize).unwrap_or(&known[0]);
        let rect = place(object).translate(around.origin);
        let is_visible = around.is_visible && object.is(Property::Visible);
        let is_enabled = around.is_enabled && object.is(Property::Enabled);
        known.push(Surroundings {
            origin: rect.min.to_vec2(),
            is_visible,
            is_enabled,
        });
        if matches!(object.class, Class::Timer | Class::Menu) || !is_visible {
            continue;
        }

        let inputs = if is_enabled {
            control(ui, index, rect, object, view)
        } else {
            disabled(ui, index, rect, object);
            Vec::new()
        };
        if is_enabled && view.open == Some(index) {
            opened = Some((index, rect));
        }
        react(machine, index, inputs, view, is_blocked);
    }

    // The open list lies above everything else.
    view.open = opened.map(|(index, _)| index);
    if let Some((index, rect)) = opened {
        let inputs =
            combo_box::show_list(ui, index, rect, &machine.objects()[index as usize], view);
        react(machine, index, inputs, view, is_blocked);
    }
}

/// Passes on what the user has done, unless the form `is_blocked`.
fn react(
    machine: &mut Machine,
    object: u32,
    inputs: Vec<Input>,
    view: &mut View,
    is_blocked: bool,
) {
    if !is_blocked {
        pass_on(machine, object, inputs);
    } else if !inputs.is_empty() {
        // The editor has to forget what the user typed.
        view.texts.remove(&object);
    }
}

/// Draws a control that does not react to the user.
fn disabled(ui: &mut Ui, index: u32, rect: Rect, object: &Object) {
    still::show(ui, rect, object, Color::SHADOW);

    let caption = object.text(Property::Caption);
    let area = Area::new(("still", index), rect, Role::Label, &caption);
    ui.area(area.sense(Sense::Nothing));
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
            Input::Mouse(event, numbers) => machine.fire_with(object, event, &numbers),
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

/// Draws a control that reacts to the user.
fn control(ui: &mut Ui, index: u32, rect: Rect, object: &Object, view: &mut View) -> Vec<Input> {
    let caption = object.text(Property::Caption);

    match object.class {
        Class::Label | Class::Frame => {
            still::show(ui, rect, object, Color::BLACK);
            let role = if object.class == Class::Frame {
                Role::Group
            } else {
                Role::Label
            };
            let caption = without_mnemonic(&caption);
            clicked(
                ui.area(Area::new(("text", index), rect, role, &caption))
                    .clicks,
            )
        }
        Class::PictureBox => {
            still::show(ui, rect, object, Color::BLACK);
            let area = ui.area(Area::new(("picture", index), rect, Role::Group, "Picture"));
            view.mouse.follow(index, rect, &area, ui)
        }
        Class::CommandButton => {
            let caption = without_mnemonic(&caption);
            let is_pressed = ui.named_button(("button", index), rect, &caption, Color::BLACK);
            clicked(u8::from(is_pressed))
        }
        Class::CheckBox => check_box(ui, index, rect, &caption, object),
        Class::OptionButton => option_button(ui, index, rect, &caption, object),
        Class::TextBox => text_box(ui, index, rect, object, &mut view.texts),
        Class::ListBox => list_box(ui, ("list", index), rect, object),
        Class::ComboBox => combo_box::show(ui, index, rect, object, view),
        Class::HScrollBar | Class::VScrollBar => {
            scroll_bar::show(ui, index, rect, object, &mut view.grip)
        }
        Class::Form | Class::Timer | Class::Menu => Vec::new(),
    }
}

/// Where a control is on its form or frame. All edges are between pixels.
#[must_use]
pub fn place(object: &Object) -> Rect {
    let number = |property| object.number(property).round();

    Rect::from_min_size(
        pos2(number(Property::Left), number(Property::Top)),
        vec2(number(Property::Width), number(Property::Height)),
    )
}

/// The colour that a property describes: red is in the lowest byte.
#[must_use]
pub fn color(object: &Object, property: Property) -> Color {
    to_color(object.get(property).to_long().unwrap_or(0))
}

/// The same for its number.
fn to_color(number: i32) -> Color {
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
    if !ui.named_check_box(("check", index), rect, &caption, &mut is_checked) {
        return Vec::new();
    }

    let value = Value::Integer(i16::from(is_checked));

    vec![Input::Set(Property::Value, value)]
}

/// Draws an option button.
fn option_button(
    ui: &mut Ui,
    index: u32,
    rect: Rect,
    caption: &str,
    object: &Object,
) -> Vec<Input> {
    still::show(ui, rect, object, Color::BLACK);

    let is_chosen = object.is(Property::Value);
    let caption = without_mnemonic(caption);
    let area = Area::button(("option", index), rect, &caption).selected(is_chosen);
    match ui.area(area).clicks {
        0 => Vec::new(),
        1 if is_chosen => clicked(1),
        1 => vec![Input::Set(Property::Value, Value::flag(true))],
        clicks => clicked(clicks),
    }
}

/// Draws a text that the user can change.
fn text_box(
    ui: &mut Ui,
    index: u32,
    rect: Rect,
    object: &Object,
    texts: &mut BTreeMap<u32, Rc<str>>,
) -> Vec<Input> {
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
fn list_box(ui: &mut Ui, id: impl Hash, rect: Rect, object: &Object) -> Vec<Input> {
    let lines = object.lines.iter().map(|line| &**line).collect();
    let selected = object.selected();

    let Some(picked) = ui.list_box(id, rect, lines, selected) else {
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
