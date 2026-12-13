//! The menu bar of a form.

use retroui_app::{Entry, Menu, Rect, Ui};
use retroui_basic::{
    Machine,
    object::{Class, Event, Object, Property},
};

/// Height of the bar with the line below it.
pub const HEIGHT: f32 = retroui_app::MENU_HEIGHT + 1.0;

/// Whether there is a title in the menu bar of a form.
#[must_use]
pub fn is_shown(machine: &Machine, form: u32) -> bool {
    visible(machine, form).any(|(_, object)| object.parent == 0)
}

/// Shows the menu bar of a form, if it has one, and tells the machine what was chosen, unless the form
/// `is_blocked`. Returns the part of the window below it.
pub fn show(machine: &mut Machine, form: u32, is_blocked: bool, ui: &mut Ui) -> Rect {
    if !is_shown(machine, form) {
        return ui.client();
    }

    let mut objects: Vec<_> = visible(machine, form).collect();
    objects.sort_by_key(|(index, _)| machine.predecessor(*index));
    let (workspace, chosen) = ui.menu_bar(&menus(form, &objects));
    if let Some(entry) = chosen.filter(|_| !is_blocked) {
        machine.fire(entry, Event::Click);
    }

    workspace
}

/// All titles and entries that can be seen, with their indices.
fn visible(machine: &Machine, form: u32) -> impl Iterator<Item = (u32, &Object)> {
    let controls = machine.controls(form).into_iter();
    let objects = controls.map(|index| (index, &machine.objects()[index as usize]));

    objects.filter(|(_, object)| object.class == Class::Menu && object.is(Property::Visible))
}

/// The titles among some objects with their entries. Choosing one gives its index.
#[must_use]
pub fn menus(form: u32, objects: &[(u32, &Object)]) -> Vec<Menu<u32, String>> {
    let is_menu = |object: &Object| object.class == Class::Menu;
    let titles = objects
        .iter()
        .filter(|(_, object)| is_menu(object) && object.parent == 0);

    titles
        .map(|(title, object)| {
            let entries = objects.iter().filter(|(_, entry)| {
                is_menu(entry) && entry.parent > 0 && form + entry.parent == *title
            });
            let is_enabled = object.is(Property::Enabled);

            Menu {
                title: object.text(Property::Caption).to_string(),
                entries: entries
                    .map(|(index, object)| entry(*index, object, is_enabled))
                    .collect(),
            }
        })
        .collect()
}

/// An entry below a title. Only the desktop knows what a line is.
fn entry(index: u32, object: &Object, is_enabled: bool) -> Entry<u32> {
    let caption = object.text(Property::Caption);
    if &*caption == "-" {
        return Entry::separator();
    }

    Entry::new(caption.to_string(), index)
        .enabled(is_enabled && object.is(Property::Enabled))
        .checked(object.is(Property::Checked))
}
