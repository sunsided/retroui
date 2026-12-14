//! The menu editor: a list of all menus of the selected form. Everything else about them is in the list
//! of properties.

use retroui_app::{Color, Rect, Ui, vec2};
use retroui_basic::{
    Item,
    object::{Class, Event, Property},
};

use crate::editor::Editor;

/// Height of a button.
const BUTTON: f32 = 24.0;
/// What can be done with menus.
const BUTTONS: [&str; 5] = ["Menu", "Entry", "Up", "Down", "Delete"];

/// Draws the list with its buttons.
pub fn show(editor: &mut Editor, ui: &mut Ui) {
    let client = ui.client();
    ui.fill(client, Color::FACE);
    let list = client.with_max_y(client.bottom() - BUTTON - 4.0);

    let rows = rows(&editor.unit().items);
    let lines: Vec<_> = rows.iter().map(|row| line(editor, *row)).collect();
    let lines = lines.iter().map(String::as_str).collect();
    let selected = rows.iter().position(|row| *row == editor.selection.item);
    let picked = ui.list_box("menus", list, lines, selected);
    let step = if ui.is_active() {
        ui.step_selection(selected, rows.len())
    } else {
        None
    };

    if let Some(index) = picked.map(|picked| picked.index).or(step) {
        editor.select(editor.selection.unit, rows[index]);
    }
    if picked.is_some_and(|picked| picked.confirmed) {
        editor.open_handler(Event::Click);
    }
    buttons(editor, list, ui);
}

/// Draws the buttons below the list.
fn buttons(editor: &mut Editor, list: Rect, ui: &mut Ui) {
    let count = f32::from(u8::try_from(BUTTONS.len()).unwrap_or(1));
    let size = vec2((list.width() - 2.0 * (count + 1.0)) / count, BUTTON);
    let mut rect = Rect::from_min_size(list.left_bottom() + vec2(2.0, 2.0), size);
    let selected = editor.item();
    let selected = selected.filter(|item| item.object.class == Class::Menu);
    let title = selected.map(|item| match item.object.parent {
        0 => editor.selection.item,
        parent => parent as usize,
    });

    for label in BUTTONS {
        if ui.button(rect, label) {
            match (label, title) {
                ("Menu", _) => {
                    editor.add_control(Class::Menu, [0.0; 2], 0);
                }
                ("Entry", Some(title)) => {
                    editor.add_control(Class::Menu, [0.0; 2], title);
                }
                ("Up", Some(_)) => editor.move_control(false),
                ("Down", Some(_)) => editor.move_control(true),
                ("Delete", Some(_)) => editor.remove_control(),
                _ => {}
            }
        }
        rect = rect.translate(vec2(size.x + 2.0, 0.0));
    }
}

/// The indices of all menus: each title, and then its entries.
fn rows(items: &[Item]) -> Vec<usize> {
    let below = |parent: usize| {
        let items = items.iter().enumerate().skip(1);
        items.filter(move |(_, item)| {
            item.object.class == Class::Menu && item.object.parent as usize == parent
        })
    };

    below(0)
        .flat_map(|(title, _)| {
            let entries = below(title).map(|(entry, _)| entry);
            std::iter::once(title).chain(entries)
        })
        .collect()
}

/// A line of the list.
fn line(editor: &Editor, row: usize) -> String {
    let object = &editor.unit().items[row].object;
    let indent = if object.parent == 0 { "" } else { "      " };

    format!("{indent}{}", object.text(Property::Caption))
}
