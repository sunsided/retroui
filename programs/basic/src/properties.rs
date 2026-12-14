//! The list of properties of the selected object.

use retroui_app::{Align2, Color, Key, LINE, Modifiers, Rect, Ui, pos2, vec2};
use retroui_basic::{
    Value,
    object::Property,
    project::{shown, typed},
};

use crate::editor::{Editor, Selection};

/// What is typed at the moment.
#[derive(Default)]
pub struct Properties {
    /// The property in the field, or `None` for the name.
    property: Option<Property>,
    /// The text in the field.
    text: String,
    /// What the text belongs to: the object, the property and its value. If any of that changes
    /// elsewhere, the text is replaced.
    known: Option<(Selection, Option<Property>, String)>,
}

impl Properties {
    /// Draws the field for the chosen property, and below it all of them.
    pub fn show(&mut self, editor: &mut Editor, ui: &mut Ui) {
        let rows = rows(editor);
        let client = ui.client();
        let corner = client.min + vec2(4.0, 3.0);
        ui.fill(client, Color::FACE);
        ui.text(corner, Align2::LEFT_TOP, &title(editor), Color::BLACK);

        let field = Rect::from_min_size(
            pos2(client.left() + 3.0, client.top() + LINE + 5.0),
            vec2(client.width() - 6.0, LINE + 5.0),
        );
        let list = Rect::from_min_max(
            pos2(field.left(), field.bottom() + 3.0),
            client.max - vec2(3.0, 3.0),
        );
        let mut chosen = rows.iter().position(|row| *row == self.property);
        if ui.is_active() {
            let step = ui.step_selection(chosen, rows.len());
            chosen = step.or(chosen);
        }
        let chosen = chosen.unwrap_or(0);

        let lines: Vec<_> = rows.iter().map(|row| line(editor, *row)).collect();
        let lines = lines.iter().map(String::as_str).collect();
        let picked = ui.list_box("properties", list, lines, Some(chosen));
        self.property = rows[picked.map_or(chosen, |picked| picked.index)];
        if picked.is_some_and(|picked| picked.confirmed) {
            toggle(editor, self.property);
        }

        self.edit(editor, field, ui);
    }

    /// Draws the field and changes the property as soon as its text makes sense.
    fn edit(&mut self, editor: &mut Editor, field: Rect, ui: &mut Ui) {
        let key = |editor: &Editor, property| {
            let value = value(editor, property);
            Some((editor.selection, property, value))
        };
        let current = key(editor, self.property);
        if current != self.known {
            self.text = value(editor, self.property);
            self.known = current;
        }

        let is_confirmed =
            self.property.is_none() && ui.is_active() && ui.pressed(Modifiers::NONE, Key::Enter);
        let id = (
            "property",
            editor.selection.unit,
            editor.selection.item,
            self.property,
        );
        let is_changed = ui.text_field(id, field, &mut self.text);
        if is_confirmed {
            // Not while it is typed, as the name may go on.
            editor.join_array(self.text.trim());
        }
        if !is_changed {
            return;
        }

        match self.property {
            None => {
                editor.rename(self.text.trim());
            }
            Some(property) => {
                if let Some(value) = typed(property, &self.text) {
                    editor.set(property, value);
                }
            }
        }
        self.known = key(editor, self.property);
    }
}

/// What the list consists of. The name is no property.
fn rows(editor: &Editor) -> Vec<Option<Property>> {
    let mut rows = vec![None];
    if let Some(item) = editor.item() {
        let class = item.object.class;
        let properties = class.properties().iter().copied();
        rows.extend(
            properties
                .filter(|property| property.is_designed(class))
                .map(Some),
        );
    }

    rows
}

/// What the list is about.
fn title(editor: &Editor) -> String {
    match editor.item() {
        Some(item) => format!("{} {}", item.name, item.object.class.name()),
        None => format!("{} Module", editor.unit().name),
    }
}

/// A line of the list.
fn line(editor: &Editor, row: Option<Property>) -> String {
    let name = row.map_or("Name", Property::name);

    format!("{name}: {}", value(editor, row))
}

/// The value of a property, or the name.
fn value(editor: &Editor, row: Option<Property>) -> String {
    match (editor.item(), row) {
        (Some(item), Some(property)) => shown(property, &item.object.get(property)),
        (Some(item), None) => item.name.clone(),
        (None, _) => editor.unit().name.clone(),
    }
}

/// Turns a property on or off, if it can only be that.
fn toggle(editor: &mut Editor, row: Option<Property>) {
    if let (Some(item), Some(property)) = (editor.item(), row)
        && property.is_flag()
    {
        let value = Value::flag(!item.object.is(property));
        editor.set(property, value);
    }
}
