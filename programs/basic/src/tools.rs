//! The small windows next to a form: the toolbox and the list of forms and modules.

use retroui_app::{Color, LINE, Rect, Ui, vec2};
use retroui_basic::object::Class;

use crate::editor::{Editor, Wish};

/// Height of the buttons below the list of units.
const BUTTON: f32 = 24.0;
/// Name of the entry that selects instead of drawing.
const POINTER: &str = "Pointer";

/// How many lines the toolbox has.
pub fn tool_count() -> usize {
    1 + tools().count()
}

/// The kinds of controls that can be drawn.
fn tools() -> impl Iterator<Item = Class> {
    Class::controls().filter(|class| class.has_place())
}

/// Draws the kinds of controls. The chosen one is drawn on the form next, and a double click puts it
/// there at once.
pub fn show_toolbox(editor: &mut Editor, ui: &mut Ui) {
    let classes: Vec<_> = tools().collect();
    let names = classes.iter().map(|class| class.name());
    let lines = std::iter::once(POINTER).chain(names).collect();
    let chosen = editor
        .tool
        .and_then(|tool| classes.iter().position(|class| *class == tool));
    let selected = chosen.map_or(0, |index| index + 1);

    let Some(picked) = ui.list_box("toolbox", ui.client(), lines, Some(selected)) else {
        return;
    };
    editor.tool = picked
        .index
        .checked_sub(1)
        .and_then(|index| classes.get(index))
        .copied();
    if picked.confirmed
        && let Some(class) = editor.tool.take()
    {
        editor.add_control(class, [16.0, 16.0], 0);
    }
}

/// Draws the forms and modules, with buttons to open them.
pub fn show_units(editor: &mut Editor, ui: &mut Ui) {
    let client = ui.client();
    ui.fill(client, Color::FACE);
    let list = client.with_max_y(client.bottom() - BUTTON - 4.0);
    let units = &editor.project.units;
    let lines = units.iter().map(|unit| unit.name.as_str()).collect();
    let selected = editor.selection.unit;

    let picked = ui.list_box("units", list, lines, Some(selected));
    let step = if ui.is_active() {
        ui.step_selection(Some(selected), units.len())
    } else {
        None
    };
    if let Some(index) = picked.map(|picked| picked.index).or(step) {
        editor.select(index, 0);
    }

    let half = vec2((client.width() - 6.0) / 2.0, BUTTON);
    let left = Rect::from_min_size(list.left_bottom() + vec2(2.0, 2.0), half);
    let right = left.translate(vec2(half.x + 2.0, 0.0));
    let unit = editor.selection.unit;
    if picked.is_some_and(|picked| picked.confirmed) {
        editor.wish = Some(editor.main_window());
    }
    if ui.button(left, "Form") && !editor.unit().items.is_empty() {
        editor.wish = Some(Wish::Design(unit));
    }
    if ui.button(right, "Code") {
        editor.wish = Some(Wish::Code(unit, None));
    }
}

/// The height of a list with this many lines.
pub fn list_height(lines: usize) -> f32 {
    f32::from(u16::try_from(lines).unwrap_or(u16::MAX)) * LINE + 2.0
}
